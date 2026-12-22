//! End-to-end smoke for structured flags on `natal` and `now`.
//!
//! `--with`/`--without` toggle the `calculate_*` enrichments and `--set`
//! overrides one profile field (pin order: profile → inline → `--with` →
//! `--without` → `--set`), on the inline path and over a stored `-s`
//! recipe. Toggle effects are observed in the JSON payload: enrichments
//! contain their computed values when enabled and explicit nulls when disabled.
//! Failures keep the pinned exit-4 roles with byte-exact texts
//! where the pin derives them. The store is a temporary directory wired via
//! `XDG_CONFIG_HOME`, so user profiles are never touched.

use std::process::Command;

/// Run the built binary with `args` and `store` as the profile home.
fn run(args: &[&str], store: &std::path::Path) -> (String, String, i32) {
    let binary = env!("CARGO_BIN_EXE_kerykeion");
    let output = Command::new(binary)
        .args(args)
        .env("XDG_CONFIG_HOME", store)
        .env("KERYKEION_CLI_FORMAT", "json")
        .output()
        .expect("the kerykeion binary runs");
    (
        String::from_utf8(output.stdout).expect("stdout is UTF-8"),
        String::from_utf8(output.stderr).expect("stderr is UTF-8"),
        output.status.code().unwrap_or(-1),
    )
}

/// A fresh profile home (no seed: `save` creates the recipes).
fn fresh_store(tag: &str) -> std::path::PathBuf {
    let home = std::env::temp_dir().join(format!(
        "kerykeion-calc-flags-smoke-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock runs")
            .as_nanos()
    ));
    std::fs::create_dir_all(&home).expect("home is creatable");
    home
}

/// Inline flags shared by the happy-path cases.
fn natal_flags<'a>(extra: &'a [&'a str]) -> Vec<&'a str> {
    let mut args = vec![
        "natal",
        "--date",
        "1990-07-15",
        "--time",
        "10:30",
        "--lat",
        "41.9",
        "--lng",
        "12.5",
        "--tz",
        "Europe/Rome",
        "-f",
        "json",
    ];
    args.extend(extra);
    args
}

#[test]
fn with_dignities_computes_decans() {
    let store = fresh_store("dignities");
    let (stdout, stderr, code) = run(&natal_flags(&["--with", "dignities"]), &store);
    assert_eq!(code, 0, "stderr: {stderr}");
    let payload: serde_json::Value =
        serde_json::from_str(&stdout).expect("stdout is a clean JSON payload");
    assert!(
        payload["sun"]["decan_number"].is_number(),
        "decan computed when enabled"
    );
    let _ = std::fs::remove_dir_all(&store);
}

#[test]
fn without_lunar_phase_drops_the_summary() {
    let store = fresh_store("lunar");
    let (stdout, stderr, code) = run(&natal_flags(&["--without", "lunar_phase"]), &store);
    assert_eq!(code, 0, "stderr: {stderr}");
    let payload: serde_json::Value =
        serde_json::from_str(&stdout).expect("stdout is a clean JSON payload");
    assert!(
        payload
            .get("lunar_phase")
            .is_some_and(serde_json::Value::is_null),
        "disabled lunar summary is present as null"
    );
    let _ = std::fs::remove_dir_all(&store);
}

#[test]
fn set_overrides_inline_flags_with_pin_precedence() {
    let store = fresh_store("precedence");
    // `--set` wins over `--with`; `--without` wins over `--with`.
    let (stdout, stderr, code) = run(
        &natal_flags(&["--with", "dignities", "--set", "calculate_dignities=false"]),
        &store,
    );
    assert_eq!(code, 0, "stderr: {stderr}");
    let payload: serde_json::Value =
        serde_json::from_str(&stdout).expect("stdout is a clean JSON payload");
    assert!(
        payload["sun"]
            .get("decan_number")
            .is_some_and(serde_json::Value::is_null),
        "--set false leaves an explicit null despite --with"
    );
    let (stdout, stderr, code) = run(
        &natal_flags(&[
            "--with",
            "lunar_phase",
            "--without",
            "lunar_phase",
            "--set",
            "name=Bob",
        ]),
        &store,
    );
    assert_eq!(code, 0, "stderr: {stderr}");
    let payload: serde_json::Value =
        serde_json::from_str(&stdout).expect("stdout is a clean JSON payload");
    assert!(
        payload
            .get("lunar_phase")
            .is_some_and(serde_json::Value::is_null),
        "--without wins over --with and leaves an explicit null"
    );
    assert_eq!(payload["name"], "Bob", "--set renames");
    let _ = std::fs::remove_dir_all(&store);
}

#[test]
fn equals_form_and_prefix_and_case_work() {
    let store = fresh_store("forms");
    // `--with=<value>`, the `calculate_` prefix and Directory-style case
    // all resolve, like the pinned `_calc_param`.
    let (stdout, stderr, code) = run(&natal_flags(&["--with=calculate_dignities"]), &store);
    assert_eq!(code, 0, "stderr: {stderr}");
    let payload: serde_json::Value =
        serde_json::from_str(&stdout).expect("stdout is a clean JSON payload");
    assert!(payload["sun"]["decan_number"].is_number());
    let (stdout, stderr, code) = run(&natal_flags(&["--with", "DIGNITIES"]), &store);
    assert_eq!(code, 0, "stderr: {stderr}");
    let payload: serde_json::Value =
        serde_json::from_str(&stdout).expect("stdout is a clean JSON payload");
    assert!(payload["sun"]["decan_number"].is_number());
    let _ = std::fs::remove_dir_all(&store);
}

#[test]
fn with_gauquelin_serves_ring_and_sectors() {
    // End-to-end counterpart of the bin-unit serving test: the built
    // binary computes the 36-sector ring and per-point sectors offline.
    let store = fresh_store("gauquelin");
    let (stdout, stderr, code) = run(
        &natal_flags(&["--with", "gauquelin", "--with", "local_space"]),
        &store,
    );
    assert_eq!(code, 0, "stderr: {stderr}");
    let payload: serde_json::Value =
        serde_json::from_str(&stdout).expect("stdout is a clean JSON payload");
    assert_eq!(
        payload["gauquelin_sector_cusps"]
            .as_array()
            .expect("ring")
            .len(),
        36,
        "36-sector ring"
    );
    assert!(
        payload["sun"]["gauquelin_sector"].is_number(),
        "Sun sector served"
    );
    assert!(payload["sun"]["azimuth"].is_number(), "Sun azimuth served");
    let _ = std::fs::remove_dir_all(&store);
}

#[test]
fn toggle_and_set_failures_are_invalid_input() {
    let store = fresh_store("errors");
    for (extra, needle) in [
        (
            vec!["--with", "teleportation"],
            "unknown feature 'teleportation' for --with/--without; choose from dignities, gauquelin, local_space, lunar_phase, nakshatra, nutation.",
        ),
        (
            vec!["--set", "lat42"],
            "--set expects key=value, got 'lat42'",
        ),
        (
            vec!["--set", "_x=1"],
            "--set refuses private parameter '_x'",
        ),
        (
            vec!["--set", "teleport=1"],
            "--set 'teleport' is not a profile field",
        ),
        (vec!["--set", "lat=abc"], "wrong type"),
        (
            vec!["--set", "city=Rome"],
            "pass either --city or --lat/--lng/--tz, not both",
        ),
    ] {
        let (_stdout, stderr, code) = run(&natal_flags(&extra), &store);
        assert_eq!(code, 4, "flags {extra:?}");
        assert!(stderr.contains(needle), "flags {extra:?}: {stderr}");
    }
    // `--set online=true` with complete coordinates performs no lookup
    // (explicit values win, like the pin): the cast succeeds offline.
    let (stdout, stderr, code) = run(&natal_flags(&["--set", "online=true"]), &store);
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stdout.contains("\"city\": \"Greenwich\""), "offline cast");
    let _ = std::fs::remove_dir_all(&store);
}

#[test]
fn stored_overlay_applies_calc_and_set() {
    let store = fresh_store("overlay");
    let (_out, err, code) = run(
        &[
            "subject",
            "save",
            "ada",
            "--date",
            "1990-07-15",
            "--time",
            "10:30",
            "--lat",
            "41.9",
            "--lng",
            "12.5",
            "--tz",
            "Europe/Rome",
        ],
        &store,
    );
    assert_eq!(code, 0, "save stderr: {err}");
    let (stdout, stderr, code) = run(&["natal", "-s", "ada", "--with", "dignities"], &store);
    assert_eq!(code, 0, "stderr: {stderr}");
    let payload: serde_json::Value =
        serde_json::from_str(&stdout).expect("stdout is a clean JSON payload");
    assert!(payload["sun"]["decan_number"].is_number());
    let (stdout, stderr, code) = run(&["natal", "-s", "ada", "--set", "name=Overlay"], &store);
    assert_eq!(code, 0, "stderr: {stderr}");
    let payload: serde_json::Value =
        serde_json::from_str(&stdout).expect("stdout is a clean JSON payload");
    assert_eq!(payload["name"], "Overlay");
    let _ = std::fs::remove_dir_all(&store);
}

#[test]
fn now_takes_the_same_structured_flags() {
    let store = fresh_store("now");
    let (stdout, stderr, code) = run(
        &[
            "now",
            "--lat",
            "41.9",
            "--lng",
            "12.5",
            "--tz",
            "Europe/Rome",
            "--without",
            "lunar_phase",
            "--set",
            "name=NowBob",
        ],
        &store,
    );
    assert_eq!(code, 0, "stderr: {stderr}");
    let payload: serde_json::Value =
        serde_json::from_str(&stdout).expect("stdout is a clean JSON payload");
    assert!(
        payload
            .get("lunar_phase")
            .is_some_and(serde_json::Value::is_null),
        "now keeps the disabled lunar summary as explicit null"
    );
    assert_eq!(payload["name"], "NowBob");
    let _ = std::fs::remove_dir_all(&store);
}
