//! End-to-end smoke for the first runnable CLI slice.
//!
//! The binary casts a real offline natal subject through the LibEphemeris
//! backend and emits it. JSON goes to stdout with warnings (if any) on
//! stderr, so the piped payload stays parseable; failures use the pinned
//! exit-code roles (2 usage, 4 invalid input).

use std::process::Command;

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

/// Offline flags shared by the happy-path cases.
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
fn malformed_civil_shapes_fail_before_subject_calculation() {
    for (date, time, message) in [
        (
            "1-001-1",
            "1:01",
            "invalid date '1-001-1'; expected YYYY-MM-DD (negative year = BCE)",
        ),
        (
            "1990-1-1",
            "1:1",
            "invalid time '1:1'; expected HH:MM or HH:MM:SS",
        ),
    ] {
        let (stdout, stderr, code) = run(&[
            "natal",
            "--date",
            date,
            "--time",
            time,
            "--lat",
            "0",
            "--lng",
            "0",
            "--tz",
            "UTC",
            "--offline",
        ]);
        assert_eq!(code, 4);
        assert!(stdout.is_empty());
        assert!(stderr.contains(message), "{stderr}");
        assert!(!stderr.contains("ephemeris_source_fallback"));
    }
}

#[test]
fn natal_json_payload_is_a_real_subject() {
    let mut args = natal_flags();
    args.extend(["-f", "json"]);
    let (stdout, _stderr, code) = run(&args);
    assert_eq!(code, 0);
    let payload: serde_json::Value =
        serde_json::from_str(&stdout).expect("stdout is a clean JSON payload");
    assert_eq!(payload["name"], "Ada");
    assert_eq!(payload["tz_str"], "Europe/Rome");
    // Mid-July Sun in Cancer (~112° absolute): a real cast, not a fixture.
    let sun = payload["sun"]["abs_pos"]
        .as_f64()
        .expect("the Sun carries an absolute longitude");
    assert!((110.0..115.0).contains(&sun), "Sun abs_pos = {sun}");
    assert_eq!(payload["houses_system_identifier"], "P");
}

#[test]
fn natal_text_report_names_the_subject() {
    let mut args = natal_flags();
    args.extend(["-f", "text"]);
    let (stdout, _stderr, code) = run(&args);
    assert_eq!(code, 0);
    assert!(stdout.contains("Ada"), "report names the subject");
}

#[test]
fn natal_output_file_takes_the_payload() {
    let dir = std::env::temp_dir().join(format!("kerykeion-cli-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("scratch dir");
    let path = dir.join("natal.json");
    let mut owned: Vec<String> = natal_flags()
        .iter()
        .map(|flag| (*flag).to_owned())
        .collect();
    owned.extend(["-f".to_owned(), "json".to_owned(), "-o".to_owned()]);
    owned.push(path.to_string_lossy().into_owned());
    let refs: Vec<&str> = owned.iter().map(String::as_str).collect();
    let (stdout, _stderr, code) = run(&refs);
    assert_eq!(code, 0);
    assert!(
        stdout.is_empty(),
        "the payload goes to the file, not stdout"
    );
    let body = std::fs::read_to_string(&path).expect("output file written");
    let payload: serde_json::Value =
        serde_json::from_str(&body).expect("the file holds the JSON payload");
    assert_eq!(payload["name"], "Ada");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn natal_missing_time_is_invalid_input() {
    let (_stdout, stderr, code) = run(&[
        "natal",
        "--date",
        "1990-07-15",
        "--lat",
        "41.9",
        "--lng",
        "12.5",
        "--tz",
        "Europe/Rome",
    ]);
    assert_eq!(code, 4);
    assert!(stderr.contains("--time"));
}

#[test]
fn unknown_command_is_usage() {
    let (_stdout, stderr, code) = run(&["nattal"]);
    assert_eq!(code, 2);
    assert!(stderr.contains("argument <command>: invalid choice: 'nattal'"));
}
