//! Callable ephemeris, progression and transit acquisition.

use super::*;

#[test]
fn call_progression_targets_invoke_over_the_store() {
    // The secondary-progression pair binds `-s` to the pinned
    // `natal_subject` slot: `compute` renders the progressed subject
    // through the natal path, `compute_full` the pretty-JSON result
    // with the pinned xml/svg refusals and exit roles.
    let store = test_store();
    write_recipe(&store, "ada", &rome_recipe());
    let outcome = run_store(
        "call SecondaryProgressionFactory.compute -s ada --param target_year=2020 -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "compute: {}", outcome.stderr);
    let payload: serde_json::Value = serde_json::from_str(&outcome.stdout).expect("json payload");
    assert_eq!(
        payload.get("name").and_then(|name| name.as_str()),
        Some("Ada (Progressed 2020-01-01)"),
        "{}",
        outcome.stdout
    );
    assert!(
        payload.get("sun").is_some() && payload.get("julian_day").is_some(),
        "{}",
        outcome.stdout
    );
    // An explicit ISO moment travels too, with the caller's name.
    let outcome = run_store(
        "call SecondaryProgressionFactory.compute -s ada --param target_iso_utc_datetime=2021-06-01T00:00:00Z --param progressed_subject_name=Prog -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "iso compute: {}", outcome.stderr);
    let payload: serde_json::Value = serde_json::from_str(&outcome.stdout).expect("json payload");
    assert_eq!(
        payload.get("name").and_then(|name| name.as_str()),
        Some("Prog"),
        "{}",
        outcome.stdout
    );
    // The full result carries the natal name, the progressed subject
    // and the cross-aspects; narrowing the orb travels like the pin.
    let outcome = run_store(
        "call SecondaryProgressionFactory.compute_full -s ada --param target_year=2020 -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "compute_full: {}", outcome.stderr);
    let payload: serde_json::Value = serde_json::from_str(&outcome.stdout).expect("json payload");
    assert_eq!(
        payload.get("natal_name").and_then(|name| name.as_str()),
        Some("Ada"),
        "{}",
        outcome.stdout
    );
    assert!(
        payload.get("progressed_subject").is_some()
            && payload.get("progressed_to_natal_aspects").is_some(),
        "{}",
        outcome.stdout
    );
    let outcome = run_store(
        "call SecondaryProgressionFactory.compute_full -s ada --param target_year=2020 --param aspect_orb=0.5 --param compute_aspects=false -f text",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "full text: {}", outcome.stderr);
    assert!(
        outcome
            .stdout
            .contains("\"progressed_to_natal_aspects\": []"),
        "{}",
        outcome.stdout
    );
    // The full result embeds the same progressed subject `compute`
    // casts (one shared factory), and the year/ISO spellings of one
    // target moment agree.
    let full: serde_json::Value = serde_json::from_str(
        &run_store(
            "call SecondaryProgressionFactory.compute_full -s ada --param target_year=2020 -f json",
            &store,
        )
        .stdout,
    )
    .expect("full payload");
    let compute: serde_json::Value = serde_json::from_str(
        &run_store(
            "call SecondaryProgressionFactory.compute -s ada --param target_year=2020 -f json",
            &store,
        )
        .stdout,
    )
    .expect("compute payload");
    assert_eq!(
        full.get("progressed_subject"),
        Some(&compute),
        "shared progressed subject"
    );
    let iso: serde_json::Value = serde_json::from_str(
            &run_store(
                "call SecondaryProgressionFactory.compute -s ada --param target_iso_utc_datetime=2020-01-01T00:00:00Z -f json",
                &store,
            )
            .stdout,
        )
        .expect("iso payload");
    assert_eq!(
        iso.get("julian_day"),
        compute.get("julian_day"),
        "year/ISO spellings agree"
    );
    let outcome = run_store(
        "call SecondaryProgressionFactory.compute_full -s ada --param target_year=2020 -f xml",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "xml refusal");
    assert!(
        outcome
            .stderr
            .contains("Unsupported model type: SecondaryProgressionsResultModel"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call SecondaryProgressionFactory.compute_full -s ada --param target_year=2020 -f svg",
        &store,
    );
    assert_eq!(outcome.code, EXIT_KERYKEION, "svg refusal");
    assert!(
        outcome
            .stderr
            .contains("SVG output needs a chart-data model"),
        "{}",
        outcome.stderr
    );
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn call_progression_refusals_keep_exit_roles() {
    // A missing `-s` names the `natal_subject` slot, the both/neither
    // target texts pass through from the factory, and unknown params
    // plus bad coercions are invalid input (never silent defaults).
    let store = test_store();
    write_recipe(&store, "ada", &rome_recipe());
    let outcome = run_store(
        "call SecondaryProgressionFactory.compute --param target_year=2020 -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "missing -s");
    assert!(
        outcome.stderr.contains(
            "SecondaryProgressionFactory.compute() missing 1 required positional argument: 'natal_subject'"
        ),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call SecondaryProgressionFactory.compute_full -s ada --param target_year=2020 --param progressed_subject_name=Prog --param bogus=1",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "unknown param");
    assert!(
            outcome.stderr.contains(
                "(known: active_points, aspect_orb, aspects, compute_aspects, natal_subject, point_orb_adjustment_strategy, point_orb_adjustments, progressed_subject_name, target_iso_utc_datetime, target_year)"
            ),
            "{}",
            outcome.stderr
        );
    let outcome = run_store(
        "call SecondaryProgressionFactory.compute -s ada --param target_year=many",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "bad year");
    assert!(
        outcome.stderr.contains("invalid literal for int()"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call SecondaryProgressionFactory.compute -s ada --param target_iso_utc_datetime=2021-06-01T00:00:00Z --param target_year=2020",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "both targets");
    assert!(
        outcome
            .stderr
            .contains("Pass exactly one of `target_iso_utc_datetime` or `target_year`."),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call SecondaryProgressionFactory.compute_full -s ada",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "neither target");
    assert!(
        outcome
            .stderr
            .contains("Pass one of `target_iso_utc_datetime` or `target_year`."),
        "{}",
        outcome.stderr
    );
    // Actual signature groups bind before body options and output format.
    for (target, parameters, missing) in [
        (
            "SecondaryProgressionFactory.compute",
            " --param target_year=2020",
            "1 required positional argument: 'natal_subject'",
        ),
        (
            "SecondaryProgressionFactory.compute_full",
            " --param target_year=2020",
            "1 required positional argument: 'natal_subject'",
        ),
    ] {
        let outcome = run_store(
            &format!("--traceback call {target}{parameters} -f wat"),
            &store,
        );
        assert_eq!(outcome.code, EXIT_INVALID_INPUT, "{target}{parameters}");
        assert!(outcome.stdout.is_empty(), "{target}{parameters}");
        assert_eq!(
            outcome.stderr,
            format!("TypeError: {target}() missing {missing}\n"),
            "{target}{parameters}"
        );
    }
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn call_ephemeris_targets_invoke_over_the_shared_backend() {
    // The ephemeris-data pair builds its series factory from the init
    // datetimes: `get_ephemeris_data` renders the lightweight samples
    // exactly like `series ephemeris`, while the subjects variant
    // renders one `# AstrologicalSubjectModel` report block per sample
    // (the pin renders each subject through `ReportGenerator`); both
    // name the pinned `list` xml refusal and the chart-model svg
    // refusal with their exit roles.
    let store = test_store();
    let outcome = run_store(
        "call EphemerisDataFactory.get_ephemeris_data --param start_datetime=2024-01-01 --param end_datetime=2024-01-03 -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "samples: {}", outcome.stderr);
    let payload: serde_json::Value = serde_json::from_str(&outcome.stdout).expect("json payload");
    let items = payload.as_array().expect("sample list");
    assert_eq!(items.len(), 3, "{}", outcome.stdout);
    assert_eq!(
        items[0].get("date").and_then(|date| date.as_str()),
        Some("2024-01-01T00:00:00+00:00"),
        "{}",
        outcome.stdout
    );
    assert!(
        items[0].get("planets").is_some()
            && items[0].get("houses").is_some()
            && items[0].get("ephemeris_warnings").is_some()
            && items[0].get("polar_house_fallbacks").is_some()
            && items[0].get("fixed_stars").is_none(),
        "{}",
        outcome.stdout
    );
    // With matched bounds the call is the series command byte-for-byte.
    let outcome = run_store(
        "ephemeris --from 2024-01-01 --to 2024-01-03 -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "series: {}", outcome.stderr);
    let outcome = run_store(
        "call EphemerisDataFactory.get_ephemeris_data --param start_datetime=2024-01-01 --param end_datetime=2024-01-03 --param as_model=true -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "model call: {}", outcome.stderr);
    assert_eq!(
        outcome.stdout,
        run_store(
            "ephemeris --from 2024-01-01 --to 2024-01-03 -f json",
            &store
        )
        .stdout,
        "call matches series"
    );
    // Without `as_model` the text is the whole-list JSON dump (the
    // pin's `render_text` dict branch); with it, one headed block per
    // sample (the model branch).
    let outcome = run_store(
        "call EphemerisDataFactory.get_ephemeris_data --param start_datetime=2024-01-01 --param end_datetime=2024-01-02 -f text",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "dict text: {}", outcome.stderr);
    assert!(
        !outcome.stdout.contains("# EphemerisDictModel"),
        "{}",
        outcome.stdout
    );
    let outcome = run_store(
        "call EphemerisDataFactory.get_ephemeris_data --param start_datetime=2024-01-01 --param end_datetime=2024-01-02 --param as_model=true -f text",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "model text: {}", outcome.stderr);
    assert_eq!(
        outcome.stdout.matches("# EphemerisDictModel").count(),
        2,
        "{}",
        outcome.stdout
    );
    // An hourly step and a narrowed point set travel; the JSON shape
    // stays the same lightweight payload.
    let outcome = run_store(
        "call EphemerisDataFactory.get_ephemeris_data --param start_datetime=2024-01-01T00:00 --param end_datetime=2024-01-01T06:00 --param step_type=hours --param step=6 --param active_points=Sun,Moon -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "hourly: {}", outcome.stderr);
    let payload: serde_json::Value = serde_json::from_str(&outcome.stdout).expect("json payload");
    assert_eq!(
        payload.as_array().map(Vec::len),
        Some(2),
        "{}",
        outcome.stdout
    );
    // The subjects variant carries full subjects (one report block per
    // sample in text) over the same grid.
    let outcome = run_store(
        "call EphemerisDataFactory.get_ephemeris_data_as_astrological_subjects --param start_datetime=2024-01-01 --param end_datetime=2024-01-02 -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "subjects: {}", outcome.stderr);
    let payload: serde_json::Value = serde_json::from_str(&outcome.stdout).expect("json payload");
    assert_eq!(
        payload.as_array().map(Vec::len),
        Some(2),
        "{}",
        outcome.stdout
    );
    assert!(
        payload[0].get("sun").is_some() && payload[0].get("first_house").is_some(),
        "{}",
        outcome.stdout
    );
    let outcome = run_store(
        "call EphemerisDataFactory.get_ephemeris_data_as_astrological_subjects --param start_datetime=2024-01-01 --param end_datetime=2024-01-02 -f text",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "subjects text: {}", outcome.stderr);
    assert_eq!(
        outcome.stdout.matches("# AstrologicalSubjectModel").count(),
        2,
        "{}",
        outcome.stdout
    );
    let outcome = run_store(
        "call EphemerisDataFactory.get_ephemeris_data --param start_datetime=2024-01-01 --param end_datetime=2024-01-02 -f xml",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "xml refusal");
    assert!(
        outcome.stderr.contains("Unsupported model type: list."),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call EphemerisDataFactory.get_ephemeris_data_as_astrological_subjects --param start_datetime=2024-01-01 --param end_datetime=2024-01-02 -f svg",
        &store,
    );
    assert_eq!(outcome.code, EXIT_KERYKEION, "svg refusal");
    assert!(
        outcome
            .stderr
            .contains("SVG output needs a chart-data model"),
        "{}",
        outcome.stderr
    );
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn call_ephemeris_iterator_keeps_the_output_format_refusals() {
    let store = test_store();
    let command = "call EphemerisDataFactory.iter_ephemeris_data --param start_datetime=2024-01-01 --param end_datetime=2024-01-02";
    for (format, code, message) in [
        (
            "json",
            EXIT_INVALID_INPUT,
            "The CLI cannot serialize an ephemeris sample iterator.",
        ),
        (
            "text",
            EXIT_INVALID_INPUT,
            "The CLI cannot serialize an ephemeris sample iterator.",
        ),
        (
            "xml",
            EXIT_INVALID_INPUT,
            "Unsupported model type: generator.",
        ),
        ("svg", EXIT_KERYKEION, "SVG output needs a chart-data model"),
    ] {
        let outcome = run_store(&format!("{command} -f {format}"), &store);
        assert_eq!(outcome.code, code, "{format}: {}", outcome.stderr);
        assert!(outcome.stdout.is_empty(), "{format}");
        assert!(
            outcome.stderr.contains(message),
            "{format}: {}",
            outcome.stderr
        );
    }
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn call_ephemeris_refusals_keep_exit_roles() {
    // Missing datetimes keep the pin's missing-argument `TypeError`
    // texts, a bad step the factory text, an overdrawn range exit 8
    // with the sampling remedy, and a `-s` names the subject-free
    // refusal (never silent defaults).
    let store = test_store();
    let outcome = run_store(
        "call EphemerisDataFactory.get_ephemeris_data -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "both missing");
    assert!(outcome.stdout.is_empty());
    assert_eq!(
        outcome.stderr,
        "kerykeion: error: EphemerisDataFactory.__init__() missing 2 required positional arguments: 'start_datetime' and 'end_datetime'\n"
    );
    let outcome = run_store(
        "call EphemerisDataFactory.get_ephemeris_data --param end_datetime=2024-01-02 -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "start missing");
    assert!(outcome.stdout.is_empty());
    assert_eq!(
        outcome.stderr,
        "kerykeion: error: EphemerisDataFactory.__init__() missing 1 required positional argument: 'start_datetime'\n"
    );
    // The instance routes must retain constructor TypeError identity when
    // traceback presentation is requested, before an invalid output format.
    for method in [
        "get_ephemeris_data",
        "get_ephemeris_data_as_astrological_subjects",
        "iter_ephemeris_data",
    ] {
        for (parameters, missing) in [
            (
                "",
                "2 required positional arguments: 'start_datetime' and 'end_datetime'",
            ),
            (
                " --param end_datetime=2024-01-02",
                "1 required positional argument: 'start_datetime'",
            ),
            (
                " --param start_datetime=2024-01-01",
                "1 required positional argument: 'end_datetime'",
            ),
        ] {
            let outcome = run_store(
                &format!("--traceback call EphemerisDataFactory.{method}{parameters} -f wat"),
                &store,
            );
            assert_eq!(outcome.code, EXIT_INVALID_INPUT, "{method}{parameters}");
            assert!(outcome.stdout.is_empty(), "{method}{parameters}");
            assert_eq!(
                outcome.stderr,
                format!("TypeError: EphemerisDataFactory.__init__() missing {missing}\n"),
                "{method}{parameters}"
            );
        }
    }
    let outcome = run_store(
        "call EphemerisDataFactory.get_ephemeris_data --param start_datetime=2024-01-01 --param end_datetime=2024-01-02 --param bogus=1",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "unknown param");
    assert!(
            outcome.stderr.contains("(known: active_fixed_stars, active_points, altitude, as_model, calculate_dignities, custom_ayanamsa_ayan_t0, custom_ayanamsa_t0, end_datetime, houses_system_identifier, is_dst, lat, lng, max_days, max_hours, max_minutes, perspective_type, sidereal_mode, start_datetime, step, step_type, tz_str, zodiac_type)"),
            "{}",
            outcome.stderr
        );
    let outcome = run_store(
        "call EphemerisDataFactory.get_ephemeris_data --param start_datetime=2024-01-01 --param end_datetime=2024-01-02 --param step=0",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "bad step");
    assert!(
        outcome
            .stderr
            .contains("step must be a positive integer, got 0."),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call EphemerisDataFactory.get_ephemeris_data --param start_datetime=someday --param end_datetime=2024-01-02",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "bad datetime");
    assert!(
        outcome
            .stderr
            .contains("Invalid isoformat string: 'someday'"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call EphemerisDataFactory.get_ephemeris_data --param start_datetime=2020-01-01 --param end_datetime=2025-01-01",
        &store,
    );
    assert_eq!(outcome.code, EXIT_SAMPLING_LIMIT, "ceiling");
    assert!(
        outcome
            .stderr
            .contains("the series would hold 1,828 days of ephemeris data; the ceiling is 730."),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call EphemerisDataFactory.get_ephemeris_data -s ada --param start_datetime=2024-01-01 --param end_datetime=2024-01-02",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "no -s");
    assert!(
        outcome
            .stderr
            .contains("has no subject parameter; -s is not used here."),
        "{}",
        outcome.stderr
    );
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn call_transits_pair_invokes_over_the_shared_backend() {
    // The transits-range instance pair builds its factory from the `-s`
    // natal chart plus the `--param ephemeris_data_points`
    // inline subject-document array (the pin's `TypeAdapter` list shape),
    // with only the given init filters
    // travelling. `get_transit_moments` renders the pretty JSON text,
    // the pinned `to_context` xml and the chart-model svg refusal;
    // `get_transit_events` the events payload with the pinned model
    // xml refusal.
    let store = test_store();
    write_recipe(&store, "ada", &rome_recipe());
    let outcome = run_store(
        "call EphemerisDataFactory.get_ephemeris_data_as_astrological_subjects --param start_datetime=2024-01-01 --param end_datetime=2024-01-03 -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "series: {}", outcome.stderr);
    let subjects: serde_json::Value =
        serde_json::from_str(&outcome.stdout).expect("subjects payload");
    let items = subjects.as_array().expect("subject list");
    assert_eq!(items.len(), 3, "{}", outcome.stdout);
    let mut paths = Vec::with_capacity(items.len());
    for (index, subject) in items.iter().enumerate() {
        let path = store.join(format!("transit-point-{index}.json"));
        std::fs::write(
            &path,
            serde_json::to_string(subject).expect("subject serializes"),
        )
        .expect("point is writable");
        paths.push(path.to_string_lossy().into_owned());
    }
    // Keep the old path-array input as a rejection control. TypeAdapter admits
    // objects inside a model sequence; only a standalone model uses a file.
    let path_series = serde_json::to_string(&paths).expect("paths serialize");
    let path_outcome = run_store(
        &format!(
            "call TransitsTimeRangeFactory.get_transit_moments -s ada --param ephemeris_data_points={path_series} -f json"
        ),
        &store,
    );
    assert_eq!(path_outcome.code, EXIT_INVALID_INPUT);
    assert!(path_outcome.stdout.is_empty());
    assert!(path_outcome.stderr.starts_with("kerykeion: error:"));
    assert!(path_outcome.stderr.contains("object"));
    // This test's command helper splits argv on whitespace. JSON escaping
    // preserves the generated model values while keeping this one argument.
    let series = serde_json::to_string(items)
        .expect("subjects serialize")
        .replace(' ', "\\u0020");
    let base = format!(
        "call TransitsTimeRangeFactory.get_transit_moments -s ada --param ephemeris_data_points={series}"
    );
    let outcome = run_store(&format!("{base} -f json"), &store);
    assert_eq!(outcome.code, EXIT_OK, "moments: {}", outcome.stderr);
    let payload: serde_json::Value = serde_json::from_str(&outcome.stdout).expect("json payload");
    assert_eq!(
        payload
            .get("transits")
            .and_then(|transits| transits.as_array())
            .map(Vec::len),
        Some(3),
        "{}",
        outcome.stdout
    );
    assert_eq!(
        payload
            .get("dates")
            .and_then(|dates| dates.as_array())
            .map(Vec::len),
        Some(3),
        "{}",
        outcome.stdout
    );
    let outcome = run_store(&format!("{base} -f text"), &store);
    assert_eq!(outcome.code, EXIT_OK, "text: {}", outcome.stderr);
    assert!(
        outcome.stdout.contains("\"transits\""),
        "{}",
        outcome.stdout
    );
    let outcome = run_store(&format!("{base} -f xml"), &store);
    assert_eq!(outcome.code, EXIT_OK, "xml: {}", outcome.stderr);
    assert!(
        outcome.stdout.contains("transit_analysis"),
        "{}",
        outcome.stdout
    );
    let outcome = run_store(&format!("{base} -f svg"), &store);
    assert_eq!(outcome.code, EXIT_KERYKEION, "svg refusal");
    assert!(
        outcome
            .stderr
            .contains("SVG output needs a chart-data model"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(&format!("{base} --envelope -f json"), &store);
    assert_eq!(outcome.code, EXIT_OK, "envelope: {}", outcome.stderr);
    assert!(outcome.stdout.contains("\"data\""), "{}", outcome.stdout);
    // The init filters travel: a narrowed point set stays valid and an
    // explicit empty aspect table stays empty.
    let outcome = run_store(
        &format!("{base} --param active_points=Sun,Moon --param active_aspects=[] -f json"),
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "filters: {}", outcome.stderr);
    assert!(
        outcome.stdout.contains("\"transits\""),
        "{}",
        outcome.stdout
    );
    // A custom aspect table travels too.
    let outcome = run_store(
        &format!("{base} --param active_aspects=[{{\"name\":\"conjunction\",\"orb\":5}}] -f json"),
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "aspects: {}", outcome.stderr);
    assert!(
        outcome.stdout.contains("\"transits\""),
        "{}",
        outcome.stdout
    );
    // The events method runs on the same factory: JSON carries the
    // per-pass events, xml names the pinned model refusal.
    let events = format!(
        "call TransitsTimeRangeFactory.get_transit_events -s ada --param ephemeris_data_points={series}"
    );
    let outcome = run_store(&format!("{events} -f json"), &store);
    assert_eq!(outcome.code, EXIT_OK, "events: {}", outcome.stderr);
    assert!(outcome.stdout.contains("\"events\""), "{}", outcome.stdout);
    let outcome = run_store(&format!("{events} -f xml"), &store);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "events xml");
    assert!(
        outcome.stderr.contains("TransitEventsTimeRangeModel"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        &format!(
            "{events} --param refine_exact_moments=true --param refinement_iterations=3 -f json"
        ),
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "refined: {}", outcome.stderr);
    assert!(outcome.stdout.contains("\"events\""), "{}", outcome.stdout);
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn call_transits_refusals_keep_exit_roles() {
    // Constructor binding groups the required natal chart and series. Supplied
    // series documents validate before a missing natal chart, while `-S` keeps
    // the single-slot refusal. A model document may occupy `natal_chart`.
    let store = test_store();
    write_recipe(&store, "ada", &rome_recipe());
    let outcome = run_store(
        "call EphemerisDataFactory.get_ephemeris_data_as_astrological_subjects --param start_datetime=2024-01-01 --param end_datetime=2024-01-02 -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "series: {}", outcome.stderr);
    let subjects: serde_json::Value =
        serde_json::from_str(&outcome.stdout).expect("subjects payload");
    let items = subjects.as_array().expect("subject list");
    let point = store.join("transit-point-0.json");
    std::fs::write(
        &point,
        serde_json::to_string(&items[0]).expect("subject serializes"),
    )
    .expect("point is writable");
    let series = serde_json::to_string(&items[..1])
        .expect("subject serializes")
        .replace(' ', "\\u0020");
    let outcome = run_store(
        "call TransitsTimeRangeFactory.get_transit_moments -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "missing -s");
    assert!(
        outcome
            .stderr
            .contains("TransitsTimeRangeFactory.__init__() missing 2 required positional arguments: 'natal_chart' and 'ephemeris_data_points'"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call TransitsTimeRangeFactory.get_transit_moments -s ada -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "missing series");
    assert!(
        outcome
            .stderr
            .contains("TransitsTimeRangeFactory.__init__() missing 1 required positional argument: 'ephemeris_data_points'"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call TransitsTimeRangeFactory.get_transit_moments -s ada --param ephemeris_data_points=[{\"name\":\"bogus\"}] -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "bad document");
    // The shared model owner now refuses this during parameter coercion,
    // before the callee can wrap it as a subject-list construction error.
    assert!(outcome.stderr.starts_with("kerykeion: error:"));
    assert!(outcome.stderr.contains("is_diurnal"));
    let outcome = run_store(
        &format!(
            "call TransitsTimeRangeFactory.get_transit_moments -s ada -S ada --param ephemeris_data_points={series} -f json"
        ),
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "no -S");
    assert!(
        outcome.stderr.contains("-S is not used here"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        &format!(
            "call TransitsTimeRangeFactory.get_transit_moments --param natal_chart={} --param ephemeris_data_points={series} -f json",
            point.to_string_lossy()
        ),
        &store,
    );
    assert_eq!(
        outcome.code, EXIT_OK,
        "subject document slot: {}",
        outcome.stderr
    );
    assert!(
        outcome.stdout.contains("\"transits\""),
        "{}",
        outcome.stdout
    );
    let outcome = run_store(
        &format!(
            "call TransitsTimeRangeFactory.get_transit_events -s ada --param ephemeris_data_points={series} --param bogus=1 -f json"
        ),
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "unknown param");
    assert!(outcome.stderr.contains("(known:"), "{}", outcome.stderr);
    for method in ["get_transit_moments", "get_transit_events"] {
        let target = format!("TransitsTimeRangeFactory.{method}");
        let missing = run_store(&format!("--traceback call {target} -f wat"), &store);
        assert_eq!(missing.code, EXIT_INVALID_INPUT);
        assert_eq!(
            missing.stderr,
            "TypeError: TransitsTimeRangeFactory.__init__() missing 2 required positional arguments: 'natal_chart' and 'ephemeris_data_points'\n"
        );
        assert!(missing.stdout.is_empty());
        let profile = run_store(
            &format!("call {target} -s missing-transit-profile -f wat"),
            &store,
        );
        assert!(profile.stderr.contains("missing-transit-profile"));
        assert!(!profile.stderr.contains("required positional"));
        assert!(profile.stdout.is_empty());
    }
    let document = run_store(
        "call TransitsTimeRangeFactory.get_transit_events --param ephemeris_data_points=[{}] -f wat",
        &store,
    );
    assert_eq!(document.code, EXIT_INVALID_INPUT);
    assert!(
        document.stderr.contains("is_diurnal"),
        "{}",
        document.stderr
    );
    assert!(!document.stderr.contains("required positional"));
    assert!(document.stdout.is_empty());
    let list_first = run_store(
        "call TransitsTimeRangeFactory.get_transit_events --param ephemeris_data_points=[{}] --param axis_orb_limit=not-a-float -f wat",
        &store,
    );
    assert_eq!(list_first.code, EXIT_INVALID_INPUT);
    assert!(
        list_first.stderr.contains("is_diurnal"),
        "{}",
        list_first.stderr
    );
    assert!(
        !list_first
            .stderr
            .contains("could not convert string to float")
    );
    assert!(list_first.stdout.is_empty());
    let float_first = run_store(
        "call TransitsTimeRangeFactory.get_transit_events --param axis_orb_limit=not-a-float --param ephemeris_data_points=[{}] -f wat",
        &store,
    );
    assert_eq!(float_first.code, EXIT_INVALID_INPUT);
    assert!(
        float_first
            .stderr
            .contains("could not convert string to float"),
        "{}",
        float_first.stderr
    );
    assert!(!float_first.stderr.contains("invalid input at 0.name"));
    assert!(float_first.stdout.is_empty());
    let empty = run_store(
        "--traceback call TransitsTimeRangeFactory.get_transit_events --param ephemeris_data_points=[] -f wat",
        &store,
    );
    assert_eq!(empty.code, EXIT_INVALID_INPUT);
    assert_eq!(
        empty.stderr,
        "TypeError: TransitsTimeRangeFactory.__init__() missing 1 required positional argument: 'natal_chart'\n"
    );
    assert!(empty.stdout.is_empty());
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn call_ephemeris_text_uses_selected_catalog_metadata() {
    let store = test_store();
    let base = "call EphemerisDataFactory.get_ephemeris_data_as_astrological_subjects --param start_datetime=2024-01-01 --param end_datetime=2024-01-02 --param active_fixed_stars=Spica";
    let outcome = run_store(&format!("{base} -f text"), &store);
    assert_eq!(outcome.code, EXIT_OK, "{}", outcome.stderr);
    assert_eq!(
        outcome.stdout.matches("# AstrologicalSubjectModel").count(),
        2
    );
    assert_eq!(
        outcome.stdout.matches("Constellation").count(),
        2,
        "missing per-subject metadata"
    );
    assert_eq!(outcome.stdout.matches("Virgo").count(), 2);
    let outcome = run_store(&format!("{base} -f json"), &store);
    assert_eq!(outcome.code, EXIT_OK, "{}", outcome.stderr);
    let payload: serde_json::Value = serde_json::from_str(&outcome.stdout).expect("series");
    assert_eq!(payload.as_array().expect("subjects").len(), 2);
    for subject in payload.as_array().unwrap() {
        assert_eq!(
            subject["fixed_stars"]
                .as_array()
                .expect("stored stars")
                .len(),
            1
        );
        assert!(subject["fixed_stars"][0].get("constellation").is_none());
    }
    std::fs::remove_dir_all(store).expect("isolated store");
}
