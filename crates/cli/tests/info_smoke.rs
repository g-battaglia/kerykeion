//! End-to-end smoke for all five `info`
//! subcommands through the real binary.
//!
//! The `info` family needs no backend and no profile store: every payload is
//! a library table (`literals`, `points`, `stars`, `houses`, `methods`)
//! emitted with the text/json/xml/svg routing, `-o` files, `--envelope` and
//! the exit roles. Payload content parity against the pin lives in the
//! binary unit tests (byte-exact against
//! `validation/references/reference-cli-info/cases.json` via `json.dumps`); this suite
//! pins the process boundary — streams, files, envelopes and exit codes.

use std::process::Command;

/// Run the built binary with `args`.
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

#[test]
fn info_subs_emit_json_payloads_with_clean_stderr() {
    let (stdout, stderr, code) = run(&["info", "literals", "zzzz", "-f", "bad"]);
    assert_eq!(code, 4);
    assert!(stdout.is_empty());
    assert!(stderr.contains("no literal named 'zzzz'"), "{stderr}");
    assert!(!stderr.contains("unknown format"));
    for (leaf, key) in [
        ("literals", "ApsisKind"),
        ("points", "default"),
        ("stars", "royal"),
        ("houses", "letters"),
        ("methods", "dominants_method"),
    ] {
        let (stdout, stderr, code) = run(&["info", leaf, "-f", "json"]);
        assert_eq!(code, 0, "{leaf}: {stderr}");
        assert_eq!(stderr, "", "{leaf} has no application warnings");
        let payload: serde_json::Value = serde_json::from_str(&stdout).expect("payload is JSON");
        assert!(payload.get(key).is_some(), "{leaf} carries its first table");
        assert!(stdout.ends_with('\n'));
    }
}

#[test]
fn info_text_matches_json_and_envelope_wraps() {
    let (json, _, _) = run(&["info", "methods", "-f", "json"]);
    let (text, _, _) = run(&["info", "methods", "-f", "text"]);
    assert_eq!(text, json, "text renders the JSON tables verbatim");
    let (stdout, stderr, code) = run(&["info", "methods", "-f", "json", "--envelope"]);
    assert_eq!(code, 0, "{stderr}");
    assert_eq!(stderr, "");
    let envelope: serde_json::Value = serde_json::from_str(&stdout).expect("envelope is JSON");
    assert!(envelope["data"].get("dominants_method").is_some());
    assert_eq!(envelope["warnings"], serde_json::Value::Array(Vec::new()));
    assert!(envelope["kerykeion"].get("version").is_some());
    let (_, _, code) = run(&["info", "methods", "-f", "text", "--envelope"]);
    assert_eq!(code, 4, "envelope needs json");
}

#[test]
fn info_refusals_name_the_pinned_texts() {
    let (_, stderr, code) = run(&["info", "houses", "-f", "xml"]);
    assert_eq!(code, 4);
    assert!(stderr.contains("Unsupported model type: dict. Supported types are:"));
    let (_, stderr, code) = run(&["info", "houses", "-f", "svg"]);
    assert_eq!(code, 5);
    assert!(stderr.contains("SVG output needs a chart-data model"));
    let (_, stderr, code) = run(&["info", "literals", "Nope", "-f", "json"]);
    assert_eq!(code, 4);
    assert!(stderr.contains("no literal named 'Nope'"));
}

#[test]
fn info_writes_files_and_helps() {
    let dir = std::env::temp_dir().join(format!(
        "kerykeion-info-smoke-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock runs")
            .as_nanos()
    ));
    let target = dir.join("sub").join("points.json");
    let (stdout, stderr, code) = run(&[
        "info",
        "points",
        "-o",
        target.to_str().expect("path is UTF-8"),
    ]);
    assert_eq!(code, 0, "{stderr}");
    assert!(stdout.is_empty(), "the payload goes to the file");
    let body = std::fs::read_to_string(&target).expect("file is written");
    assert!(body.contains("\"default\""));
    std::fs::remove_dir_all(&dir).ok();
    let (stdout, _, code) = run(&["info", "stars", "--help"]);
    assert_eq!(code, 0);
    assert!(stdout.contains("kerykeion info stars"));
    let (stdout, _, code) = run(&["info"]);
    assert_eq!(code, 0);
    assert!(stdout.contains("literals"));
}
