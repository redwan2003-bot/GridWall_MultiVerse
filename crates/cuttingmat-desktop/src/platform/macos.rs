//! macOS display adapter and cross-platform `_a`/`_b` slot-rotation cache buster.
//!
//! Alternates `mat_<blake3_12>_a.png` and `mat_<blake3_12>_b.png` per monitor so
//! `NSWorkspace.setDesktopImageURL` always observes a distinct URL and reloads cleanly.

use std::collections::HashMap;
use std::path::Path;

use crate::cache::{remove_cache_file_safe, CacheError};
use crate::telemetry::anonymize_monitor_id;

/// Planned filename transition for one macOS monitor slot rotation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlotRotationPlan {
    pub next_filename: String,
    pub previous_filename: Option<String>,
    pub next_slot: char,
}

/// Alternates `_a` and `_b` wallpaper filenames per monitor to bypass macOS URL caching.
#[derive(Debug, Default, Clone)]
pub struct MacOsSlotRotator {
    active_slot: HashMap<String, char>,
}

impl MacOsSlotRotator {
    /// Creates an empty slot rotator.
    pub fn new() -> Self {
        Self::default()
    }

    /// Computes the next slot filename and optional previous slot filename to remove
    /// after a successful wallpaper apply, without mutating committed state yet.
    pub fn plan_next(&self, monitor_id: &str) -> SlotRotationPlan {
        let anon = anonymize_monitor_id(monitor_id);
        match self.active_slot.get(monitor_id).copied() {
            Some('a') => SlotRotationPlan {
                next_filename: format!("mat_{anon}_b.png"),
                previous_filename: Some(format!("mat_{anon}_a.png")),
                next_slot: 'b',
            },
            Some('b') => SlotRotationPlan {
                next_filename: format!("mat_{anon}_a.png"),
                previous_filename: Some(format!("mat_{anon}_b.png")),
                next_slot: 'a',
            },
            _ => SlotRotationPlan {
                next_filename: format!("mat_{anon}_a.png"),
                previous_filename: None,
                next_slot: 'a',
            },
        }
    }

    /// Advances the active slot and returns `(next_filename, previous_filename_to_delete)`.
    pub fn next_pair(&mut self, monitor_id: &str) -> (String, Option<String>) {
        let plan = self.plan_next(monitor_id);
        self.active_slot
            .insert(monitor_id.to_string(), plan.next_slot);
        (plan.next_filename, plan.previous_filename)
    }

    /// Records a successfully applied slot and removes the previous slot file safely.
    pub fn commit_and_cleanup(
        &mut self,
        monitor_id: &str,
        plan: &SlotRotationPlan,
        cache_dir: &Path,
    ) -> Result<(), CacheError> {
        self.active_slot
            .insert(monitor_id.to_string(), plan.next_slot);
        if let Some(prev) = &plan.previous_filename {
            remove_cache_file_safe(cache_dir, prev)?;
        }
        Ok(())
    }

    /// Returns the currently committed slot (`'a'` or `'b'`) for `monitor_id`.
    pub fn active_slot(&self, monitor_id: &str) -> Option<char> {
        self.active_slot.get(monitor_id).copied()
    }
}

/// Parses a `CGDirectDisplayID` from a canonical `"cg-<id>"` monitor identifier.
pub fn parse_cg_monitor_id(monitor_id: &str) -> Option<u32> {
    monitor_id.strip_prefix("cg-")?.parse::<u32>().ok()
}

/// Returns whether macOS `NSUserDefaults` `AppleInterfaceStyle` indicates Dark Mode.
pub fn is_apple_dark_interface_style(style: Option<&str>) -> bool {
    style.is_some_and(|s| s.eq_ignore_ascii_case("dark"))
}

#[cfg(target_os = "macos")]
pub mod native {
    use std::ffi::{c_char, c_void, CStr, CString};
    use std::path::Path;
    use std::sync::{mpsc, Mutex, Once, OnceLock};

    use cuttingmat_core::{DisplayGeometry, SafeInsets};

    use super::{is_apple_dark_interface_style, parse_cg_monitor_id};
    use crate::sync_engine::{
        ApplyError, DisplayEvent, DisplayProvider, SyncError, WallpaperApplier,
    };

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct CGPoint {
        x: f64,
        y: f64,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct CGSize {
        width: f64,
        height: f64,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct CGRect {
        origin: CGPoint,
        size: CGSize,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct NSEdgeInsets {
        top: f64,
        left: f64,
        bottom: f64,
        right: f64,
    }

    type CGDirectDisplayID = u32;
    type CGError = i32;
    type CGDisplayChangeSummaryFlags = u32;
    type CGDisplayReconfigurationCallBack =
        extern "C" fn(CGDirectDisplayID, CGDisplayChangeSummaryFlags, *mut c_void);

    const NS_APP_ACTIVATION_POLICY_ACCESSORY: isize = 1;

    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGGetActiveDisplayList(
            max_displays: u32,
            active_displays: *mut CGDirectDisplayID,
            display_count: *mut u32,
        ) -> CGError;
        fn CGDisplayScreenSize(display: CGDirectDisplayID) -> CGSize;
        fn CGDisplayPixelsWide(display: CGDirectDisplayID) -> usize;
        fn CGDisplayPixelsHigh(display: CGDirectDisplayID) -> usize;
        fn CGDisplayCopyDisplayMode(display: CGDirectDisplayID) -> *mut c_void;
        fn CGDisplayModeGetPixelWidth(mode: *mut c_void) -> usize;
        fn CGDisplayModeGetPixelHeight(mode: *mut c_void) -> usize;
        fn CGDisplayModeRelease(mode: *mut c_void);
        fn CGDisplayRegisterReconfigurationCallback(
            callback: CGDisplayReconfigurationCallBack,
            user_info: *mut c_void,
        ) -> CGError;
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFRunLoopGetMain() -> *mut c_void;
        fn CFRunLoopRun();
        fn CFRunLoopStop(rl: *mut c_void);
    }

    #[link(name = "objc", kind = "dylib")]
    extern "C" {
        fn objc_getClass(name: *const c_char) -> *mut c_void;
        fn objc_allocateClassPair(
            superclass: *mut c_void,
            name: *const c_char,
            extra_bytes: usize,
        ) -> *mut c_void;
        fn objc_registerClassPair(cls: *mut c_void);
        fn class_addMethod(
            cls: *mut c_void,
            name: *mut c_void,
            imp: *const c_void,
            types: *const c_char,
        ) -> bool;
        fn sel_registerName(name: *const c_char) -> *mut c_void;
        fn objc_autoreleasePoolPush() -> *mut c_void;
        fn objc_autoreleasePoolPop(pool: *mut c_void);
        fn objc_msgSend();
        #[cfg(target_arch = "x86_64")]
        fn objc_msgSend_stret();
    }

    /// RAII guard for an Objective-C autorelease pool on worker and main-thread calls.
    struct AutoreleasePool(*mut c_void);

    impl AutoreleasePool {
        fn new() -> Self {
            // SAFETY: Pushes a fresh Objective-C autorelease pool bound to the current thread.
            Self(unsafe { objc_autoreleasePoolPush() })
        }
    }

    impl Drop for AutoreleasePool {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: Pops the matching pool token returned by `objc_autoreleasePoolPush`.
                unsafe { objc_autoreleasePoolPop(self.0) };
                self.0 = std::ptr::null_mut();
            }
        }
    }

    #[inline]
    fn msg_send_rect_fn() -> unsafe extern "C" fn(*mut c_void, *mut c_void) -> CGRect {
        // SAFETY: 32-byte `CGRect` uses `objc_msgSend_stret` on x86_64 and `objc_msgSend` on arm64.
        unsafe {
            #[cfg(target_arch = "x86_64")]
            {
                std::mem::transmute(objc_msgSend_stret as *const ())
            }
            #[cfg(not(target_arch = "x86_64"))]
            {
                std::mem::transmute(objc_msgSend as *const ())
            }
        }
    }

    #[inline]
    fn msg_send_insets_fn() -> unsafe extern "C" fn(*mut c_void, *mut c_void) -> NSEdgeInsets {
        // SAFETY: 32-byte `NSEdgeInsets` uses `objc_msgSend_stret` on x86_64 and `objc_msgSend` on arm64.
        unsafe {
            #[cfg(target_arch = "x86_64")]
            {
                std::mem::transmute(objc_msgSend_stret as *const ())
            }
            #[cfg(not(target_arch = "x86_64"))]
            {
                std::mem::transmute(objc_msgSend as *const ())
            }
        }
    }

    static DISPLAY_TX: OnceLock<Mutex<Option<mpsc::Sender<DisplayEvent>>>> = OnceLock::new();
    static OBSERVER_INIT: Once = Once::new();

    fn emit_event(ev: DisplayEvent) {
        let Some(lock) = DISPLAY_TX.get() else {
            return;
        };
        let Ok(guard) = lock.lock() else {
            return;
        };
        let Some(tx) = guard.as_ref() else {
            return;
        };
        let _ = tx.send(ev);
    }

    extern "C" fn on_display_reconfigured(
        _display: CGDirectDisplayID,
        flags: CGDisplayChangeSummaryFlags,
        _user_info: *mut c_void,
    ) {
        // Ignore the preliminary `kCGDisplayBeginConfigurationFlag` (bit 0).
        if (flags & 1) != 0 {
            return;
        }
        emit_event(DisplayEvent::DisplayChanged);
    }

    extern "C" fn observer_on_theme_changed(
        _this: *mut c_void,
        _cmd: *mut c_void,
        _note: *mut c_void,
    ) {
        emit_event(DisplayEvent::ThemeChanged);
    }

    extern "C" fn observer_on_wake(_this: *mut c_void, _cmd: *mut c_void, _note: *mut c_void) {
        emit_event(DisplayEvent::WakeFromSleep);
    }

    extern "C" fn observer_on_screen_params(
        _this: *mut c_void,
        _cmd: *mut c_void,
        _note: *mut c_void,
    ) {
        emit_event(DisplayEvent::DisplayChanged);
    }

    extern "C" fn observer_on_day_changed(
        _this: *mut c_void,
        _cmd: *mut c_void,
        _note: *mut c_void,
    ) {
        emit_event(DisplayEvent::DateChanged);
    }

    extern "C" fn observer_on_timezone_changed(
        _this: *mut c_void,
        _cmd: *mut c_void,
        _note: *mut c_void,
    ) {
        emit_event(DisplayEvent::TimeChanged);
    }

    unsafe fn ns_string(text: &str) -> *mut c_void {
        let Ok(cstr) = CString::new(text) else {
            return std::ptr::null_mut();
        };
        // SAFETY: Caller invokes on a thread with an active autorelease pool; null checks guard
        // class/selector resolution before calling `+[NSString stringWithUTF8String:]`.
        unsafe {
            let cls = objc_getClass(b"NSString\0".as_ptr().cast());
            if cls.is_null() {
                return std::ptr::null_mut();
            }
            let msg_cstr: unsafe extern "C" fn(
                *mut c_void,
                *mut c_void,
                *const c_char,
            ) -> *mut c_void = std::mem::transmute(objc_msgSend as *const ());
            msg_cstr(
                cls,
                sel_registerName(b"stringWithUTF8String:\0".as_ptr().cast()),
                cstr.as_ptr(),
            )
        }
    }

    unsafe fn add_observer(
        center: *mut c_void,
        observer: *mut c_void,
        selector: *mut c_void,
        notification_name: &str,
    ) {
        if center.is_null() || observer.is_null() {
            return;
        }
        // SAFETY: `center` and `observer` are non-null AppKit/Objective-C objects, and
        // `selector` matches the `v@:@` signature registered on `GridMatNotificationObserver`.
        unsafe {
            let name_obj = ns_string(notification_name);
            if name_obj.is_null() {
                return;
            }
            let msg_add: unsafe extern "C" fn(
                *mut c_void,
                *mut c_void,
                *mut c_void,
                *mut c_void,
                *mut c_void,
                *mut c_void,
            ) = std::mem::transmute(objc_msgSend as *const ());
            msg_add(
                center,
                sel_registerName(b"addObserver:selector:name:object:\0".as_ptr().cast()),
                observer,
                selector,
                name_obj,
                std::ptr::null_mut(),
            );
        }
    }

    fn register_appkit_observers() {
        OBSERVER_INIT.call_once(|| {
            let _pool = AutoreleasePool::new();
            // SAFETY: Allocates one process-lifetime Objective-C observer class inheriting from
            // `NSObject`, adds three `v@:@` notification methods, and subscribes to AppKit centers.
            unsafe {
                let nsobject = objc_getClass(b"NSObject\0".as_ptr().cast());
                if nsobject.is_null() {
                    return;
                }
                let cls_name = b"GridMatNotificationObserver\0".as_ptr().cast();
                let mut obs_cls = objc_getClass(cls_name);
                if obs_cls.is_null() {
                    obs_cls = objc_allocateClassPair(nsobject, cls_name, 0);
                    if obs_cls.is_null() {
                        return;
                    }
                    let sel_theme = sel_registerName(b"onThemeChanged:\0".as_ptr().cast());
                    let sel_wake = sel_registerName(b"onSystemWake:\0".as_ptr().cast());
                    let sel_params = sel_registerName(b"onScreenParamsChanged:\0".as_ptr().cast());
                    let sel_day = sel_registerName(b"onCalendarDayChanged:\0".as_ptr().cast());
                    let sel_tz = sel_registerName(b"onTimeZoneChanged:\0".as_ptr().cast());
                    let sig = b"v@:@\0".as_ptr().cast();
                    class_addMethod(
                        obs_cls,
                        sel_theme,
                        observer_on_theme_changed as *const () as *const c_void,
                        sig,
                    );
                    class_addMethod(
                        obs_cls,
                        sel_wake,
                        observer_on_wake as *const () as *const c_void,
                        sig,
                    );
                    class_addMethod(
                        obs_cls,
                        sel_params,
                        observer_on_screen_params as *const () as *const c_void,
                        sig,
                    );
                    class_addMethod(
                        obs_cls,
                        sel_day,
                        observer_on_day_changed as *const () as *const c_void,
                        sig,
                    );
                    class_addMethod(
                        obs_cls,
                        sel_tz,
                        observer_on_timezone_changed as *const () as *const c_void,
                        sig,
                    );
                    objc_registerClassPair(obs_cls);
                }

                let msg_ptr: unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
                    std::mem::transmute(objc_msgSend as *const ());
                let observer = msg_ptr(obs_cls, sel_registerName(b"new\0".as_ptr().cast()));
                if observer.is_null() {
                    return;
                }

                let dist_cls = objc_getClass(b"NSDistributedNotificationCenter\0".as_ptr().cast());
                if !dist_cls.is_null() {
                    let dist = msg_ptr(
                        dist_cls,
                        sel_registerName(b"defaultCenter\0".as_ptr().cast()),
                    );
                    add_observer(
                        dist,
                        observer,
                        sel_registerName(b"onThemeChanged:\0".as_ptr().cast()),
                        "AppleInterfaceThemeChangedNotification",
                    );
                }

                let ws_cls = objc_getClass(b"NSWorkspace\0".as_ptr().cast());
                if !ws_cls.is_null() {
                    let ws = msg_ptr(
                        ws_cls,
                        sel_registerName(b"sharedWorkspace\0".as_ptr().cast()),
                    );
                    if !ws.is_null() {
                        let ws_nc = msg_ptr(
                            ws,
                            sel_registerName(b"notificationCenter\0".as_ptr().cast()),
                        );
                        add_observer(
                            ws_nc,
                            observer,
                            sel_registerName(b"onSystemWake:\0".as_ptr().cast()),
                            "NSWorkspaceDidWakeNotification",
                        );
                    }
                }

                let nc_cls = objc_getClass(b"NSNotificationCenter\0".as_ptr().cast());
                if !nc_cls.is_null() {
                    let nc = msg_ptr(nc_cls, sel_registerName(b"defaultCenter\0".as_ptr().cast()));
                    add_observer(
                        nc,
                        observer,
                        sel_registerName(b"onScreenParamsChanged:\0".as_ptr().cast()),
                        "NSApplicationDidChangeScreenParametersNotification",
                    );
                    add_observer(
                        nc,
                        observer,
                        sel_registerName(b"onCalendarDayChanged:\0".as_ptr().cast()),
                        "NSCalendarDayChangedNotification",
                    );
                    add_observer(
                        nc,
                        observer,
                        sel_registerName(b"onTimeZoneChanged:\0".as_ptr().cast()),
                        "NSSystemTimeZoneDidChangeNotification",
                    );
                }
            }
        });
    }

    /// Initializes `NSApplication` as a Dock-less accessory process for the native menu-bar tray.
    pub fn init_macos_accessory_app() {
        // SAFETY: Configures `NSApplication.sharedApplication` activation policy on the main thread.
        unsafe {
            let app_cls = objc_getClass(b"NSApplication\0".as_ptr().cast());
            if app_cls.is_null() {
                return;
            }
            let msg_ptr: unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
                std::mem::transmute(objc_msgSend as *const ());
            let msg_policy: unsafe extern "C" fn(*mut c_void, *mut c_void, isize) -> bool =
                std::mem::transmute(objc_msgSend as *const ());
            let app = msg_ptr(
                app_cls,
                sel_registerName(b"sharedApplication\0".as_ptr().cast()),
            );
            if !app.is_null() {
                let _ = msg_policy(
                    app,
                    sel_registerName(b"setActivationPolicy:\0".as_ptr().cast()),
                    NS_APP_ACTIVATION_POLICY_ACCESSORY,
                );
            }
        }
    }

    /// Blocks on `[NSApplication.sharedApplication run]` (`0.0%` idle CPU) so `NSStatusItem`
    /// menus and AppKit notifications dispatch natively until [`stop_macos_main_loop`].
    pub fn run_macos_main_loop() {
        // SAFETY: Runs the main thread's AppKit event loop, falling back to CoreFoundation run loop.
        unsafe {
            let app_cls = objc_getClass(b"NSApplication\0".as_ptr().cast());
            if !app_cls.is_null() {
                let msg_ptr: unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
                    std::mem::transmute(objc_msgSend as *const ());
                let msg_void: unsafe extern "C" fn(*mut c_void, *mut c_void) =
                    std::mem::transmute(objc_msgSend as *const ());
                let app = msg_ptr(
                    app_cls,
                    sel_registerName(b"sharedApplication\0".as_ptr().cast()),
                );
                if !app.is_null() {
                    msg_void(app, sel_registerName(b"run\0".as_ptr().cast()));
                    return;
                }
            }
            CFRunLoopRun();
        }
    }

    /// Stops `[NSApplication run]` cleanly from any thread by posting a wake event and stopping
    /// the main CoreFoundation run loop.
    pub fn stop_macos_main_loop() {
        let _pool = AutoreleasePool::new();
        // SAFETY: Posts an `NSEventTypeApplicationDefined` (15) dummy event so `[NSApp run]` wakes
        // immediately after `[NSApp stop:nil]`, then stops the main CoreFoundation run loop.
        unsafe {
            let app_cls = objc_getClass(b"NSApplication\0".as_ptr().cast());
            if !app_cls.is_null() {
                let msg_ptr: unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
                    std::mem::transmute(objc_msgSend as *const ());
                let msg_stop: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) =
                    std::mem::transmute(objc_msgSend as *const ());
                let app = msg_ptr(
                    app_cls,
                    sel_registerName(b"sharedApplication\0".as_ptr().cast()),
                );
                if !app.is_null() {
                    msg_stop(
                        app,
                        sel_registerName(b"stop:\0".as_ptr().cast()),
                        std::ptr::null_mut(),
                    );
                    let ev_cls = objc_getClass(b"NSEvent\0".as_ptr().cast());
                    if !ev_cls.is_null() {
                        #[allow(clippy::type_complexity)]
                        let msg_other: unsafe extern "C" fn(
                            *mut c_void,
                            *mut c_void,
                            usize,
                            CGPoint,
                            usize,
                            f64,
                            isize,
                            *mut c_void,
                            i16,
                            isize,
                            isize,
                        )
                            -> *mut c_void = std::mem::transmute(objc_msgSend as *const ());
                        let msg_post: unsafe extern "C" fn(
                            *mut c_void,
                            *mut c_void,
                            *mut c_void,
                            bool,
                        ) = std::mem::transmute(objc_msgSend as *const ());
                        let ev = msg_other(
                            ev_cls,
                            sel_registerName(
                                b"otherEventWithType:location:modifierFlags:timestamp:windowNumber:context:subtype:data1:data2:\0"
                                    .as_ptr()
                                    .cast(),
                            ),
                            15, // NSEventTypeApplicationDefined
                            CGPoint { x: 0.0, y: 0.0 },
                            0,
                            0.0,
                            0,
                            std::ptr::null_mut(),
                            0,
                            0,
                            0,
                        );
                        if !ev.is_null() {
                            msg_post(
                                app,
                                sel_registerName(b"postEvent:atStart:\0".as_ptr().cast()),
                                ev,
                                true,
                            );
                        }
                    }
                }
            }
            let rl = CFRunLoopGetMain();
            if !rl.is_null() {
                CFRunLoopStop(rl);
            }
        }
    }

    /// Queries the live macOS local timezone UTC offset in minutes via `NSTimeZone`.
    pub fn query_macos_tz_offset_minutes() -> i32 {
        let _pool = AutoreleasePool::new();
        // SAFETY: `NSTimeZone` class/selectors are null-checked with exact Objective-C ABIs.
        unsafe {
            let cls = objc_getClass(b"NSTimeZone\0".as_ptr().cast());
            if cls.is_null() {
                return 0;
            }
            let msg_void: unsafe extern "C" fn(*mut c_void, *mut c_void) =
                std::mem::transmute(objc_msgSend as *const ());
            let msg_ptr: unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
                std::mem::transmute(objc_msgSend as *const ());
            let msg_isize: unsafe extern "C" fn(*mut c_void, *mut c_void) -> isize =
                std::mem::transmute(objc_msgSend as *const ());
            msg_void(
                cls,
                sel_registerName(b"resetSystemTimeZone\0".as_ptr().cast()),
            );
            let tz = msg_ptr(cls, sel_registerName(b"localTimeZone\0".as_ptr().cast()));
            if tz.is_null() {
                return 0;
            }
            let secs = msg_isize(tz, sel_registerName(b"secondsFromGMT\0".as_ptr().cast()));
            ((secs / 60) as i32).clamp(-720, 840)
        }
    }

    /// Queries macOS Dark Mode from `NSUserDefaults.standardUserDefaults["AppleInterfaceStyle"]`.
    pub fn query_macos_dark_mode() -> bool {
        let _pool = AutoreleasePool::new();
        // SAFETY: All AppKit/Foundation class and selector lookups are null-checked with exact ABIs.
        unsafe {
            let cls = objc_getClass(b"NSUserDefaults\0".as_ptr().cast());
            if cls.is_null() {
                return false;
            }
            let msg_ptr: unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
                std::mem::transmute(objc_msgSend as *const ());
            let msg_ptr1: unsafe extern "C" fn(
                *mut c_void,
                *mut c_void,
                *mut c_void,
            ) -> *mut c_void = std::mem::transmute(objc_msgSend as *const ());
            let msg_cstr_ret: unsafe extern "C" fn(*mut c_void, *mut c_void) -> *const c_char =
                std::mem::transmute(objc_msgSend as *const ());

            let defaults = msg_ptr(
                cls,
                sel_registerName(b"standardUserDefaults\0".as_ptr().cast()),
            );
            if defaults.is_null() {
                return false;
            }
            let key = ns_string("AppleInterfaceStyle");
            if key.is_null() {
                return false;
            }
            let value = msg_ptr1(
                defaults,
                sel_registerName(b"stringForKey:\0".as_ptr().cast()),
                key,
            );
            if value.is_null() {
                return is_apple_dark_interface_style(None);
            }
            let utf8 = msg_cstr_ret(value, sel_registerName(b"UTF8String\0".as_ptr().cast()));
            if utf8.is_null() {
                return false;
            }
            is_apple_dark_interface_style(CStr::from_ptr(utf8).to_str().ok())
        }
    }

    /// Registers CoreGraphics reconfiguration, theme, wake, and screen-parameter listeners.
    pub fn register_macos_display_listener(
        tx: mpsc::Sender<DisplayEvent>,
    ) -> Result<(), SyncError> {
        let cell = DISPLAY_TX.get_or_init(|| Mutex::new(None));
        *cell
            .lock()
            .map_err(|_| SyncError::EnumerationFailed("macOS listener lock poisoned".into()))? =
            Some(tx);

        // SAFETY: `on_display_reconfigured` has `'static` lifetime and matches CoreGraphics'
        // C callback ABI; `user_info` is null and never dereferenced.
        let err = unsafe {
            CGDisplayRegisterReconfigurationCallback(on_display_reconfigured, std::ptr::null_mut())
        };
        if err != 0 {
            return Err(SyncError::EnumerationFailed(format!(
                "CGDisplayRegisterReconfigurationCallback failed: {err}"
            )));
        }
        register_appkit_observers();
        Ok(())
    }

    unsafe fn find_nsscreen_for_display_id(display_id: CGDirectDisplayID) -> *mut c_void {
        // SAFETY: Runs under an active autorelease pool; every Objective-C class, array,
        // screen, and dictionary return pointer is null-checked before dereferencing.
        unsafe {
            let ns_screen = objc_getClass(b"NSScreen\0".as_ptr().cast());
            if ns_screen.is_null() {
                return std::ptr::null_mut();
            }
            let msg_ptr: unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
                std::mem::transmute(objc_msgSend as *const ());
            let msg_usize: unsafe extern "C" fn(*mut c_void, *mut c_void) -> usize =
                std::mem::transmute(objc_msgSend as *const ());
            let msg_idx: unsafe extern "C" fn(*mut c_void, *mut c_void, usize) -> *mut c_void =
                std::mem::transmute(objc_msgSend as *const ());
            let msg_ptr1: unsafe extern "C" fn(
                *mut c_void,
                *mut c_void,
                *mut c_void,
            ) -> *mut c_void = std::mem::transmute(objc_msgSend as *const ());
            let msg_u32: unsafe extern "C" fn(*mut c_void, *mut c_void) -> u32 =
                std::mem::transmute(objc_msgSend as *const ());

            let screens = msg_ptr(ns_screen, sel_registerName(b"screens\0".as_ptr().cast()));
            if screens.is_null() {
                return std::ptr::null_mut();
            }
            let count = msg_usize(screens, sel_registerName(b"count\0".as_ptr().cast()));
            let key_num = ns_string("NSScreenNumber");
            let sel_obj_at = sel_registerName(b"objectAtIndex:\0".as_ptr().cast());
            let sel_desc = sel_registerName(b"deviceDescription\0".as_ptr().cast());
            let sel_for_key = sel_registerName(b"objectForKey:\0".as_ptr().cast());
            let sel_uint = sel_registerName(b"unsignedIntValue\0".as_ptr().cast());

            for i in 0..count {
                let screen = msg_idx(screens, sel_obj_at, i);
                if screen.is_null() {
                    continue;
                }
                if !key_num.is_null() {
                    let desc = msg_ptr(screen, sel_desc);
                    if !desc.is_null() {
                        let num_obj = msg_ptr1(desc, sel_for_key, key_num);
                        if !num_obj.is_null() && msg_u32(num_obj, sel_uint) == display_id {
                            return screen;
                        }
                    }
                }
            }
            if count > 0 {
                msg_idx(screens, sel_obj_at, 0)
            } else {
                std::ptr::null_mut()
            }
        }
    }

    /// Enumerates active displays via CoreGraphics (physical Retina mode) and queries matching
    /// `NSScreen` safe areas.
    pub fn enumerate_macos_displays() -> Result<Vec<DisplayGeometry>, SyncError> {
        let _pool = AutoreleasePool::new();
        let mut ids = [0u32; 32];
        let mut count = 0u32;
        // SAFETY: `ids` has space for 32 `CGDirectDisplayID` values and `count` is a valid
        // writable stack pointer.
        let err = unsafe { CGGetActiveDisplayList(ids.len() as u32, ids.as_mut_ptr(), &mut count) };
        if err != 0 {
            return Err(SyncError::EnumerationFailed(format!(
                "CGGetActiveDisplayList failed: {err}"
            )));
        }

        let mut results = Vec::new();
        for &display_id in &ids[..(count as usize).min(ids.len())] {
            let (scale_factor, safe_insets) = query_nsscreen_metrics(display_id);
            // SAFETY: `display_id` was just returned as active by CoreGraphics; mode is released.
            let (width_px, height_px, size_mm) = unsafe {
                let mode = CGDisplayCopyDisplayMode(display_id);
                let (w_px, h_px) = if !mode.is_null() {
                    let dims = (
                        CGDisplayModeGetPixelWidth(mode) as u32,
                        CGDisplayModeGetPixelHeight(mode) as u32,
                    );
                    CGDisplayModeRelease(mode);
                    dims
                } else {
                    (
                        (CGDisplayPixelsWide(display_id) as f64 * scale_factor as f64).round()
                            as u32,
                        (CGDisplayPixelsHigh(display_id) as f64 * scale_factor as f64).round()
                            as u32,
                    )
                };
                (w_px, h_px, CGDisplayScreenSize(display_id))
            };
            results.push(DisplayGeometry {
                monitor_id: format!("cg-{display_id}"),
                width_px: width_px.max(1),
                height_px: height_px.max(1),
                scale_factor,
                edid_width_mm: (size_mm.width > 0.0).then_some(size_mm.width),
                edid_height_mm: (size_mm.height > 0.0).then_some(size_mm.height),
                safe_insets,
                dpi_override: None,
                is_oled: false,
            });
        }
        Ok(results)
    }

    fn query_nsscreen_metrics(display_id: CGDirectDisplayID) -> (f32, SafeInsets) {
        // SAFETY: Objective-C runtime class/selector lookups are null-checked; `objc_msgSend_stret`
        // is used on x86_64 for 32-byte `CGRect` and `NSEdgeInsets` returns.
        unsafe {
            let screen = find_nsscreen_for_display_id(display_id);
            if screen.is_null() {
                return (1.0, SafeInsets::default());
            }
            let msg_f64: unsafe extern "C" fn(*mut c_void, *mut c_void) -> f64 =
                std::mem::transmute(objc_msgSend as *const ());
            let msg_responds: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> bool =
                std::mem::transmute(objc_msgSend as *const ());
            let msg_rect = msg_send_rect_fn();
            let msg_insets = msg_send_insets_fn();

            let scale = msg_f64(
                screen,
                sel_registerName(b"backingScaleFactor\0".as_ptr().cast()),
            )
            .clamp(0.5, 8.0) as f32;
            let frame = msg_rect(screen, sel_registerName(b"frame\0".as_ptr().cast()));
            let visible = msg_rect(screen, sel_registerName(b"visibleFrame\0".as_ptr().cast()));
            let sel_safe = sel_registerName(b"safeAreaInsets\0".as_ptr().cast());
            let sel_responds = sel_registerName(b"respondsToSelector:\0".as_ptr().cast());
            let safe = if msg_responds(screen, sel_responds, sel_safe) {
                msg_insets(screen, sel_safe)
            } else {
                NSEdgeInsets {
                    top: 0.0,
                    left: 0.0,
                    bottom: 0.0,
                    right: 0.0,
                }
            };

            let to_px = |pts: f64| (pts.max(0.0) * scale as f64).round() as u32;
            let top = to_px(
                ((frame.origin.y + frame.size.height) - (visible.origin.y + visible.size.height))
                    .max(safe.top),
            );
            let bottom = to_px((visible.origin.y - frame.origin.y).max(safe.bottom));
            let left = to_px((visible.origin.x - frame.origin.x).max(safe.left));
            let right = to_px(
                ((frame.origin.x + frame.size.width) - (visible.origin.x + visible.size.width))
                    .max(safe.right),
            );
            (
                scale,
                SafeInsets {
                    top,
                    right,
                    bottom,
                    left,
                },
            )
        }
    }

    /// macOS CoreGraphics [`DisplayProvider`].
    #[derive(Debug, Default)]
    pub struct MacOsDisplayProvider;

    impl DisplayProvider for MacOsDisplayProvider {
        fn enumerate(&mut self) -> Result<Vec<DisplayGeometry>, SyncError> {
            enumerate_macos_displays()
        }
    }

    /// macOS `NSWorkspace.setDesktopImageURL:forScreen:options:error:` applier with per-screen matching.
    #[derive(Debug, Default)]
    pub struct MacOsWallpaperApplier;

    impl WallpaperApplier for MacOsWallpaperApplier {
        fn apply(
            &mut self,
            monitor_id: &str,
            image_path: &Path,
            _display: &DisplayGeometry,
        ) -> Result<(), ApplyError> {
            let _pool = AutoreleasePool::new();
            let path_str = image_path
                .to_str()
                .ok_or_else(|| ApplyError::permanent("non-UTF-8 wallpaper path"))?;
            let target_id = parse_cg_monitor_id(monitor_id);

            // SAFETY: Calls AppKit `NSString`, `NSURL`, `NSScreen`, `NSWorkspace` selectors
            // with verified null checks and exact C ABI signatures.
            unsafe {
                let ns_url_cls = objc_getClass(b"NSURL\0".as_ptr().cast());
                let ns_screen_cls = objc_getClass(b"NSScreen\0".as_ptr().cast());
                let ns_workspace_cls = objc_getClass(b"NSWorkspace\0".as_ptr().cast());
                let ns_dict_cls = objc_getClass(b"NSDictionary\0".as_ptr().cast());
                if ns_url_cls.is_null()
                    || ns_screen_cls.is_null()
                    || ns_workspace_cls.is_null()
                    || ns_dict_cls.is_null()
                {
                    return Err(ApplyError::permanent("AppKit classes unavailable"));
                }

                let msg_ptr1: unsafe extern "C" fn(
                    *mut c_void,
                    *mut c_void,
                    *mut c_void,
                ) -> *mut c_void = std::mem::transmute(objc_msgSend as *const ());
                let msg_ptr: unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
                    std::mem::transmute(objc_msgSend as *const ());
                let msg_set: unsafe extern "C" fn(
                    *mut c_void,
                    *mut c_void,
                    *mut c_void,
                    *mut c_void,
                    *mut c_void,
                    *mut *mut c_void,
                ) -> bool = std::mem::transmute(objc_msgSend as *const ());

                let path_obj = ns_string(path_str);
                if path_obj.is_null() {
                    return Err(ApplyError::permanent(
                        "NSString stringWithUTF8String returned nil",
                    ));
                }
                let url_obj = msg_ptr1(
                    ns_url_cls,
                    sel_registerName(b"fileURLWithPath:\0".as_ptr().cast()),
                    path_obj,
                );
                let screen = match target_id {
                    Some(id) => find_nsscreen_for_display_id(id),
                    None => msg_ptr(
                        ns_screen_cls,
                        sel_registerName(b"mainScreen\0".as_ptr().cast()),
                    ),
                };
                let workspace = msg_ptr(
                    ns_workspace_cls,
                    sel_registerName(b"sharedWorkspace\0".as_ptr().cast()),
                );
                let options = msg_ptr(
                    ns_dict_cls,
                    sel_registerName(b"dictionary\0".as_ptr().cast()),
                );
                if url_obj.is_null() || screen.is_null() || workspace.is_null() || options.is_null()
                {
                    return Err(ApplyError::transient(
                        "AppKit returned nil screen/workspace/url/options",
                    ));
                }
                let mut err: *mut c_void = std::ptr::null_mut();
                let ok = msg_set(
                    workspace,
                    sel_registerName(
                        b"setDesktopImageURL:forScreen:options:error:\0"
                            .as_ptr()
                            .cast(),
                    ),
                    url_obj,
                    screen,
                    options,
                    &mut err,
                );
                if ok {
                    Ok(())
                } else {
                    Err(ApplyError::transient("setDesktopImageURL returned NO"))
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cache::tests::PrivateTestDir;
    use crate::cache::write_wallpaper_atomic;

    #[test]
    fn rotates_a_and_b_slots_and_cleans_up_previous_file() {
        let dir = PrivateTestDir::new("macos-slot");
        let mut rotator = MacOsSlotRotator::new();

        let p1 = rotator.plan_next("cg-1001");
        assert!(p1.next_filename.ends_with("_a.png"));
        assert!(p1.previous_filename.is_none());
        let f1 = write_wallpaper_atomic(&dir.path, &p1.next_filename, b"frame-1").expect("write a");
        rotator
            .commit_and_cleanup("cg-1001", &p1, &dir.path)
            .expect("commit a");
        assert!(f1.exists());

        let p2 = rotator.plan_next("cg-1001");
        assert!(p2.next_filename.ends_with("_b.png"));
        assert_eq!(
            p2.previous_filename.as_deref(),
            Some(p1.next_filename.as_str())
        );
        let f2 = write_wallpaper_atomic(&dir.path, &p2.next_filename, b"frame-2").expect("write b");
        rotator
            .commit_and_cleanup("cg-1001", &p2, &dir.path)
            .expect("commit b");
        assert!(f2.exists());
        assert!(
            !f1.exists(),
            "previous _a slot must be removed after commit"
        );

        let (next, prev) = rotator.next_pair("cg-1001");
        assert!(next.ends_with("_a.png"));
        assert!(prev.as_deref().is_some_and(|s| s.ends_with("_b.png")));
        assert_eq!(rotator.active_slot("cg-1001"), Some('a'));

        // Independent monitor tracks its own slot state.
        let (other_next, other_prev) = rotator.next_pair("cg-2002");
        assert!(other_next.ends_with("_a.png"));
        assert!(other_prev.is_none());
    }

    #[test]
    fn parses_cg_monitor_id_and_apple_dark_style() {
        assert_eq!(parse_cg_monitor_id("cg-69734208"), Some(69_734_208));
        assert_eq!(parse_cg_monitor_id("DP-1"), None);
        assert_eq!(parse_cg_monitor_id("cg-abc"), None);

        assert!(is_apple_dark_interface_style(Some("Dark")));
        assert!(is_apple_dark_interface_style(Some("dark")));
        assert!(!is_apple_dark_interface_style(Some("Light")));
        assert!(!is_apple_dark_interface_style(None));
    }
}
