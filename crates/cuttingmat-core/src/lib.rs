#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]

//! Procedural cutting-mat wallpaper rendering engine.
//! Phase 0 skeleton — implemented in Phase 1.

/// Crate version string.
pub fn core_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

#[cfg(test)]
mod tests {
    use super::core_version;

    #[test]
    fn exposes_version() {
        assert!(!core_version().is_empty());
    }
}
