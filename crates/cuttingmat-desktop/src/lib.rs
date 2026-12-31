//! GridMat desktop display-sync daemon, OS platform adapters, and lightweight settings UI.
//!
//! Architecture enforces a strict process split so the resident daemon never initializes
//! OpenGL, EGL, Mesa, or `eframe`; the configurator window is spawned on demand via `--settings`.

pub mod cache;
pub mod daemon;
pub mod debounce;
pub mod platform;
pub mod sync_engine;
pub mod telemetry;
pub mod ui;

pub use cache::{
    prune_stale_cache_files, resolve_private_cache_dir, resolve_private_config_path,
    save_config_atomic, serialize_config_toml, write_wallpaper_atomic, CacheError,
};
pub use debounce::{
    FlushBatch, TrailingDebouncer, DEFAULT_DEBOUNCE_WINDOW, DEFAULT_MAX_DEBOUNCE_WAIT,
};
pub use platform::{validate_canonical_cache_file, validate_monitor_id};
pub use sync_engine::{
    ApplyError, DisplayEvent, DisplayProvider, ReconcileReport, SyncEngine, SyncEngineConfig,
    SyncError, WallpaperApplier, DEFAULT_RETRY_DELAYS,
};
pub use telemetry::{
    redact_pii, RotatingJsonlWriter, SyncEventRecord, TelemetryRecorder, MAX_LOG_FILE_BYTES,
    MAX_ROTATED_FILES, RING_BUFFER_CAPACITY,
};
