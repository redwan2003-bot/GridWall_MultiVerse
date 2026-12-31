# GridMat Privacy Policy

**Effective Date:** December 31, 2026  
**Applies to:** GridMat for Windows, macOS, Linux, Android (`org.gridmat`), and iOS (`org.gridmat.ios`)

## Summary

GridMat is **100% offline-first**. GridMat does **not** collect, store on external servers, transmit, sell, or share any personal data, analytics, crash telemetry, advertising identifiers, location data, or calendar contents.

## Data Collection & Network Access

- **No network connections:** GridMat contains zero HTTP/network client libraries and requests zero internet permissions on Android or iOS.
- **No accounts or sign-in:** No email, username, or registration is required.
- **No location or GPS:** Analytical solar sync uses only local system time; location permissions are never requested.
- **No calendar access:** GridMat's Swiss Typographic Calendar computes perpetual calendar dates purely mathematically on-device. It never reads your personal calendar or contacts.
- **No tracking or ads:** Zero third-party analytics SDKs, ad SDKs, or cross-app tracking (`NSPrivacyTracking = false`).

## Local Storage

All settings and generated wallpaper files remain strictly on your device:
- **Desktop (Windows / macOS / Linux):** Configuration is stored in your user profile directory; generated wallpaper caches live in a private user-owned cache directory, with previous wallpaper versions automatically pruned.
- **Android:** Preferences are stored in app-private `SharedPreferences` (`android:allowBackup="false"`). Temporary render files are purged after each wallpaper update.
- **iOS:** Preferences are stored in app-private `UserDefaults` (`CA92.1`). Saving a wallpaper image to Photos only occurs when you explicitly tap **Save**.

## Diagnostics

On desktop, optional diagnostic export (`gridmat diag --export`) generates a local file only when manually invoked. Home directory paths, usernames, and raw monitor IDs are automatically redacted/hashed.

## Contact

For privacy questions or security reports, open an advisory or issue at:  
https://github.com/redwan2003-bot/GridWall_MultiVerse/security
