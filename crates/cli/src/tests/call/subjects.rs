//! Callable subject constructors and civil timestamp admission.

use super::*;

#[test]
fn call_composite_pair_over_the_store() {
    let store = test_store();
    write_recipe(&store, "ada", &rome_recipe());
    write_recipe(
        &store,
        "bob",
        &serde_json::json!({
            "name": "Bob",
            "date": "1985-03-22",
            "time": "08:15",
            "lat": 41.9,
            "lng": 12.5,
            "tz_str": "Europe/Rome",
        }),
    );
    // Midpoint default: the composite report text names both parents.
    let outcome = run_store(
        "call CompositeSubjectFactory.get_midpoint_composite_subject_model -s ada -S bob -f text",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "midpoint: {}", outcome.stderr);
    assert!(
        outcome.stdout.contains("Ada and Bob Composite Chart"),
        "{}",
        outcome.stdout
    );
    assert!(outcome.stdout.contains("Midpoint"), "{}", outcome.stdout);
    // The `-f json` payload carries the full composite model.
    let outcome = run_store(
        "call CompositeSubjectFactory.get_midpoint_composite_subject_model -s ada -S bob -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "midpoint json: {}", outcome.stderr);
    let payload: serde_json::Value = serde_json::from_str(&outcome.stdout).expect("json payload");
    assert_eq!(
        payload
            .get("composite_chart_type")
            .and_then(|value| value.as_str()),
        Some("Midpoint"),
        "{payload}"
    );
    assert_eq!(
        payload.get("name").and_then(|value| value.as_str()),
        Some("Ada and Bob Composite Chart"),
        "{payload}"
    );
    // `chart_name`/`house_anchor` travel only when given, like the pin.
    let outcome = run_store(
        "call CompositeSubjectFactory.get_midpoint_composite_subject_model -s ada -S bob --param chart_name=Ours --param house_anchor=ascendant -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "named: {}", outcome.stderr);
    let payload: serde_json::Value = serde_json::from_str(&outcome.stdout).expect("json payload");
    assert_eq!(
        payload.get("name").and_then(|value| value.as_str()),
        Some("Ours"),
        "{payload}"
    );
    assert_eq!(
        payload.get("house_anchor").and_then(|value| value.as_str()),
        Some("ascendant"),
        "{payload}"
    );
    // `xml` renders through the pinned `to_context` (a supported model);
    // `svg` names the chart-model refusal (exit 5), like every non-chart
    // command.
    let outcome = run_store(
        "call CompositeSubjectFactory.get_midpoint_composite_subject_model -s ada -S bob -f xml",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "xml: {}", outcome.stderr);
    assert!(
        outcome.stdout.contains("<composite_info"),
        "{}",
        outcome.stdout
    );
    let outcome = run_store(
        "call CompositeSubjectFactory.get_midpoint_composite_subject_model -s ada -S bob -f svg",
        &store,
    );
    assert_eq!(outcome.code, EXIT_KERYKEION);
    assert!(
        outcome.stderr.contains("chart-data model"),
        "{}",
        outcome.stderr
    );
    // Davison recasts the midpoint sky on the shared auto backend.
    let outcome = run_store(
        "call CompositeSubjectFactory.get_davison_composite_subject_model -s ada -S bob -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "davison: {}", outcome.stderr);
    let payload: serde_json::Value = serde_json::from_str(&outcome.stdout).expect("json payload");
    assert_eq!(
        payload
            .get("composite_chart_type")
            .and_then(|value| value.as_str()),
        Some("Davison"),
        "{payload}"
    );
    assert!(payload.get("davison_body").is_none());
    assert!(payload["julian_day"].is_number());
    assert!(payload["iso_formatted_local_datetime"].is_string());
    assert!(payload["sun"].is_object());
    assert!(payload["first_house"].is_object());
    // The custom-ayanamsa pair travels only when both values are given.
    let outcome = run_store(
        "call CompositeSubjectFactory.get_davison_composite_subject_model -s ada -S bob --param custom_ayanamsa_t0=2451545.0 --param custom_ayanamsa_ayan_t0=23.8 -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "ayanamsa: {}", outcome.stderr);
    let payload: serde_json::Value = serde_json::from_str(&outcome.stdout).expect("json payload");
    assert_eq!(
        payload
            .get("custom_ayanamsa_t0")
            .and_then(|value| value.as_f64()),
        Some(2451545.0),
        "{payload}"
    );
    // Slot and coercion refusals keep the pinned exit roles: a missing
    // `-S` names its flag and slot, an unknown anchor refuses off the
    // pin's literal, and a `--param` model document stays unwired.
    let outcome = run_store(
        "call CompositeSubjectFactory.get_midpoint_composite_subject_model -s ada -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome.stderr.contains(
            "CompositeSubjectFactory.__init__() missing 1 required positional argument: 'second_subject'"
        ),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call CompositeSubjectFactory.get_midpoint_composite_subject_model -s ada -S bob --param house_anchor=bogus -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome.stderr.contains("not a valid choice"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call CompositeSubjectFactory.get_midpoint_composite_subject_model -s ada -S bob --param bogus=1 -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(outcome.stderr.contains("known:"), "{}", outcome.stderr);
    for method in [
        "get_midpoint_composite_subject_model",
        "get_davison_composite_subject_model",
    ] {
        let target = format!("CompositeSubjectFactory.{method}");
        let missing = run_store(&format!("--traceback call {target} -f wat"), &store);
        assert_eq!(missing.code, EXIT_INVALID_INPUT);
        assert_eq!(
            missing.stderr,
            "TypeError: CompositeSubjectFactory.__init__() missing 2 required positional arguments: 'first_subject' and 'second_subject'\n"
        );
        assert!(missing.stdout.is_empty());
        let profile = run_store(
            &format!("call {target} -S missing-composite-profile -f wat"),
            &store,
        );
        assert!(profile.stderr.contains("missing-composite-profile"));
        assert!(!profile.stderr.contains("required positional"));
        assert!(profile.stdout.is_empty());
    }
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn call_subject_factory_birth_data_invokes_over_the_shared_backend() {
    // `from_birth_data` builds one offline subject from only the given
    // `--param` birth data (absent params take the library defaults) and
    // emits it through the natal subject path: the JSON payload carries
    // the full subject, text the subject report, xml the `to_context`
    // payload and svg a real chart.
    let store = test_store();
    let birth = "call AstrologicalSubjectFactory.from_birth_data --param name=Probe --param year=1990 --param month=7 --param day=15 --param hour=10 --param minute=30 --param lat=41.9 --param lng=12.5 --param tz_str=Europe/Rome --param online=false";
    let outcome = run_store(&format!("{birth} -f json"), &store);
    assert_eq!(outcome.code, EXIT_OK, "birth json: {}", outcome.stderr);
    let payload: serde_json::Value = serde_json::from_str(&outcome.stdout).expect("json payload");
    assert_eq!(
        payload.get("name").and_then(|name| name.as_str()),
        Some("Probe"),
        "{}",
        outcome.stdout
    );
    assert!(
        payload.get("sun").is_some() && payload.get("first_house").is_some(),
        "{}",
        outcome.stdout
    );
    let outcome = run_store(&format!("{birth} -f text"), &store);
    assert_eq!(outcome.code, EXIT_OK, "birth text: {}", outcome.stderr);
    assert!(
        outcome.stdout.contains("Probe — Subject Report"),
        "{}",
        outcome.stdout
    );
    let outcome = run_store(&format!("{birth} -f xml"), &store);
    assert_eq!(outcome.code, EXIT_OK, "birth xml: {}", outcome.stderr);
    assert!(outcome.stdout.contains("<chart"), "{}", outcome.stdout);
    let outcome = run_store(&format!("{birth} -f svg"), &store);
    assert_eq!(outcome.code, EXIT_OK, "birth svg: {}", outcome.stderr);
    assert!(outcome.stdout.contains("<svg"), "{}", outcome.stdout);
    let outcome = run_store(&format!("{birth} -f json --envelope"), &store);
    assert_eq!(outcome.code, EXIT_OK, "envelope: {}", outcome.stderr);
    assert!(outcome.stdout.contains("\"data\""), "{}", outcome.stdout);
    // An explicit frame travels: a sidereal chart reports its mode.
    let outcome = run_store(
        "call AstrologicalSubjectFactory.from_birth_data --param year=1990 --param month=7 --param day=15 --param lat=41.9 --param lng=12.5 --param tz_str=Europe/Rome --param online=false --param zodiac_type=Sidereal --param sidereal_mode=LAHIRI -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "sidereal: {}", outcome.stderr);
    let payload: serde_json::Value = serde_json::from_str(&outcome.stdout).expect("json payload");
    assert_eq!(
        payload
            .get("zodiac_type")
            .and_then(|zodiac| zodiac.as_str()),
        Some("Sidereal"),
        "{}",
        outcome.stdout
    );
    // Nutation threads since the ECL_NUT serving slice: an explicit
    // true populates the four-word block.
    let outcome = run_store(
        &format!("{birth} --param calculate_nutation=true -f json"),
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "nutation: {}", outcome.stderr);
    assert!(
        outcome.stdout.contains("\"nutation\": {"),
        "nutation block served: {}",
        outcome.stdout
    );
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn call_subject_factory_refusals_keep_exit_roles() {
    // Keep ordinary place/coercion/unknown-parameter refusals and the
    // subject-free binding guard; no transport or session internals are tested.
    let store = test_store();
    let place = "--param year=1990 --param lat=41.9 --param lng=12.5 --param tz_str=Europe/Rome";
    let outcome = run_store(
        "call AstrologicalSubjectFactory.from_birth_data --param year=1990 --param online=false -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "no place");
    assert!(
        outcome.stderr.contains("must provide timezone"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call AstrologicalSubjectFactory.from_birth_data -s ada --param year=1990 -f json",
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
    let outcome = run_store(
        &format!(
            "call AstrologicalSubjectFactory.from_birth_data {place} --param online=false --param bogus=1 -f json"
        ),
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "unknown param");
    assert!(
        outcome.stderr.contains("(known: _lmt_offset_seconds,"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        &format!(
            "call AstrologicalSubjectFactory.from_birth_data {place} --param online=false --param year=many -f json"
        ),
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "bad year");
    assert!(
        outcome.stderr.contains("invalid literal for int()"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        &format!(
            "call AstrologicalSubjectFactory.from_birth_data {place} --param online=false --param zodiac_type=Bogus -f json"
        ),
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "bad zodiac");
    assert!(
        outcome.stderr.contains("is not a valid choice"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        &format!(
            "call AstrologicalSubjectFactory.from_birth_data {place} --param online=false --param seconds=99 -f json"
        ),
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "bad seconds");
    assert!(
        outcome.stderr.contains("seconds=99 out of range 0-59"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        &format!(
            "call AstrologicalSubjectFactory.from_birth_data {place} --param online=false --param calculate_gauquelin=true --param calculate_local_space=true -f json"
        ),
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "gauquelin serves");
    let payload: serde_json::Value =
        serde_json::from_str(&outcome.stdout).expect("stdout is a clean JSON payload");
    let ring_len = payload
        .get("gauquelin_sector_cusps")
        .and_then(|ring| ring.as_array())
        .expect("36-sector ring present")
        .len();
    assert_eq!(ring_len, 36, "ring has 36 cusps");
    let sector = payload
        .get("sun")
        .and_then(|sun| sun.get("gauquelin_sector"))
        .and_then(|value| value.as_f64())
        .expect("Sun sector numeric");
    assert!(
        // C returns a continuous position: the last sector occupies [36, 37).
        (1.0..37.0).contains(&sector),
        "Sun sector in range, got {sector}"
    );
    assert!(
        payload
            .get("sun")
            .and_then(|sun| sun.get("azimuth"))
            .and_then(|value| value.as_f64())
            .is_some(),
        "Sun azimuth present"
    );
    let outcome = run_store(
        &format!(
            "call AstrologicalSubjectFactory.from_birth_data {place} --param online=false --param _lmt_offset_seconds=5 -f json"
        ),
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "private hook");
    assert!(
        outcome.stderr.contains("takes no _lmt_offset_seconds"),
        "{}",
        outcome.stderr
    );
    // `DominantsFactory.from_birth_data` keeps the pin's
    // missing-argument texts and validates strategy/config keywords locally.
    // Its default online construction then reaches the same location owner,
    // even though location options have no named CLI parameters here.
    let outcome = run_store("call DominantsFactory.from_birth_data -f json", &store);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "all missing");
    assert!(
            outcome.stderr.contains(
                "DominantsFactory.from_birth_data() missing 4 required positional arguments: 'name', 'year', 'month', and 'day'"
            ),
            "{}",
            outcome.stderr
        );
    let outcome = run_store(
        "call DominantsFactory.from_birth_data --param name=Ada --param year=1990 --param month=7 -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "day missing");
    assert!(
        outcome.stderr.contains(
            "DominantsFactory.from_birth_data() missing 1 required positional argument: 'day'"
        ),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call DominantsFactory.from_birth_data --param name=Ada --param year=1990 --param month=7 --param day=15 --param strategy=bogus -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "bad strategy");
    assert!(
        outcome
            .stderr
            .contains("expects one of modern, almuten_figuris, elemental"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call DominantsFactory.from_birth_data --param name=Ada --param year=1990 --param month=7 --param day=15 --param subject_kwargs='{\"online\":false}' -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "subject kwargs");
    assert!(
        outcome
            .stderr
            .contains("takes no --param subject_kwargs document"),
        "{}",
        outcome.stderr
    );
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn cli_iso_profile_uses_source_civil_grammar() {
    // Civil input/error evidence only; no astronomical reference values.
    let manifest: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../../validation/manifests/rust-core/iso-grammar-cases.json"
    ))
    .expect("source civil manifest");
    let cases = manifest["cases"].as_array().expect("civil cases");
    assert_eq!(cases.len(), 31);
    for case in cases {
        let raw = case["input"].as_str().expect("UTF-8 civil input");
        let mut context = crate::profiles::HostProfileContext::default();
        let result = context.iso_wall(raw, 51.5074, 0.0, "Etc/GMT".into());
        if let Some(fields) = case["utc"].as_array() {
            let wall = result.unwrap_or_else(|error| panic!("{raw}: {error}"));
            let actual = [
                i64::from(wall.year),
                i64::from(wall.month),
                i64::from(wall.day),
                i64::from(wall.hour),
                i64::from(wall.minute),
                i64::from(wall.seconds),
            ];
            let expected: Vec<i64> = fields[..6]
                .iter()
                .map(|field| field.as_i64().expect("civil integer"))
                .collect();
            assert_eq!(actual.as_slice(), expected, "{raw}");
        } else {
            let error = match result {
                Err(error) => error.to_string(),
                Ok(_) => panic!("source refused {raw}"),
            };
            assert!(
                error.starts_with("Invalid ISO UTC timestamp "),
                "{raw}: {error}"
            );
        }
    }
}

#[test]
fn cli_iso_factory_accepts_source_week_basic_and_comma_inputs() {
    let store = test_store();
    for raw in [
        "20230615T143000Z",
        "2023W244T143000Z",
        "2023-06-15T14:30:00,25+02:00",
    ] {
        let outcome = run_store(
            &format!(
                "call AstrologicalSubjectFactory.from_iso_utc_time --param name=ISO --param iso_utc_time={raw} --param online=false -f json"
            ),
            &store,
        );
        assert_eq!(outcome.code, EXIT_OK, "{raw}: {}", outcome.stderr);
        let payload: serde_json::Value = serde_json::from_str(&outcome.stdout).expect("subject");
        assert_eq!(payload["year"], 2023);
        assert_eq!(payload["month"], 6);
        assert_eq!(payload["day"], 15);
        assert_eq!(payload["hour"], if raw.contains('+') { 12 } else { 14 });
        assert_eq!(payload["minute"], 30);
    }
    let outcome = run_store(
        "call AstrologicalSubjectFactory.from_iso_utc_time --param name=ISO --param iso_utc_time=2023-06-15T14:30:00z --param online=false -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_KERYKEION, "{}", outcome.stderr);
    std::fs::remove_dir_all(&store).expect("remove isolated store");
}

#[test]
fn call_subject_factory_iso_and_current_invokes_over_the_shared_backend() {
    // `from_iso_utc_time` converts the required UTC instant to the
    // `tz_str` wall clock (default `"Etc/GMT"`, Greenwich fallbacks
    // offline) and `from_current_time` casts the live clock in the
    // given zone: both emit through the natal subject path (report
    // text, full-model JSON, `to_context` xml, a real chart svg).
    let store = test_store();
    let iso = "call AstrologicalSubjectFactory.from_iso_utc_time --param name=Apollo --param iso_utc_time=1969-07-20T20:17:00Z --param lng=-95.0969 --param lat=29.55 --param tz_str=America/Chicago --param online=false";
    let outcome = run_store(&format!("{iso} -f json"), &store);
    assert_eq!(outcome.code, EXIT_OK, "iso json: {}", outcome.stderr);
    let payload: serde_json::Value = serde_json::from_str(&outcome.stdout).expect("json payload");
    // 20:17 UTC is 15:17 CDT on the same civil day.
    assert_eq!(
        payload.get("name").and_then(|name| name.as_str()),
        Some("Apollo")
    );
    assert_eq!(payload.get("day").and_then(|day| day.as_i64()), Some(20));
    assert_eq!(payload.get("hour").and_then(|hour| hour.as_i64()), Some(15));
    assert_eq!(
        payload.get("minute").and_then(|minute| minute.as_i64()),
        Some(17)
    );
    assert_eq!(
        payload
            .get("iso_formatted_utc_datetime")
            .and_then(|utc| utc.as_str()),
        Some("1969-07-20T20:17:00+00:00"),
        "{}",
        outcome.stdout
    );
    assert!(
        payload.get("sun").is_some() && payload.get("first_house").is_some(),
        "{}",
        outcome.stdout
    );
    let outcome = run_store(&format!("{iso} -f text"), &store);
    assert_eq!(outcome.code, EXIT_OK, "iso text: {}", outcome.stderr);
    assert!(
        outcome.stdout.contains("Apollo — Subject Report"),
        "{}",
        outcome.stdout
    );
    let outcome = run_store(&format!("{iso} -f xml"), &store);
    assert_eq!(outcome.code, EXIT_OK, "iso xml: {}", outcome.stderr);
    assert!(outcome.stdout.contains("<chart"), "{}", outcome.stdout);
    let outcome = run_store(&format!("{iso} -f svg"), &store);
    assert_eq!(outcome.code, EXIT_OK, "iso svg: {}", outcome.stderr);
    assert!(outcome.stdout.contains("<svg"), "{}", outcome.stdout);
    let outcome = run_store(&format!("{iso} -f json --envelope"), &store);
    assert_eq!(outcome.code, EXIT_OK, "envelope: {}", outcome.stderr);
    assert!(outcome.stdout.contains("\"data\""), "{}", outcome.stdout);
    // A fall-back fold instant keeps its converted side: 00:30 UTC is
    // 02:30 on the larger (+02:00) offset, and the UTC instant survives.
    let outcome = run_store(
        "call AstrologicalSubjectFactory.from_iso_utc_time --param name=Fold --param iso_utc_time=2023-10-29T00:30:00Z --param lng=12.5 --param lat=41.9 --param tz_str=Europe/Rome --param online=false -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "fold: {}", outcome.stderr);
    let payload: serde_json::Value = serde_json::from_str(&outcome.stdout).expect("json payload");
    assert_eq!(payload.get("hour").and_then(|hour| hour.as_i64()), Some(2));
    assert_eq!(
        payload
            .get("iso_formatted_utc_datetime")
            .and_then(|utc| utc.as_str()),
        Some("2023-10-29T00:30:00+00:00"),
        "{}",
        outcome.stdout
    );
    // The live clock casts in the given zone with the default name.
    let outcome = run_store(
        "call AstrologicalSubjectFactory.from_current_time --param lng=12.5 --param lat=41.9 --param tz_str=Europe/Rome --param online=false -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "current: {}", outcome.stderr);
    let payload: serde_json::Value = serde_json::from_str(&outcome.stdout).expect("json payload");
    assert_eq!(
        payload.get("name").and_then(|name| name.as_str()),
        Some("Now")
    );
    assert!(
        payload.get("sun").is_some() && payload.get("first_house").is_some(),
        "{}",
        outcome.stdout
    );
    // Missing required params name the pin's missing-argument text, a
    // malformed instant the pinned ISO text, the default online lookup the
    // owned Source-cache initialization failure, a `-s` the subject-free refusal and a bad zone
    // the unknown-timezone text.
    let outcome = run_store(
        "call AstrologicalSubjectFactory.from_iso_utc_time --param online=false -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "both missing");
    assert!(
            outcome.stderr.contains(
                "AstrologicalSubjectFactory.from_iso_utc_time() missing 2 required positional arguments: 'name' and 'iso_utc_time'"
            ),
            "{}",
            outcome.stderr
        );
    let outcome = run_store(
        "call AstrologicalSubjectFactory.from_iso_utc_time --param name=X --param online=false -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "iso missing");
    assert!(
        outcome
            .stderr
            .contains("missing 1 required positional argument: 'iso_utc_time'"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call AstrologicalSubjectFactory.from_iso_utc_time --param name=X --param iso_utc_time=not-a-date --param online=false -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_KERYKEION, "bad iso");
    assert!(
        outcome
            .stderr
            .contains("Invalid ISO UTC timestamp 'not-a-date'"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call AstrologicalSubjectFactory.from_iso_utc_time -s ada --param name=X --param iso_utc_time=2023-06-15T14:30:00Z --param online=false -f json",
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
    let outcome = run_store(
        "call AstrologicalSubjectFactory.from_iso_utc_time --param name=X --param iso_utc_time=2023-06-15T14:30:00Z --param tz_str=Nowhere/XX --param online=false -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_KERYKEION, "bad zone");
    assert!(outcome.stderr.contains("Nowhere/XX"), "{}", outcome.stderr);
    // Actual signature groups bind before body options and output format.
    for (target, parameters, missing) in [
        (
            "AstrologicalSubjectFactory.from_iso_utc_time",
            "",
            "2 required positional arguments: 'name' and 'iso_utc_time'",
        ),
        (
            "AstrologicalSubjectFactory.from_iso_utc_time",
            " --param name=Ada",
            "1 required positional argument: 'iso_utc_time'",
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
fn cli_iso_parser_error_direct_call_has_application_role() {
    check_cli_iso_parser_error_channel(false, false);
}

#[test]
fn cli_iso_parser_error_stored_natal_has_application_role() {
    check_cli_iso_parser_error_channel(true, false);
}

#[test]
fn cli_iso_parser_error_direct_call_keeps_explicit_value_error_cause() {
    check_cli_iso_parser_error_channel(false, true);
}

#[test]
fn cli_iso_parser_error_stored_natal_keeps_explicit_value_error_cause() {
    check_cli_iso_parser_error_channel(true, true);
}

#[test]
fn cli_iso_parser_error_keeps_cli_input_roles() {
    let store = test_store();
    let missing = run_owned_subject_factory_failure(
        "call AstrologicalSubjectFactory.from_iso_utc_time --param name=Owned --param online=false -f json",
        &store,
    );
    assert_eq!(missing.code, EXIT_INVALID_INPUT, "{}", missing.stderr);
    assert!(missing.stdout.is_empty());
    assert!(
        missing
            .stderr
            .contains("missing 1 required positional argument: 'iso_utc_time'")
    );
    write_recipe(
        &store,
        "iso-partial-coordinates",
        &serde_json::json!({
            "name":"Owned", "mode":"iso_utc", "iso_utc_time":"2023-06-15T12:00:00Z",
            "tz_str":"Scope/ParseUnused", "online":false
        }),
    );
    let partial =
        run_owned_subject_factory_failure("natal -s iso-partial-coordinates -f json", &store);
    assert_eq!(partial.code, EXIT_INVALID_INPUT, "{}", partial.stderr);
    assert!(partial.stdout.is_empty());
    assert!(
        partial
            .stderr
            .contains("coordinates are all-or-nothing: only --tz given.")
    );
    // Empty input is a recipe guard, before the application parser is invoked.
    write_recipe(
        &store,
        "iso-empty",
        &serde_json::json!({
            "name":"Owned", "mode":"iso_utc", "iso_utc_time":"",
            "lng":0.0, "lat":0.0, "tz_str":"Scope/ParseUnused", "online":false
        }),
    );
    let empty = run_owned_subject_factory_failure("natal -s iso-empty -f json", &store);
    assert_eq!(empty.code, EXIT_INVALID_INPUT, "{}", empty.stderr);
    assert!(empty.stdout.is_empty());
    assert_eq!(
        empty.stderr,
        "kerykeion: error: iso_utc mode needs --iso-utc\n"
    );
    std::fs::remove_dir_all(store).unwrap();
}

#[test]
fn cli_iso_parser_truthy_modeless_empty_requires_birth_date() {
    check_cli_iso_recipe_selection_message(
        serde_json::json!({
            "name":"Owned", "iso_utc_time":"",
            "lng":0.0, "lat":0.0, "tz_str":"Scope/ParseUnused", "online":false
        }),
        EXIT_INVALID_INPUT,
        "birth mode needs --date (or a profile with a date)",
    );
}

#[test]
fn cli_iso_parser_truthy_modeless_nonempty_overrides_carried_date() {
    let manifest: serde_json::Value = serde_json::from_str(include_str!(
        "../../../../../validation/manifests/rust-core/iso-grammar-cases.json"
    ))
    .unwrap();
    check_cli_iso_recipe_selection_message(
        serde_json::json!({
            "name":"Owned", "iso_utc_time":"bad", "date":"1990-01-01", "time":"12:00",
            "lng":0.0, "lat":0.0, "tz_str":"Scope/ParseUnused", "online":false
        }),
        EXIT_KERYKEION,
        manifest["runtime_errors"]["3.12"]["bad"]["error"]
            .as_str()
            .unwrap(),
    );
}

#[test]
fn cli_iso_parser_truthy_birth_empty_date_keeps_missing_date_guard() {
    check_cli_iso_recipe_selection_message(
        serde_json::json!({
            "name":"Owned", "mode":"birth", "date":"", "time":"12:00",
            "lng":0.0, "lat":0.0, "tz_str":"Scope/ParseUnused", "online":false
        }),
        EXIT_INVALID_INPUT,
        "birth mode needs --date (or a profile with a date)",
    );
}

#[test]
fn cli_iso_parser_truthy_birth_empty_time_keeps_missing_time_guard() {
    check_cli_iso_recipe_selection_message(
        serde_json::json!({
            "name":"Owned", "mode":"birth", "date":"1990-01-01", "time":"",
            "lng":0.0, "lat":0.0, "tz_str":"Scope/ParseUnused", "online":false
        }),
        EXIT_INVALID_INPUT,
        "birth mode needs --time (HH:MM[:SS]); a natal chart requires a birth time. Pass --time, or use `kerykeion now` for the current moment.",
    );
}
