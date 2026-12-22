//! End-to-end smoke for output formats, envelopes and exit codes.
//!
//! The binary casts real offline subjects through native LibEphemeris. Payloads go to stdout (or `-o` FILE, whose parents are
//! created); warnings go to stderr; `--envelope` wraps JSON in-band;
//! `--warnings-as-errors` exits 9 after the payload is out (proven with a
//! real polar fallback, not a fixture).

use std::process::Command;

/// Run the built binary with `args`, capturing both streams and the code.
fn run(args: &[&str]) -> (String, String, i32) {
    let binary = env!("CARGO_BIN_EXE_kerykeion");
    let output = Command::new(binary)
        .args(args)
        .env("KERYKEION_CLI_FORMAT", "json")
        .env_remove("KERYKEION_BACKEND")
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
    ]
}

#[test]
fn natal_svg_payload_is_a_real_wheel() {
    let mut args = natal_flags();
    args.extend(["-f", "svg"]);
    let (stdout, stderr, code) = run(&args);
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stdout.contains("<svg"), "the payload is drawn markup");
    assert_eq!(stderr, "");
}

#[test]
fn natal_xml_payload_is_subject_context() {
    let mut args = natal_flags();
    args.extend(["-f", "xml"]);
    let (stdout, stderr, code) = run(&args);
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(
        stdout.trim_start().starts_with("<chart"),
        "stdout: {stdout:.120}"
    );
    assert!(stdout.ends_with('\n'));
}

#[test]
fn natal_envelope_carries_provenance_in_band() {
    let mut args = natal_flags();
    args.extend(["-f", "json", "--envelope"]);
    let (stdout, stderr, code) = run(&args);
    assert_eq!(code, 0, "stderr: {stderr}");
    let payload: serde_json::Value =
        serde_json::from_str(&stdout).expect("stdout is a clean JSON envelope");
    assert_eq!(
        payload["kerykeion"]["backend"],
        format!(
            "{} (libephemeris)",
            kerykeion_core::backend::libephemeris::BACKEND_ID
        )
    );
    assert!(
        payload["kerykeion"]["generated_at"]
            .as_str()
            .is_some_and(|stamp| stamp.contains('T')),
        "the envelope stamps generation time"
    );
    assert!(payload["warnings"].is_array());
    assert_eq!(payload["data"]["tz_str"], "Europe/Rome");
    assert_eq!(stderr, "", "no subject warnings here: {stderr}");
}

#[test]
fn envelope_outside_json_is_invalid_input() {
    let mut args = natal_flags();
    args.extend(["-f", "text", "--envelope"]);
    let (stdout, stderr, code) = run(&args);
    assert_eq!(code, 4);
    assert!(stderr.contains("--envelope wraps the payload"));
    assert!(stdout.is_empty());
}

#[test]
fn output_file_creates_missing_parents() {
    let dir = std::env::temp_dir().join(format!("kerykeion-cli-{}", std::process::id()));
    let path = dir.join("nested").join("deep").join("natal.svg");
    let mut owned: Vec<String> = natal_flags()
        .iter()
        .map(|flag| (*flag).to_owned())
        .collect();
    owned.extend(["-f".to_owned(), "svg".to_owned(), "-o".to_owned()]);
    owned.push(path.to_string_lossy().into_owned());
    let refs: Vec<&str> = owned.iter().map(String::as_str).collect();
    let (stdout, stderr, code) = run(&refs);
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stdout.is_empty(), "the payload goes to the file");
    let body = std::fs::read_to_string(&path).expect("nested output file written");
    assert!(body.contains("<svg"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn polar_fallback_warns_on_stderr_and_exits_nine_on_demand() {
    // Tromsø: Placidus is undefined inside the polar circle, so the cast
    // records a real house fallback warning.
    let base = vec![
        "natal",
        "--date",
        "1990-07-15",
        "--time",
        "10:30",
        "--lat",
        "69.65",
        "--lng",
        "18.96",
        "--tz",
        "Europe/Oslo",
        "-f",
        "json",
    ];
    let (stdout, stderr, code) = run(&base);
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(stderr.contains("house fallback"), "stderr: {stderr}");
    assert!(
        serde_json::from_str::<serde_json::Value>(&stdout).is_ok(),
        "the payload stays clean JSON"
    );
    let mut flagged = vec!["--warnings-as-errors"];
    flagged.extend(base);
    let (stdout, stderr, code) = run(&flagged);
    assert_eq!(code, 9, "stderr: {stderr}");
    assert!(stderr.contains("house fallback"));
    assert!(
        serde_json::from_str::<serde_json::Value>(&stdout).is_ok(),
        "the payload is still out on exit 9"
    );
}

#[test]
fn traceback_expands_the_error_detail() {
    let mut plain = natal_flags();
    let timezone = plain.iter().position(|flag| *flag == "--tz").unwrap() + 1;
    plain[timezone] = "Nope/Zone";
    plain.extend(["-f", "json"]);
    let (plain_stdout, plain_stderr, plain_code) = run(&plain);
    assert_eq!(plain_code, 5);
    assert!(plain_stdout.is_empty());
    let (stdout, stderr, code) = run(&[
        "--traceback",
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
        "Nope/Zone",
        "-f",
        "json",
    ]);
    assert_eq!(code, plain_code);
    assert!(stdout.is_empty());
    let message = kerykeion_core::foundation::time::timezone_admission::diagnostic("'Nope/Zone'");
    assert_eq!(plain_stderr, format!("kerykeion: error: {message}\n"));
    assert!(stderr.ends_with(&format!("KerykeionException: {message}\n")));
    assert!(
        stderr.contains(
            "\n\nThe above exception was the direct cause of the following exception:\n\n"
        )
    );
    assert!(stderr.starts_with("ZoneInfoNotFoundError:"));
    assert!(!stderr.contains("kerykeion: error:"));
    // This asserts the retained semantic cause and wrapper; no physical frame
    // path, traceback stack or Source presentation adaptation is introduced.
}
