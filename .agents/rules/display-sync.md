---
trigger: model_decision
description: Apply when implementing OS display listeners, debounce state machines, cache writers, tray daemons, or wallpaper setters in crates/cuttingmat-desktop.
---

# Display Sync Engine Rules (`cuttingmat-desktop`)

1. **Zero Polling Loops:** Block on OS-native event notifications (`HWND_MESSAGE` / `WM_DISPLAYCHANGE`, macOS `CGDisplayRegisterReconfigurationCallback`, Wayland `wl_output`, X11 RandR `RRScreenChangeNotifyMask`). Idle CPU must remain `0.0%`.
2. **250 ms Trailing Debounce:** Coalesce burst display events (docking stations emit 3–8 events over 100–200 ms) into a single reconciliation pass using a 250 ms trailing debounce window (with a bounded max delay).
3. **`blake3` State Short-Circuiting:** Re-enumerate active displays and skip rendering/writing any monitor whose `blake3` state hash matches `last_applied_hashes` (unless a compositor/Explorer restart mandates re-application).
4. **Atomic Private Cache Writes:** Write exclusively into user-owned `0700` private cache directories (never `/tmp`) via `NamedTempFile::new_in(cache_dir)` -> `sync_all()` -> atomic `persist()`. Reject symlinks and TOCTOU targets.
5. **Per-OS Invariants:**
   - **Windows:** Always apply `IDesktopWallpaper::SetPosition(DWPOS_CENTER)` for 1:1 unscaled mapping. Re-initialize COM on `TaskbarCreated`.
   - **macOS:** Always rotate filenames per monitor (`mat_<id>_a.png` / `mat_<id>_b.png`) to bypass the `NSWorkspace.setDesktopImageURL` identical-URL caching bug, and delete the previous slot file after successful apply.
   - **Linux:** Detect Wayland vs X11 cleanly via `WAYLAND_DISPLAY` + `XDG_CURRENT_DESKTOP`. Never call `sh -c`; use discrete `Command::args` arrays with validated canonical paths.
6. **Retry Backoff:** On transient OS wallpaper API errors (such as `RPC_E_SERVERCALL_RETRYLATER`), retry up to 3 times with exponential backoff: `500 ms`, `1500 ms`, `3000 ms`.
7. **Idle RAM Budget:** Resident tray daemon must NOT initialize `eframe`/OpenGL/Mesa. Spawn the settings configurator as an on-demand child process so idle daemon RSS stays `< 20 MB`.
