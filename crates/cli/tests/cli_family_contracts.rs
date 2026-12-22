//! CLI command family validation and registry contracts.

use kerykeion_cli::call::cli::{CliCommand, CliRoute, CommandGroup, route_segments};
use kerykeion_cli::call::cli_analysis::{
    check_axis_orb_limit, check_declination_exclusions, check_ecliptic_orb, parse_custom_weights,
    resolve_dominants_method, resolve_use_only_major,
};
use kerykeion_cli::call::cli_call::{CallFlags, CallPlan, ResolvedShape, plan_call};
use kerykeion_cli::call::cli_hints::{
    calculate_ratio, close_matches, info_literal_hint, literal_choice_error, literal_choice_hint,
    profile_not_found_message, profile_suggestions, sidereal_hint,
};
use kerykeion_cli::call::cli_info::{MethodTable, method_table};
use kerykeion_cli::call::cli_signatures::CliParamDefault;
use kerykeion_cli::call::cli_targets::resolve_target;
use kerykeion_cli::call::cli_technique::{
    check_directions_aspects, check_heliacal_moment, check_heliacal_place, check_relocate_place,
    check_solar_arc_targets, check_zr_levels, parse_acg_lat_range,
};
use kerykeion_core::foundation::error::KerykeionError;

fn check_error<T: std::fmt::Debug>(result: Result<T, KerykeionError>, expected: &str) {
    assert_eq!(
        result.unwrap_err(),
        KerykeionError::InvalidConfiguration(expected.into())
    );
}

#[test]
fn argv_routes_publish_the_group_menu_invocations_and_narrative() {
    assert_eq!(route_segments::<[&str; 0], _>([]), Ok(CliRoute::RootHelp));
    let CliRoute::GroupHelp(group) = route_segments(["technique"]).unwrap() else {
        panic!("expected group help");
    };
    assert_eq!(group, CommandGroup::Technique);
    let leaf = CliCommand::Profections;
    assert_eq!(
        route_segments(["technique", "profections"]),
        Ok(CliRoute::Command(leaf))
    );
    assert_eq!(leaf.invocation(), "kerykeion technique profections");
    assert_eq!(CliCommand::Natal.invocation(), "kerykeion natal");
    assert_eq!(
        CliCommand::Aspects.description(),
        "Aspects within a chart, or between two (-S).\n\nDeclination aspects take a single ``--orb`` and have no per-aspect table\nor axis rule, so ``--aspects`` and ``--axis-orb-limit`` are rejected there."
    );
    assert_eq!(leaf.description(), leaf.summary());
}

#[test]
fn analysis_arguments_preserve_exclusion_precedence_weights_and_optional_controls() {
    check_error(
        check_declination_exclusions(Some(&[]), Some(1.0)),
        "--aspects does not apply to declination aspects; they use a single --orb and have no per-aspect table.",
    );
    check_error(
        check_declination_exclusions(None, Some(1.0)),
        "--axis-orb-limit does not apply to declination aspects; they use a single --orb and have no per-aspect table.",
    );
    assert_eq!(check_declination_exclusions(None, None), Ok(()));
    check_error(
        check_ecliptic_orb(Some(0.0)),
        "--orb applies to --declinations; for ecliptic aspects give the orb per aspect, e.g. --aspects trine:6.",
    );
    assert_eq!(check_ecliptic_orb(None), Ok(()));
    assert_eq!(check_axis_orb_limit(None), Ok(None));
    assert_eq!(check_axis_orb_limit(Some(2.125)), Ok(Some(2.125)));
    check_error(
        check_axis_orb_limit(Some(-0.0)),
        "--axis-orb-limit must be a positive number.",
    );
    assert_eq!(
        resolve_dominants_method(Some(" MODERN ")),
        Ok(Some("modern"))
    );
    assert_eq!(resolve_dominants_method(None), Ok(None));
    assert!(matches!(resolve_dominants_method(Some("???")),
        Err(KerykeionError::InvalidConfiguration(message)) if message.ends_with("got '???'")));
    let weights = parse_custom_weights(Some(r#"{"Sun":1.5,"Moon":-2}"#))
        .unwrap()
        .unwrap();
    assert_eq!(weights.len(), 2);
    assert_eq!(
        weights["Sun"].as_f64().unwrap().to_bits(),
        1.5_f64.to_bits()
    );
    assert_eq!(weights["Moon"].as_i64(), Some(-2));
    assert_eq!(parse_custom_weights(None), Ok(None));
    assert!(parse_custom_weights(Some("[]")).is_err());
    assert!(
        parse_custom_weights(Some("{"))
            .unwrap_err()
            .to_string()
            .contains("not valid JSON")
    );
    assert_eq!(
        [None, Some(false), Some(true)].map(resolve_use_only_major),
        [None, Some(true), Some(false)]
    );
}

#[test]
fn technique_arguments_keep_verbatim_guards_and_original_accepted_values() {
    assert_eq!(check_zr_levels(None), Ok(None));
    assert_eq!(check_zr_levels(Some(4)), Ok(Some(4)));
    assert_eq!(
        check_zr_levels(Some(5)),
        Err("--levels must be between 1 and 4")
    );
    assert_eq!(check_directions_aspects(Some(&["trine".into()])), Ok(()));
    assert!(
        matches!(check_directions_aspects(Some(&["zeta".into(), "alpha".into()])),
        Err(KerykeionError::InvalidConfiguration(text)) if text.ends_with("got ['zeta', 'alpha']."))
    );
    assert_eq!(parse_acg_lat_range(None), Ok(None));
    assert_eq!(
        parse_acg_lat_range(Some(" -20.5 , 60.125 ")),
        Ok(Some((-20.5, 60.125)))
    );
    check_error(
        parse_acg_lat_range(Some("1,,2")),
        "--lat-range needs 'min,max', got '1,,2'",
    );
    assert_eq!(check_heliacal_moment(true), Ok(()));
    assert_eq!(
        check_heliacal_moment(false),
        Err("the subject has no julian_day to search heliacal events from")
    );
    assert_eq!(check_heliacal_place(true), Ok(()));
    assert_eq!(
        check_heliacal_place(false),
        Err("heliacal search needs the subject's lat/lng")
    );
    assert_eq!(check_relocate_place(true), Ok(()));
    assert_eq!(
        check_relocate_place(false),
        Err("relocate needs --new-lat and --new-lng")
    );
    assert_eq!(check_solar_arc_targets(true), Ok(()));
    assert_eq!(
        check_solar_arc_targets(false),
        Err("solar-arc needs --target-year or --target-iso")
    );
}

#[test]
fn literal_and_profile_hints_keep_distance_order_and_exact_diagnostics() {
    assert_eq!(calculate_ratio(0, 0).to_bits(), 1.0_f64.to_bits());
    assert_eq!(calculate_ratio(3, 8).to_bits(), 0.75_f64.to_bits());
    assert_eq!(
        close_matches("appel", &["ape", "apple", "peach", "puppy"], 3, 0.6),
        ["apple", "ape"]
    );
    assert!(close_matches("appel", &["apple"], 0, 0.6).is_empty());
    assert_eq!(
        sidereal_hint("LAHIR", &["LAHIRI", "FAGAN_BRADLEY", "RAMAN"]),
        " Did you mean: LAHIRI?"
    );
    assert_eq!(
        info_literal_hint("Sidereal", &["SiderealMode", "HousesSystemIdentifier"]),
        " (did you mean 'SiderealMode'?)"
    );
    assert_eq!(info_literal_hint("zzz", &["SiderealMode"]), "");
    let choices = ["ptolemy", "naibod"];
    assert_eq!(
        literal_choice_hint("ptolem", &choices),
        " (did you mean 'ptolemy'?)"
    );
    assert_eq!(literal_choice_hint("zzz", &choices), "");
    assert_eq!(
        literal_choice_error("ptolem", &choices),
        "'ptolem' is not a valid choice; choose from ['ptolemy', 'naibod'] (did you mean 'ptolemy'?)"
    );
    assert_eq!(
        profile_suggestions("ada-nata", &["ada", "ada-natal", "bob"]),
        ["ada-natal", "ada"]
    );
    assert_eq!(
        profile_not_found_message("ada-nata", &["ada-natal"]),
        "No profile named 'ada-nata' and no such file. Did you mean: ada-natal?"
    );
    assert_eq!(
        profile_not_found_message("zzz", &[]),
        "No profile named 'zzz' and no such file."
    );
}

#[test]
fn call_targets_keep_declared_order_duplicate_parameters_and_invocation_spelling() {
    let resolved = resolve_target("ReportGenerator.generate_report").unwrap();
    assert_eq!(resolved.spec, "ReportGenerator.generate_report");
    assert_eq!(
        resolved.known_params(),
        [
            "model",
            "include_aspects",
            "max_aspects",
            "include_aspects",
            "max_aspects"
        ]
    );
    let shape = ResolvedShape {
        spec: "captured.function".into(),
        needs_instance: false,
        init: vec![],
        method: vec![],
    };
    let flags = CallFlags {
        target: Some("separately-read.function"),
        list: false,
        explain: false,
        first_profile: None,
        second_profile: None,
        params: &[],
    };
    let CallPlan::Invoke(invoked) = plan_call(Some(&shape), &flags).unwrap() else {
        panic!("expected invocation");
    };
    assert_eq!(invoked.spec, "captured.function");
}

#[test]
fn cli_parameter_defaults_distinguish_boolean_payload_from_requiredness() {
    let candidates = [
        CliParamDefault::Bool(true),
        CliParamDefault::Bool(false),
        CliParamDefault::Required,
        CliParamDefault::None,
    ];
    let projected = candidates.map(|default| match default {
        CliParamDefault::Bool(value) => ("boolean", Some(value)),
        CliParamDefault::Required => ("required", None),
        CliParamDefault::None => ("omitted", None),
        CliParamDefault::Int(_) => unreachable!(),
    });
    assert_eq!(
        projected,
        [
            ("boolean", Some(true)),
            ("boolean", Some(false)),
            ("required", None),
            ("omitted", None)
        ]
    );
    assert_ne!(CliParamDefault::Required, CliParamDefault::None);
}

struct RefusedMethodChoices;

impl MethodTable for RefusedMethodChoices {
    type Value = ();
    type Choices = ();
    type Error = u32;

    fn mapping(&self) -> Self::Value {}

    fn dominants(&self) -> Result<(), Self::Error> {
        Err(42)
    }

    fn fixed(&self, _: &[&str]) -> Result<(), Self::Error> {
        panic!("first choice service failed")
    }

    fn chart(&self, _: &str) -> Result<(), Self::Error> {
        panic!("first choice service failed")
    }

    fn variants(&self) -> Result<(), Self::Error> {
        panic!("first choice service failed")
    }

    fn insert(&self, _: &(), _: &'static str, _: ()) -> Result<(), Self::Error> {
        panic!("no choice was returned")
    }
}

#[test]
fn method_table_returns_its_original_error_before_later_services() {
    assert_eq!(method_table(&RefusedMethodChoices), Err(42_u32));
}
