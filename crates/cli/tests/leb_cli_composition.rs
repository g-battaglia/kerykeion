//! LibEphemeris CLI composition and unsupported requests.
//!
//! Separate processes so each probe owns its environment (`KERYKEION_BACKEND`
//! selection plus the `KERYKEION_LEB_FILE` data channel). The refusal probe
//! (missing LEB file) is green on any tree: exit 4 naming the unreadable
//! path without switching engines. The bind probe runs over the
//! owner-approved `~/.libephemeris/leb/` data (re-pinned 2026-10-04,
//! slice 585): exit 0 with a real LEB subject, the serving engine named
//! through the supported `--envelope` provenance channel (subject models
//! omit the engine field, as in the pinned output).

use std::process::Command;

/// Run the built binary with `args` and extra environment, capturing both
/// streams and the exit code.
fn run_with_env(args: &[&str], envs: &[(&str, &str)]) -> (String, String, i32) {
    let binary = env!("CARGO_BIN_EXE_kerykeion");
    let output = Command::new(binary)
        .args(args)
        .env("KERYKEION_CLI_FORMAT", "json")
        .env_remove("KERYKEION_BACKEND")
        .envs(envs.iter().copied())
        .output()
        .expect("the kerykeion binary runs");
    (
        String::from_utf8(output.stdout).expect("stdout is UTF-8"),
        String::from_utf8(output.stderr).expect("stderr is UTF-8"),
        output.status.code().unwrap_or(-1),
    )
}

/// Offline natal flags shared by both probes (mid-July Sun in Cancer).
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
        "-f",
        "json",
    ]
}

#[test]
fn leb_request_with_missing_data_fails_explicitly_without_substitution() {
    for request in [None, Some(""), Some("   "), Some("leb")] {
        let mut environment = vec![(
            "KERYKEION_LEB_FILE",
            "/nonexistent-dir/missing_base_core.leb2",
        )];
        if let Some(request) = request {
            environment.push(("KERYKEION_BACKEND", request));
        }
        let (stdout, stderr, code) = run_with_env(&natal_flags(), &environment);
        // A missing configured file surfaces the adapter `IoError`, which the
        // command maps to exit 4 (like every unreadable
        // configured path); a present-but-wrong image fails later as a backend
        // failure (exit 6, see the bind probe below). Either way the request
        // fails explicitly — no Swiss engine substitutes a subject.
        assert_eq!(
            code, 4,
            "missing LEB file is an unreadable-path problem: stdout={stdout} stderr={stderr}"
        );
        assert!(
            stderr.contains("kerykeion: error:"),
            "the failure is reported, not silent: {stderr}"
        );
        assert!(
            !stdout.contains("\"sun\""),
            "no Swiss engine substituted a subject behind the failure: {stdout}"
        );
    }
}

#[test]
fn leb_request_serves_a_real_subject_over_configured_data() {
    // Engine identity travels in the envelope provenance (`kerykeion.backend`),
    // the same channel the default path pins in `formats_smoke`: bare subject
    // documents name no engine on any backend by pin parity, so
    // asserting the label there was a probe bug, not a serving gap.
    let mut args = natal_flags();
    args.extend(["--envelope"]);
    for request in [None, Some(""), Some("   "), Some("leb")] {
        let environment: Vec<_> = request
            .map(|request| ("KERYKEION_BACKEND", request))
            .into_iter()
            .collect();
        let (stdout, stderr, code) = run_with_env(&args, &environment);
        assert_eq!(code, 0, "configured LEB data serves end to end: {stderr}");
        let payload: serde_json::Value =
            serde_json::from_str(&stdout).expect("stdout is a clean JSON envelope");
        let backend = payload["kerykeion"]["backend"]
            .as_str()
            .expect("the envelope names the serving engine");
        assert!(
            backend.contains("(libephemeris)"),
            "the envelope names the LEB engine: {backend}"
        );
        let sun = payload["data"]["sun"]["abs_pos"]
            .as_f64()
            .expect("the Sun carries an absolute longitude");
        assert!(
            (110.0..115.0).contains(&sun),
            "mid-July Sun in Cancer through the LEB engine: {sun}"
        );
    }
}

/// An unsupported request cannot silently become the default native engine.

#[test]
fn uncompiled_swiss_requests_fail_without_a_subject() {
    for request in ["swiss", "moshier"] {
        let mut args = vec!["--backend", request];
        args.extend(natal_flags());
        let (stdout, stderr, code) = run_with_env(&args, &[]);
        assert_eq!(code, 6);
        assert!(stdout.is_empty(), "unavailable engines produce no subject");
        assert!(stderr.contains("native-swiss"));
        assert!(stderr.contains("Swiss support is not included in this build"));
    }
    for request in ["swisseph", "native", "swisseph-native"] {
        let (stdout, stderr, code) =
            run_with_env(&natal_flags(), &[("KERYKEION_BACKEND", request)]);
        assert_eq!(code, 6);
        assert!(stdout.is_empty(), "unavailable engines produce no subject");
        assert!(stderr.contains("native-swiss"));
    }
}
