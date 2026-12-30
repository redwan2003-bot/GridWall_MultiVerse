---
trigger: model_decision
description: Apply when editing crates/cuttingmat-ffi, mobile/android, or mobile/ios UniFFI bindings, live wallpapers, or Shortcuts integrations.
---

# Mobile Native Wallpaper Rules (Android & iOS)

1. **Android Zero-Loop Rule:** `WallpaperService.Engine` MUST NEVER run a `Choreographer`, `ValueAnimator`, or 60fps loop when static. Redraw strictly on `onSurfaceChanged`, `onDesiredSizeChanged`, `onVisibilityChanged(true)` (only when dirty), `onConfigurationChanged`, and `DisplayManager.DisplayListener` events.
2. **Android Foldable & Cutout Handling:** Query `WindowManager.currentWindowMetrics`, `DisplayMetrics.xdpi/ydpi`, and `WindowInsets.Type.systemBars() | displayCutout()`. Copy raw RGBA8888 pixel bytes directly from UniFFI into `Bitmap` and `SurfaceHolder.lockHardwareCanvas()` with zero PNG encode/decode overhead.
3. **Android Zero Dangerous Permissions:** `AndroidManifest.xml` MUST NOT request `INTERNET`, `READ_EXTERNAL_STORAGE`, `WRITE_EXTERNAL_STORAGE`, or `ACCESS_FINE_LOCATION`. Protect the service with `android:permission="android.permission.BIND_WALLPAPER"` and set `android:exported="false"` on all internal receivers and non-launcher activities.
4. **iOS AppIntents & Shortcuts Contract:** Because iOS sandboxing forbids background wallpaper mutation, expose an `@available(iOS 17.0, *) AppIntent` + `AppShortcutsProvider` returning an `IntentFile` PNG for Apple Shortcuts `Set Wallpaper Photo` automations, paired with a transparent 30-second in-app setup wizard.
5. **Safe FFI Boundary:** Use UniFFI to generate panic-catching wrappers for Kotlin and Swift. Validate all dimensions, strings, and enum fields on the Rust side before invoking `cuttingmat-core`.
