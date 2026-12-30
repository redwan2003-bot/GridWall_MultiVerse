import Foundation
import UIKit

/// Hardware-derived display metrics and Lock Screen safe-area insets for iOS devices.
struct DeviceDisplayMetrics {
    let modelIdentifier: String
    let widthPx: UInt32
    let heightPx: UInt32
    let scaleFactor: Float
    let ppi: Double
    let isOled: Bool
    let safeTopPx: UInt32
    let safeRightPx: UInt32
    let safeBottomPx: UInt32
    let safeLeftPx: UInt32

    var widthMm: Double {
        (Double(widthPx) / ppi) * 25.4
    }

    var heightMm: Double {
        (Double(heightPx) / ppi) * 25.4
    }
}

/// Offline lookup table mapping iPhone and iPad hardware identifiers to exact PPI,
/// OLED classification, and Lock Screen / Dynamic Island / Home Indicator safe insets.
enum DeviceMetricsTable {
    static let isoCardWidthMm: Double = 85.60
    static let isoCardHeightMm: Double = 53.98

    private struct Spec {
        let ppi: Double
        let isOled: Bool
        let hasDynamicIsland: Bool
        let hasNotch: Bool
    }

    private static let specs: [String: Spec] = [
        // iPhone SE (LCD)
        "iPhone12,8": Spec(ppi: 326, isOled: false, hasDynamicIsland: false, hasNotch: false),
        "iPhone14,6": Spec(ppi: 326, isOled: false, hasDynamicIsland: false, hasNotch: false),

        // iPhone X / XS / 11 Pro
        "iPhone10,3": Spec(ppi: 458, isOled: true, hasDynamicIsland: false, hasNotch: true),
        "iPhone10,6": Spec(ppi: 458, isOled: true, hasDynamicIsland: false, hasNotch: true),
        "iPhone11,2": Spec(ppi: 458, isOled: true, hasDynamicIsland: false, hasNotch: true),
        "iPhone11,4": Spec(ppi: 458, isOled: true, hasDynamicIsland: false, hasNotch: true),
        "iPhone11,6": Spec(ppi: 458, isOled: true, hasDynamicIsland: false, hasNotch: true),
        "iPhone12,3": Spec(ppi: 458, isOled: true, hasDynamicIsland: false, hasNotch: true),
        "iPhone12,5": Spec(ppi: 458, isOled: true, hasDynamicIsland: false, hasNotch: true),

        // iPhone XR / 11 (LCD)
        "iPhone11,8": Spec(ppi: 326, isOled: false, hasDynamicIsland: false, hasNotch: true),
        "iPhone12,1": Spec(ppi: 326, isOled: false, hasDynamicIsland: false, hasNotch: true),

        // iPhone 12 family
        "iPhone13,1": Spec(ppi: 476, isOled: true, hasDynamicIsland: false, hasNotch: true),
        "iPhone13,2": Spec(ppi: 460, isOled: true, hasDynamicIsland: false, hasNotch: true),
        "iPhone13,3": Spec(ppi: 460, isOled: true, hasDynamicIsland: false, hasNotch: true),
        "iPhone13,4": Spec(ppi: 458, isOled: true, hasDynamicIsland: false, hasNotch: true),

        // iPhone 13 family & iPhone 14 / 14 Plus
        "iPhone14,4": Spec(ppi: 476, isOled: true, hasDynamicIsland: false, hasNotch: true),
        "iPhone14,5": Spec(ppi: 460, isOled: true, hasDynamicIsland: false, hasNotch: true),
        "iPhone14,2": Spec(ppi: 460, isOled: true, hasDynamicIsland: false, hasNotch: true),
        "iPhone14,3": Spec(ppi: 458, isOled: true, hasDynamicIsland: false, hasNotch: true),
        "iPhone14,7": Spec(ppi: 460, isOled: true, hasDynamicIsland: false, hasNotch: true),
        "iPhone14,8": Spec(ppi: 458, isOled: true, hasDynamicIsland: false, hasNotch: true),

        // iPhone 14 Pro / 15 / 16 families (Dynamic Island)
        "iPhone15,2": Spec(ppi: 460, isOled: true, hasDynamicIsland: true, hasNotch: false),
        "iPhone15,3": Spec(ppi: 460, isOled: true, hasDynamicIsland: true, hasNotch: false),
        "iPhone15,4": Spec(ppi: 460, isOled: true, hasDynamicIsland: true, hasNotch: false),
        "iPhone15,5": Spec(ppi: 460, isOled: true, hasDynamicIsland: true, hasNotch: false),
        "iPhone16,1": Spec(ppi: 460, isOled: true, hasDynamicIsland: true, hasNotch: false),
        "iPhone16,2": Spec(ppi: 460, isOled: true, hasDynamicIsland: true, hasNotch: false),
        "iPhone17,1": Spec(ppi: 460, isOled: true, hasDynamicIsland: true, hasNotch: false),
        "iPhone17,2": Spec(ppi: 460, isOled: true, hasDynamicIsland: true, hasNotch: false),
        "iPhone17,3": Spec(ppi: 460, isOled: true, hasDynamicIsland: true, hasNotch: false),
        "iPhone17,4": Spec(ppi: 460, isOled: true, hasDynamicIsland: true, hasNotch: false),
        "iPhone17,5": Spec(ppi: 460, isOled: true, hasDynamicIsland: false, hasNotch: true),

        // iPad mini (326 PPI)
        "iPad14,1": Spec(ppi: 326, isOled: false, hasDynamicIsland: false, hasNotch: false),
        "iPad14,2": Spec(ppi: 326, isOled: false, hasDynamicIsland: false, hasNotch: false),
        "iPad16,1": Spec(ppi: 326, isOled: false, hasDynamicIsland: false, hasNotch: false),
        "iPad16,2": Spec(ppi: 326, isOled: false, hasDynamicIsland: false, hasNotch: false),

        // iPad Air / standard iPad (264 PPI)
        "iPad13,1": Spec(ppi: 264, isOled: false, hasDynamicIsland: false, hasNotch: false),
        "iPad13,2": Spec(ppi: 264, isOled: false, hasDynamicIsland: false, hasNotch: false),
        "iPad13,16": Spec(ppi: 264, isOled: false, hasDynamicIsland: false, hasNotch: false),
        "iPad13,17": Spec(ppi: 264, isOled: false, hasDynamicIsland: false, hasNotch: false),
        "iPad13,18": Spec(ppi: 264, isOled: false, hasDynamicIsland: false, hasNotch: false),
        "iPad13,19": Spec(ppi: 264, isOled: false, hasDynamicIsland: false, hasNotch: false),
        "iPad14,8": Spec(ppi: 264, isOled: false, hasDynamicIsland: false, hasNotch: false),
        "iPad14,9": Spec(ppi: 264, isOled: false, hasDynamicIsland: false, hasNotch: false),
        "iPad14,10": Spec(ppi: 264, isOled: false, hasDynamicIsland: false, hasNotch: false),
        "iPad14,11": Spec(ppi: 264, isOled: false, hasDynamicIsland: false, hasNotch: false),

        // iPad Pro 11" / 12.9" / 13" (LCD mini-LED & OLED M4)
        "iPad13,4": Spec(ppi: 264, isOled: false, hasDynamicIsland: false, hasNotch: false),
        "iPad13,5": Spec(ppi: 264, isOled: false, hasDynamicIsland: false, hasNotch: false),
        "iPad13,8": Spec(ppi: 264, isOled: false, hasDynamicIsland: false, hasNotch: false),
        "iPad13,9": Spec(ppi: 264, isOled: false, hasDynamicIsland: false, hasNotch: false),
        "iPad14,3": Spec(ppi: 264, isOled: false, hasDynamicIsland: false, hasNotch: false),
        "iPad14,4": Spec(ppi: 264, isOled: false, hasDynamicIsland: false, hasNotch: false),
        "iPad14,5": Spec(ppi: 264, isOled: false, hasDynamicIsland: false, hasNotch: false),
        "iPad14,6": Spec(ppi: 264, isOled: false, hasDynamicIsland: false, hasNotch: false),
        "iPad16,3": Spec(ppi: 264, isOled: true, hasDynamicIsland: false, hasNotch: false),
        "iPad16,4": Spec(ppi: 264, isOled: true, hasDynamicIsland: false, hasNotch: false),
        "iPad16,5": Spec(ppi: 264, isOled: true, hasDynamicIsland: false, hasNotch: false),
        "iPad16,6": Spec(ppi: 264, isOled: true, hasDynamicIsland: false, hasNotch: false),
    ]

    static func hardwareIdentifier() -> String {
        var sysinfo = utsname()
        uname(&sysinfo)
        let mirror = Mirror(reflecting: sysinfo.machine)
        let raw = mirror.children.reduce(into: "") { acc, elem in
            guard let value = elem.value as? Int8, value != 0 else { return }
            acc.append(Character(UnicodeScalar(UInt8(value))))
        }
        return raw.isEmpty ? "iOS-Generic" : raw
    }

    static func current(includeLockScreenClockZone: Bool = true) -> DeviceDisplayMetrics {
        let screen = UIScreen.main
        let bounds = screen.nativeBounds
        let scale = max(1.0, Double(screen.nativeScale))
        let widthPx = max(1, UInt32(bounds.width.rounded()))
        let heightPx = max(1, UInt32(bounds.height.rounded()))
        let identifier = hardwareIdentifier()

        let spec = specs[identifier] ?? fallbackSpec(for: identifier, scale: scale)

        let isPortrait = heightPx >= widthPx
        let isPad = identifier.hasPrefix("iPad")

        // Dynamic Island (~59 pt), Notch (~47 pt), or status bar (~24 pt)
        let hardwareTopPt: Double
        if spec.hasDynamicIsland {
            hardwareTopPt = 59.0
        } else if spec.hasNotch {
            hardwareTopPt = 47.0
        } else {
            hardwareTopPt = 24.0
        }

        // Lock Screen clock + date + widgets band sits below the cutout on iOS 17+
        let topPt: Double
        if includeLockScreenClockZone && isPortrait {
            topPt = isPad ? max(hardwareTopPt, 148.0) : max(hardwareTopPt, 212.0)
        } else {
            topPt = hardwareTopPt
        }

        // Home Indicator & Lock Screen quick-action buttons
        let bottomPt: Double = isPortrait
            ? (spec.hasDynamicIsland || spec.hasNotch || isPad ? 34.0 : 12.0)
            : 21.0

        let safeTopPx = min(UInt32((topPt * scale).rounded()), heightPx / 2)
        let safeBottomPx = min(UInt32((bottomPt * scale).rounded()), heightPx / 6)

        return DeviceDisplayMetrics(
            modelIdentifier: identifier,
            widthPx: widthPx,
            heightPx: heightPx,
            scaleFactor: Float(scale),
            ppi: spec.ppi,
            isOled: spec.isOled,
            safeTopPx: safeTopPx,
            safeRightPx: 0,
            safeBottomPx: safeBottomPx,
            safeLeftPx: 0
        )
    }

    private static func fallbackSpec(for identifier: String, scale: Double) -> Spec {
        if identifier.hasPrefix("iPad") {
            return Spec(ppi: 264, isOled: false, hasDynamicIsland: false, hasNotch: false)
        }
        let estimatedPpi = scale >= 2.9 ? 460.0 : 326.0
        return Spec(
            ppi: estimatedPpi,
            isOled: scale >= 2.9,
            hasDynamicIsland: scale >= 2.9,
            hasNotch: false
        )
    }
}
