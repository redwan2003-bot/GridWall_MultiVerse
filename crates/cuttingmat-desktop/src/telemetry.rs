//! Privacy-preserving structured JSONL ring-buffer telemetry and PII redaction.

use std::collections::VecDeque;
use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tracing_subscriber::fmt::MakeWriter;

use crate::cache::{ensure_private_dir, validate_safe_filename, CacheError};

/// Maximum size per rotated JSONL telemetry file (`2 MiB`).
pub const MAX_LOG_FILE_BYTES: u64 = 2 * 1024 * 1024;

/// Maximum number of retained JSONL telemetry files (`2 MiB × 2`).
pub const MAX_ROTATED_FILES: usize = 2;

/// Maximum number of recent events held in the in-memory diagnostics ring buffer.
pub const RING_BUFFER_CAPACITY: usize = 50;

const TELEMETRY_FILENAME: &str = "telemetry.jsonl";
const TELEMETRY_BACKUP_FILENAME: &str = "telemetry.jsonl.1";

/// Structured record capturing one display-sync event outcome.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncEventRecord {
    pub timestamp_unix_ms: u64,
    pub event_kind: String,
    pub coalesced_count: usize,
    pub monitor_id_hash: Option<String>,
    pub cache_hit: bool,
    pub render_ms: u64,
    pub apply_status: String,
    pub error_message: Option<String>,
}

impl SyncEventRecord {
    /// Builds a sanitized telemetry record with `blake3`-hashed monitor ID and redacted errors.
    #[allow(clippy::too_many_arguments)]
    pub fn sanitized(
        event_kind: impl Into<String>,
        coalesced_count: usize,
        raw_monitor_id: Option<&str>,
        cache_hit: bool,
        render_ms: u64,
        apply_status: impl Into<String>,
        error_message: Option<&str>,
    ) -> Self {
        let timestamp_unix_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        Self {
            timestamp_unix_ms,
            event_kind: sanitize_single_line(&event_kind.into()),
            coalesced_count,
            monitor_id_hash: raw_monitor_id.map(anonymize_monitor_id),
            cache_hit,
            render_ms,
            apply_status: sanitize_single_line(&apply_status.into()),
            error_message: error_message.map(redact_pii),
        }
    }
}

/// Returns a 12-character lowercase `blake3` hex prefix for `monitor_id`.
pub fn anonymize_monitor_id(monitor_id: &str) -> String {
    let hex = blake3::hash(monitor_id.as_bytes()).to_hex();
    hex.as_str()[..12].to_string()
}

/// Scrubs `$HOME`, `$USERPROFILE`, `$USER`, `$USERNAME`, and `$LOGNAME` values from logs.
pub fn redact_pii(input: &str) -> String {
    let mut home_vars = Vec::new();
    for key in ["HOME", "USERPROFILE"] {
        if let Some(val) = std::env::var(key).ok().filter(|v| v.len() >= 2) {
            home_vars.push(val);
        }
    }
    let mut user_vars = Vec::new();
    for key in ["USER", "USERNAME", "LOGNAME"] {
        if let Some(val) = std::env::var(key).ok().filter(|v| v.len() >= 2) {
            user_vars.push(val);
        }
    }
    redact_pii_with(input, &home_vars, &user_vars)
}

/// Deterministic redaction helper parameterized by home paths and usernames.
pub fn redact_pii_with(input: &str, home_paths: &[String], usernames: &[String]) -> String {
    let mut out = sanitize_single_line(input);

    let mut homes: Vec<&str> = home_paths
        .iter()
        .map(String::as_str)
        .filter(|s| s.len() >= 2)
        .collect();
    homes.sort_by_key(|s| std::cmp::Reverse(s.len()));

    for home in homes {
        out = out.replace(home, "$HOME");
    }

    let mut users: Vec<&str> = usernames
        .iter()
        .map(String::as_str)
        .filter(|s| s.len() >= 2)
        .collect();
    users.sort_by_key(|s| std::cmp::Reverse(s.len()));

    for user in users {
        out = replace_token_bounded(&out, user, "<user>");
    }

    out
}

fn sanitize_single_line(input: &str) -> String {
    input
        .chars()
        .map(|c| match c {
            '\r' | '\n' | '\t' => ' ',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect()
}

fn replace_token_bounded(haystack: &str, needle: &str, replacement: &str) -> String {
    if needle.is_empty() || !haystack.contains(needle) {
        return haystack.to_string();
    }
    let mut result = String::with_capacity(haystack.len());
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
        result.push_str(&rest[..idx]);
        if before_ok && after_ok {
            result.push_str(replacement);
        } else {
            result.push_str(needle);
        }
        rest = &rest[after_start..];
    }
    result.push_str(rest);
    result
}

/// Exact size-bounded rotating JSONL writer (`max_bytes` × 2 files max).
#[derive(Debug, Clone)]
pub struct RotatingJsonlWriter {
    inner: Arc<Mutex<RotatingInner>>,
}

#[derive(Debug)]
struct RotatingInner {
    dir: PathBuf,
    active_path: PathBuf,
    backup_path: PathBuf,
    max_bytes: u64,
    current_size: u64,
}

impl RotatingJsonlWriter {
    /// Creates a rotating writer inside a verified private `0700` directory.
    pub fn new(dir: &Path, max_bytes: u64) -> Result<Self, CacheError> {
        ensure_private_dir(dir)?;
        let active_name = validate_safe_filename(TELEMETRY_FILENAME)?;
        let backup_name = validate_safe_filename(TELEMETRY_BACKUP_FILENAME)?;
        let active_path = dir.join(active_name);
        let backup_path = dir.join(backup_name);

        reject_if_symlink(&active_path)?;
        reject_if_symlink(&backup_path)?;

        let current_size = match fs::symlink_metadata(&active_path) {
            Ok(m) => m.len(),
            Err(e) if e.kind() == ErrorKind::NotFound => 0,
            Err(e) => return Err(CacheError::Io(e)),
        };

        Ok(Self {
            inner: Arc::new(Mutex::new(RotatingInner {
                dir: dir.to_path_buf(),
                active_path,
                backup_path,
                max_bytes: max_bytes.max(256),
                current_size,
            })),
        })
    }

    /// Appends one serialized JSON line, rotating when the next write would exceed `max_bytes`.
    pub fn write_line(&self, line: &[u8]) -> io::Result<()> {
        let mut guard = self
            .inner
            .lock()
            .map_err(|_| io::Error::other("telemetry lock poisoned"))?;
        guard.write_bytes(line, true)
    }

    /// Path to the active JSONL log file.
    pub fn active_path(&self) -> PathBuf {
        self.inner
            .lock()
            .map(|g| g.active_path.clone())
            .unwrap_or_default()
    }

    /// Path to the rotated backup JSONL log file.
    pub fn backup_path(&self) -> PathBuf {
        self.inner
            .lock()
            .map(|g| g.backup_path.clone())
            .unwrap_or_default()
    }
}

impl RotatingInner {
    fn write_bytes(&mut self, bytes: &[u8], append_newline: bool) -> io::Result<()> {
        let needed = bytes.len() as u64 + u64::from(append_newline);
        if self.current_size > 0 && self.current_size.saturating_add(needed) > self.max_bytes {
            self.rotate()?;
        }

        if let Ok(meta) = fs::symlink_metadata(&self.active_path) {
            if meta.file_type().is_symlink() {
                return Err(io::Error::new(
                    ErrorKind::PermissionDenied,
                    "refusing to write telemetry to symlink",
                ));
            }
        }

        let mut file = open_private_append(&self.active_path)?;
        file.write_all(bytes)?;
        if append_newline {
            file.write_all(b"\n")?;
        }
        self.current_size = self.current_size.saturating_add(needed);
        Ok(())
    }

    fn rotate(&mut self) -> io::Result<()> {
        if let Ok(meta) = fs::symlink_metadata(&self.backup_path) {
            if meta.file_type().is_symlink() {
                return Err(io::Error::new(
                    ErrorKind::PermissionDenied,
                    "refusing to overwrite symlinked telemetry backup",
                ));
            }
            let _ = fs::remove_file(&self.backup_path);
        }
        if fs::symlink_metadata(&self.active_path).is_ok() {
            fs::rename(&self.active_path, &self.backup_path)?;
        }
        let _ = ensure_private_dir(&self.dir);
        self.current_size = 0;
        Ok(())
    }
}

/// Guarded `io::Write` handle implementing `tracing_subscriber::fmt::MakeWriter`.
pub struct RotatingWriteGuard {
    writer: RotatingJsonlWriter,
    buf: Vec<u8>,
}

impl Write for RotatingWriteGuard {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.buf.extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        if self.buf.is_empty() {
            return Ok(());
        }
        let scrubbed = match std::str::from_utf8(&self.buf) {
            Ok(s) => redact_pii(s),
            Err(_) => String::from_utf8_lossy(&self.buf).into_owned(),
        };
        let mut guard = self
            .writer
            .inner
            .lock()
            .map_err(|_| io::Error::other("telemetry lock poisoned"))?;
        guard.write_bytes(scrubbed.as_bytes(), true)?;
        self.buf.clear();
        Ok(())
    }
}

impl Drop for RotatingWriteGuard {
    fn drop(&mut self) {
        let _ = self.flush();
    }
}

impl<'a> MakeWriter<'a> for RotatingJsonlWriter {
    type Writer = RotatingWriteGuard;

    fn make_writer(&'a self) -> Self::Writer {
        RotatingWriteGuard {
            writer: self.clone(),
            buf: Vec::with_capacity(256),
        }
    }
}

/// In-memory 50-event ring buffer coupled with optional size-rotated JSONL file logging.
#[derive(Debug, Clone)]
pub struct TelemetryRecorder {
    ring: VecDeque<SyncEventRecord>,
    writer: Option<RotatingJsonlWriter>,
}

impl Default for TelemetryRecorder {
    fn default() -> Self {
        Self::in_memory()
    }
}

impl TelemetryRecorder {
    /// Creates an in-memory-only telemetry recorder (useful for headless tests).
    pub fn in_memory() -> Self {
        Self {
            ring: VecDeque::with_capacity(RING_BUFFER_CAPACITY),
            writer: None,
        }
    }

    /// Creates a telemetry recorder backed by `2 MiB × 2` rotated JSONL files in `log_dir`.
    pub fn with_log_dir(log_dir: &Path) -> Result<Self, CacheError> {
        let writer = RotatingJsonlWriter::new(log_dir, MAX_LOG_FILE_BYTES)?;
        Ok(Self {
            ring: VecDeque::with_capacity(RING_BUFFER_CAPACITY),
            writer: Some(writer),
        })
    }

    /// Records a sanitized [`SyncEventRecord`] into the ring buffer, JSONL file, and `tracing`.
    pub fn record(&mut self, mut record: SyncEventRecord) {
        record.event_kind = sanitize_single_line(&record.event_kind);
        record.apply_status = sanitize_single_line(&record.apply_status);
        record.error_message = record.error_message.as_deref().map(redact_pii);

        if self.ring.len() == RING_BUFFER_CAPACITY {
            self.ring.pop_front();
        }
        self.ring.push_back(record.clone());

        if let Some(writer) = &self.writer {
            if let Ok(json_line) = serde_json::to_vec(&record) {
                let _ = writer.write_line(&json_line);
            }
        }

        if let Some(err) = &record.error_message {
            tracing::warn!(
                event_kind = %record.event_kind,
                coalesced_count = record.coalesced_count,
                monitor_hash = ?record.monitor_id_hash,
                cache_hit = record.cache_hit,
                render_ms = record.render_ms,
                apply_status = %record.apply_status,
                error = %err,
                "gridmat sync event"
            );
        } else {
            tracing::info!(
                event_kind = %record.event_kind,
                coalesced_count = record.coalesced_count,
                monitor_hash = ?record.monitor_id_hash,
                cache_hit = record.cache_hit,
                render_ms = record.render_ms,
                apply_status = %record.apply_status,
                "gridmat sync event"
            );
        }
    }

    /// Returns the retained recent events in chronological order (at most 50).
    pub fn recent_events(&self) -> Vec<SyncEventRecord> {
        self.ring.iter().cloned().collect()
    }

    /// Clones the underlying rotating writer if file logging is enabled.
    pub fn writer(&self) -> Option<RotatingJsonlWriter> {
        self.writer.clone()
    }
}

impl Write for RotatingJsonlWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let mut guard = self
            .inner
            .lock()
            .map_err(|_| io::Error::other("telemetry lock poisoned"))?;
        let text = String::from_utf8_lossy(buf);
        for chunk in text.split_inclusive('\n') {
            let has_nl = chunk.ends_with('\n');
            let line = chunk.strip_suffix('\n').unwrap_or(chunk);
            if line.is_empty() && has_nl {
                continue;
            }
            let scrubbed = redact_pii(line);
            guard.write_bytes(scrubbed.as_bytes(), has_nl)?;
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Initializes a global `tracing` JSON subscriber backed by a non-blocking rotating JSONL sink.
pub fn init_tracing_subscriber(
    writer: RotatingJsonlWriter,
) -> tracing_appender::non_blocking::WorkerGuard {
    let (non_blocking, guard) = tracing_appender::non_blocking(writer);
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info"));
    let _ = tracing_subscriber::fmt()
        .json()
        .with_env_filter(filter)
        .with_writer(non_blocking)
        .with_target(false)
        .try_init();
    guard
}

fn reject_if_symlink(path: &Path) -> Result<(), CacheError> {
    match fs::symlink_metadata(path) {
        Ok(m) if m.file_type().is_symlink() => {
            Err(CacheError::SymlinkRejected(path.display().to_string()))
        }
        Ok(_) => Ok(()),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        Err(e) => Err(CacheError::Io(e)),
    }
}

fn open_private_append(path: &Path) -> io::Result<File> {
    let mut opts = OpenOptions::new();
    opts.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    opts.open(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cache::tests::PrivateTestDir;

    #[test]
    fn redacts_home_paths_and_usernames() {
        let msg =
            "failed opening /home/alice/.cache/gridmat/file.png for user alice (malice ok)\nnext";
        let redacted = redact_pii_with(msg, &["/home/alice".to_string()], &["alice".to_string()]);
        assert!(!redacted.contains("/home/alice"));
        assert!(!redacted.contains("user alice"));
        assert!(redacted.contains("$HOME/.cache/gridmat/file.png"));
        assert!(redacted.contains("<user>"));
        assert!(redacted.contains("malice"));
        assert!(!redacted.contains('\n'));
    }

    #[test]
    fn ring_buffer_caps_at_fifty_and_hashes_monitor_id() {
        let mut recorder = TelemetryRecorder::in_memory();
        for i in 0..75 {
            recorder.record(SyncEventRecord::sanitized(
                format!("event-{i}"),
                i,
                Some("DP-SECRET-SERIAL-123"),
                i % 2 == 0,
                i as u64,
                "ok",
                None,
            ));
        }

        let events = recorder.recent_events();
        assert_eq!(events.len(), RING_BUFFER_CAPACITY);
        assert_eq!(events[0].event_kind, "event-25");
        assert_eq!(events[49].event_kind, "event-74");
        let hashed = events[0]
            .monitor_id_hash
            .as_deref()
            .expect("expected blake3 hash");
        assert_eq!(hashed.len(), 12);
        assert!(!hashed.contains("SECRET"));
        assert!(hashed.chars().all(|c| c.is_ascii_hexdigit()));
    }

    #[test]
    fn rotates_jsonl_file_at_size_limit_keeping_two_files() {
        let dir = PrivateTestDir::new("telemetry");
        let writer = RotatingJsonlWriter::new(&dir.path, 300).expect("create writer");
        let line = br#"{"msg":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"}"#;

        for _ in 0..12 {
            writer.write_line(line).expect("write telemetry line");
        }

        let active = writer.active_path();
        let backup = writer.backup_path();
        assert!(active.exists());
        assert!(backup.exists());
        assert!(fs::metadata(&active).expect("stat active").len() <= 300);
        assert!(fs::metadata(&backup).expect("stat backup").len() <= 300);

        let file_count = fs::read_dir(&dir.path)
            .expect("read dir")
            .filter_map(Result::ok)
            .count();
        assert_eq!(file_count, MAX_ROTATED_FILES);
    }
}
