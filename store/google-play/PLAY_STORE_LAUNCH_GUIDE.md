# Google Play Store Launch Kit — GridMat (`org.gridmat`)

## Store Listing Copy

- **App Name (<= 30 chars):** `GridMat: Cutting Mat & Calendar`
- **Short Description (<= 80 chars):** `Offline procedural cutting-mat & Swiss calendar live wallpaper engine.`
- **Full Description:**
  > GridMat mathematically synthesizes pixel-perfect cutting-mat and Swiss Typographic Calendar live wallpapers natively for every display size, aspect ratio, cutout, and foldable screen.
  >
  > **100% Offline-First & Zero Tracking**
  > - Zero internet permissions, zero ads, zero accounts, zero analytics.
  > - Zero calendar permissions — perpetual dates are computed purely on-device.
  >
  > **Key Features**
  > - Cutting Mat Mode: pixel-snapped hairlines, metric/imperial rulers, diagonal angle guides, print guides, and soft dimensional shadows (`Window Blinds`, `Botanical Canopy`, `Studio Vignette`, `Diagonal Dappled`).
  > - Swiss Typographic Calendar Mode: Style 1, Style 2, Portrait Mobile (hyphenated month + lock-screen clock safe area), Foldable/Tablet layouts, `Sat–Sun` or `Fri–Sat` weekend rules, and optional Live Today Highlight.
  > - Curated palettes: Classic Craft Green, Matte Charcoal, Warm Studio Cream, Slate Blue, Terracotta, Swiss Vermilion, Forest Green, Obsidian + Vermilion, Pure OLED Black, and custom hex.
  > - Centered frosted glassmorphism live-update preview + automatic cache pruning (zero old wallpaper versions saved).
  > - True 1:1 physical scale calibration using an ISO/IEC 7810 ID-1 card.
  > - Strictly zero-loop event-driven `WallpaperService` (`0%` idle CPU).

- **Category:** Personalization
- **Privacy Policy URL:** `https://github.com/redwan2003-bot/GridWall_MultiVerse/blob/main/docs/PRIVACY_POLICY.md`

## Included Graphics

- **App Icon (512×512):** `store/google-play/icon-512x512.png`
- **Feature Graphic (1024×500):** `store/google-play/feature-graphic-1024x500.png`
- **Phone Screenshots (1080×2400):** `store/google-play/screenshots/phone-1-swiss-vermilion.png`, `phone-2-cutting-mat-green.png`
- **Tablet Screenshot (2560×1600):** `store/google-play/screenshots/tablet-1-hybrid-oled.png`

## Play Console Questionnaire Answers

- **Data Safety:** "Does your app collect or share any of the required user data types?" → **No**.
- **Ads:** **No**, app does not contain ads.
- **App Access:** All functionality available without login/credentials.
- **Content Rating (IARC):** Utility / Personalization → Everyone / PEGI 3.
- **Target Audience:** 13+ (general utility/personalization, not directed at children).
- **Government / Financial / Health / News:** **No** to all.
- **Foreground Service / Special Permissions:** None required (`BIND_WALLPAPER` only).

## Upload Bundle & Signing

- **Release App Bundle:** `releases/android/GridMat-0.1.0-playstore.aab` (`targetSdk = 35`, `minSdk = 29`, 16 KB ELF page-aligned across `arm64-v8a` & `x86_64`, includes `armeabi-v7a`, native symbol table enabled).
- **Upload Keystore Location (local, never committed):** `%USERPROFILE%\.gridmat-keys\gridmat-upload.jks`
- **Back up** `gridmat-upload.jks` and `KEYSTORE_CREDENTIALS_KEEP_SAFE.txt` to a password manager before uploading. Enable **Play App Signing** when creating the release in Play Console.

## Submission Checklist

1. Create app `GridMat` (`org.gridmat`) in Google Play Console.
2. Upload `icon-512x512.png`, `feature-graphic-1024x500.png`, and screenshots.
3. Paste listing copy, privacy policy URL, Data Safety = **No**, Ads = **No**, IARC rating.
4. Create an **Internal Testing** track first, upload `releases/android/GridMat-0.1.0-playstore.aab`, verify install on device, then promote to Closed Testing (14 days / 12 testers for personal accounts) → Production.
