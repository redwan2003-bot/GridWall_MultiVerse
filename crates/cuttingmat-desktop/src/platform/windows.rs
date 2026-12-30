//! Windows display adapter and cross-platform Win32/EDID helper logic.

use cuttingmat_core::SafeInsets;

use crate::sync_engine::{ApplyError, DisplayEvent};

/// Win32 `RECT` mirror with signed virtual-screen coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WinRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

/// `RPC_E_SERVERCALL_RETRYLATER` emitted during shell transitions or Explorer busy states.
pub const RPC_E_SERVERCALL_RETRYLATER: u32 = 0x8001_010A;

/// `RPC_E_CALL_REJECTED` emitted when COM STA rejects a wallpaper call temporarily.
pub const RPC_E_CALL_REJECTED: u32 = 0x8001_0001;

/// `RPC_E_DISCONNECTED` emitted when Explorer restarts after a crash (`TaskbarCreated`).
pub const RPC_E_DISCONNECTED: u32 = 0x8001_0108;

/// `CO_E_SERVER_STOPPED` emitted when the shell COM server terminates unexpectedly.
pub const CO_E_SERVER_STOPPED: u32 = 0x8008_0005;

const EDID_HEADER: [u8; 8] = [0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x00];

/// Computes taskbar safe-area insets from Win32 `rcMonitor` and `rcWork` bounds.
///
/// Correctly handles bottom, top, left, right, and auto-hide taskbars.
pub fn compute_taskbar_insets(rc_monitor: WinRect, rc_work: WinRect) -> SafeInsets {
    let left = rc_work.left.saturating_sub(rc_monitor.left).max(0) as u32;
    let top = rc_work.top.saturating_sub(rc_monitor.top).max(0) as u32;
    let right = rc_monitor.right.saturating_sub(rc_work.right).max(0) as u32;
    let bottom = rc_monitor.bottom.saturating_sub(rc_work.bottom).max(0) as u32;
    SafeInsets {
        top,
        right,
        bottom,
        left,
    }
}

/// Extracts physical panel dimensions `(width_mm, height_mm)` from a raw VESA EDID block.
///
/// Prefers Detailed Timing Descriptor #1 exact millimeter bytes (`66..=68`) when the
/// pixel clock at bytes `54..=55` is non-zero; falls back to basic centimeter bytes `21..=22`.
pub fn parse_edid_physical_mm(edid: &[u8]) -> Option<(f64, f64)> {
    if edid.len() < 128 || edid[..8] != EDID_HEADER {
        return None;
    }

    let pixel_clock = u16::from_le_bytes([edid[54], edid[55]]);
    if pixel_clock != 0 {
        let w_lsb = edid[66] as u16;
        let h_lsb = edid[67] as u16;
        let msb = edid[68] as u16;
        let width_mm = w_lsb | ((msb >> 4) << 8);
        let height_mm = h_lsb | ((msb & 0x0F) << 8);
        if width_mm > 0 && height_mm > 0 {
            return Some((width_mm as f64, height_mm as f64));
        }
    }

    let width_cm = edid[21];
    let height_cm = edid[22];
    if width_cm > 0 && height_cm > 0 {
        return Some((width_cm as f64 * 10.0, height_cm as f64 * 10.0));
    }

    None
}

/// Returns whether a COM `HRESULT` indicates a transient condition eligible for retry backoff.
pub fn is_transient_hresult(hr: u32) -> bool {
    matches!(hr, RPC_E_SERVERCALL_RETRYLATER | RPC_E_CALL_REJECTED)
}

/// Returns whether a COM `HRESULT` indicates the Explorer COM server must be re-initialized.
pub fn is_reinit_hresult(hr: u32) -> bool {
    matches!(hr, RPC_E_DISCONNECTED | CO_E_SERVER_STOPPED)
}

/// Returns the mandatory Windows `IDesktopWallpaper` positioning policy for 1:1 mapping.
pub fn wallpaper_position_policy() -> &'static str {
    "DWPOS_CENTER"
}

/// Stateful Windows helper coordinating `TaskbarCreated` COM re-initialization and HRESULT triage.
#[derive(Debug, Default)]
pub struct Win32SyncHelper {
    com_needs_reinit: bool,
}

impl Win32SyncHelper {
    /// Creates a new helper instance.
    pub fn new() -> Self {
        Self::default()
    }

    /// Handles the registered `TaskbarCreated` broadcast emitted after Explorer restarts.
    pub fn handle_taskbar_created(&mut self) -> DisplayEvent {
        self.com_needs_reinit = true;
        DisplayEvent::ForceReapply
    }

    /// Consumes and returns whether `IDesktopWallpaper` COM must be re-initialized.
    pub fn take_com_reinit_needed(&mut self) -> bool {
        let needed = self.com_needs_reinit;
        self.com_needs_reinit = false;
        needed
    }

    /// Translates a failed COM `HRESULT` into an [`ApplyError`] with retry/re-init flags.
    pub fn classify_hresult(&mut self, hr: u32) -> ApplyError {
        let transient = is_transient_hresult(hr);
        let needs_reinit = is_reinit_hresult(hr);
        if needs_reinit {
            self.com_needs_reinit = true;
        }
        ApplyError {
            message: format!("IDesktopWallpaper COM error HRESULT 0x{hr:08X}"),
            transient,
            needs_reinit,
        }
    }
}

#[cfg(target_os = "windows")]
pub mod native {
    use std::ffi::c_void;
    use std::path::Path;
    use std::ptr;
    use std::sync::{mpsc, Mutex, OnceLock};

    use cuttingmat_core::DisplayGeometry;

    use super::{compute_taskbar_insets, Win32SyncHelper, WinRect};
    use crate::sync_engine::{
        ApplyError, DisplayEvent, DisplayProvider, SyncError, WallpaperApplier,
    };

    const HWND_MESSAGE: isize = -3;
    const WM_DISPLAYCHANGE: u32 = 0x007E;
    const WM_DPICHANGED: u32 = 0x02E0;
    const WM_SETTINGCHANGE: u32 = 0x001A;
    const WM_POWERBROADCAST: u32 = 0x0218;
    const PBT_APMRESUMEAUTOMATIC: usize = 0x0012;
    const WM_WTSSESSION_CHANGE: u32 = 0x02B1;
    const WTS_SESSION_UNLOCK: usize = 0x0008;
    const DWPOS_CENTER: i32 = 0;
    const COINIT_APARTMENTTHREADED: u32 = 0x2;
    const CLSCTX_ALL: u32 = 0x17;
    const MDT_EFFECTIVE_DPI: i32 = 0;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Guid {
        data1: u32,
        data2: u16,
        data3: u16,
        data4: [u8; 8],
    }

    const CLSID_DESKTOP_WALLPAPER: Guid = Guid {
        data1: 0xC2CF_3110,
        data2: 0x460E,
        data3: 0x4FC1,
        data4: [0xB9, 0xD0, 0x8A, 0x1C, 0x0C, 0x9C, 0xC4, 0xBD],
    };

    const IID_IDESKTOP_WALLPAPER: Guid = Guid {
        data1: 0xB92B_56A9,
        data2: 0x8B55,
        data3: 0x4E14,
        data4: [0x9A, 0x89, 0x01, 0x99, 0xBB, 0xB6, 0xF9, 0x3B],
    };

    #[repr(C)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[repr(C)]
    struct MonitorInfoExW {
        cb_size: u32,
        rc_monitor: Rect,
        rc_work: Rect,
        dw_flags: u32,
        sz_device: [u16; 32],
    }

    #[repr(C)]
    struct Msg {
        hwnd: isize,
        message: u32,
        w_param: usize,
        l_param: isize,
        time: u32,
        pt_x: i32,
        pt_y: i32,
    }

    #[repr(C)]
    struct WndClassW {
        style: u32,
        lpfn_wnd_proc: extern "system" fn(isize, u32, usize, isize) -> isize,
        cb_cls_extra: i32,
        cb_wnd_extra: i32,
        h_instance: isize,
        h_icon: isize,
        h_cursor: isize,
        hbr_background: isize,
        lpsz_menu_name: *const u16,
        lpsz_class_name: *const u16,
    }

    #[repr(C)]
    struct IDesktopWallpaperVtbl {
        query_interface: usize,
        add_ref: usize,
        release: unsafe extern "system" fn(*mut IDesktopWallpaper) -> u32,
        set_wallpaper:
            unsafe extern "system" fn(*mut IDesktopWallpaper, *const u16, *const u16) -> i32,
        get_wallpaper: usize,
        get_monitor_device_path_at: usize,
        get_monitor_device_path_count: usize,
        get_monitor_rect: usize,
        set_background_color: usize,
        get_background_color: usize,
        set_position: unsafe extern "system" fn(*mut IDesktopWallpaper, i32) -> i32,
    }

    #[repr(C)]
    struct IDesktopWallpaper {
        lp_vtbl: *const IDesktopWallpaperVtbl,
    }

    #[link(name = "user32")]
    extern "system" {
        fn RegisterClassW(wc: *const WndClassW) -> u16;
        fn CreateWindowExW(
            ex_style: u32,
            class_name: *const u16,
            window_name: *const u16,
            style: u32,
            x: i32,
            y: i32,
            w: i32,
            h: i32,
            parent: isize,
            menu: isize,
            instance: isize,
            param: *mut c_void,
        ) -> isize;
        fn DefWindowProcW(hwnd: isize, msg: u32, w_param: usize, l_param: isize) -> isize;
        fn GetMessageW(msg: *mut Msg, hwnd: isize, min: u32, max: u32) -> i32;
        fn TranslateMessage(msg: *const Msg) -> i32;
        fn DispatchMessageW(msg: *const Msg) -> isize;
        fn RegisterWindowMessageW(name: *const u16) -> u32;
        fn EnumDisplayMonitors(
            hdc: isize,
            clip: *const Rect,
            proc: extern "system" fn(isize, isize, *mut Rect, isize) -> i32,
            data: isize,
        ) -> i32;
        fn GetMonitorInfoW(monitor: isize, info: *mut MonitorInfoExW) -> i32;
    }

    #[link(name = "shcore")]
    extern "system" {
        fn GetDpiForMonitor(monitor: isize, dpi_type: i32, dpi_x: *mut u32, dpi_y: *mut u32)
            -> i32;
    }

    #[link(name = "ole32")]
    extern "system" {
        fn CoInitializeEx(reserved: *mut c_void, co_init: u32) -> i32;
        fn CoCreateInstance(
            rclsid: *const Guid,
            outer: *mut c_void,
            cls_ctx: u32,
            riid: *const Guid,
            ppv: *mut *mut c_void,
        ) -> i32;
    }

    static WIN_TX: OnceLock<Mutex<Option<(mpsc::Sender<DisplayEvent>, u32)>>> = OnceLock::new();

    extern "system" fn wnd_proc(hwnd: isize, msg: u32, w_param: usize, l_param: isize) -> isize {
        if let Some(lock) = WIN_TX.get() {
            if let Ok(guard) = lock.lock() {
                if let Some((tx, taskbar_created_msg)) = guard.as_ref() {
                    let event = if *taskbar_created_msg != 0 && msg == *taskbar_created_msg {
                        Some(DisplayEvent::ForceReapply)
                    } else {
                        match msg {
                            WM_DISPLAYCHANGE | WM_DPICHANGED => Some(DisplayEvent::DisplayChanged),
                            WM_SETTINGCHANGE => Some(DisplayEvent::ThemeChanged),
                            WM_POWERBROADCAST if w_param == PBT_APMRESUMEAUTOMATIC => {
                                Some(DisplayEvent::WakeFromSleep)
                            }
                            WM_WTSSESSION_CHANGE if w_param == WTS_SESSION_UNLOCK => {
                                Some(DisplayEvent::SessionUnlocked)
                            }
                            _ => None,
                        }
                    };
                    if let Some(ev) = event {
                        let _ = tx.send(ev);
                    }
                }
            }
        }
        // SAFETY: Forwards unhandled messages to Win32 default window procedure.
        unsafe { DefWindowProcW(hwnd, msg, w_param, l_param) }
    }

    /// Spawns a hidden `HWND_MESSAGE` window blocking on `GetMessageW` (`0.0%` idle CPU).
    pub fn spawn_windows_listener(tx: mpsc::Sender<DisplayEvent>) -> Result<(), SyncError> {
        let taskbar_msg_name: Vec<u16> = "TaskbarCreated\0".encode_utf16().collect();
        // SAFETY: `taskbar_msg_name` is a valid NUL-terminated UTF-16 string.
        let taskbar_created_msg = unsafe { RegisterWindowMessageW(taskbar_msg_name.as_ptr()) };

        let cell = WIN_TX.get_or_init(|| Mutex::new(None));
        *cell
            .lock()
            .map_err(|_| SyncError::EnumerationFailed("Win32 listener lock poisoned".into()))? =
            Some((tx, taskbar_created_msg));

        std::thread::Builder::new()
            .name("gridmat-win32-listener".to_string())
            .spawn(move || {
                let class_name: Vec<u16> = "GridMatMsgWnd\0".encode_utf16().collect();
                let wc = WndClassW {
                    style: 0,
                    lpfn_wnd_proc: wnd_proc,
                    cb_cls_extra: 0,
                    cb_wnd_extra: 0,
                    h_instance: 0,
                    h_icon: 0,
                    h_cursor: 0,
                    hbr_background: 0,
                    lpsz_menu_name: ptr::null(),
                    lpsz_class_name: class_name.as_ptr(),
                };
                // SAFETY: `wc` and `class_name` remain valid for the duration of registration and
                // message-only window creation; message loop exits when `GetMessageW <= 0`.
                unsafe {
                    RegisterClassW(&wc);
                    let hwnd = CreateWindowExW(
                        0,
                        class_name.as_ptr(),
                        class_name.as_ptr(),
                        0,
                        0,
                        0,
                        0,
                        0,
                        HWND_MESSAGE,
                        0,
                        0,
                        ptr::null_mut(),
                    );
                    if hwnd == 0 {
                        return;
                    }
                    let mut msg = Msg {
                        hwnd: 0,
                        message: 0,
                        w_param: 0,
                        l_param: 0,
                        time: 0,
                        pt_x: 0,
                        pt_y: 0,
                    };
                    while GetMessageW(&mut msg, 0, 0, 0) > 0 {
                        TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }
            })
            .map_err(|e| SyncError::EnumerationFailed(format!("spawn Win32 thread failed: {e}")))?;
        Ok(())
    }

    extern "system" fn enum_monitor_cb(
        hmonitor: isize,
        _hdc: isize,
        _rect: *mut Rect,
        lparam: isize,
    ) -> i32 {
        // SAFETY: `lparam` points to the stack-local `Vec<DisplayGeometry>` inside
        // `enumerate_windows_displays`, which stays alive for the synchronous callback call.
        let list = unsafe { &mut *(lparam as *mut Vec<DisplayGeometry>) };
        let mut info = MonitorInfoExW {
            cb_size: std::mem::size_of::<MonitorInfoExW>() as u32,
            rc_monitor: Rect {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            },
            rc_work: Rect {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            },
            dw_flags: 0,
            sz_device: [0u16; 32],
        };
        // SAFETY: `info.cb_size` is set to the exact struct size and `hmonitor` is valid.
        if unsafe { GetMonitorInfoW(hmonitor, &mut info) } == 0 {
            return 1;
        }
        let mut dpi_x = 96u32;
        let mut dpi_y = 96u32;
        // SAFETY: Output pointers refer to initialized stack locals.
        let _ = unsafe { GetDpiForMonitor(hmonitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) };
        let dev_len = info
            .sz_device
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(info.sz_device.len());
        let name = String::from_utf16_lossy(&info.sz_device[..dev_len]);
        let width_px = (info.rc_monitor.right - info.rc_monitor.left).max(1) as u32;
        let height_px = (info.rc_monitor.bottom - info.rc_monitor.top).max(1) as u32;
        let safe_insets = compute_taskbar_insets(
            WinRect {
                left: info.rc_monitor.left,
                top: info.rc_monitor.top,
                right: info.rc_monitor.right,
                bottom: info.rc_monitor.bottom,
            },
            WinRect {
                left: info.rc_work.left,
                top: info.rc_work.top,
                right: info.rc_work.right,
                bottom: info.rc_work.bottom,
            },
        );
        list.push(DisplayGeometry {
            monitor_id: name.replace('\\', "_"),
            width_px,
            height_px,
            scale_factor: (dpi_x as f32 / 96.0).clamp(0.5, 8.0),
            edid_width_mm: None,
            edid_height_mm: None,
            safe_insets,
            dpi_override: None,
            is_oled: false,
        });
        1
    }

    /// Enumerates monitors via `EnumDisplayMonitors`, `GetMonitorInfoW`, and `GetDpiForMonitor`.
    pub fn enumerate_windows_displays() -> Result<Vec<DisplayGeometry>, SyncError> {
        let mut list: Vec<DisplayGeometry> = Vec::new();
        // SAFETY: Synchronous callback writes only into `list` while this frame is active.
        unsafe {
            EnumDisplayMonitors(
                0,
                ptr::null(),
                enum_monitor_cb,
                (&mut list as *mut Vec<DisplayGeometry>) as isize,
            );
        }
        Ok(list)
    }

    /// Windows [`DisplayProvider`].
    #[derive(Debug, Default)]
    pub struct WindowsDisplayProvider;

    impl DisplayProvider for WindowsDisplayProvider {
        fn enumerate(&mut self) -> Result<Vec<DisplayGeometry>, SyncError> {
            enumerate_windows_displays()
        }
    }

    /// Windows COM `IDesktopWallpaper` applier enforcing `DWPOS_CENTER` and Explorer re-init.
    #[derive(Debug, Default)]
    pub struct WindowsWallpaperApplier {
        helper: Win32SyncHelper,
        wallpaper: *mut IDesktopWallpaper,
    }

    // SAFETY: `WindowsWallpaperApplier` is owned exclusively by the single sync engine thread
    // and never shared concurrently across threads.
    unsafe impl Send for WindowsWallpaperApplier {}

    impl Drop for WindowsWallpaperApplier {
        fn drop(&mut self) {
            if !self.wallpaper.is_null() {
                // SAFETY: `self.wallpaper` was returned by `CoCreateInstance` with refcount >= 1.
                unsafe {
                    ((*(*self.wallpaper).lp_vtbl).release)(self.wallpaper);
                }
                self.wallpaper = ptr::null_mut();
            }
        }
    }

    impl WindowsWallpaperApplier {
        fn ensure_com(&mut self) -> Result<*mut IDesktopWallpaper, ApplyError> {
            if self.helper.take_com_reinit_needed() && !self.wallpaper.is_null() {
                // SAFETY: Releases stale proxy after Explorer restart (`TaskbarCreated`).
                unsafe {
                    ((*(*self.wallpaper).lp_vtbl).release)(self.wallpaper);
                }
                self.wallpaper = ptr::null_mut();
            }
            if !self.wallpaper.is_null() {
                return Ok(self.wallpaper);
            }
            let mut ptr_out: *mut c_void = ptr::null_mut();
            // SAFETY: Initializes COM apartment and requests `CLSID_DesktopWallpaper`.
            let hr = unsafe {
                let _ = CoInitializeEx(ptr::null_mut(), COINIT_APARTMENTTHREADED);
                CoCreateInstance(
                    &CLSID_DESKTOP_WALLPAPER,
                    ptr::null_mut(),
                    CLSCTX_ALL,
                    &IID_IDESKTOP_WALLPAPER,
                    &mut ptr_out,
                )
            };
            if hr < 0 || ptr_out.is_null() {
                return Err(self.helper.classify_hresult(hr as u32));
            }
            self.wallpaper = ptr_out.cast();
            Ok(self.wallpaper)
        }
    }

    impl WallpaperApplier for WindowsWallpaperApplier {
        fn apply(
            &mut self,
            _monitor_id: &str,
            image_path: &Path,
            _display: &DisplayGeometry,
        ) -> Result<(), ApplyError> {
            let wp = self.ensure_com()?;
            let mut wide_path: Vec<u16> = image_path.to_string_lossy().encode_utf16().collect();
            wide_path.push(0);

            // SAFETY: `wp` is a live `IDesktopWallpaper` COM interface and `wide_path` is a valid
            // NUL-terminated UTF-16 buffer for the duration of `set_wallpaper`.
            let hr_pos = unsafe { ((*(*wp).lp_vtbl).set_position)(wp, DWPOS_CENTER) };
            if hr_pos < 0 {
                return Err(self.helper.classify_hresult(hr_pos as u32));
            }
            // SAFETY: `wp` is a valid non-null `IDesktopWallpaper` proxy and `wide_path` is a live
            // NUL-terminated UTF-16 buffer for the duration of `set_wallpaper`.
            let hr_set =
                unsafe { ((*(*wp).lp_vtbl).set_wallpaper)(wp, ptr::null(), wide_path.as_ptr()) };
            if hr_set < 0 {
                return Err(self.helper.classify_hresult(hr_set as u32));
            }
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_taskbar_insets_for_all_four_edges_and_autohide() {
        let mon = WinRect {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        };
        assert_eq!(
            compute_taskbar_insets(
                mon,
                WinRect {
                    left: 0,
                    top: 0,
                    right: 1920,
                    bottom: 1032
                }
            ),
            SafeInsets {
                top: 0,
                right: 0,
                bottom: 48,
                left: 0
            }
        );
        assert_eq!(
            compute_taskbar_insets(
                mon,
                WinRect {
                    left: 0,
                    top: 40,
                    right: 1920,
                    bottom: 1080
                }
            ),
            SafeInsets {
                top: 40,
                right: 0,
                bottom: 0,
                left: 0
            }
        );
        assert_eq!(
            compute_taskbar_insets(
                mon,
                WinRect {
                    left: 64,
                    top: 0,
                    right: 1920,
                    bottom: 1080
                }
            ),
            SafeInsets {
                top: 0,
                right: 0,
                bottom: 0,
                left: 64
            }
        );
        assert_eq!(
            compute_taskbar_insets(
                mon,
                WinRect {
                    left: 0,
                    top: 0,
                    right: 1856,
                    bottom: 1080
                }
            ),
            SafeInsets {
                top: 0,
                right: 64,
                bottom: 0,
                left: 0
            }
        );
        // Auto-hide taskbar leaves work area equal to monitor bounds.
        assert_eq!(compute_taskbar_insets(mon, mon), SafeInsets::default());
    }

    #[test]
    fn parses_edid_dtd_mm_and_basic_cm_fallback() {
        let mut edid = [0u8; 128];
        edid[..8].copy_from_slice(&EDID_HEADER);
        edid[21] = 60; // 600 mm fallback
        edid[22] = 34; // 340 mm fallback

        // Without DTD pixel clock, falls back to cm * 10.
        assert_eq!(parse_edid_physical_mm(&edid), Some((600.0, 340.0)));

        // Populate DTD #1 exact size: 597 mm x 336 mm.
        // 597 = 0x255 -> lsb = 0x55, msb = 0x2
        // 336 = 0x150 -> lsb = 0x50, msb = 0x1
        edid[54] = 0x02;
        edid[55] = 0x3A;
        edid[66] = 0x55;
        edid[67] = 0x50;
        edid[68] = (0x2 << 4) | 0x1;
        assert_eq!(parse_edid_physical_mm(&edid), Some((597.0, 336.0)));

        // Bad header rejected.
        edid[0] = 0xFF;
        assert_eq!(parse_edid_physical_mm(&edid), None);
    }

    #[test]
    fn classifies_transient_hresults_policy_and_taskbar_created() {
        assert!(is_transient_hresult(RPC_E_SERVERCALL_RETRYLATER));
        assert!(is_transient_hresult(RPC_E_CALL_REJECTED));
        assert!(!is_transient_hresult(0x8007_0005)); // E_ACCESSDENIED
        assert_eq!(wallpaper_position_policy(), "DWPOS_CENTER");

        let mut helper = Win32SyncHelper::new();
        assert!(!helper.take_com_reinit_needed());
        assert_eq!(helper.handle_taskbar_created(), DisplayEvent::ForceReapply);
        assert!(helper.take_com_reinit_needed());
        assert!(!helper.take_com_reinit_needed());

        let err = helper.classify_hresult(RPC_E_DISCONNECTED);
        assert!(err.needs_reinit);
        assert!(!err.transient);
        assert!(helper.take_com_reinit_needed());
    }
}
