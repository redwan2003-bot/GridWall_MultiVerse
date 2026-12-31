import AppIntents
import Foundation
import UniformTypeIdentifiers

@available(iOS 17.0, *)
enum CuttingMatPaletteOption: String, AppEnum {
    case classicCraftGreen = "classic_craft_green"
    case matteCharcoal = "matte_charcoal"
    case warmStudioCream = "warm_studio_cream"
    case draftingSlateBlue = "drafting_slate_blue"
    case terracottaClay = "terracotta_clay"
    case swissVermilion = "swiss_vermilion"
    case swissForestGreen = "swiss_forest_green"
    case swissObsidianAccent = "swiss_obsidian_accent"
    case swissOledBlack = "swiss_oled_black"

    static var typeDisplayRepresentation = TypeDisplayRepresentation(name: "Cutting Mat Palette")

    static var caseDisplayRepresentations: [CuttingMatPaletteOption: DisplayRepresentation] = [
        .classicCraftGreen: "Classic Craft Green",
        .matteCharcoal: "Matte Charcoal",
        .warmStudioCream: "Warm Studio Cream",
        .draftingSlateBlue: "Drafting Slate Blue",
        .terracottaClay: "Terracotta Clay",
        .swissVermilion: "Swiss Vermilion",
        .swissForestGreen: "Swiss Forest Green",
        .swissObsidianAccent: "Obsidian + Vermilion",
        .swissOledBlack: "Pure OLED Black",
    ]
}

@available(iOS 17.0, *)
enum CuttingMatShadowOption: String, AppEnum {
    case flat
    case windowBlinds
    case botanicalCanopy
    case studioVignette
    case diagonalDappled

    static var typeDisplayRepresentation = TypeDisplayRepresentation(name: "Lighting Mode")

    static var caseDisplayRepresentations: [CuttingMatShadowOption: DisplayRepresentation] = [
        .flat: "Flat Precision",
        .windowBlinds: "Window Blinds",
        .botanicalCanopy: "Botanical Canopy",
        .studioVignette: "Studio Vignette",
        .diagonalDappled: "Diagonal Dappled",
    ]
}

/// Exposes offline cutting-mat generation to Apple Shortcuts for Focus, Time-of-Day,
/// and Appearance automations paired with the built-in "Set Wallpaper Photo" action.
@available(iOS 17.0, *)
struct RenderCuttingMatIntent: AppIntent {
    static var title: LocalizedStringResource = "Render Cutting Mat"
    static var description = IntentDescription(
        "Renders a crisp, offline cutting-mat PNG sized exactly for this device's screen and safe areas."
    )
    static var openAppWhenRun: Bool = false

    @Parameter(title: "Palette", default: .classicCraftGreen)
    var palette: CuttingMatPaletteOption

    @Parameter(title: "Lighting Mode", default: .flat)
    var lightingMode: CuttingMatShadowOption

    @Parameter(title: "Respect Lock Screen Clock Zone", default: true)
    var respectClockZone: Bool

    @Parameter(title: "Dark Appearance", default: true)
    var darkMode: Bool

    @Parameter(title: "OLED Burn-In Shift", default: true)
    var enableOledShift: Bool

    @Parameter(title: "1:1 Physical Scale", default: false)
    var physicalOneToOne: Bool

    func perform() async throws -> some IntentResult & ReturnsValue<IntentFile> {
        let includeClockZone = respectClockZone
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
        config.paletteId = palette.rawValue
        config.lightPaletteId = palette.rawValue
        config.darkPaletteId = palette.rawValue
        config.themeMode = .dark
        config.dpiAwareChrome = true
        config.alignmentMode = physicalOneToOne ? .physicalOneToOne : .pixelPerfectSymmetric
        config.oledShift = FfiOledShiftConfig(
            enabled: enableOledShift && metrics.isOled,
            maxShiftPx: 4,
            intervalSecs: 1800
        )

        switch lightingMode {
        case .flat:
            config.visualMode = .flat
        case .windowBlinds:
            config.visualMode = .fullShadow
            config.shadowProfile = .windowBlinds
        case .botanicalCanopy:
            config.visualMode = .fullShadow
            config.shadowProfile = .botanicalCanopy
        case .studioVignette:
            config.visualMode = .fullShadow
            config.shadowProfile = .studioVignette
        case .diagonalDappled:
            config.visualMode = .fullShadow
            config.shadowProfile = .diagonalDappled
        }

        let runtime = FfiRuntimeState(
            osDarkMode: darkMode,
            timestampSecs: UInt64(max(0, Date().timeIntervalSince1970)),
            reducedMotion: false,
            lowPowerMode: ProcessInfo.processInfo.isLowPowerModeEnabled
        )

        // Shortcuts requires an image payload every time this intent runs.
        let rendered = try renderPngIfChanged(
            display: display,
            config: config,
            runtime: runtime,
            lastHash: nil
        )

        let file = IntentFile(
            data: rendered.pixelsOrPng,
            filename: "gridmat-wallpaper.png",
            type: .png
        )
        return .result(value: file)
    }
}

@available(iOS 17.0, *)
struct GridMatShortcuts: AppShortcutsProvider {
    static var appShortcuts: [AppShortcut] {
        AppShortcut(
            intent: RenderCuttingMatIntent(),
            phrases: [
                "Render cutting mat with \(.applicationName)",
                "Update \(.applicationName) wallpaper"
            ],
            shortTitle: "Render Cutting Mat",
            systemImageName: "grid"
        )
        AppShortcut(
            intent: RenderCurrentWallpaperIntent(),
            phrases: [
                "Render calendar wallpaper with \(.applicationName)",
                "Refresh \(.applicationName) calendar"
            ],
            shortTitle: "Render Swiss Calendar",
            systemImageName: "calendar"
        )
    }
}
