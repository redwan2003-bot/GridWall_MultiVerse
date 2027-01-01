//! Per-OS display enumeration, listener, and wallpaper-application adapters.

use std::fs;
use std::path::{Path, PathBuf};

use crate::sync_engine::SyncError;

pub mod linux;
pub mod macos;
pub mod windows;

/// Queries the active OS local timezone UTC offset in minutes (`-720..=840`).
pub fn query_local_tz_offset_minutes() -> i32 {
    #[cfg(target_os = "windows")]
    {
        windows::native::query_windows_tz_offset_minutes()
    }
    #[cfg(target_os = "macos")]
    {
        macos::native::query_macos_tz_offset_minutes()
    }
    #[cfg(target_os = "linux")]
    {
        linux::query_linux_tz_offset_minutes()
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        0
    }
}

/// Queries the active OS dark-mode preference across Windows, macOS, and Linux.
pub fn query_os_dark_mode() -> bool {
    #[cfg(target_os = "windows")]
    {
        windows::native::query_windows_dark_mode()
    }
    #[cfg(target_os = "macos")]
    {
        macos::native::query_macos_dark_mode()
    }
    #[cfg(target_os = "linux")]
    {
        linux::query_linux_dark_mode()
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        true
    }
}

/// Signals any running resident daemon process to reload `config.toml` immediately,
/// starting the headless daemon automatically on Windows when none is running.
pub fn notify_daemon_config_reload() {
    #[cfg(target_os = "windows")]
    {
        windows::native::ensure_windows_daemon_or_reload();
    }
}

/// Triggers the centered transparent glassmorphism live-update popup on the primary display.
pub fn trigger_desktop_glass_hud(info: &cuttingmat_core::GlassHudInfo) {
    #[cfg(target_os = "windows")]
    {
        windows::native::show_windows_glass_hud(info.clone());
    }
    #[cfg(target_os = "macos")]
    {
        let _ = info;
        if let Ok(exe) = std::env::current_exe() {
            let _ = std::process::Command::new(exe)
                .arg("--hud-auto")
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn();
        }
    }
    #[cfg(target_os = "linux")]
    {
        let _ = info;
        let has_gui = std::env::var_os("DISPLAY").is_some_and(|v| !v.is_empty())
            || std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty());
        if !has_gui {
            return;
        }
        if let Ok(exe) = std::env::current_exe() {
            let _ = std::process::Command::new(exe)
                .arg("--hud-auto")
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn();
        }
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        let _ = info;
    }
}

/// Queries the active primary display geometry for UI metrics and calibration inspection.
///
/// Falls back to a `1920x1080` descriptor when no display server is attached.
pub fn query_primary_display_geometry() -> cuttingmat_core::DisplayGeometry {
    let fallback = || cuttingmat_core::DisplayGeometry::new("primary", 1920, 1080);

    #[cfg(target_os = "windows")]
    {
        windows::native::enumerate_windows_displays()
            .ok()
            .and_then(|mut displays| {
                if displays.is_empty() {
                    None
                } else {
                    Some(displays.swap_remove(0))
                }
            })
            .unwrap_or_else(fallback)
    }
    #[cfg(target_os = "macos")]
    {
        macos::native::enumerate_macos_displays()
            .ok()
            .and_then(|mut displays| {
                if displays.is_empty() {
                    None
                } else {
                    Some(displays.swap_remove(0))
                }
            })
            .unwrap_or_else(fallback)
    }
    #[cfg(target_os = "linux")]
    {
        let prefer_wayland = std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty());
        let displays = if prefer_wayland {
            linux::native::enumerate_wayland_displays()
                .ok()
                .filter(|d| !d.is_empty())
                .or_else(|| linux::native::enumerate_x11_displays().ok())
        } else {
            linux::native::enumerate_x11_displays()
                .ok()
                .filter(|d| !d.is_empty())
                .or_else(|| linux::native::enumerate_wayland_displays().ok())
        };
        displays
            .and_then(|mut list| {
                if list.is_empty() {
                    None
                } else {
                    Some(list.swap_remove(0))
                }
            })
            .unwrap_or_else(fallback)
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        fallback()
    }
}

/// Validates an OS monitor identifier before passing it to any external setter or map key.
///
/// Permits only `[A-Za-z0-9._:-]+` with length `1..=64` and rejects leading `-` (flag injection).
pub fn validate_monitor_id(id: &str) -> Result<&str, SyncError> {
    if id.is_empty() || id.len() > 64 {
        return Err(SyncError::InvalidMonitorId(id.to_string()));
    }
    if id.starts_with('-') {
        return Err(SyncError::InvalidMonitorId(id.to_string()));
    }
    if !id
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b':' | b'-'))
    {
        return Err(SyncError::InvalidMonitorId(id.to_string()));
    }
    Ok(id)
}

/// Canonicalizes `path` and asserts it is a non-symlink regular file located inside `cache_dir`.
pub fn validate_canonical_cache_file(path: &Path, cache_dir: &Path) -> Result<PathBuf, SyncError> {
    let meta = fs::symlink_metadata(path)
        .map_err(|e| SyncError::InvalidCachePath(format!("failed to stat wallpaper path: {e}")))?;
    if meta.file_type().is_symlink() {
        return Err(SyncError::InvalidCachePath(
            "wallpaper path must not be a symlink".to_string(),
        ));
    }
    if !meta.file_type().is_file() {
        return Err(SyncError::InvalidCachePath(
            "wallpaper path must be a regular file".to_string(),
        ));
    }

    let canon_dir = fs::canonicalize(cache_dir).map_err(|e| {
        SyncError::InvalidCachePath(format!("failed to canonicalize cache dir: {e}"))
    })?;
    let canon_file = fs::canonicalize(path).map_err(|e| {
        SyncError::InvalidCachePath(format!("failed to canonicalize wallpaper: {e}"))
    })?;

    if !canon_file.starts_with(&canon_dir) {
        return Err(SyncError::InvalidCachePath(
            "wallpaper path escapes private cache directory".to_string(),
        ));
    }
    Ok(canon_file)
}
