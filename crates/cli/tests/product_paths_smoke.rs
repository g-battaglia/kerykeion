//! Representative product paths exercised end to end.
//!
//! Each case runs the binary offline with LibEphemeris and checks
//! that product: exit 0, parseable payload, required keys, finite
//! numbers and sane shape. No reference vectors are compared here —
//! the backend comparison suites check numerical agreement. Value windows
//! are deliberately wide (whole-sign ranges).

mod common;

use std::process::Command;

/// Run the built binary with `args` inside the isolated profile `store`.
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

/// A fresh profile home seeded with the two canonical offline subjects.
fn seeded_store(tag: &str) -> std::path::PathBuf {
    let home = std::env::temp_dir().join(format!(
        "kerykeion-rel04a-{tag}-{}-{}",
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

/// Offline inline flags for the mid-July Rome natal (Sun in Cancer).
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
fn profile_readers_share_load_before_format_and_existing_services() {
    let store = seeded_store("reader-services");
    for command in ["show", "verify"] {
        let (stdout, stderr, code) = run(&["subject", command, "missing", "-f", "bad"], &store);
        assert_eq!(code, 4, "{command}: {stderr}");
        assert!(stdout.is_empty());
        assert!(stderr.contains("missing"), "{command}: {stderr}");
        assert!(!stderr.contains("unknown format"), "{command}: {stderr}");
        let (stdout, stderr, code) = run(&["subject", command, "ada", "-f", "json"], &store);
        assert_eq!(code, 0, "{command}: {stderr}");
        let value: serde_json::Value = serde_json::from_str(&stdout).unwrap();
        assert_eq!(value["name"], "ada");
        assert!(stdout.ends_with('\n'));
        let field = if command == "verify" { "ok" } else { "input" };
        assert!(value.get(field).is_some());
    }
    let (stdout, stderr, code) = run(&["subject", "list", "-f", "text"], &store);
    assert_eq!(code, 0, "{stderr}");
    assert_eq!(stdout, "ada\nbob\n");
    let (stdout, stderr, code) = run(&["subject", "path", "ada"], &store);
    assert_eq!(code, 0, "{stderr}");
    assert_eq!(
        stdout,
        format!("{}\n", store.join("kerykeion/subjects/ada.json").display())
    );
    let (_, stderr, code) = run(
        &[
            "subject",
            "save",
            "custom",
            "--name",
            "",
            "--set",
            "name=Inner",
        ],
        &store,
    );
    assert_eq!(code, 0, "{stderr}");
    let saved: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(store.join("kerykeion/subjects/custom.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(saved["name"], "custom");
    assert_eq!(saved["input"]["name"], "Inner");
    std::fs::remove_dir_all(store).unwrap();
}

#[test]
fn natal_json_carries_a_complete_subject() {
    let store = seeded_store("natal-json");
    let mut args = natal_flags();
    args.extend(["-f", "json"]);
    let (stdout, _, code) = run(&args, &store);
    assert_eq!(code, 0);
    let payload: serde_json::Value =
        serde_json::from_str(&stdout).expect("stdout is a clean JSON payload");
    assert_eq!(payload["name"], "Ada");
    assert!(
        payload["julian_day"].as_f64().is_some(),
        "finite julian_day"
    );
    assert_eq!(payload["houses_system_identifier"], "P");
    assert!(
        payload["ephemeris_warnings"].is_array(),
        "warnings channel present"
    );
    // Mid-July Sun in Cancer (~112° absolute): a real cast, not a stub.
    let sun = payload["sun"]["abs_pos"]
        .as_f64()
        .expect("the Sun carries an absolute longitude");
    assert!((110.0..115.0).contains(&sun), "Sun abs_pos = {sun}");
    assert!(payload["moon"]["abs_pos"].as_f64().is_some(), "Moon placed");
    assert!(
        payload["first_house"]["abs_pos"].as_f64().is_some(),
        "houses cast"
    );
}

#[test]
fn natal_svg_is_a_complete_document() {
    let store = seeded_store("natal-svg");
    let mut args = natal_flags();
    args.extend(["-f", "svg"]);
    let (stdout, _, code) = run(&args, &store);
    assert_eq!(code, 0);
    assert!(stdout.contains("<svg"), "SVG root opens");
    assert!(stdout.contains("</svg>"), "SVG root closes");
    assert!(stdout.len() > 10_000, "full wheel document, not a stub");
}

#[test]
fn natal_text_report_names_the_subject() {
    let store = seeded_store("natal-text");
    let mut args = natal_flags();
    args.extend(["-f", "text"]);
    let (stdout, _, code) = run(&args, &store);
    assert_eq!(code, 0);
    assert!(stdout.contains("Ada"), "report names the subject");
    assert!(stdout.contains("Birth Data"), "report carries its sections");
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
    assert_eq!(payload["first_subject"]["name"], "ada");
    assert_eq!(payload["second_subject"]["name"], "bob");
    assert!(payload["aspects"].is_array(), "dual aspects computed");
}

#[test]
fn synastry_svg_is_a_complete_document() {
    let store = seeded_store("synastry-svg");
    let (stdout, stderr, code) = run(&["synastry", "-s", "ada", "-S", "bob", "-f", "svg"], &store);
    assert_eq!(code, 0, "{stderr}");
    assert!(stdout.contains("<svg"), "SVG root opens");
    assert!(stdout.contains("</svg>"), "SVG root closes");
    assert!(stdout.len() > 10_000, "full dual wheel document");
}

#[test]
fn transit_charts_a_named_moment() {
    let store = seeded_store("transit");
    let (stdout, _, code) = run(
        &[
            "transit",
            "-s",
            "ada",
            "--to-date",
            "2024-01-01",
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
        payload["first_subject"]["sun"]["abs_pos"]
            .as_f64()
            .is_some()
    );
    assert!(
        payload["second_subject"]["sun"]["abs_pos"]
            .as_f64()
            .is_some()
    );
}

#[test]
fn solar_return_charts_the_requested_year() {
    let store = seeded_store("return");
    let (stdout, _, code) = run(
        &["return", "-s", "ada", "--year", "2024", "-f", "json"],
        &store,
    );
    assert_eq!(code, 0);
    let payload: serde_json::Value =
        serde_json::from_str(&stdout).expect("stdout is a clean JSON payload");
    let chart_type = payload["chart_type"].as_str().unwrap_or("");
    assert!(chart_type.contains("Return"), "chart_type = {chart_type}");
    assert!(
        payload["first_subject"]["sun"]["abs_pos"]
            .as_f64()
            .is_some()
    );
}

#[test]
fn progression_charts_the_target_year() {
    let store = seeded_store("progression");
    let (stdout, _, code) = run(
        &[
            "progression",
            "-s",
            "ada",
            "--target-year",
            "2024",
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
        payload["second_subject"]["sun"]["abs_pos"]
            .as_f64()
            .is_some()
    );
}

#[test]
fn profections_technique_returns_its_year_ladder() {
    let store = seeded_store("profections");
    let (stdout, _, code) = run(
        &["technique", "profections", "-s", "ada", "-f", "json"],
        &store,
    );
    assert_eq!(code, 0);
    let payload: serde_json::Value =
        serde_json::from_str(&stdout).expect("stdout is a clean JSON payload");
    assert!(
        payload["current"].is_object(),
        "current profection year present"
    );
    let years = payload["years"].as_array().expect("year ladder is a list");
    assert!(!years.is_empty(), "year ladder is populated");
}

#[test]
fn sky_ranges_select_all_existing_factory_branches() {
    let store = std::env::temp_dir().join(format!("kerykeion-sky-ranges-{}", std::process::id()));
    for (command, periods, key) in [
        ("lunations", false, "lunations"),
        ("ingresses", false, "ingresses"),
        ("ingresses", true, "periods"),
        ("stations", false, "stations"),
        ("stations", true, "periods"),
        ("mundane", false, "aspects"),
    ] {
        let mut args = vec![
            "sky",
            command,
            "--from",
            "2024-01-01",
            "--to",
            "2024-01-03",
            "-f",
            "json",
        ];
        if command != "lunations" {
            args.extend([
                "--planets",
                if command == "mundane" {
                    "Sun,Moon"
                } else {
                    "Mercury"
                },
            ]);
        }
        if periods {
            args.push("--periods");
        }
        let (stdout, stderr, code) = run(&args, &store);
        assert_eq!(code, 0, "{command} periods={periods}: {stderr}");
        let payload: serde_json::Value =
            serde_json::from_str(&stdout).expect("clean JSON collection");
        assert!(
            payload[key].is_array(),
            "{command} periods={periods}: {key}"
        );
        assert!(payload["start_jd"].as_f64().is_some());
    }
}

#[test]
fn sky_selections_use_actual_existing_factories() {
    let store = seeded_store("sky-selection");
    let cases: [(&[&str], &str); 6] = [
        (
            &["sky", "voc", "--from", "2024-01-01", "--to", "2024-01-02"],
            "windows",
        ),
        (
            &["sky", "voc", "--from", "2024-01-01T12:00:00", "--tz", "UTC"],
            "is_void_of_course",
        ),
        (
            &["sky", "eclipses", "--start-year", "2024", "--count", "1"],
            "solar_eclipses",
        ),
        (
            &[
                "sky",
                "eclipses",
                "--start-year",
                "2024",
                "--count",
                "1",
                "--lat",
                "41.9",
                "--lng",
                "12.5",
            ],
            "latitude",
        ),
        (
            &["sky", "phenomena", "-s", "ada", "--planets", "Venus"],
            "phenomena",
        ),
        (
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
            "",
        ),
    ];
    for (args, key) in cases {
        let (stdout, stderr, code) = run(args, &store);
        assert_eq!(code, 0, "{args:?}: {stderr}");
        let payload: serde_json::Value = serde_json::from_str(&stdout).expect("clean native JSON");
        if key.is_empty() {
            assert!(payload.is_array());
        } else {
            assert!(payload.get(key).is_some(), "{args:?}: {key}");
        }
        assert!(stdout.ends_with('\n'));
    }
}

/// False profile specs do not acquire a subject; explicit empty zones remain
/// present, and an entirely inline place bypasses even a non-existent profile.
#[test]
fn sky_place_helpers_preserve_empty_spec_and_inline_precedence() {
    let store = std::env::temp_dir().join(format!("kerykeion-sky-place-{}", std::process::id()));
    let cases: &[(&[&str], &str)] = &[
        (
            &["sky", "voc", "-s", "", "--from", "2026-01-01"],
            "voc at a moment needs --tz (or -s a profile with a timezone)",
        ),
        (
            &["sky", "sun-times", "-s", "", "--from", "2026-01-01"],
            "sun-times needs -s <profile> or --lat/--lng/--tz",
        ),
        (
            &[
                "sky",
                "sun-times",
                "-s",
                "missing",
                "--lat",
                "1",
                "--lng",
                "2",
                "--tz",
                "UTC",
            ],
            "sun-times needs --from (an ISO date or datetime)",
        ),
        (
            &["sky", "voc", "-s", "missing", "--tz", ""],
            "voc needs --from (an ISO date or datetime)",
        ),
    ];
    for (args, expected) in cases {
        // Keep this noncalculating error fixture independent of ambient data.
        let output = Command::new(common::binary())
            .args(*args)
            .env("XDG_CONFIG_HOME", &store)
            .env("KERYKEION_CLI_FORMAT", "json")
            .env("HOME", &store)
            .env_remove("KERYKEION_BACKEND")
            .env("KERYKEION_EPHE_PATH", "")
            .output()
            .expect("the kerykeion binary runs");
        let stdout = String::from_utf8(output.stdout).expect("stdout is UTF-8");
        let stderr = String::from_utf8(output.stderr).expect("stderr is UTF-8");
        let code = output.status.code().unwrap_or(-1);
        assert_eq!(code, 4, "{args:?}: {stderr}");
        assert!(stdout.is_empty());
        assert_eq!(
            stderr,
            format!("kerykeion: error: {expected}\n"),
            "{args:?}"
        );
    }
}

/// Actual standalone range/moment branches retain shared helper admission and
/// fold refusal before factory work; a valid moment still reaches the VOC engine.
#[test]
fn sky_query_and_clock_helpers_preserve_selected_stage_order() {
    let store = std::env::temp_dir().join(format!("kerykeion-sky-clock-{}", std::process::id()));
    for (args, expected) in [
        (
            vec!["sky", "lunations", "--zodiac", "bad"],
            "lunations needs --from and --to",
        ),
        (
            vec![
                "sky",
                "lunations",
                "--from",
                "2026-01-01",
                "--to",
                "2026-01-02",
                "--zodiac",
                "bad",
            ],
            "--zodiac must be Tropical or Sidereal",
        ),
        (
            vec![
                "sky",
                "voc",
                "--from",
                "2024-10-27T01:30Z",
                "--tz",
                "Europe/Rome",
            ],
            "falls on an ambiguous wall time",
        ),
    ] {
        let (stdout, stderr, code) = run(&args, &store);
        assert_eq!(code, 4, "{args:?}: {stderr}");
        assert!(stdout.is_empty());
        assert!(stderr.contains(expected), "{args:?}: {stderr}");
    }
    let (stdout, stderr, code) = run(
        &[
            "sky",
            "voc",
            "--from",
            "2024-10-27T00:30Z",
            "--tz",
            "Europe/Rome",
        ],
        &store,
    );
    assert_eq!(code, 0, "{stderr}");
    let payload: serde_json::Value = serde_json::from_str(&stdout).expect("native JSON");
    assert!(payload["is_void_of_course"].is_boolean());
}

#[test]
fn sky_eclipses_lists_dated_events() {
    let store = seeded_store("eclipses");
    let (stdout, _, code) = run(
        &[
            "sky",
            "eclipses",
            "--lat",
            "41.9",
            "--lng",
            "12.5",
            "--start-year",
            "2024",
            "--count",
            "2",
            "-f",
            "json",
        ],
        &store,
    );
    assert_eq!(code, 0);
    let payload: serde_json::Value =
        serde_json::from_str(&stdout).expect("stdout is a clean JSON payload");
    assert_eq!(payload["latitude"], 41.9);
    let lunar = payload["lunar_eclipses"]
        .as_array()
        .expect("lunar list present");
    assert!(!lunar.is_empty(), "at least one lunar eclipse found");
    let first = &lunar[0];
    assert!(
        first["datestamp"]
            .as_str()
            .unwrap_or("")
            .starts_with("2024"),
        "dated in range"
    );
    assert!(
        first["maximum_jd"].as_f64().is_some(),
        "finite maximum instant"
    );
    assert!(first["type"].as_str().is_some(), "eclipse shape named");
}

#[test]
fn ephemeris_series_samples_each_day() {
    let store = seeded_store("ephemeris");
    let (stdout, _, code) = run(
        &[
            "ephemeris",
            "--lat",
            "41.9",
            "--lng",
            "12.5",
            "--tz",
            "Europe/Rome",
            "--from",
            "2024-01-01",
            "--to",
            "2024-01-03",
            "--step",
            "1",
            "--step-type",
            "days",
            "-f",
            "json",
        ],
        &store,
    );
    assert_eq!(code, 0);
    let payload: serde_json::Value =
        serde_json::from_str(&stdout).expect("stdout is a clean JSON payload");
    let days = payload.as_array().expect("series is a day list");
    assert_eq!(days.len(), 3, "one sample per day");
    for day in days {
        let planets = day["planets"].as_array().expect("planet ring sampled");
        assert!(!planets.is_empty(), "planets placed each day");
        let sun = planets
            .iter()
            .find(|point| point["name"] == "Sun")
            .expect("Sun sampled");
        let abs_pos = sun["abs_pos"].as_f64().expect("finite Sun longitude");
        // Early-January Sun in Capricorn (~270-300°): a real sampling.
        assert!((270.0..300.0).contains(&abs_pos), "Sun abs_pos = {abs_pos}");
        let houses = day["houses"].as_array().expect("house ring sampled");
        assert!(!houses.is_empty(), "cusps cast each day");
    }
}

#[test]
fn transits_series_selects_moments_and_events() {
    let store = seeded_store("transits-series");
    for events in [false, true] {
        let mut args = vec![
            "transits",
            "-s",
            "ada",
            "--from",
            "2024-01-01",
            "--to",
            "2024-01-02",
            "--step-type",
            "days",
            "--step",
            "1",
            "-f",
            "json",
        ];
        if events {
            args.push("--events");
        }
        let (stdout, stderr, code) = run(&args, &store);
        assert_eq!(code, 0, "{stderr}");
        let payload: serde_json::Value = serde_json::from_str(&stdout).unwrap();
        assert!(payload[if events { "events" } else { "transits" }].is_array());
    }
}
