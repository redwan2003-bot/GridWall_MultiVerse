# Apple App Store Launch Kit — GridMat (`org.gridmat.ios`)

## App Store Connect Listing Copy

- **App Name (<= 30 chars):** `GridMat: Mat & Swiss Calendar`
- **Subtitle (<= 30 chars):** `Offline procedural wallpapers`
- **Promotional Text (<= 170 chars):** `Pixel-perfect procedural cutting-mat & Swiss Typographic Calendar wallpapers crafted natively on-device for iPhone and iPad. Zero tracking, zero network.`
- **Keywords (<= 100 chars):** `wallpaper,cutting mat,grid,swiss,calendar,minimal,oled,desk,drafting,ruler,offline,shortcuts`
- **Primary Category:** Utilities (Secondary: Graphics & Design)
- **Privacy Policy URL:** `https://github.com/redwan2003-bot/GridWall_MultiVerse/blob/main/docs/PRIVACY_POLICY.md`
- **Support URL:** `https://github.com/redwan2003-bot/GridWall_MultiVerse/issues`
- **Age Rating:** `4+` (No objectionable content, no web access, no ads)
- **Price:** Free (or your preferred tier)

## Included Graphics

- **App Icon (1024×1024, 24-bit opaque RGB, zero alpha):** `store/apple-app-store/AppIcon-1024x1024.png`
- **iPhone 6.9" Screenshot (1320×2868):** `store/apple-app-store/screenshots/iphone-6.9in-1-swiss-forest.png`
- **iPad 13" Screenshot (2064×2752):** `store/apple-app-store/screenshots/ipad-13in-1-swiss-obsidian.png`

## App Privacy Nutrition Label & Compliance

- **Data Collected:** **Data Not Collected** (matches `mobile/ios/GridMat/PrivacyInfo.xcprivacy`).
- **Tracking:** `NSPrivacyTracking = false`.
- **Required Reason API:** `NSPrivacyAccessedAPICategoryUserDefaults` — Reason `CA92.1` (app-private preferences only).
- **Export Compliance:** `ITSAppUsesNonExemptEncryption = false` (set in `Info.plist`).
- **Photo Library:** `NSPhotoLibraryAddUsageDescription` only (write-only when user taps Save).

## App Review Notes (Paste into App Store Connect)

> GridMat is a 100% offline-first procedural wallpaper generator built in Rust + SwiftUI. It makes zero network requests, collects zero data, and requires no account or login.
>
> **How to test:**
> 1. Launch GridMat and choose a mode (`Cutting Mat`, `Swiss Calendar`, or `Hybrid`), palette, and shadow profile.
> 2. Notice the centered translucent live-update preview card and crisp native rendering tuned for the device's safe areas.
> 3. Optionally tap **Save** to export a wallpaper image to Photos (uses write-only `NSPhotoLibraryAddUsageDescription`).
> 4. In the iOS **Shortcuts** app, search for **GridMat** (`Render Cutting Mat Wallpaper` / `Render Current Wallpaper`) to automate daily midnight calendar wallpaper refreshes via `Set Wallpaper Photo`.

## Building & Submitting Signed `.ipa` (macOS / CI)

1. Push/tag `v0.1.0` — GitHub Actions (`release.yml`) automatically runs `packaging/ios/build_ipa.sh` to generate `GridMat.xcodeproj`, compile `GridMatFFI.xcframework`, and produce `GridMat-0.1.0-ios-unsigned.ipa`.
2. For App Store Connect upload, either:
   - Set repository secret `APPLE_TEAM_ID` in GitHub Actions (with Xcode signing configured) and run `packaging/ios/build_ipa.sh`, **or**
   - On a Mac with Xcode 16+, run:
     ```bash
     bash scripts/build_xcframework.sh
     (cd mobile/ios && xcodegen generate)
     open mobile/ios/GridMat.xcodeproj
     ```
     Select your Apple Developer Team → **Product → Archive → Distribute App → App Store Connect**.
3. Wait for TestFlight processing, install on an iPhone/iPad, verify `Shortcuts` intent + Photos save, then **Submit for Review**.
