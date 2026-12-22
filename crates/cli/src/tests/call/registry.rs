//! Callable target discovery, signature admission and parameter conversion.

use super::*;

#[test]
fn call_list_and_explain_need_no_profile() {
    let store = test_store();
    let outcome = run_store("call --list -f json", &store);
    assert_eq!(outcome.code, EXIT_OK, "list: {}", outcome.stderr);
    assert!(
        outcome.stdout.contains("\"ProfectionsFactory\""),
        "{}",
        outcome.stdout
    );
    assert!(
        outcome.stdout.contains("\"available_methods\""),
        "{}",
        outcome.stdout
    );
    // `--list` short-circuits before resolution: a bogus target is ignored.
    let outcome = run_store("call Bogus --list -f json", &store);
    assert_eq!(outcome.code, EXIT_OK, "list wins: {}", outcome.stderr);
    let outcome = run_store(
        "call ProfectionsFactory.from_subject --explain -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_OK, "explain: {}", outcome.stderr);
    assert!(outcome.stdout.contains("\"subject\""), "{}", outcome.stdout);
    assert!(
        outcome.stdout.contains("\"target_date\""),
        "{}",
        outcome.stdout
    );
    std::fs::remove_dir_all(&store).ok();
}

#[test]
fn call_rejects_bad_targets_params_and_slots() {
    let store = test_store();
    write_recipe(&store, "ada", &rome_recipe());
    let outcome = run_store("call -f json", &store);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome.stderr.contains("call needs a target"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store("call Nope.from_subject -s ada", &store);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(outcome.stderr.contains("'Nope'"), "{}", outcome.stderr);
    let outcome = run_store(
        "call ProfectionsFactory.from_subject -s ada --param dat=2025",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(outcome.stderr.contains("known:"), "{}", outcome.stderr);
    let outcome = run_store(
        "call ProfectionsFactory.from_subject -s ada --param years_before=many",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome.stderr.contains("invalid literal for int()"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store("call ProfectionsFactory.from_subject -s ada -S bob", &store);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome.stderr.contains("-S is not used here"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store("call ProfectionsFactory.from_subject", &store);
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome.stderr.contains(
            "ProfectionsFactory.from_subject() missing 1 required positional argument: 'subject'"
        ),
        "{}",
        outcome.stderr
    );
    let outcome = run_store(
        "call ChartDataFactory.create_composite_chart_data -f json",
        &store,
    );
    assert_eq!(outcome.code, EXIT_INVALID_INPUT);
    assert!(
        outcome.stderr.contains("ChartDataFactory.create_composite_chart_data() missing 1 required positional argument: 'composite_subject'"),
        "{}",
        outcome.stderr
    );
    let outcome = run_store("call --bogus", &store);
    assert_eq!(outcome.code, EXIT_USAGE);
    // Actual signature groups bind before body options and output format.
    for (target, parameters, missing) in [
        (
            "ProfectionsFactory.from_subject",
            "",
            "1 required positional argument: 'subject'",
        ),
        (
            "FirdariaFactory.from_subject",
            "",
            "1 required positional argument: 'subject'",
        ),
        (
            "MutualReceptionsFactory.from_subject",
            "",
            "1 required positional argument: 'subject'",
        ),
        (
            "HoraryIndicatorsFactory.from_subject",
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
fn call_float_and_pair_params_coerce_with_library_defaults() {
    // Pure coercion units for the technique-mirror invoke arms: absent
    // means the pinned library default, integers cast exactly, and the
    // wrong shape is invalid input (never a silent default).
    let empty: Vec<(String, CallArgValue)> = Vec::new();
    assert_eq!(
        call_float_or("S.m", &empty, "aspect_orb", 1.0).expect("default"),
        1.0
    );
    let int = vec![(
        "aspect_orb".to_owned(),
        CallArgValue::Param(CoercedValue::Int(2)),
    )];
    assert_eq!(
        call_float_or("S.m", &int, "aspect_orb", 1.0).expect("int casts"),
        2.0
    );
    let bad = vec![(
        "aspect_orb".to_owned(),
        CallArgValue::Param(CoercedValue::Bool(true)),
    )];
    assert!(call_float_or("S.m", &bad, "aspect_orb", 1.0).is_err());
    assert!(call_bool_or("S.m", &empty, "compute_aspects", true).expect("default"));
    assert!(
        call_lat_range_or("S.m", &empty, "lat_range", (-66.0, 66.0)).expect("default")
            == (-66.0, 66.0)
    );
    let pair = vec![(
        "lat_range".to_owned(),
        CallArgValue::Param(CoercedValue::Tuple(vec![
            CoercedValue::Int(-60),
            CoercedValue::Float(60.0),
        ])),
    )];
    assert!(
        call_lat_range_or("S.m", &pair, "lat_range", (-66.0, 66.0)).expect("pair") == (-60.0, 60.0)
    );
    let triple = vec![(
        "lat_range".to_owned(),
        CallArgValue::Param(CoercedValue::List(vec![])),
    )];
    assert!(call_lat_range_or("S.m", &triple, "lat_range", (-66.0, 66.0)).is_err());
    assert!(
        call_point_orb_adjustments("S.m", &empty, "point_orb_adjustments")
            .expect("absent")
            .is_none()
    );
}
