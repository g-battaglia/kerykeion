//! End-to-end smoke for the `now` command.
//!
//! The binary casts the current moment at a place through the LibEphemeris
//! backend and emits it, and wires the shared frame flags
//! (`--zodiac/--sidereal-mode/--houses/--perspective/--altitude/--points/--fixed-stars`)
//! onto both `natal` and `now`. JSON goes to stdout, warnings (if any) to
//! stderr; failures use the pinned exit-code roles (2 usage, 4 invalid
//! input).

use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

/// Run the built binary with `args`, capturing both streams and the code.
fn run(args: &[&str]) -> (String, String, i32) {
    let binary = env!("CARGO_BIN_EXE_kerykeion");
    let output = Command::new(binary)
        .args(args)
        .env("KERYKEION_CLI_FORMAT", "json")
        .output()
        .expect("the kerykeion binary runs");
    (
        String::from_utf8(output.stdout).expect("stdout is UTF-8"),
        String::from_utf8(output.stderr).expect("stderr is UTF-8"),
        output.status.code().unwrap_or(-1),
    )
}

/// Offline place flags shared by the happy-path cases (`UTC` so the cast
/// date equals the UTC date exactly, with no midnight-boundary flakiness).
fn place_flags() -> Vec<&'static str> {
    vec![
        "--lat", "41.9", "--lng", "12.5", "--tz", "UTC", "--name", "Roma",
    ]
}

/// Today's UTC (year, month, day) from the clock, via the exact
/// days-to-civil conversion (Howard Hinnant's algorithm).
fn today_utc() -> (i64, u32, u32) {
    let days = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("the clock is after 1970")
        .as_secs()
        .div_euclid(86_400) as i64;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

#[test]
fn now_json_payload_casts_the_current_moment() {
    let mut args = vec!["now"];
    args.extend(place_flags());
    args.extend(["-f", "json"]);
    let (stdout, _stderr, code) = run(&args);
    assert_eq!(code, 0);
    let payload: serde_json::Value =
        serde_json::from_str(&stdout).expect("stdout is a clean JSON payload");
    assert_eq!(payload["name"], "Roma");
    assert_eq!(payload["tz_str"], "UTC");
    assert_eq!(payload["houses_system_identifier"], "P");
    // The factory fills the missing moment from "now": the cast date is today.
    let (year, month, day) = today_utc();
    assert_eq!(payload["year"], year);
    assert_eq!(payload["month"], month);
    assert_eq!(payload["day"], day);
    let sun = payload["sun"]["abs_pos"]
        .as_f64()
        .expect("the Sun carries an absolute longitude");
    assert!((0.0..360.0).contains(&sun), "Sun abs_pos = {sun}");
}

#[test]
fn now_text_report_names_the_subject() {
    let mut args = vec!["now"];
    args.extend(place_flags());
    args.extend(["-f", "text"]);
    let (stdout, _stderr, code) = run(&args);
    assert_eq!(code, 0);
    assert!(stdout.contains("Roma"), "report names the subject");
}

#[test]
fn natal_sidereal_frame_is_a_real_recast() {
    // Mid-July tropical Sun in Cancer (~112.6°); sidereal Lahiri shifts it
    // back by the ~23.86° ayanamsa into Gemini (~88.9°). A real recast, not
    // a relabelled payload.
    let (stdout, _stderr, code) = run(&[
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
        "--houses",
        "W",
        "--zodiac",
        "Sidereal",
        "--sidereal-mode",
        "Lahiri",
        "-f",
        "json",
    ]);
    assert_eq!(code, 0);
    let payload: serde_json::Value =
        serde_json::from_str(&stdout).expect("stdout is a clean JSON payload");
    assert_eq!(payload["houses_system_identifier"], "W");
    assert_eq!(payload["zodiac_type"], "Sidereal");
    let sun = payload["sun"]["abs_pos"]
        .as_f64()
        .expect("the Sun carries an absolute longitude");
    assert!((85.0..95.0).contains(&sun), "sidereal Sun abs_pos = {sun}");
}

#[test]
fn natal_bad_frame_flag_is_invalid_input() {
    let (stdout, stderr, code) = run(&[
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
        "--zodiac",
        "Placid",
    ]);
    assert_eq!(code, 4);
    assert!(stdout.is_empty());
    assert!(stderr.contains("--zodiac must be"));
}

#[test]
fn now_moment_flag_is_usage() {
    let (_stdout, stderr, code) = run(&[
        "now",
        "--date",
        "1990-07-15",
        "--lat",
        "41.9",
        "--lng",
        "12.5",
        "--tz",
        "UTC",
    ]);
    assert_eq!(code, 2);
    // `now` has no date parameter in the pinned function signature, so
    // argparse rejects this tail before any clock or command work.
    assert!(
        stderr.contains("unrecognized arguments: --date 1990-07-15"),
        "{stderr}"
    );
}
