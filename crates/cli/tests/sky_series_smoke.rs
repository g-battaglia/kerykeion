//! End-to-end smoke for all ten `sky`
//! subcommands and the two series commands through the real binary.
//!
//! Each leaf casts through the LibEphemeris backend (stored profiles via
//! `-s`, inline places otherwise) and emits text/json/xml/svg with the
//! envelope and exit roles; refusals name their pinned texts. The store is a
//! temporary directory wired via `XDG_CONFIG_HOME`, so user profiles are
//! never touched. Ranges stay a few days so the suite runs in seconds.

mod common;

use std::process::Command;

// The full native gate retains its existing valid Swiss data directory.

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

/// Non-report models use the same ordered ASCII JSON in both formats. List
/// items retain their type headers and are separated by exactly one blank line.
#[test]
fn text_fallback_preserves_model_bytes_and_list_boundaries() {
    let home = seed_store();
    let args = [
        "sky",
        "sun-times",
        "--lat",
        "51.5",
        "--lng",
        "0",
        "--tz",
        "Etc/UTC",
        "--from",
        "2020-01-03",
    ];
    let render = |args: &[&str], format| {
        let (body, err, code) = run(&[args, &["-f", format]].concat(), &home);
        assert_eq!(code, 0, "{err}");
        body
    };
    let json = render(&args, "json");
    assert!(json.starts_with("{\n  \"date\": "));
    assert_eq!(render(&args, "text"), json);

    let list = render(
        &[
            "technique",
            "midpoints",
            "-s",
            "ada",
            "--planets",
            "Sun,Moon,Venus",
        ],
        "text",
    );
    assert!(list.starts_with("# MidpointModel\n{\n  \"point_a\": "));
    assert_eq!(list.matches("}\n\n# MidpointModel\n").count(), 2);
    assert!(list.is_ascii());
    assert!(list.ends_with("}\n"));
    std::fs::remove_dir_all(home).unwrap();
}

/// A fresh profile home with `ada`/`bob` Rome birth recipes.
fn seed_store() -> std::path::PathBuf {
    let home = std::env::temp_dir().join(format!(
        "kerykeion-sky-smoke-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock runs")
            .as_nanos()
    ));
    let dir = home.join("kerykeion").join("subjects");
    std::fs::create_dir_all(&dir).expect("store is creatable");
    for (name, date) in [("ada", "1990-07-15"), ("bob", "1985-03-22")] {
        let body = serde_json::json!({
            "kerykeion_profile": 1,
            "name": name,
            "input": {
                "name": name,
                "date": date,
                "time": "10:30",
                "lat": 41.9,
                "lng": 12.5,
                "tz_str": "Europe/Rome",
            },
            "meta": {},
        });
        std::fs::write(
            dir.join(format!("{name}.json")),
            serde_json::to_string_pretty(&body).expect("recipe serializes"),
        )
        .expect("recipe is writable");
    }
    home
}

#[test]
fn sky_moment_commands_run_inline_and_on_profiles() {
    let store = seed_store();
    let (out, err, code) = run(
        &[
            "sky",
            "sun-times",
            "--lat",
            "41.9",
            "--lng",
            "12.5",
            "--tz",
            "Europe/Rome",
            "--from",
            "2024-06-01",
        ],
        &store,
    );
    assert_eq!(code, 0, "sun-times stderr: {err}");
    assert!(out.contains("\"sunrise\""), "sun-times payload: {out}");
    assert!(out.contains("\"sunset\""), "sun-times payload: {out}");
    assert_eq!(err, "", "no application warnings");

    let (out, err, code) = run(
        &[
            "sky",
            "hours",
            "--lat",
            "41.9",
            "--lng",
            "12.5",
            "--tz",
            "Europe/Rome",
            "--from",
            "2024-06-01T10:30",
        ],
        &store,
    );
    assert_eq!(code, 0, "hours stderr: {err}");
    assert!(out.contains("\"day_ruler\""), "hours payload: {out}");
    assert!(out.contains("\"current_ruler\""), "hours payload: {out}");

    // A fully inline place never reads the profile; a profile lends its place.
    let (out, err, code) = run(
        &["sky", "sun-times", "-s", "ada", "--from", "2024-06-01"],
        &store,
    );
    assert_eq!(code, 0, "profile place stderr: {err}");
    assert!(
        out.contains("\"timezone\": \"Europe/Rome\""),
        "profile place: {out}"
    );
}

#[test]
fn sky_voc_moment_and_range_run() {
    let store = seed_store();
    let (out, err, code) = run(
        &["sky", "voc", "--from", "2024-06-01", "--to", "2024-06-05"],
        &store,
    );
    assert_eq!(code, 0, "voc range stderr: {err}");
    assert!(out.contains("\"windows\""), "voc range payload: {out}");

    let (out, err, code) = run(
        &[
            "sky",
            "voc",
            "--from",
            "2024-06-01T10:30",
            "--tz",
            "Europe/Rome",
        ],
        &store,
    );
    assert_eq!(code, 0, "voc moment stderr: {err}");
    assert!(out.contains("\"moon_sign\""), "voc moment payload: {out}");
}

#[test]
fn sky_timezone_environment_disables_embedded_fallback() {
    let store = seed_store();
    let output = Command::new(common::binary())
        .args([
            "sky",
            "voc",
            "--from",
            "2026-01-01",
            "--to",
            "2026-01-02",
            "--tz",
            "Europe/Rome",
        ])
        .env("XDG_CONFIG_HOME", &store)
        .env("PYTHONTZPATH", "")
        .output()
        .expect("binary runs");
    assert_ne!(output.status.code(), Some(0));
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("voc: unknown timezone 'Europe/Rome'")
    );
    let relative = Command::new(common::binary())
        .args([
            "sky",
            "voc",
            "--from",
            "2026-01-01",
            "--to",
            "2026-01-02",
            "--tz",
            "Europe/Rome",
        ])
        .env("XDG_CONFIG_HOME", &store)
        .env("PYTHONTZPATH", "relative")
        .output()
        .expect("binary runs");
    let diagnostic = String::from_utf8(relative.stderr).unwrap();
    assert!(diagnostic.contains("Ignoring relative PYTHONTZPATH entry: relative"));
    assert!(diagnostic.contains("voc: unknown timezone 'Europe/Rome'"));
    std::fs::remove_dir_all(store).unwrap();
}

#[test]
fn sky_eclipses_global_and_local_run() {
    let store = seed_store();
    let (out, err, code) = run(
        &["sky", "eclipses", "--start-year", "2026", "--count", "1"],
        &store,
    );
    assert_eq!(code, 0, "global eclipses stderr: {err}");
    assert!(out.contains("\"solar_eclipses\""), "global payload: {out}");
    assert!(out.contains("\"lunar_eclipses\""), "global payload: {out}");

    let (out, err, code) = run(
        &[
            "sky",
            "eclipses",
            "-s",
            "ada",
            "--start-year",
            "2026",
            "--count",
            "1",
        ],
        &store,
    );
    assert_eq!(code, 0, "local eclipses stderr: {err}");
    assert!(out.contains("\"latitude\": 41.9"), "local payload: {out}");
}

#[test]
fn sky_range_searches_run() {
    let store = seed_store();
    let cases = [
        (
            vec![
                "sky",
                "lunations",
                "--from",
                "2024-01-01",
                "--to",
                "2024-02-01",
            ],
            "\"lunations\"",
        ),
        (
            vec![
                "sky",
                "ingresses",
                "--from",
                "2024-01-01",
                "--to",
                "2024-02-01",
                "--planets",
                "Sun",
            ],
            "\"ingresses\"",
        ),
        (
            vec![
                "sky",
                "stations",
                "--from",
                "2024-01-01",
                "--to",
                "2024-04-01",
                "--periods",
            ],
            "\"periods\"",
        ),
        (
            vec![
                "sky",
                "mundane",
                "--from",
                "2024-01-01",
                "--to",
                "2024-01-08",
            ],
            "\"aspects\"",
        ),
    ];
    for (args, key) in cases {
        let (out, err, code) = run(&args, &store);
        assert_eq!(code, 0, "{} stderr: {err}", args.join(" "));
        assert!(out.contains(key), "{} payload: {out}", args.join(" "));
    }
}

#[test]
fn sky_subject_commands_run_on_profiles() {
    let store = seed_store();
    let (out, err, code) = run(&["sky", "phenomena", "-s", "ada"], &store);
    assert_eq!(code, 0, "phenomena stderr: {err}");
    assert!(out.contains("\"phenomena\""), "phenomena payload: {out}");

    let (out, err, code) = run(
        &[
            "sky",
            "occultations",
            "-s",
            "ada",
            "--planet",
            "Venus",
            "--count",
            "1",
        ],
        &store,
    );
    assert_eq!(code, 0, "occultations stderr: {err}");
    assert!(
        out.contains("\"planet_name\": \"Venus\""),
        "occultations payload: {out}"
    );
}

#[test]
fn sky_exit_roles_match_the_pin() {
    let store = seed_store();
    // svg is always the chart-model refusal (exit 5).
    let (_, err, code) = run(
        &[
            "sky",
            "sun-times",
            "--lat",
            "41.9",
            "--lng",
            "12.5",
            "--tz",
            "Europe/Rome",
            "--from",
            "2024-06-01",
            "-f",
            "svg",
        ],
        &store,
    );
    assert_eq!(code, 5, "svg refusal: {err}");
    assert!(err.contains("SVG output needs a chart-data model"));
    // xml names the pinned to_context refusal (exit 4).
    let (_, err, code) = run(
        &[
            "sky",
            "lunations",
            "--from",
            "2024-01-01",
            "--to",
            "2024-02-01",
            "-f",
            "xml",
        ],
        &store,
    );
    assert_eq!(code, 4, "xml refusal: {err}");
    assert!(err.contains("Unsupported model type: LunationsCollectionModel"));
    // the envelope needs json (exit 4 otherwise).
    let (_, err, code) = run(
        &[
            "sky",
            "voc",
            "--from",
            "2024-06-01",
            "--to",
            "2024-06-05",
            "-f",
            "text",
            "--envelope",
        ],
        &store,
    );
    assert_eq!(code, 4, "envelope refusal: {err}");
    // text falls back to the JSON dump (exit 0).
    let (out, err, code) = run(
        &[
            "sky",
            "voc",
            "--from",
            "2024-06-01",
            "--to",
            "2024-06-05",
            "-f",
            "text",
        ],
        &store,
    );
    assert_eq!(code, 0, "text fallback: {err}");
    assert!(out.contains("\"windows\""), "text payload: {out}");
    // unknown flags are usage errors (exit 2).
    let (_, err, code) = run(&["sky", "lunations", "--bogus"], &store);
    assert_eq!(code, 2, "unknown flag: {err}");
}

#[test]
fn series_ephemeris_runs_with_ceiling_and_envelope() {
    let store = seed_store();
    let (out, err, code) = run(
        &["ephemeris", "--from", "2024-01-01", "--to", "2024-01-03"],
        &store,
    );
    assert_eq!(code, 0, "ephemeris stderr: {err}");
    assert!(
        out.contains("\"ephemeris_warnings\""),
        "samples payload: {out}"
    );
    assert!(
        out.contains("\"date\": \"2024-01-01T00:00:00+00:00\""),
        "grid label: {out}"
    );

    let (out, err, code) = run(
        &[
            "ephemeris",
            "--from",
            "2024-01-01",
            "--to",
            "2024-01-03",
            "--envelope",
        ],
        &store,
    );
    assert_eq!(code, 0, "envelope stderr: {err}");
    assert!(out.contains("\"warnings\""), "envelope: {out}");
    assert!(out.contains("\"data\""), "envelope: {out}");

    let (_, err, code) = run(
        &["ephemeris", "--from", "2024-01-01", "--to", "2030-01-01"],
        &store,
    );
    assert_eq!(code, 8, "ceiling: {err}");
    assert!(err.contains("the ceiling is 730"), "ceiling wording: {err}");
}

#[test]
fn series_transits_moments_events_and_xml_run() {
    let store = seed_store();
    let (out, err, code) = run(
        &[
            "transits",
            "-s",
            "ada",
            "--from",
            "2024-01-01",
            "--to",
            "2024-01-03",
        ],
        &store,
    );
    assert_eq!(code, 0, "moments stderr: {err}");
    assert!(out.contains("\"transits\""), "moments payload: {out}");

    let (out, err, code) = run(
        &[
            "transits",
            "-s",
            "ada",
            "--from",
            "2024-01-01",
            "--to",
            "2024-01-08",
            "--events",
        ],
        &store,
    );
    assert_eq!(code, 0, "events stderr: {err}");
    assert!(out.contains("\"events\""), "events payload: {out}");

    let (_, err, code) = run(
        &[
            "transits",
            "-s",
            "ada",
            "--from",
            "2024-01-01",
            "--to",
            "2024-01-08",
            "--events",
            "--refine",
        ],
        &store,
    );
    assert_eq!(code, 0, "refined events stderr: {err}");

    // TransitsTimeRangeModel is a supported to_context type: real XML.
    let (out, err, code) = run(
        &[
            "transits",
            "-s",
            "ada",
            "--from",
            "2024-01-01",
            "--to",
            "2024-01-02",
            "-f",
            "xml",
        ],
        &store,
    );
    assert_eq!(code, 0, "moments xml stderr: {err}");
    assert!(out.contains("<transit_analysis"), "moments xml: {out}");
}
