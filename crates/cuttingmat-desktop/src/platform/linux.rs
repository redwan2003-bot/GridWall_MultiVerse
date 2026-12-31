//! Linux display adapter: pure-Rust X11 RandR (`x11rb`), Wayland `wl_output`,
//! compositor detection, and shell-free wallpaper setters.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

use cuttingmat_core::{DisplayGeometry, SafeInsets};

use crate::platform::{validate_canonical_cache_file, validate_monitor_id};
use crate::sync_engine::{ApplyError, SyncError, WallpaperApplier};

#[cfg(target_os = "linux")]
use std::sync::mpsc;

#[cfg(target_os = "linux")]
use crate::sync_engine::{DisplayEvent, DisplayProvider};

/// Detected Linux desktop/compositor wallpaper backend.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinuxCompositor {
    Gnome,
    Kde,
    Wlroots,
    X11,
    Headless,
}

/// Queries the active Linux local timezone offset in minutes from `/etc/localtime`
/// using the pure-Rust TZif parser (zero `unsafe`, bounded to `64 KiB`).
pub fn query_linux_tz_offset_minutes() -> i32 {
    use std::io::Read;
    let Ok(file) = std::fs::File::open("/etc/localtime") else {
        return 0;
    };
    let mut buf = Vec::new();
    if file.take(65_536).read_to_end(&mut buf).is_err() {
        return 0;
    }
    let now_secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    cuttingmat_core::parse_tzif_offset_minutes(&buf, now_secs as i64).unwrap_or(0)
}

/// Detects the active Linux compositor from standard desktop session environment variables.
pub fn detect_compositor() -> LinuxCompositor {
    let wayland = std::env::var("WAYLAND_DISPLAY").ok();
    let x11 = std::env::var("DISPLAY").ok();
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").ok();
    detect_compositor_from_env(wayland.as_deref(), x11.as_deref(), desktop.as_deref())
}

/// Pure compositor detector parameterized for deterministic unit testing.
pub fn detect_compositor_from_env(
    wayland_display: Option<&str>,
    x11_display: Option<&str>,
    xdg_current_desktop: Option<&str>,
) -> LinuxCompositor {
    let wayland_active = wayland_display.is_some_and(|v| !v.trim().is_empty());
    let x11_active = x11_display.is_some_and(|v| !v.trim().is_empty());

    if let Some(desktop) = xdg_current_desktop.map(|d| d.to_ascii_lowercase()) {
        for token in desktop.split(':').map(str::trim) {
            if matches!(token, "gnome" | "ubuntu" | "unity" | "budgie" | "cinnamon")
                || token.contains("gnome")
            {
                return LinuxCompositor::Gnome;
            }
            if matches!(token, "kde" | "plasma") || token.contains("plasma") {
                return LinuxCompositor::Kde;
            }
            if matches!(
                token,
                "sway" | "hyprland" | "river" | "niri" | "wlroots" | "wayfire" | "labwc"
            ) || token.contains("wlroots")
                || token.contains("hyprland")
            {
                return LinuxCompositor::Wlroots;
            }
        }
    }

    if wayland_active {
        LinuxCompositor::Wlroots
    } else if x11_active {
        LinuxCompositor::X11
    } else {
        LinuxCompositor::Headless
    }
}

/// Percent-encodes a UTF-8 filesystem path into an RFC 3986 `file://` URI for `gsettings`.
pub fn path_to_file_uri(path: &Path) -> Result<String, SyncError> {
    let raw = path
        .to_str()
        .ok_or_else(|| SyncError::InvalidCachePath("non-UTF-8 wallpaper path".to_string()))?;
    if !raw.starts_with('/') {
        return Err(SyncError::InvalidCachePath(
            "file URI requires an absolute canonical path".to_string(),
        ));
    }
    let mut uri = String::with_capacity("file://".len() + raw.len() + 16);
    uri.push_str("file://");
    for &b in raw.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'/' | b'-' | b'_' | b'.' | b'~') {
            uri.push(b as char);
        } else {
            use std::fmt::Write;
            let _ = write!(&mut uri, "%{b:02X}");
        }
    }
    Ok(uri)
}

/// Builds shell-free discrete `(binary, args)` invocations for applying a wallpaper.
pub fn build_apply_commands(
    compositor: LinuxCompositor,
    monitor_id: &str,
    canonical_path: &Path,
    has_swww: bool,
) -> Result<Vec<(String, Vec<String>)>, SyncError> {
    let safe_id = validate_monitor_id(monitor_id)?;
    let path_str = canonical_path
        .to_str()
        .ok_or_else(|| SyncError::InvalidCachePath("non-UTF-8 wallpaper path".to_string()))?;
    if path_str.contains('\0') {
        return Err(SyncError::InvalidCachePath(
            "wallpaper path contains NUL byte".to_string(),
        ));
    }

    let commands = match compositor {
        LinuxCompositor::Gnome => {
            let uri = path_to_file_uri(canonical_path)?;
            vec![
                (
                    "gsettings".to_string(),
                    vec![
                        "set".to_string(),
                        "org.gnome.desktop.background".to_string(),
                        "picture-uri".to_string(),
                        uri.clone(),
                    ],
                ),
                (
                    "gsettings".to_string(),
                    vec![
                        "set".to_string(),
                        "org.gnome.desktop.background".to_string(),
                        "picture-uri-dark".to_string(),
                        uri,
                    ],
                ),
                (
                    "gsettings".to_string(),
                    vec![
                        "set".to_string(),
                        "org.gnome.desktop.background".to_string(),
                        "picture-options".to_string(),
                        "centered".to_string(),
                    ],
                ),
            ]
        }
        LinuxCompositor::Wlroots => {
            if has_swww {
                let mut args = vec!["img".to_string()];
                if safe_id != "screen-0" {
                    args.push("--outputs".to_string());
                    args.push(safe_id.to_string());
                }
                args.push("--resize".to_string());
                args.push("no".to_string());
                args.push(path_str.to_string());
                vec![("swww".to_string(), args)]
            } else {
                let mut args = Vec::new();
                if safe_id != "screen-0" {
                    args.push("-o".to_string());
                    args.push(safe_id.to_string());
                }
                args.push("-i".to_string());
                args.push(path_str.to_string());
                args.push("-m".to_string());
                args.push("center".to_string());
                vec![("swaybg".to_string(), args)]
            }
        }
        LinuxCompositor::Kde => vec![(
            "plasma-apply-wallpaperimage".to_string(),
            vec![path_str.to_string()],
        )],
        LinuxCompositor::X11 => vec![(
            "feh".to_string(),
            vec![
                "--no-fehbg".to_string(),
                "--bg-center".to_string(),
                path_str.to_string(),
            ],
        )],
        LinuxCompositor::Headless => Vec::new(),
    };

    Ok(commands)
}

/// Checks whether a binary exists in `$PATH` without invoking a shell.
fn binary_in_path(name: &str) -> bool {
    let Some(path_var) = std::env::var_os("PATH") else {
        return false;
    };
    std::env::split_paths(&path_var).any(|dir| {
        let candidate = dir.join(name);
        candidate.is_file()
    })
}

/// Computes per-output [`SafeInsets`] from an X11 `_NET_WORKAREA` rectangle.
pub fn compute_workarea_insets(
    output_rect: (i32, i32, u32, u32),
    workarea_rect: (i32, i32, u32, u32),
) -> SafeInsets {
    let (out_x, out_y, out_w, out_h) = output_rect;
    let (work_x, work_y, work_w, work_h) = workarea_rect;
    let out_right = out_x.saturating_add(out_w as i32);
    let out_bottom = out_y.saturating_add(out_h as i32);
    let work_right = work_x.saturating_add(work_w as i32);
    let work_bottom = work_y.saturating_add(work_h as i32);

    let int_left = out_x.max(work_x);
    let int_top = out_y.max(work_y);
    let int_right = out_right.min(work_right);
    let int_bottom = out_bottom.min(work_bottom);

    if int_right <= int_left || int_bottom <= int_top {
        return SafeInsets::default();
    }

    SafeInsets {
        left: (int_left - out_x).max(0) as u32,
        top: (int_top - out_y).max(0) as u32,
        right: (out_right - int_right).max(0) as u32,
        bottom: (out_bottom - int_bottom).max(0) as u32,
    }
}

/// Shell-free Linux wallpaper applier confined strictly to the private cache directory.
pub struct LinuxWallpaperApplier {
    cache_dir: PathBuf,
    compositor: LinuxCompositor,
    has_swww: bool,
    swaybg_children: HashMap<String, Child>,
}

impl LinuxWallpaperApplier {
    /// Creates a new applier for the detected compositor and private cache root.
    pub fn new(cache_dir: PathBuf, compositor: LinuxCompositor) -> Self {
        let has_swww = matches!(compositor, LinuxCompositor::Wlroots) && binary_in_path("swww");
        Self {
            cache_dir,
            compositor,
            has_swww,
            swaybg_children: HashMap::new(),
        }
    }

    /// Returns the detected compositor backend.
    pub fn compositor(&self) -> LinuxCompositor {
        self.compositor
    }
}

impl Drop for LinuxWallpaperApplier {
    fn drop(&mut self) {
        for (_, mut child) in self.swaybg_children.drain() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl WallpaperApplier for LinuxWallpaperApplier {
    fn apply(
        &mut self,
        monitor_id: &str,
        image_path: &Path,
        _display: &DisplayGeometry,
    ) -> Result<(), ApplyError> {
        let canonical = validate_canonical_cache_file(image_path, &self.cache_dir)
            .map_err(|e| ApplyError::permanent(e.to_string()))?;
        let commands = build_apply_commands(self.compositor, monitor_id, &canonical, self.has_swww)
            .map_err(|e| ApplyError::permanent(e.to_string()))?;

        if commands.is_empty() {
            return Ok(());
        }

        for (prog, args) in commands {
            if prog == "swaybg" {
                if let Some(mut prev) = self.swaybg_children.remove(monitor_id) {
                    let _ = prev.kill();
                    let _ = prev.wait();
                }
                let child = Command::new(&prog)
                    .args(&args)
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                    .map_err(|e| ApplyError::transient(format!("failed to spawn {prog}: {e}")))?;
                self.swaybg_children.insert(monitor_id.to_string(), child);
                continue;
            }

            let status = Command::new(&prog)
                .args(&args)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::piped())
                .output()
                .map_err(|e| {
                    let transient = e.kind() == std::io::ErrorKind::WouldBlock
                        || e.kind() == std::io::ErrorKind::Interrupted
                        || e.kind() == std::io::ErrorKind::TimedOut;
                    if transient {
                        ApplyError::transient(format!("failed to execute {prog}: {e}"))
                    } else {
                        ApplyError::permanent(format!("failed to execute {prog}: {e}"))
                    }
                })?;

            if !status.status.success() {
                let stderr = String::from_utf8_lossy(&status.stderr);
                let msg = format!("{prog} exited with {}: {}", status.status, stderr.trim());
                let lower = msg.to_ascii_lowercase();
                let transient = lower.contains("busy")
                    || lower.contains("temporarily unavailable")
                    || lower.contains("connection refused");
                return Err(if transient {
                    ApplyError::transient(msg)
                } else {
                    ApplyError::permanent(msg)
                });
            }
        }
        Ok(())
    }
}

/// Attempts to query GNOME dark-mode preference without invoking a shell.
pub fn query_linux_dark_mode() -> bool {
    let output = Command::new("gsettings")
        .args(["get", "org.gnome.desktop.interface", "color-scheme"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output();
    match output {
        Ok(out) if out.status.success() => {
            let text = String::from_utf8_lossy(&out.stdout).to_ascii_lowercase();
            !text.contains("prefer-light")
        }
        _ => true,
    }
}

/// Sanitizes an OS-provided output name into a valid monitor ID.
#[cfg(target_os = "linux")]
fn sanitize_os_output_name(raw: &str, fallback_index: usize) -> String {
    let filtered: String = raw
        .bytes()
        .filter(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b':' | b'-'))
        .take(64)
        .map(|b| b as char)
        .collect();
    let trimmed = filtered.trim_start_matches('-');
    if validate_monitor_id(trimmed).is_ok() {
        trimmed.to_string()
    } else {
        format!("output-{fallback_index}")
    }
}

#[cfg(target_os = "linux")]
pub mod native {
    use super::*;
    use wayland_client::protocol::{wl_output, wl_registry};
    use wayland_client::{Connection, Dispatch, EventQueue, QueueHandle, WEnum};
    use x11rb::connection::Connection as X11Connection;
    use x11rb::protocol::randr::{self, Connection as RandrConnection, NotifyMask};
    use x11rb::protocol::xproto::{AtomEnum, ConnectionExt as XprotoExt};
    use x11rb::protocol::Event as X11Event;
    use x11rb::rust_connection::RustConnection;

    /// Pure-Rust X11 RandR display enumerator (zero `unsafe` code).
    pub fn enumerate_x11_displays() -> Result<Vec<DisplayGeometry>, SyncError> {
        let (conn, screen_num) = RustConnection::connect(None)
            .map_err(|e| SyncError::EnumerationFailed(format!("X11 connect failed: {e}")))?;
        let setup = conn.setup();
        let screen = setup
            .roots
            .get(screen_num)
            .ok_or_else(|| SyncError::EnumerationFailed("missing X11 screen".to_string()))?;
        let root = screen.root;

        let workarea = query_net_workarea(&conn, root);

        let mut displays = Vec::new();
        if let Ok(cookie) = randr::get_screen_resources_current(&conn, root) {
            if let Ok(resources) = cookie.reply() {
                for (idx, &output) in resources.outputs.iter().enumerate() {
                    let Ok(info_cookie) =
                        randr::get_output_info(&conn, output, resources.config_timestamp)
                    else {
                        continue;
                    };
                    let Ok(info) = info_cookie.reply() else {
                        continue;
                    };
                    if info.connection != RandrConnection::CONNECTED || info.crtc == 0 {
                        continue;
                    }
                    let Ok(crtc_cookie) =
                        randr::get_crtc_info(&conn, info.crtc, resources.config_timestamp)
                    else {
                        continue;
                    };
                    let Ok(crtc) = crtc_cookie.reply() else {
                        continue;
                    };
                    if crtc.width == 0 || crtc.height == 0 {
                        continue;
                    }

                    let raw_name = String::from_utf8_lossy(&info.name);
                    let monitor_id = sanitize_os_output_name(&raw_name, idx);
                    let safe_insets = match workarea {
                        Some((wx, wy, ww, wh)) => compute_workarea_insets(
                            (
                                crtc.x as i32,
                                crtc.y as i32,
                                crtc.width as u32,
                                crtc.height as u32,
                            ),
                            (wx, wy, ww, wh),
                        ),
                        None => SafeInsets::default(),
                    };

                    displays.push(DisplayGeometry {
                        monitor_id,
                        width_px: crtc.width as u32,
                        height_px: crtc.height as u32,
                        scale_factor: 1.0,
                        edid_width_mm: (info.mm_width > 0).then_some(info.mm_width as f64),
                        edid_height_mm: (info.mm_height > 0).then_some(info.mm_height as f64),
                        safe_insets,
                        dpi_override: None,
                        is_oled: false,
                    });
                }
            }
        }

        if displays.is_empty() && screen.width_in_pixels > 0 && screen.height_in_pixels > 0 {
            let safe_insets = match workarea {
                Some((wx, wy, ww, wh)) => compute_workarea_insets(
                    (
                        0,
                        0,
                        screen.width_in_pixels as u32,
                        screen.height_in_pixels as u32,
                    ),
                    (wx, wy, ww, wh),
                ),
                None => SafeInsets::default(),
            };
            displays.push(DisplayGeometry {
                monitor_id: "screen-0".to_string(),
                width_px: screen.width_in_pixels as u32,
                height_px: screen.height_in_pixels as u32,
                scale_factor: 1.0,
                edid_width_mm: (screen.width_in_millimeters > 0)
                    .then_some(screen.width_in_millimeters as f64),
                edid_height_mm: (screen.height_in_millimeters > 0)
                    .then_some(screen.height_in_millimeters as f64),
                safe_insets,
                dpi_override: None,
                is_oled: false,
            });
        }

        Ok(displays)
    }

    fn query_net_workarea(conn: &RustConnection, root: u32) -> Option<(i32, i32, u32, u32)> {
        let atom = conn
            .intern_atom(false, b"_NET_WORKAREA")
            .ok()?
            .reply()
            .ok()?
            .atom;
        let reply = conn
            .get_property(false, root, atom, AtomEnum::CARDINAL, 0, 4)
            .ok()?
            .reply()
            .ok()?;
        let mut iter = reply.value32()?;
        let x = iter.next()? as i32;
        let y = iter.next()? as i32;
        let w = iter.next()?;
        let h = iter.next()?;
        Some((x, y, w, h))
    }

    /// Blocks strictly on X11 RandR events (`0.0%` idle CPU) and forwards [`DisplayEvent`].
    pub fn spawn_x11_listener(tx: mpsc::Sender<DisplayEvent>) -> Result<(), SyncError> {
        let (conn, screen_num) = RustConnection::connect(None)
            .map_err(|e| SyncError::EnumerationFailed(format!("X11 connect failed: {e}")))?;
        let root = conn
            .setup()
            .roots
            .get(screen_num)
            .ok_or_else(|| SyncError::EnumerationFailed("missing X11 screen".to_string()))?
            .root;

        randr::select_input(
            &conn,
            root,
            NotifyMask::SCREEN_CHANGE | NotifyMask::OUTPUT_CHANGE | NotifyMask::CRTC_CHANGE,
        )
        .map_err(|e| SyncError::EnumerationFailed(format!("RandR select_input failed: {e}")))?;
        conn.flush()
            .map_err(|e| SyncError::EnumerationFailed(format!("X11 flush failed: {e}")))?;

        std::thread::Builder::new()
            .name("gridmat-x11-listener".to_string())
            .spawn(move || loop {
                match conn.wait_for_event() {
                    Ok(X11Event::RandrScreenChangeNotify(_)) | Ok(X11Event::RandrNotify(_)) => {
                        if tx.send(DisplayEvent::DisplayChanged).is_err() {
                            break;
                        }
                    }
                    Ok(_) => {}
                    Err(_) => break,
                }
            })
            .map_err(|e| SyncError::EnumerationFailed(format!("spawn X11 thread failed: {e}")))?;
        Ok(())
    }

    #[derive(Debug, Default)]
    struct WaylandOutputInfo {
        name: Option<String>,
        width_px: u32,
        height_px: u32,
        physical_width_mm: Option<f64>,
        physical_height_mm: Option<f64>,
        scale_factor: f32,
    }

    struct WaylandState {
        outputs: HashMap<u32, WaylandOutputInfo>,
        notify_tx: Option<mpsc::Sender<DisplayEvent>>,
    }

    impl WaylandState {
        fn to_geometries(&self) -> Vec<DisplayGeometry> {
            let mut items: Vec<(&u32, &WaylandOutputInfo)> = self.outputs.iter().collect();
            items.sort_by_key(|(k, _)| *k);
            items
                .into_iter()
                .enumerate()
                .filter_map(|(idx, (global_name, info))| {
                    if info.width_px == 0 || info.height_px == 0 {
                        return None;
                    }
                    let raw_name = info.name.as_deref().unwrap_or("wl-output");
                    let monitor_id = if info.name.is_some() {
                        sanitize_os_output_name(raw_name, idx)
                    } else {
                        format!("wl-output-{global_name}")
                    };
                    Some(DisplayGeometry {
                        monitor_id,
                        width_px: info.width_px,
                        height_px: info.height_px,
                        scale_factor: if info.scale_factor > 0.0 {
                            info.scale_factor
                        } else {
                            1.0
                        },
                        edid_width_mm: info.physical_width_mm,
                        edid_height_mm: info.physical_height_mm,
                        safe_insets: SafeInsets::default(),
                        dpi_override: None,
                        is_oled: false,
                    })
                })
                .collect()
        }
    }

    impl Dispatch<wl_registry::WlRegistry, ()> for WaylandState {
        fn event(
            state: &mut Self,
            registry: &wl_registry::WlRegistry,
            event: wl_registry::Event,
            _: &(),
            _: &Connection,
            qh: &QueueHandle<Self>,
        ) {
            match event {
                wl_registry::Event::Global {
                    name,
                    interface,
                    version,
                } if interface == "wl_output" => {
                    let bind_ver = version.min(4);
                    let _ =
                        registry.bind::<wl_output::WlOutput, u32, Self>(name, bind_ver, qh, name);
                    state
                        .outputs
                        .entry(name)
                        .or_insert_with(|| WaylandOutputInfo {
                            scale_factor: 1.0,
                            ..WaylandOutputInfo::default()
                        });
                }
                wl_registry::Event::GlobalRemove { name }
                    if state.outputs.remove(&name).is_some() =>
                {
                    if let Some(tx) = &state.notify_tx {
                        let _ = tx.send(DisplayEvent::DisplayChanged);
                    }
                }
                _ => {}
            }
        }
    }

    impl Dispatch<wl_output::WlOutput, u32> for WaylandState {
        fn event(
            state: &mut Self,
            _: &wl_output::WlOutput,
            event: wl_output::Event,
            global_name: &u32,
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
            let entry = state.outputs.entry(*global_name).or_default();
            match event {
                wl_output::Event::Geometry {
                    physical_width,
                    physical_height,
                    ..
                } => {
                    entry.physical_width_mm = (physical_width > 0).then_some(physical_width as f64);
                    entry.physical_height_mm =
                        (physical_height > 0).then_some(physical_height as f64);
                }
                wl_output::Event::Mode {
                    flags,
                    width,
                    height,
                    ..
                } => {
                    let is_current = match flags {
                        WEnum::Value(mode) => mode.contains(wl_output::Mode::Current),
                        WEnum::Unknown(bits) => (bits & 1) != 0,
                    };
                    if is_current && width > 0 && height > 0 {
                        entry.width_px = width as u32;
                        entry.height_px = height as u32;
                    }
                }
                wl_output::Event::Scale { factor } => {
                    if factor > 0 {
                        entry.scale_factor = factor as f32;
                    }
                }
                wl_output::Event::Name { name } => {
                    entry.name = Some(name);
                }
                wl_output::Event::Done => {
                    if let Some(tx) = &state.notify_tx {
                        let _ = tx.send(DisplayEvent::DisplayChanged);
                    }
                }
                _ => {}
            }
        }
    }

    /// Queries Wayland `wl_output` globals and returns active display geometries.
    pub fn enumerate_wayland_displays() -> Result<Vec<DisplayGeometry>, SyncError> {
        let conn = Connection::connect_to_env()
            .map_err(|e| SyncError::EnumerationFailed(format!("Wayland connect failed: {e}")))?;
        let display = conn.display();
        let mut queue: EventQueue<WaylandState> = conn.new_event_queue();
        let qh = queue.handle();
        let _registry = display.get_registry(&qh, ());

        let mut state = WaylandState {
            outputs: HashMap::new(),
            notify_tx: None,
        };
        queue.roundtrip(&mut state).map_err(|e| {
            SyncError::EnumerationFailed(format!("Wayland roundtrip 1 failed: {e}"))
        })?;
        queue.roundtrip(&mut state).map_err(|e| {
            SyncError::EnumerationFailed(format!("Wayland roundtrip 2 failed: {e}"))
        })?;
        Ok(state.to_geometries())
    }

    /// Blocks strictly on the Wayland socket (`0.0%` idle CPU) and forwards output changes.
    pub fn spawn_wayland_listener(tx: mpsc::Sender<DisplayEvent>) -> Result<(), SyncError> {
        let conn = Connection::connect_to_env()
            .map_err(|e| SyncError::EnumerationFailed(format!("Wayland connect failed: {e}")))?;
        let display = conn.display();
        let mut queue: EventQueue<WaylandState> = conn.new_event_queue();
        let qh = queue.handle();
        let _registry = display.get_registry(&qh, ());

        let mut state = WaylandState {
            outputs: HashMap::new(),
            notify_tx: None,
        };
        queue
            .roundtrip(&mut state)
            .map_err(|e| SyncError::EnumerationFailed(format!("Wayland init failed: {e}")))?;
        queue
            .roundtrip(&mut state)
            .map_err(|e| SyncError::EnumerationFailed(format!("Wayland init 2 failed: {e}")))?;
        state.notify_tx = Some(tx);

        std::thread::Builder::new()
            .name("gridmat-wayland-listener".to_string())
            .spawn(move || loop {
                if queue.blocking_dispatch(&mut state).is_err() {
                    break;
                }
            })
            .map_err(|e| {
                SyncError::EnumerationFailed(format!("spawn Wayland thread failed: {e}"))
            })?;
        Ok(())
    }

    /// Spawns a shell-free D-Bus `org.freedesktop.login1` sleep/wake listener (`PrepareForSleep(false)`)
    /// so suspended Linux laptops immediately reconcile calendar rollover upon wake.
    pub fn spawn_login1_wake_listener(tx: mpsc::Sender<DisplayEvent>) -> Result<(), SyncError> {
        if !super::binary_in_path("gdbus") {
            return Err(SyncError::EnumerationFailed("gdbus not available".into()));
        }
        let mut child = std::process::Command::new("gdbus")
            .args([
                "monitor",
                "--system",
                "--dest",
                "org.freedesktop.login1",
                "--object-path",
                "/org/freedesktop/login1",
            ])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map_err(|e| SyncError::EnumerationFailed(format!("gdbus spawn failed: {e}")))?;

        let Some(stdout) = child.stdout.take() else {
            return Err(SyncError::EnumerationFailed("gdbus stdout missing".into()));
        };

        std::thread::Builder::new()
            .name("gridmat-login1-wake".to_string())
            .spawn(move || {
                use std::io::{BufRead, BufReader};
                let reader = BufReader::new(stdout);
                for line in reader.lines().map_while(Result::ok) {
                    if line.contains("PrepareForSleep")
                        && line.contains("false")
                        && tx.send(DisplayEvent::WakeFromSleep).is_err()
                    {
                        break;
                    }
                }
                let _ = child.wait();
            })
            .map_err(|e| {
                SyncError::EnumerationFailed(format!("spawn login1 thread failed: {e}"))
            })?;
        Ok(())
    }

    /// Linux [`DisplayProvider`] preferring Wayland `wl_output` and falling back to X11 RandR.
    #[derive(Debug, Default)]
    pub struct LinuxDisplayProvider;

    impl DisplayProvider for LinuxDisplayProvider {
        fn enumerate(&mut self) -> Result<Vec<DisplayGeometry>, SyncError> {
            if std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty()) {
                match enumerate_wayland_displays() {
                    Ok(list) if !list.is_empty() => return Ok(list),
                    Ok(_) | Err(_) => {}
                }
            }
            if std::env::var_os("DISPLAY").is_some_and(|v| !v.is_empty()) {
                return enumerate_x11_displays();
            }
            Ok(Vec::new())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_linux_compositors_accurately() {
        assert_eq!(
            detect_compositor_from_env(Some("wayland-0"), Some(":0"), Some("ubuntu:GNOME")),
            LinuxCompositor::Gnome
        );
        assert_eq!(
            detect_compositor_from_env(Some("wayland-0"), Some(":0"), Some("KDE")),
            LinuxCompositor::Kde
        );
        assert_eq!(
            detect_compositor_from_env(Some("wayland-0"), None, Some("Hyprland")),
            LinuxCompositor::Wlroots
        );
        assert_eq!(
            detect_compositor_from_env(Some("wayland-1"), None, None),
            LinuxCompositor::Wlroots
        );
        assert_eq!(
            detect_compositor_from_env(None, Some(":99"), None),
            LinuxCompositor::X11
        );
        assert_eq!(
            detect_compositor_from_env(None, None, None),
            LinuxCompositor::Headless
        );
    }

    #[test]
    fn builds_discrete_shell_free_apply_commands() {
        let path = Path::new("/home/user/.cache/gridmat/mat 01.png");

        let gnome = build_apply_commands(LinuxCompositor::Gnome, "DP-1", path, false)
            .expect("gnome commands");
        assert_eq!(gnome.len(), 3);
        assert_eq!(gnome[0].0, "gsettings");
        assert!(gnome[0].1[3].starts_with("file:///home/user/.cache/gridmat/mat%2001.png"));
        assert_eq!(gnome[2].1[3], "centered");

        let swww = build_apply_commands(LinuxCompositor::Wlroots, "HDMI-A-1", path, true)
            .expect("swww commands");
        assert_eq!(swww[0].0, "swww");
        assert!(swww[0].1.contains(&"--resize".to_string()));
        assert!(swww[0].1.contains(&"no".to_string()));

        let swaybg = build_apply_commands(LinuxCompositor::Wlroots, "DP-2", path, false)
            .expect("swaybg commands");
        assert_eq!(swaybg[0].0, "swaybg");
        assert_eq!(
            swaybg[0].1,
            vec!["-o", "DP-2", "-i", path.to_str().unwrap(), "-m", "center"]
        );

        let kde =
            build_apply_commands(LinuxCompositor::Kde, "DP-1", path, false).expect("kde commands");
        assert_eq!(kde[0].0, "plasma-apply-wallpaperimage");

        let feh =
            build_apply_commands(LinuxCompositor::X11, "DP-1", path, false).expect("feh commands");
        assert_eq!(feh[0].0, "feh");
        assert_eq!(feh[0].1[0], "--no-fehbg");
        assert_eq!(feh[0].1[1], "--bg-center");

        // Ensure monitor ID injection is rejected.
        assert!(
            build_apply_commands(LinuxCompositor::Wlroots, "DP-1;rm -rf /", path, true).is_err()
        );
        assert!(build_apply_commands(LinuxCompositor::Wlroots, "-o", path, false).is_err());

        for cmd_list in [gnome, swww, swaybg, kde, feh] {
            for (bin, _) in cmd_list {
                assert_ne!(bin, "sh");
                assert_ne!(bin, "bash");
                assert_ne!(bin, "cmd");
            }
        }
    }

    #[test]
    fn computes_workarea_insets_for_taskbars_and_panels() {
        let insets = compute_workarea_insets((0, 0, 1920, 1080), (0, 28, 1920, 1004));
        assert_eq!(
            insets,
            SafeInsets {
                top: 28,
                right: 0,
                bottom: 48,
                left: 0,
            }
        );
    }
}
