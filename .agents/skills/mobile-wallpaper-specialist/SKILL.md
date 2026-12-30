---
name: mobile-wallpaper-specialist
description: Use when building UniFFI bindings in crates/cuttingmat-ffi, the Android zero-loop WallpaperService and Jetpack Compose UI in mobile/android, or the iOS SwiftUI configurator and AppIntents Shortcuts bridge in mobile/ios.
---

# Mobile Wallpaper Specialist

Build and validate `crates/cuttingmat-ffi`, `mobile/android`, and `mobile/ios` with zero unnecessary permissions and zero idle battery drain.

## Procedures

1. **Follow FFI Contract:** Keep bindings aligned with [uniffi-contract.udl](./references/uniffi-contract.udl) and use panic-safe UniFFI wrappers.
2. **Android Rules:** Strictly event-driven `WallpaperService.Engine` (no `Choreographer` loop), direct RGBA8888 `Bitmap` copy, `DisplayManager.DisplayListener` foldable handling, `BIND_WALLPAPER`, `exported="false"` internal components, and zero dangerous permissions (`INTERNET`, storage, location banned).
3. **iOS Rules:** Provide `AppIntents` + `AppShortcutsProvider` (`Set Wallpaper Photo` automation) and a guided 30-second Shortcuts setup wizard.
4. **Build XCFramework / Bindings:** Run [build_xcframework.sh](./scripts/build_xcframework.sh) (uses host bindings check on Linux, full XCFramework on macOS).
