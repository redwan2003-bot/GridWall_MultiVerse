//! Private cache directory resolution, symlink rejection, and atomic writes.

use std::fs::{self, File};
use std::io::{ErrorKind, Write};
use std::path::{Component, Path, PathBuf};

use cuttingmat_core::MatConfig;
use tempfile::Builder;
use thiserror::Error;

/// Errors raised while resolving private OS paths or writing cache/config files.
#[derive(Debug, Error)]
pub enum CacheError {
    #[error("unable to determine user home or OS cache directory")]
    MissingHomeDirectory,
    #[error("insecure cache path rejected (must not reside in shared temp directory): {0}")]
    InsecureCachePath(String),
    #[error("symlink target rejected for security: {0}")]
    SymlinkRejected(String),
    #[error("cache path is not a regular directory: {0}")]
    NotADirectory(String),
    #[error("cache path ownership or permission check failed: {0}")]
    PermissionDenied(String),
    #[error("invalid filename rejected: {0}")]
    InvalidFilename(String),
    #[error("config serialization error: {0}")]
    SerializationFailed(String),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

/// Resolves and ensures the user-owned `0700` private wallpaper cache directory.
///
/// - Linux: `$XDG_CACHE_HOME/gridmat` or `$HOME/.cache/gridmat`
/// - macOS: `$HOME/Library/Caches/GridMat`
/// - Windows: `%LOCALAPPDATA%\GridMat\cache`
pub fn resolve_private_cache_dir() -> Result<PathBuf, CacheError> {
    let dir = raw_private_cache_dir()?;
    ensure_private_dir(&dir)?;
    Ok(dir)
}

/// Resolves the private configuration file path (`config.toml`).
///
/// - Linux: `$XDG_CONFIG_HOME/gridmat/config.toml` or `$HOME/.config/gridmat/config.toml`
/// - macOS: `$HOME/Library/Application Support/GridMat/config.toml`
/// - Windows: `%APPDATA%\GridMat\config.toml`
pub fn resolve_private_config_path() -> Result<PathBuf, CacheError> {
    #[cfg(target_os = "windows")]
    {
        let base = std::env::var_os("APPDATA")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .ok_or(CacheError::MissingHomeDirectory)?;
        Ok(base.join("GridMat").join("config.toml"))
    }

    #[cfg(target_os = "macos")]
    {
        let home = std::env::var_os("HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .ok_or(CacheError::MissingHomeDirectory)?;
        Ok(home
            .join("Library")
            .join("Application Support")
            .join("GridMat")
            .join("config.toml"))
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
            return Ok(PathBuf::from(xdg).join("gridmat").join("config.toml"));
        }
        let home = std::env::var_os("HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .ok_or(CacheError::MissingHomeDirectory)?;
        Ok(home.join(".config").join("gridmat").join("config.toml"))
    }
}

fn raw_private_cache_dir() -> Result<PathBuf, CacheError> {
    #[cfg(target_os = "windows")]
    {
        let base = std::env::var_os("LOCALAPPDATA")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .ok_or(CacheError::MissingHomeDirectory)?;
        Ok(base.join("GridMat").join("cache"))
    }

    #[cfg(target_os = "macos")]
    {
        let home = std::env::var_os("HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .ok_or(CacheError::MissingHomeDirectory)?;
        Ok(home.join("Library").join("Caches").join("GridMat"))
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        if let Some(xdg) = std::env::var_os("XDG_CACHE_HOME").filter(|v| !v.is_empty()) {
            return Ok(PathBuf::from(xdg).join("gridmat"));
        }
        let home = std::env::var_os("HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .ok_or(CacheError::MissingHomeDirectory)?;
        Ok(home.join(".cache").join("gridmat"))
    }
}

/// Validates that `path` is not rooted inside `/tmp`, `/private/tmp`, or `std::env::temp_dir()`.
pub fn reject_shared_temp_path(path: &Path) -> Result<(), CacheError> {
    if !path.is_absolute() {
        return Err(CacheError::InsecureCachePath(
            "cache path must be absolute".to_string(),
        ));
    }

    let temp_dir = std::env::temp_dir();
    let forbidden_roots = [
        Path::new("/tmp"),
        Path::new("/private/tmp"),
        temp_dir.as_path(),
    ];

    for root in forbidden_roots {
        if path.starts_with(root) {
            return Err(CacheError::InsecureCachePath(path.display().to_string()));
        }
    }

    // Check canonicalized deepest existing ancestor to defeat symlink redirection into `/tmp`.
    let mut probe = path;
    while !probe.exists() {
        match probe.parent() {
            Some(parent) => probe = parent,
            None => break,
        }
    }
    if let Ok(canon) = fs::canonicalize(probe) {
        for root in forbidden_roots {
            if canon.starts_with(root) {
                return Err(CacheError::InsecureCachePath(canon.display().to_string()));
            }
            if let Ok(canon_root) = fs::canonicalize(root) {
                if canon.starts_with(&canon_root) {
                    return Err(CacheError::InsecureCachePath(canon.display().to_string()));
                }
            }
        }
    }
    Ok(())
}

/// Creates (if absent) and hardens a private user-owned directory (`0700` on Unix).
pub fn ensure_private_dir(dir: &Path) -> Result<(), CacheError> {
    reject_shared_temp_path(dir)?;

    match fs::symlink_metadata(dir) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err(CacheError::SymlinkRejected(dir.display().to_string()));
            }
            if !meta.file_type().is_dir() {
                return Err(CacheError::NotADirectory(dir.display().to_string()));
            }
        }
        Err(e) if e.kind() == ErrorKind::NotFound => {
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt;
                fs::DirBuilder::new()
                    .recursive(true)
                    .mode(0o700)
                    .create(dir)?;
            }
            #[cfg(not(unix))]
            {
                fs::create_dir_all(dir)?;
            }
        }
        Err(e) => return Err(CacheError::Io(e)),
    }

    verify_private_dir(dir)?;
    Ok(())
}

/// Verifies an existing private directory is not a symlink, is owned by the current user,
/// and enforces mode `0700` on Unix.
pub fn verify_private_dir(dir: &Path) -> Result<(), CacheError> {
    reject_shared_temp_path(dir)?;

    let meta = fs::symlink_metadata(dir)?;
    if meta.file_type().is_symlink() {
        return Err(CacheError::SymlinkRejected(dir.display().to_string()));
    }
    if !meta.file_type().is_dir() {
        return Err(CacheError::NotADirectory(dir.display().to_string()));
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        use std::os::unix::fs::PermissionsExt;

        match current_effective_uid() {
            Some(expected_uid) if meta.uid() != expected_uid => {
                return Err(CacheError::PermissionDenied(format!(
                    "directory owner uid {} does not match current uid {}",
                    meta.uid(),
                    expected_uid
                )));
            }
            _ => {}
        }

        let mode = meta.permissions().mode() & 0o777;
        if (mode & 0o077) != 0 {
            let tightened = mode & 0o700;
            fs::set_permissions(dir, fs::Permissions::from_mode(tightened))?;
            let recheck = fs::symlink_metadata(dir)?;
            if recheck.file_type().is_symlink() {
                return Err(CacheError::SymlinkRejected(dir.display().to_string()));
            }
            let updated_mode = recheck.permissions().mode() & 0o777;
            if (updated_mode & 0o077) != 0 {
                return Err(CacheError::PermissionDenied(format!(
                    "failed to strip group/other permissions (got {updated_mode:o})"
                )));
            }
        }
    }

    Ok(())
}

#[cfg(unix)]
fn current_effective_uid() -> Option<u32> {
    use std::os::unix::fs::MetadataExt;
    if let Ok(meta) = fs::metadata("/proc/self") {
        return Some(meta.uid());
    }
    None
}

/// Validates a single-segment safe ASCII filename without traversal or separators.
pub fn validate_safe_filename(filename: &str) -> Result<&str, CacheError> {
    if filename.is_empty() || filename.len() > 128 {
        return Err(CacheError::InvalidFilename(filename.to_string()));
    }
    if filename == "." || filename == ".." || filename.contains("..") {
        return Err(CacheError::InvalidFilename(filename.to_string()));
    }
    if filename.starts_with('.') || filename.starts_with('-') {
        return Err(CacheError::InvalidFilename(filename.to_string()));
    }
    if !filename
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
    {
        return Err(CacheError::InvalidFilename(filename.to_string()));
    }
    let path = Path::new(filename);
    let mut comps = path.components();
    match (comps.next(), comps.next()) {
        (Some(Component::Normal(_)), None) => Ok(filename),
        _ => Err(CacheError::InvalidFilename(filename.to_string())),
    }
}

/// Atomically writes wallpaper bytes inside a verified private cache directory.
///
/// Sequence: verify private dir -> validate filename -> reject symlink target ->
/// `tempfile_in` -> `write_all` -> `sync_all` -> re-check symlink -> `persist`.
pub fn write_wallpaper_atomic(
    cache_dir: &Path,
    filename: &str,
    bytes: &[u8],
) -> Result<PathBuf, CacheError> {
    ensure_private_dir(cache_dir)?;
    let safe_name = validate_safe_filename(filename)?;
    let target = cache_dir.join(safe_name);

    reject_symlink_target(&target)?;

    let ext = Path::new(safe_name)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| format!(".{e}"))
        .unwrap_or_default();

    let mut tmp = Builder::new()
        .prefix(".tmp_")
        .suffix(&ext)
        .tempfile_in(cache_dir)?;

    tmp.write_all(bytes)?;
    tmp.as_file().sync_all()?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        tmp.as_file()
            .set_permissions(fs::Permissions::from_mode(0o600))?;
    }

    reject_symlink_target(&target)?;

    tmp.persist(&target).map_err(|e| CacheError::Io(e.error))?;
    sync_parent_dir(cache_dir);
    Ok(target)
}

/// Atomically removes a previously written cache file after rejecting traversal and symlinks.
pub fn remove_cache_file_safe(cache_dir: &Path, filename: &str) -> Result<(), CacheError> {
    verify_private_dir(cache_dir)?;
    let safe_name = validate_safe_filename(filename)?;
    let target = cache_dir.join(safe_name);
    match fs::symlink_metadata(&target) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err(CacheError::SymlinkRejected(target.display().to_string()));
            }
            if !meta.file_type().is_file() {
                return Ok(());
            }
            fs::remove_file(&target)?;
            Ok(())
        }
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        Err(e) => Err(CacheError::Io(e)),
    }
}

/// Removes stale wallpaper versions (`mat_*.png`/`.bmp`) and orphaned temp files
/// (`.tmp_*`, `.gridmat-*`) inside `cache_dir` that are not listed in `keep_filenames`.
///
/// Never follows symlinks and never touches subdirectories such as `logs/`.
pub fn prune_stale_cache_files(cache_dir: &Path, keep_filenames: &[String]) -> usize {
    let Ok(entries) = fs::read_dir(cache_dir) else {
        return 0;
    };
    let mut removed = 0usize;
    for entry in entries.flatten() {
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if ft.is_symlink() || !ft.is_file() {
            continue;
        }
        let name_os = entry.file_name();
        let Some(name) = name_os.to_str() else {
            continue;
        };
        if keep_filenames.iter().any(|k| k == name) {
            continue;
        }
        let is_old_wallpaper =
            name.starts_with("mat_") && (name.ends_with(".png") || name.ends_with(".bmp"));
        let is_temp = name.starts_with(".tmp_") || name.starts_with(".gridmat-");
        if (is_old_wallpaper || is_temp) && fs::remove_file(entry.path()).is_ok() {
            removed = removed.saturating_add(1);
        }
    }
    removed
}

/// Saves a [`MatConfig`] atomically to `config_path` (TOML format, `0700` parent dir)
/// and removes any stale `<filename>.bak` or `.tmp_*` files left from earlier updates.
pub fn save_config_atomic(config_path: &Path, config: &MatConfig) -> Result<PathBuf, CacheError> {
    let parent = config_path
        .parent()
        .ok_or_else(|| CacheError::InvalidFilename(config_path.display().to_string()))?;
    let filename = config_path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| CacheError::InvalidFilename(config_path.display().to_string()))?;
    let clamped = config.clamped();
    let toml_text = serialize_config_toml(&clamped)?;
    let persisted = write_wallpaper_atomic(parent, filename, toml_text.as_bytes())?;

    // Purge previous backup / temp versions so updates never bloat disk storage.
    let bak_name = format!("{filename}.bak");
    let bak_path = parent.join(&bak_name);
    if let Ok(meta) = fs::symlink_metadata(&bak_path) {
        if meta.file_type().is_file() && !meta.file_type().is_symlink() {
            let _ = fs::remove_file(&bak_path);
        }
    }
    let _ = prune_stale_cache_files(parent, &[filename.to_string()]);
    Ok(persisted)
}

/// Serializes a [`MatConfig`] into canonical TOML compatible with [`MatConfig::from_toml_bytes`].
pub fn serialize_config_toml(config: &MatConfig) -> Result<String, CacheError> {
    let value = serde_json::to_value(config.clamped())
        .map_err(|e| CacheError::SerializationFailed(e.to_string()))?;
    let map = value
        .as_object()
        .ok_or_else(|| CacheError::SerializationFailed("config root is not an object".into()))?;

    let mut out = String::with_capacity(1024);
    let mut tables: Vec<(&str, &serde_json::Map<String, serde_json::Value>)> = Vec::new();

    for (key, val) in map {
        if val.is_null() {
            continue;
        }
        if let Some(obj) = val.as_object() {
            tables.push((key.as_str(), obj));
        } else {
            out.push_str(key);
            out.push_str(" = ");
            write_toml_value(&mut out, val)?;
            out.push('\n');
        }
    }

    for (section, obj) in tables {
        out.push('\n');
        out.push('[');
        out.push_str(section);
        out.push_str("]\n");
        for (k, v) in obj {
            if v.is_null() {
                continue;
            }
            out.push_str(k);
            out.push_str(" = ");
            write_toml_value(&mut out, v)?;
            out.push('\n');
        }
    }

    Ok(out)
}

fn write_toml_value(out: &mut String, value: &serde_json::Value) -> Result<(), CacheError> {
    match value {
        serde_json::Value::Null => {
            return Err(CacheError::SerializationFailed(
                "unexpected null TOML value".into(),
            ));
        }
        serde_json::Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        serde_json::Value::Number(n) => out.push_str(&n.to_string()),
        serde_json::Value::String(s) => {
            out.push('"');
            for ch in s.chars() {
                match ch {
                    '\\' => out.push_str("\\\\"),
                    '"' => out.push_str("\\\""),
                    '\n' => out.push_str("\\n"),
                    '\r' => out.push_str("\\r"),
                    '\t' => out.push_str("\\t"),
                    c if c.is_control() => {
                        let code = c as u32;
                        out.push_str(&format!("\\u{code:04X}"));
                    }
                    c => out.push(c),
                }
            }
            out.push('"');
        }
        serde_json::Value::Array(items) => {
            out.push('[');
            for (idx, item) in items.iter().enumerate() {
                if idx > 0 {
                    out.push_str(", ");
                }
                write_toml_value(out, item)?;
            }
            out.push(']');
        }
        serde_json::Value::Object(obj) => {
            out.push('{');
            let mut first = true;
            for (k, v) in obj {
                if v.is_null() {
                    continue;
                }
                if !first {
                    out.push_str(", ");
                }
                first = false;
                out.push_str(k);
                out.push_str(" = ");
                write_toml_value(out, v)?;
            }
            out.push('}');
        }
    }
    Ok(())
}

fn reject_symlink_target(target: &Path) -> Result<(), CacheError> {
    match fs::symlink_metadata(target) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                Err(CacheError::SymlinkRejected(target.display().to_string()))
            } else {
                Ok(())
            }
        }
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        Err(e) => Err(CacheError::Io(e)),
    }
}

/// Loads `config_path`, or initializes it on first run with the README Hero Showcase preset
/// (`SwissCalendar`, `Style1GeometricCrop`, `SwissVermilion`, `DiagonalDappled`, `Dark`).
pub fn load_or_init_desktop_config(config_path: &Path) -> (MatConfig, Option<String>) {
    if !config_path.exists() {
        let mut cfg = MatConfig {
            app_mode: cuttingmat_core::AppMode::SwissCalendar,
            visual_mode: cuttingmat_core::VisualMode::FullShadow,
            shadow_profile: cuttingmat_core::ShadowProfile::DiagonalDappled,
            palette: cuttingmat_core::PaletteId::SwissVermilion,
            dark_palette: cuttingmat_core::PaletteId::SwissVermilion,
            light_palette: cuttingmat_core::PaletteId::SwissVermilion,
            theme_mode: cuttingmat_core::ThemeMode::Dark,
            ..MatConfig::default()
        };
        cfg.calendar.style = cuttingmat_core::CalendarStyle::Style1GeometricCrop;
        cfg.calendar.show_today_highlight = true;
        cfg.calendar.auto_tz = true;
        let _ = save_config_atomic(config_path, &cfg);
        return (cfg, None);
    }
    MatConfig::load_or_recover_config(config_path)
}

fn sync_parent_dir(dir: &Path) {
    if let Ok(file) = File::open(dir) {
        let _ = file.sync_all();
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static TEST_SEQ: AtomicU64 = AtomicU64::new(0);

    pub(crate) struct PrivateTestDir {
        pub path: PathBuf,
    }

    impl PrivateTestDir {
        pub fn new(label: &str) -> Self {
            let seq = TEST_SEQ.fetch_add(1, Ordering::Relaxed);
            let pid = std::process::id();
            let base = std::env::var_os("HOME")
                .map(PathBuf::from)
                .filter(|p| p.is_absolute() && !p.starts_with("/tmp"))
                .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")));
            let path = base
                .join(".cache")
                .join(format!("gridmat-test-{label}-{pid}-{seq}"));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).expect("create test dir");
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o700));
            }
            Self { path }
        }
    }

    impl Drop for PrivateTestDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    #[test]
    fn rejects_tmp_and_temp_dir_paths() {
        assert!(matches!(
            reject_shared_temp_path(Path::new("/tmp/gridmat")),
            Err(CacheError::InsecureCachePath(_))
        ));
        let sys_tmp = std::env::temp_dir().join("gridmat");
        assert!(matches!(
            reject_shared_temp_path(&sys_tmp),
            Err(CacheError::InsecureCachePath(_))
        ));
        assert!(matches!(
            reject_shared_temp_path(Path::new("relative/cache")),
            Err(CacheError::InsecureCachePath(_))
        ));
    }

    #[test]
    fn enforces_0700_and_writes_atomically() {
        let dir = PrivateTestDir::new("atomic");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&dir.path, fs::Permissions::from_mode(0o755))
                .expect("widen permissions");
        }

        let target = write_wallpaper_atomic(&dir.path, "mat_0123456789ab.png", b"PNGDATA")
            .expect("atomic write should succeed");
        assert_eq!(fs::read(&target).expect("read target"), b"PNGDATA");

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::symlink_metadata(&dir.path)
                .expect("stat cache dir")
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(mode, 0o700);
        }

        // Overwrite atomically
        let target2 = write_wallpaper_atomic(&dir.path, "mat_0123456789ab.png", b"UPDATED")
            .expect("atomic overwrite should succeed");
        assert_eq!(target, target2);
        assert_eq!(fs::read(&target2).expect("read target2"), b"UPDATED");
    }

    #[cfg(unix)]
    #[test]
    fn rejects_symlink_cache_root_and_target_file() {
        use std::os::unix::fs::symlink;

        let dir = PrivateTestDir::new("symlink");
        let real_sub = dir.path.join("real");
        let link_sub = dir.path.join("link");
        fs::create_dir_all(&real_sub).expect("create real subdir");
        symlink(&real_sub, &link_sub).expect("create dir symlink");

        assert!(matches!(
            ensure_private_dir(&link_sub),
            Err(CacheError::SymlinkRejected(_))
        ));

        let target_real = real_sub.join("target.png");
        fs::write(&target_real, b"orig").expect("write real target");
        let target_link = real_sub.join("mat_link.png");
        symlink(&target_real, &target_link).expect("create file symlink");

        assert!(matches!(
            write_wallpaper_atomic(&real_sub, "mat_link.png", b"evil"),
            Err(CacheError::SymlinkRejected(_))
        ));
    }

    #[test]
    fn rejects_path_traversal_filenames() {
        for bad in [
            "../evil.png",
            "a/b.png",
            "a\\b.png",
            ".hidden.png",
            "-flag.png",
            "",
        ] {
            assert!(
                matches!(
                    validate_safe_filename(bad),
                    Err(CacheError::InvalidFilename(_))
                ),
                "expected rejection for {bad:?}"
            );
        }
        assert!(validate_safe_filename("mat_abcdef012345_a.png").is_ok());
    }

    #[test]
    fn config_toml_round_trips_default_and_custom_palette() {
        let cfg = MatConfig {
            corner_stamp: Some("STUDIO \"A\"\nLINE2".to_string()),
            paper_guides: vec![
                cuttingmat_core::PaperGuide::A4,
                cuttingmat_core::PaperGuide::Frame16x9,
            ],
            calibration: Some(cuttingmat_core::CalibrationProfile {
                credit_card_width_px: 320.5,
            }),
            palette: cuttingmat_core::PaletteId::Custom(cuttingmat_core::CustomPalette {
                surface: "#182420".to_string(),
                minor: "#263832".to_string(),
                major: "#4A6E62".to_string(),
                border: "#79A897".to_string(),
                guide: "#D9B15F".to_string(),
                text: "#E6EFEA".to_string(),
                shadow_tint: Some("#0A0F0D".to_string()),
            }),
            ..MatConfig::default()
        };

        let expected = cfg.clamped();
        let dir = PrivateTestDir::new("config");
        let cfg_path = dir.path.join("config.toml");
        save_config_atomic(&cfg_path, &expected).expect("save config.toml");

        let raw = fs::read(&cfg_path).expect("read saved config");
        let parsed = MatConfig::from_toml_bytes(&raw).expect("parse saved TOML");
        assert_eq!(parsed, expected);
    }

    #[test]
    fn prunes_previous_versions_and_stale_bak_on_update() {
        let dir = PrivateTestDir::new("prune");
        let keep = "mat_active123456.bmp".to_string();
        fs::write(dir.path.join(&keep), b"NEW").expect("write active");
        fs::write(dir.path.join("mat_old000000000.bmp"), b"OLD").expect("write old bmp");
        fs::write(dir.path.join("mat_old000000000_a.png"), b"OLD").expect("write old png");
        fs::write(dir.path.join(".tmp_leftover.bmp"), b"TMP").expect("write tmp");
        fs::write(dir.path.join(".gridmat-stale.tmp"), b"TMP").expect("write gridmat tmp");
        let logs_dir = dir.path.join("logs");
        fs::create_dir_all(&logs_dir).expect("create logs dir");
        fs::write(logs_dir.join("telemetry.jsonl"), b"{}\n").expect("write log");

        let removed = prune_stale_cache_files(&dir.path, std::slice::from_ref(&keep));
        assert_eq!(removed, 4);
        assert!(dir.path.join(&keep).exists());
        assert!(!dir.path.join("mat_old000000000.bmp").exists());
        assert!(!dir.path.join("mat_old000000000_a.png").exists());
        assert!(!dir.path.join(".tmp_leftover.bmp").exists());
        assert!(!dir.path.join(".gridmat-stale.tmp").exists());
        assert!(logs_dir.join("telemetry.jsonl").exists());

        let cfg_path = dir.path.join("config.toml");
        let bak_path = dir.path.join("config.toml.bak");
        fs::write(&bak_path, b"corrupt-old").expect("write bak");
        save_config_atomic(&cfg_path, &MatConfig::default()).expect("save config");
        assert!(cfg_path.exists());
        assert!(!bak_path.exists());
    }
}
