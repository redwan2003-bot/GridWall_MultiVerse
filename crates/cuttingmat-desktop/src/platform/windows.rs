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

/// `SPI_SETWORKAREA` sent via `WM_SETTINGCHANGE` when taskbar position/size/auto-hide changes.
pub const SPI_SETWORKAREA: usize = 0x002F;

const EDID_HEADER: [u8; 8] = [0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x00];

/// Classifies `WM_SETTINGCHANGE` `wParam` into work-area geometry change vs. theme change.
pub fn classify_wm_settingchange(w_param: usize) -> DisplayEvent {
    if w_param == SPI_SETWORKAREA {
        DisplayEvent::DisplayChanged
    } else {
        DisplayEvent::ThemeChanged
    }
}

/// Decodes `HKCU\...\Personalize\AppsUseLightTheme` (`0` = Dark, non-zero = Light).
pub fn decode_apps_use_light_theme(dword: Option<u32>) -> bool {
    dword.map(|v| v == 0).unwrap_or(true)
}

/// Extracts the HKLM `DISPLAY\<HwId>\<InstanceId>\Device Parameters` subkey from a
/// Win32 `DISPLAY_DEVICEW.DeviceID` interface string (`\\?\DISPLAY#<HwId>#<Instance>#{guid}`).
pub fn extract_display_reg_subkey(device_interface_id: &str) -> Option<String> {
    let prefix = r"\\?\DISPLAY#";
    if device_interface_id.len() <= prefix.len()
        || !device_interface_id[..prefix.len()].eq_ignore_ascii_case(prefix)
    {
        return None;
    }
    let rest = &device_interface_id[prefix.len()..];
    let mut parts = rest.split('#');
    let hw_id = parts.next()?;
    let instance_id = parts.next()?;

    let is_safe_segment = |s: &str| {
        !s.is_empty()
            && s.len() <= 128
            && !s.contains("..")
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'&' | b'.'))
    };

    if !is_safe_segment(hw_id) || !is_safe_segment(instance_id) {
        return None;
    }
    Some(format!(
        r"SYSTEM\CurrentControlSet\Enum\DISPLAY\{hw_id}\{instance_id}\Device Parameters"
    ))
}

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

/// Decodes a Win32 `GetTimeZoneInformation` result into local UTC offset minutes (`-720..=840`).
///
/// Windows expresses `Bias` as `UTC = local + Bias`, so positive UTC offsets (e.g. Dhaka `+06:00`)
/// carry negative `Bias` (`-360`). Returns `0` when `rc == TIME_ZONE_ID_INVALID`.
pub fn decode_win32_tzi_offset_minutes(rc: u32, bias: i32, std_bias: i32, dst_bias: i32) -> i32 {
    const TIME_ZONE_ID_INVALID: u32 = 0xFFFF_FFFF;
    if rc == TIME_ZONE_ID_INVALID {
        return 0;
    }
    let season = match rc {
        1 => std_bias,
        2 => dst_bias,
        _ => 0,
    };
    (-(bias.saturating_add(season))).clamp(-720, 840)
}

#[cfg(target_os = "windows")]
pub mod native {
    use std::collections::HashMap;
    use std::ffi::c_void;
    use std::path::Path;
    use std::ptr;
    use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU64, Ordering};
    use std::sync::{mpsc, Mutex, Once, OnceLock};
    use std::thread::JoinHandle;

    use cuttingmat_core::DisplayGeometry;

    use super::{
        classify_wm_settingchange, compute_taskbar_insets, decode_apps_use_light_theme,
        decode_win32_tzi_offset_minutes, extract_display_reg_subkey, parse_edid_physical_mm,
        Win32SyncHelper, WinRect,
    };
    use crate::sync_engine::{
        ApplyError, DisplayEvent, DisplayProvider, SyncError, WallpaperApplier,
    };

    const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
    const WS_EX_NOACTIVATE: u32 = 0x0800_0000;
    const WS_EX_TOPMOST: u32 = 0x0000_0008;
    const WS_EX_TRANSPARENT: u32 = 0x0000_0020;
    const WS_EX_LAYERED: u32 = 0x0008_0000;
    const WS_POPUP: u32 = 0x8000_0000;
    const SW_SHOWNOACTIVATE: i32 = 4;
    const HWND_BROADCAST: isize = 0xFFFF;
    const PM_REMOVE: u32 = 0x0001;
    const SM_CXSCREEN: i32 = 0;
    const SM_CYSCREEN: i32 = 1;
    const ULW_ALPHA: u32 = 0x0000_0002;
    const AC_SRC_OVER: u8 = 0;
    const AC_SRC_ALPHA: u8 = 1;
    const DIB_RGB_COLORS: u32 = 0;
    const BI_RGB: u32 = 0;
    const FILE_NOTIFY_CHANGE_CONFIG: u32 = 0x0019; // FILE_NAME | SIZE | LAST_WRITE
    const INVALID_HANDLE_VALUE: isize = -1;
    const DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2: isize = -4;
    const WM_DESTROY: u32 = 0x0002;
    const WM_CLOSE: u32 = 0x0010;
    const WM_DISPLAYCHANGE: u32 = 0x007E;
    const WM_TIMECHANGE: u32 = 0x001E;
    const WM_DPICHANGED: u32 = 0x02E0;
    const WM_SETTINGCHANGE: u32 = 0x001A;
    const WM_POWERBROADCAST: u32 = 0x0218;
    const PBT_APMRESUMEAUTOMATIC: usize = 0x0012;
    const WM_WTSSESSION_CHANGE: u32 = 0x02B1;
    const WTS_SESSION_UNLOCK: usize = 0x0008;
    const WAIT_OBJECT_0: u32 = 0;
    const INFINITE: u32 = 0xFFFF_FFFF;
    const CREATE_WAITABLE_TIMER_HIGH_RESOLUTION: u32 = 0x0000_0002;
    const TIMER_ALL_ACCESS: u32 = 0x001F_0003;
    const UNIX_TO_FILETIME_SECS: i64 = 11_644_473_600;
    const NOTIFY_FOR_THIS_SESSION: u32 = 0;
    const EDD_GET_DEVICE_INTERFACE_NAME: u32 = 0x0000_0001;
    const DWPOS_CENTER: i32 = 0;
    const COINIT_APARTMENTTHREADED: u32 = 0x2;
    const CLSCTX_ALL: u32 = 0x17;
    const MDT_EFFECTIVE_DPI: i32 = 0;

    const HKEY_CURRENT_USER: isize = -2_147_483_647;
    const HKEY_LOCAL_MACHINE: isize = -2_147_483_646;
    const KEY_READ: u32 = 0x20019;
    const REG_BINARY: u32 = 3;
    const REG_DWORD: u32 = 4;

    /// Type alias for the optional tray-icon constructor invoked on the Win32 message-pump thread.
    pub type TrayFactory = Box<dyn FnOnce() -> Option<tray_icon::TrayIcon> + Send>;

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
    struct DisplayDeviceW {
        cb: u32,
        device_name: [u16; 32],
        device_string: [u16; 128],
        state_flags: u32,
        device_id: [u16; 128],
        device_key: [u16; 128],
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
    #[derive(Clone, Copy)]
    struct Point {
        x: i32,
        y: i32,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Size {
        cx: i32,
        cy: i32,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct BlendFunction {
        blend_op: u8,
        blend_flags: u8,
        source_constant_alpha: u8,
        alpha_format: u8,
    }

    #[repr(C)]
    struct BitmapInfoHeader {
        bi_size: u32,
        bi_width: i32,
        bi_height: i32,
        bi_planes: u16,
        bi_bit_count: u16,
        bi_compression: u32,
        bi_size_image: u32,
        bi_x_pels_per_meter: i32,
        bi_y_pels_per_meter: i32,
        bi_clr_used: u32,
        bi_clr_important: u32,
    }

    #[repr(C)]
    struct BitmapInfo {
        bmi_header: BitmapInfoHeader,
        bmi_colors: [u32; 1],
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
        get_monitor_device_path_at:
            unsafe extern "system" fn(*mut IDesktopWallpaper, u32, *mut *mut u16) -> i32,
        get_monitor_device_path_count:
            unsafe extern "system" fn(*mut IDesktopWallpaper, *mut u32) -> i32,
        get_monitor_rect:
            unsafe extern "system" fn(*mut IDesktopWallpaper, *const u16, *mut Rect) -> i32,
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
        fn DestroyWindow(hwnd: isize) -> i32;
        fn ShowWindow(hwnd: isize, cmd_show: i32) -> i32;
        fn PostMessageW(hwnd: isize, msg: u32, w_param: usize, l_param: isize) -> i32;
        fn SendNotifyMessageW(hwnd: isize, msg: u32, w_param: usize, l_param: isize) -> i32;
        fn PostQuitMessage(exit_code: i32);
        fn DefWindowProcW(hwnd: isize, msg: u32, w_param: usize, l_param: isize) -> isize;
        fn GetMessageW(msg: *mut Msg, hwnd: isize, min: u32, max: u32) -> i32;
        fn PeekMessageW(msg: *mut Msg, hwnd: isize, min: u32, max: u32, remove: u32) -> i32;
        fn TranslateMessage(msg: *const Msg) -> i32;
        fn DispatchMessageW(msg: *const Msg) -> isize;
        fn RegisterWindowMessageW(name: *const u16) -> u32;
        fn FindWindowW(lp_class_name: *const u16, lp_window_name: *const u16) -> isize;
        fn GetSystemMetrics(index: i32) -> i32;
        fn GetDC(hwnd: isize) -> isize;
        fn ReleaseDC(hwnd: isize, hdc: isize) -> i32;
        fn UpdateLayeredWindow(
            hwnd: isize,
            hdc_dst: isize,
            ppt_dst: *const Point,
            psize: *const Size,
            hdc_src: isize,
            ppt_src: *const Point,
            cr_key: u32,
            pblend: *const BlendFunction,
            dw_flags: u32,
        ) -> i32;
        fn EnumDisplayMonitors(
            hdc: isize,
            clip: *const Rect,
            proc: extern "system" fn(isize, isize, *mut Rect, isize) -> i32,
            data: isize,
        ) -> i32;
        fn EnumDisplayDevicesW(
            device: *const u16,
            dev_num: u32,
            display_device: *mut DisplayDeviceW,
            flags: u32,
        ) -> i32;
        fn GetMonitorInfoW(monitor: isize, info: *mut MonitorInfoExW) -> i32;
        fn SetProcessDpiAwarenessContext(value: isize) -> i32;
    }

    #[link(name = "wtsapi32")]
    extern "system" {
        fn WTSRegisterSessionNotification(hwnd: isize, dw_flags: u32) -> i32;
        fn WTSUnRegisterSessionNotification(hwnd: isize) -> i32;
    }

    #[link(name = "advapi32")]
    extern "system" {
        fn RegOpenKeyExW(
            hkey: isize,
            sub_key: *const u16,
            options: u32,
            sam_desired: u32,
            result: *mut isize,
        ) -> i32;
        fn RegQueryValueExW(
            hkey: isize,
            value_name: *const u16,
            reserved: *mut u32,
            val_type: *mut u32,
            data: *mut u8,
            cb_data: *mut u32,
        ) -> i32;
        fn RegCloseKey(hkey: isize) -> i32;
    }

    #[link(name = "shcore")]
    extern "system" {
        fn GetDpiForMonitor(monitor: isize, dpi_type: i32, dpi_x: *mut u32, dpi_y: *mut u32)
            -> i32;
    }

    #[repr(C)]
    struct TimeZoneInformation {
        bias: i32,
        standard_name: [u16; 32],
        standard_date: [u16; 8],
        standard_bias: i32,
        daylight_name: [u16; 32],
        daylight_date: [u16; 8],
        daylight_bias: i32,
    }

    #[link(name = "gdi32")]
    extern "system" {
        fn CreateCompatibleDC(hdc: isize) -> isize;
        fn DeleteDC(hdc: isize) -> i32;
        fn SelectObject(hdc: isize, obj: isize) -> isize;
        fn DeleteObject(obj: isize) -> i32;
        fn CreateDIBSection(
            hdc: isize,
            pbmi: *const BitmapInfo,
            usage: u32,
            ppv_bits: *mut *mut c_void,
            h_section: isize,
            offset: u32,
        ) -> isize;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn FindFirstChangeNotificationW(
            path_name: *const u16,
            watch_subtree: i32,
            notify_filter: u32,
        ) -> isize;
        fn FindNextChangeNotification(change_handle: isize) -> i32;
        fn FindCloseChangeNotification(change_handle: isize) -> i32;
        fn GetTimeZoneInformation(lp_time_zone_information: *mut TimeZoneInformation) -> u32;
        fn CreateWaitableTimerExW(
            timer_attributes: *mut c_void,
            timer_name: *const u16,
            flags: u32,
            desired_access: u32,
        ) -> isize;
        fn SetWaitableTimer(
            timer: isize,
            due_time: *const i64,
            period: i32,
            completion_routine: *mut c_void,
            arg: *mut c_void,
            resume: i32,
        ) -> i32;
        fn CreateEventW(
            event_attributes: *mut c_void,
            manual_reset: i32,
            initial_state: i32,
            name: *const u16,
        ) -> isize;
        fn SetEvent(event: isize) -> i32;
        fn WaitForMultipleObjects(
            count: u32,
            handles: *const isize,
            wait_all: i32,
            milliseconds: u32,
        ) -> u32;
        fn CloseHandle(object: isize) -> i32;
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
        fn CoTaskMemFree(pv: *mut c_void);
    }

    type WinListenerChannel = (mpsc::Sender<DisplayEvent>, u32, u32);

    static WIN_TX: OnceLock<Mutex<Option<WinListenerChannel>>> = OnceLock::new();
    static WIN_TIMER_REARM: AtomicIsize = AtomicIsize::new(0);
    static MONITOR_RECTS: OnceLock<Mutex<HashMap<String, WinRect>>> = OnceLock::new();
    static DPI_INIT: Once = Once::new();
    static HUD_CLASS_INIT: Once = Once::new();
    static HUD_GEN: AtomicU64 = AtomicU64::new(0);
    static COM_NEEDS_REINIT: AtomicBool = AtomicBool::new(false);

    /// Returns whether a resident Windows daemon (`GridMatMsgWnd`) is currently active.
    pub fn is_windows_daemon_running() -> bool {
        let class_name = utf16_nul("GridMatMsgWnd");
        // SAFETY: `class_name` is a valid NUL-terminated UTF-16 string and `lp_window_name` is null.
        unsafe { FindWindowW(class_name.as_ptr(), ptr::null()) != 0 }
    }

    /// Broadcasts reload to the running daemon, or spawns `--daemon` headless if absent.
    pub fn ensure_windows_daemon_or_reload() {
        if is_windows_daemon_running() {
            broadcast_windows_config_reload();
            return;
        }
        if let Ok(exe) = std::env::current_exe() {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            let _ = std::process::Command::new(exe)
                .arg("--daemon")
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .creation_flags(CREATE_NO_WINDOW)
                .spawn();
        }
    }

    /// Broadcasts `"GridMatConfigReloaded"` to running daemon windows without blocking.
    pub fn broadcast_windows_config_reload() {
        let msg_name = utf16_nul("GridMatConfigReloaded");
        // SAFETY: `msg_name` is a valid NUL-terminated UTF-16 string and `SendNotifyMessageW`
        // queues the registered broadcast asynchronously.
        unsafe {
            let msg_id = RegisterWindowMessageW(msg_name.as_ptr());
            if msg_id != 0 {
                let _ = SendNotifyMessageW(HWND_BROADCAST, msg_id, 0, 0);
            }
        }
    }

    extern "system" fn hud_wnd_proc(
        hwnd: isize,
        msg: u32,
        w_param: usize,
        l_param: isize,
    ) -> isize {
        // SAFETY: Minimal click-through popup delegates all messages to default Win32 handler.
        unsafe { DefWindowProcW(hwnd, msg, w_param, l_param) }
    }

    /// Displays a transient centered transparent glassmorphism popup via `UpdateLayeredWindow`.
    ///
    /// Superseded automatically if another update arrives; frees all GDI/window handles on exit.
    pub fn show_windows_glass_hud(info: cuttingmat_core::GlassHudInfo) {
        let my_gen = HUD_GEN.fetch_add(1, Ordering::SeqCst).saturating_add(1);
        let _ = std::thread::Builder::new()
            .name("gridmat-glass-hud".to_string())
            .spawn(move || {
                let Ok((hud_w, hud_h, bgra)) = cuttingmat_core::render_glass_hud_premul_bgra(&info)
                else {
                    return;
                };
                if HUD_GEN.load(Ordering::SeqCst) != my_gen {
                    return;
                }
                let class_name = utf16_nul("GridMatGlassHudWnd");
                HUD_CLASS_INIT.call_once(|| {
                    let wc = WndClassW {
                        style: 0,
                        lpfn_wnd_proc: hud_wnd_proc,
                        cb_cls_extra: 0,
                        cb_wnd_extra: 0,
                        h_instance: 0,
                        h_icon: 0,
                        h_cursor: 0,
                        hbr_background: 0,
                        lpsz_menu_name: ptr::null(),
                        lpsz_class_name: class_name.as_ptr(),
                    };
                    // SAFETY: `wc` and `class_name` remain valid across `RegisterClassW`.
                    unsafe {
                        let _ = RegisterClassW(&wc);
                    }
                });

                // SAFETY: Queries primary monitor dimensions for centering the HUD overlay.
                let (scr_w, scr_h) = unsafe {
                    (
                        GetSystemMetrics(SM_CXSCREEN).max(1),
                        GetSystemMetrics(SM_CYSCREEN).max(1),
                    )
                };
                let win_x = (scr_w - hud_w as i32) / 2;
                let win_y = (scr_h - hud_h as i32) / 2;

                // SAFETY: Creates a click-through, non-activating, layered topmost popup window.
                let hwnd = unsafe {
                    CreateWindowExW(
                        WS_EX_LAYERED
                            | WS_EX_TRANSPARENT
                            | WS_EX_TOPMOST
                            | WS_EX_TOOLWINDOW
                            | WS_EX_NOACTIVATE,
                        class_name.as_ptr(),
                        class_name.as_ptr(),
                        WS_POPUP,
                        win_x,
                        win_y,
                        hud_w as i32,
                        hud_h as i32,
                        0,
                        0,
                        0,
                        ptr::null_mut(),
                    )
                };
                if hwnd == 0 {
                    return;
                }

                let bmi = BitmapInfo {
                    bmi_header: BitmapInfoHeader {
                        bi_size: std::mem::size_of::<BitmapInfoHeader>() as u32,
                        bi_width: hud_w as i32,
                        bi_height: -(hud_h as i32), // top-down DIB
                        bi_planes: 1,
                        bi_bit_count: 32,
                        bi_compression: BI_RGB,
                        bi_size_image: (hud_w * hud_h * 4),
                        bi_x_pels_per_meter: 0,
                        bi_y_pels_per_meter: 0,
                        bi_clr_used: 0,
                        bi_clr_important: 0,
                    },
                    bmi_colors: [0],
                };
                let mut bits: *mut c_void = ptr::null_mut();
                // SAFETY: Allocates screen DC, compatible memory DC, and top-down 32-bpp DIB.
                let (screen_dc, mem_dc, hbmp) = unsafe {
                    let sdc = GetDC(0);
                    let mdc = CreateCompatibleDC(sdc);
                    let bmp = CreateDIBSection(mdc, &bmi, DIB_RGB_COLORS, &mut bits, 0, 0);
                    (sdc, mdc, bmp)
                };
                if mem_dc == 0 || hbmp == 0 || bits.is_null() {
                    // SAFETY: Frees any partially created GDI/window handles cleanly.
                    unsafe {
                        if hbmp != 0 {
                            let _ = DeleteObject(hbmp);
                        }
                        if mem_dc != 0 {
                            let _ = DeleteDC(mem_dc);
                        }
                        if screen_dc != 0 {
                            let _ = ReleaseDC(0, screen_dc);
                        }
                        let _ = DestroyWindow(hwnd);
                    }
                    return;
                }

                // SAFETY: `bits` holds exactly `hud_w * hud_h * 4` bytes matching `bgra.len()`.
                let old_obj = unsafe {
                    ptr::copy_nonoverlapping(bgra.as_ptr(), bits.cast::<u8>(), bgra.len());
                    let old = SelectObject(mem_dc, hbmp);
                    let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                    old
                };

                let pt_dst = Point { x: win_x, y: win_y };
                let sz = Size {
                    cx: hud_w as i32,
                    cy: hud_h as i32,
                };
                let pt_src = Point { x: 0, y: 0 };

                let started = std::time::Instant::now();
                let fade_in_ms = 140.0f32;
                let hold_ms = 1450.0f32;
                let fade_out_ms = 240.0f32;
                let total_ms = fade_in_ms + hold_ms + fade_out_ms;

                while HUD_GEN.load(Ordering::SeqCst) == my_gen {
                    let elapsed_ms = started.elapsed().as_secs_f32() * 1000.0;
                    if elapsed_ms >= total_ms {
                        break;
                    }
                    let alpha_f = if elapsed_ms < fade_in_ms {
                        (elapsed_ms / fade_in_ms).clamp(0.0, 1.0)
                    } else if elapsed_ms < fade_in_ms + hold_ms {
                        1.0
                    } else {
                        (1.0 - (elapsed_ms - fade_in_ms - hold_ms) / fade_out_ms).clamp(0.0, 1.0)
                    };
                    let blend = BlendFunction {
                        blend_op: AC_SRC_OVER,
                        blend_flags: 0,
                        source_constant_alpha: (alpha_f * 255.0).round() as u8,
                        alpha_format: AC_SRC_ALPHA,
                    };
                    let mut msg = Msg {
                        hwnd: 0,
                        message: 0,
                        w_param: 0,
                        l_param: 0,
                        time: 0,
                        pt_x: 0,
                        pt_y: 0,
                    };
                    // SAFETY: Updates layered popup alpha and drains queued messages non-blockingly.
                    unsafe {
                        let _ = UpdateLayeredWindow(
                            hwnd, screen_dc, &pt_dst, &sz, mem_dc, &pt_src, 0, &blend, ULW_ALPHA,
                        );
                        while PeekMessageW(&mut msg, hwnd, 0, 0, PM_REMOVE) != 0 {
                            TranslateMessage(&msg);
                            DispatchMessageW(&msg);
                        }
                    }
                    std::thread::sleep(std::time::Duration::from_millis(16));
                }

                // SAFETY: Releases all GDI resources and destroys popup before thread exits.
                unsafe {
                    let _ = DestroyWindow(hwnd);
                    let _ = SelectObject(mem_dc, old_obj);
                    let _ = DeleteObject(hbmp);
                    let _ = DeleteDC(mem_dc);
                    let _ = ReleaseDC(0, screen_dc);
                }
            });
    }

    /// Queries the active Windows local UTC offset in minutes via `GetTimeZoneInformation`.
    pub fn query_windows_tz_offset_minutes() -> i32 {
        let mut tzi = TimeZoneInformation {
            bias: 0,
            standard_name: [0u16; 32],
            standard_date: [0u16; 8],
            standard_bias: 0,
            daylight_name: [0u16; 32],
            daylight_date: [0u16; 8],
            daylight_bias: 0,
        };
        // SAFETY: `tzi` is fully initialized with the exact Win32 `TIME_ZONE_INFORMATION` layout.
        let rc = unsafe { GetTimeZoneInformation(&mut tzi) };
        decode_win32_tzi_offset_minutes(rc, tzi.bias, tzi.standard_bias, tzi.daylight_bias)
    }

    /// Opts the process into Per-Monitor V2 DPI awareness so monitor rects and taskbar insets
    /// are reported in true physical pixels under fractional scaling (125%/150%/175%).
    fn ensure_per_monitor_dpi_aware() {
        DPI_INIT.call_once(|| {
            // SAFETY: Calling `SetProcessDpiAwarenessContext` with the documented sentinel
            // `DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2` (-4) is thread-safe and idempotent.
            unsafe {
                let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            }
        });
    }

    /// Guard that posts `WM_CLOSE` to the hidden top-level tool window, stops the
    /// `CreateWaitableTimerExW` midnight timer and config-watcher threads, and joins all cleanly.
    pub struct WindowsListenerGuard {
        hwnd: isize,
        stop_event: isize,
        rearm_event: isize,
        join: Option<JoinHandle<()>>,
        timer_join: Option<JoinHandle<()>>,
        config_watch_join: Option<JoinHandle<()>>,
    }

    impl Drop for WindowsListenerGuard {
        fn drop(&mut self) {
            WIN_TIMER_REARM.store(0, Ordering::SeqCst);
            if self.stop_event != 0 {
                // SAFETY: `self.stop_event` is a live manual-reset event created by `CreateEventW`.
                unsafe {
                    let _ = SetEvent(self.stop_event);
                }
            }
            if self.hwnd != 0 {
                // SAFETY: Posting `WM_CLOSE` to a valid listener window triggers `DestroyWindow`
                // and `PostQuitMessage(0)` on the owning thread so `GetMessageW` exits cleanly.
                unsafe {
                    PostMessageW(self.hwnd, WM_CLOSE, 0, 0);
                }
            }
            if let Some(handle) = self.config_watch_join.take() {
                let _ = handle.join();
            }
            if let Some(handle) = self.timer_join.take() {
                let _ = handle.join();
            }
            if let Some(handle) = self.join.take() {
                let _ = handle.join();
            }
            if self.rearm_event != 0 {
                // SAFETY: Both threads have joined, so closing `rearm_event` cannot race.
                unsafe {
                    let _ = CloseHandle(self.rearm_event);
                }
                self.rearm_event = 0;
            }
            if self.stop_event != 0 {
                // SAFETY: Timer thread has joined, so closing `stop_event` cannot race.
                unsafe {
                    let _ = CloseHandle(self.stop_event);
                }
                self.stop_event = 0;
            }
        }
    }

    /// Spawns a zero-polling kernel waitable timer (`CreateWaitableTimerExW`) aligned to the
    /// next local `00:00:01` UTC `FILETIME`. Re-arms dynamically on rollover, `WM_TIMECHANGE`,
    /// and `PBT_APMRESUMEAUTOMATIC` using the live Windows timezone offset.
    fn spawn_midnight_waitable_timer(
        tx: mpsc::Sender<DisplayEvent>,
        stop_event: isize,
        rearm_event: isize,
    ) -> Option<JoinHandle<()>> {
        // SAFETY: Creates an unnamed anonymous waitable timer with high-resolution flag.
        let timer = unsafe {
            CreateWaitableTimerExW(
                ptr::null_mut(),
                ptr::null(),
                CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                TIMER_ALL_ACCESS,
            )
        };
        if timer == 0 {
            return None;
        }

        std::thread::Builder::new()
            .name("gridmat-win32-midnight".to_string())
            .spawn(move || {
                let handles = [stop_event, rearm_event, timer];
                loop {
                    let now_secs = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_secs())
                        .unwrap_or(0);
                    let tz_offset_minutes = query_windows_tz_offset_minutes();
                    let target_utc =
                        cuttingmat_core::next_local_midnight_utc_secs(now_secs, tz_offset_minutes);
                    let due_ft = (target_utc as i64)
                        .saturating_add(UNIX_TO_FILETIME_SECS)
                        .saturating_mul(10_000_000);
                    // SAFETY: `timer` is live and `due_ft` points to an initialized stack `i64`.
                    let armed = unsafe {
                        SetWaitableTimer(timer, &due_ft, 0, ptr::null_mut(), ptr::null_mut(), 0)
                    };
                    if armed == 0 {
                        break;
                    }
                    // SAFETY: All three handles remain live for the duration of this thread.
                    let waited =
                        unsafe { WaitForMultipleObjects(3, handles.as_ptr(), 0, INFINITE) };
                    if waited == WAIT_OBJECT_0 {
                        break;
                    }
                    if waited == WAIT_OBJECT_0 + 1 {
                        continue;
                    }
                    if waited == WAIT_OBJECT_0 + 2 {
                        if tx.send(DisplayEvent::DateChanged).is_err() {
                            break;
                        }
                    } else {
                        break;
                    }
                }
                // SAFETY: `timer` is owned exclusively by this thread and closed once on exit.
                unsafe {
                    let _ = CloseHandle(timer);
                }
            })
            .ok()
    }

    fn utf16_nul(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn utf16_slice_to_string(buf: &[u16]) -> String {
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        String::from_utf16_lossy(&buf[..len])
    }

    /// Queries Windows app dark mode from `HKCU\...\Personalize\AppsUseLightTheme`.
    pub fn query_windows_dark_mode() -> bool {
        let subkey = utf16_nul(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
        let value_name = utf16_nul("AppsUseLightTheme");
        let mut hkey: isize = 0;
        // SAFETY: `subkey` is NUL-terminated UTF-16 and `hkey` points to an initialized local.
        let open_rc =
            unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_READ, &mut hkey) };
        if open_rc != 0 || hkey == 0 {
            return decode_apps_use_light_theme(None);
        }

        let mut val_type: u32 = 0;
        let mut data = [0u8; 4];
        let mut cb_data: u32 = 4;
        // SAFETY: `hkey` was opened by `RegOpenKeyExW`; output buffers match `cb_data = 4`.
        let query_rc = unsafe {
            let rc = RegQueryValueExW(
                hkey,
                value_name.as_ptr(),
                ptr::null_mut(),
                &mut val_type,
                data.as_mut_ptr(),
                &mut cb_data,
            );
            RegCloseKey(hkey);
            rc
        };
        if query_rc == 0 && val_type == REG_DWORD && cb_data == 4 {
            decode_apps_use_light_theme(Some(u32::from_le_bytes(data)))
        } else {
            decode_apps_use_light_theme(None)
        }
    }

    fn lookup_edid_mm_for_gdi_device(sz_device: &[u16]) -> Option<(f64, f64)> {
        let mut dd = DisplayDeviceW {
            cb: std::mem::size_of::<DisplayDeviceW>() as u32,
            device_name: [0u16; 32],
            device_string: [0u16; 128],
            state_flags: 0,
            device_id: [0u16; 128],
            device_key: [0u16; 128],
        };
        // SAFETY: `dd.cb` is set to the exact struct size and `sz_device` is NUL-terminated.
        let ok = unsafe {
            EnumDisplayDevicesW(
                sz_device.as_ptr(),
                0,
                &mut dd,
                EDD_GET_DEVICE_INTERFACE_NAME,
            )
        };
        if ok == 0 {
            return None;
        }
        let iface_id = utf16_slice_to_string(&dd.device_id);
        let reg_subkey = extract_display_reg_subkey(&iface_id)?;
        let subkey_w = utf16_nul(&reg_subkey);
        let value_name = utf16_nul("EDID");

        let mut hkey: isize = 0;
        // SAFETY: `subkey_w` is NUL-terminated UTF-16 and `hkey` is an initialized local.
        let open_rc = unsafe {
            RegOpenKeyExW(
                HKEY_LOCAL_MACHINE,
                subkey_w.as_ptr(),
                0,
                KEY_READ,
                &mut hkey,
            )
        };
        if open_rc != 0 || hkey == 0 {
            return None;
        }

        let mut val_type: u32 = 0;
        let mut buf = [0u8; 256];
        let mut cb_data: u32 = buf.len() as u32;
        // SAFETY: `hkey` is valid; `buf` holds 256 bytes matching `cb_data`, and key is closed.
        let query_rc = unsafe {
            let rc = RegQueryValueExW(
                hkey,
                value_name.as_ptr(),
                ptr::null_mut(),
                &mut val_type,
                buf.as_mut_ptr(),
                &mut cb_data,
            );
            RegCloseKey(hkey);
            rc
        };
        if query_rc != 0 || val_type != REG_BINARY {
            return None;
        }
        let len = (cb_data as usize).min(buf.len());
        parse_edid_physical_mm(&buf[..len])
    }

    fn spawn_config_dir_watcher(
        tx: mpsc::Sender<DisplayEvent>,
        stop_event: isize,
    ) -> Option<JoinHandle<()>> {
        let Ok(cfg_path) = crate::cache::resolve_private_config_path() else {
            return None;
        };
        let parent = cfg_path.parent()?.to_path_buf();
        if std::fs::create_dir_all(&parent).is_err() {
            return None;
        }
        let dir_w = utf16_nul(&parent.to_string_lossy());
        // SAFETY: `dir_w` is a valid NUL-terminated UTF-16 path to an existing private folder.
        let change_handle =
            unsafe { FindFirstChangeNotificationW(dir_w.as_ptr(), 0, FILE_NOTIFY_CHANGE_CONFIG) };
        if change_handle == 0 || change_handle == INVALID_HANDLE_VALUE {
            return None;
        }

        std::thread::Builder::new()
            .name("gridmat-config-watcher".to_string())
            .spawn(move || {
                let handles = [stop_event, change_handle];
                loop {
                    // SAFETY: Both handles remain live until this thread exits.
                    let waited =
                        unsafe { WaitForMultipleObjects(2, handles.as_ptr(), 0, INFINITE) };
                    if waited == WAIT_OBJECT_0 + 1 {
                        if tx.send(DisplayEvent::ConfigReloaded).is_err() {
                            break;
                        }
                        // SAFETY: Rearms change notification handle cleanly after signaling.
                        let ok = unsafe { FindNextChangeNotification(change_handle) };
                        if ok == 0 {
                            break;
                        }
                    } else {
                        break;
                    }
                }
                // SAFETY: Closes owned change notification handle once on thread exit.
                unsafe {
                    let _ = FindCloseChangeNotification(change_handle);
                }
            })
            .ok()
    }

    extern "system" fn wnd_proc(hwnd: isize, msg: u32, w_param: usize, l_param: isize) -> isize {
        if msg == WM_CLOSE {
            // SAFETY: Destroys our own listener window on shutdown so `WM_DESTROY` fires.
            unsafe {
                DestroyWindow(hwnd);
            }
            return 0;
        }
        if msg == WM_DESTROY {
            // SAFETY: Unregisters WTS notification while `hwnd` is still valid, then ends the
            // `GetMessageW` loop on the dedicated listener thread.
            unsafe {
                let _ = WTSUnRegisterSessionNotification(hwnd);
                PostQuitMessage(0);
            }
            return 0;
        }
        if let Some(lock) = WIN_TX.get() {
            if let Ok(guard) = lock.lock() {
                if let Some((tx, taskbar_created_msg, config_reloaded_msg)) = guard.as_ref() {
                    let event = if *taskbar_created_msg != 0 && msg == *taskbar_created_msg {
                        COM_NEEDS_REINIT.store(true, Ordering::SeqCst);
                        Some(DisplayEvent::ForceReapply)
                    } else if *config_reloaded_msg != 0 && msg == *config_reloaded_msg {
                        Some(DisplayEvent::ConfigReloaded)
                    } else {
                        match msg {
                            WM_DISPLAYCHANGE | WM_DPICHANGED => Some(DisplayEvent::DisplayChanged),
                            WM_TIMECHANGE => {
                                let rearm = WIN_TIMER_REARM.load(Ordering::SeqCst);
                                if rearm != 0 {
                                    // SAFETY: `rearm` stays live until `WindowsListenerGuard::drop` joins threads.
                                    unsafe {
                                        let _ = SetEvent(rearm);
                                    }
                                }
                                Some(DisplayEvent::TimeChanged)
                            }
                            WM_SETTINGCHANGE => Some(classify_wm_settingchange(w_param)),
                            WM_POWERBROADCAST if w_param == PBT_APMRESUMEAUTOMATIC => {
                                let rearm = WIN_TIMER_REARM.load(Ordering::SeqCst);
                                if rearm != 0 {
                                    // SAFETY: `rearm` stays live until `WindowsListenerGuard::drop` joins threads.
                                    unsafe {
                                        let _ = SetEvent(rearm);
                                    }
                                }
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

    /// Spawns a hidden top-level tool window blocking on `GetMessageW` (`0.0%` idle CPU).
    ///
    /// Uses a never-shown `WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE` top-level window rather than
    /// `HWND_MESSAGE` because Windows only delivers broadcast messages (`WM_DISPLAYCHANGE`,
    /// `WM_SETTINGCHANGE`, `WM_POWERBROADCAST`, `TaskbarCreated`) to top-level windows.
    /// Optionally builds a `tray_icon::TrayIcon` on the same thread so its Win32 shell
    /// notifications are pumped natively alongside display, DPI, theme, wake, and unlock events.
    pub fn spawn_windows_listener(
        tx: mpsc::Sender<DisplayEvent>,
        tray_factory: Option<TrayFactory>,
    ) -> Result<WindowsListenerGuard, SyncError> {
        ensure_per_monitor_dpi_aware();
        let taskbar_msg_name = utf16_nul("TaskbarCreated");
        let reload_msg_name = utf16_nul("GridMatConfigReloaded");
        // SAFETY: Both message names are valid NUL-terminated UTF-16 strings.
        let (taskbar_created_msg, config_reloaded_msg) = unsafe {
            (
                RegisterWindowMessageW(taskbar_msg_name.as_ptr()),
                RegisterWindowMessageW(reload_msg_name.as_ptr()),
            )
        };

        let cell = WIN_TX.get_or_init(|| Mutex::new(None));
        let timer_tx = tx.clone();
        let watch_tx = tx.clone();
        *cell
            .lock()
            .map_err(|_| SyncError::EnumerationFailed("Win32 listener lock poisoned".into()))? =
            Some((tx, taskbar_created_msg, config_reloaded_msg));

        let (ready_tx, ready_rx) = mpsc::sync_channel::<Result<isize, String>>(1);

        let join = std::thread::Builder::new()
            .name("gridmat-win32-listener".to_string())
            .spawn(move || {
                let class_name = utf16_nul("GridMatMsgWnd");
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
                // SAFETY: `wc` and `class_name` remain valid across class registration and
                // hidden top-level tool-window creation; `ShowWindow` is never called.
                let hwnd = unsafe {
                    RegisterClassW(&wc);
                    CreateWindowExW(
                        WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                        class_name.as_ptr(),
                        class_name.as_ptr(),
                        0,
                        0,
                        0,
                        0,
                        0,
                        0,
                        0,
                        0,
                        ptr::null_mut(),
                    )
                };
                if hwnd == 0 {
                    let _ = ready_tx.send(Err("CreateWindowExW failed for listener window".into()));
                    return;
                }
                // SAFETY: `hwnd` is a live window owned by this thread.
                let _ = unsafe { WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION) };

                // Keep tray icon alive on this message-pump thread until the loop terminates.
                let _tray = tray_factory.and_then(|factory| factory());
                let _ = ready_tx.send(Ok(hwnd));

                let mut msg = Msg {
                    hwnd: 0,
                    message: 0,
                    w_param: 0,
                    l_param: 0,
                    time: 0,
                    pt_x: 0,
                    pt_y: 0,
                };
                // SAFETY: `msg` is initialized and owned by this thread's message loop; WTS
                // registration is removed inside `WM_DESTROY` before `hwnd` becomes invalid.
                unsafe {
                    while GetMessageW(&mut msg, 0, 0, 0) > 0 {
                        TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }
            })
            .map_err(|e| SyncError::EnumerationFailed(format!("spawn Win32 thread failed: {e}")))?;

        let hwnd = ready_rx
            .recv()
            .map_err(|_| SyncError::EnumerationFailed("Win32 listener exited prematurely".into()))?
            .map_err(SyncError::EnumerationFailed)?;

        // SAFETY: Creates unnamed stop (manual-reset) and rearm (auto-reset) events owned by guard.
        let stop_event = unsafe { CreateEventW(ptr::null_mut(), 1, 0, ptr::null()) };
        // SAFETY: Creates unnamed auto-reset rearm event closed after both threads join.
        let rearm_event = unsafe { CreateEventW(ptr::null_mut(), 0, 0, ptr::null()) };
        if rearm_event != 0 {
            WIN_TIMER_REARM.store(rearm_event, Ordering::SeqCst);
        }
        let timer_join = if stop_event != 0 && rearm_event != 0 {
            spawn_midnight_waitable_timer(timer_tx, stop_event, rearm_event)
        } else {
            None
        };
        let config_watch_join = if stop_event != 0 {
            spawn_config_dir_watcher(watch_tx, stop_event)
        } else {
            None
        };

        Ok(WindowsListenerGuard {
            hwnd,
            stop_event,
            rearm_event,
            join: Some(join),
            timer_join,
            config_watch_join,
        })
    }

    struct EnumContext {
        list: Vec<DisplayGeometry>,
        rects: HashMap<String, WinRect>,
    }

    extern "system" fn enum_monitor_cb(
        hmonitor: isize,
        _hdc: isize,
        _rect: *mut Rect,
        lparam: isize,
    ) -> i32 {
        // SAFETY: `lparam` points to the stack-local `EnumContext` inside
        // `enumerate_windows_displays`, which stays alive for the synchronous callback call.
        let ctx = unsafe { &mut *(lparam as *mut EnumContext) };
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
        let name = utf16_slice_to_string(&info.sz_device);
        let monitor_id = name.replace('\\', "_");
        let mon_rect = WinRect {
            left: info.rc_monitor.left,
            top: info.rc_monitor.top,
            right: info.rc_monitor.right,
            bottom: info.rc_monitor.bottom,
        };
        let work_rect = WinRect {
            left: info.rc_work.left,
            top: info.rc_work.top,
            right: info.rc_work.right,
            bottom: info.rc_work.bottom,
        };
        let width_px = (mon_rect.right - mon_rect.left).max(1) as u32;
        let height_px = (mon_rect.bottom - mon_rect.top).max(1) as u32;
        let safe_insets = compute_taskbar_insets(mon_rect, work_rect);
        let (edid_width_mm, edid_height_mm) = match lookup_edid_mm_for_gdi_device(&info.sz_device) {
            Some((w_mm, h_mm)) => (Some(w_mm), Some(h_mm)),
            None => (None, None),
        };
        ctx.rects.insert(monitor_id.clone(), mon_rect);
        ctx.list.push(DisplayGeometry {
            monitor_id,
            width_px,
            height_px,
            scale_factor: (dpi_x as f32 / 96.0).clamp(0.5, 8.0),
            edid_width_mm,
            edid_height_mm,
            safe_insets,
            dpi_override: None,
            is_oled: false,
        });
        1
    }

    /// Enumerates monitors via `EnumDisplayMonitors`, `GetMonitorInfoW`, `GetDpiForMonitor`,
    /// and Registry VESA EDID physical dimensions.
    pub fn enumerate_windows_displays() -> Result<Vec<DisplayGeometry>, SyncError> {
        ensure_per_monitor_dpi_aware();
        let mut ctx = EnumContext {
            list: Vec::new(),
            rects: HashMap::new(),
        };
        // SAFETY: Synchronous callback writes only into `ctx` while this frame is active.
        unsafe {
            EnumDisplayMonitors(
                0,
                ptr::null(),
                enum_monitor_cb,
                (&mut ctx as *mut EnumContext) as isize,
            );
        }
        let cache = MONITOR_RECTS.get_or_init(|| Mutex::new(HashMap::new()));
        if let Ok(mut guard) = cache.lock() {
            *guard = ctx.rects;
        }
        Ok(ctx.list)
    }

    /// Windows [`DisplayProvider`].
    #[derive(Debug, Default)]
    pub struct WindowsDisplayProvider;

    impl DisplayProvider for WindowsDisplayProvider {
        fn enumerate(&mut self) -> Result<Vec<DisplayGeometry>, SyncError> {
            enumerate_windows_displays()
        }
    }

    /// Windows COM `IDesktopWallpaper` applier enforcing `DWPOS_CENTER`, per-monitor targeting,
    /// and Explorer restart re-initialization.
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
            let needs_reinit = self.helper.take_com_reinit_needed()
                || COM_NEEDS_REINIT.swap(false, Ordering::SeqCst);
            if needs_reinit && !self.wallpaper.is_null() {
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

        fn resolve_device_path(wp: *mut IDesktopWallpaper, monitor_id: &str) -> *mut u16 {
            let target_rect = MONITOR_RECTS
                .get()
                .and_then(|m| m.lock().ok())
                .and_then(|g| g.get(monitor_id).copied());
            let Some(target) = target_rect else {
                return ptr::null_mut();
            };

            let mut count: u32 = 0;
            // SAFETY: `wp` is a valid `IDesktopWallpaper` proxy and `count` is stack-local.
            let hr_count =
                unsafe { ((*(*wp).lp_vtbl).get_monitor_device_path_count)(wp, &mut count) };
            if hr_count < 0 {
                return ptr::null_mut();
            }

            for idx in 0..count {
                let mut dev_path: *mut u16 = ptr::null_mut();
                // SAFETY: `dev_path` receives a COM-allocated `LPWSTR` freed via `CoTaskMemFree`.
                let hr_path = unsafe {
                    ((*(*wp).lp_vtbl).get_monitor_device_path_at)(wp, idx, &mut dev_path)
                };
                if hr_path < 0 || dev_path.is_null() {
                    continue;
                }
                let mut rect = Rect {
                    left: 0,
                    top: 0,
                    right: 0,
                    bottom: 0,
                };
                // SAFETY: `dev_path` is a live NUL-terminated UTF-16 string owned by caller.
                let hr_rect =
                    unsafe { ((*(*wp).lp_vtbl).get_monitor_rect)(wp, dev_path, &mut rect) };
                if hr_rect >= 0
                    && rect.left == target.left
                    && rect.top == target.top
                    && rect.right == target.right
                    && rect.bottom == target.bottom
                {
                    return dev_path;
                }
                // SAFETY: Frees non-matching COM-allocated string returned by `GetMonitorDevicePathAt`.
                unsafe {
                    CoTaskMemFree(dev_path.cast());
                }
            }
            ptr::null_mut()
        }
    }

    impl WallpaperApplier for WindowsWallpaperApplier {
        fn apply(
            &mut self,
            monitor_id: &str,
            image_path: &Path,
            _display: &DisplayGeometry,
        ) -> Result<(), ApplyError> {
            let wp = self.ensure_com()?;
            let mut wide_path: Vec<u16> = image_path.to_string_lossy().encode_utf16().collect();
            wide_path.push(0);

            // SAFETY: `wp` is a live `IDesktopWallpaper` COM interface.
            let hr_pos = unsafe { ((*(*wp).lp_vtbl).set_position)(wp, DWPOS_CENTER) };
            if hr_pos < 0 {
                return Err(self.helper.classify_hresult(hr_pos as u32));
            }

            let device_path = Self::resolve_device_path(wp, monitor_id);
            let target_ptr: *const u16 = if device_path.is_null() {
                ptr::null()
            } else {
                device_path
            };
            // SAFETY: `wp` is valid; `target_ptr` is null or a live COM `LPWSTR`; `wide_path` is NUL-terminated.
            let hr_set = unsafe {
                let hr = ((*(*wp).lp_vtbl).set_wallpaper)(wp, target_ptr, wide_path.as_ptr());
                if !device_path.is_null() {
                    CoTaskMemFree(device_path.cast());
                }
                hr
            };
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

    #[test]
    fn classifies_wm_settingchange_and_dark_mode_and_edid_subkey() {
        assert_eq!(
            classify_wm_settingchange(SPI_SETWORKAREA),
            DisplayEvent::DisplayChanged
        );
        assert_eq!(classify_wm_settingchange(0), DisplayEvent::ThemeChanged);

        assert!(decode_apps_use_light_theme(Some(0)));
        assert!(!decode_apps_use_light_theme(Some(1)));
        assert!(decode_apps_use_light_theme(None));

        let valid =
            r"\\?\DISPLAY#DELA1B2#5&12345678&0&UID4352#{e6f07b5f-ee97-4a90-b076-33f57bf4eaa7}";
        assert_eq!(
            extract_display_reg_subkey(valid).as_deref(),
            Some(
                r"SYSTEM\CurrentControlSet\Enum\DISPLAY\DELA1B2\5&12345678&0&UID4352\Device Parameters"
            )
        );
        assert!(extract_display_reg_subkey(r"\\?\DISPLAY#..\bad#inst#{guid}").is_none());
        assert!(extract_display_reg_subkey(r"\\?\PCI#VEN_1234#inst#{guid}").is_none());
        assert!(extract_display_reg_subkey(r"\\?\DISPLAY#DELA1B2#").is_none());
    }

    #[test]
    fn decodes_win32_tzi_offsets_and_invalid_sentinel() {
        assert_eq!(decode_win32_tzi_offset_minutes(0, 0, 0, 0), 0);
        // Asia/Dhaka (+06:00) has Bias = -360.
        assert_eq!(decode_win32_tzi_offset_minutes(1, -360, 0, 0), 360);
        // America/New_York EDT (-04:00): Bias = 300, DaylightBias = -60, rc = 2.
        assert_eq!(decode_win32_tzi_offset_minutes(2, 300, 0, -60), -240);
        // TIME_ZONE_ID_INVALID falls back to UTC (0).
        assert_eq!(decode_win32_tzi_offset_minutes(0xFFFF_FFFF, -360, 0, 0), 0);
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn native_windows_enumeration_and_dark_mode_succeed() {
        let _dark = native::query_windows_dark_mode();
        let tz = native::query_windows_tz_offset_minutes();
        assert!((-720..=840).contains(&tz));
        let displays =
            native::enumerate_windows_displays().expect("Windows display enumeration must succeed");
        for d in &displays {
            assert!(d.width_px > 0 && d.height_px > 0);
            assert!(d.scale_factor.is_finite() && d.scale_factor >= 0.5);
        }
    }
}
