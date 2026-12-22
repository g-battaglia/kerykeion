//! Binary selection shared by Cargo and relocated-artifact consumer checks.

use std::path::PathBuf;

/// Select the executable without changing consumer arguments or assertions.
///
/// Ordinary Cargo runs use the binary built for the integration target. An
/// explicit `KERYKEION_TEST_CLI_BINARY` selects an installed or relocated
/// artifact; the invoking verification tool owns its identity admission.
/// Panics if that override is relative or does not name a regular file.
pub fn binary() -> PathBuf {
    match std::env::var_os("KERYKEION_TEST_CLI_BINARY") {
        Some(value) => {
            let path = PathBuf::from(value);
            assert!(
                path.is_absolute() && path.is_file(),
                "CLI artifact override must name an absolute regular file"
            );
            path
        }
        None => PathBuf::from(env!("CARGO_BIN_EXE_kerykeion")),
    }
}
