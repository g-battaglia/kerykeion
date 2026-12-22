//! Shared fixtures and command-line tests for dispatch, rendering and delivery.

use super::*;

/// Locate an optional external image. Absence skips the calling test, but a
/// directory, unreadable file or invalid image must not pass as missing data.
pub(crate) fn external_ephemeris_file(relative: &str) -> Option<PathBuf> {
    let root = std::env::var_os("LIBEPHEMERIS_DATA_DIR")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::home_dir().map(|home| home.join(".libephemeris")));
    let Some(path) = root.map(|root| root.join(relative)) else {
        eprintln!("Skipping external ephemeris check: no data directory for {relative}");
        return None;
    };
    match std::fs::metadata(&path) {
        Ok(metadata) => {
            assert!(
                metadata.is_file(),
                "{} must be a regular file",
                path.display()
            );
            Some(path)
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            eprintln!(
                "Skipping external ephemeris check: {} is unavailable",
                path.display()
            );
            None
        }
        Err(error) => panic!("Cannot inspect {}: {error}", path.display()),
    }
}

/// Split a command line the way the tests spell argv (no quoting rules:
/// flags and values stay separate tokens, like a real argv).
fn argv(line: &str) -> Vec<String> {
    line.split_whitespace().map(str::to_owned).collect()
}

/// A fresh temporary profile store, unique per test (tests run in
/// parallel threads in one process).
fn test_store() -> PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("kerykeion-cli-test-{}-{id}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("test store is creatable");
    dir
}

/// A minimal offline birth recipe file in the pinned profile envelope.
fn write_recipe(store: &Path, name: &str, input: &serde_json::Value) {
    let body = serde_json::json!({
        "kerykeion_profile": 1,
        "name": name,
        "input": input,
        "meta": {"kerykeion_version": "test"},
    });
    std::fs::write(
        store.join(format!("{name}.json")),
        serde_json::to_string_pretty(&body).expect("recipe serializes"),
    )
    .expect("recipe is writable");
}

/// The standard Rome birth recipe used across the analysis batteries.
fn rome_recipe() -> serde_json::Value {
    serde_json::json!({
        "name": "Ada",
        "date": "1990-07-15",
        "time": "10:30",
        "lat": 41.9,
        "lng": 12.5,
        "tz_str": "Europe/Rome",
    })
}

/// Run with a temporary store (never the user's real `~/.config`).
///
/// Chart-data and composite/return documents deserialize into 60–110 KB
/// structs, which overflow the 2 MiB debug test-thread stack; the 8 MiB
/// main thread draws them fine, so every in-process run executes on a
/// 64 MiB stack (the real binary is unaffected).
fn run_store(line: &str, store: &Path) -> Outcome {
    let argv = argv(line);
    let store = store.to_path_buf();
    std::thread::Builder::new()
        .stack_size(64 * 1024 * 1024)
        .spawn(move || run_impl(&argv, true, Some(&store)))
        .expect("test thread spawns")
        .join()
        .expect("test thread runs")
}

/// The five chart commands over two stored profiles cover missing specs,
/// foreign options, the transit/return shared
/// validation, the return/progression seeds and the online refusals.
fn write_pair(store: &Path) {
    write_recipe(store, "ada", &rome_recipe());
    write_recipe(
        store,
        "bob",
        &serde_json::json!({
            "name": "Bob",
            "date": "1988-03-02",
            "time": "08:15",
            "lat": 40.7,
            "lng": -74.0,
            "tz_str": "America/New_York",
        }),
    );
}
mod call;
mod commands;
mod contracts;
mod output;
mod profiles;
mod sky;
mod techniques;
