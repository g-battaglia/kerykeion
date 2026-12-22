//! End-to-end smoke for `synastry`, `transit`,
//! `composite`, `return` and `progression` through the real binary.
//!
//! Two profiles are saved into a temporary `XDG_CONFIG_HOME` store (user
//! data is never touched); every command runs offline with text/json
//! shapes and the pinned exit-code roles (2 usage, 4 invalid input).

mod common;

use std::process::Command;

/// Run the built binary with `args` and `store` as the profile home.
fn run(args: &[&str], store: &std::path::Path) -> (String, String, i32) {
    let binary = common::binary();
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

/// A fresh profile home seeded with two offline birth recipes.
fn seeded_store(tag: &str) -> std::path::PathBuf {
    let home = std::env::temp_dir().join(format!(
        "kerykeion-chart-smoke-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock runs")
            .as_nanos()
    ));
    std::fs::create_dir_all(&home).expect("home is creatable");
    for (name, date, time, lat, lng, tz) in [
        ("ada", "1990-07-15", "10:30", "41.9", "12.5", "Europe/Rome"),
        (
            "bob",
            "1988-03-02",
            "08:15",
            "40.7",
            "-74.0",
            "America/New_York",
        ),
    ] {
        let (_, _, code) = run(
            &[
                "subject", "save", name, "--date", date, "--time", time, "--lat", lat, "--lng",
                lng, "--tz", tz,
            ],
            &home,
        );
        assert_eq!(code, 0, "seed profile {name}");
    }
    home
}

#[test]
fn native_subject_and_transit_diagnostics_reach_stderr_once_per_stage() {
    let store = seeded_store("diagnostics");
    let birth = [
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
        "--offline",
        "-f",
        "json",
    ];
    let mut heliocentric = birth.to_vec();
    heliocentric.extend(["--perspective", "Heliocentric"]);
    let (body, stderr, code) = run(&heliocentric, &store);
    assert_eq!(code, 0);
    assert!(serde_json::from_str::<serde_json::Value>(&body).is_ok());
    let lines: Vec<_> = stderr.lines().collect();
    assert_eq!(
        lines.len(),
        2,
        "two ordered selection stages, no duplicate global logger"
    );
    assert!(lines[0].starts_with("Excluding ['Sun']"));
    assert!(lines[1].starts_with("Excluding ['True_North_Lunar_Node']"));

    let mut polar = birth.to_vec();
    let latitude = polar.iter().position(|value| *value == "--lat").unwrap() + 1;
    polar[latitude] = "78.2232";
    let (_, stderr, code) = run(&polar, &store);
    assert_eq!(code, 0);
    let lines: Vec<_> = stderr.lines().collect();
    assert_eq!(
        lines.len(),
        2,
        "one constructor log and one public fallback warning"
    );
    assert!(lines[0].starts_with("House system 'P' is undefined"));
    assert!(lines[0].ends_with("independent of any house system."));
    assert!(lines[1].starts_with("kerykeion: warning: house fallback (substitute_system) → O: "));
    assert!(lines[1].ends_with(lines[0]));

    for extra in [
        None,
        Some("--events"),
        Some("--include-subjects"),
        Some("--calculate-dignities"),
    ] {
        let mut args = vec![
            "transits",
            "-s",
            "ada",
            "--from",
            "2026-01-01",
            "--to",
            "2026-01-03",
            "-f",
            "json",
        ];
        if let Some(extra) = extra {
            args.push(extra);
            if extra == "--calculate-dignities" {
                args.push("--include-subjects");
            }
        }
        let (body, stderr, code) = run(&args, &store);
        assert_eq!(code, 0, "diagnostic witness {extra:?}: {stderr}");
        assert!(serde_json::from_str::<serde_json::Value>(&body).is_ok());
        assert_eq!(
            stderr.lines().count(),
            1,
            "one undersampling warning per analysis"
        );
        assert!(stderr.starts_with("WARNING:root:Transit sampling step"));
    }
    std::fs::remove_dir_all(store).unwrap();
}

#[test]
fn synastry_pairs_two_stored_subjects() {
    let store = seeded_store("synastry");
    let (stdout, _, code) = run(
        &["synastry", "-s", "ada", "-S", "bob", "-f", "json"],
        &store,
    );
    assert_eq!(code, 0);
    let payload: serde_json::Value =
        serde_json::from_str(&stdout).expect("stdout is a clean JSON payload");
    assert_eq!(payload["chart_type"], "Synastry");
    assert!(
        payload["house_comparison"].is_object(),
        "synastry includes house comparisons"
    );
    assert!(
        payload["relationship_score"]["metadata"].is_object(),
        "default scoring is V2"
    );
    assert_eq!(payload["first_subject"]["name"], "ada");
    assert_eq!(payload["second_subject"]["name"], "bob");
}

#[test]
fn transit_charts_a_named_moment_by_default_at_the_birthplace() {
    let store = seeded_store("transit");
    let (stdout, _, code) = run(
        &[
            "transit",
            "-s",
            "ada",
            "--to-date",
            "2024-01-15",
            "--to-time",
            "12:00",
            "-f",
            "json",
        ],
        &store,
    );
    assert_eq!(code, 0);
    let payload: serde_json::Value =
        serde_json::from_str(&stdout).expect("stdout is a clean JSON payload");
    assert_eq!(payload["chart_type"], "Transit");
    assert!(
        payload["house_comparison"].is_object(),
        "transit includes house comparisons"
    );
    assert!(
        payload["relationship_score"].is_null(),
        "only synastry scores relationships"
    );
    assert_eq!(payload["second_subject"]["name"], "Transit");
    assert!(
        payload["second_subject"]["iso_formatted_local_datetime"]
            .as_str()
            .unwrap_or_default()
            .starts_with("2024-01-15T12:00")
    );
    // A relocated transit moves the moment coordinates.
    let (stdout, _, code) = run(
        &[
            "transit",
            "-s",
            "ada",
            "--to-date",
            "2024-01-15",
            "--to-time",
            "12:00",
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
    assert_eq!(code, 0);
    let payload: serde_json::Value =
        serde_json::from_str(&stdout).expect("relocated stdout parses");
    assert_eq!(payload["second_subject"]["tz_str"], "America/New_York");
}

#[test]
fn composite_reports_the_midpoint_pair() {
    let store = seeded_store("composite");
    let (stdout, _, code) = run(
        &["composite", "-s", "ada", "-S", "bob", "-f", "json"],
        &store,
    );
    assert_eq!(code, 0);
    let payload: serde_json::Value =
        serde_json::from_str(&stdout).expect("stdout is a clean JSON payload");
    assert_eq!(payload["chart_type"], "Composite");
    assert!(
        payload["subject"]["name"]
            .as_str()
            .unwrap_or_default()
            .contains("Composite"),
        "{}",
        payload["subject"]["name"]
    );
    let (stdout, _, code) = run(
        &["composite", "-s", "ada", "-S", "bob", "-f", "text"],
        &store,
    );
    assert_eq!(code, 0);
    assert!(
        stdout.contains("Composite Report") && stdout.contains("Composite Members"),
        "report renders the composite"
    );
}

#[test]
fn return_charts_the_next_solar_return() {
    let store = seeded_store("return");
    let (stdout, _, code) = run(
        &["return", "-s", "ada", "--year", "1991", "-f", "json"],
        &store,
    );
    assert_eq!(code, 0);
    let payload: serde_json::Value =
        serde_json::from_str(&stdout).expect("stdout is a clean JSON payload");
    assert_eq!(payload["chart_type"], "DualReturnChart");
    assert!(
        payload["house_comparison"].is_object(),
        "return includes house comparisons"
    );
    assert!(payload["relationship_score"].is_null());
    assert!(
        payload["second_subject"]["iso_formatted_local_datetime"]
            .as_str()
            .unwrap_or_default()
            .starts_with("1991-07")
    );
    let (_, stderr, code) = run(&["return", "-s", "ada"], &store);
    assert_eq!(code, 4);
    assert!(stderr.contains("return needs --year"));
}

#[test]
fn progression_charts_the_target_year_and_refuses_without_it() {
    let store = seeded_store("progression");
    let (stdout, _, code) = run(
        &[
            "progression",
            "-s",
            "ada",
            "--target-year",
            "2020",
            "-f",
            "json",
        ],
        &store,
    );
    assert_eq!(code, 0);
    let payload: serde_json::Value =
        serde_json::from_str(&stdout).expect("stdout is a clean JSON payload");
    assert_eq!(payload["chart_type"], "Progression");
    assert!(
        payload["house_comparison"].is_object(),
        "progression includes house comparisons"
    );
    assert!(payload["relationship_score"].is_null());
    let (_, stderr, code) = run(&["progression", "-s", "ada"], &store);
    assert_eq!(code, 4);
    assert!(stderr.contains("progression needs --target-year"));
    let (_, stderr, code) = run(
        &["synastry", "-s", "ada", "-S", "bob", "--lat", "1"],
        &store,
    );
    assert_eq!(code, 2);
    // `synastry` declares no inline place flags; the pinned argparse
    // dispatcher reports the complete unrecognized tail before dispatch.
    assert!(
        stderr.contains("unrecognized arguments: --lat 1"),
        "{stderr}"
    );
}
