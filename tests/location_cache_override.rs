//! Process-global GeoNames default-cache override.
//!
//! This binary holds a single test: setting the global mutates shared
//! process state, so it runs in its own process, isolated from the
//! library unit tests (which never touch the global and must stay
//! deterministic under the parallel runner). The process environment is
//! only read, never mutated (`unsafe` is forbidden in this workspace).

use std::path::PathBuf;

use kerykeion_core::subjects::location::{
    GEONAMES_CACHE_ENV_VAR, clear_default_cache_name, default_cache_name, resolve_cache_name,
    resolve_cache_name_with, set_default_cache_name,
};

/// The source's `FetchGeonames.set_default_cache_name` classmethod,
/// served process-wide below the explicit argument and the environment.
#[test]
fn process_global_default_cache_name_override() {
    let global = std::env::temp_dir().join("kerykeion-global-cache-override-test");
    let explicit = PathBuf::from("/tmp/kerykeion-explicit-cache-override-test");
    let no_env = |_: &str| None;

    set_default_cache_name(&global);
    // Live global with a stubbed-empty environment: the override serves.
    assert_eq!(resolve_cache_name_with(None, &no_env), global);
    // An explicit argument still wins over the live global, whatever the
    // ambient process environment holds.
    assert_eq!(resolve_cache_name(Some(&explicit)), explicit);

    clear_default_cache_name();
    assert_eq!(resolve_cache_name_with(None, &no_env), default_cache_name());
    // The real-environment reader honors the ambient process value when
    // one is set, else the compiled default (asserted as found, so the
    // test stays deterministic on any machine).
    match std::env::var(GEONAMES_CACHE_ENV_VAR) {
        Ok(value) if !value.is_empty() => {
            assert_eq!(resolve_cache_name(None), PathBuf::from(value));
        }
        _ => {
            assert_eq!(resolve_cache_name(None), default_cache_name());
        }
    }
}
