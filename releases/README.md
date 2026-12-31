# GridMat v0.1.0 — Ready-to-Install Releases

All binaries in this directory are reproducible, checksum-verified (`SHA256SUMS.txt`), and 100% offline-first.

## Available Directly in This Folder

| Platform | File | Format / Notes |
| :--- | :--- | :--- |
| **Windows x64** | [`windows/GridMat-Setup-0.1.0-x86_64.exe`](windows/GridMat-Setup-0.1.0-x86_64.exe) | Self-contained GUI & `--silent` installer with Start Menu shortcuts, optional sign-in autostart, and clean uninstaller |
| **Windows x64** | [`windows/GridMat-0.1.0-x86_64.msi`](windows/GridMat-0.1.0-x86_64.msi) | WiX v5 enterprise/per-machine MSI installer |
| **Android (Universal)** | [`android/GridMat-0.1.0-universal.apk`](android/GridMat-0.1.0-universal.apk) | v2+v3 signed APK (`arm64-v8a`, `armeabi-v7a`, `x86_64`), 16 KB page-aligned, zero dangerous permissions |
| **Google Play Store** | [`android/GridMat-0.1.0-playstore.aab`](android/GridMat-0.1.0-playstore.aab) | Signed Android App Bundle (`targetSdk 35`, R8 minified, native symbol table) |

## macOS, iOS & Linux (Automated via GitHub Actions `v0.1.0` Release)

Tagging `v0.1.0` triggers `.github/workflows/release.yml` on native macOS and Linux runners to build and attach:
- **macOS Universal (Apple Silicon + Intel):** `GridMat-0.1.0-macos-universal.dmg` and `GridMat-0.1.0-macos-universal.pkg`
- **iOS 17+:** `GridMat-0.1.0-ios-unsigned.ipa` (or App Store signed `.ipa` when `APPLE_TEAM_ID` secret is set) and `GridMatFFI.xcframework.zip`
- **Linux (`x86_64` & `aarch64`):** `gridmat-linux-<arch>.AppImage` and `gridmat-linux-<arch>.tar.gz`

See [GitHub Releases](https://github.com/redwan2003-bot/GridWall_MultiVerse/releases) for those platform builds, and see [`../store/`](../store/) for the Google Play Store and Apple App Store launch kits.

## Verifying Checksums

```powershell
# Windows (PowerShell)
Get-Content releases\SHA256SUMS.txt | ForEach-Object {
  $hash, $rel = $_ -split '\s+', 2
  $actual = (Get-FileHash (Join-Path releases $rel) -Algorithm SHA256).Hash.ToLower()
  if ($actual -ne $hash) { throw "MISMATCH: $rel" } else { "OK: $rel" }
}
```

```bash
# macOS / Linux
(cd releases && sha256sum -c SHA256SUMS.txt)
```
