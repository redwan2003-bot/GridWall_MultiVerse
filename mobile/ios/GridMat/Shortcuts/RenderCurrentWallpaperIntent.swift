import AppIntents
import Foundation
import UniformTypeIdentifiers

@available(iOS 17.0, *)
enum GridMatAppModeOption: String, AppEnum {
    case cuttingMat = "cutting_mat"
    case swissCalendar = "swiss_calendar"
    case hybrid = "hybrid"

    static var typeDisplayRepresentation = TypeDisplayRepresentation(name: "GridMat Mode")
    static var caseDisplayRepresentations: [GridMatAppModeOption: DisplayRepresentation] = [
        .cuttingMat: "Cutting Mat",
        .swissCalendar: "Swiss Calendar",
        .hybrid: "Hybrid (Mat + Calendar)",
    ]
}

@available(iOS 17.0, *)
enum GridMatWeekendRuleOption: String, AppEnum {
    case satSun = "sat_sun"
    case friSat = "fri_sat"

    static var typeDisplayRepresentation = TypeDisplayRepresentation(name: "Weekend Rule")
    static var caseDisplayRepresentations: [GridMatWeekendRuleOption: DisplayRepresentation] = [
        .satSun: "Sat–Sun (International)",
        .friSat: "Fri–Sat (MENA / BD)",
    ]
}

/// Designed for iOS Shortcuts Time-of-Day Automation at `00:01` daily or 1st of month.
/// Completely offline: reads only standard device wall-clock time and timezone offset.
@available(iOS 17.0, *)
struct RenderCurrentWallpaperIntent: AppIntent {
    static var title: LocalizedStringResource = "Render Current Wallpaper (Swiss Calendar)"
    static var description = IntentDescription(
        "Renders today's GridMat Cutting Mat or Swiss Typographic Calendar PNG offline for 00:01 Shortcuts automation."
    )
    static var openAppWhenRun: Bool = false

    @Parameter(title: "Mode", default: .swissCalendar)
    var mode: GridMatAppModeOption

    @Parameter(title: "Palette ID", default: "swiss_vermilion")
    var paletteId: String

    @Parameter(title: "Diagonal Dappled Shadow", default: true)
    var dappledShadow: Bool

    @Parameter(title: "Weekend Rule", default: .satSun)
    var weekendRule: GridMatWeekendRuleOption

    @Parameter(title: "Highlight Today", default: false)
    var highlightToday: Bool

    @Parameter(title: "Show Clock", default: false)
    var showClock: Bool

    @Parameter(title: "24-Hour Clock", default: false)
    var clock24h: Bool

    @Parameter(title: "Target Lock Screen Safe Zone", default: true)
    var lockScreenSafeZone: Bool

    func perform() async throws -> some IntentResult & ReturnsValue<IntentFile> {
        let includeClockZone = lockScreenSafeZone
        let metrics = await MainActor.run {
            DeviceMetricsTable.current(includeLockScreenClockZone: includeClockZone)
        }
        let display = FfiDisplayGeometry(
            monitorId: "ios-\(metrics.modelIdentifier)",
            widthPx: metrics.widthPx,
            heightPx: metrics.heightPx,
            scaleFactor: metrics.scaleFactor,
            edidWidthMm: metrics.widthMm,
            edidHeightMm: metrics.heightMm,
            safeInsets: FfiSafeInsets(
                top: metrics.safeTopPx,
                right: metrics.safeRightPx,
                bottom: metrics.safeBottomPx,
                left: metrics.safeLeftPx
            ),
            dpiOverride: metrics.ppi,
            isOled: metrics.isOled
        )

        var config = defaultMatConfig()
        config.paletteId = paletteId
        config.lightPaletteId = paletteId
        config.darkPaletteId = paletteId
        config.themeMode = .dark
        config.dpiAwareChrome = true
        config.visualMode = dappledShadow ? .fullShadow : .flat
        config.shadowProfile = dappledShadow ? .diagonalDappled : .windowBlinds

        switch mode {
        case .cuttingMat: config.appMode = .cuttingMat
        case .swissCalendar: config.appMode = .swissCalendar
        case .hybrid: config.appMode = .hybrid
        }

        let tzMinutes = max(-720, min(840, TimeZone.current.secondsFromGMT() / 60))
        config.calendar = FfiCalendarConfig(
            style: .auto,
            weekendRule: weekendRule == .friSat ? .friSat : .satSun,
            showTodayHighlight: highlightToday,
            showDateStreamOnTablet: false,
            progressMode: .monthlyRange,
            tzOffsetMinutes: Int32(tzMinutes),
            showClock: showClock,
            clock24h: clock24h
        )

        let runtime = FfiRuntimeState(
            osDarkMode: true,
            timestampSecs: UInt64(max(0, Date().timeIntervalSince1970)),
            reducedMotion: false,
            lowPowerMode: ProcessInfo.processInfo.isLowPowerModeEnabled
        )

        let rendered = try renderPngIfChanged(
            display: display,
            config: config,
            runtime: runtime,
            lastHash: nil
        )
        let file = IntentFile(
            data: rendered.pixelsOrPng,
            filename: "gridmat-calendar.png",
            type: .png
        )
        return .result(value: file)
    }
}
