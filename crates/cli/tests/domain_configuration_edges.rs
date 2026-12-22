//! Domain and configuration edge cases exercised end to end.
//!
//! Every path runs the real binary offline through native LibEphemeris
//! with an isolated profile home and asserts the product-level
//! contract for that edge: exit code, payload shape and the wide value
//! window that proves the configuration actually took effect. Windows
//! are deliberately wide (whole-sign ranges, named identifiers,
//! verbatim error families). The existing Extended corpus is selected because
//! the BCE case lies outside Base coverage. No reference vectors are compared
//! here. Failure cases assert the
//! documented explicit-refusal posture (exit 4 + named stderr family),
//! never a silent substitution.

use std::process::Command;

/// Run the built binary with `args` inside the isolated profile `store`.
fn run(args: &[&str], store: &std::path::Path) -> (String, String, i32) {
    let binary = env!("CARGO_BIN_EXE_kerykeion");
    let output = Command::new(binary)
        .args(args)
        .env("XDG_CONFIG_HOME", store)
        .env("KERYKEION_CLI_FORMAT", "json")
        .env("KERYKEION_BACKEND", "libephemeris")
        .env("KERYKEION_LEB_MODE", "leb")
        .env("LIBEPHEMERIS_PRECISION", "extended")
        .env("LIBEPHEMERIS_NETWORK_POLICY", "sealed")
        .env_remove("KERYKEION_LEB_FILE")
        .env_remove("LIBEPHEMERIS_LEB")
        .output()
        .expect("the kerykeion binary runs");
    (
        String::from_utf8(output.stdout).expect("stdout is UTF-8"),
        String::from_utf8(output.stderr).expect("stderr is UTF-8"),
        output.status.code().unwrap_or(-1),
    )
}

/// A fresh isolated profile home (no stored subjects needed here).
fn fresh_store(tag: &str) -> std::path::PathBuf {
    let home = std::env::temp_dir().join(format!(
        "kerykeion-rel04b-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock runs")
            .as_nanos()
    ));
    std::fs::create_dir_all(&home).expect("home is creatable");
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

#[test]
fn sidereal_lahiri_shifts_the_sun_by_ayanamsha_scale() {
    let store = fresh_store("sidereal");
    let mut args = natal_flags();
    args.extend([
        "--zodiac",
        "sidereal",
        "--sidereal-mode",
        "lahiri",
        "-f",
        "json",
    ]);
    let (stdout, _, code) = run(&args, &store);
    assert_eq!(code, 0);
    let payload: serde_json::Value =
        serde_json::from_str(&stdout).expect("stdout is a clean JSON payload");
    assert_eq!(payload["zodiac_type"], "Sidereal");
    assert_eq!(payload["sidereal_mode"], "LAHIRI");
    // Tropical Sun ~112.6°; Lahiri ayanamsha ~23.7° lands in Gemini.
    let sun = payload["sun"]["abs_pos"]
        .as_f64()
        .expect("the Sun carries an absolute longitude");
    assert!((80.0..95.0).contains(&sun), "sidereal Sun abs_pos = {sun}");
}

#[test]
fn polar_latitude_falls_back_with_an_explicit_warning() {
    let store = fresh_store("polar");
    let (stdout, stderr, code) = run(
        &[
            "natal",
            "--date",
            "1990-07-15",
            "--time",
            "10:30",
            "--lat",
            "78.22",
            "--lng",
            "15.63",
            "--tz",
            "Arctic/Longyearbyen",
            "-f",
            "json",
        ],
        &store,
    );
    assert_eq!(code, 0);
    assert!(
        stderr.to_lowercase().contains("polar"),
        "fallback names the polar cause: {stderr}"
    );
    assert!(
        stderr.contains("Porphyry") || stderr.contains("'O'"),
        "fallback names the substitute system: {stderr}"
    );
    let payload: serde_json::Value =
        serde_json::from_str(&stdout).expect("stdout is a clean JSON payload");
    assert_eq!(
        payload["houses_system_identifier"], "P",
        "requested system stays labelled"
    );
    assert!(
        payload["first_house"]["abs_pos"].as_f64().is_some(),
        "substitute cusps are cast"
    );
}

#[test]
fn dst_fold_without_is_dst_refuses_explicitly() {
    let store = fresh_store("fold-refusal");
    let (_, stderr, code) = run(
        &[
            "natal",
            "--date",
            "2024-11-03",
            "--time",
            "01:30",
            "--lat",
            "40.7",
            "--lng",
            "-74.0",
            "--tz",
            "America/New_York",
            "-f",
            "json",
        ],
        &store,
    );
    assert_eq!(code, 4);
    assert!(
        stderr.contains("Ambiguous"),
        "fold names the ambiguity: {stderr}"
    );
}

#[test]
fn dst_fold_with_is_dst_resolves_the_earlier_reading() {
    let store = fresh_store("fold-resolved");
    let (stdout, _, code) = run(
        &[
            "natal",
            "--date",
            "2024-11-03",
            "--time",
            "01:30",
            "--lat",
            "40.7",
            "--lng",
            "-74.0",
            "--tz",
            "America/New_York",
            "--set",
            "is_dst=true",
            "-f",
            "json",
        ],
        &store,
    );
    assert_eq!(code, 0);
    let payload: serde_json::Value =
        serde_json::from_str(&stdout).expect("stdout is a clean JSON payload");
    assert!(
        payload["iso_formatted_local_datetime"]
            .as_str()
            .unwrap_or("")
            .ends_with("-04:00"),
        "earlier (larger-offset) reading wins"
    );
}

#[test]
fn dst_gap_refuses_explicitly() {
    let store = fresh_store("gap-refusal");
    let (_, stderr, code) = run(
        &[
            "natal",
            "--date",
            "2024-03-10",
            "--time",
            "02:30",
            "--lat",
            "40.7",
            "--lng",
            "-74.0",
            "--tz",
            "America/New_York",
            "-f",
            "json",
        ],
        &store,
    );
    assert_eq!(code, 4);
    assert!(
        stderr.contains("Non-existent"),
        "gap names the missing wall time: {stderr}"
    );
}

#[test]
fn detached_bce_date_is_a_usage_error() {
    let store = fresh_store("bce-usage");
    // The pinned argparse grammar treats a hyphenated BCE date as an option,
    // unlike a negative scalar. Keep that original spelling as a usage refusal.
    let (stdout, stderr, code) = run(
        &[
            "natal",
            "--date",
            "-0440-03-15",
            "--time",
            "12:00",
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
    assert_eq!(code, 2);
    assert!(stdout.is_empty());
    assert!(
        stderr.contains("argument --date: expected one argument"),
        "{stderr}"
    );
    std::fs::remove_dir_all(&store).unwrap();
}

/// The SDK looks for the Extended core in these three locations under the
/// configured data root. No bundled tier covers this BCE date.
fn extended_core_available() -> bool {
    let root = std::env::var_os("LIBEPHEMERIS_DATA_DIR")
        .filter(|value| !value.is_empty())
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::home_dir().map(|home| home.join(".libephemeris")));
    if let Some(root) = root {
        for relative in [
            "leb2/extended_core.leb2",
            "leb/extended_core.leb2",
            "extended_core.leb2",
        ] {
            let path = root.join(relative);
            match std::fs::metadata(&path) {
                Ok(metadata) => {
                    assert!(
                        metadata.is_file(),
                        "{} must be a regular file",
                        path.display()
                    );
                    return true;
                }
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => panic!("Cannot inspect {}: {error}", path.display()),
            }
        }
        eprintln!(
            "Skipping BCE chart: extended_core.leb2 is unavailable in {}",
            root.display()
        );
    } else {
        eprintln!("Skipping BCE chart: no external ephemeris data directory");
    }
    false
}

#[test]
fn bce_date_casts_with_negative_year_stamps() {
    if !extended_core_available() {
        return;
    }
    let store = fresh_store("bce");
    // An attached operand carries the same date unchanged to the existing
    // subject/date owner, matching Source's documented negative-year grammar.
    let (stdout, stderr, code) = run(
        &[
            "natal",
            "--date=-0440-03-15",
            "--time",
            "12:00",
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
    assert_eq!(code, 0, "{stderr}");
    let payload: serde_json::Value =
        serde_json::from_str(&stdout).expect("stdout is a clean JSON payload");
    assert!(
        payload["iso_formatted_local_datetime"]
            .as_str()
            .unwrap_or("")
            .starts_with("-0440"),
        "local stamp keeps the BCE year"
    );
    assert!(
        payload["sun"]["abs_pos"].as_f64().is_some(),
        "BCE Sun is placed"
    );
    std::fs::remove_dir_all(&store).unwrap();
}

#[test]
fn user_ayanamsa_without_parameters_refuses_explicitly() {
    let store = fresh_store("user-mode");
    let mut args = natal_flags();
    args.extend([
        "--zodiac",
        "sidereal",
        "--sidereal-mode",
        "user",
        "-f",
        "json",
    ]);
    let (_, stderr, code) = run(&args, &store);
    assert_eq!(code, 4);
    assert!(
        stderr.contains("USER"),
        "refusal names the USER requirement: {stderr}"
    );
}

#[test]
fn heliocentric_perspective_casts() {
    let store = fresh_store("helio");
    let mut args = natal_flags();
    args.extend(["--perspective", "heliocentric", "-f", "json"]);
    let (stdout, _, code) = run(&args, &store);
    assert_eq!(code, 0);
    let payload: serde_json::Value =
        serde_json::from_str(&stdout).expect("stdout is a clean JSON payload");
    // The Sun is the heliocentric center, so it carries no helio place.
    assert!(
        payload["sun"].is_null(),
        "helio Sun is absent (it is the center)"
    );
    assert!(
        payload["moon"]["abs_pos"].as_f64().is_some(),
        "helio Moon is placed"
    );
    assert!(
        payload["first_house"]["abs_pos"].as_f64().is_some(),
        "houses still cast"
    );
}

#[test]
fn topocentric_perspective_honours_altitude() {
    let store = fresh_store("topo");
    let mut args = natal_flags();
    args.extend([
        "--perspective",
        "topocentric",
        "--altitude",
        "100",
        "-f",
        "json",
    ]);
    let (stdout, _, code) = run(&args, &store);
    assert_eq!(code, 0);
    let payload: serde_json::Value =
        serde_json::from_str(&stdout).expect("stdout is a clean JSON payload");
    assert_eq!(payload["altitude"], 100.0);
    assert!(
        payload["moon"]["abs_pos"].as_f64().is_some(),
        "topo Moon is placed"
    );
}

#[test]
fn whole_sign_houses_are_labelled() {
    let store = fresh_store("wholesign");
    let mut args = natal_flags();
    args.extend(["--houses", "W", "-f", "json"]);
    let (stdout, _, code) = run(&args, &store);
    assert_eq!(code, 0);
    let payload: serde_json::Value =
        serde_json::from_str(&stdout).expect("stdout is a clean JSON payload");
    assert_eq!(payload["houses_system_identifier"], "W");
    assert!(
        payload["first_house"]["abs_pos"].as_f64().is_some(),
        "whole-sign cusps are cast"
    );
}

#[test]
fn fixed_star_channel_serves_known_and_omits_unknown() {
    let store = fresh_store("stars");
    let mut args = natal_flags();
    args.extend(["--fixed-stars", "Sirius", "-f", "json"]);
    let (stdout, _, code) = run(&args, &store);
    assert_eq!(code, 0);
    let payload: serde_json::Value =
        serde_json::from_str(&stdout).expect("stdout is a clean JSON payload");
    let stars = payload["fixed_stars"]
        .as_array()
        .expect("star channel present");
    assert_eq!(stars.len(), 1);
    assert!(stars[0]["abs_pos"].as_f64().is_some(), "Sirius placed");

    let mut bad = natal_flags();
    bad.extend(["--fixed-stars", "NoSuchStarXYZ", "-f", "json"]);
    let (bad_out, _, bad_code) = run(&bad, &store);
    assert_eq!(bad_code, 0, "unknown names omit, not fail");
    let bad_payload: serde_json::Value =
        serde_json::from_str(&bad_out).expect("stdout is a clean JSON payload");
    assert!(
        bad_payload["fixed_stars"]
            .as_array()
            .is_some_and(|v| v.is_empty()),
        "unknown names are omitted"
    );
}

#[test]
fn isolated_profiles_do_not_leak_into_each_other() {
    let first = fresh_store("isolate-a");
    let second = fresh_store("isolate-b");
    let mut full = natal_flags();
    full.extend(["-f", "json"]);
    let (one, _, code_one) = run(&full, &first);
    let (two, _, code_two) = run(&full, &second);
    assert_eq!((code_one, code_two), (0, 0));
    assert_eq!(one, two, "same inputs give byte-identical outputs");
}
