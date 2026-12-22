//! Callable planetary-return acquisition and presentation.

use super::*;

#[test]
fn call_returns_text_uses_selected_catalog_metadata() {
    let store = test_store();
    write_recipe(&store, "ada", &rome_recipe());
    let base = "call PlanetaryReturnFactory.next_return_from_year -s ada --param online=false --param lng=12.5 --param lat=41.9 --param tz_str=Europe/Rome --param year=2025 --param return_type=Solar --param active_fixed_stars=Spica";
    let outcome = run_store(&format!("{base} -f text"), &store);
    assert_eq!(outcome.code, EXIT_OK, "{}", outcome.stderr);
    assert!(
        outcome.stdout.contains("Constellation"),
        "missing return metadata column"
    );
    assert!(
        outcome.stdout.contains("Virgo"),
        "missing selected constellation"
    );
    let outcome = run_store(&format!("{base} -f json"), &store);
    assert_eq!(outcome.code, EXIT_OK, "{}", outcome.stderr);
    let payload: serde_json::Value = serde_json::from_str(&outcome.stdout).expect("return");
    assert_eq!(
        payload["fixed_stars"]
            .as_array()
            .expect("stored stars")
            .len(),
        1
    );
    assert!(payload["fixed_stars"][0].get("constellation").is_none());
    std::fs::remove_dir_all(store).expect("isolated store");
}

#[test]
fn call_returns_solar_lunar_pair_keep_exit_roles() {
    // `next_return_from_year` / `next_return_from_date` build the
    // return factory from the `-s` natal subject plus the offline
    // return location and only the given init enrichment, then emit
    // the return payload: the report text, the pretty JSON, the pinned
    // `to_context` xml (`PlanetReturnModel` is supported) and the
    // chart-model refusal for svg (exit 5).
    let store = test_store();
    write_recipe(&store, "ada", &rome_recipe());
    let base = "call PlanetaryReturnFactory.next_return_from_year -s ada --param online=false --param lng=12.5 --param lat=41.9 --param tz_str=Europe/Rome";
    let outcome = run_store(
        &format!("{base} --param year=2025 --param return_type=Solar -f json"),
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "solar json: {}", outcome.stderr);
    let payload: serde_json::Value = serde_json::from_str(&outcome.stdout).expect("json payload");
    assert_eq!(
        payload.get("return_type").and_then(|kind| kind.as_str()),
        Some("Solar"),
        "{}",
        outcome.stdout
    );
    assert!(
        payload.get("sun").is_some() && payload.get("first_house").is_some(),
        "{}",
        outcome.stdout
    );
    let outcome = run_store(
        &format!("{base} --param year=2025 --param return_type=Solar -f text"),
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "solar text: {}", outcome.stderr);
    assert!(
        outcome.stdout.contains("Ada Solar Return"),
        "{}",
        outcome.stdout
    );
    let outcome = run_store(
        &format!("{base} --param year=2025 --param return_type=Solar -f xml"),
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "solar xml: {}", outcome.stderr);
    assert!(outcome.stdout.contains("<chart"), "{}", outcome.stdout);
    let outcome = run_store(
        &format!("{base} --param year=2025 --param return_type=Solar -f svg"),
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
    let outcome = run_store(
        &format!("{base} --param year=2025 --param return_type=Solar -f json --envelope"),
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "envelope: {}", outcome.stderr);
    assert!(outcome.stdout.contains("\"data\""), "{}", outcome.stdout);
    // The date entry runs on the same factory: a lunar return after
    // mid-January 2025 plus the backward flag travel.
    let date = "call PlanetaryReturnFactory.next_return_from_date -s ada --param online=false --param lng=12.5 --param lat=41.9 --param tz_str=Europe/Rome";
    let outcome = run_store(
        &format!(
            "{date} --param year=2025 --param month=1 --param day=15 --param return_type=Lunar -f json"
        ),
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "lunar json: {}", outcome.stderr);
    let payload: serde_json::Value = serde_json::from_str(&outcome.stdout).expect("json payload");
    assert_eq!(
        payload.get("return_type").and_then(|kind| kind.as_str()),
        Some("Lunar"),
        "{}",
        outcome.stdout
    );
    let outcome = run_store(
        &format!(
            "{date} --param year=2025 --param month=1 --param day=15 --param return_type=Lunar --param backwards=true -f json"
        ),
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "backward: {}", outcome.stderr);
    assert!(
        outcome.stdout.contains("\"return_type\""),
        "{}",
        outcome.stdout
    );
    // The init enrichment travels: dignities stay valid input.
    let outcome = run_store(
        &format!(
            "{base} --param year=2025 --param return_type=Solar --param calculate_dignities=true -f json"
        ),
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "enrichment: {}", outcome.stderr);
    assert!(
        outcome.stdout.contains("\"return_type\""),
        "{}",
        outcome.stdout
    );
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn call_returns_heliocentric_pair_keep_exit_roles() {
    // `next_heliocentric_return_from_year` /
    // `next_heliocentric_return_from_date` build the same return
    // factory from the `-s` natal subject plus the offline return
    // location, then emit the return payload: the report text, the
    // pretty JSON, the pinned `to_context` xml (`PlanetReturnModel`
    // is supported) and the chart-model refusal for svg (exit 5).
    // Unlike the solar/lunar quartet these take `planet_name=`, never
    // `return_type=`.
    let store = test_store();
    write_recipe(&store, "ada", &rome_recipe());
    let base = "call PlanetaryReturnFactory.next_heliocentric_return_from_year -s ada --param online=false --param lng=12.5 --param lat=41.9 --param tz_str=Europe/Rome";
    let outcome = run_store(
        &format!("{base} --param planet_name=Mars --param year=2026 -f json"),
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "helio json: {}", outcome.stderr);
    let payload: serde_json::Value = serde_json::from_str(&outcome.stdout).expect("json payload");
    assert_eq!(
        payload.get("return_type").and_then(|kind| kind.as_str()),
        Some("Heliocentric"),
        "{}",
        outcome.stdout
    );
    assert!(
        payload.get("mars").is_some() && payload.get("first_house").is_some(),
        "{}",
        outcome.stdout
    );
    let outcome = run_store(
        &format!("{base} --param planet_name=Mars --param year=2026 -f text"),
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "helio text: {}", outcome.stderr);
    assert!(
        outcome.stdout.contains("Ada Heliocentric Return"),
        "{}",
        outcome.stdout
    );
    let outcome = run_store(
        &format!("{base} --param planet_name=Mars --param year=2026 -f xml"),
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "helio xml: {}", outcome.stderr);
    assert!(outcome.stdout.contains("<chart"), "{}", outcome.stdout);
    let outcome = run_store(
        &format!("{base} --param planet_name=Mars --param year=2026 -f svg"),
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
    let outcome = run_store(
        &format!("{base} --param planet_name=Mars --param year=2026 -f json --envelope"),
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "envelope: {}", outcome.stderr);
    assert!(outcome.stdout.contains("\"data\""), "{}", outcome.stdout);
    // The date entry runs on the same factory: a Mars return after
    // mid-June 2026 plus the backward flag travel.
    let date = "call PlanetaryReturnFactory.next_heliocentric_return_from_date -s ada --param online=false --param lng=12.5 --param lat=41.9 --param tz_str=Europe/Rome";
    let outcome = run_store(
        &format!(
            "{date} --param planet_name=Mars --param year=2026 --param month=6 --param day=15 -f json"
        ),
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "helio date json: {}", outcome.stderr);
    let payload: serde_json::Value = serde_json::from_str(&outcome.stdout).expect("json payload");
    assert_eq!(
        payload.get("return_type").and_then(|kind| kind.as_str()),
        Some("Heliocentric"),
        "{}",
        outcome.stdout
    );
    let outcome = run_store(
        &format!(
            "{date} --param planet_name=Mars --param year=2026 --param month=6 --param day=15 --param backwards=true -f json"
        ),
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "backward: {}", outcome.stderr);
    assert!(
        outcome.stdout.contains("\"return_type\""),
        "{}",
        outcome.stdout
    );
    // The Sun has no heliocentric return: the library refusal travels.
    let outcome = run_store(
        &format!("{base} --param planet_name=Sun --param year=2026 -f json"),
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "sun refusal");
    assert!(
        outcome
            .stderr
            .contains("Heliocentric returns are undefined for Sun"),
        "{}",
        outcome.stderr
    );
    // An unknown planet names the library text, like the pin.
    let outcome = run_store(
        &format!("{base} --param planet_name=Krypton --param year=2026 -f json"),
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "unknown planet");
    assert!(
        outcome
            .stderr
            .contains("Unknown planet for heliocentric return"),
        "{}",
        outcome.stderr
    );
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn call_returns_heliocentric_raw_iso_pair_keep_exit_roles() {
    // `next_heliocentric_return` (the raw `start_jd=` seed, taken as
    // given like the pin) and
    // `next_heliocentric_return_from_iso_formatted_time` run on the
    // same return factory as the year/date pair (`-s` natal subject
    // plus the offline return location and the given init
    // enrichment), with `planet_name=` instead of `return_type=`.
    // Emission is the return payload: the report text, the pretty
    // JSON, the pinned `to_context` xml (`PlanetReturnModel` is
    // supported) and the chart-model refusal for svg (exit 5).
    let store = test_store();
    write_recipe(&store, "ada", &rome_recipe());
    let base = "call PlanetaryReturnFactory.next_heliocentric_return -s ada --param online=false --param lng=12.5 --param lat=41.9 --param tz_str=Europe/Rome";
    let outcome = run_store(
        &format!("{base} --param planet_name=Mars --param start_jd=2461000.5 -f json"),
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "raw json: {}", outcome.stderr);
    let payload: serde_json::Value = serde_json::from_str(&outcome.stdout).expect("json payload");
    assert_eq!(
        payload.get("return_type").and_then(|kind| kind.as_str()),
        Some("Heliocentric"),
        "{}",
        outcome.stdout
    );
    assert!(
        payload.get("mars").is_some() && payload.get("first_house").is_some(),
        "{}",
        outcome.stdout
    );
    let outcome = run_store(
        &format!("{base} --param planet_name=Mars --param start_jd=2461000.5 -f text"),
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "raw text: {}", outcome.stderr);
    assert!(
        outcome.stdout.contains("Ada Heliocentric Return"),
        "{}",
        outcome.stdout
    );
    let outcome = run_store(
        &format!("{base} --param planet_name=Mars --param start_jd=2461000.5 -f xml"),
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "raw xml: {}", outcome.stderr);
    assert!(outcome.stdout.contains("<chart"), "{}", outcome.stdout);
    let outcome = run_store(
        &format!("{base} --param planet_name=Mars --param start_jd=2461000.5 -f svg"),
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
    let outcome = run_store(
        &format!("{base} --param planet_name=Mars --param start_jd=2461000.5 -f json --envelope"),
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "envelope: {}", outcome.stderr);
    assert!(outcome.stdout.contains("\"data\""), "{}", outcome.stdout);
    // The backward flag travels on the raw seed.
    let outcome = run_store(
        &format!(
            "{base} --param planet_name=Mars --param start_jd=2461000.5 --param backwards=true -f json"
        ),
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "backward: {}", outcome.stderr);
    assert!(
        outcome.stdout.contains("\"return_type\""),
        "{}",
        outcome.stdout
    );
    // The ISO entry parses its seed through the library, like the pin.
    let iso = "call PlanetaryReturnFactory.next_heliocentric_return_from_iso_formatted_time -s ada --param online=false --param lng=12.5 --param lat=41.9 --param tz_str=Europe/Rome";
    let outcome = run_store(
        &format!(
            "{iso} --param planet_name=Mars --param iso_formatted_time=2026-06-15T00:00:00Z -f json"
        ),
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "iso json: {}", outcome.stderr);
    let payload: serde_json::Value = serde_json::from_str(&outcome.stdout).expect("json payload");
    assert_eq!(
        payload.get("return_type").and_then(|kind| kind.as_str()),
        Some("Heliocentric"),
        "{}",
        outcome.stdout
    );
    let outcome = run_store(
        &format!(
            "{iso} --param planet_name=Mars --param iso_formatted_time=2026-06-15T00:00:00Z -f text"
        ),
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "iso text: {}", outcome.stderr);
    assert!(
        outcome.stdout.contains("Ada Heliocentric Return"),
        "{}",
        outcome.stdout
    );
    // A malformed ISO seed raises KerykeionException (exit 5). Missing
    // raw seeds/planet names and the Sun refusal retain invalid input (exit 4).
    let outcome = run_store(
        &format!("{iso} --param planet_name=Mars --param iso_formatted_time=not-a-date -f json"),
        &store,
    );
    assert_eq!(outcome.code, EXIT_KERYKEION, "bad iso: {}", outcome.stdout);
    assert!(!outcome.stderr.is_empty(), "bad iso names the failure");
    let outcome = run_store(&format!("{base} --param planet_name=Mars -f json"), &store);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "missing seed");
    assert!(
        outcome.stderr.contains("PlanetaryReturnFactory.next_heliocentric_return() missing 1 required positional argument: 'start_jd'"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        &format!("{base} --param start_jd=2461000.5 -f json"),
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "missing planet");
    assert!(outcome.stderr.contains("planet_name"), "{}", outcome.stderr);
    let outcome = run_store(
        &format!("{base} --param planet_name=Sun --param start_jd=2461000.5 -f json"),
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "sun refusal");
    assert!(
        outcome
            .stderr
            .contains("Heliocentric returns are undefined for Sun"),
        "{}",
        outcome.stderr
    );
    for (method, required) in [
        (
            "next_return_from_year",
            "2 required positional arguments: 'year' and 'return_type'",
        ),
        (
            "next_return_from_date",
            "2 required positional arguments: 'year' and 'month'",
        ),
        (
            "next_return_from_month_and_year",
            "3 required positional arguments: 'year', 'month', and 'return_type'",
        ),
        (
            "next_return_from_iso_formatted_time",
            "2 required positional arguments: 'iso_formatted_time' and 'return_type'",
        ),
        (
            "next_heliocentric_return_from_year",
            "2 required positional arguments: 'planet_name' and 'year'",
        ),
        (
            "next_heliocentric_return_from_date",
            "3 required positional arguments: 'planet_name', 'year', and 'month'",
        ),
        (
            "next_heliocentric_return",
            "2 required positional arguments: 'planet_name' and 'start_jd'",
        ),
        (
            "next_heliocentric_return_from_iso_formatted_time",
            "2 required positional arguments: 'planet_name' and 'iso_formatted_time'",
        ),
        (
            "next_lunar_node_crossing",
            "1 required positional argument: 'start_jd'",
        ),
        (
            "next_lunar_node_crossing_from_year",
            "1 required positional argument: 'year'",
        ),
        (
            "next_lunar_node_crossing_from_date",
            "2 required positional arguments: 'year' and 'month'",
        ),
        (
            "next_lunar_node_crossing_from_iso_formatted_time",
            "1 required positional argument: 'iso_formatted_time'",
        ),
    ] {
        let target = format!("PlanetaryReturnFactory.{method}");
        let constructor = run_store(&format!("--traceback call {target} -f wat"), &store);
        assert_eq!(constructor.code, EXIT_INVALID_INPUT);
        assert_eq!(
            constructor.stderr,
            "TypeError: PlanetaryReturnFactory.__init__() missing 1 required positional argument: 'subject'\n"
        );
        assert!(constructor.stdout.is_empty());
        let method = run_store(
            &format!(
                "--traceback call {target} -s ada --param online=false --param lng=12.5 --param lat=41.9 --param tz_str=Europe/Rome -f wat"
            ),
            &store,
        );
        assert_eq!(method.code, EXIT_INVALID_INPUT);
        assert_eq!(
            method.stderr,
            format!("TypeError: {target}() missing {required}\n")
        );
        assert!(method.stdout.is_empty());
    }
    let keyword = run_store(
        "--traceback call PlanetaryReturnFactory.next_return_from_date -s ada --param online=false --param lng=12.5 --param lat=41.9 --param tz_str=Europe/Rome --param year=2025 --param month=1 -f wat",
        &store,
    );
    assert_eq!(keyword.code, EXIT_INVALID_INPUT);
    assert_eq!(
        keyword.stderr,
        "TypeError: PlanetaryReturnFactory.next_return_from_date() missing 1 required keyword-only argument: 'return_type'\n"
    );
    assert!(keyword.stdout.is_empty());
    // Constructor failure still precedes missing method parameters.
    let constructor = run_store(
        "call PlanetaryReturnFactory.next_return_from_year -s ada --param online=false -f wat",
        &store,
    );
    assert!(constructor.stderr.contains("coordinates and timezone"));
    assert!(!constructor.stderr.contains("required positional"));
    assert!(constructor.stdout.is_empty());
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn call_returns_lunar_node_quartet_keep_exit_roles() {
    // `next_lunar_node_crossing` (the raw `start_jd=` seed, taken as
    // given like the pin) plus its `from_year` / `from_date` /
    // `from_iso_formatted_time` wrappers run on the same return
    // factory as the solar/lunar and heliocentric searches (`-s`
    // natal subject plus the offline return location and the given
    // init enrichment), with neither `return_type=` nor
    // `planet_name=`, like the pin. Emission is the return payload:
    // the report text, the pretty JSON, the pinned `to_context` xml
    // (`PlanetReturnModel` is supported) and the chart-model refusal
    // for svg (exit 5).
    let store = test_store();
    write_recipe(&store, "ada", &rome_recipe());
    let base = "call PlanetaryReturnFactory.next_lunar_node_crossing -s ada --param online=false --param lng=12.5 --param lat=41.9 --param tz_str=Europe/Rome";
    let outcome = run_store(
        &format!("{base} --param start_jd=2461000.5 -f json"),
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "raw json: {}", outcome.stderr);
    let payload: serde_json::Value = serde_json::from_str(&outcome.stdout).expect("json payload");
    assert_eq!(
        payload.get("return_type").and_then(|kind| kind.as_str()),
        Some("Lunar_Node_Crossing"),
        "{}",
        outcome.stdout
    );
    assert!(
        payload.get("moon").is_some() && payload.get("first_house").is_some(),
        "{}",
        outcome.stdout
    );
    let outcome = run_store(
        &format!("{base} --param start_jd=2461000.5 -f text"),
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "raw text: {}", outcome.stderr);
    assert!(
        outcome.stdout.contains("Ada Lunar_Node_Crossing Return"),
        "{}",
        outcome.stdout
    );
    let outcome = run_store(&format!("{base} --param start_jd=2461000.5 -f xml"), &store);
    assert_eq!(outcome.code, EXIT_OK, "raw xml: {}", outcome.stderr);
    assert!(outcome.stdout.contains("<chart"), "{}", outcome.stdout);
    let outcome = run_store(&format!("{base} --param start_jd=2461000.5 -f svg"), &store);
    assert_eq!(outcome.code, EXIT_KERYKEION, "svg refusal");
    assert!(
        outcome
            .stderr
            .contains("SVG output needs a chart-data model"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        &format!("{base} --param start_jd=2461000.5 -f json --envelope"),
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "envelope: {}", outcome.stderr);
    assert!(outcome.stdout.contains("\"data\""), "{}", outcome.stdout);
    // The backward flag travels on the raw seed.
    let outcome = run_store(
        &format!("{base} --param start_jd=2461000.5 --param backwards=true -f json"),
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "backward: {}", outcome.stderr);
    assert!(
        outcome.stdout.contains("\"return_type\""),
        "{}",
        outcome.stdout
    );
    // The year entry starts at January 1st UTC, like the pin.
    let year = "call PlanetaryReturnFactory.next_lunar_node_crossing_from_year -s ada --param online=false --param lng=12.5 --param lat=41.9 --param tz_str=Europe/Rome";
    let outcome = run_store(&format!("{year} --param year=2026 -f json"), &store);
    assert_eq!(outcome.code, EXIT_OK, "year json: {}", outcome.stderr);
    let payload: serde_json::Value = serde_json::from_str(&outcome.stdout).expect("json payload");
    assert_eq!(
        payload.get("return_type").and_then(|kind| kind.as_str()),
        Some("Lunar_Node_Crossing"),
        "{}",
        outcome.stdout
    );
    let outcome = run_store(&format!("{year} --param year=2026 -f text"), &store);
    assert_eq!(outcome.code, EXIT_OK, "year text: {}", outcome.stderr);
    assert!(
        outcome.stdout.contains("Ada Lunar_Node_Crossing Return"),
        "{}",
        outcome.stdout
    );
    // The date entry defaults `day=` to 1 and honours `backwards=`.
    let date = "call PlanetaryReturnFactory.next_lunar_node_crossing_from_date -s ada --param online=false --param lng=12.5 --param lat=41.9 --param tz_str=Europe/Rome";
    let outcome = run_store(
        &format!("{date} --param year=2026 --param month=6 -f json"),
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "date json: {}", outcome.stderr);
    assert!(
        outcome.stdout.contains("\"return_type\""),
        "{}",
        outcome.stdout
    );
    let outcome = run_store(
        &format!(
            "{date} --param year=2026 --param month=6 --param day=15 --param backwards=true -f json"
        ),
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "backward: {}", outcome.stderr);
    assert!(
        outcome.stdout.contains("\"return_type\""),
        "{}",
        outcome.stdout
    );
    // The ISO entry parses its seed through the library, like the pin.
    let iso = "call PlanetaryReturnFactory.next_lunar_node_crossing_from_iso_formatted_time -s ada --param online=false --param lng=12.5 --param lat=41.9 --param tz_str=Europe/Rome";
    let outcome = run_store(
        &format!("{iso} --param iso_formatted_time=2026-06-15T00:00:00Z -f json"),
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "iso json: {}", outcome.stderr);
    let payload: serde_json::Value = serde_json::from_str(&outcome.stdout).expect("json payload");
    assert_eq!(
        payload.get("return_type").and_then(|kind| kind.as_str()),
        Some("Lunar_Node_Crossing"),
        "{}",
        outcome.stdout
    );
    let outcome = run_store(
        &format!("{iso} --param iso_formatted_time=2026-06-15T00:00:00Z -f text"),
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "iso text: {}", outcome.stderr);
    assert!(
        outcome.stdout.contains("Ada Lunar_Node_Crossing Return"),
        "{}",
        outcome.stdout
    );
    // A malformed ISO seed raises KerykeionException (exit 5). Missing
    // raw seeds/years and a bad month retain invalid input (exit 4).
    let outcome = run_store(
        &format!("{iso} --param iso_formatted_time=not-a-date -f json"),
        &store,
    );
    assert_eq!(outcome.code, EXIT_KERYKEION, "bad iso: {}", outcome.stdout);
    assert!(!outcome.stderr.is_empty(), "bad iso names the failure");
    let outcome = run_store(&format!("{base} -f json"), &store);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "missing seed");
    assert!(
        outcome.stderr.contains("PlanetaryReturnFactory.next_lunar_node_crossing() missing 1 required positional argument: 'start_jd'"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(&format!("{year} -f json"), &store);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "missing year");
    assert!(
        outcome.stderr.contains("PlanetaryReturnFactory.next_lunar_node_crossing_from_year() missing 1 required positional argument: 'year'"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        &format!("{date} --param year=2026 --param month=13 -f json"),
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "bad month");
    assert!(!outcome.stderr.is_empty(), "bad month names the failure");
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn call_returns_refusals_keep_exit_roles() {
    // A missing `-s` names the `subject` slot, a missing location names
    // the pin's coordinates text, the pin's `online` default names the
    // offline-service refusal, a bad `return_type` names the two valid
    // spellings, a bad month names its range, a `-S` names the
    // single-slot refusal and a `--param subject=` names the `-s`-only
    // rule (never silent defaults).
    let store = test_store();
    write_recipe(&store, "ada", &rome_recipe());
    let outcome = run_store(
        "call PlanetaryReturnFactory.next_return_from_year --param online=false --param lng=12.5 --param lat=41.9 --param tz_str=Europe/Rome --param year=2025 --param return_type=Solar -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "missing -s");
    assert!(
        outcome.stderr.contains(
            "PlanetaryReturnFactory.__init__() missing 1 required positional argument: 'subject'"
        ),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call PlanetaryReturnFactory.next_return_from_year -s ada --param online=false --param year=2025 --param return_type=Solar -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "missing location");
    assert!(
        outcome.stderr.contains("coordinates and timezone"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call PlanetaryReturnFactory.next_return_from_year -s ada --param lng=12.5 --param lat=41.9 --param tz_str=Europe/Rome --param year=2025 --param return_type=Solar -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "online default");
    assert!(
        outcome.stderr.contains("injectable GeoNames service"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call PlanetaryReturnFactory.next_return_from_year -s ada --param online=false --param lng=12.5 --param lat=41.9 --param tz_str=Europe/Rome --param year=2025 -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "missing return_type");
    assert!(
        outcome.stderr.contains("PlanetaryReturnFactory.next_return_from_year() missing 1 required positional argument: 'return_type'"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call PlanetaryReturnFactory.next_return_from_year -s ada --param online=false --param lng=12.5 --param lat=41.9 --param tz_str=Europe/Rome --param year=2025 --param return_type=Annual -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "bad return_type");
    assert!(
        outcome
            .stderr
            .contains("is not a valid choice; choose from ['Solar', 'Lunar']"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call PlanetaryReturnFactory.next_return_from_date -s ada --param online=false --param lng=12.5 --param lat=41.9 --param tz_str=Europe/Rome --param year=2025 --param month=13 --param return_type=Lunar -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "bad month");
    assert!(
        outcome.stderr.contains("expects a month 1-12"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call PlanetaryReturnFactory.next_return_from_year -s ada -S ada --param online=false --param lng=12.5 --param lat=41.9 --param tz_str=Europe/Rome --param year=2025 --param return_type=Solar -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "no -S");
    assert!(
        outcome.stderr.contains("-S is not used here"),
        "{}",
        outcome.stderr
    );
    let dummy = store.join("dummy-subject.json");
    std::fs::write(&dummy, "{}").expect("dummy is writable");
    let outcome = run_store(
        &format!(
            "call PlanetaryReturnFactory.next_return_from_year --param subject={} --param online=false --param lng=12.5 --param lat=41.9 --param tz_str=Europe/Rome --param year=2025 --param return_type=Solar -f json",
            dummy.to_string_lossy()
        ),
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "invalid subject document");
    assert!(outcome.stderr.starts_with("kerykeion: error:"));
    assert!(outcome.stderr.contains("is_diurnal"));

    let traced = run_store(
        &format!(
            "--traceback call PlanetaryReturnFactory.next_return_from_year --param subject={} --param online=false --param lng=12.5 --param lat=41.9 --param tz_str=Europe/Rome --param year=2025 --param return_type=Solar -f json",
            dummy.display()
        ),
        &store,
    );
    assert_eq!(traced.code, EXIT_INVALID_INPUT);
    assert!(traced.stdout.is_empty());
    assert!(traced.stderr.contains("is_diurnal"));
    for name in [
        serde_json::Value::Null,
        serde_json::json!(true),
        serde_json::json!(17),
    ] {
        std::fs::write(&dummy, serde_json::json!({"name": name}).to_string())
            .expect("invalid-name fixture is writable");
        let outcome = run_store(
            &format!(
                "call PlanetaryReturnFactory.next_return_from_year --param subject={} --param online=false --param lng=12.5 --param lat=41.9 --param tz_str=Europe/Rome --param year=2025 --param return_type=Solar -f json",
                dummy.to_string_lossy()
            ),
            &store,
        );
        assert_eq!(outcome.code, EXIT_INVALID_INPUT);
        assert!(outcome.stdout.is_empty());
        assert!(outcome.stderr.starts_with("kerykeion: error:"));
        assert!(
            !outcome
                .stderr
                .trim_start_matches("kerykeion: error:")
                .trim()
                .is_empty()
        );
    }
    // A given USER epoch has no second spelling here: the factory reads
    // it off the `-s` natal subject.
    let outcome = run_store(
        "call PlanetaryReturnFactory.next_return_from_year -s ada --param online=false --param lng=12.5 --param lat=41.9 --param tz_str=Europe/Rome --param year=2025 --param return_type=Solar --param custom_ayanamsa_t0=2451545.0 -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "custom epoch");
    assert!(
        outcome.stderr.contains("from the -s natal subject"),
        "{}",
        outcome.stderr
    );
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn call_returns_month_iso_pair_keep_exit_roles() {
    // `next_return_from_month_and_year` / `next_return_from_iso_formatted_time`
    // share the return factory constructor dispatch (the `-s` natal
    // subject plus the offline return location and only the given init
    // enrichment) and emit the same return payload: the report text,
    // the pretty JSON, the pinned `to_context` xml and the chart-model
    // refusal for svg (exit 5).
    let store = test_store();
    write_recipe(&store, "ada", &rome_recipe());
    let base = "call PlanetaryReturnFactory.next_return_from_month_and_year -s ada --param online=false --param lng=12.5 --param lat=41.9 --param tz_str=Europe/Rome";
    let outcome = run_store(
        &format!("{base} --param year=2025 --param month=6 --param return_type=Solar -f json"),
        &store,
    );
    assert_eq!(
        outcome.code, EXIT_OK,
        "month solar json: {}",
        outcome.stderr
    );
    let payload: serde_json::Value = serde_json::from_str(&outcome.stdout).expect("json payload");
    assert_eq!(
        payload.get("return_type").and_then(|kind| kind.as_str()),
        Some("Solar"),
        "{}",
        outcome.stdout
    );
    assert!(
        payload.get("sun").is_some() && payload.get("first_house").is_some(),
        "{}",
        outcome.stdout
    );
    let outcome = run_store(
        &format!("{base} --param year=2025 --param month=6 --param return_type=Solar -f text"),
        &store,
    );
    assert_eq!(
        outcome.code, EXIT_OK,
        "month solar text: {}",
        outcome.stderr
    );
    assert!(
        outcome.stdout.contains("Ada Solar Return"),
        "{}",
        outcome.stdout
    );
    let outcome = run_store(
        &format!("{base} --param year=2025 --param month=6 --param return_type=Solar -f xml"),
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "month solar xml: {}", outcome.stderr);
    assert!(outcome.stdout.contains("<chart"), "{}", outcome.stdout);
    let outcome = run_store(
        &format!("{base} --param year=2025 --param month=6 --param return_type=Solar -f svg"),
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
    // The ISO entry runs on the same factory: a lunar return after the
    // mid-January 2025 seed plus the backward flag travel.
    let iso = "call PlanetaryReturnFactory.next_return_from_iso_formatted_time -s ada --param online=false --param lng=12.5 --param lat=41.9 --param tz_str=Europe/Rome";
    let outcome = run_store(
        &format!(
            "{iso} --param iso_formatted_time=2025-01-15T00:00:00Z --param return_type=Lunar -f json"
        ),
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "iso lunar json: {}", outcome.stderr);
    let payload: serde_json::Value = serde_json::from_str(&outcome.stdout).expect("json payload");
    assert_eq!(
        payload.get("return_type").and_then(|kind| kind.as_str()),
        Some("Lunar"),
        "{}",
        outcome.stdout
    );
    let outcome = run_store(
        &format!(
            "{iso} --param iso_formatted_time=2025-01-15T00:00:00Z --param return_type=Lunar --param backwards=true -f json"
        ),
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "iso backward: {}", outcome.stderr);
    assert!(
        outcome.stdout.contains("\"return_type\""),
        "{}",
        outcome.stdout
    );
    // A bad month names its range, a missing ISO seed names the
    // parameter and a malformed seed names the pinned parse text.
    let outcome = run_store(
        &format!("{base} --param year=2025 --param month=0 --param return_type=Solar -f json"),
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "bad month");
    assert!(
        outcome.stderr.contains("expects a month 1-12"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(&format!("{iso} --param return_type=Lunar -f json"), &store);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "missing iso");
    assert!(
        outcome
            .stderr
            .contains("PlanetaryReturnFactory.next_return_from_iso_formatted_time() missing 1 required positional argument: 'iso_formatted_time'"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        &format!("{iso} --param iso_formatted_time=not-a-date --param return_type=Solar -f json"),
        &store,
    );
    assert_eq!(outcome.code, EXIT_KERYKEION, "bad iso");
    assert!(
        outcome
            .stderr
            .contains("Invalid ISO timestamp 'not-a-date'"),
        "{}",
        outcome.stderr
    );
    // Actual signature groups bind before body options and output format.
    for (target, parameters, missing) in [
        (
            "DominantsFactory.from_birth_data",
            " --param strategy=bogus",
            "4 required positional arguments: 'name', 'year', 'month', and 'day'",
        ),
        (
            "DominantsFactory.from_birth_data",
            " --param name=Ada --param year=1990 --param month=7",
            "1 required positional argument: 'day'",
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
