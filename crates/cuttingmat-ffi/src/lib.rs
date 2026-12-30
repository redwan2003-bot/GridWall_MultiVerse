//! UniFFI bindings for GridMat mobile shells.
//! Phase 0 skeleton — expanded in Phase 2.

/// Returns the underlying core version string.
pub fn ffi_core_version() -> String {
    cuttingmat_core::core_version().to_owned()
}
