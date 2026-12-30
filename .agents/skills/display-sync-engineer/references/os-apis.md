# Per-OS Display Synchronization Contracts

## Universal State Machine
1. OS listener pushes `DisplayEvent`.
2. 250 ms trailing debounce coalesces burst events (bounded max wait).
3. Full display enumeration builds `Vec<DisplayGeometry>`.
4. Compare `blake3` state hash per monitor; render changed displays in parallel (`rayon`).
5. Atomic write: `tempfile_in(private_cache_dir)` -> `sync_all()` -> `persist()`.
6. Apply wallpaper via OS API; retry transient failures (`500 ms`, `1500 ms`, `3000 ms`).

## Windows 10/11
- Listener: hidden `HWND_MESSAGE` window receiving `WM_DISPLAYCHANGE`, `WM_DPICHANGED`, `WM_SETTINGCHANGE`, `WM_POWERBROADCAST` (`PBT_APMRESUMEAUTOMATIC`), `WM_WTSSESSION_CHANGE` (`WTS_SESSION_UNLOCK`), and registered `TaskbarCreated`.
- Geometry: `EnumDisplayMonitors`, `GetMonitorInfoW` (`rcMonitor` vs `rcWork` taskbar inset), `GetDpiForMonitor`, Registry EDID bytes `21-22` (cm) & DTD bytes `66-68` (mm).
- Apply: COM `IDesktopWallpaper::SetWallpaper(monitor_id, path)` + `SetPosition(DWPOS_CENTER)`.
- Gotchas: Retry `RPC_E_SERVERCALL_RETRYLATER` (`0x8001010A`); re-init COM on `TaskbarCreated`.

## macOS 13+
- Listener: `CGDisplayRegisterReconfigurationCallback`, `NSApplicationDidChangeScreenParametersNotification`, `DistributedNotificationCenter` (`AppleInterfaceThemeChangedNotification`), `NSWorkspace.didWakeNotification`.
- Geometry: `NSScreen.screens` (`frame`, `visibleFrame`, `backingScaleFactor`, `safeAreaInsets` notch), `CGDisplayScreenSize(displayID)` (EDID mm).
- Apply: `NSWorkspace.shared.setDesktopImageURL(_:for:options:)` per `NSScreen`.
- Gotchas: **Cache-busting bug** — alternate `mat_<id>_a.png` / `mat_<id>_b.png` and remove the previous slot file after successful apply.

## Linux (Wayland & X11)
- Detection: `WAYLAND_DISPLAY` + `XDG_CURRENT_DESKTOP`.
- Wayland listener: `wayland-client` `wl_output` (`geometry`, `mode`, `scale`, `done`) + dark-mode check.
- X11 listener: pure-Rust `x11rb` (`randr` feature, zero `unsafe`) with `RRScreenChangeNotifyMask` / `RROutputChangeNotifyMask` + `_NET_WORKAREA`.
- Apply (NO `sh -c`, discrete `Command::args` only, validated canonical paths):
  - GNOME: `gsettings set org.gnome.desktop.background picture-uri` & `picture-uri-dark` + `picture-options centered`
  - wlroots / Sway / Hyprland: `swww img` or `swaybg`
  - KDE Plasma: `plasma-apply-wallpaperimage`
  - X11 fallback: `feh --no-fehbg --bg-center`
