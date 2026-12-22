//! Exit codes and output formats across CLI command families.
//!
//! Locks the differential probe over the pinned `errors`/`rendering`/
//! `warnings`/`diagnostics` surface: the sampling ceiling refuses with exit
//! 8 (never a panic traceback) even for 5-digit sample counts, envelope and
//! SVG refusals keep their exit roles with an empty stdout on the
//! subject/info/call families, and `call --list` text is the JSON dump
//! (the pinned `render_text` fallback for a list of dicts).

use std::process::Command;

fn run(args: &[&str], store: &std::path::Path) -> (String, String, i32) {
    let binary = env!("CARGO_BIN_EXE_kerykeion");
    let output = Command::new(binary)
        .args(args)
        .env("XDG_DATA_HOME", store)
        .env("KERYKEION_CLI_FORMAT", "json")
        .output()
        .expect("the kerykeion binary runs");
    (
        String::from_utf8(output.stdout).expect("stdout is UTF-8"),
        String::from_utf8(output.stderr).expect("stderr is UTF-8"),
        output.status.code().unwrap_or(-1),
    )
}

fn fresh_store(tag: &str) -> std::path::PathBuf {
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let id = COUNTER.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "kerykeion-exit-matrix-{tag}-{}-{id}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).expect("scratch store");
    dir
}

#[test]
fn five_digit_sample_count_refuses_with_exit_eight() {
    let store = fresh_store("ceiling");
    let (out, err, code) = run(
        &[
            "ephemeris",
            "--from",
            "2000-01-01",
            "--to",
            "2100-01-01",
            "--step-type",
            "days",
            "--step",
            "1",
            "-f",
            "json",
        ],
        &store,
    );
    assert_eq!(code, 8, "stderr: {err}");
    assert!(out.is_empty(), "a refused series emits no payload");
    assert!(
        err.contains("36,526 days"),
        "the count carries Python `:,` grouping: {err}"
    );
    assert!(
        !err.contains("panicked"),
        "no traceback leaks past the clean error line: {err}"
    );
}

#[test]
fn subject_list_envelope_refusal_keeps_exit_four() {
    let store = fresh_store("list");
    let (out, err, code) = run(&["subject", "list", "-f", "text", "--envelope"], &store);
    assert_eq!(code, 4, "stderr: {err}");
    assert!(out.is_empty());
    assert!(
        err.contains("--envelope wraps the payload"),
        "stderr: {err}"
    );
}

#[test]
fn info_svg_refusal_keeps_exit_five() {
    let store = fresh_store("info");
    let (out, err, code) = run(&["info", "literals", "-f", "svg"], &store);
    assert_eq!(code, 5, "stderr: {err}");
    assert!(out.is_empty());
    assert!(
        err.contains("SVG output needs a chart-data model"),
        "stderr: {err}"
    );
}

#[test]
fn call_list_text_is_the_json_dump() {
    let store = fresh_store("call");
    let (out, err, code) = run(&["call", "--list", "-f", "text"], &store);
    assert_eq!(code, 0, "stderr: {err}");
    assert!(
        out.starts_with("[\n"),
        "a list of dicts has no report shape, so text is JSON: {out:.120}"
    );
}

#[test]
fn status_envelope_keeps_pin_key_order() {
    // The pinned `_wrap_envelope` returns `kerykeion`, `warnings`, `data` in
    // insertion order (inner `generated_at`, `version`, `backend`); a
    // `serde_json::json!` map would alphabetise them (`data` first).
    let store = fresh_store("envelope-order");
    let (out, err, code) = run(&["status", "-f", "json", "--envelope"], &store);
    assert_eq!(code, 0, "stderr: {err}");
    let top = out.find("\"kerykeion\"").expect("kerykeion");
    let warnings = out.find("\"warnings\"").expect("warnings");
    let data = out.find("\"data\"").expect("data");
    assert!(
        top < warnings && warnings < data,
        "envelope keeps the pinned key order: {out:.300}"
    );
    let meta = out.find("\"generated_at\"").expect("generated_at");
    let version = out.find("\"version\"").expect("version");
    let backend = out.find("\"backend\"").expect("backend");
    assert!(
        meta < version && version < backend,
        "provenance keeps the pinned key order: {out:.300}"
    );
}
