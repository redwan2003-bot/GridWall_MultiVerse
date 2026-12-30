use serde::{Deserialize, Serialize};

use crate::config::{RenderError, ISO_ID1_CARD_WIDTH_MM};
use crate::geometry::DisplayGeometry;

const MM_PER_INCH: f64 = 25.4;
const MIN_VALID_PPI: f64 = 40.0;
const MAX_VALID_PPI: f64 = 600.0;
const MAX_ASPECT_DIVERGENCE: f64 = 0.25;
const BASE_LOGICAL_DPI: f64 = 96.0;

/// Classification of how physical scale (`px_per_mm`) was resolved.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EdidStatus {
    Valid,
    InvalidFallback,
    CalibrationOverride,
    LogicalDpiFallback,
}

/// Physical reference calibration using an ISO/IEC 7810 ID-1 card (`85.60 x 53.98 mm`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CalibrationProfile {
    pub credit_card_width_px: f64,
}

/// Resolved pixel density and its provenance status.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ResolvedScale {
    pub px_per_mm: f64,
    pub ppi: f64,
    pub status: EdidStatus,
}

/// Converts a measured credit-card width in pixels to PPI (`40.0..=600.0`).
pub fn compute_credit_card_ppi(card_width_px: f64) -> Result<f64, RenderError> {
    if !card_width_px.is_finite() || card_width_px <= 0.0 {
        return Err(RenderError::ConfigParse(
            "credit_card_width_px must be finite and > 0".to_string(),
        ));
    }
    let px_per_mm = card_width_px / ISO_ID1_CARD_WIDTH_MM;
    let ppi = px_per_mm * MM_PER_INCH;
    if !ppi.is_finite() || !(MIN_VALID_PPI..=MAX_VALID_PPI).contains(&ppi) {
        return Err(RenderError::ConfigParse(format!(
            "calibrated PPI {ppi:.2} is outside valid range {MIN_VALID_PPI}..={MAX_VALID_PPI}"
        )));
    }
    Ok(ppi)
}

/// Evaluates EDID physical dimensions with sanity guards and deterministic fallbacks.
///
/// Priority:
/// 1. Credit-card calibration override (`85.60 mm` width).
/// 2. Explicit `display.dpi_override`.
/// 3. Sanity-checked EDID physical width/height (`40..=600 PPI`, `<= 25%` aspect divergence).
/// 4. Logical DPI fallback (`96.0 * scale_factor`).
pub fn evaluate_edid(
    display: &DisplayGeometry,
    calibration: Option<CalibrationProfile>,
) -> ResolvedScale {
    if let Some(profile) = calibration {
        if let Ok(ppi) = compute_credit_card_ppi(profile.credit_card_width_px) {
            return ResolvedScale {
                px_per_mm: ppi / MM_PER_INCH,
                ppi,
                status: EdidStatus::CalibrationOverride,
            };
        }
    }

    if let Some(dpi) = display.dpi_override {
        if dpi.is_finite() && (MIN_VALID_PPI..=MAX_VALID_PPI).contains(&dpi) {
            return ResolvedScale {
                px_per_mm: dpi / MM_PER_INCH,
                ppi: dpi,
                status: EdidStatus::CalibrationOverride,
            };
        }
    }

    let edid_present = display.edid_width_mm.is_some() || display.edid_height_mm.is_some();
    if let (Some(w_mm), Some(h_mm)) = (display.edid_width_mm, display.edid_height_mm) {
        if is_valid_edid(display.width_px, display.height_px, w_mm, h_mm) {
            let ppi_x = display.width_px as f64 / (w_mm / MM_PER_INCH);
            let ppi_y = display.height_px as f64 / (h_mm / MM_PER_INCH);
            let ppi = 0.5 * (ppi_x + ppi_y);
            return ResolvedScale {
                px_per_mm: ppi / MM_PER_INCH,
                ppi,
                status: EdidStatus::Valid,
            };
        }
    }

    let sf = if display.scale_factor.is_finite() {
        (display.scale_factor as f64).clamp(0.25, 8.0)
    } else {
        1.0
    };
    let ppi = BASE_LOGICAL_DPI * sf;
    ResolvedScale {
        px_per_mm: ppi / MM_PER_INCH,
        ppi,
        status: if edid_present {
            EdidStatus::InvalidFallback
        } else {
            EdidStatus::LogicalDpiFallback
        },
    }
}

fn is_valid_edid(width_px: u32, height_px: u32, width_mm: f64, height_mm: f64) -> bool {
    if width_px == 0 || height_px == 0 {
        return false;
    }
    if !width_mm.is_finite() || !height_mm.is_finite() || width_mm <= 0.0 || height_mm <= 0.0 {
        return false;
    }

    let ppi_x = width_px as f64 / (width_mm / MM_PER_INCH);
    let ppi_y = height_px as f64 / (height_mm / MM_PER_INCH);
    if !ppi_x.is_finite() || !ppi_y.is_finite() {
        return false;
    }
    if !(MIN_VALID_PPI..=MAX_VALID_PPI).contains(&ppi_x)
        || !(MIN_VALID_PPI..=MAX_VALID_PPI).contains(&ppi_y)
    {
        return false;
    }

    let px_aspect = width_px as f64 / height_px as f64;
    let mm_aspect = width_mm / height_mm;
    let denom = px_aspect.max(mm_aspect);
    if !denom.is_finite() || denom <= 0.0 {
        return false;
    }
    let divergence = (px_aspect - mm_aspect).abs() / denom;
    divergence.is_finite() && divergence <= MAX_ASPECT_DIVERGENCE
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_valid_27in_4k_edid() {
        let mut d = DisplayGeometry::new("DP-1", 3840, 2160);
        d.edid_width_mm = Some(597.0);
        d.edid_height_mm = Some(336.0);
        let res = evaluate_edid(&d, None);
        assert_eq!(res.status, EdidStatus::Valid);
        assert!((res.ppi - 163.3).abs() < 0.5);
    }

    #[test]
    fn rejects_invalid_and_stub_edids() {
        let bad_cases = [
            (Some(0.0), Some(0.0)),
            (Some(65_535.0), Some(65_535.0)),
            (Some(160.0), Some(90.0)), // 609.6 PPI at 4K
            (Some(-500.0), Some(300.0)),
            (Some(f64::NAN), Some(336.0)),
            (Some(f64::INFINITY), Some(336.0)),
            (Some(600.0), Some(150.0)),   // > 25% aspect ratio divergence
            (Some(5000.0), Some(2812.5)), // < 40 PPI at 4K
        ];
        for (w, h) in bad_cases {
            let mut d = DisplayGeometry::new("HDMI-1", 3840, 2160);
            d.edid_width_mm = w;
            d.edid_height_mm = h;
            let res = evaluate_edid(&d, None);
            assert_eq!(
                res.status,
                EdidStatus::InvalidFallback,
                "case ({w:?}, {h:?})"
            );
        }
    }

    #[test]
    fn missing_edid_uses_logical_fallback_and_calibration_overrides() {
        let mut d = DisplayGeometry::new("eDP-1", 2560, 1440);
        d.scale_factor = 1.5;
        let logical = evaluate_edid(&d, None);
        assert_eq!(logical.status, EdidStatus::LogicalDpiFallback);
        assert!((logical.ppi - 144.0).abs() < 0.01);

        let cal = CalibrationProfile {
            credit_card_width_px: 500.0,
        };
        let overridden = evaluate_edid(&d, Some(cal));
        assert_eq!(overridden.status, EdidStatus::CalibrationOverride);
        assert!((overridden.px_per_mm - (500.0 / ISO_ID1_CARD_WIDTH_MM)).abs() < 1e-6);

        assert!(compute_credit_card_ppi(0.0).is_err());
        assert!(compute_credit_card_ppi(-10.0).is_err());
        assert!(compute_credit_card_ppi(f64::NAN).is_err());
        assert!(compute_credit_card_ppi(50_000.0).is_err());
    }
}
