//! Read-only profile-store location and explicit override handling.
//!
//! Dispatch resolves the store only for commands that already required it.
//! These helpers neither create directories nor retain a discovered location.

use std::path::{Path, PathBuf};

use crate::{KerykeionError, Outcome, fail_with};

/// Resolve the profile store, honoring the caller's isolated-store override.
/// An override bypasses all HOME/XDG acquisition. Without one, map the original
/// lookup failure using the admitted traceback setting. Crate visibility serves
/// only the existing dispatch facade; this implementation module stays private.
pub(crate) fn resolve_store(
    store_override: Option<&Path>,
    traceback: bool,
) -> Result<PathBuf, Outcome> {
    match store_override {
        Some(dir) => Ok(dir.to_path_buf()),
        None => match store_dir() {
            Ok(store) => Ok(store),
            Err(error) => Err(fail_with(&error, traceback)),
        },
    }
}

/// Resolve the current profile directory without creating it.
/// XDG_CONFIG_HOME is expanded with the existing native pathlib-compatible
/// owner; an absent HOME uses the checked current-account directory. Empty
/// HOME preserves the original root directory behavior. Host lookup errors
/// propagate as configuration errors; no Python process or alternate store
/// executes. Original filesystem bytes are retained for non-tilde paths.
/// Crate visibility supports the unchanged dispatch facade re-export.
pub(crate) fn store_dir() -> Result<PathBuf, KerykeionError> {
    let base = if let Some(xdg) = crate::invocation_services::var_os("XDG_CONFIG_HOME")
        && !xdg.is_empty()
    {
        match xdg.to_str() {
            Some(path) => crate::render_options::path_settings::expand(path),
            None => return Ok(Path::new(&xdg).join("kerykeion").join("subjects")),
        }
    } else {
        crate::render_options::path_settings::expand("~").map(|home| home.join(".config"))
    };
    base.map(|directory| directory.join("kerykeion").join("subjects"))
        .map_err(|error| KerykeionError::InvalidConfiguration(error.to_string()))
}
