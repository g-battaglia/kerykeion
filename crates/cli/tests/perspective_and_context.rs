//! Perspective, backend integration and chart context edge cases.
//!
//! The first slice (`domain_configuration_edges.rs`) covers sidereal/USER, polar,
//! BCE/DST, helio/topo/W, stars and profile isolation. This file closes the
//! child with the remaining tails from the TASKS.md acceptance row: the
//! other supported perspectives, the input seams (ISO-UTC, stored-profile
//! override, formats, envelope) and the context/failure arms (native HTTP
//! failure propagation, all-or-nothing coordinates, unknown points, explicit
//! `-f` beating the format environment).
//!
//! Offline paths run the real binary with LibEphemeris
//! with an isolated profile home. The HTTP failure case uses the same native
//! dispatcher with an invocation-owned loopback transport. Value windows stay whole-sign
//! wide. Failure cases check for an explicit refusal. No reference
//! vectors are compared here.

mod geonames;

use std::process::Command;

/// Run the built binary with `args` inside the isolated profile `store`.
/// `extra_env` carries `(key, value)` pairs layered over the base env.
fn run_with_env(
    args: &[&str],
    store: &std::path::Path,
    extra_env: &[(&str, &str)],
) -> (String, String, i32) {
    let binary = env!("CARGO_BIN_EXE_kerykeion");
    let mut command = Command::new(binary);
    command
        .args(args)
        .env("XDG_CONFIG_HOME", store)
        .env("KERYKEION_CLI_FORMAT", "json");
    for (key, value) in extra_env {
        command.env(key, value);
    }
    let output = command.output().expect("the kerykeion binary runs");
    (
        String::from_utf8(output.stdout).expect("stdout is UTF-8"),
        String::from_utf8(output.stderr).expect("stderr is UTF-8"),
        output.status.code().unwrap_or(-1),
    )
}

/// Run with the base environment only.
fn run(args: &[&str], store: &std::path::Path) -> (String, String, i32) {
    run_with_env(args, store, &[])
}

/// A fresh isolated profile home.
fn fresh_store(tag: &str) -> std::path::PathBuf {
    let home = std::env::temp_dir().join(format!(
        "kerykeion-rel04b-tails-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock runs")
            .as_nanos()
    ));
    std::fs::create_dir_all(&home).expect("home is creatable");
    home
}

/// A profile home seeded with the canonical offline subject.
fn seeded_store(tag: &str) -> std::path::PathBuf {
    let home = fresh_store(tag);
    let (_, _, code) = run(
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
        &home,
    );
    assert_eq!(code, 0, "seed profile ada");
    home
}

/// Offline inline flags for the mid-July Rome natal (tropical Sun ~112.6°).
fn natal_flags() -> Vec<&'static str> {
    vec![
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
        "--name",
        "Ada",
    ]
}

fn sun_abs(payload: &serde_json::Value) -> f64 {
    payload["sun"]["abs_pos"]
        .as_f64()
        .expect("the Sun carries an absolute longitude")
}

#[test]
fn apparent_geocentric_casts_in_the_default_window() {
    let store = fresh_store("apparent");
    let mut args = natal_flags();
    args.extend(["--perspective", "Apparent Geocentric", "-f", "json"]);
    let (stdout, _, code) = run(&args, &store);
    assert_eq!(code, 0);
    let payload: serde_json::Value =
        serde_json::from_str(&stdout).expect("stdout is a clean JSON payload");
    let sun = sun_abs(&payload);
    assert!(
        (105.0..120.0).contains(&sun),
        "apparent Sun abs_pos = {sun}"
    );
    assert!(
        payload["moon"]["abs_pos"].as_f64().is_some(),
        "apparent Moon is placed"
    );
}

#[test]
fn true_geocentric_casts_and_differs_from_apparent() {
    let store = fresh_store("true");
    let mut apparent = natal_flags();
    apparent.extend(["--perspective", "Apparent Geocentric", "-f", "json"]);
    let (apparent_out, _, apparent_code) = run(&apparent, &store);
    assert_eq!(apparent_code, 0);
    let mut true_args = natal_flags();
    true_args.extend(["--perspective", "True Geocentric", "-f", "json"]);
    let (true_out, _, true_code) = run(&true_args, &store);
    assert_eq!(true_code, 0);
    let apparent_payload: serde_json::Value =
        serde_json::from_str(&apparent_out).expect("apparent payload parses");
    let true_payload: serde_json::Value =
        serde_json::from_str(&true_out).expect("true payload parses");
    let gap = (sun_abs(&apparent_payload) - sun_abs(&true_payload)).abs();
    assert!(gap > 0.0 && gap < 1.0, "aberration-scale gap = {gap}");
}

#[test]
fn barycentric_casts_with_a_recentered_sun() {
    let store = fresh_store("barycentric");
    let mut args = natal_flags();
    args.extend(["--perspective", "Barycentric", "-f", "json"]);
    let (stdout, _, code) = run(&args, &store);
    assert_eq!(code, 0);
    let payload: serde_json::Value =
        serde_json::from_str(&stdout).expect("stdout is a clean JSON payload");
    let sun = sun_abs(&payload);
    // The barycenter recenters the Sun far outside the geocentric window.
    assert!(
        (40.0..60.0).contains(&sun),
        "barycentric Sun abs_pos = {sun}"
    );
    assert!(
        payload["moon"]["abs_pos"].as_f64().is_some(),
        "barycentric Moon is placed"
    );
}

#[test]
fn planetocentric_marscentric_casts() {
    let store = fresh_store("marscentric");
    let mut args = natal_flags();
    args.extend(["--perspective", "Marscentric", "-f", "json"]);
    let (stdout, _, code) = run(&args, &store);
    assert_eq!(code, 0);
    let payload: serde_json::Value =
        serde_json::from_str(&stdout).expect("stdout is a clean JSON payload");
    let sun = sun_abs(&payload);
    assert!(
        (150.0..180.0).contains(&sun),
        "marscentric Sun abs_pos = {sun}"
    );
    assert!(
        payload["moon"]["abs_pos"].as_f64().is_some(),
        "marscentric Moon is placed"
    );
}

#[test]
fn iso_utc_seam_matches_wall_clock_inputs() {
    let store = fresh_store("iso-seam");
    let (wall_out, _, wall_code) = run(
        &[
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
        ],
        &store,
    );
    assert_eq!(wall_code, 0);
    // Rome is +02:00 in July, so 10:30 local is 08:30 UTC.
    let (iso_out, _, iso_code) = run(
        &[
            "natal",
            "--iso-utc",
            "1990-07-15T08:30:00Z",
            "--lat",
            "41.9",
            "--lng",
            "12.5",
            "--tz",
            "Europe/Rome",
            "-f",
            "json",
        ],
        &store,
    );
    assert_eq!(iso_code, 0);
    let wall: serde_json::Value =
        serde_json::from_str(&wall_out).expect("wall-clock payload parses");
    let iso: serde_json::Value = serde_json::from_str(&iso_out).expect("iso payload parses");
    assert_eq!(
        iso["iso_formatted_local_datetime"], wall["iso_formatted_local_datetime"],
        "the seam lands on the same wall clock"
    );
    let gap = (sun_abs(&wall) - sun_abs(&iso)).abs();
    assert!(gap < 1e-9, "the seam lands on the same instant (gap {gap})");
}

#[test]
fn stored_profile_inline_time_override_wins() {
    let store = seeded_store("override");
    let (stored_out, _, stored_code) = run(&["natal", "-s", "ada", "-f", "json"], &store);
    assert_eq!(stored_code, 0);
    let (over_out, _, over_code) = run(
        &["natal", "-s", "ada", "--time", "11:30", "-f", "json"],
        &store,
    );
    assert_eq!(over_code, 0);
    let stored: serde_json::Value =
        serde_json::from_str(&stored_out).expect("stored payload parses");
    let over: serde_json::Value = serde_json::from_str(&over_out).expect("override payload parses");
    assert!(
        over["iso_formatted_local_datetime"]
            .as_str()
            .unwrap_or("")
            .contains("11:30"),
        "inline --time wins over the stored recipe"
    );
    assert!(
        (sun_abs(&stored) - sun_abs(&over)).abs() > 0.0,
        "the moved hour moves the Sun"
    );
}

#[test]
fn xml_format_carries_the_chart_contract() {
    let store = fresh_store("xml");
    let mut args = natal_flags();
    args.extend(["-f", "xml"]);
    let (stdout, _, code) = run(&args, &store);
    assert_eq!(code, 0);
    assert!(stdout.contains("<chart"), "XML carries a chart root");
    assert!(stdout.contains("Sun"), "XML names the Sun");
}

#[test]
fn envelope_wraps_the_payload_with_provenance() {
    let store = fresh_store("envelope");
    let mut args = natal_flags();
    args.extend(["-f", "json", "--envelope"]);
    let (stdout, _, code) = run(&args, &store);
    assert_eq!(code, 0);
    let payload: serde_json::Value =
        serde_json::from_str(&stdout).expect("stdout is a clean JSON payload");
    assert!(
        payload["data"]["sun"]["abs_pos"].as_f64().is_some(),
        "envelope data carries the Sun"
    );
    assert!(
        payload["kerykeion"].is_object(),
        "envelope carries provenance"
    );
    assert!(payload["warnings"].is_array(), "envelope carries warnings");
}

#[test]
fn online_lookup_keeps_native_http_failure_without_external_network() {
    let store = fresh_store("http-error");
    let peer = geonames::Peer::new(503);
    let (_, stderr, code) = peer.run(
        &[
            "natal",
            "--date",
            "1990-07-15",
            "--time",
            "10:30",
            "--city",
            "Rome",
            "--nation",
            "IT",
            "--online",
            "-f",
            "json",
        ],
        &store,
    );
    assert_eq!(code, 7, "native network error: {stderr}");
    assert!(
        stderr.contains("HTTP status 503"),
        "actual HTTP failure: {stderr}"
    );
    assert_eq!(peer.requests().len(), 1);
    std::fs::remove_dir_all(store).unwrap();
}

#[test]
fn partial_coordinates_refuse_explicitly() {
    let store = fresh_store("partial-coords");
    let (_, stderr, code) = run(
        &[
            "natal",
            "--date",
            "1990-07-15",
            "--time",
            "10:30",
            "--lat",
            "41.9",
            "-f",
            "json",
        ],
        &store,
    );
    assert_eq!(code, 4);
    assert!(
        stderr.contains("all-or-nothing"),
        "refusal names the coordinate group rule: {stderr}"
    );
}

#[test]
fn unknown_point_name_refuses_explicitly() {
    let store = fresh_store("bad-point");
    let mut args = natal_flags();
    args.extend(["--points", "Foo", "-f", "json"]);
    let (_, stderr, code) = run(&args, &store);
    assert_eq!(code, 4);
    assert!(
        stderr.contains("valid astrological point"),
        "refusal names the point vocabulary: {stderr}"
    );
}

#[test]
fn explicit_format_flag_beats_the_format_environment() {
    let store = fresh_store("format-env");
    let mut args = natal_flags();
    args.extend(["-f", "json"]);
    let (json_out, _, json_code) = run_with_env(&args, &store, &[("KERYKEION_CLI_FORMAT", "text")]);
    assert_eq!(json_code, 0);
    assert!(
        serde_json::from_str::<serde_json::Value>(&json_out).is_ok(),
        "explicit -f json wins over the text environment"
    );
    let mut text_args = natal_flags();
    text_args.extend(["-f", "text"]);
    let (text_out, _, text_code) =
        run_with_env(&text_args, &store, &[("KERYKEION_CLI_FORMAT", "json")]);
    assert_eq!(text_code, 0);
    assert!(
        text_out.contains("Subject Report"),
        "explicit -f text wins over the json environment"
    );
}
