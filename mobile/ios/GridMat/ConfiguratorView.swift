import CoreGraphics
import Foundation
import SwiftUI
import UIKit

private enum WallpaperTargetScreen: String, CaseIterable {
    case lockScreen = "Lock Screen"
    case homeScreen = "Home Screen"
    case both = "Lock & Home"
}

struct ConfiguratorView: View {
    @Environment(\.colorScheme) private var colorScheme
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    @State private var palettes: [FfiPaletteInfo] = listCuratedPalettes() + listSwissPalettes()
    @State private var appMode: FfiAppMode = .cuttingMat
    @State private var calendarStyle: FfiCalendarStyle = .auto
    @State private var weekendRule: FfiWeekendRule = .satSun
    @State private var todayHighlight: Bool = false
    @State private var showClock: Bool = false
    @State private var clock24h: Bool = false
    @State private var targetScreen: WallpaperTargetScreen = .lockScreen
    @State private var selectedPaletteId: String = "classic_craft_green"
    @State private var visualMode: FfiVisualMode = .flat
    @State private var shadowProfile: FfiShadowProfile = .windowBlinds
    @State private var grainOpacity: Double = 0.025
    @State private var gridVariant: FfiGridVariant = .lines
    @State private var measurementSystem: FfiMeasurementSystem = .metric
    @State private var alignmentMode: FfiAlignmentMode = .pixelPerfectSymmetric
    @State private var enableOledShift: Bool = true
    @State private var respectClockZone: Bool = true
    @State private var useCalibration: Bool = false
    @State private var cardWidthPx: Double = 1400.0
    @State private var isLowPowerMode: Bool = ProcessInfo.processInfo.isLowPowerModeEnabled
    @State private var previewImage: UIImage?
    @State private var statusMessage: String?
    @State private var showShortcutsWizard: Bool = false
    @State private var showGlassHud: Bool = false
    @State private var lastPreviewHash: Data? = nil

    private var calibratedPpi: Double? {
        try? computeCreditCardPpi(cardWidthPx: cardWidthPx)
    }

    var body: some View {
        NavigationStack {
            ZStack {
                ScrollView {
                    VStack(alignment: .leading, spacing: 20) {
                        previewCard
                        actionButtons
                        modeSection
                        paletteSection
                        lightingSection
                        gridSection
                        oledSection
                        calibrationSection
                        shortcutsWizardBanner
                    }
                    .padding()
                }
                if showGlassHud {
                    centerGlassHud
                        .transition(.opacity.combined(with: .scale(scale: 0.96)))
                }
            }
            .navigationTitle("GridMat")
            .sheet(isPresented: $showShortcutsWizard) {
                ShortcutsSetupWizardView()
            }
            .onReceive(NotificationCenter.default.publisher(for: .NSProcessInfoPowerStateDidChange)) { _ in
                isLowPowerMode = ProcessInfo.processInfo.isLowPowerModeEnabled
            }
            .task(id: renderKey) {
                let isSubsequentUpdate = lastPreviewHash != nil
                await refreshPreview()
                pruneTempFiles()
                if isSubsequentUpdate {
                    withAnimation(.easeInOut(duration: 0.18)) {
                        showGlassHud = true
                    }
                    try? await Task.sleep(nanoseconds: 1_600_000_000)
                    withAnimation(.easeInOut(duration: 0.24)) {
                        showGlassHud = false
                    }
                }
            }
        }
    }

    private var centerGlassHud: some View {
        let active = palettes.first(where: { $0.id == selectedPaletteId })
        return HStack(spacing: 14) {
            Circle()
                .fill(Color(hex: active?.surfaceHex ?? "#1F4A3C"))
                .frame(width: 34, height: 34)
                .overlay(Circle().stroke(Color.white.opacity(0.85), lineWidth: 1.5))
            VStack(alignment: .leading, spacing: 2) {
                Text("GRIDMAT · LIVE UPDATE")
                    .font(.caption2.weight(.semibold))
                    .foregroundStyle(.secondary)
                Text(active?.name ?? selectedPaletteId)
                    .font(.subheadline.weight(.semibold))
                Text("0 old versions kept")
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }
        }
        .padding(.horizontal, 20)
        .padding(.vertical, 14)
        .background(.ultraThinMaterial, in: RoundedRectangle(cornerRadius: 22, style: .continuous))
        .overlay(
            RoundedRectangle(cornerRadius: 22, style: .continuous)
                .stroke(
                    LinearGradient(
                        colors: [Color.white.opacity(0.65), Color.white.opacity(0.16)],
                        startPoint: .topLeading,
                        endPoint: .bottomTrailing
                    ),
                    lineWidth: 1.0
                )
        )
        .allowsHitTesting(false)
    }

    private func pruneTempFiles() {
        let fm = FileManager.default
        let tmpDir = fm.temporaryDirectory
        guard let items = try? fm.contentsOfDirectory(at: tmpDir, includingPropertiesForKeys: nil) else {
            return
        }
        for url in items where url.lastPathComponent.hasPrefix("gridmat-") && url.pathExtension == "png" {
            try? fm.removeItem(at: url)
        }
    }

    private var renderKey: String {
        "\(appMode)|\(calendarStyle)|\(weekendRule)|\(todayHighlight)|\(showClock)|\(clock24h)|\(targetScreen.rawValue)|\(selectedPaletteId)|\(visualMode)|\(shadowProfile)|\(grainOpacity)|\(gridVariant)|\(measurementSystem)|\(alignmentMode)|\(enableOledShift)|\(respectClockZone)|\(useCalibration)|\(cardWidthPx)|\(colorScheme == .dark)|\(reduceMotion)|\(isLowPowerMode)"
    }

    private var modeSection: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text("Mode").font(.headline)
            Picker("Mode", selection: $appMode) {
                Text("Cutting Mat").tag(FfiAppMode.cuttingMat)
                Text("Swiss Calendar").tag(FfiAppMode.swissCalendar)
                Text("Hybrid").tag(FfiAppMode.hybrid)
            }
            .pickerStyle(.segmented)

            if appMode != .cuttingMat {
                Picker("Calendar Style", selection: $calendarStyle) {
                    Text("Auto").tag(FfiCalendarStyle.auto)
                    Text("Style 1").tag(FfiCalendarStyle.style1GeometricCrop)
                    Text("Style 2").tag(FfiCalendarStyle.style2EditorialRuled)
                    Text("Portrait").tag(FfiCalendarStyle.portraitMobile)
                    Text("Foldable").tag(FfiCalendarStyle.foldableTablet)
                }
                .pickerStyle(.menu)

                Picker("Weekend Rule", selection: $weekendRule) {
                    Text("Sat–Sun (International)").tag(FfiWeekendRule.satSun)
                    Text("Fri–Sat (MENA / BD)").tag(FfiWeekendRule.friSat)
                }
                .pickerStyle(.segmented)

                Toggle("Live Today Highlight", isOn: $todayHighlight)
            }

            Toggle("Show Wall Clock", isOn: $showClock)
            if showClock {
                Picker("Clock Format", selection: $clock24h) {
                    Text("12-Hour (AM/PM)").tag(false)
                    Text("24-Hour").tag(true)
                }
                .pickerStyle(.segmented)
            }
        }
    }

    private var previewCard: some View {
        ZStack {
            RoundedRectangle(cornerRadius: 18)
                .fill(Color(red: 0.09, green: 0.10, blue: 0.11))
            if let img = previewImage {
                Image(uiImage: img)
                    .resizable()
                    .scaledToFit()
                    .clipShape(RoundedRectangle(cornerRadius: 18))
            } else {
                ProgressView("Rendering preview…")
                    .tint(.white)
            }
        }
        .aspectRatio(9.0 / 16.0, contentMode: .fit)
        .frame(maxHeight: 360)
        .frame(maxWidth: .infinity)
    }

    private var actionButtons: some View {
        VStack(spacing: 10) {
            VStack(alignment: .leading, spacing: 6) {
                Text("Target Screen")
                    .font(.caption.weight(.semibold))
                    .foregroundStyle(.secondary)
                Picker("Target Screen", selection: $targetScreen) {
                    ForEach(WallpaperTargetScreen.allCases, id: \.self) { option in
                        Text(option.rawValue).tag(option)
                    }
                }
                .pickerStyle(.segmented)
                .onChange(of: targetScreen) { _, next in
                    respectClockZone = (next != .homeScreen)
                }
            }

            Button {
                saveWallpaperToPhotos()
            } label: {
                Label("Save for \(targetScreen.rawValue)", systemImage: "square.and.arrow.down")
                    .frame(maxWidth: .infinity)
            }
            .buttonStyle(.borderedProminent)

            Button {
                showShortcutsWizard = true
            } label: {
                Label("30-Second Shortcuts Automation Wizard", systemImage: "bolt.horizontal")
                    .frame(maxWidth: .infinity)
            }
            .buttonStyle(.bordered)

            if let statusMessage {
                Text(statusMessage)
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }
        }
    }

    private var paletteSection: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text("Palette").font(.headline)
            HStack(spacing: 14) {
                ForEach(palettes, id: \.id) { palette in
                    let isSelected = palette.id == selectedPaletteId
                    Circle()
                        .fill(Color(hex: palette.surfaceHex))
                        .frame(width: 40, height: 40)
                        .overlay(
                            Circle().stroke(isSelected ? Color.accentColor : Color.white.opacity(0.3), lineWidth: isSelected ? 3 : 1)
                        )
                        .onTapGesture {
                            selectedPaletteId = palette.id
                        }
                        .accessibilityLabel(palette.name)
                }
            }
            if let active = palettes.first(where: { $0.id == selectedPaletteId }) {
                Text("\(active.name) · WCAG contrast \(String(format: "%.1f", active.wcagContrastRatio)):1")
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }
        }
    }

    private var lightingSection: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text("Lighting & Surface").font(.headline)
            Picker("Mode", selection: $visualMode) {
                Text("Flat").tag(FfiVisualMode.flat)
                Text("Full Shadow").tag(FfiVisualMode.fullShadow)
            }
            .pickerStyle(.segmented)

            if visualMode == .fullShadow {
                Picker("Shadow Profile", selection: $shadowProfile) {
                    Text("Blinds").tag(FfiShadowProfile.windowBlinds)
                    Text("Canopy").tag(FfiShadowProfile.botanicalCanopy)
                    Text("Vignette").tag(FfiShadowProfile.studioVignette)
                    Text("Dappled").tag(FfiShadowProfile.diagonalDappled)
                }
                .pickerStyle(.segmented)
            }

            VStack(alignment: .leading, spacing: 4) {
                Text("Blue-Noise Grain: \(Int((grainOpacity * 1000).rounded()))‰")
                    .font(.caption)
                Slider(value: $grainOpacity, in: 0.0...0.04, step: 0.002)
            }
        }
    }

    private var gridSection: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text("Grid & Safe Area").font(.headline)
            Picker("Variant", selection: $gridVariant) {
                Text("Lines").tag(FfiGridVariant.lines)
                Text("Crosshairs").tag(FfiGridVariant.crosshairs)
                Text("Dots").tag(FfiGridVariant.dots)
            }
            .pickerStyle(.segmented)

            Picker("Units", selection: $measurementSystem) {
                Text("Metric (cm)").tag(FfiMeasurementSystem.metric)
                Text("Imperial (in)").tag(FfiMeasurementSystem.imperial)
            }
            .pickerStyle(.segmented)

            Picker("Alignment", selection: $alignmentMode) {
                Text("Symmetric").tag(FfiAlignmentMode.pixelPerfectSymmetric)
                Text("1:1 Physical").tag(FfiAlignmentMode.physicalOneToOne)
            }
            .pickerStyle(.segmented)

            Toggle("Reserve Lock Screen Clock Zone", isOn: $respectClockZone)
        }
    }

    private var oledSection: some View {
        VStack(alignment: .leading, spacing: 6) {
            Toggle("OLED Burn-In Shift (±4 px)", isOn: $enableOledShift)
            if reduceMotion || isLowPowerMode {
                Text("Motion automatically paused for Reduce Motion / Low Power Mode.")
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }
        }
    }

    private var calibrationSection: some View {
        VStack(alignment: .leading, spacing: 8) {
            Toggle("Credit-Card 1:1 Calibration (85.60 mm)", isOn: $useCalibration)
            Text("Place an ISO/IEC 7810 ID-1 card along the outline and adjust until edges match.")
                .font(.caption)
                .foregroundStyle(.secondary)
            if useCalibration {
                let metrics = DeviceMetricsTable.current(includeLockScreenClockZone: respectClockZone)
                let previewPt = max(60.0, min(320.0, cardWidthPx / Double(metrics.scaleFactor)))
                RoundedRectangle(cornerRadius: 10)
                    .stroke(Color.primary, lineWidth: 2)
                    .frame(width: previewPt, height: previewPt * (53.98 / 85.60))
                    .frame(maxWidth: .infinity)
                    .padding(.vertical, 6)

                Slider(value: $cardWidthPx, in: 600.0...2200.0, step: 1.0)
                HStack {
                    Text("\(Int(cardWidthPx.rounded())) px")
                    Spacer()
                    if let ppi = calibratedPpi {
                        Text("\(String(format: "%.1f", ppi)) PPI")
                    } else {
                        Text("Outside 40–600 PPI")
                    }
                }
                .font(.caption)
                .foregroundStyle(.secondary)
            }
        }
    }

    private var shortcutsWizardBanner: some View {
        VStack(alignment: .leading, spacing: 6) {
            Text("100% Offline iOS Automation")
                .font(.subheadline.weight(.semibold))
            Text("iOS sandboxing does not allow background apps to mutate your wallpaper directly. GridMat exposes a local AppIntent returning a crisp PNG to Apple Shortcuts.")
                .font(.caption)
                .foregroundStyle(.secondary)
        }
        .padding()
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Color.secondary.opacity(0.12), in: RoundedRectangle(cornerRadius: 12))
    }

    private func buildRequest(preview: Bool) -> (FfiDisplayGeometry, FfiMatConfig, FfiRuntimeState) {
        let metrics = DeviceMetricsTable.current(includeLockScreenClockZone: respectClockZone)
        let scaleDiv = preview ? 2.0 : 1.0
        let widthPx = max(120, UInt32((Double(metrics.widthPx) / scaleDiv).rounded()))
        let heightPx = max(120, UInt32((Double(metrics.heightPx) / scaleDiv).rounded()))
        let display = FfiDisplayGeometry(
            monitorId: "ios-\(metrics.modelIdentifier)",
            widthPx: widthPx,
            heightPx: heightPx,
            scaleFactor: max(0.25, metrics.scaleFactor / Float(scaleDiv)),
            edidWidthMm: metrics.widthMm,
            edidHeightMm: metrics.heightMm,
            safeInsets: FfiSafeInsets(
                top: UInt32((Double(metrics.safeTopPx) / scaleDiv).rounded()),
                right: 0,
                bottom: UInt32((Double(metrics.safeBottomPx) / scaleDiv).rounded()),
                left: 0
            ),
            dpiOverride: metrics.ppi / scaleDiv,
            isOled: metrics.isOled
        )

        var config = defaultMatConfig()
        config.visualMode = visualMode
        config.shadowProfile = shadowProfile
        config.grainOpacity = Float(grainOpacity)
        config.paletteId = selectedPaletteId
        config.lightPaletteId = selectedPaletteId
        config.darkPaletteId = selectedPaletteId
        config.themeMode = .dark
        config.dpiAwareChrome = true
        config.targetCellPx = max(8, UInt32((Double(config.targetCellPx) / scaleDiv).rounded()))
        config.userPaddingPx = UInt32((Double(config.userPaddingPx) / scaleDiv).rounded())
        config.gridVariant = gridVariant
        config.measurementSystem = measurementSystem
        config.alignmentMode = alignmentMode
        config.oledShift = FfiOledShiftConfig(
            enabled: enableOledShift && metrics.isOled,
            maxShiftPx: 4,
            intervalSecs: 1800
        )
        config.creditCardWidthPx = useCalibration ? (cardWidthPx / scaleDiv) : nil
        config.appMode = appMode
        let tzMinutes = max(-720, min(840, TimeZone.current.secondsFromGMT() / 60))
        config.calendar = FfiCalendarConfig(
            style: calendarStyle,
            weekendRule: weekendRule,
            showTodayHighlight: todayHighlight,
            showDateStreamOnTablet: false,
            progressMode: .monthlyRange,
            tzOffsetMinutes: Int32(tzMinutes),
            showClock: showClock,
            clock24h: clock24h
        )

        let runtime = FfiRuntimeState(
            osDarkMode: colorScheme == .dark,
            timestampSecs: UInt64(max(0, Date().timeIntervalSince1970)),
            reducedMotion: reduceMotion,
            lowPowerMode: isLowPowerMode
        )
        return (display, config, runtime)
    }

    private func refreshPreview() async {
        let (display, config, runtime) = buildRequest(preview: true)
        let prevHash = lastPreviewHash
        let rendered = await Task.detached(priority: .userInitiated) { () -> (UIImage, Data)? in
            guard let res = try? renderRgbaIfChanged(
                display: display,
                config: config,
                runtime: runtime,
                lastHash: prevHash
            ), res.status == .rendered,
                  let img = Self.makeImage(fromRgba: res.pixelsOrPng, width: Int(res.widthPx), height: Int(res.heightPx)) else {
                return nil
            }
            return (img, res.stateHash)
        }.value
        if let (img, hash) = rendered {
            previewImage = img
            lastPreviewHash = hash
        }
    }

    private func saveWallpaperToPhotos() {
        let (display, config, runtime) = buildRequest(preview: false)
        Task.detached(priority: .userInitiated) {
            do {
                let res = try renderPngIfChanged(
                    display: display,
                    config: config,
                    runtime: runtime,
                    lastHash: nil
                )
                guard let image = UIImage(data: res.pixelsOrPng) else {
                    await MainActor.run { statusMessage = "Failed to decode rendered PNG." }
                    return
                }
                await MainActor.run {
                    UIImageWriteToSavedPhotosAlbum(image, nil, nil, nil)
                    statusMessage = "Saved \(res.widthPx)×\(res.heightPx) PNG to Photos."
                }
            } catch {
                await MainActor.run { statusMessage = "Render failed: \(error.localizedDescription)" }
            }
        }
    }

    private static func makeImage(fromRgba data: Data, width: Int, height: Int) -> UIImage? {
        guard width > 0, height > 0, data.count == width * height * 4 else { return nil }
        guard let provider = CGDataProvider(data: data as CFData) else { return nil }
        let colorSpace = CGColorSpaceCreateDeviceRGB()
        let bitmapInfo = CGBitmapInfo(rawValue: CGImageAlphaInfo.noneSkipLast.rawValue)
        guard let cgImage = CGImage(
            width: width,
            height: height,
            bitsPerComponent: 8,
            bitsPerPixel: 32,
            bytesPerRow: width * 4,
            space: colorSpace,
            bitmapInfo: bitmapInfo,
            provider: provider,
            decode: nil,
            shouldInterpolate: false,
            intent: .defaultIntent
        ) else {
            return nil
        }
        return UIImage(cgImage: cgImage)
    }
}

private struct ShortcutsSetupWizardView: View {
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            List {
                Section("Step 1 · Open Shortcuts") {
                    Text("Open the Apple Shortcuts app and switch to the Automation tab.")
                }
                Section("Step 2 · Pick Your Trigger") {
                    Text("Tap + and choose Time of Day (00:01 daily for Swiss Calendar), a Focus mode (Work / Sleep), or Appearance change. Select \"Run Immediately\" for zero-tap updates.")
                }
                Section("Step 3 · Add GridMat Action") {
                    Text("Search for \"Render Current Wallpaper (Swiss Calendar)\" or \"Render Cutting Mat\" (provided by GridMat), pick your mode, palette, weekend rule, and lighting.")
                }
                Section("Step 4 · Set Wallpaper Photo") {
                    Text("Add Apple's built-in \"Set Wallpaper Photo\" action below it, pass the output of Render Cutting Mat, and turn off \"Show Preview\" and \"Crop to Subject\".")
                }
            }
            .navigationTitle("30-Second Setup")
            .toolbar {
                ToolbarItem(placement: .confirmationAction) {
                    Button("Done") { dismiss() }
                }
            }
        }
    }
}

private extension Color {
    init(hex: String) {
        let cleaned = hex.trimmingCharacters(in: CharacterSet.alphanumerics.inverted)
        var value: UInt64 = 0
        Scanner(string: cleaned).scanHexInt64(&value)
        let r = Double((value >> 16) & 0xFF) / 255.0
        let g = Double((value >> 8) & 0xFF) / 255.0
        let b = Double(value & 0xFF) / 255.0
        self.init(red: r, green: g, blue: b)
    }
}
