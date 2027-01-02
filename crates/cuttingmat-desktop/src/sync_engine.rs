//! Event-driven display synchronization state machine with `blake3` diffing,
//! parallel multi-monitor rendering (`rayon`), atomic caching, and retry backoff.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use cuttingmat_core::{
    compute_state_hash, encode_bmp, encode_png, next_local_midnight_utc_secs, render, AppMode,
    DisplayGeometry, GlassHudInfo, MatConfig, RuntimeState,
};
use rayon::prelude::*;
use thiserror::Error;

use crate::cache::{prune_stale_cache_files, write_wallpaper_atomic};
use crate::debounce::{
    FlushBatch, TrailingDebouncer, DEFAULT_DEBOUNCE_WINDOW, DEFAULT_MAX_DEBOUNCE_WAIT,
};
use crate::platform::macos::MacOsSlotRotator;
use crate::telemetry::{anonymize_monitor_id, redact_pii, SyncEventRecord, TelemetryRecorder};

/// Default exponential retry backoff delays on transient wallpaper apply errors.
pub const DEFAULT_RETRY_DELAYS: [Duration; 3] = [
    Duration::from_millis(500),
    Duration::from_millis(1500),
    Duration::from_millis(3000),
];

/// Display/system event consumed by [`SyncEngine`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisplayEvent {
    DisplayChanged,
    ThemeChanged,
    DateChanged,
    TimeChanged,
    WakeFromSleep,
    SessionUnlocked,
    ConfigReloaded,
    ForceReapply,
    Shutdown,
}

/// Error returned by a [`WallpaperApplier`] implementation.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("{message}")]
pub struct ApplyError {
    pub message: String,
    pub transient: bool,
    pub needs_reinit: bool,
}

impl ApplyError {
    /// Creates a retryable transient apply error.
    pub fn transient(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            transient: true,
            needs_reinit: false,
        }
    }

    /// Creates a non-retryable permanent apply error.
    pub fn permanent(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            transient: false,
            needs_reinit: false,
        }
    }
}

/// Errors emitted during display enumeration or path validation.
#[derive(Debug, Error)]
pub enum SyncError {
    #[error("display enumeration failed: {0}")]
    EnumerationFailed(String),
    #[error("invalid monitor identifier: {0}")]
    InvalidMonitorId(String),
    #[error("invalid cache wallpaper path: {0}")]
    InvalidCachePath(String),
}

/// Abstraction over OS monitor enumeration for testability and chaos fault injection.
pub trait DisplayProvider: Send {
    fn enumerate(&mut self) -> Result<Vec<DisplayGeometry>, SyncError>;
}

/// Abstraction over OS wallpaper application for testability and chaos fault injection.
pub trait WallpaperApplier: Send {
    fn apply(
        &mut self,
        monitor_id: &str,
        image_path: &Path,
        display: &DisplayGeometry,
    ) -> Result<(), ApplyError>;
}

/// Tunable runtime settings for [`SyncEngine`].
#[derive(Debug, Clone)]
pub struct SyncEngineConfig {
    pub debounce_window: Duration,
    pub max_debounce_wait: Duration,
    pub retry_delays: [Duration; 3],
    pub os_dark_mode: bool,
    pub reduced_motion: bool,
    pub low_power_mode: bool,
    pub rotate_slots: bool,
    pub use_bmp: bool,
    pub show_hud_on_update: bool,
}

impl Default for SyncEngineConfig {
    fn default() -> Self {
        Self {
            debounce_window: DEFAULT_DEBOUNCE_WINDOW,
            max_debounce_wait: DEFAULT_MAX_DEBOUNCE_WAIT,
            retry_delays: DEFAULT_RETRY_DELAYS,
            os_dark_mode: true,
            reduced_motion: false,
            low_power_mode: false,
            rotate_slots: cfg!(target_os = "macos"),
            use_bmp: cfg!(target_os = "windows"),
            show_hud_on_update: false,
        }
    }
}

/// Summary of one reconciliation pass across all active monitors.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReconcileReport {
    pub coalesced_count: usize,
    pub total_monitors: usize,
    pub cache_hits: usize,
    pub rendered: usize,
    pub applied: usize,
    pub failures: usize,
    pub retries: usize,
}

struct PreparedRender {
    display: DisplayGeometry,
    state_hash: [u8; 32],
    encoded_bytes: Vec<u8>,
    render_ms: u64,
}

/// Core event-driven synchronization engine.
pub struct SyncEngine<P: DisplayProvider, A: WallpaperApplier> {
    provider: P,
    applier: A,
    cache_dir: PathBuf,
    config: MatConfig,
    engine_cfg: SyncEngineConfig,
    config_path: Option<PathBuf>,
    last_applied_hashes: HashMap<String, [u8; 32]>,
    degraded_status: Option<String>,
    telemetry: TelemetryRecorder,
    slot_rotator: MacOsSlotRotator,
    dark_mode_query: Option<Box<dyn Fn() -> bool + Send>>,
    hud_notifier: Option<HudNotifier>,
}

type HudNotifier = Box<dyn Fn(&GlassHudInfo) + Send>;

impl<P: DisplayProvider, A: WallpaperApplier> SyncEngine<P, A> {
    /// Creates a new synchronization engine.
    pub fn new(
        provider: P,
        applier: A,
        cache_dir: PathBuf,
        config: MatConfig,
        engine_cfg: SyncEngineConfig,
        telemetry: TelemetryRecorder,
    ) -> Self {
        Self {
            provider,
            applier,
            cache_dir,
            config: config.clamped(),
            engine_cfg,
            config_path: None,
            last_applied_hashes: HashMap::new(),
            degraded_status: None,
            telemetry,
            slot_rotator: MacOsSlotRotator::new(),
            dark_mode_query: None,
            hud_notifier: None,
        }
    }

    /// Attaches a HUD notifier callback invoked when a live wallpaper update is applied.
    pub fn with_hud_notifier(mut self, notifier: impl Fn(&GlassHudInfo) + Send + 'static) -> Self {
        self.hud_notifier = Some(Box::new(notifier));
        self
    }

    /// Attaches a config file path reloaded on [`DisplayEvent::ConfigReloaded`].
    pub fn with_config_path(mut self, path: PathBuf) -> Self {
        self.config_path = Some(path);
        self
    }

    /// Attaches an OS dark-mode query callback invoked on [`DisplayEvent::ThemeChanged`].
    pub fn with_dark_mode_query(mut self, query: impl Fn() -> bool + Send + 'static) -> Self {
        self.dark_mode_query = Some(Box::new(query));
        self
    }

    /// Returns the last applied `blake3` hashes keyed by monitor ID.
    pub fn last_applied_hashes(&self) -> &HashMap<String, [u8; 32]> {
        &self.last_applied_hashes
    }

    /// Returns the current degraded-mode diagnostic status, if any.
    pub fn degraded_status(&self) -> Option<&str> {
        self.degraded_status.as_deref()
    }

    /// Returns a reference to the telemetry recorder and its 50-event ring buffer.
    pub fn telemetry(&self) -> &TelemetryRecorder {
        &self.telemetry
    }

    /// Runs a single reconciliation pass directly (useful for startup and unit tests).
    pub fn reconcile_once(&mut self, event: DisplayEvent, force_reapply: bool) -> ReconcileReport {
        self.reconcile(FlushBatch {
            coalesced_count: 1,
            force_reapply,
            shutdown: false,
            last_event: event,
        })
    }

    /// Executes one full reconciliation pass for a coalesced [`FlushBatch`].
    pub fn reconcile(&mut self, batch: FlushBatch) -> ReconcileReport {
        let mut report = ReconcileReport {
            coalesced_count: batch.coalesced_count,
            ..ReconcileReport::default()
        };
        let event_kind = format!("{:?}", batch.last_event);

        if batch.last_event == DisplayEvent::ThemeChanged {
            if let Some(query) = &self.dark_mode_query {
                self.engine_cfg.os_dark_mode = query();
            }
        }

        let mut config_warning = false;
        if batch.last_event == DisplayEvent::ConfigReloaded {
            if let Some(path) = &self.config_path {
                let (loaded, warning) = MatConfig::load_or_recover_config(path);
                self.config = loaded.clamped();
                if let Some(w) = warning {
                    config_warning = true;
                    let redacted = redact_pii(&w);
                    self.degraded_status = Some(redacted.clone());
                    self.telemetry.record(SyncEventRecord::sanitized(
                        "ConfigReloadWarning",
                        batch.coalesced_count,
                        None,
                        false,
                        0,
                        "degraded",
                        Some(&redacted),
                    ));
                }
            }
        }

        let displays = match self.provider.enumerate() {
            Ok(list) => list,
            Err(err) => {
                let redacted = redact_pii(&err.to_string());
                self.degraded_status = Some(redacted.clone());
                self.telemetry.record(SyncEventRecord::sanitized(
                    &event_kind,
                    batch.coalesced_count,
                    None,
                    false,
                    0,
                    "enumerate_error",
                    Some(&redacted),
                ));
                report.failures = 1;
                return report;
            }
        };

        report.total_monitors = displays.len();
        let runtime = self.current_runtime_state();
        let effective_cfg = self.effective_config();

        // Remove stale entries for disconnected monitors.
        self.last_applied_hashes
            .retain(|id, _| displays.iter().any(|d| &d.monitor_id == id));

        let mut pending: Vec<(DisplayGeometry, [u8; 32])> = Vec::new();
        let mut active_filenames: Vec<String> = Vec::with_capacity(displays.len());
        let active_ext = if self.engine_cfg.use_bmp {
            "bmp"
        } else {
            "png"
        };
        for display in displays {
            match compute_state_hash(&display, &effective_cfg, &runtime) {
                Ok(hash) => {
                    if !batch.force_reapply
                        && self.last_applied_hashes.get(&display.monitor_id) == Some(&hash)
                    {
                        if let Some(slot) = self.slot_rotator.active_slot(&display.monitor_id) {
                            active_filenames.push(format!(
                                "mat_{}_{slot}.png",
                                anonymize_monitor_id(&display.monitor_id)
                            ));
                        } else {
                            active_filenames.push(format!(
                                "mat_{}.{active_ext}",
                                anonymize_monitor_id(&display.monitor_id)
                            ));
                        }
                        report.cache_hits += 1;
                        self.telemetry.record(SyncEventRecord::sanitized(
                            &event_kind,
                            batch.coalesced_count,
                            Some(&display.monitor_id),
                            true,
                            0,
                            "cache_hit",
                            None,
                        ));
                    } else {
                        pending.push((display, hash));
                    }
                }
                Err(err) => {
                    let redacted = redact_pii(&err.to_string());
                    self.degraded_status = Some(redacted.clone());
                    report.failures += 1;
                    self.telemetry.record(SyncEventRecord::sanitized(
                        &event_kind,
                        batch.coalesced_count,
                        Some(&display.monitor_id),
                        false,
                        0,
                        "hash_error",
                        Some(&redacted),
                    ));
                }
            }
        }

        if pending.is_empty() {
            if report.failures == 0 && !config_warning {
                self.degraded_status = None;
                let _ = prune_stale_cache_files(&self.cache_dir, &active_filenames);
            }
            return report;
        }

        let cfg_snapshot = effective_cfg;
        let use_bmp = self.engine_cfg.use_bmp;
        let mut primary_hud_info: Option<GlassHudInfo> = None;
        let rendered_results: Vec<Result<PreparedRender, Box<(DisplayGeometry, String)>>> =
            if pending.len() >= 2 {
                pending
                    .par_iter()
                    .map(|(display, hash)| {
                        render_and_encode(display, &cfg_snapshot, &runtime, *hash, use_bmp)
                    })
                    .collect()
            } else {
                pending
                    .iter()
                    .map(|(display, hash)| {
                        render_and_encode(display, &cfg_snapshot, &runtime, *hash, use_bmp)
                    })
                    .collect()
            };

        for result in rendered_results {
            let prepared = match result {
                Ok(p) => p,
                Err(boxed) => {
                    let (display, err_msg) = *boxed;
                    let redacted = redact_pii(&err_msg);
                    self.degraded_status = Some(redacted.clone());
                    report.failures += 1;
                    self.telemetry.record(SyncEventRecord::sanitized(
                        &event_kind,
                        batch.coalesced_count,
                        Some(&display.monitor_id),
                        false,
                        0,
                        "render_error",
                        Some(&redacted),
                    ));
                    continue;
                }
            };
            report.rendered += 1;

            let slot_plan = if self.engine_cfg.rotate_slots {
                Some(self.slot_rotator.plan_next(&prepared.display.monitor_id))
            } else {
                None
            };
            let ext = if self.engine_cfg.use_bmp {
                "bmp"
            } else {
                "png"
            };
            let filename = match &slot_plan {
                Some(plan) => plan.next_filename.clone(),
                None => format!(
                    "mat_{}.{ext}",
                    anonymize_monitor_id(&prepared.display.monitor_id)
                ),
            };

            let write_result =
                write_wallpaper_atomic(&self.cache_dir, &filename, &prepared.encoded_bytes);
            // Release encoded image buffer immediately after disk persistence.
            let render_ms = prepared.render_ms;
            let state_hash = prepared.state_hash;
            let display = prepared.display;
            drop(prepared.encoded_bytes);

            let path = match write_result {
                Ok(p) => p,
                Err(err) => {
                    let redacted = redact_pii(&err.to_string());
                    self.degraded_status = Some(redacted.clone());
                    report.failures += 1;
                    self.telemetry.record(SyncEventRecord::sanitized(
                        &event_kind,
                        batch.coalesced_count,
                        Some(&display.monitor_id),
                        false,
                        render_ms,
                        "cache_write_error",
                        Some(&redacted),
                    ));
                    continue;
                }
            };

            let mut applied_ok = false;
            let mut last_err: Option<ApplyError> = None;
            for attempt in 0..=self.engine_cfg.retry_delays.len() {
                match self.applier.apply(&display.monitor_id, &path, &display) {
                    Ok(()) => {
                        applied_ok = true;
                        break;
                    }
                    Err(err) => {
                        let should_retry =
                            err.transient && attempt < self.engine_cfg.retry_delays.len();
                        last_err = Some(err);
                        if should_retry {
                            report.retries += 1;
                            let delay = self.engine_cfg.retry_delays[attempt];
                            if !delay.is_zero() {
                                std::thread::sleep(delay);
                            }
                        } else {
                            break;
                        }
                    }
                }
            }

            if applied_ok {
                self.last_applied_hashes
                    .insert(display.monitor_id.clone(), state_hash);
                if let Some(plan) = &slot_plan {
                    let _ = self.slot_rotator.commit_and_cleanup(
                        &display.monitor_id,
                        plan,
                        &self.cache_dir,
                    );
                }
                active_filenames.push(filename);
                if primary_hud_info.is_none() {
                    primary_hud_info =
                        GlassHudInfo::from_config(&display, &cfg_snapshot, &runtime, render_ms)
                            .ok();
                }
                report.applied += 1;
                self.telemetry.record(SyncEventRecord::sanitized(
                    &event_kind,
                    batch.coalesced_count,
                    Some(&display.monitor_id),
                    false,
                    render_ms,
                    "applied",
                    None,
                ));
            } else {
                let err_msg = last_err
                    .map(|e| e.message)
                    .unwrap_or_else(|| "unknown apply error".to_string());
                let redacted = redact_pii(&err_msg);
                self.degraded_status = Some(redacted.clone());
                report.failures += 1;
                self.telemetry.record(SyncEventRecord::sanitized(
                    &event_kind,
                    batch.coalesced_count,
                    Some(&display.monitor_id),
                    false,
                    render_ms,
                    "apply_error",
                    Some(&redacted),
                ));
            }
        }

        if report.failures == 0 && !config_warning {
            self.degraded_status = None;
            let _ = prune_stale_cache_files(&self.cache_dir, &active_filenames);
        }
        let is_auto_temporal = matches!(
            batch.last_event,
            DisplayEvent::DateChanged | DisplayEvent::TimeChanged
        );
        if report.applied > 0 && self.engine_cfg.show_hud_on_update && !is_auto_temporal {
            if let (Some(notifier), Some(info)) = (&self.hud_notifier, &primary_hud_info) {
                notifier(info);
            }
        }
        report
    }

    /// Blocks strictly on `rx` with zero busy polling (`0.0%` idle CPU), coalescing bursts
    /// via [`TrailingDebouncer`], sleeping until next local `00:00:01` when Calendar mode is active,
    /// and exiting cleanly on [`DisplayEvent::Shutdown`] or disconnect.
    pub fn run_event_loop(&mut self, rx: mpsc::Receiver<DisplayEvent>) {
        let mut debouncer = TrailingDebouncer::new(
            self.engine_cfg.debounce_window,
            self.engine_cfg.max_debounce_wait,
        );

        loop {
            let next_temporal = if debouncer.next_deadline().is_none() {
                let now_secs = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                if self.config.calendar.show_clock {
                    let wait_secs = (60 - (now_secs % 60)).max(1);
                    Some((Duration::from_secs(wait_secs), DisplayEvent::TimeChanged))
                } else if self.config.app_mode != AppMode::CuttingMat {
                    let effective_cfg = self.effective_config();
                    let target = next_local_midnight_utc_secs(
                        now_secs,
                        effective_cfg.calendar.tz_offset_minutes,
                    );
                    let wait_secs = target.saturating_sub(now_secs).max(1);
                    Some((Duration::from_secs(wait_secs), DisplayEvent::DateChanged))
                } else {
                    None
                }
            } else {
                None
            };

            match (debouncer.next_deadline(), next_temporal) {
                (None, None) => match rx.recv() {
                    Ok(event) => {
                        debouncer.push(event, Instant::now());
                        if let Some(batch) = debouncer.poll_flush(Instant::now()) {
                            if batch.shutdown {
                                break;
                            }
                            let _ = self.reconcile(batch);
                        }
                    }
                    Err(_) => break,
                },
                (None, Some((wait, tick_event))) => match rx.recv_timeout(wait) {
                    Ok(event) => {
                        debouncer.push(event, Instant::now());
                        if let Some(batch) = debouncer.poll_flush(Instant::now()) {
                            if batch.shutdown {
                                break;
                            }
                            let _ = self.reconcile(batch);
                        }
                    }
                    Err(RecvTimeoutError::Timeout) => {
                        let _ = self.reconcile_once(tick_event, false);
                    }
                    Err(RecvTimeoutError::Disconnected) => break,
                },
                (Some(deadline), _) => {
                    let remaining = deadline.saturating_duration_since(Instant::now());
                    match rx.recv_timeout(remaining) {
                        Ok(event) => {
                            let now = Instant::now();
                            let was_config_reload = debouncer.pending_config_reload();
                            debouncer.push(event, now);
                            if let Some(mut batch) = debouncer.poll_flush(now) {
                                if batch.shutdown {
                                    break;
                                }
                                if was_config_reload {
                                    batch.last_event = DisplayEvent::ConfigReloaded;
                                }
                                let _ = self.reconcile(batch);
                            }
                        }
                        Err(RecvTimeoutError::Timeout) => {
                            let was_config_reload = debouncer.pending_config_reload();
                            let mut batch = debouncer.force_flush();
                            if batch.shutdown {
                                break;
                            }
                            if was_config_reload {
                                batch.last_event = DisplayEvent::ConfigReloaded;
                            }
                            let _ = self.reconcile(batch);
                        }
                        Err(RecvTimeoutError::Disconnected) => {
                            if debouncer.has_pending() {
                                let batch = debouncer.force_flush();
                                if !batch.shutdown {
                                    let _ = self.reconcile(batch);
                                }
                            }
                            break;
                        }
                    }
                }
            }
        }
    }

    fn effective_config(&self) -> MatConfig {
        let mut cfg = self.config.clone();
        if cfg.calendar.auto_tz {
            cfg.calendar.tz_offset_minutes = crate::platform::query_local_tz_offset_minutes();
        }
        cfg
    }

    fn current_runtime_state(&self) -> RuntimeState {
        let timestamp_secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        RuntimeState {
            os_dark_mode: self.engine_cfg.os_dark_mode,
            timestamp_secs,
            reduced_motion: self.engine_cfg.reduced_motion,
            low_power_mode: self.engine_cfg.low_power_mode,
        }
    }
}

fn render_and_encode(
    display: &DisplayGeometry,
    config: &MatConfig,
    runtime: &RuntimeState,
    state_hash: [u8; 32],
    use_bmp: bool,
) -> Result<PreparedRender, Box<(DisplayGeometry, String)>> {
    let start = Instant::now();
    let output =
        render(display, config, runtime).map_err(|e| Box::new((display.clone(), e.to_string())))?;
    let encoded_bytes = if use_bmp {
        encode_bmp(&output)
    } else {
        encode_png(&output)
    }
    .map_err(|e| Box::new((display.clone(), e.to_string())))?;
    // Drop raw RGBA pixel buffer promptly before returning.
    drop(output);

    Ok(PreparedRender {
        display: display.clone(),
        state_hash,
        encoded_bytes,
        render_ms: start.elapsed().as_millis() as u64,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cache::tests::PrivateTestDir;

    struct FakeProvider {
        displays: Vec<DisplayGeometry>,
    }

    impl DisplayProvider for FakeProvider {
        fn enumerate(&mut self) -> Result<Vec<DisplayGeometry>, SyncError> {
            Ok(self.displays.clone())
        }
    }

    struct FlakyApplier {
        fail_times: usize,
        calls: usize,
        applied_paths: Vec<PathBuf>,
    }

    impl WallpaperApplier for FlakyApplier {
        fn apply(
            &mut self,
            _monitor_id: &str,
            image_path: &Path,
            _display: &DisplayGeometry,
        ) -> Result<(), ApplyError> {
            self.calls += 1;
            if self.calls <= self.fail_times {
                return Err(ApplyError::transient("RPC_E_SERVERCALL_RETRYLATER"));
            }
            self.applied_paths.push(image_path.to_path_buf());
            Ok(())
        }
    }

    fn fast_engine_cfg() -> SyncEngineConfig {
        SyncEngineConfig {
            debounce_window: Duration::from_millis(20),
            max_debounce_wait: Duration::from_millis(80),
            retry_delays: [
                Duration::from_millis(1),
                Duration::from_millis(2),
                Duration::from_millis(3),
            ],
            rotate_slots: false,
            use_bmp: false,
            ..SyncEngineConfig::default()
        }
    }

    #[test]
    fn coalesces_burst_via_event_loop_and_short_circuits_cache_hits() {
        let dir = PrivateTestDir::new("engine-burst");
        let provider = FakeProvider {
            displays: vec![
                DisplayGeometry::new("DP-1", 128, 96),
                DisplayGeometry::new("DP-2", 160, 90),
            ],
        };
        let applier = FlakyApplier {
            fail_times: 0,
            calls: 0,
            applied_paths: Vec::new(),
        };
        let mut engine = SyncEngine::new(
            provider,
            applier,
            dir.path.clone(),
            MatConfig::default(),
            fast_engine_cfg(),
            TelemetryRecorder::in_memory(),
        );

        let (tx, rx) = mpsc::channel();
        let sender = std::thread::spawn(move || {
            for _ in 0..6 {
                tx.send(DisplayEvent::DisplayChanged).expect("send event");
                std::thread::sleep(Duration::from_millis(5));
            }
            std::thread::sleep(Duration::from_millis(60));
            tx.send(DisplayEvent::Shutdown).expect("send shutdown");
        });

        engine.run_event_loop(rx);
        sender.join().expect("sender joined");

        assert_eq!(engine.last_applied_hashes().len(), 2);
        assert!(engine.degraded_status().is_none());

        // Second pass with identical state must short-circuit via blake3 hash cache.
        let r2 = engine.reconcile_once(DisplayEvent::DisplayChanged, false);
        assert_eq!(r2.cache_hits, 2);
        assert_eq!(r2.rendered, 0);
        assert_eq!(r2.applied, 0);

        // ForceReapply bypasses cache hit (e.g. TaskbarCreated / compositor restart).
        let r3 = engine.reconcile_once(DisplayEvent::ForceReapply, true);
        assert_eq!(r3.cache_hits, 0);
        assert_eq!(r3.rendered, 2);
        assert_eq!(r3.applied, 2);
    }

    #[test]
    fn retries_transient_apply_errors_with_backoff() {
        let dir = PrivateTestDir::new("engine-retry");
        let provider = FakeProvider {
            displays: vec![DisplayGeometry::new("DP-1", 96, 64)],
        };
        let applier = FlakyApplier {
            fail_times: 2,
            calls: 0,
            applied_paths: Vec::new(),
        };
        let mut engine = SyncEngine::new(
            provider,
            applier,
            dir.path.clone(),
            MatConfig::default(),
            fast_engine_cfg(),
            TelemetryRecorder::in_memory(),
        );

        let report = engine.reconcile_once(DisplayEvent::DisplayChanged, false);
        assert_eq!(report.rendered, 1);
        assert_eq!(report.retries, 2);
        assert_eq!(report.applied, 1);
        assert_eq!(report.failures, 0);
        assert!(engine.degraded_status().is_none());
    }

    #[test]
    fn enters_degraded_mode_without_panicking_on_unwritable_cache_path() {
        let provider = FakeProvider {
            displays: vec![DisplayGeometry::new("DP-1", 96, 64)],
        };
        let applier = FlakyApplier {
            fail_times: 0,
            calls: 0,
            applied_paths: Vec::new(),
        };
        // Reject /tmp cache dir cleanly without panicking.
        let mut engine = SyncEngine::new(
            provider,
            applier,
            PathBuf::from("/tmp/gridmat-should-refuse"),
            MatConfig::default(),
            fast_engine_cfg(),
            TelemetryRecorder::in_memory(),
        );

        let report = engine.reconcile_once(DisplayEvent::DisplayChanged, false);
        assert_eq!(report.failures, 1);
        assert_eq!(report.applied, 0);
        assert!(engine.degraded_status().is_some());
    }
}
