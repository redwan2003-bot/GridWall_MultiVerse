//! Lightweight resident display-sync daemon (`< 20 MB` idle RSS target).
//!
//! Strictly avoids initializing `eframe`, `egui`, OpenGL, EGL, GLX, or Mesa drivers.
//! Spawns `--settings` as a separate short-lived child process when requested from the tray menu.

use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};

use thiserror::Error;

use crate::cache::{
    load_or_init_desktop_config, resolve_private_cache_dir, resolve_private_config_path, CacheError,
};
use crate::sync_engine::{DisplayEvent, SyncEngine, SyncEngineConfig};
use crate::telemetry::{init_tracing_subscriber, redact_pii, TelemetryRecorder};

/// Errors returned when starting the resident display-sync daemon.
#[derive(Debug, Error)]
pub enum DaemonError {
    #[error("cache initialization failed: {0}")]
    Cache(#[from] CacheError),
    #[error("failed to spawn settings UI process: {0}")]
    SpawnSettings(std::io::Error),
    #[error("platform adapter unavailable on this OS")]
    UnsupportedPlatform,
}

/// Handle allowing clean, non-polling daemon shutdown by signaling `DisplayEvent::Shutdown`.
#[derive(Clone)]
pub struct ShutdownHandle {
    flag: Arc<AtomicBool>,
    tx: mpsc::Sender<DisplayEvent>,
}

impl ShutdownHandle {
    /// Signals the daemon loop to exit immediately without waiting for any poll interval.
    pub fn trigger(&self) {
        self.flag.store(true, Ordering::SeqCst);
        let _ = self.tx.send(DisplayEvent::Shutdown);
    }

    /// Returns whether shutdown has been requested.
    pub fn is_requested(&self) -> bool {
        self.flag.load(Ordering::SeqCst)
    }
}

/// Spawns the standalone `--settings` configurator child process safely (no shell).
pub fn spawn_settings_process() -> Result<(), DaemonError> {
    let exe = std::env::current_exe().map_err(DaemonError::SpawnSettings)?;
    let _child = Command::new(exe)
        .arg("--settings")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(DaemonError::SpawnSettings)?;
    Ok(())
}

/// Builds a crisp 16×16 clean-room RGBA cutting-mat icon procedurally for the system tray.
#[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
fn build_procedural_tray_icon() -> Option<tray_icon::Icon> {
    const SIZE: u32 = 16;
    let mut rgba = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let is_border = x == 0 || y == 0 || x == SIZE - 1 || y == SIZE - 1;
            let is_grid = x % 4 == 0 || y % 4 == 0;
            let px = if is_border {
                [0x9D, 0xCB, 0xB8, 0xFF]
            } else if is_grid {
                [0x53, 0x86, 0x72, 0xFF]
            } else {
                [0x1A, 0x35, 0x2C, 0xFF]
            };
            rgba.extend_from_slice(&px);
        }
    }
    tray_icon::Icon::from_rgba(rgba, SIZE, SIZE).ok()
}

/// Attempts to create the cross-platform system tray icon (`KSNI` on Linux, native on Win/macOS).
///
/// On Linux, gracefully returns `None` when no D-Bus session bus is present (e.g., minimal Xvfb)
/// or when no StatusNotifierHost is registered.
#[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
pub(crate) fn try_start_tray(tx: mpsc::Sender<DisplayEvent>) -> Option<tray_icon::TrayIcon> {
    #[cfg(target_os = "linux")]
    {
        let has_dbus = std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_some_and(|v| !v.is_empty());
        if !has_dbus {
            tracing::info!("DBUS_SESSION_BUS_ADDRESS absent; running daemon headless without tray");
            return None;
        }
    }

    let menu = tray_icon::menu::Menu::new();
    let item_settings = tray_icon::menu::MenuItem::with_id("settings", "Settings...", true, None);
    let item_reapply = tray_icon::menu::MenuItem::with_id("reapply", "Re-apply Now", true, None);
    let item_reload = tray_icon::menu::MenuItem::with_id("reload", "Reload Config", true, None);
    let separator = tray_icon::menu::PredefinedMenuItem::separator();
    let item_quit = tray_icon::menu::MenuItem::with_id("quit", "Quit GridMat", true, None);

    let _ = menu.append(&item_settings);
    let _ = menu.append(&item_reapply);
    let _ = menu.append(&item_reload);
    let _ = menu.append(&separator);
    let _ = menu.append(&item_quit);

    tray_icon::menu::MenuEvent::set_event_handler(Some(Arc::new(move |ev| {
        match ev.id.0.as_str() {
            "settings" => {
                if let Err(err) = spawn_settings_process() {
                    tracing::warn!(error = %redact_pii(&err.to_string()), "failed to launch settings UI");
                }
            }
            "reapply" => {
                let _ = tx.send(DisplayEvent::ForceReapply);
            }
            "reload" => {
                let _ = tx.send(DisplayEvent::ConfigReloaded);
            }
            "quit" => {
                let _ = tx.send(DisplayEvent::Shutdown);
            }
            _ => {}
        }
    })));

    let icon = build_procedural_tray_icon()?;
    match tray_icon::TrayIconBuilder::new()
        .with_tooltip("GridMat — Procedural Cutting-Mat Wallpapers")
        .with_menu(Box::new(menu))
        .with_icon(icon)
        .build()
    {
        Ok(tray) => {
            tracing::info!("system tray icon initialized");
            Some(tray)
        }
        Err(err) => {
            tracing::info!(
                error = %redact_pii(&err.to_string()),
                "tray host unavailable; continuing headless event-driven"
            );
            None
        }
    }
}

/// Runs the resident event-driven display-sync daemon until shutdown.
pub fn run_daemon() -> Result<(), DaemonError> {
    let cache_dir = resolve_private_cache_dir()?;
    let config_path = resolve_private_config_path()?;
    let log_dir = cache_dir.join("logs");

    let (_log_guard, telemetry) = match TelemetryRecorder::with_log_dir(&log_dir) {
        Ok(rec) => {
            let guard = rec.writer().map(init_tracing_subscriber);
            (guard, rec)
        }
        Err(err) => {
            eprintln!(
                "gridmat warning: telemetry file disabled ({})",
                redact_pii(&err.to_string())
            );
            (None, TelemetryRecorder::in_memory())
        }
    };

    let (config, recovery_warning) = load_or_init_desktop_config(&config_path);
    if let Some(warn) = recovery_warning {
        tracing::warn!(warning = %redact_pii(&warn), "config recovered with defaults");
    }

    let (tx, rx) = mpsc::channel::<DisplayEvent>();
    let _shutdown = ShutdownHandle {
        flag: Arc::new(AtomicBool::new(false)),
        tx: tx.clone(),
    };

    #[cfg(target_os = "linux")]
    {
        use crate::platform::linux::{
            detect_compositor, native, query_linux_dark_mode, LinuxWallpaperApplier,
        };

        let _tray = try_start_tray(tx.clone());

        let compositor = detect_compositor();
        let engine_cfg = SyncEngineConfig {
            os_dark_mode: query_linux_dark_mode(),
            show_hud_on_update: true,
            ..SyncEngineConfig::default()
        };

        // Attach strictly event-driven OS display listener (0.0% idle CPU).
        let listener_started = if std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty())
        {
            match native::spawn_wayland_listener(tx.clone()) {
                Ok(()) => true,
                Err(err) => {
                    tracing::warn!(
                        error = %redact_pii(&err.to_string()),
                        "Wayland listener failed; falling back to X11 if available"
                    );
                    false
                }
            }
        } else {
            false
        };

        if !listener_started && std::env::var_os("DISPLAY").is_some_and(|v| !v.is_empty()) {
            match native::spawn_x11_listener(tx.clone()) {
                Ok(()) => {}
                Err(err) => {
                    tracing::warn!(
                        error = %redact_pii(&err.to_string()),
                        "X11 RandR listener unavailable; running on manual/tray events only"
                    );
                }
            }
        }
        if let Err(err) = native::spawn_login1_wake_listener(tx.clone()) {
            tracing::info!(
                error = %redact_pii(&err.to_string()),
                "login1 sleep/wake listener unavailable; relying on midnight timer"
            );
        }

        let provider = native::LinuxDisplayProvider;
        let applier = LinuxWallpaperApplier::new(cache_dir.clone(), compositor);
        let mut engine =
            SyncEngine::new(provider, applier, cache_dir, config, engine_cfg, telemetry)
                .with_config_path(config_path)
                .with_dark_mode_query(query_linux_dark_mode)
                .with_hud_notifier(crate::platform::trigger_desktop_glass_hud);

        // Initial pass on startup.
        let _ = engine.reconcile_once(DisplayEvent::ForceReapply, true);
        engine.run_event_loop(rx);
        Ok(())
    }

    #[cfg(target_os = "macos")]
    {
        use crate::platform::macos::native::{
            init_macos_accessory_app, query_macos_dark_mode, register_macos_display_listener,
            run_macos_main_loop, stop_macos_main_loop, MacOsDisplayProvider, MacOsWallpaperApplier,
        };

        init_macos_accessory_app();
        let _tray = try_start_tray(tx.clone());
        if let Err(err) = register_macos_display_listener(tx) {
            tracing::warn!(error = %redact_pii(&err.to_string()), "macOS display listener failed");
        }
        let engine_cfg = SyncEngineConfig {
            os_dark_mode: query_macos_dark_mode(),
            show_hud_on_update: true,
            ..SyncEngineConfig::default()
        };
        let mut engine = SyncEngine::new(
            MacOsDisplayProvider,
            MacOsWallpaperApplier,
            cache_dir,
            config,
            engine_cfg,
            telemetry,
        )
        .with_config_path(config_path)
        .with_dark_mode_query(query_macos_dark_mode)
        .with_hud_notifier(crate::platform::trigger_desktop_glass_hud);

        let worker = std::thread::Builder::new()
            .name("gridmat-sync-engine".to_string())
            .spawn(move || {
                let _ = engine.reconcile_once(DisplayEvent::ForceReapply, true);
                engine.run_event_loop(rx);
                stop_macos_main_loop();
            })
            .map_err(DaemonError::SpawnSettings)?;

        run_macos_main_loop();
        let _ = worker.join();
        Ok(())
    }

    #[cfg(target_os = "windows")]
    {
        use crate::platform::windows::native::{
            broadcast_windows_config_reload, is_windows_daemon_running, query_windows_dark_mode,
            spawn_windows_listener, WindowsDisplayProvider, WindowsWallpaperApplier,
        };

        if is_windows_daemon_running() {
            broadcast_windows_config_reload();
            return Ok(());
        }

        let tray_tx = tx.clone();
        let _listener_guard =
            match spawn_windows_listener(tx, Some(Box::new(move || try_start_tray(tray_tx)))) {
                Ok(guard) => Some(guard),
                Err(err) => {
                    tracing::warn!(error = %redact_pii(&err.to_string()), "Win32 listener failed");
                    None
                }
            };
        let engine_cfg = SyncEngineConfig {
            os_dark_mode: query_windows_dark_mode(),
            show_hud_on_update: true,
            ..SyncEngineConfig::default()
        };
        let mut engine = SyncEngine::new(
            WindowsDisplayProvider,
            WindowsWallpaperApplier::default(),
            cache_dir,
            config,
            engine_cfg,
            telemetry,
        )
        .with_config_path(config_path)
        .with_dark_mode_query(query_windows_dark_mode)
        .with_hud_notifier(crate::platform::trigger_desktop_glass_hud);
        let _ = engine.reconcile_once(DisplayEvent::ForceReapply, true);
        engine.run_event_loop(rx);
        Ok(())
    }

    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    {
        let _ = (rx, telemetry, config, config_path, cache_dir);
        Err(DaemonError::UnsupportedPlatform)
    }
}
