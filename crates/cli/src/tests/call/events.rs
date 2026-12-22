//! Callable sky-event factories, selections and failure categories.

use super::*;

#[test]
fn call_heliacal_tuple_and_int_list_coerce() {
    // Pure coercion units for the heliacal invoke arm: absent means the
    // pinned default downstream, integers cast exactly, and the wrong
    // shape is invalid input (never a silent default).
    let empty: Vec<(String, CallArgValue)> = Vec::new();
    assert_eq!(
        call_opt_float_tuple("S.m", &empty, "geopos", 3).expect("absent"),
        None
    );
    assert_eq!(
        call_opt_int_list("S.m", &empty, "event_types").expect("absent"),
        None
    );
    let tuple = vec![(
        "geopos".to_owned(),
        CallArgValue::Param(CoercedValue::Tuple(vec![
            CoercedValue::Float(12.5),
            CoercedValue::Int(41),
            CoercedValue::Float(0.9),
        ])),
    )];
    assert_eq!(
        call_opt_float_tuple("S.m", &tuple, "geopos", 3).expect("tuple"),
        Some(vec![12.5, 41.0, 0.9])
    );
    let short = vec![(
        "geopos".to_owned(),
        CallArgValue::Param(CoercedValue::Tuple(vec![CoercedValue::Float(1.0)])),
    )];
    assert!(
        call_opt_float_tuple("S.m", &short, "geopos", 3)
            .unwrap_err()
            .to_string()
            .contains("tuple of 3 numbers")
    );
    let codes = vec![(
        "event_types".to_owned(),
        CallArgValue::Param(CoercedValue::List(vec![
            CoercedValue::Int(1),
            CoercedValue::Float(2.0),
            CoercedValue::Null,
        ])),
    )];
    assert_eq!(
        call_opt_int_list("S.m", &codes, "event_types").expect("codes"),
        Some(vec![1, 2])
    );
    let bad = vec![(
        "event_types".to_owned(),
        CallArgValue::Param(CoercedValue::List(vec![CoercedValue::Str("x".to_owned())])),
    )];
    assert!(
        call_opt_int_list("S.m", &bad, "event_types")
            .unwrap_err()
            .to_string()
            .contains("list of integers")
    );
}

#[test]
fn call_heliacal_targets_invoke_without_profiles() {
    // The heliacal pair takes no subject slot: both specs run on
    // `--param` values alone over the temporary backend, with the
    // pinned xml/svg refusals and exit roles.
    let store = test_store();
    let outcome = run_store(
        "call HeliacalFactory.search_events --param julian_day=2448087.85 --param lat=41.9 --param lng=12.5 --param count=2",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "search: {}", outcome.stderr);
    assert!(
        outcome.stdout.contains("HeliacalEventModel"),
        "{}",
        outcome.stdout
    );
    let outcome = run_store(
        "call HeliacalFactory.next_heliacal_rising --param julian_day=2448087.85 --param planet_name_or_star=Venus --param lat=41.9 --param lng=12.5 -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "rising: {}", outcome.stderr);
    assert!(
        outcome.stdout.contains("\"planet_name\": \"Venus\""),
        "{}",
        outcome.stdout
    );
    let outcome = run_store(
        "call HeliacalFactory.next_heliacal_rising --param julian_day=2448087.85 --param planet_name_or_star=Venus --param lat=41.9 --param lng=12.5 -f xml",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "xml refusal");
    assert!(
        outcome
            .stderr
            .contains("Unsupported model type: HeliacalEventModel"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call HeliacalFactory.search_events --param julian_day=2448087.85 --param lat=41.9 --param lng=12.5 -f svg",
        &store,
    );
    assert_eq!(outcome.code, EXIT_KERYKEION, "svg refusal");
    // Missing required params, a `-s` on the subject-free search, bad
    // tuple arity and unknown event types refuse as invalid input.
    let outcome = run_store(
        "call HeliacalFactory.search_events --param lat=41.9",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "missing jd");
    assert!(outcome.stdout.is_empty());
    assert_eq!(
        outcome.stderr,
        "kerykeion: error: HeliacalFactory.search_events() missing 1 required positional argument: 'julian_day'\n"
    );
    let outcome = run_store(
        "call HeliacalFactory.search_events --param julian_day=2448087.85 -s ada",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "no -s");
    assert!(
        outcome.stderr.contains("has no subject parameter"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call HeliacalFactory.search_events --param julian_day=2448087.85 --param geopos=12.5,41.9",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "arity");
    assert!(
        outcome.stderr.contains("comma-separated values"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call HeliacalFactory.search_events --param julian_day=2448087.85 --param lat=41.9 --param lng=12.5 --param event_types=[99]",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "event type");
    assert!(
        outcome.stderr.contains("Unknown heliacal event_types"),
        "{}",
        outcome.stderr
    );
    // Missing bindings precede method configuration and output selection.
    for (target, parameters, missing) in [
        (
            "HeliacalFactory.next_heliacal_rising",
            "",
            "2 required positional arguments: 'julian_day' and 'planet_name_or_star'",
        ),
        (
            "HeliacalFactory.search_events",
            "",
            "1 required positional argument: 'julian_day'",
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
fn call_occulted_body_coerces_id_or_name() {
    // Pure coercion units for the occultation invoke arm: an integer
    // travels as a Swiss body number, a string as a planet name, a
    // missing entry names the required parameter, and any other shape
    // keeps the source `TypeError` text (never a silent default).
    let empty: Vec<(String, CallArgValue)> = Vec::new();
    assert!(
        call_occulted_body("S.m", &empty, "planet_id")
            .unwrap_err()
            .to_string()
            .contains("for required parameter 'planet_id'")
    );
    let id = vec![(
        "planet_id".to_owned(),
        CallArgValue::Param(CoercedValue::Int(3)),
    )];
    assert_eq!(
        call_occulted_body("S.m", &id, "planet_id").expect("id"),
        OccultedBody::Id(3)
    );
    let name = vec![(
        "planet_id".to_owned(),
        CallArgValue::Param(CoercedValue::Str("Venus".to_owned())),
    )];
    assert_eq!(
        call_occulted_body("S.m", &name, "planet_id").expect("name"),
        OccultedBody::Name("Venus".to_owned())
    );
    let big = vec![(
        "planet_id".to_owned(),
        CallArgValue::Param(CoercedValue::Int(i64::from(i32::MAX) + 1)),
    )];
    assert!(
        call_occulted_body("S.m", &big, "planet_id")
            .unwrap_err()
            .to_string()
            .contains("is not a physically occultable body")
    );
    let float = vec![(
        "planet_id".to_owned(),
        CallArgValue::Param(CoercedValue::Float(3.0)),
    )];
    assert!(
        call_occulted_body("S.m", &float, "planet_id")
            .unwrap_err()
            .to_string()
            .contains("must be a Swiss Ephemeris body number (int)")
    );
}

#[test]
fn call_occultation_targets_invoke_without_profiles() {
    // The occultation pair takes no subject slot: both specs run on
    // `--param` values alone over the temporary backend, with the
    // pinned xml/svg refusals and exit roles.
    let store = test_store();
    let outcome = run_store(
        "call OccultationFactory.search_global --param julian_day=2448087.85 --param planet_id=Venus --param count=2",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "global: {}", outcome.stderr);
    assert!(
        outcome.stdout.contains("OccultationModel"),
        "{}",
        outcome.stdout
    );
    // A raw Swiss body number reaches the same search as the name.
    let outcome = run_store(
        "call OccultationFactory.search_global --param julian_day=2448087.85 --param planet_id=3 --param count=2 -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "id: {}", outcome.stderr);
    assert!(
        outcome.stdout.contains("\"planet_name\": \"Venus\""),
        "{}",
        outcome.stdout
    );
    let outcome = run_store(
        "call OccultationFactory.search_local --param julian_day=2448087.85 --param planet_id=Venus --param lat=41.9 --param lng=12.5 -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "local: {}", outcome.stderr);
    assert!(
        outcome.stdout.contains("\"planet_name\": \"Venus\""),
        "{}",
        outcome.stdout
    );
    let outcome = run_store(
        "call OccultationFactory.search_global --param julian_day=2448087.85 --param planet_id=Venus -f xml",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "xml refusal");
    assert!(
        outcome.stderr.contains("Unsupported model type: list"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call OccultationFactory.search_local --param julian_day=2448087.85 --param planet_id=Venus --param lat=41.9 --param lng=12.5 -f svg",
        &store,
    );
    assert_eq!(outcome.code, EXIT_KERYKEION, "svg refusal");
    // Missing required params, a `-s` on the subject-free search, an
    // unknown or non-occultable body and an impossible latitude
    // refuse as invalid input.
    let outcome = run_store(
        "call OccultationFactory.search_global --param planet_id=Venus",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "missing jd");
    assert!(outcome.stdout.is_empty());
    assert_eq!(
        outcome.stderr,
        "kerykeion: error: OccultationFactory.search_global() missing 1 required positional argument: 'julian_day'\n"
    );
    let outcome = run_store(
        "call OccultationFactory.search_global --param julian_day=2448087.85 --param planet_id=Venus -s ada",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "no -s");
    assert!(
        outcome.stderr.contains("has no subject parameter"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call OccultationFactory.search_global --param julian_day=2448087.85 --param planet_id=Vulcan",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "unknown name");
    assert!(
        outcome.stderr.contains("Unknown planet name"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call OccultationFactory.search_global --param julian_day=2448087.85 --param planet_id=Mean_North_Lunar_Node",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "calculated point");
    assert!(
        outcome.stderr.contains("calculated point"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call OccultationFactory.search_local --param julian_day=2448087.85 --param planet_id=Venus --param lat=91.0 --param lng=12.5",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "latitude");
    let outcome = run_store(
        "call OccultationFactory.search_global --param julian_day=2448087.85 --param planet_id=Venus --param count=-1",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "count");
    // Missing bindings precede method configuration and output selection.
    for (target, parameters, missing) in [
        (
            "OccultationFactory.search_global",
            "",
            "2 required positional arguments: 'julian_day' and 'planet_id'",
        ),
        (
            "OccultationFactory.search_local",
            "",
            "4 required positional arguments: 'julian_day', 'planet_id', 'lat', and 'lng'",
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
fn call_eclipse_config_resolves_defaults_and_modes() {
    // Pure config units for the eclipse invoke arm: absent means the
    // pinned Tropical/no-mode default, explicit pairs resolve to the
    // typed chart configuration, and an unknown sidereal spelling
    // keeps the shared CLI resolver text (like `sky eclipses`).
    let empty: Vec<(String, CallArgValue)> = Vec::new();
    let (zodiac, sidereal, zodiac_name, sidereal_name) =
        call_eclipse_config("S.m", &empty).expect("defaults");
    assert_eq!(zodiac, ZodiacType::Tropical);
    assert!(sidereal.is_none());
    assert_eq!(zodiac_name, "Tropical");
    assert!(sidereal_name.is_none());
    let sidereal_kwargs = vec![
        (
            "zodiac_type".to_owned(),
            CallArgValue::Param(CoercedValue::Str("Sidereal".to_owned())),
        ),
        (
            "sidereal_mode".to_owned(),
            CallArgValue::Param(CoercedValue::Str("LAHIRI".to_owned())),
        ),
    ];
    let (zodiac, sidereal, zodiac_name, sidereal_name) =
        call_eclipse_config("S.m", &sidereal_kwargs).expect("sidereal");
    assert_eq!(zodiac, ZodiacType::Sidereal);
    assert_eq!(
        sidereal,
        Some(kerykeion_core::foundation::systems::SiderealMode::Lahiri)
    );
    assert_eq!(zodiac_name, "Sidereal");
    assert_eq!(sidereal_name.as_deref(), Some("LAHIRI"));
    let bad = vec![(
        "sidereal_mode".to_owned(),
        CallArgValue::Param(CoercedValue::Str("BOGUS".to_owned())),
    )];
    assert!(
        call_eclipse_config("S.m", &bad)
            .unwrap_err()
            .to_string()
            .contains("unknown sidereal mode"),
        "resolver text"
    );
}

#[test]
fn call_eclipse_targets_invoke_without_profiles() {
    // The eclipse pair takes no subject slot: both specs run on
    // `--param` values alone over the temporary backend, with the
    // pinned xml/svg refusals and exit roles.
    let store = test_store();
    let outcome = run_store(
        "call EclipseFactory.search_global --param start_year=2026 --param count=2",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "global: {}", outcome.stderr);
    assert!(
        outcome.stdout.contains("\"solar_eclipses\""),
        "{}",
        outcome.stdout
    );
    assert!(
        outcome.stdout.contains("\"lunar_eclipses\""),
        "{}",
        outcome.stdout
    );
    let outcome = run_store(
        "call EclipseFactory.search_from_location --param lat=41.9 --param lng=12.5 --param start_year=2026 --param count=2 -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "local: {}", outcome.stderr);
    assert!(
        outcome.stdout.contains("\"latitude\": 41.9"),
        "{}",
        outcome.stdout
    );
    let outcome = run_store(
        "call EclipseFactory.search_global --param start_year=2026 --param count=2 --param zodiac_type=Sidereal --param sidereal_mode=LAHIRI -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "sidereal: {}", outcome.stderr);
    let sidereal_out = outcome.stdout.clone();
    let tropical = run_store(
        "call EclipseFactory.search_global --param start_year=2026 --param count=2 -f json",
        &store,
    );
    assert_eq!(tropical.code, EXIT_OK, "tropical: {}", tropical.stderr);
    // Maximum times are pure shadow geometry (shared instants), only
    // the reported signs shift under the ayanamsa.
    assert_ne!(sidereal_out, tropical.stdout, "sidereal shifts signs");
    assert!(
        sidereal_out.contains("2026-03-03T11:33:41Z"),
        "same instants: {sidereal_out}"
    );
    let outcome = run_store(
        "call EclipseFactory.search_global --param start_year=2026 --param count=2 -f xml",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "xml refusal");
    assert!(
        outcome
            .stderr
            .contains("Unsupported model type: EclipseSearchResultModel"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call EclipseFactory.search_from_location --param lat=41.9 --param lng=12.5 --param start_year=2026 -f svg",
        &store,
    );
    assert_eq!(outcome.code, EXIT_KERYKEION, "svg refusal");
    // Missing required coordinates, a `-s` on the subject-free
    // searches, a bad count, an impossible latitude and the pinned
    // zodiac refusals are invalid input.
    let outcome = run_store(
        "call EclipseFactory.search_from_location --param lng=12.5",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "missing lat");
    assert!(outcome.stdout.is_empty());
    assert_eq!(
        outcome.stderr,
        "kerykeion: error: EclipseFactory.search_from_location() missing 1 required positional argument: 'lat'\n"
    );
    let outcome = run_store(
        "call EclipseFactory.search_global --param start_year=2026 -s ada",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "no -s");
    assert!(
        outcome.stderr.contains("has no subject parameter"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call EclipseFactory.search_global --param start_year=2026 --param count=-1",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "count");
    assert!(
        outcome.stderr.contains("count must be non-negative"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call EclipseFactory.search_from_location --param lat=91.0 --param lng=12.5",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "latitude");
    let outcome = run_store(
        "call EclipseFactory.search_global --param zodiac_type=Sidereal --param sidereal_mode=USER",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "USER mode");
    assert!(
        outcome.stderr.contains("EclipseFactory does not accept"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call EclipseFactory.search_global --param zodiac_type=Sidereal",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "mode required");
    assert!(
        outcome.stderr.contains("sidereal_mode is required"),
        "{}",
        outcome.stderr
    );
    // Missing bindings precede method configuration and output selection.
    let outcome = run_store(
        "--traceback call EclipseFactory.search_from_location -f wat",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(outcome.stdout.is_empty());
    assert_eq!(
        outcome.stderr,
        "TypeError: EclipseFactory.search_from_location() missing 2 required positional arguments: 'lat' and 'lng'\n"
    );
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn call_lunation_targets_invoke_without_profiles() {
    // The lunation pair takes no subject slot: the ISO range and the
    // Julian-day range both run on `--param` values alone over the
    // temporary backend, with the pinned xml/svg refusals and exit
    // roles.
    let store = test_store();
    let outcome = run_store(
        "call LunationFinderFactory.from_iso_range --param start_date=2026-01-01 --param end_date=2026-03-01 -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "iso range: {}", outcome.stderr);
    let tropical: serde_json::Value = serde_json::from_str(&outcome.stdout).expect("json payload");
    assert!(
        tropical
            .get("lunations")
            .and_then(serde_json::Value::as_array)
            .is_some_and(|events| !events.is_empty()),
        "{}",
        outcome.stdout
    );
    // The Julian-day range over the payload's own bounds replays the
    // same scan: identical lunations, like the pin delegating
    // `from_iso_range` to `from_julian_day`.
    let start_jd = tropical
        .get("start_jd")
        .and_then(serde_json::Value::as_f64)
        .expect("start_jd");
    let end_jd = tropical
        .get("end_jd")
        .and_then(serde_json::Value::as_f64)
        .expect("end_jd");
    let outcome = run_store(
        &format!(
            "call LunationFinderFactory.from_julian_day --param start_jd={start_jd} --param end_jd={end_jd} -f json"
        ),
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "jd range: {}", outcome.stderr);
    let replayed: serde_json::Value = serde_json::from_str(&outcome.stdout).expect("json payload");
    assert_eq!(
        replayed.get("lunations").expect("lunations"),
        tropical.get("lunations").expect("lunations"),
        "jd range replays the iso range"
    );
    // A phases subset filters (CSV spelling, like the heliacal planet
    // lists); the sidereal run keeps the same instants with shifted
    // signs, like `sky lunations`.
    let outcome = run_store(
        "call LunationFinderFactory.from_iso_range --param start_date=2026-01-01 --param end_date=2026-03-01 --param phases=new,full -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "phases: {}", outcome.stderr);
    let subset: serde_json::Value = serde_json::from_str(&outcome.stdout).expect("json payload");
    let kinds: Vec<&str> = subset
        .get("lunations")
        .and_then(serde_json::Value::as_array)
        .expect("lunations")
        .iter()
        .filter_map(|event| event.get("phase").and_then(serde_json::Value::as_str))
        .collect();
    assert!(!kinds.is_empty(), "subset finds lunations");
    assert!(
        kinds.iter().all(|kind| *kind == "new" || *kind == "full"),
        "subset filters: {kinds:?}"
    );
    let outcome = run_store(
        "call LunationFinderFactory.from_iso_range --param start_date=2026-01-01 --param end_date=2026-03-01 --param zodiac_type=Sidereal --param sidereal_mode=LAHIRI -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "sidereal: {}", outcome.stderr);
    let sidereal: serde_json::Value = serde_json::from_str(&outcome.stdout).expect("json payload");
    fn instants(payload: &serde_json::Value) -> Vec<String> {
        payload
            .get("lunations")
            .and_then(serde_json::Value::as_array)
            .expect("lunations")
            .iter()
            .filter_map(|event| event.get("julian_day").map(|jd| jd.to_string()))
            .collect()
    }
    assert_eq!(instants(&sidereal), instants(&tropical), "same instants");
    assert_ne!(sidereal, tropical, "sidereal shifts signs");
    let outcome = run_store(
        "call LunationFinderFactory.from_iso_range --param start_date=2026-01-01 --param end_date=2026-03-01 -f xml",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "xml refusal");
    assert!(
        outcome
            .stderr
            .contains("Unsupported model type: LunationsCollectionModel"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call LunationFinderFactory.from_julian_day --param start_jd=2461000.0 --param end_jd=2461030.0 -f svg",
        &store,
    );
    assert_eq!(outcome.code, EXIT_KERYKEION, "svg refusal");
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn call_lunation_refusals_keep_exit_roles() {
    // Missing required bounds, a `-s` on the subject-free searches, an
    // unknown phase, an unknown `--param` and zodiac refusals keep their
    // distinct roles. A malformed ISO bound raises KerykeionException (exit 5).
    let store = test_store();
    let outcome = run_store(
        "call LunationFinderFactory.from_iso_range --param end_date=2026-03-01",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "missing start_date");
    assert!(outcome.stdout.is_empty());
    assert_eq!(
        outcome.stderr,
        "kerykeion: error: LunationFinderFactory.from_iso_range() missing 1 required positional argument: 'start_date'\n"
    );
    let outcome = run_store(
        "call LunationFinderFactory.from_julian_day --param start_jd=2461000.0",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "missing end_jd");
    assert!(outcome.stdout.is_empty());
    assert_eq!(
        outcome.stderr,
        "kerykeion: error: LunationFinderFactory.from_julian_day() missing 1 required positional argument: 'end_jd'\n"
    );
    let outcome = run_store(
        "call LunationFinderFactory.from_iso_range --param start_date=2026-01-01 --param end_date=2026-03-01 -s ada",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "no -s");
    assert!(
        outcome.stderr.contains("has no subject parameter"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call LunationFinderFactory.from_iso_range --param start_date=2026-01-01 --param end_date=2026-03-01 --param phases=bogus",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "unknown phase");
    assert!(
        outcome.stderr.contains("Unknown phase names: bogus"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call LunationFinderFactory.from_iso_range --param start_date=not-a-date --param end_date=2026-03-01",
        &store,
    );
    assert_eq!(outcome.code, EXIT_KERYKEION, "bad iso");
    assert!(
        outcome
            .stderr
            .contains("Invalid ISO date/datetime for lunation range"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call LunationFinderFactory.from_iso_range --param start_date=2026-01-01 --param end_date=2026-03-01 --param bogus=1",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "unknown param");
    assert!(
        outcome
            .stderr
            .contains("(known: end_date, phases, sidereal_mode, start_date, zodiac_type)"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call LunationFinderFactory.from_iso_range --param start_date=2026-01-01 --param end_date=2026-03-01 --param zodiac_type=Sidereal --param sidereal_mode=USER",
        &store,
    );
    assert_eq!(outcome.code, EXIT_KERYKEION, "USER mode");
    assert!(
        outcome
            .stderr
            .contains("LunationFinderFactory does not accept"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call LunationFinderFactory.from_iso_range --param start_date=2026-01-01 --param end_date=2026-03-01 --param zodiac_type=Sidereal",
        &store,
    );
    assert_eq!(outcome.code, EXIT_KERYKEION, "mode required");
    assert!(
        outcome.stderr.contains("sidereal_mode is required"),
        "{}",
        outcome.stderr
    );
    // Missing bindings precede method configuration and output selection.
    for (target, parameters, missing) in [
        (
            "LunationFinderFactory.from_iso_range",
            "",
            "2 required positional arguments: 'start_date' and 'end_date'",
        ),
        (
            "LunationFinderFactory.from_julian_day",
            "",
            "2 required positional arguments: 'start_jd' and 'end_jd'",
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
fn call_station_targets_invoke_without_profiles() {
    // The station quartet takes no subject slot: the ISO ranges and
    // the Julian-day ranges all run on `--param` values alone over
    // the temporary backend, with the pinned xml/svg refusals and
    // exit roles.
    let store = test_store();
    let outcome = run_store(
        "call RetrogradeStationFactory.from_iso_range --param start_date=2026-01-01 --param end_date=2026-04-01 -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "iso range: {}", outcome.stderr);
    let tropical: serde_json::Value = serde_json::from_str(&outcome.stdout).expect("json payload");
    assert!(
        tropical
            .get("stations")
            .and_then(serde_json::Value::as_array)
            .is_some_and(|events| !events.is_empty()),
        "{}",
        outcome.stdout
    );
    // The Julian-day range over the payload's own bounds replays the
    // same scan: identical stations, like the pin delegating
    // `from_iso_range` to `from_julian_day`.
    let start_jd = tropical
        .get("start_jd")
        .and_then(serde_json::Value::as_f64)
        .expect("start_jd");
    let end_jd = tropical
        .get("end_jd")
        .and_then(serde_json::Value::as_f64)
        .expect("end_jd");
    let outcome = run_store(
        &format!(
            "call RetrogradeStationFactory.from_julian_day --param start_jd={start_jd} --param end_jd={end_jd} -f json"
        ),
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "jd range: {}", outcome.stderr);
    let replayed: serde_json::Value = serde_json::from_str(&outcome.stdout).expect("json payload");
    assert_eq!(
        replayed.get("stations").expect("stations"),
        tropical.get("stations").expect("stations"),
        "jd range replays the iso range"
    );
    // The periods pair over the same bounds finds retrograde spans;
    // the Julian-day periods replay the ISO periods bit-identically.
    let outcome = run_store(
        "call RetrogradeStationFactory.retrograde_periods_from_iso_range --param start_date=2026-01-01 --param end_date=2026-04-01 -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "periods: {}", outcome.stderr);
    let periods: serde_json::Value = serde_json::from_str(&outcome.stdout).expect("json payload");
    assert!(
        periods
            .get("periods")
            .and_then(serde_json::Value::as_array)
            .is_some_and(|spans| !spans.is_empty()),
        "{}",
        outcome.stdout
    );
    let outcome = run_store(
        &format!(
            "call RetrogradeStationFactory.retrograde_periods_from_julian_day --param start_jd={start_jd} --param end_jd={end_jd} -f json"
        ),
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "jd periods: {}", outcome.stderr);
    let replayed: serde_json::Value = serde_json::from_str(&outcome.stdout).expect("json payload");
    assert_eq!(
        replayed.get("periods").expect("periods"),
        periods.get("periods").expect("periods"),
        "jd periods replay the iso periods"
    );
    // A planets subset filters (CSV spelling, like the lunation phase
    // lists); the sidereal run keeps the same instants with shifted
    // signs, like `sky stations`.
    let outcome = run_store(
        "call RetrogradeStationFactory.from_iso_range --param start_date=2026-01-01 --param end_date=2026-04-01 --param planets=Mercury -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "planets: {}", outcome.stderr);
    let subset: serde_json::Value = serde_json::from_str(&outcome.stdout).expect("json payload");
    let names: Vec<&str> = subset
        .get("stations")
        .and_then(serde_json::Value::as_array)
        .expect("stations")
        .iter()
        .filter_map(|event| event.get("planet").and_then(serde_json::Value::as_str))
        .collect();
    assert!(!names.is_empty(), "subset finds stations");
    assert!(
        names.iter().all(|name| *name == "Mercury"),
        "subset filters: {names:?}"
    );
    let outcome = run_store(
        "call RetrogradeStationFactory.from_iso_range --param start_date=2026-01-01 --param end_date=2026-04-01 --param zodiac_type=Sidereal --param sidereal_mode=LAHIRI -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "sidereal: {}", outcome.stderr);
    let sidereal: serde_json::Value = serde_json::from_str(&outcome.stdout).expect("json payload");
    fn instants(payload: &serde_json::Value) -> Vec<String> {
        payload
            .get("stations")
            .and_then(serde_json::Value::as_array)
            .expect("stations")
            .iter()
            .filter_map(|event| event.get("julian_day").map(|jd| jd.to_string()))
            .collect()
    }
    assert_eq!(instants(&sidereal), instants(&tropical), "same instants");
    assert_ne!(sidereal, tropical, "sidereal shifts signs");
    let outcome = run_store(
        "call RetrogradeStationFactory.from_iso_range --param start_date=2026-01-01 --param end_date=2026-04-01 -f xml",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "xml refusal");
    assert!(
        outcome
            .stderr
            .contains("Unsupported model type: RetrogradeStationsCollectionModel"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call RetrogradeStationFactory.retrograde_periods_from_iso_range --param start_date=2026-01-01 --param end_date=2026-04-01 -f xml",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "periods xml refusal");
    assert!(
        outcome
            .stderr
            .contains("Unsupported model type: RetrogradePeriodsCollectionModel"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call RetrogradeStationFactory.from_julian_day --param start_jd=2461000.0 --param end_jd=2461100.0 -f svg",
        &store,
    );
    assert_eq!(outcome.code, EXIT_KERYKEION, "svg refusal");
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn call_station_refusals_keep_exit_roles() {
    // Missing required bounds, a `-s` on the subject-free searches, an
    // unknown planet, a malformed ISO bound, an unknown `--param` and
    // the pinned zodiac refusals are invalid input.
    let store = test_store();
    let outcome = run_store(
        "call RetrogradeStationFactory.from_iso_range --param end_date=2026-04-01",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "missing start_date");
    assert!(outcome.stdout.is_empty());
    assert_eq!(
        outcome.stderr,
        "kerykeion: error: RetrogradeStationFactory.from_iso_range() missing 1 required positional argument: 'start_date'\n"
    );
    let outcome = run_store(
        "call RetrogradeStationFactory.from_julian_day --param start_jd=2461000.0",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "missing end_jd");
    assert!(outcome.stdout.is_empty());
    assert_eq!(
        outcome.stderr,
        "kerykeion: error: RetrogradeStationFactory.from_julian_day() missing 1 required positional argument: 'end_jd'\n"
    );
    let outcome = run_store(
        "call RetrogradeStationFactory.from_iso_range --param start_date=2026-01-01 --param end_date=2026-04-01 -s ada",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "no -s");
    assert!(
        outcome.stderr.contains("has no subject parameter"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call RetrogradeStationFactory.from_iso_range --param start_date=2026-01-01 --param end_date=2026-04-01 --param planets=Bogus",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "unknown planet");
    assert!(
        outcome
            .stderr
            .contains("Unknown or non-stationing planets: Bogus"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call RetrogradeStationFactory.from_iso_range --param start_date=not-a-date --param end_date=2026-04-01",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "bad iso");
    assert!(
        outcome
            .stderr
            .contains("Invalid ISO date/datetime for station range"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call RetrogradeStationFactory.from_iso_range --param start_date=2026-01-01 --param end_date=2026-04-01 --param bogus=1",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "unknown param");
    assert!(
        outcome
            .stderr
            .contains("(known: end_date, planets, sidereal_mode, start_date, zodiac_type)"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call RetrogradeStationFactory.from_iso_range --param start_date=2026-01-01 --param end_date=2026-04-01 --param zodiac_type=Sidereal --param sidereal_mode=USER",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "USER mode");
    assert!(
        outcome
            .stderr
            .contains("RetrogradeStationFactory does not accept"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call RetrogradeStationFactory.from_iso_range --param start_date=2026-01-01 --param end_date=2026-04-01 --param zodiac_type=Sidereal",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "mode required");
    assert!(
        outcome.stderr.contains("sidereal_mode is required"),
        "{}",
        outcome.stderr
    );
    // Missing bindings precede method configuration and output selection.
    for (target, parameters, missing) in [
        (
            "RetrogradeStationFactory.from_iso_range",
            "",
            "2 required positional arguments: 'start_date' and 'end_date'",
        ),
        (
            "RetrogradeStationFactory.from_julian_day",
            "",
            "2 required positional arguments: 'start_jd' and 'end_jd'",
        ),
        (
            "RetrogradeStationFactory.retrograde_periods_from_iso_range",
            "",
            "2 required positional arguments: 'start_date' and 'end_date'",
        ),
        (
            "RetrogradeStationFactory.retrograde_periods_from_julian_day",
            "",
            "2 required positional arguments: 'start_jd' and 'end_jd'",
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
fn call_ingress_targets_invoke_without_profiles() {
    // The ingress quartet takes no subject slot: the ISO ranges and
    // the Julian-day ranges all run on `--param` values alone over
    // the temporary backend, with the pinned xml/svg refusals and
    // exit roles.
    let store = test_store();
    let outcome = run_store(
        "call SignIngressFactory.from_iso_range --param start_date=2026-01-01 --param end_date=2026-04-01 -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "iso range: {}", outcome.stderr);
    let tropical: serde_json::Value = serde_json::from_str(&outcome.stdout).expect("json payload");
    assert!(
        tropical
            .get("ingresses")
            .and_then(serde_json::Value::as_array)
            .is_some_and(|events| !events.is_empty()),
        "{}",
        outcome.stdout
    );
    // The Julian-day range over the payload's own bounds replays the
    // same scan: identical ingresses, like the pin delegating
    // `from_iso_range` to `from_julian_day`.
    let start_jd = tropical
        .get("start_jd")
        .and_then(serde_json::Value::as_f64)
        .expect("start_jd");
    let end_jd = tropical
        .get("end_jd")
        .and_then(serde_json::Value::as_f64)
        .expect("end_jd");
    let outcome = run_store(
        &format!(
            "call SignIngressFactory.from_julian_day --param start_jd={start_jd} --param end_jd={end_jd} -f json"
        ),
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "jd range: {}", outcome.stderr);
    let replayed: serde_json::Value = serde_json::from_str(&outcome.stdout).expect("json payload");
    assert_eq!(
        replayed.get("ingresses").expect("ingresses"),
        tropical.get("ingresses").expect("ingresses"),
        "jd range replays the iso range"
    );
    // The periods pair over the same bounds finds sign stays; the
    // Julian-day periods replay the ISO periods bit-identically.
    let outcome = run_store(
        "call SignIngressFactory.sign_periods_from_iso_range --param start_date=2026-01-01 --param end_date=2026-04-01 -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "periods: {}", outcome.stderr);
    let periods: serde_json::Value = serde_json::from_str(&outcome.stdout).expect("json payload");
    assert!(
        periods
            .get("periods")
            .and_then(serde_json::Value::as_array)
            .is_some_and(|spans| !spans.is_empty()),
        "{}",
        outcome.stdout
    );
    let outcome = run_store(
        &format!(
            "call SignIngressFactory.sign_periods_from_julian_day --param start_jd={start_jd} --param end_jd={end_jd} -f json"
        ),
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "jd periods: {}", outcome.stderr);
    let replayed: serde_json::Value = serde_json::from_str(&outcome.stdout).expect("json payload");
    assert_eq!(
        replayed.get("periods").expect("periods"),
        periods.get("periods").expect("periods"),
        "jd periods replay the iso periods"
    );
    // A planets subset filters (CSV spelling, like the lunation phase
    // lists); the sidereal run moves the boundary ~24°, so both the
    // instants and the signs shift, like `sky ingresses`.
    let outcome = run_store(
        "call SignIngressFactory.from_iso_range --param start_date=2026-01-01 --param end_date=2026-04-01 --param planets=Sun -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "planets: {}", outcome.stderr);
    let subset: serde_json::Value = serde_json::from_str(&outcome.stdout).expect("json payload");
    let names: Vec<&str> = subset
        .get("ingresses")
        .and_then(serde_json::Value::as_array)
        .expect("ingresses")
        .iter()
        .filter_map(|event| event.get("planet").and_then(serde_json::Value::as_str))
        .collect();
    assert!(!names.is_empty(), "subset finds ingresses");
    assert!(
        names.iter().all(|name| *name == "Sun"),
        "subset filters: {names:?}"
    );
    let outcome = run_store(
        "call SignIngressFactory.from_iso_range --param start_date=2026-01-01 --param end_date=2026-04-01 --param zodiac_type=Sidereal --param sidereal_mode=LAHIRI -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "sidereal: {}", outcome.stderr);
    let sidereal: serde_json::Value = serde_json::from_str(&outcome.stdout).expect("json payload");
    fn instants(payload: &serde_json::Value) -> Vec<String> {
        payload
            .get("ingresses")
            .and_then(serde_json::Value::as_array)
            .expect("ingresses")
            .iter()
            .filter_map(|event| event.get("julian_day").map(|jd| jd.to_string()))
            .collect()
    }
    assert_ne!(
        instants(&sidereal),
        instants(&tropical),
        "sidereal moves the boundary, so the instants shift"
    );
    assert_ne!(sidereal, tropical, "sidereal shifts signs");
    let outcome = run_store(
        "call SignIngressFactory.from_iso_range --param start_date=2026-01-01 --param end_date=2026-04-01 -f xml",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "xml refusal");
    assert!(
        outcome
            .stderr
            .contains("Unsupported model type: SignIngressesCollectionModel"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call SignIngressFactory.sign_periods_from_iso_range --param start_date=2026-01-01 --param end_date=2026-04-01 -f xml",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "periods xml refusal");
    assert!(
        outcome
            .stderr
            .contains("Unsupported model type: SignPeriodsCollectionModel"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call SignIngressFactory.from_julian_day --param start_jd=2461000.0 --param end_jd=2461100.0 -f svg",
        &store,
    );
    assert_eq!(outcome.code, EXIT_KERYKEION, "svg refusal");
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn call_ingress_refusals_keep_exit_roles() {
    // Missing required bounds, a `-s` on the subject-free searches, an
    // unknown planet, a malformed ISO bound, an unknown `--param` and
    // the pinned zodiac refusals are invalid input.
    let store = test_store();
    let outcome = run_store(
        "call SignIngressFactory.from_iso_range --param end_date=2026-04-01",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "missing start_date");
    assert!(outcome.stdout.is_empty());
    assert_eq!(
        outcome.stderr,
        "kerykeion: error: SignIngressFactory.from_iso_range() missing 1 required positional argument: 'start_date'\n"
    );
    let outcome = run_store(
        "call SignIngressFactory.from_julian_day --param start_jd=2461000.0",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "missing end_jd");
    assert!(outcome.stdout.is_empty());
    assert_eq!(
        outcome.stderr,
        "kerykeion: error: SignIngressFactory.from_julian_day() missing 1 required positional argument: 'end_jd'\n"
    );
    let outcome = run_store(
        "call SignIngressFactory.from_iso_range --param start_date=2026-01-01 --param end_date=2026-04-01 -s ada",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "no -s");
    assert!(
        outcome.stderr.contains("has no subject parameter"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call SignIngressFactory.from_iso_range --param start_date=2026-01-01 --param end_date=2026-04-01 --param planets=Bogus",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "unknown planet");
    assert!(
        outcome.stderr.contains("Unknown planets: Bogus"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call SignIngressFactory.from_iso_range --param start_date=not-a-date --param end_date=2026-04-01",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "bad iso");
    assert!(
        outcome
            .stderr
            .contains("Invalid ISO date/datetime for ingress range"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call SignIngressFactory.from_iso_range --param start_date=2026-01-01 --param end_date=2026-04-01 --param bogus=1",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "unknown param");
    assert!(
        outcome
            .stderr
            .contains("(known: end_date, planets, sidereal_mode, start_date, zodiac_type)"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call SignIngressFactory.from_iso_range --param start_date=2026-01-01 --param end_date=2026-04-01 --param zodiac_type=Sidereal --param sidereal_mode=USER",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "USER mode");
    assert!(
        outcome
            .stderr
            .contains("SignIngressFactory does not accept"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call SignIngressFactory.from_iso_range --param start_date=2026-01-01 --param end_date=2026-04-01 --param zodiac_type=Sidereal",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "mode required");
    assert!(
        outcome.stderr.contains("sidereal_mode is required"),
        "{}",
        outcome.stderr
    );
    // Missing bindings precede method configuration and output selection.
    for (target, parameters, missing) in [
        (
            "SignIngressFactory.from_iso_range",
            "",
            "2 required positional arguments: 'start_date' and 'end_date'",
        ),
        (
            "SignIngressFactory.from_julian_day",
            "",
            "2 required positional arguments: 'start_jd' and 'end_jd'",
        ),
        (
            "SignIngressFactory.sign_periods_from_iso_range",
            "",
            "2 required positional arguments: 'start_date' and 'end_date'",
        ),
        (
            "SignIngressFactory.sign_periods_from_julian_day",
            "",
            "2 required positional arguments: 'start_jd' and 'end_jd'",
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
fn call_mundane_targets_invoke_without_profiles() {
    // The mundane pair takes no subject slot: the ISO range and the
    // Julian-day range both run on `--param` values alone over the
    // temporary backend, with the pinned xml/svg refusals and
    // exit roles.
    let store = test_store();
    let outcome = run_store(
        "call MundaneAspectFactory.from_iso_range --param start_date=2026-01-01 --param end_date=2026-04-01 -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "iso range: {}", outcome.stderr);
    let tropical: serde_json::Value = serde_json::from_str(&outcome.stdout).expect("json payload");
    assert!(
        tropical
            .get("aspects")
            .and_then(serde_json::Value::as_array)
            .is_some_and(|events| !events.is_empty()),
        "{}",
        outcome.stdout
    );
    // The Julian-day range over the payload's own bounds replays the
    // same scan: identical aspects, like the pin delegating
    // `from_iso_range` to `from_julian_day`.
    let start_jd = tropical
        .get("start_jd")
        .and_then(serde_json::Value::as_f64)
        .expect("start_jd");
    let end_jd = tropical
        .get("end_jd")
        .and_then(serde_json::Value::as_f64)
        .expect("end_jd");
    let outcome = run_store(
        &format!(
            "call MundaneAspectFactory.from_julian_day --param start_jd={start_jd} --param end_jd={end_jd} -f json"
        ),
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "jd range: {}", outcome.stderr);
    let replayed: serde_json::Value = serde_json::from_str(&outcome.stdout).expect("json payload");
    assert_eq!(
        replayed.get("aspects").expect("aspects"),
        tropical.get("aspects").expect("aspects"),
        "jd range replays the iso range"
    );
    // A points subset filters (CSV spelling over the pinned `points`
    // name, not `planets` — at least two bodies, like the pin, since a
    // lone body forms no pair); an aspects subset keeps only that
    // family.
    let outcome = run_store(
        "call MundaneAspectFactory.from_iso_range --param start_date=2026-01-01 --param end_date=2026-04-01 --param points=Sun,Mars -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "points: {}", outcome.stderr);
    let subset: serde_json::Value = serde_json::from_str(&outcome.stdout).expect("json payload");
    let pairs: Vec<(&str, &str)> = subset
        .get("aspects")
        .and_then(serde_json::Value::as_array)
        .expect("aspects")
        .iter()
        .filter_map(|event| {
            Some((
                event.get("point_a").and_then(serde_json::Value::as_str)?,
                event.get("point_b").and_then(serde_json::Value::as_str)?,
            ))
        })
        .collect();
    assert!(!pairs.is_empty(), "subset finds aspects");
    assert!(
        pairs
            .iter()
            .all(|(left, right)| (*left == "Sun" || *right == "Sun")
                && (*left == "Mars" || *right == "Mars")),
        "subset filters: {pairs:?}"
    );
    let outcome = run_store(
        "call MundaneAspectFactory.from_iso_range --param start_date=2026-01-01 --param end_date=2026-04-01 --param aspects=conjunction -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "aspects: {}", outcome.stderr);
    let subset: serde_json::Value = serde_json::from_str(&outcome.stdout).expect("json payload");
    let kinds: Vec<&str> = subset
        .get("aspects")
        .and_then(serde_json::Value::as_array)
        .expect("aspects")
        .iter()
        .filter_map(|event| event.get("aspect").and_then(serde_json::Value::as_str))
        .collect();
    assert!(!kinds.is_empty(), "subset finds conjunctions");
    assert!(
        kinds.iter().all(|name| *name == "conjunction"),
        "subset filters: {kinds:?}"
    );
    // Event times are zodiac-independent (like the pin): the sidereal
    // run keeps the instants and only shifts the longitudes/signs,
    // like `sky mundane`.
    let outcome = run_store(
        "call MundaneAspectFactory.from_iso_range --param start_date=2026-01-01 --param end_date=2026-04-01 --param zodiac_type=Sidereal --param sidereal_mode=LAHIRI -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "sidereal: {}", outcome.stderr);
    let sidereal: serde_json::Value = serde_json::from_str(&outcome.stdout).expect("json payload");
    fn instants(payload: &serde_json::Value) -> Vec<String> {
        payload
            .get("aspects")
            .and_then(serde_json::Value::as_array)
            .expect("aspects")
            .iter()
            .filter_map(|event| event.get("julian_day").map(|jd| jd.to_string()))
            .collect()
    }
    assert_eq!(
        instants(&sidereal),
        instants(&tropical),
        "sidereal keeps the zodiac-independent instants"
    );
    assert_ne!(sidereal, tropical, "sidereal shifts longitudes/signs");
    let outcome = run_store(
        "call MundaneAspectFactory.from_iso_range --param start_date=2026-01-01 --param end_date=2026-04-01 -f xml",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "xml refusal");
    assert!(
        outcome
            .stderr
            .contains("Unsupported model type: MundaneAspectsCollectionModel"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call MundaneAspectFactory.from_julian_day --param start_jd=2461000.0 --param end_jd=2461100.0 -f svg",
        &store,
    );
    assert_eq!(outcome.code, EXIT_KERYKEION, "svg refusal");
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn call_mundane_refusals_keep_exit_roles() {
    // Missing required bounds, a `-s` on the subject-free searches, an
    // unknown point/aspect/parameter and zodiac refusals keep their distinct
    // roles. A malformed ISO bound raises KerykeionException (exit 5).
    let store = test_store();
    let outcome = run_store(
        "call MundaneAspectFactory.from_iso_range --param end_date=2026-04-01",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "missing start_date");
    assert!(outcome.stdout.is_empty());
    assert_eq!(
        outcome.stderr,
        "kerykeion: error: MundaneAspectFactory.from_iso_range() missing 1 required positional argument: 'start_date'\n"
    );
    let outcome = run_store(
        "call MundaneAspectFactory.from_julian_day --param start_jd=2461000.0",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "missing end_jd");
    assert!(outcome.stdout.is_empty());
    assert_eq!(
        outcome.stderr,
        "kerykeion: error: MundaneAspectFactory.from_julian_day() missing 1 required positional argument: 'end_jd'\n"
    );
    let outcome = run_store(
        "call MundaneAspectFactory.from_iso_range --param start_date=2026-01-01 --param end_date=2026-04-01 -s ada",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "no -s");
    assert!(
        outcome.stderr.contains("has no subject parameter"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call MundaneAspectFactory.from_iso_range --param start_date=2026-01-01 --param end_date=2026-04-01 --param points=Bogus",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "unknown point");
    assert!(
        outcome.stderr.contains("Unknown points: Bogus"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call MundaneAspectFactory.from_iso_range --param start_date=2026-01-01 --param end_date=2026-04-01 --param aspects=Bogus",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "unknown aspect");
    assert!(
        outcome.stderr.contains("Unknown aspects: Bogus"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call MundaneAspectFactory.from_iso_range --param start_date=not-a-date --param end_date=2026-04-01",
        &store,
    );
    assert_eq!(outcome.code, EXIT_KERYKEION, "bad iso");
    assert!(
        outcome
            .stderr
            .contains("Invalid ISO date/datetime for mundane aspect range"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call MundaneAspectFactory.from_iso_range --param start_date=2026-01-01 --param end_date=2026-04-01 --param bogus=1",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "unknown param");
    assert!(
        outcome
            .stderr
            .contains("(known: aspects, end_date, points, sidereal_mode, start_date, zodiac_type)"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call MundaneAspectFactory.from_iso_range --param start_date=2026-01-01 --param end_date=2026-04-01 --param zodiac_type=Sidereal --param sidereal_mode=USER",
        &store,
    );
    assert_eq!(outcome.code, EXIT_KERYKEION, "USER mode");
    assert!(
        outcome
            .stderr
            .contains("MundaneAspectFactory does not accept"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call MundaneAspectFactory.from_iso_range --param start_date=2026-01-01 --param end_date=2026-04-01 --param zodiac_type=Sidereal",
        &store,
    );
    assert_eq!(outcome.code, EXIT_KERYKEION, "mode required");
    assert!(
        outcome.stderr.contains("sidereal_mode is required"),
        "{}",
        outcome.stderr
    );
    // Missing bindings precede method configuration and output selection.
    for (target, parameters, missing) in [
        (
            "MundaneAspectFactory.from_iso_range",
            "",
            "2 required positional arguments: 'start_date' and 'end_date'",
        ),
        (
            "MundaneAspectFactory.from_julian_day",
            "",
            "2 required positional arguments: 'start_jd' and 'end_jd'",
        ),
        (
            "MundaneAspectFactory.from_iso_range",
            " --param zodiac_type=Sidereal",
            "2 required positional arguments: 'start_date' and 'end_date'",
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
fn call_phenomena_matches_sky_phenomena() {
    // The phenomena pair runs on the same factory over the same
    // backend: `from_subject` matches `sky phenomena` byte-for-byte
    // (text/JSON, defaults and planets subset), and `from_julian_day`
    // over the payload's own moment replays the same phenomena with
    // the pinned empty `iso_datetime` (like the pin).
    let store = test_store();
    write_recipe(&store, "ada", &rome_recipe());
    let called = run_store(
        "call PlanetaryPhenomenaFactory.from_subject -s ada -f json",
        &store,
    );
    assert_eq!(called.code, EXIT_OK, "call: {}", called.stderr);
    let direct = run_store("sky phenomena -s ada -f json", &store);
    assert_eq!(direct.code, EXIT_OK, "sky: {}", direct.stderr);
    assert_eq!(called.stdout, direct.stdout, "call matches sky");
    let called = run_store(
        "call PlanetaryPhenomenaFactory.from_subject -s ada -f text",
        &store,
    );
    let direct = run_store("sky phenomena -s ada -f text", &store);
    assert_eq!(called.code, EXIT_OK, "call text: {}", called.stderr);
    assert_eq!(direct.code, EXIT_OK, "sky text: {}", direct.stderr);
    assert_eq!(called.stdout, direct.stdout, "text matches too");
    // A planets subset filters on both spellings (the pinned `planets`
    // name, CSV over `--param`, repeatable/CSV over `--planets`).
    let called = run_store(
        "call PlanetaryPhenomenaFactory.from_subject -s ada --param planets=Mars,Venus -f json",
        &store,
    );
    assert_eq!(called.code, EXIT_OK, "subset: {}", called.stderr);
    let direct = run_store("sky phenomena -s ada --planets Mars,Venus -f json", &store);
    assert_eq!(direct.code, EXIT_OK, "sky subset: {}", direct.stderr);
    assert_eq!(called.stdout, direct.stdout, "subset matches sky");
    let subset: serde_json::Value = serde_json::from_str(&called.stdout).expect("json payload");
    let names: Vec<&str> = subset
        .get("phenomena")
        .and_then(serde_json::Value::as_array)
        .expect("phenomena")
        .iter()
        .filter_map(|item| item.get("name").and_then(serde_json::Value::as_str))
        .collect();
    assert_eq!(names, vec!["Venus", "Mars"], "subset filters: {names:?}");
    // The Julian-day search over the payload's own moment replays the
    // same bodies with the pinned empty `iso_datetime`.
    let julian_day = subset
        .get("julian_day")
        .and_then(serde_json::Value::as_f64)
        .expect("julian_day");
    let outcome = run_store(
        &format!(
            "call PlanetaryPhenomenaFactory.from_julian_day --param julian_day={julian_day} --param planets=Mars,Venus -f json"
        ),
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "jd: {}", outcome.stderr);
    let replayed: serde_json::Value = serde_json::from_str(&outcome.stdout).expect("json payload");
    assert_eq!(
        replayed.get("phenomena").expect("phenomena"),
        subset.get("phenomena").expect("phenomena"),
        "jd search replays the subject moment"
    );
    assert_eq!(
        replayed.get("iso_datetime").expect("iso"),
        &serde_json::Value::String(String::new()),
        "jd search carries no clock"
    );
    // xml/svg name the pinned refusals (exit 4/5).
    let outcome = run_store(
        "call PlanetaryPhenomenaFactory.from_subject -s ada -f xml",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "xml refusal");
    assert!(
        outcome
            .stderr
            .contains("Unsupported model type: PlanetaryPhenomenaCollectionModel"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call PlanetaryPhenomenaFactory.from_julian_day --param julian_day=2448087.85 -f svg",
        &store,
    );
    assert_eq!(outcome.code, EXIT_KERYKEION, "svg refusal");
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn call_phenomena_refusals_keep_exit_roles() {
    // A missing Julian day, a missing `-s`, a `-s` on the subject-free
    // search, an unknown planet, a thresholds model document, an
    // unknown `--param` and a non-finite day are invalid input.
    let store = test_store();
    write_recipe(&store, "ada", &rome_recipe());
    let outcome = run_store(
        "call PlanetaryPhenomenaFactory.from_julian_day -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "missing julian_day");
    assert!(outcome.stdout.is_empty());
    assert_eq!(
        outcome.stderr,
        "kerykeion: error: PlanetaryPhenomenaFactory.from_julian_day() missing 1 required positional argument: 'julian_day'\n"
    );
    let outcome = run_store(
        "call PlanetaryPhenomenaFactory.from_subject -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "missing -s");
    assert!(outcome.stdout.is_empty());
    assert_eq!(
        outcome.stderr,
        "kerykeion: error: PlanetaryPhenomenaFactory.from_subject() missing 1 required positional argument: 'subject'\n"
    );
    let outcome = run_store(
        "call PlanetaryPhenomenaFactory.from_julian_day --param julian_day=2448087.85 -s ada",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "no -s");
    assert!(
        outcome.stderr.contains("has no subject parameter"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call PlanetaryPhenomenaFactory.from_subject -s ada --param planets=Bogus",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "unknown planet");
    assert!(
        outcome.stderr.contains("Unknown planets: Bogus"),
        "{}",
        outcome.stderr
    );
    let thresholds = store.join("thresholds.json");
    std::fs::write(
        &thresholds,
        r#"{"cazimi_deg": 0.2, "combust_deg": 8.0, "under_beams_deg": 16.0}"#,
    )
    .expect("thresholds fixture");
    let outcome = run_store(
        &format!(
            "call PlanetaryPhenomenaFactory.from_subject -s ada --param solar_phase_thresholds={} -f json",
            thresholds.display()
        ),
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "thresholds doc: {}", outcome.stderr);
    let payload: serde_json::Value =
        serde_json::from_str(&outcome.stdout).expect("phenomena payload");
    assert_eq!(
        payload
            .get("solar_phase_thresholds")
            .and_then(|cutoffs| cutoffs.get("cazimi_deg"))
            .and_then(|value| value.as_f64()),
        Some(0.2),
        "{}",
        outcome.stdout
    );
    // A document that fails the pinned validation is invalid input
    // naming the model, like the pin's model error.
    let bad_cutoffs = store.join("bad-cutoffs.json");
    std::fs::write(
        &bad_cutoffs,
        r#"{"cazimi_deg": 9.0, "combust_deg": 8.0, "under_beams_deg": 16.0}"#,
    )
    .expect("bad cutoffs fixture");
    let outcome = run_store(
        &format!(
            "call PlanetaryPhenomenaFactory.from_subject -s ada --param solar_phase_thresholds={} -f json",
            bad_cutoffs.display()
        ),
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "bad cutoffs");
    assert!(
        outcome.stderr.contains("must widen outwards"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call PlanetaryPhenomenaFactory.from_julian_day --param julian_day=2448087.85 --param bogus=1",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "unknown param");
    assert!(
        outcome
            .stderr
            .contains("(known: julian_day, planets, solar_phase_thresholds)"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call PlanetaryPhenomenaFactory.from_julian_day --param julian_day=nan",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "non-finite day");
    assert!(
        outcome.stderr.contains("must be a finite number"),
        "{}",
        outcome.stderr
    );
    // Missing bindings precede method configuration and output selection.
    for (target, parameters, missing) in [
        (
            "PlanetaryPhenomenaFactory.from_julian_day",
            "",
            "1 required positional argument: 'julian_day'",
        ),
        (
            "PlanetaryPhenomenaFactory.from_subject",
            "",
            "1 required positional argument: 'subject'",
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
fn call_moon_matches_analysis_moon() {
    // The moon subject-factory mirror runs on the same factory over the
    // same backend: `from_subject` matches `moon` byte-for-byte
    // (text/JSON/xml, defaults and location flags); xml renders through
    // the pinned `to_context` here because the overview IS a supported
    // context type (unlike every other wired `call` model).
    let store = test_store();
    write_recipe(&store, "ada", &rome_recipe());
    let called = run_store(
        "call MoonPhaseDetailsFactory.from_subject -s ada -f json",
        &store,
    );
    assert_eq!(called.code, EXIT_OK, "call: {}", called.stderr);
    let direct = run_store("moon -s ada -f json", &store);
    assert_eq!(direct.code, EXIT_OK, "moon: {}", direct.stderr);
    assert_eq!(called.stdout, direct.stdout, "call matches moon");
    let called = run_store(
        "call MoonPhaseDetailsFactory.from_subject -s ada -f text",
        &store,
    );
    let direct = run_store("moon -s ada -f text", &store);
    assert_eq!(called.code, EXIT_OK, "call text: {}", called.stderr);
    assert_eq!(direct.code, EXIT_OK, "moon text: {}", direct.stderr);
    assert_eq!(called.stdout, direct.stdout, "text matches too");
    let called = run_store(
        "call MoonPhaseDetailsFactory.from_subject -s ada -f xml",
        &store,
    );
    let direct = run_store("moon -s ada -f xml", &store);
    assert_eq!(called.code, EXIT_OK, "call xml: {}", called.stderr);
    assert_eq!(direct.code, EXIT_OK, "moon xml: {}", direct.stderr);
    assert_eq!(called.stdout, direct.stdout, "xml matches too");
    // The location flags travel too (pinned `using_default_location`
    // / `location_precision` names over `--param`, matched flags over
    // `moon`).
    let called = run_store(
        "call MoonPhaseDetailsFactory.from_subject -s ada --param using_default_location=true --param location_precision=2 -f json",
        &store,
    );
    assert_eq!(called.code, EXIT_OK, "flags: {}", called.stderr);
    let direct = run_store(
        "moon -s ada --using-default-location --location-precision 2 -f json",
        &store,
    );
    assert_eq!(direct.code, EXIT_OK, "moon flags: {}", direct.stderr);
    assert_eq!(called.stdout, direct.stdout, "flags match moon");
    let flagged: serde_json::Value = serde_json::from_str(&called.stdout).expect("json payload");
    assert_eq!(
        flagged
            .get("location")
            .and_then(|location| location.get("using_default_location")),
        Some(&serde_json::Value::Bool(true)),
        "flag annotates the location block"
    );
    assert_eq!(
        flagged
            .get("location")
            .and_then(|location| location.get("precision")),
        Some(&serde_json::Value::Number(2.into())),
        "precision annotates the location block"
    );
    // `svg` names the pinned chart-model refusal (exit 5).
    let outcome = run_store(
        "call MoonPhaseDetailsFactory.from_subject -s ada -f svg",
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
fn call_moon_refusals_keep_exit_roles() {
    // A missing `-s`, a `-S` on the single-subject target, an unknown
    // `--param` and a non-integer precision are invalid input.
    let store = test_store();
    write_recipe(&store, "ada", &rome_recipe());
    let outcome = run_store("call MoonPhaseDetailsFactory.from_subject -f json", &store);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "missing -s");
    assert!(
        outcome
            .stderr
            .contains("MoonPhaseDetailsFactory.from_subject() missing 1 required positional argument: 'subject'"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call MoonPhaseDetailsFactory.from_subject -s ada -S bob",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "no -S");
    assert!(
        outcome.stderr.contains("-S is not used here"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call MoonPhaseDetailsFactory.from_subject -s ada --param bogus=1",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "unknown param");
    assert!(
        outcome
            .stderr
            .contains("(known: location_precision, subject, using_default_location)"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call MoonPhaseDetailsFactory.from_subject -s ada --param location_precision=many",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "bad precision");
    assert!(
        outcome.stderr.contains("invalid literal for int()"),
        "{}",
        outcome.stderr
    );
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn call_sun_times_and_hours_invoke_without_profiles() {
    // The sun-times/planetary-hours pair takes no subject slot: the
    // civil date (plus the clock time for the hours) at a location runs
    // on `--param` values alone over the temporary backend, matching
    // `sky sun-times` / `sky hours` byte-for-byte, with the pinned
    // xml/svg refusals and exit roles.
    let store = test_store();
    let outcome = run_store(
        "call SunTimesFactory.from_date --param year=2024 --param month=6 --param day=1 --param latitude=41.9 --param longitude=12.5 --param tz_str=Europe/Rome -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "sun-times: {}", outcome.stderr);
    let payload: serde_json::Value = serde_json::from_str(&outcome.stdout).expect("json payload");
    assert!(
        payload.get("sunrise").is_some() && payload.get("sunset").is_some(),
        "{}",
        outcome.stdout
    );
    let direct = run_store(
        "sky sun-times --lat 41.9 --lng 12.5 --tz Europe/Rome --from 2024-06-01 -f json",
        &store,
    );
    assert_eq!(direct.code, EXIT_OK, "sky: {}", direct.stderr);
    assert_eq!(outcome.stdout, direct.stdout, "call matches sky");
    let outcome = run_store(
        "call PlanetaryHoursFactory.from_datetime --param year=2024 --param month=6 --param day=1 --param hour=10 --param minute=30 --param latitude=41.9 --param longitude=12.5 --param tz_str=Europe/Rome -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "hours: {}", outcome.stderr);
    let payload: serde_json::Value = serde_json::from_str(&outcome.stdout).expect("json payload");
    assert!(
        payload.get("day_ruler").is_some() && payload.get("current_ruler").is_some(),
        "{}",
        outcome.stdout
    );
    assert_eq!(
        payload
            .get("hours")
            .and_then(serde_json::Value::as_array)
            .map(Vec::len),
        Some(24),
        "{}",
        outcome.stdout
    );
    let direct = run_store(
        "sky hours --lat 41.9 --lng 12.5 --tz Europe/Rome --from 2024-06-01T10:30 -f json",
        &store,
    );
    assert_eq!(direct.code, EXIT_OK, "sky hours: {}", direct.stderr);
    assert_eq!(outcome.stdout, direct.stdout, "call matches sky");
    // Text matches too; the default minute (`0`) travels like the pin.
    let outcome = run_store(
        "call PlanetaryHoursFactory.from_datetime --param year=2024 --param month=6 --param day=1 --param hour=10 --param latitude=41.9 --param longitude=12.5 --param tz_str=Europe/Rome -f text",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "default minute: {}", outcome.stderr);
    let direct = run_store(
        "sky hours --lat 41.9 --lng 12.5 --tz Europe/Rome --from 2024-06-01T10:00 -f text",
        &store,
    );
    assert_eq!(direct.code, EXIT_OK, "sky text: {}", direct.stderr);
    assert_eq!(outcome.stdout, direct.stdout, "text matches too");
    let outcome = run_store(
        "call SunTimesFactory.from_date --param year=2024 --param month=6 --param day=1 --param latitude=41.9 --param longitude=12.5 --param tz_str=Europe/Rome -f xml",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "xml refusal");
    assert!(
        outcome
            .stderr
            .contains("Unsupported model type: SunTimesModel"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call PlanetaryHoursFactory.from_datetime --param year=2024 --param month=6 --param day=1 --param hour=10 --param latitude=41.9 --param longitude=12.5 --param tz_str=Europe/Rome -f svg",
        &store,
    );
    assert_eq!(outcome.code, EXIT_KERYKEION, "svg refusal");
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn call_sun_times_refusals_keep_exit_roles() {
    // Missing required date/place values, a `-s` on the subject-free
    // searches, a non-integer year, an unknown `--param` and the pinned
    // factory range texts are invalid input.
    let store = test_store();
    let outcome = run_store(
        "call SunTimesFactory.from_date --param month=6 --param day=1 --param latitude=41.9 --param longitude=12.5 --param tz_str=Europe/Rome",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "missing year");
    assert!(
        outcome
            .stderr
            .contains("SunTimesFactory.from_date() missing 1 required positional argument: 'year'"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call SunTimesFactory.from_date --param year=many --param month=6 --param day=1 --param latitude=41.9 --param longitude=12.5 --param tz_str=Europe/Rome",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "bad year");
    assert!(
        outcome.stderr.contains("invalid literal for int()"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call SunTimesFactory.from_date --param year=2024 --param month=6 --param day=1 --param latitude=41.9 --param longitude=12.5 --param tz_str=Europe/Rome -s ada",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "no -s");
    assert!(
        outcome.stderr.contains("has no subject parameter"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call SunTimesFactory.from_date --param year=2024 --param month=6 --param day=1 --param latitude=41.9 --param longitude=12.5 --param tz_str=Europe/Rome --param bogus=1",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "unknown param");
    assert!(
        outcome
            .stderr
            .contains("(known: day, latitude, longitude, month, tz_str, year)"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call SunTimesFactory.from_date --param year=2024 --param month=6 --param day=1 --param latitude=91.0 --param longitude=12.5 --param tz_str=Europe/Rome",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "bad latitude");
    assert!(
        outcome.stderr.contains("Latitude 91 is out of range"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call PlanetaryHoursFactory.from_datetime --param year=2024 --param month=6 --param day=1 --param latitude=41.9 --param longitude=12.5 --param tz_str=Europe/Rome",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "missing hour");
    assert!(
        outcome.stderr.contains(
            "PlanetaryHoursFactory.from_datetime() missing 1 required positional argument: 'hour'"
        ),
        "{}",
        outcome.stderr
    );
    // Actual signature groups bind before body options and output format.
    for (target, parameters, missing) in [
        (
            "SunTimesFactory.from_date",
            "",
            "3 required positional arguments: 'year', 'month', and 'day'",
        ),
        (
            "SunTimesFactory.from_date",
            " --param year=2024 --param month=6 --param day=1",
            "3 required keyword-only arguments: 'latitude', 'longitude', and 'tz_str'",
        ),
        (
            "PlanetaryHoursFactory.from_datetime",
            "",
            "4 required positional arguments: 'year', 'month', 'day', and 'hour'",
        ),
        (
            "PlanetaryHoursFactory.from_datetime",
            " --param year=2024 --param month=6 --param day=1 --param hour=10",
            "3 required keyword-only arguments: 'latitude', 'longitude', and 'tz_str'",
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
    let coerced_first = run_store(
        "--traceback call SunTimesFactory.from_date --param year=many -f wat",
        &store,
    );
    assert_eq!(coerced_first.code, EXIT_INVALID_INPUT);
    assert!(coerced_first.stdout.is_empty());
    assert!(coerced_first.stderr.contains("invalid literal for int()"));
    assert!(!coerced_first.stderr.contains("missing"));
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn call_voc_targets_invoke_without_profiles() {
    // The void-of-course pair takes no subject slot: the civil moment
    // (plus the clock zone) and the ISO range run on `--param` values
    // alone over the temporary backend, matching `sky voc` byte-for-byte,
    // with the pinned xml/svg refusals and exit roles.
    let store = test_store();
    let outcome = run_store(
        "call VoidOfCourseMoonFactory.from_datetime --param year=2024 --param month=6 --param day=1 --param hour=9 --param tz_str=Europe/Rome -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "voc moment: {}", outcome.stderr);
    let payload: serde_json::Value = serde_json::from_str(&outcome.stdout).expect("json payload");
    assert!(
        payload.get("moon_sign").is_some() && payload.get("is_void_of_course").is_some(),
        "{}",
        outcome.stdout
    );
    let direct = run_store(
        "sky voc --tz Europe/Rome --from 2024-06-01T09:00 -f json",
        &store,
    );
    assert_eq!(direct.code, EXIT_OK, "sky: {}", direct.stderr);
    assert_eq!(outcome.stdout, direct.stdout, "call matches sky");
    // Text matches too; the default minute (`0`) travels like the pin.
    let outcome = run_store(
        "call VoidOfCourseMoonFactory.from_datetime --param year=2024 --param month=6 --param day=1 --param hour=9 --param tz_str=Europe/Rome -f text",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "default minute: {}", outcome.stderr);
    let direct = run_store(
        "sky voc --tz Europe/Rome --from 2024-06-01T09:00 -f text",
        &store,
    );
    assert_eq!(direct.code, EXIT_OK, "sky text: {}", direct.stderr);
    assert_eq!(outcome.stdout, direct.stdout, "text matches too");
    // The range search matches on defaults and under a sidereal zodiac.
    let outcome = run_store(
        "call VoidOfCourseMoonFactory.from_iso_range --param start_date=2026-01-01 --param end_date=2026-02-01 -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "voc range: {}", outcome.stderr);
    assert!(outcome.stdout.contains("\"windows\""), "{}", outcome.stdout);
    let direct = run_store("sky voc --from 2026-01-01 --to 2026-02-01 -f json", &store);
    assert_eq!(direct.code, EXIT_OK, "sky range: {}", direct.stderr);
    assert_eq!(outcome.stdout, direct.stdout, "range matches sky");
    let outcome = run_store(
        "call VoidOfCourseMoonFactory.from_iso_range --param start_date=2026-01-01 --param end_date=2026-02-01 --param zodiac_type=Sidereal --param sidereal_mode=LAHIRI -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "sidereal: {}", outcome.stderr);
    let direct = run_store(
        "sky voc --from 2026-01-01 --to 2026-02-01 --zodiac Sidereal --sidereal-mode LAHIRI -f json",
        &store,
    );
    assert_eq!(direct.code, EXIT_OK, "sky sidereal: {}", direct.stderr);
    assert_eq!(outcome.stdout, direct.stdout, "sidereal matches too");
    let outcome = run_store(
        "call VoidOfCourseMoonFactory.from_datetime --param year=2024 --param month=6 --param day=1 --param hour=9 --param tz_str=Europe/Rome -f xml",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "xml refusal");
    assert!(
        outcome
            .stderr
            .contains("Unsupported model type: VoidOfCourseMoonModel"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call VoidOfCourseMoonFactory.from_iso_range --param start_date=2026-01-01 --param end_date=2026-02-01 -f svg",
        &store,
    );
    assert_eq!(outcome.code, EXIT_KERYKEION, "svg refusal");
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn call_voc_refusals_keep_exit_roles() {
    // Missing required moment/range values, a `-s` on the subject-free
    // searches, a non-integer year, unknown parameters and zodiac refusals
    // keep their roles. A malformed ISO bound raises KerykeionException (exit 5).
    let store = test_store();
    let outcome = run_store(
        "call VoidOfCourseMoonFactory.from_datetime --param month=6 --param day=1 --param hour=9 --param tz_str=Europe/Rome",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "missing year");
    assert!(
        outcome.stderr.contains(
            "VoidOfCourseMoonFactory.from_datetime() missing 1 required positional argument: 'year'"
        ),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call VoidOfCourseMoonFactory.from_datetime --param year=many --param month=6 --param day=1 --param hour=9 --param tz_str=Europe/Rome",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "bad year");
    assert!(
        outcome.stderr.contains("invalid literal for int()"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call VoidOfCourseMoonFactory.from_iso_range --param end_date=2026-02-01",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "missing start");
    assert!(
        outcome
            .stderr
            .contains("VoidOfCourseMoonFactory.from_iso_range() missing 1 required positional argument: 'start_date'"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call VoidOfCourseMoonFactory.from_datetime --param year=2024 --param month=6 --param day=1 --param hour=9 --param tz_str=Europe/Rome -s ada",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "no -s");
    assert!(
        outcome.stderr.contains("has no subject parameter"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call VoidOfCourseMoonFactory.from_datetime --param year=2024 --param month=6 --param day=1 --param hour=9 --param tz_str=Europe/Rome --param bogus=1",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT, "unknown param");
    assert!(
        outcome.stderr.contains(
            "(known: day, hour, minute, month, sidereal_mode, tz_str, year, zodiac_type)"
        ),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call VoidOfCourseMoonFactory.from_iso_range --param start_date=not-a-date --param end_date=2026-02-01",
        &store,
    );
    assert_eq!(outcome.code, EXIT_KERYKEION, "bad iso");
    assert!(
        outcome
            .stderr
            .contains("Invalid ISO date/datetime for void-of-course range"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call VoidOfCourseMoonFactory.from_datetime --param year=2024 --param month=6 --param day=1 --param hour=9 --param tz_str=Europe/Rome --param zodiac_type=Sidereal",
        &store,
    );
    assert_eq!(outcome.code, EXIT_KERYKEION, "mode required");
    assert!(
        outcome.stderr.contains("sidereal_mode is required"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call VoidOfCourseMoonFactory.from_iso_range --param start_date=2026-01-01 --param end_date=2026-02-01 --param zodiac_type=Sidereal --param sidereal_mode=USER",
        &store,
    );
    assert_eq!(outcome.code, EXIT_KERYKEION, "USER mode");
    assert!(
        outcome
            .stderr
            .contains("VoidOfCourseMoonFactory does not accept"),
        "{}",
        outcome.stderr
    );
    // Actual signature groups bind before body options and output format.
    for (target, parameters, missing) in [
        (
            "VoidOfCourseMoonFactory.from_datetime",
            "",
            "4 required positional arguments: 'year', 'month', 'day', and 'hour'",
        ),
        (
            "VoidOfCourseMoonFactory.from_datetime",
            " --param year=2024 --param month=6 --param day=1 --param hour=9",
            "1 required keyword-only argument: 'tz_str'",
        ),
        (
            "VoidOfCourseMoonFactory.from_iso_range",
            " --param zodiac_type=Sidereal",
            "2 required positional arguments: 'start_date' and 'end_date'",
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
