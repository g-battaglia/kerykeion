//! Admission checks for tests that require installed ephemeris data.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

/// Resolve the installed Base core group without selecting a bundled image.
pub(super) fn base_core() -> Option<PathBuf> {
    file("leb/base_core.leb2")
}

/// Identify the native data root without opening any fixture.
pub(super) fn root() -> Option<PathBuf> {
    std::env::var_os("LIBEPHEMERIS_DATA_DIR")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::home_dir().map(|home| home.join(".libephemeris")))
}

/// Resolve an external fixture relative to the configured native data root.
pub(super) fn file(relative: &str) -> Option<PathBuf> {
    let Some(path) = root().map(|root| root.join(relative)) else {
        eprintln!("Skipping external ephemeris check: no data directory for {relative}");
        return None;
    };
    available(&[&path]).then_some(path)
}

/// Record missing fixture paths; a present but malformed fixture is not a skip.
pub(super) fn available(paths: &[&Path]) -> bool {
    let mut available = true;
    for path in paths {
        match std::fs::metadata(path) {
            Ok(metadata) => assert!(
                metadata.is_file(),
                "{} must be a regular file",
                path.display()
            ),
            Err(error) if error.kind() == ErrorKind::NotFound => {
                eprintln!(
                    "Skipping external ephemeris check: {} is unavailable",
                    path.display()
                );
                available = false;
            }
            Err(error) => panic!("Cannot inspect {}: {error}", path.display()),
        }
    }
    available
}
