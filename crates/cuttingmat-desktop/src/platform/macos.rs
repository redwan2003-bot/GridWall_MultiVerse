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

#[cfg(target_os = "macos")]
pub mod native {
    use std::ffi::{c_char, c_void, CString};
    use std::path::Path;
    use std::sync::{mpsc, Mutex, OnceLock};

    use cuttingmat_core::{DisplayGeometry, SafeInsets};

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
        fn CGDisplayRegisterReconfigurationCallback(
            callback: CGDisplayReconfigurationCallBack,
            user_info: *mut c_void,
        ) -> CGError;
    }

    #[link(name = "objc", kind = "dylib")]
    extern "C" {
        fn objc_getClass(name: *const c_char) -> *mut c_void;
        fn sel_registerName(name: *const c_char) -> *mut c_void;
        fn objc_msgSend();
    }

    static DISPLAY_TX: OnceLock<Mutex<Option<mpsc::Sender<DisplayEvent>>>> = OnceLock::new();

    extern "C" fn on_display_reconfigured(
        _display: CGDirectDisplayID,
        flags: CGDisplayChangeSummaryFlags,
        _user_info: *mut c_void,
    ) {
        // Ignore the preliminary `kCGDisplayBeginConfigurationFlag` (bit 0).
        if (flags & 1) != 0 {
            return;
        }
        if let Some(lock) = DISPLAY_TX.get() {
            if let Ok(guard) = lock.lock() {
                if let Some(tx) = guard.as_ref() {
                    let _ = tx.send(DisplayEvent::DisplayChanged);
                }
            }
        }
    }

    /// Registers CoreGraphics display reconfiguration listener forwarding to `tx`.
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
        Ok(())
    }

    /// Enumerates active displays via CoreGraphics and queries `NSScreen` safe areas.
    pub fn enumerate_macos_displays() -> Result<Vec<DisplayGeometry>, SyncError> {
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
            // SAFETY: `display_id` was just returned as active by CoreGraphics.
            let (width_px, height_px, size_mm) = unsafe {
                (
                    CGDisplayPixelsWide(display_id) as u32,
                    CGDisplayPixelsHigh(display_id) as u32,
                    CGDisplayScreenSize(display_id),
                )
            };
            let (scale_factor, safe_insets) = query_nsscreen_metrics(display_id);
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

    fn query_nsscreen_metrics(_display_id: CGDirectDisplayID) -> (f32, SafeInsets) {
        // SAFETY: Objective-C runtime class/selector lookups are null-checked; `objc_msgSend`
        // is cast to the exact ABI signature of each queried AppKit selector.
        unsafe {
            let cls_name = CString::new("NSScreen").unwrap_or_default();
            let ns_screen = objc_getClass(cls_name.as_ptr());
            if ns_screen.is_null() {
                return (1.0, SafeInsets::default());
            }
            let sel_screens = sel_registerName(b"screens\0".as_ptr().cast());
            let sel_count = sel_registerName(b"count\0".as_ptr().cast());
            let sel_obj_at = sel_registerName(b"objectAtIndex:\0".as_ptr().cast());
            let sel_scale = sel_registerName(b"backingScaleFactor\0".as_ptr().cast());
            let sel_frame = sel_registerName(b"frame\0".as_ptr().cast());
            let sel_visible = sel_registerName(b"visibleFrame\0".as_ptr().cast());
            let sel_safe = sel_registerName(b"safeAreaInsets\0".as_ptr().cast());

            let msg_ptr: unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
                std::mem::transmute(objc_msgSend as *const ());
            let msg_usize: unsafe extern "C" fn(*mut c_void, *mut c_void) -> usize =
                std::mem::transmute(objc_msgSend as *const ());
            let msg_idx: unsafe extern "C" fn(*mut c_void, *mut c_void, usize) -> *mut c_void =
                std::mem::transmute(objc_msgSend as *const ());
            let msg_f64: unsafe extern "C" fn(*mut c_void, *mut c_void) -> f64 =
                std::mem::transmute(objc_msgSend as *const ());
            let msg_rect: unsafe extern "C" fn(*mut c_void, *mut c_void) -> CGRect =
                std::mem::transmute(objc_msgSend as *const ());
            let msg_insets: unsafe extern "C" fn(*mut c_void, *mut c_void) -> NSEdgeInsets =
                std::mem::transmute(objc_msgSend as *const ());

            let screens = msg_ptr(ns_screen, sel_screens);
            if screens.is_null() || msg_usize(screens, sel_count) == 0 {
                return (1.0, SafeInsets::default());
            }
            let screen = msg_idx(screens, sel_obj_at, 0);
            if screen.is_null() {
                return (1.0, SafeInsets::default());
            }
            let scale = msg_f64(screen, sel_scale).clamp(0.5, 8.0) as f32;
            let frame = msg_rect(screen, sel_frame);
            let visible = msg_rect(screen, sel_visible);
            let safe = msg_insets(screen, sel_safe);

            let top = ((frame.origin.y + frame.size.height)
                - (visible.origin.y + visible.size.height))
                .max(safe.top)
                .max(0.0) as u32;
            let bottom = (visible.origin.y - frame.origin.y)
                .max(safe.bottom)
                .max(0.0) as u32;
            let left = (visible.origin.x - frame.origin.x).max(safe.left).max(0.0) as u32;
            let right = ((frame.origin.x + frame.size.width)
                - (visible.origin.x + visible.size.width))
                .max(safe.right)
                .max(0.0) as u32;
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

    /// macOS `NSWorkspace.setDesktopImageURL:forScreen:options:error:` applier.
    #[derive(Debug, Default)]
    pub struct MacOsWallpaperApplier;

    impl WallpaperApplier for MacOsWallpaperApplier {
        fn apply(
            &mut self,
            _monitor_id: &str,
            image_path: &Path,
            _display: &DisplayGeometry,
        ) -> Result<(), ApplyError> {
            let path_str = image_path
                .to_str()
                .ok_or_else(|| ApplyError::permanent("non-UTF-8 wallpaper path"))?;
            let c_path = CString::new(path_str)
                .map_err(|_| ApplyError::permanent("wallpaper path contains NUL"))?;

            // SAFETY: Calls AppKit `NSString`, `NSURL`, `NSScreen`, `NSWorkspace` selectors
            // with verified null checks and exact C ABI signatures.
            unsafe {
                let ns_string_cls = objc_getClass(b"NSString\0".as_ptr().cast());
                let ns_url_cls = objc_getClass(b"NSURL\0".as_ptr().cast());
                let ns_screen_cls = objc_getClass(b"NSScreen\0".as_ptr().cast());
                let ns_workspace_cls = objc_getClass(b"NSWorkspace\0".as_ptr().cast());
                let ns_dict_cls = objc_getClass(b"NSDictionary\0".as_ptr().cast());
                if ns_string_cls.is_null()
                    || ns_url_cls.is_null()
                    || ns_screen_cls.is_null()
                    || ns_workspace_cls.is_null()
                    || ns_dict_cls.is_null()
                {
                    return Err(ApplyError::permanent("AppKit classes unavailable"));
                }

                let msg_cstr: unsafe extern "C" fn(
                    *mut c_void,
                    *mut c_void,
                    *const c_char,
                ) -> *mut c_void = std::mem::transmute(objc_msgSend as *const ());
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

                let path_obj = msg_cstr(
                    ns_string_cls,
                    sel_registerName(b"stringWithUTF8String:\0".as_ptr().cast()),
                    c_path.as_ptr(),
                );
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
                let screen = msg_ptr(
                    ns_screen_cls,
                    sel_registerName(b"mainScreen\0".as_ptr().cast()),
                );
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
}
