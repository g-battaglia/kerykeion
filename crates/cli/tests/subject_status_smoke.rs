//! End-to-end smoke for the five
//! `subject` subcommands and `status` (with `--check`) through the real
//! binary.
//!
//! `save` persists an offline birth recipe (0600, path on stdout, human
//! line on stderr); `show`/`list`/`path` read back without casting;
//! `verify` rebuilds through native LibEphemeris; `status`
//! reports the effective backend/data/env payload with text/json shapes
//! and exit 6 when a `--check` assertion fails. The store is a temporary
//! directory wired via `XDG_CONFIG_HOME`, so user profiles are never
//! touched.

use std::process::Command;

/// Run the built binary with `args` and `store` as the profile home.
fn run(args: &[&str], store: &std::path::Path) -> (String, String, i32) {
    let binary = env!("CARGO_BIN_EXE_kerykeion");
    let output = Command::new(binary)
        .args(args)
        .env("XDG_CONFIG_HOME", store)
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

/// A fresh profile home (no seed: `save` creates the recipes).
fn fresh_store(tag: &str) -> std::path::PathBuf {
    let home = std::env::temp_dir().join(format!(
        "kerykeion-subject-smoke-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock runs")
            .as_nanos()
    ));
    std::fs::create_dir_all(&home).expect("home is creatable");
    home
}

#[test]
fn stored_birth_without_time_keeps_complete_source_refusal() {
    let store = fresh_store("missing-time");
    let path = store.join("missing-time.json");
    std::fs::write(&path, r#"{"kerykeion_profile":1,"name":"N","input":{"mode":"birth","date":"1990-1-1","lat":0,"lng":0,"tz_str":"UTC"}}"#).expect("write input recipe");
    let (stdout, stderr, code) = run(
        &["natal", "-s", path.to_str().expect("UTF-8 scratch path")],
        &store,
    );
    assert_eq!(code, 4);
    assert!(stdout.is_empty());
    assert!(
        stderr.contains(kerykeion_cli::call::cli_validation::MISSING_BIRTH_TIME),
        "{stderr}"
    );
    assert!(stderr.contains("Pass --time, or use `kerykeion now` for the current moment."));
    assert!(!stderr.contains("ephemeris_source_fallback"));
    std::fs::remove_dir_all(store).expect("remove input scratch directory");
}

#[test]
fn subject_save_show_list_path_verify_round_trip() {
    let store = fresh_store("round-trip");
    let (out, err, code) = run(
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
    assert!(out.ends_with("ada.json\n"), "path on stdout: {out}");
    assert!(err.contains("Saved profile 'ada'"), "human line: {err}");

    let (out, err, code) = run(&["subject", "show", "ada"], &store);
    assert_eq!(code, 0, "show stderr: {err}");
    assert!(out.contains("\"Europe/Rome\""), "show payload: {out}");

    let (out, err, code) = run(&["subject", "list"], &store);
    assert_eq!(code, 0, "list stderr: {err}");
    assert!(out.contains("\"ada\""), "list payload: {out}");

    let (out, err, code) = run(&["subject", "path", "ada"], &store);
    assert_eq!(code, 0, "path stderr: {err}");
    assert!(out.ends_with("ada.json\n"), "path payload: {out}");
    assert!(err.is_empty(), "path is quiet: {err}");

    let (out, err, code) = run(&["subject", "verify", "ada"], &store);
    assert_eq!(code, 0, "verify stderr: {err}");
    assert!(out.contains("\"ok\": true"), "verify payload: {out}");
    assert!(out.contains("\"sun\": \"Can\""), "verify payload: {out}");

    let (wrapped, err, code) = run(&["subject", "verify", "ada", "--envelope"], &store);
    assert_eq!(code, 0, "verify envelope stderr: {err}");
    let envelope: serde_json::Value = serde_json::from_str(&wrapped).expect("valid JSON envelope");
    let bare: serde_json::Value = serde_json::from_str(&out).expect("valid verification summary");
    assert_eq!(envelope["data"], bare);
    // Parsing as a JSON map alone would hide an alphabetically reordered payload.
    let (_, mut data) = wrapped.split_once("\"data\": {").expect("summary object");
    for key in ["ok", "name", "zodiac_type", "sun", "moon", "ascendant"] {
        (_, data) = data
            .split_once(&format!("\"{key}\":"))
            .expect("ordered field");
    }
}

#[test]
fn subject_profile_arms_keep_pin_texts() {
    let store = fresh_store("profile-arms");
    // An empty name keeps the pin's dedicated text (raised before the
    // charset check), on both the write and the read path.
    for args in [
        vec!["subject", "save", ""],
        vec!["subject", "show", ""],
        vec!["subject", "path", ""],
    ] {
        let (_, err, code) = run(&args, &store);
        assert_eq!(code, 4, "empty name is invalid input: {args:?}");
        assert!(
            err.contains("profile name must not be empty"),
            "stderr: {err}"
        );
    }
    // `-` never resolves (piped recipes stay a later slice).
    let (_, err, code) = run(&["subject", "path", "-"], &store);
    assert_eq!(code, 4, "stdin marker is invalid input");
    assert!(
        err.contains("No profile named '-' and no such file."),
        "stderr: {err}"
    );
    // A path-shaped miss is a missing file, not a store miss.
    let (_, err, code) = run(&["subject", "path", "a/b"], &store);
    assert_eq!(code, 4, "path-shaped specs name the file");
    assert!(err.contains("No such profile file: a/b"), "stderr: {err}");

    // A store miss suggests close names at the pinned 0.4 cutoff.
    for name in ["ada", "adam"] {
        let (_, err, code) = run(
            &[
                "subject",
                "save",
                name,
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
        assert_eq!(code, 0, "save {name}: {err}");
    }
    let (_, err, code) = run(&["subject", "show", "adx"], &store);
    assert_eq!(code, 4, "store miss is invalid input");
    assert!(
        err.contains("No profile named 'adx' and no such file. Did you mean: ada, adam?"),
        "stderr: {err}"
    );
    // The store lists names sorted, like the pinned `list_profiles`.
    let (out, err, code) = run(&["subject", "list"], &store);
    assert_eq!(code, 0, "list stderr: {err}");
    let ada = out.find("\"ada\"").expect("list payload: {out}");
    let adam = out.find("\"adam\"").expect("list payload: {out}");
    assert!(ada < adam, "sorted store names: {out}");

    // The saved file is the pinned byte shape: two-space JSON with no
    // trailing newline (UTF-8, LF only), mode 0600 in a 0700 store.
    let file = store.join("kerykeion").join("subjects").join("ada.json");
    let body = std::fs::read(&file).expect("profile file is readable");
    assert!(!body.ends_with(b"\n"), "no trailing newline");
    assert!(!body.contains(&b'\r'), "LF only");
    assert!(
        body.starts_with(b"{\n  \"kerykeion_profile\": 1,"),
        "pinned envelope order: {}",
        String::from_utf8_lossy(&body[..60])
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = std::fs::metadata(&file).expect("stat").permissions().mode() & 0o777;
        assert_eq!(mode, 0o600, "profile holds birth data");
        let mode = std::fs::metadata(file.parent().expect("store"))
            .expect("stat")
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o700, "profile store");
    }

    // Unknown envelope keys are ignored (another version still loads);
    // unknown recipe keys are refused (the pinned `extra="forbid"`).
    let future = store.join("kerykeion").join("subjects").join("future.json");
    std::fs::write(
        &future,
        "{\"kerykeion_profile\": 1, \"name\": \"F\", \"input\": {\"name\": \"F\"}, \"future_key\": 1}",
    )
    .expect("write");
    let (_, err, code) = run(&["subject", "show", "future"], &store);
    assert_eq!(code, 0, "envelope extras load: {err}");
    let bad = store.join("kerykeion").join("subjects").join("bad.json");
    std::fs::write(
        &bad,
        "{\"kerykeion_profile\": 1, \"name\": \"B\", \"input\": {\"name\": \"B\", \"bogus\": 1}}",
    )
    .expect("write");
    let (_, err, code) = run(&["subject", "show", "bad"], &store);
    assert_eq!(code, 4, "recipe extras refuse");
    assert!(!err.is_empty(), "a diagnostic names the refusal");
}

#[test]
fn subject_required_envelope_fields_refuse_at_load() {
    // The pin's `Profile` requires `name`/`input`: `profiles.load` raises
    // `Field required` there. The CLI's `_clean_message` reports that first
    // validation location, on `show` and factory-backed `verify` alike.
    let store = fresh_store("required-envelope");
    let dir = store.join("kerykeion").join("subjects");
    std::fs::create_dir_all(&dir).expect("store is creatable");
    std::fs::write(
        dir.join("noname.json"),
        "{\"kerykeion_profile\": 1, \"input\": {\"name\": \"X\"}}",
    )
    .expect("write");
    std::fs::write(
        dir.join("noinput.json"),
        "{\"kerykeion_profile\": 1, \"name\": \"ghost\"}",
    )
    .expect("write");
    for (args, field) in [
        (vec!["subject", "show", "noname"], "name"),
        (vec!["subject", "show", "noinput"], "input"),
        (vec!["subject", "verify", "noname"], "name"),
    ] {
        let (_, err, code) = run(&args, &store);
        assert_eq!(code, 4, "nameless/inputless files refuse: {args:?}");
        assert_eq!(
            err,
            format!("kerykeion: error: invalid input at {field}: Field required\n")
        );
    }
}

#[test]
fn subject_failures_keep_exit_roles() {
    let store = fresh_store("failures");
    let (_, err, code) = run(&["subject", "show", "ghost"], &store);
    assert_eq!(code, 4, "missing profile is invalid input");
    assert!(err.contains("No profile named 'ghost'"), "stderr: {err}");

    let (_, err, code) = run(
        &["subject", "save", "ada.json", "--date", "1990-07-15"],
        &store,
    );
    assert_eq!(code, 4, ".json names never load back");
    assert!(err.contains("cannot end in '.json'"), "stderr: {err}");

    let (_, err, code) = run(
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
        ],
        &store,
    );
    assert_eq!(code, 4, "partial coordinates");
    assert!(err.contains("all-or-nothing"), "stderr: {err}");

    let (_, err, code) = run(&["subject", "sav"], &store);
    assert_eq!(code, 2, "unknown leaf is usage");
    assert!(
        err.contains("argument <command>: invalid choice: 'sav'"),
        "stderr: {err}"
    );
}

/// Check serialized field order, which parsing into a sorted JSON map would hide.
fn assert_status_order(report: &str, checked: bool) {
    let mut rest = report;
    for key in [
        "kerykeion_version",
        "python_version",
        "implementation",
        "platform",
        "executable",
        "backend",
        "backend_version",
        "calc_mode",
        "precision_tier",
        "network_policy",
        "ephemeris",
        "data_dir",
        "ready",
        "file_count",
        "body_count",
        "env",
        "KERYKEION_BACKEND",
        "KERYKEION_LEB_MODE",
        "KERYKEION_EPHE_PATH",
        "LIBEPHEMERIS_MODE",
        "LIBEPHEMERIS_DATA_DIR",
        "LIBEPHEMERIS_LEB",
        "LIBEPHEMERIS_PRECISION",
        "_cwd_env_present",
    ] {
        (_, rest) = rest
            .split_once(&format!("\"{key}\":"))
            .unwrap_or_else(|| panic!("missing or out-of-order status key {key}: {report}"));
    }
    if checked {
        let (_, checks) = rest
            .split_once("\"ok\": true,")
            .expect("check result after environment");
        let (_, checks) = checks
            .split_once("\"checks\": [")
            .expect("check list after result");
        let mut rows = checks.split("\"check\":").skip(1).peekable();
        assert!(rows.peek().is_some(), "empty check list");
        for row in rows {
            let (_, detail) = row.split_once("\"status\":").expect("status follows check");
            assert!(
                detail.contains("\"detail\":"),
                "detail follows status: {row}"
            );
        }
    } else {
        assert!(!report.contains("\"ok\":"));
        assert!(!report.contains("\"checks\":"));
    }
}

/// The optional envelope must not reorder the report or add unrequested checks.
#[test]
fn status_json_keeps_public_field_order_with_and_without_checks() {
    let store = fresh_store("status-order");
    for checked in [false, true] {
        let mut args = vec!["status", "-f", "json"];
        if checked {
            args.push("--check");
        }
        let (plain, err, code) = run(&args, &store);
        assert_eq!(code, 0, "status stderr: {err}");
        assert_status_order(&plain, checked);
        args.push("--envelope");
        let (wrapped, err, code) = run(&args, &store);
        assert_eq!(code, 0, "enveloped status stderr: {err}");
        let (_, data) = wrapped.split_once("\"data\": {").expect("status envelope");
        assert_status_order(data, checked);
        let envelope: serde_json::Value = serde_json::from_str(&wrapped).expect("valid envelope");
        let report: serde_json::Value = serde_json::from_str(&plain).expect("valid status");
        assert_eq!(envelope["data"], report);
    }
    std::fs::remove_dir_all(store).expect("remove isolated status profile home");
}

#[test]
fn status_reports_and_checks() {
    let store = fresh_store("status");
    let (out, err, code) = run(&["status", "-f", "json"], &store);
    assert_eq!(code, 0, "status stderr: {err}");
    assert!(
        out.contains("\"backend\": \"libephemeris\""),
        "status payload: {out}"
    );
    let state: serde_json::Value = serde_json::from_str(&out).expect("native status is JSON");
    assert_eq!(state["ephemeris"]["ready"], true);
    assert!(
        state["ephemeris"]["file_count"]
            .as_u64()
            .is_some_and(|count| count > 0),
        "native LEB file inventory: {out}"
    );

    let (out, err, code) = run(&["status", "-f", "text"], &store);
    assert_eq!(code, 0, "text status stderr: {err}");
    assert!(out.contains("Backend:"), "text status: {out}");

    let (out, err, code) = run(&["status", "--check"], &store);
    assert_eq!(code, 0, "checks stderr: {err}");
    assert!(out.contains("sample calculation"), "checks: {out}");
    assert!(out.contains("Sun in Cap"), "checks: {out}");

    let (_, err, code) = run(&["status", "-f", "xml"], &store);
    assert_eq!(code, 4, "status has no xml shape");
    assert!(err.contains("status renders text or json"), "stderr: {err}");
}
