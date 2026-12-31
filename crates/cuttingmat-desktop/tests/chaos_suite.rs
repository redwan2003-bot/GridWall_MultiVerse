#![forbid(unsafe_code)]

//! Chaos & forensics fault-injection integration suite for `cuttingmat-desktop`.
//!
//! Covers all mandatory scenarios from `SPEC.md` Section 7.2.2:
//! 1. Rapid 20-event hot-plug storm coalescing after 250 ms trailing debounce + `blake3` cache hit.
//! 2. Malformed EDID fallbacks (`0x0`, `65535x65535`, `160x90` stub at 4K, negative, NaN, ±Inf).
//! 3. Read-only (`0500`) cache degradation/recovery, symlink refusal, and `/tmp` path rejection.
//! 4. Corrupt and oversized `config.toml` backup to `config.toml.bak` and clean reset to defaults.
//! 5. Transient wallpaper-apply retry backoff (`RPC_E_SERVERCALL_RETRYLATER`) and `ForceReapply`.
//! 6. Diagnostics export bundle privacy redaction (`$HOME`, `$USER`, `blake3` monitor ID) and 50-event cap.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use cuttingmat_core::{
    compute_layout, evaluate_edid, AlignmentMode, DisplayGeometry, EdidStatus, MatConfig,
    RuntimeState, MAX_CONFIG_BYTES,
};
use cuttingmat_desktop::cache::{ensure_private_dir, write_wallpaper_atomic, CacheError};
#[cfg(unix)]
use cuttingmat_desktop::platform::validate_canonical_cache_file;
use cuttingmat_desktop::platform::windows::{
    is_transient_hresult, parse_edid_physical_mm, Win32SyncHelper, RPC_E_SERVERCALL_RETRYLATER,
};
use cuttingmat_desktop::sync_engine::{
    ApplyError, DisplayEvent, DisplayProvider, SyncEngine, SyncEngineConfig, SyncError,
    WallpaperApplier,
};
use cuttingmat_desktop::telemetry::{
    anonymize_monitor_id, redact_pii, redact_pii_with, SyncEventRecord, TelemetryRecorder,
    RING_BUFFER_CAPACITY,
};
use cuttingmat_desktop::{DEFAULT_DEBOUNCE_WINDOW, DEFAULT_MAX_DEBOUNCE_WAIT};

const PNG_MAGIC: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

static TEST_DIR_SEQ: AtomicU64 = AtomicU64::new(0);

/// Private `0700` test directory rooted under `$HOME/.cache/` (never `/tmp`).
struct ChaosCacheDir {
    path: PathBuf,
}

impl ChaosCacheDir {
    fn new(case_name: &str) -> Self {
        let seq = TEST_DIR_SEQ.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let base = std::env::var_os("HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute() && !p.starts_with("/tmp"))
            .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")));
        let path = base
            .join(".cache")
            .join(format!("gridmat-chaos-test-{pid}-{case_name}-{seq}"));
        if path.exists() {
            restore_owner_rwx(&path);
            let _ = fs::remove_dir_all(&path);
        }
        fs::create_dir_all(&path).expect("create private chaos test dir");
        set_mode(&path, 0o700);
        Self { path }
    }
}

impl Drop for ChaosCacheDir {
    fn drop(&mut self) {
        restore_owner_rwx(&self.path);
        let _ = fs::remove_dir_all(&self.path);
    }
}

#[cfg(unix)]
fn set_mode(path: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).expect("set dir permissions");
}

#[cfg(not(unix))]
fn set_mode(_path: &Path, _mode: u32) {}

#[cfg(unix)]
fn restore_owner_rwx(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o700));
}

#[cfg(not(unix))]
fn restore_owner_rwx(_path: &Path) {}

#[cfg(unix)]
fn is_root() -> bool {
    use std::os::unix::fs::MetadataExt;
    fs::metadata("/proc/self")
        .map(|m| m.uid() == 0)
        .unwrap_or(false)
}

#[derive(Clone)]
struct MockProvider {
    displays: Arc<Mutex<Vec<DisplayGeometry>>>,
    enumerate_calls: Arc<AtomicUsize>,
    enumerate_times: Arc<Mutex<Vec<Instant>>>,
}

impl MockProvider {
    fn new(displays: Vec<DisplayGeometry>) -> Self {
        Self {
            displays: Arc::new(Mutex::new(displays)),
            enumerate_calls: Arc::new(AtomicUsize::new(0)),
            enumerate_times: Arc::new(Mutex::new(Vec::new())),
        }
    }

    fn calls(&self) -> usize {
        self.enumerate_calls.load(Ordering::SeqCst)
    }

    fn times(&self) -> Vec<Instant> {
        self.enumerate_times.lock().expect("lock times").clone()
    }
}

impl DisplayProvider for MockProvider {
    fn enumerate(&mut self) -> Result<Vec<DisplayGeometry>, SyncError> {
        self.enumerate_calls.fetch_add(1, Ordering::SeqCst);
        self.enumerate_times
            .lock()
            .expect("lock times")
            .push(Instant::now());
        Ok(self.displays.lock().expect("lock displays").clone())
    }
}

#[derive(Clone)]
struct MockApplier {
    apply_calls: Arc<AtomicUsize>,
    fail_transient_remaining: Arc<Mutex<usize>>,
    applied_paths: Arc<Mutex<Vec<PathBuf>>>,
}

impl MockApplier {
    fn new(fail_transient_count: usize) -> Self {
        Self {
            apply_calls: Arc::new(AtomicUsize::new(0)),
            fail_transient_remaining: Arc::new(Mutex::new(fail_transient_count)),
            applied_paths: Arc::new(Mutex::new(Vec::new())),
        }
    }

    fn calls(&self) -> usize {
        self.apply_calls.load(Ordering::SeqCst)
    }

    fn applied_paths(&self) -> Vec<PathBuf> {
        self.applied_paths.lock().expect("lock paths").clone()
    }
}

impl WallpaperApplier for MockApplier {
    fn apply(
        &mut self,
        _monitor_id: &str,
        image_path: &Path,
        _display: &DisplayGeometry,
    ) -> Result<(), ApplyError> {
        self.apply_calls.fetch_add(1, Ordering::SeqCst);
        let should_fail = {
            let mut rem = self.fail_transient_remaining.lock().expect("lock retries");
            if *rem > 0 {
                *rem -= 1;
                true
            } else {
                false
            }
        };
        if should_fail {
            return Err(ApplyError::transient("RPC_E_SERVERCALL_RETRYLATER"));
        }
        self.applied_paths
            .lock()
            .expect("lock paths")
            .push(image_path.to_path_buf());
        Ok(())
    }
}

fn assert_valid_png_file(path: &Path) {
    let bytes = fs::read(path).expect("read rendered wallpaper");
    assert!(
        bytes.len() > PNG_MAGIC.len(),
        "PNG output must be non-empty"
    );
    assert_eq!(
        &bytes[..PNG_MAGIC.len()],
        &PNG_MAGIC,
        "wallpaper must start with valid PNG header"
    );
}

#[test]
fn hotplug_storm_20_events_debounces_to_single_render() {
    let dir = ChaosCacheDir::new("hotplug-storm");
    let provider = MockProvider::new(vec![DisplayGeometry::new("DP-CHAOS-1", 320, 180)]);
    let applier = MockApplier::new(0);

    let engine_cfg = SyncEngineConfig {
        debounce_window: DEFAULT_DEBOUNCE_WINDOW,
        max_debounce_wait: DEFAULT_MAX_DEBOUNCE_WAIT,
        retry_delays: [
            Duration::from_millis(10),
            Duration::from_millis(20),
            Duration::from_millis(30),
        ],
        rotate_slots: false,
        use_bmp: false,
        ..SyncEngineConfig::default()
    };

    let mut engine = SyncEngine::new(
        provider.clone(),
        applier.clone(),
        dir.path.clone(),
        MatConfig::default(),
        engine_cfg,
        TelemetryRecorder::in_memory(),
    );

    let (tx, rx) = mpsc::channel();
    let storm_marks = Arc::new(Mutex::new((None, None)));
    let marks_writer = Arc::clone(&storm_marks);

    let sender = thread::spawn(move || {
        // Storm 1: 20 rapid display-change events within ~100 ms.
        for i in 0..20 {
            if i == 19 {
                marks_writer.lock().expect("lock marks").0 = Some(Instant::now());
            }
            tx.send(DisplayEvent::DisplayChanged).expect("send storm 1");
            if i < 19 {
                thread::sleep(Duration::from_millis(5));
            }
        }
        // Wait past the 250 ms trailing debounce window for storm 1 to flush.
        thread::sleep(Duration::from_millis(450));

        // Storm 2: 20 identical events -> must hit blake3 cache and skip rendering/applying.
        for i in 0..20 {
            if i == 19 {
                marks_writer.lock().expect("lock marks").1 = Some(Instant::now());
            }
            tx.send(DisplayEvent::DisplayChanged).expect("send storm 2");
            if i < 19 {
                thread::sleep(Duration::from_millis(5));
            }
        }
        thread::sleep(Duration::from_millis(450));
        tx.send(DisplayEvent::Shutdown).expect("send shutdown");
    });

    engine.run_event_loop(rx);
    sender.join().expect("sender joined");

    assert_eq!(provider.calls(), 2, "expected 1 reconcile pass per storm");
    assert_eq!(
        applier.calls(),
        1,
        "storm 1 must apply once; storm 2 must short-circuit via blake3 cache"
    );
    assert!(engine.degraded_status().is_none());

    let (storm1_end, storm2_end) = *storm_marks.lock().expect("lock marks");
    let times = provider.times();
    assert_eq!(times.len(), 2);
    assert!(
        times[0].duration_since(storm1_end.expect("storm 1 mark")) >= Duration::from_millis(220),
        "storm 1 flushed too early: {:?}",
        times[0].duration_since(storm1_end.expect("storm 1 mark"))
    );
    assert!(
        times[1].duration_since(storm2_end.expect("storm 2 mark")) >= Duration::from_millis(220),
        "storm 2 flushed too early: {:?}",
        times[1].duration_since(storm2_end.expect("storm 2 mark"))
    );

    let events = engine.telemetry().recent_events();
    assert_eq!(events.len(), 2);
    assert_eq!(events[0].coalesced_count, 20);
    assert!(!events[0].cache_hit);
    assert_eq!(events[0].apply_status, "applied");
    assert_eq!(events[1].coalesced_count, 20);
    assert!(events[1].cache_hit);
    assert_eq!(events[1].apply_status, "cache_hit");

    let paths = applier.applied_paths();
    assert_eq!(paths.len(), 1);
    assert_valid_png_file(&paths[0]);
}

#[test]
fn malformed_edids_fallback_cleanly_without_panic() {
    let dir = ChaosCacheDir::new("malformed-edid");
    struct EdidCase {
        name: &'static str,
        w_mm: Option<f64>,
        h_mm: Option<f64>,
        width_px: u32,
        height_px: u32,
        expected_status: EdidStatus,
    }

    let cases = [
        EdidCase {
            name: "zero",
            w_mm: Some(0.0),
            h_mm: Some(0.0),
            width_px: 3840,
            height_px: 2160,
            expected_status: EdidStatus::InvalidFallback,
        },
        EdidCase {
            name: "max-u16",
            w_mm: Some(65_535.0),
            h_mm: Some(65_535.0),
            width_px: 3840,
            height_px: 2160,
            expected_status: EdidStatus::InvalidFallback,
        },
        EdidCase {
            name: "stub-160x90",
            w_mm: Some(160.0),
            h_mm: Some(90.0),
            width_px: 3840,
            height_px: 2160,
            expected_status: EdidStatus::InvalidFallback,
        },
        EdidCase {
            name: "negative",
            w_mm: Some(-100.0),
            h_mm: Some(300.0),
            width_px: 3840,
            height_px: 2160,
            expected_status: EdidStatus::InvalidFallback,
        },
        EdidCase {
            name: "nan",
            w_mm: Some(f64::NAN),
            h_mm: Some(336.0),
            width_px: 3840,
            height_px: 2160,
            expected_status: EdidStatus::InvalidFallback,
        },
        EdidCase {
            name: "pos-inf",
            w_mm: Some(f64::INFINITY),
            h_mm: Some(336.0),
            width_px: 3840,
            height_px: 2160,
            expected_status: EdidStatus::InvalidFallback,
        },
        EdidCase {
            name: "neg-inf",
            w_mm: Some(597.0),
            h_mm: Some(f64::NEG_INFINITY),
            width_px: 3840,
            height_px: 2160,
            expected_status: EdidStatus::InvalidFallback,
        },
        EdidCase {
            name: "missing",
            w_mm: None,
            h_mm: None,
            width_px: 1920,
            height_px: 1080,
            expected_status: EdidStatus::LogicalDpiFallback,
        },
    ];

    let cfg = MatConfig {
        alignment_mode: AlignmentMode::PhysicalOneToOne,
        ..MatConfig::default()
    };
    let runtime = RuntimeState::default();

    for case in cases {
        let EdidCase {
            name,
            w_mm,
            h_mm,
            width_px,
            height_px,
            expected_status,
        } = case;
        let mut display = DisplayGeometry::new(format!("edid-{name}"), width_px, height_px);
        display.edid_width_mm = w_mm;
        display.edid_height_mm = h_mm;

        let resolved = evaluate_edid(&display, None);
        assert_eq!(
            resolved.status, expected_status,
            "evaluate_edid failed for {name}"
        );
        assert!(resolved.px_per_mm.is_finite() && resolved.px_per_mm > 0.0);
        assert!(resolved.ppi.is_finite() && resolved.ppi > 0.0);

        let layout = compute_layout(&display, &cfg, &runtime).expect("compute_layout fallback");
        assert_eq!(
            layout.edid_status, expected_status,
            "compute_layout failed for {name}"
        );
        assert!(layout.px_per_mm.is_finite() && layout.px_per_mm > 0.0);

        let provider = MockProvider::new(vec![display]);
        let applier = MockApplier::new(0);
        let engine_cfg = SyncEngineConfig {
            rotate_slots: false,
            use_bmp: false,
            retry_delays: [Duration::ZERO; 3],
            ..SyncEngineConfig::default()
        };
        let mut engine = SyncEngine::new(
            provider,
            applier.clone(),
            dir.path.clone(),
            cfg.clone(),
            engine_cfg,
            TelemetryRecorder::in_memory(),
        );
        let report = engine.reconcile_once(DisplayEvent::DisplayChanged, true);
        assert_eq!(report.rendered, 1, "expected render for {name}");
        assert_eq!(report.applied, 1, "expected apply for {name}");
        assert_eq!(report.failures, 0, "unexpected failure for {name}");
        assert!(
            engine.degraded_status().is_none(),
            "unexpected degraded status for {name}"
        );

        let paths = applier.applied_paths();
        assert_eq!(paths.len(), 1);
        assert_valid_png_file(&paths[0]);
    }

    // Raw VESA EDID block parser rejects truncated and zeroed payloads cleanly.
    assert_eq!(parse_edid_physical_mm(&[]), None);
    assert_eq!(parse_edid_physical_mm(&[0u8; 128]), None);
    let mut zero_cm_edid = [0u8; 128];
    zero_cm_edid[..8].copy_from_slice(&[0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x00]);
    assert_eq!(parse_edid_physical_mm(&zero_cm_edid), None);
}

#[test]
fn readonly_cache_degrades_and_recovers_plus_symlink_and_tmp_refusal() {
    // 1. Refuse shared /tmp cache root outright.
    let tmp_evil = Path::new("/tmp/evil-gridmat-cache");
    assert!(matches!(
        ensure_private_dir(tmp_evil),
        Err(CacheError::InsecureCachePath(_))
    ));
    assert!(matches!(
        write_wallpaper_atomic(tmp_evil, "mat_evil.png", b"evil"),
        Err(CacheError::InsecureCachePath(_))
    ));

    // 2. Refuse symlink target pointing outside private cache without touching decoy file.
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;

        let sym_cache = ChaosCacheDir::new("symlink-cache");
        let decoy_dir = ChaosCacheDir::new("symlink-decoy");
        let decoy_file = decoy_dir.path.join("decoy.png");
        fs::write(&decoy_file, b"ORIGINAL_DECOY_BYTES").expect("write decoy file");

        let link_target = sym_cache.path.join("mat_deadbeef0123.png");
        symlink(&decoy_file, &link_target).expect("plant symlink");

        assert!(matches!(
            write_wallpaper_atomic(&sym_cache.path, "mat_deadbeef0123.png", b"OVERWRITE"),
            Err(CacheError::SymlinkRejected(_))
        ));
        assert!(
            validate_canonical_cache_file(&link_target, &sym_cache.path).is_err(),
            "canonical cache validator must reject symlink target"
        );
        assert_eq!(
            fs::read(&decoy_file).expect("read decoy"),
            b"ORIGINAL_DECOY_BYTES"
        );
    }

    // 3. Read-only cache directory (0500) must degrade gracefully without panicking and recover.
    #[cfg(unix)]
    {
        if is_root() {
            eprintln!("skipping 0500 read-only cache check because process is running as root");
            return;
        }

        let ro_dir = ChaosCacheDir::new("readonly");
        let provider = MockProvider::new(vec![DisplayGeometry::new("DP-RO-1", 160, 90)]);
        let applier = MockApplier::new(0);
        let engine_cfg = SyncEngineConfig {
            rotate_slots: false,
            use_bmp: false,
            retry_delays: [Duration::ZERO; 3],
            ..SyncEngineConfig::default()
        };
        let mut engine = SyncEngine::new(
            provider,
            applier.clone(),
            ro_dir.path.clone(),
            MatConfig::default(),
            engine_cfg,
            TelemetryRecorder::in_memory(),
        );

        let r1 = engine.reconcile_once(DisplayEvent::DisplayChanged, false);
        assert_eq!(r1.applied, 1);
        assert_eq!(r1.failures, 0);
        assert!(engine.degraded_status().is_none());

        set_mode(&ro_dir.path, 0o500);
        let r2 = engine.reconcile_once(DisplayEvent::ForceReapply, true);
        let degraded = engine.degraded_status().map(str::to_owned);

        // Always restore 0700 before assertions so recovery can be tested and Drop cleans up.
        set_mode(&ro_dir.path, 0o700);

        assert_eq!(r2.failures, 1, "expected cache write failure on 0500 dir");
        assert_eq!(r2.applied, 0, "must not apply when cache dir is 0500");
        let err_msg = degraded.expect("degraded_status must be populated on 0500 cache dir");
        if let Ok(home) = std::env::var("HOME") {
            if home.len() >= 2 {
                assert!(
                    !err_msg.contains(&home),
                    "degraded_status leaked raw HOME: {err_msg}"
                );
            }
        }

        let r3 = engine.reconcile_once(DisplayEvent::ForceReapply, true);
        assert_eq!(r3.failures, 0, "expected recovery after restoring 0700");
        assert_eq!(r3.applied, 1, "expected successful apply after recovery");
        assert!(
            engine.degraded_status().is_none(),
            "degraded_status must clear after recovery"
        );
    }
}

#[test]
fn corrupt_config_toml_backs_up_and_resets_cleanly() {
    // 1. Malformed UTF-8 & truncated invalid TOML.
    let dir = ChaosCacheDir::new("corrupt-config");
    let cfg_path = dir.path.join("config.toml");
    let bak_path = dir.path.join("config.toml.bak");
    let corrupt_bytes: &[u8] = b"visual_mode = \"FullShadow\ninvalid = \xff\xfe[broken\n";
    fs::write(&cfg_path, corrupt_bytes).expect("write corrupt config.toml");

    let (loaded, warning) = MatConfig::load_or_recover_config(&cfg_path);
    assert_eq!(loaded, MatConfig::default());
    assert!(warning.is_some(), "expected warning on corrupt config.toml");
    assert!(
        !cfg_path.exists(),
        "corrupt config.toml must be moved to .bak"
    );
    assert_eq!(
        fs::read(&bak_path).expect("read config.toml.bak"),
        corrupt_bytes,
        "backup must preserve original corrupt bytes verbatim"
    );

    // 2. Oversized config.toml (> 64 KiB).
    let big_dir = ChaosCacheDir::new("oversized-config");
    let big_path = big_dir.path.join("config.toml");
    let big_bak = big_dir.path.join("config.toml.bak");
    let oversized = vec![b'#'; MAX_CONFIG_BYTES + 1];
    fs::write(&big_path, &oversized).expect("write oversized config.toml");

    let (big_cfg, big_warn) = MatConfig::load_or_recover_config(&big_path);
    assert_eq!(big_cfg, MatConfig::default());
    let big_warn_msg = big_warn.expect("expected warning on oversized config.toml");
    assert!(
        big_warn_msg.contains("64 KiB"),
        "expected size-limit message, got: {big_warn_msg}"
    );
    assert!(
        !big_path.exists(),
        "oversized config.toml must be moved to .bak"
    );
    assert_eq!(
        fs::read(&big_bak).expect("read oversized config.toml.bak"),
        oversized
    );

    // 3. SyncEngine ConfigReloaded with corrupt file does not panic and logs warning.
    let reload_dir = ChaosCacheDir::new("reload-corrupt");
    let reload_cfg = reload_dir.path.join("config.toml");
    fs::write(&reload_cfg, b"not = [valid toml").expect("write invalid reload config");
    let mut engine = SyncEngine::new(
        MockProvider::new(vec![DisplayGeometry::new("DP-CFG-1", 128, 96)]),
        MockApplier::new(0),
        reload_dir.path.clone(),
        MatConfig::default(),
        SyncEngineConfig {
            rotate_slots: false,
            use_bmp: false,
            retry_delays: [Duration::ZERO; 3],
            ..SyncEngineConfig::default()
        },
        TelemetryRecorder::in_memory(),
    )
    .with_config_path(reload_cfg.clone());

    let report = engine.reconcile_once(DisplayEvent::ConfigReloaded, false);
    assert_eq!(report.failures, 0);
    assert_eq!(report.applied, 1);
    assert!(reload_dir.path.join("config.toml.bak").exists());
    let events = engine.telemetry().recent_events();
    assert!(
        events
            .iter()
            .any(|e| e.event_kind == "ConfigReloadWarning" && e.apply_status == "degraded"),
        "expected ConfigReloadWarning telemetry event, got: {events:?}"
    );
}

#[test]
fn transient_apply_retry_backoff_and_compositor_restart_reapply() {
    let dir = ChaosCacheDir::new("retry-backoff");
    let provider = MockProvider::new(vec![DisplayGeometry::new("DP-RETRY-1", 160, 90)]);
    let applier = MockApplier::new(2);

    let engine_cfg = SyncEngineConfig {
        debounce_window: Duration::from_millis(20),
        max_debounce_wait: Duration::from_millis(80),
        retry_delays: [
            Duration::from_millis(10),
            Duration::from_millis(20),
            Duration::from_millis(30),
        ],
        rotate_slots: false,
        use_bmp: false,
        ..SyncEngineConfig::default()
    };

    let mut engine = SyncEngine::new(
        provider,
        applier.clone(),
        dir.path.clone(),
        MatConfig::default(),
        engine_cfg,
        TelemetryRecorder::in_memory(),
    );

    let start = Instant::now();
    let r1 = engine.reconcile_once(DisplayEvent::DisplayChanged, false);
    let elapsed = start.elapsed();

    assert_eq!(
        applier.calls(),
        3,
        "expected 2 transient failures + 1 success"
    );
    assert_eq!(r1.retries, 2);
    assert_eq!(r1.applied, 1);
    assert_eq!(r1.failures, 0);
    assert!(engine.degraded_status().is_none());
    assert!(
        elapsed >= Duration::from_millis(25),
        "expected backoff delay >= 25ms (10ms + 20ms), got {elapsed:?}"
    );

    // Unchanged state must short-circuit via blake3 hash cache.
    let r2 = engine.reconcile_once(DisplayEvent::DisplayChanged, false);
    assert_eq!(r2.cache_hits, 1);
    assert_eq!(r2.applied, 0);
    assert_eq!(applier.calls(), 3);

    // Simulate Explorer TaskbarCreated / compositor restart via ForceReapply through event loop.
    assert!(is_transient_hresult(RPC_E_SERVERCALL_RETRYLATER));
    let mut win_helper = Win32SyncHelper::new();
    let restart_event = win_helper.handle_taskbar_created();
    assert_eq!(restart_event, DisplayEvent::ForceReapply);
    assert!(win_helper.take_com_reinit_needed());

    let (tx, rx) = mpsc::channel();
    let sender = thread::spawn(move || {
        tx.send(restart_event).expect("send ForceReapply");
        thread::sleep(Duration::from_millis(60));
        tx.send(DisplayEvent::Shutdown).expect("send Shutdown");
    });
    engine.run_event_loop(rx);
    sender.join().expect("sender joined");

    assert_eq!(
        applier.calls(),
        4,
        "ForceReapply must bypass blake3 cache hit and re-invoke applier"
    );
    let last_event = engine
        .telemetry()
        .recent_events()
        .into_iter()
        .last()
        .expect("telemetry event");
    assert_eq!(last_event.event_kind, "ForceReapply");
    assert!(!last_event.cache_hit);
    assert_eq!(last_event.apply_status, "applied");
}

#[test]
fn diag_export_bundle_privacy_and_ring_buffer_cap() {
    let raw_monitor_id = "DP-RAW-SERIAL-XYZ999";
    let expected_hash = anonymize_monitor_id(raw_monitor_id);
    assert_eq!(expected_hash.len(), 12);
    assert_eq!(
        expected_hash,
        &blake3::hash(raw_monitor_id.as_bytes()).to_hex().as_str()[..12]
    );

    // Deterministic redaction check.
    let scrubbed = redact_pii_with(
        "failed /home/alice/.cache/gridmat/a.png user=alice (malice untouched)",
        &["/home/alice".to_string()],
        &["alice".to_string()],
    );
    assert!(!scrubbed.contains("/home/alice"));
    assert!(scrubbed.contains("$HOME/.cache/gridmat/a.png"));
    assert!(scrubbed.contains("user=<user>"));
    assert!(scrubbed.contains("malice"));

    let real_home = std::env::var("HOME").ok().filter(|v| v.len() >= 2);
    let real_user = std::env::var("USER").ok().filter(|v| v.len() >= 2);
    let sample_err = format!(
        "write failed at {}/.cache/gridmat/mat.png for user={} during sync",
        real_home.as_deref().unwrap_or("/home/fallback"),
        real_user.as_deref().unwrap_or("fallback")
    );
    let redacted_sample = redact_pii(&sample_err);
    if let Some(home) = &real_home {
        assert!(!redacted_sample.contains(home), "redact_pii leaked HOME");
        assert!(redacted_sample.contains("$HOME"));
    }
    if let Some(user) = &real_user {
        assert!(
            !contains_bounded_token(&redacted_sample, user),
            "redact_pii leaked USER token: {redacted_sample}"
        );
        assert!(redacted_sample.contains("<user>"));
    }

    // Ring buffer must cap strictly at 50 events (retaining events 25..=74).
    let mut recorder = TelemetryRecorder::in_memory();
    for i in 0..75 {
        recorder.record(SyncEventRecord::sanitized(
            format!("event-{i}"),
            1,
            Some(raw_monitor_id),
            i % 2 == 0,
            i as u64,
            "applied",
            Some(&sample_err),
        ));
    }
    let retained = recorder.recent_events();
    assert_eq!(retained.len(), RING_BUFFER_CAPACITY);
    assert_eq!(retained[0].event_kind, "event-25");
    assert_eq!(retained[49].event_kind, "event-74");
    for rec in &retained {
        assert_eq!(rec.monitor_id_hash.as_deref(), Some(expected_hash.as_str()));
    }
    let serialized = serde_json::to_string(&retained).expect("serialize telemetry records");
    assert!(!serialized.contains(raw_monitor_id));
    if let Some(home) = &real_home {
        assert!(!serialized.contains(home));
    }
    if let Some(user) = &real_user {
        assert!(!contains_bounded_token(&serialized, user));
    }

    // Also exercise the real `gridmat diag --export` CLI binary if built.
    let bin = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/release/gridmat");
    if bin.is_file() {
        let dir = ChaosCacheDir::new("diag-cli");
        let events_log = dir.path.join("events.jsonl");
        let mut jsonl = String::new();
        for i in 0..75 {
            let line = serde_json::json!({
                "event": format!("cli-event-{i}"),
                "error": sample_err,
            });
            jsonl.push_str(&line.to_string());
            jsonl.push('\n');
        }
        fs::write(&events_log, jsonl).expect("write events.jsonl");

        let export_path = dir.path.join("diag.json");
        let output = Command::new(&bin)
            .args([
                "diag",
                "--export",
                export_path.to_str().expect("utf-8 export path"),
                "--events-log",
                events_log.to_str().expect("utf-8 events log path"),
                "--monitor-id",
                raw_monitor_id,
            ])
            .output()
            .expect("execute gridmat diag --export");
        assert!(
            output.status.success(),
            "gridmat diag failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );

        let exported_text = fs::read_to_string(&export_path).expect("read diag.json");
        assert!(
            !exported_text.contains(raw_monitor_id),
            "diag bundle leaked raw monitor_id"
        );
        if let Some(home) = &real_home {
            assert!(!exported_text.contains(home), "diag bundle leaked HOME");
        }
        if let Some(user) = &real_user {
            assert!(
                !contains_bounded_token(&exported_text, user),
                "diag bundle leaked USER token"
            );
        }

        let bundle: serde_json::Value =
            serde_json::from_str(&exported_text).expect("parse diag.json");
        let events = bundle["events"].as_array().expect("events array");
        assert_eq!(events.len(), RING_BUFFER_CAPACITY);
        assert_eq!(bundle["events_truncated"].as_bool(), Some(true));
        assert_eq!(events[0]["event"].as_str(), Some("cli-event-25"));
        assert_eq!(events[49]["event"].as_str(), Some("cli-event-74"));
        assert_eq!(
            bundle["displays"][0]["monitor_id_hash"].as_str(),
            Some(expected_hash.as_str())
        );
    }
}

fn contains_bounded_token(haystack: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return false;
    }
    let mut rest = haystack;
    while let Some(idx) = rest.find(needle) {
        let before_ok = rest[..idx]
            .chars()
            .next_back()
            .map_or(true, |c| !c.is_alphanumeric());
        let after_start = idx + needle.len();
        let after_ok = rest[after_start..]
            .chars()
            .next()
            .map_or(true, |c| !c.is_alphanumeric());
        if before_ok && after_ok {
            return true;
        }
        rest = &rest[after_start..];
    }
    false
}
