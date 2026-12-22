//! Validation conformance: subject-resolver checks match the pin.
//!
//! The reference (`validation/references/reference-cli-validation/cases.json`, dumped by
//! `tools/reference/dump_cli_validation_reference.py` by running the real pinned
//! `subject_resolver.py` functions with AST-extracted pinned data and no
//! backend) encodes the date/time grammars, the sidereal / perspective /
//! house canonicalisations (including the no-hint sidereal errors and the
//! `repr` quoting arm), the point/star preset-or-list rule, the
//! `--with` / `--without` feature names, the `--set` shape checks, the
//! place-group mutual exclusions with the online default and mode
//! resolution, and the moment requirements. This suite asserts
//! [`kerykeion_cli::call::cli_validation`] reproduces every case with zero allowances:
//! a changed message is a port defect, because the CLI maps these texts to
//! exit 4 verbatim. The preset tables additionally pin the four new
//! [`kerykeion_core::configuration::settings`] constants against the pinned `config_constants`.

use kerykeion_cli::call::cli_validation::{
    SubjectMode, calc_feature_param, check_city_place, check_coordinate_group,
    check_moment_requirements, check_online_offline, check_set_flag, parse_date, parse_time,
    resolve_fixed_stars, resolve_house_system, resolve_online, resolve_perspective, resolve_points,
    resolve_sidereal_mode, resolve_subject_mode,
};
use kerykeion_core::configuration::settings::{
    ALL_ACTIVE_POINTS, AXIAL_POINTS, BEHENIAN_FIXED_STARS, DEFAULT_ACTIVE_POINTS,
    DEFAULT_FIXED_STARS, LUNAR_NODES, MAIN_PLANETS, ROYAL_FIXED_STARS, TRADITIONAL_ACTIVE_POINTS,
    URANIAN_ACTIVE_POINTS, V5_DEFAULT_ACTIVE_POINTS,
};
use kerykeion_core::foundation::error::KerykeionError;
use kerykeion_core::foundation::points::AstrologicalPoint;
use kerykeion_core::foundation::systems::{HouseSystem, Perspective, SiderealMode};
use serde::Deserialize;
use std::collections::HashMap;

#[derive(Deserialize)]
struct Reference {
    tables: Tables,
    cases: Cases,
}

#[derive(Deserialize)]
struct Tables {
    sidereal_modes: Vec<String>,
    perspectives: Vec<String>,
    house_letters: Vec<String>,
    houses_by_name: HashMap<String, String>,
    calc_keys: HashMap<String, String>,
    point_presets: HashMap<String, Vec<String>>,
    star_presets: HashMap<String, Vec<String>>,
    profile_input_fields: Vec<String>,
}

#[derive(Deserialize)]
struct InOut {
    r#in: serde_json::Value,
    ok: Option<serde_json::Value>,
    err: Option<String>,
}

#[derive(Deserialize)]
struct SetShape {
    r#in: Vec<String>,
    err: Option<String>,
}

#[derive(Deserialize)]
struct MergeCase {
    flags: HashMap<String, serde_json::Value>,
    mode: Option<String>,
    online: Option<bool>,
    err: Option<String>,
}

#[derive(Deserialize)]
struct MomentCase {
    merged: HashMap<String, serde_json::Value>,
    err: Option<String>,
}

#[derive(Deserialize)]
struct Cases {
    parse_date: Vec<InOut>,
    parse_time: Vec<InOut>,
    resolve_sidereal_mode: Vec<InOut>,
    resolve_perspective: Vec<InOut>,
    resolve_house_system: Vec<InOut>,
    resolve_points: Vec<InOut>,
    resolve_fixed_stars: Vec<InOut>,
    calc_feature: Vec<InOut>,
    set_flag_shape: Vec<SetShape>,
    merge_exclusions: Vec<MergeCase>,
    merge_mode_online: Vec<MergeCase>,
    moment_requirements: Vec<MomentCase>,
}

fn load_reference() -> Reference {
    let text = include_str!("../../../validation/references/reference-cli-validation/cases.json");
    serde_json::from_str(text).expect("reference-cli-validation/cases.json parses")
}

/// The verbatim message of an [`KerykeionError::InvalidConfiguration`].
fn invalid_message<T>(result: Result<T, KerykeionError>) -> String {
    match result {
        Err(KerykeionError::InvalidConfiguration(message)) => message,
        Err(other) => panic!("expected InvalidConfiguration, got {other:?}"),
        Ok(_) => panic!("expected an error, got success"),
    }
}

fn opt_str(value: &serde_json::Value) -> Option<&str> {
    match value {
        serde_json::Value::Null => None,
        serde_json::Value::String(text) => Some(text.as_str()),
        other => panic!("expected string-or-null, got {other}"),
    }
}

#[test]
fn parse_date_matches_pin() {
    let reference = load_reference();
    assert!(!reference.cases.parse_date.is_empty());
    for case in &reference.cases.parse_date {
        let raw = case.r#in.as_str().expect("date input is a string");
        match (&case.ok, &case.err) {
            (Some(ok), None) => {
                let triple = ok.as_array().expect("date ok is a triple");
                let expected = (
                    triple[0].as_i64().expect("year"),
                    triple[1].as_u64().expect("month"),
                    triple[2].as_u64().expect("day"),
                );
                let (year, month, day) = parse_date(raw).expect("reference ok parses");
                assert_eq!(
                    (i64::from(year), u64::from(month), u64::from(day)),
                    expected,
                    "date {raw:?}"
                );
            }
            (None, Some(err)) => {
                assert_eq!(&invalid_message(parse_date(raw)), err, "date {raw:?}");
            }
            _ => panic!("case needs exactly one of ok/err: {}", case.r#in),
        }
    }
}

#[test]
fn parse_time_matches_pin() {
    let reference = load_reference();
    assert!(!reference.cases.parse_time.is_empty());
    for case in &reference.cases.parse_time {
        let raw = case.r#in.as_str().expect("time input is a string");
        match (&case.ok, &case.err) {
            (Some(ok), None) => {
                let triple = ok.as_array().expect("time ok is a triple");
                let expected = (
                    triple[0].as_u64().expect("hour"),
                    triple[1].as_u64().expect("minute"),
                    triple[2].as_u64().expect("seconds"),
                );
                let (hour, minute, seconds) = parse_time(raw).expect("reference ok parses");
                assert_eq!(
                    (u64::from(hour), u64::from(minute), u64::from(seconds)),
                    expected,
                    "time {raw:?}"
                );
            }
            (None, Some(err)) => {
                assert_eq!(&invalid_message(parse_time(raw)), err, "time {raw:?}");
            }
            _ => panic!("case needs exactly one of ok/err: {}", case.r#in),
        }
    }
}

#[test]
fn resolve_sidereal_mode_matches_pin() {
    let reference = load_reference();
    assert!(!reference.cases.resolve_sidereal_mode.is_empty());
    for case in &reference.cases.resolve_sidereal_mode {
        let raw = opt_str(&case.r#in);
        match (&case.ok, &case.err) {
            (Some(ok), None) => {
                let mode = resolve_sidereal_mode(raw).expect("reference ok resolves");
                match ok {
                    serde_json::Value::Null => assert_eq!(mode, None, "sidereal {raw:?}"),
                    serde_json::Value::String(name) => {
                        assert_eq!(
                            mode.map(|mode| mode.as_str()),
                            Some(name.as_str()),
                            "sidereal {raw:?}"
                        );
                    }
                    other => panic!("unexpected ok shape {other}"),
                }
            }
            (None, Some(err)) => {
                assert!(
                    !err.contains("Did you mean"),
                    "hint arm is out of scope: {raw:?}"
                );
                assert_eq!(
                    &invalid_message(resolve_sidereal_mode(raw)),
                    err,
                    "sidereal {raw:?}"
                );
            }
            (None, None) => {
                assert_eq!(raw, None, "null ok means None input");
                assert_eq!(resolve_sidereal_mode(None).expect("None resolves"), None);
            }
            _ => panic!("case needs exactly one of ok/err: {}", case.r#in),
        }
    }
}

#[test]
fn resolve_perspective_matches_pin() {
    let reference = load_reference();
    assert!(!reference.cases.resolve_perspective.is_empty());
    for case in &reference.cases.resolve_perspective {
        let raw = opt_str(&case.r#in);
        match (&case.ok, &case.err) {
            (Some(ok), None) => {
                let perspective = resolve_perspective(raw).expect("reference ok resolves");
                match ok {
                    serde_json::Value::Null => assert_eq!(perspective, None, "perspective {raw:?}"),
                    serde_json::Value::String(name) => {
                        assert_eq!(
                            perspective.map(|p| p.as_str()),
                            Some(name.as_str()),
                            "perspective {raw:?}"
                        );
                    }
                    other => panic!("unexpected ok shape {other}"),
                }
            }
            (None, Some(err)) => {
                assert_eq!(
                    &invalid_message(resolve_perspective(raw)),
                    err,
                    "perspective {raw:?}"
                );
            }
            (None, None) => {
                assert_eq!(raw, None, "null ok means None input");
                assert_eq!(resolve_perspective(None).expect("None resolves"), None);
            }
            _ => panic!("case needs exactly one of ok/err: {}", case.r#in),
        }
    }
}

#[test]
fn resolve_house_system_matches_pin() {
    let reference = load_reference();
    assert!(!reference.cases.resolve_house_system.is_empty());
    for case in &reference.cases.resolve_house_system {
        let raw = opt_str(&case.r#in);
        match (&case.ok, &case.err) {
            (Some(ok), None) => {
                let system = resolve_house_system(raw).expect("reference ok resolves");
                match ok {
                    serde_json::Value::Null => assert_eq!(system, None, "houses {raw:?}"),
                    serde_json::Value::String(letter) => {
                        let code: String = system.map(|s| s.code()).into_iter().collect();
                        assert_eq!(&code, letter, "houses {raw:?}");
                    }
                    other => panic!("unexpected ok shape {other}"),
                }
            }
            (None, Some(err)) => {
                assert_eq!(
                    &invalid_message(resolve_house_system(raw)),
                    err,
                    "houses {raw:?}"
                );
            }
            (None, None) => {
                assert_eq!(raw, None, "null ok means None input");
                assert_eq!(resolve_house_system(None).expect("None resolves"), None);
            }
            _ => panic!("case needs exactly one of ok/err: {}", case.r#in),
        }
    }
}

#[test]
fn resolve_point_presets_match_pin() {
    let reference = load_reference();
    assert!(!reference.cases.resolve_points.is_empty());
    for case in &reference.cases.resolve_points {
        let raw = opt_str(&case.r#in);
        match (&case.ok, &case.err) {
            (Some(ok), None) => {
                let points = resolve_points(raw).expect("reference ok resolves");
                match ok {
                    serde_json::Value::Null => assert_eq!(points, None, "points {raw:?}"),
                    serde_json::Value::Array(names) => {
                        let expected: Vec<String> = names
                            .iter()
                            .map(|name| name.as_str().expect("point name").to_owned())
                            .collect();
                        assert_eq!(points.expect("list"), expected, "points {raw:?}");
                    }
                    other => panic!("unexpected ok shape {other}"),
                }
            }
            (None, Some(err)) => {
                assert_eq!(&invalid_message(resolve_points(raw)), err, "points {raw:?}");
            }
            (None, None) => {
                assert_eq!(raw, None, "null ok means None input");
                assert_eq!(resolve_points(None).expect("None resolves"), None);
            }
            _ => panic!("case needs exactly one of ok/err: {}", case.r#in),
        }
    }
}

#[test]
fn resolve_star_presets_match_pin() {
    let reference = load_reference();
    assert!(!reference.cases.resolve_fixed_stars.is_empty());
    for case in &reference.cases.resolve_fixed_stars {
        let raw = opt_str(&case.r#in);
        match (&case.ok, &case.err) {
            (Some(ok), None) => {
                let stars = resolve_fixed_stars(raw).expect("reference ok resolves");
                match ok {
                    serde_json::Value::Null => assert_eq!(stars, None, "stars {raw:?}"),
                    serde_json::Value::Array(names) => {
                        let expected: Vec<String> = names
                            .iter()
                            .map(|name| name.as_str().expect("star name").to_owned())
                            .collect();
                        assert_eq!(stars.expect("list"), expected, "stars {raw:?}");
                    }
                    other => panic!("unexpected ok shape {other}"),
                }
            }
            (None, Some(err)) => {
                assert_eq!(
                    &invalid_message(resolve_fixed_stars(raw)),
                    err,
                    "stars {raw:?}"
                );
            }
            (None, None) => {
                assert_eq!(raw, None, "null ok means None input");
                assert_eq!(resolve_fixed_stars(None).expect("None resolves"), None);
            }
            _ => panic!("case needs exactly one of ok/err: {}", case.r#in),
        }
    }
}

#[test]
fn calc_feature_names_match_pin() {
    let reference = load_reference();
    assert!(!reference.cases.calc_feature.is_empty());
    for case in &reference.cases.calc_feature {
        let raw = case.r#in.as_str().expect("feature input is a string");
        match (&case.ok, &case.err) {
            (Some(ok), None) => {
                assert_eq!(
                    calc_feature_param(raw).expect("reference ok resolves"),
                    ok.as_str().expect("field")
                );
            }
            (None, Some(err)) => {
                assert_eq!(
                    &invalid_message(calc_feature_param(raw)),
                    err,
                    "feature {raw:?}"
                );
            }
            _ => panic!("case needs exactly one of ok/err: {}", case.r#in),
        }
    }
}

#[test]
fn set_flag_shapes_match_pin() {
    let reference = load_reference();
    assert!(!reference.cases.set_flag_shape.is_empty());
    for case in &reference.cases.set_flag_shape {
        // The pin applies the flags in order and fails on the first bad one.
        let mut first_err: Option<String> = None;
        for item in &case.r#in {
            if let Err(KerykeionError::InvalidConfiguration(message)) = check_set_flag(item) {
                first_err = Some(message);
                break;
            }
        }
        match &case.err {
            Some(err) => assert_eq!(&first_err.expect("reference err reproduces"), err),
            None => assert_eq!(first_err, None, "unexpected --set failure"),
        }
    }
}

fn flag_bool(flags: &HashMap<String, serde_json::Value>, key: &str) -> Option<bool> {
    flags
        .get(key)
        .map(|value| value.as_bool().expect("flag is a bool"))
}

fn flag_present(flags: &HashMap<String, serde_json::Value>, key: &str) -> bool {
    flags.get(key).is_some_and(|value| !value.is_null())
}

fn flag_str<'a>(flags: &'a HashMap<String, serde_json::Value>, key: &str) -> Option<&'a str> {
    flags
        .get(key)
        .map(|value| value.as_str().expect("flag is a string"))
}

/// Run the place/mode helpers in pinned `merge_inputs` order for one flag set.
fn merge_outcome(
    flags: &HashMap<String, serde_json::Value>,
) -> Result<(SubjectMode, bool), String> {
    let lat = flag_present(flags, "lat");
    let lng = flag_present(flags, "lng");
    let tz = flag_present(flags, "tz");
    let city = flag_present(flags, "city");
    let online = flag_bool(flags, "online");
    let offline = flag_bool(flags, "offline");
    check_coordinate_group(lat, lng, tz).map_err(|err| match err {
        KerykeionError::InvalidConfiguration(message) => message,
        other => panic!("unexpected error {other:?}"),
    })?;
    check_online_offline(online, offline).map_err(|err| match err {
        KerykeionError::InvalidConfiguration(message) => message,
        other => panic!("unexpected error {other:?}"),
    })?;
    // No profile in this slice: the recipe contributes nothing.
    let resolved_online = resolve_online(online, offline, None, lat && lng && tz);
    check_city_place(city, lat || lng || tz, resolved_online).map_err(|err| match err {
        KerykeionError::InvalidConfiguration(message) => message,
        other => panic!("unexpected error {other:?}"),
    })?;
    for feature in flags
        .get("with_flags")
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten()
        .chain(
            flags
                .get("without_flags")
                .and_then(serde_json::Value::as_array)
                .into_iter()
                .flatten(),
        )
    {
        calc_feature_param(feature.as_str().expect("feature is a string")).map_err(
            |err| match err {
                KerykeionError::InvalidConfiguration(message) => message,
                other => panic!("unexpected error {other:?}"),
            },
        )?;
    }
    let mode = resolve_subject_mode(
        flag_str(flags, "mode_override"),
        flag_present(flags, "iso_utc"),
        flag_present(flags, "date"),
        flag_present(flags, "time"),
        None,
        false,
    );
    Ok((mode, resolved_online))
}

#[test]
fn merge_exclusions_and_online_match_pin() {
    let reference = load_reference();
    let cases: Vec<&MergeCase> = reference
        .cases
        .merge_exclusions
        .iter()
        .chain(reference.cases.merge_mode_online.iter())
        .collect();
    assert!(!cases.is_empty());
    for case in cases {
        match merge_outcome(&case.flags) {
            Err(message) => assert_eq!(
                &message,
                case.err.as_ref().expect("reference err"),
                "flags {:?}",
                case.flags
            ),
            Ok((mode, online)) => {
                assert!(
                    case.err.is_none(),
                    "expected failure, merged: {:?}",
                    case.flags
                );
                assert_eq!(
                    mode.as_str(),
                    case.mode.as_ref().expect("reference mode"),
                    "flags {:?}",
                    case.flags
                );
                assert_eq!(
                    online,
                    case.online.expect("reference online"),
                    "flags {:?}",
                    case.flags
                );
            }
        }
    }
}

#[test]
fn moment_requirements_match_pin() {
    let reference = load_reference();
    assert!(!reference.cases.moment_requirements.is_empty());
    for case in &reference.cases.moment_requirements {
        let mode = match case.merged.get("mode").and_then(serde_json::Value::as_str) {
            Some("iso_utc") => SubjectMode::IsoUtc,
            Some("current") => SubjectMode::Current,
            Some("birth") | None => SubjectMode::Birth,
            Some(other) => panic!("unexpected mode {other}"),
        };
        let outcome = check_moment_requirements(
            mode,
            case.merged.contains_key("iso_utc_time"),
            case.merged.contains_key("date"),
            case.merged.contains_key("time"),
        );
        match &case.err {
            Some(err) => assert_eq!(&invalid_message(outcome), err),
            None => assert!(outcome.is_ok()),
        }
    }
}

fn point_names(points: &[AstrologicalPoint]) -> Vec<String> {
    points
        .iter()
        .map(|point| point.as_str().to_owned())
        .collect()
}

#[test]
fn preset_tables_match_pin() {
    let reference = load_reference();
    assert_eq!(reference.tables.sidereal_modes.len(), 48);
    for name in &reference.tables.sidereal_modes {
        assert_eq!(
            SiderealMode::parse(name)
                .expect("pinned mode parses")
                .as_str(),
            name
        );
    }
    assert_eq!(reference.tables.perspectives.len(), 11);
    for name in &reference.tables.perspectives {
        assert_eq!(
            Perspective::parse(name)
                .expect("pinned perspective parses")
                .as_str(),
            name
        );
    }
    assert_eq!(reference.tables.house_letters.len(), 23);
    for letter in &reference.tables.house_letters {
        let mut chars = letter.chars();
        let (code, rest) = (chars.next(), chars.next());
        assert!(rest.is_none(), "single letter {letter:?}");
        assert_eq!(
            HouseSystem::from_code(code.expect("letter"))
                .expect("pinned letter parses")
                .code()
                .to_string(),
            *letter
        );
    }
    for (name, letter) in &reference.tables.houses_by_name {
        let code: String = resolve_house_system(Some(name))
            .expect("pinned house name resolves")
            .expect("some system")
            .code()
            .to_string();
        assert_eq!(&code, letter, "house name {name:?}");
    }
    for (feature, field) in &reference.tables.calc_keys {
        assert_eq!(
            calc_feature_param(feature).expect("pinned feature resolves"),
            field
        );
    }
    let point_sources: [(&str, &str, Vec<String>); 8] = [
        (
            "default",
            "DEFAULT_ACTIVE_POINTS",
            point_names(&DEFAULT_ACTIVE_POINTS),
        ),
        ("all", "ALL_ACTIVE_POINTS", point_names(&ALL_ACTIVE_POINTS)),
        (
            "traditional",
            "TRADITIONAL_ASTROLOGY_ACTIVE_POINTS",
            point_names(&TRADITIONAL_ACTIVE_POINTS),
        ),
        (
            "v5",
            "V5_DEFAULT_ACTIVE_POINTS",
            point_names(&V5_DEFAULT_ACTIVE_POINTS),
        ),
        (
            "uranian",
            "URANIAN_ACTIVE_POINTS",
            point_names(&URANIAN_ACTIVE_POINTS),
        ),
        ("main", "MAIN_PLANETS", point_names(&MAIN_PLANETS)),
        ("nodes", "LUNAR_NODES", point_names(&LUNAR_NODES)),
        ("axes", "AXIAL_POINTS", point_names(&AXIAL_POINTS)),
    ];
    for (preset, table_key, names) in &point_sources {
        assert_eq!(
            reference
                .tables
                .point_presets
                .get(*table_key)
                .expect("preset in reference"),
            names,
            "preset {preset:?}"
        );
    }
    let star_sources: [(&str, &str, Vec<String>); 3] = [
        (
            "royal",
            "ROYAL_FIXED_STARS",
            ROYAL_FIXED_STARS
                .iter()
                .map(|star| (*star).to_owned())
                .collect(),
        ),
        (
            "behenian",
            "BEHENIAN_FIXED_STARS",
            BEHENIAN_FIXED_STARS
                .iter()
                .map(|star| (*star).to_owned())
                .collect(),
        ),
        (
            "default_stars",
            "DEFAULT_FIXED_STARS",
            DEFAULT_FIXED_STARS
                .iter()
                .map(|star| (*star).to_owned())
                .collect(),
        ),
    ];
    for (preset, table_key, names) in &star_sources {
        assert_eq!(
            reference
                .tables
                .star_presets
                .get(*table_key)
                .expect("preset in reference"),
            names,
            "preset {preset:?}"
        );
    }
    // The profile assembler owns the `--set` allowlist. The
    // reference records its pinned field names for that slice.
    assert!(
        reference
            .tables
            .profile_input_fields
            .contains(&"name".to_owned())
    );
    assert!(
        reference
            .tables
            .profile_input_fields
            .contains(&"online".to_owned())
    );
}

#[test]
fn new_point_presets_match_source_order() {
    let names: Vec<String> = ALL_ACTIVE_POINTS
        .iter()
        .map(|p| p.as_str().to_owned())
        .collect();
    assert_eq!(names.len(), 53);
    let main: Vec<String> = MAIN_PLANETS.iter().map(|p| p.as_str().to_owned()).collect();
    assert_eq!(&names[..10], main.as_slice());
    assert_eq!(
        names[10..14].to_vec(),
        [
            "Mean_North_Lunar_Node",
            "True_North_Lunar_Node",
            "Mean_South_Lunar_Node",
            "True_South_Lunar_Node",
        ]
        .map(str::to_owned)
    );
    let nodes: Vec<String> = LUNAR_NODES.iter().map(|p| p.as_str().to_owned()).collect();
    assert_eq!(
        nodes,
        ["Mean_North_Lunar_Node", "True_North_Lunar_Node"].map(str::to_owned)
    );
    let axes: Vec<String> = AXIAL_POINTS.iter().map(|p| p.as_str().to_owned()).collect();
    assert_eq!(
        axes,
        ["Ascendant", "Medium_Coeli", "Descendant", "Imum_Coeli"].map(str::to_owned)
    );
}

#[test]
fn subject_mode_override_empty_falls_through() {
    assert_eq!(
        resolve_subject_mode(Some(""), true, false, false, None, false),
        SubjectMode::IsoUtc
    );
    assert_eq!(
        resolve_subject_mode(Some("bogus"), false, false, false, None, false),
        SubjectMode::Birth
    );
}

#[test]
fn sidereal_mode_table_round_trips_all_48() {
    assert_eq!(SiderealMode::ALL.len(), 48);
    let mut spellings = std::collections::BTreeSet::new();
    for mode in SiderealMode::ALL {
        assert!(
            spellings.insert(mode.as_str()),
            "duplicate sidereal spelling {}",
            mode.as_str()
        );
        assert_eq!(SiderealMode::parse(mode.as_str()), Ok(mode));
        assert_eq!(
            resolve_sidereal_mode(Some(&mode.as_str().to_lowercase())),
            Ok(Some(mode)),
            "lowercase resolve failed for {}",
            mode.as_str()
        );
        assert_eq!(mode.is_user_defined(), mode == SiderealMode::User);
    }
    assert!(spellings.contains("USER"));
    assert_eq!(resolve_sidereal_mode(None), Ok(None));
    assert!(resolve_sidereal_mode(Some("not-a-mode")).is_err());
}

#[test]
fn perspective_table_round_trips_all_11() {
    const ALL: [Perspective; 11] = [
        Perspective::ApparentGeocentric,
        Perspective::Heliocentric,
        Perspective::Topocentric,
        Perspective::TrueGeocentric,
        Perspective::Selenocentric,
        Perspective::Mercurycentric,
        Perspective::Venuscentric,
        Perspective::Marscentric,
        Perspective::Jupitercentric,
        Perspective::Saturncentric,
        Perspective::Barycentric,
    ];
    let mut spellings = std::collections::BTreeSet::new();
    for perspective in ALL {
        assert!(
            spellings.insert(perspective.as_str()),
            "duplicate perspective spelling {}",
            perspective.as_str()
        );
        assert_eq!(Perspective::parse(perspective.as_str()), Ok(perspective));
        assert_eq!(
            resolve_perspective(Some(&perspective.as_str().to_lowercase())),
            Ok(Some(perspective)),
            "lowercase resolve failed for {}",
            perspective.as_str()
        );
    }
    assert!(spellings.contains("Marscentric"));
    assert_eq!(resolve_perspective(None), Ok(None));
    assert!(resolve_perspective(Some("not-a-perspective")).is_err());
}

#[test]
fn house_system_table_round_trips_all_23() {
    const ALL: [HouseSystem; 23] = [
        HouseSystem::Equal,
        HouseSystem::Alcabitius,
        HouseSystem::Campanus,
        HouseSystem::EqualMc,
        HouseSystem::Carter,
        HouseSystem::Horizon,
        HouseSystem::Sunshine,
        HouseSystem::SunshineAlt,
        HouseSystem::Koch,
        HouseSystem::PullenSd,
        HouseSystem::Morinus,
        HouseSystem::EqualAries,
        HouseSystem::Porphyry,
        HouseSystem::Placidus,
        HouseSystem::PullenSr,
        HouseSystem::Regiomontanus,
        HouseSystem::Sripati,
        HouseSystem::PolichPage,
        HouseSystem::KrusinskiPisaGoelzer,
        HouseSystem::Vehlow,
        HouseSystem::WholeSign,
        HouseSystem::Meridian,
        HouseSystem::Apc,
    ];
    assert_eq!(ALL.len(), 23);
    let mut codes = std::collections::BTreeSet::new();
    let mut names = std::collections::BTreeSet::new();
    for system in ALL {
        let code = system.code().to_string();
        assert!(
            codes.insert(system.code()),
            "duplicate house system code {code}",
        );
        assert!(
            names.insert(system.name()),
            "duplicate house system name {}",
            system.name(),
        );
        assert_eq!(HouseSystem::parse(&code), Ok(system));
        assert_eq!(
            resolve_house_system(Some(&code)),
            Ok(Some(system)),
            "letter resolve failed for {code}",
        );
    }
    assert!(codes.contains(&'P'));
    assert!(codes.contains(&'I'));
    assert!(codes.contains(&'i'));
    // Case handling: an exact-case letter wins, otherwise the upper-case
    // form is tried — `i` and `I` stay two systems, `p` finds Placidus.
    assert_eq!(
        resolve_house_system(Some("i")),
        Ok(Some(HouseSystem::SunshineAlt)),
    );
    assert_eq!(
        resolve_house_system(Some("I")),
        Ok(Some(HouseSystem::Sunshine)),
    );
    assert_eq!(
        resolve_house_system(Some("p")),
        Ok(Some(HouseSystem::Placidus)),
    );
    assert_eq!(
        resolve_house_system(Some("whole-sign")),
        Ok(Some(HouseSystem::WholeSign)),
    );
    assert_eq!(resolve_house_system(None), Ok(None));
    assert!(resolve_house_system(Some("G")).is_err());
    assert!(resolve_house_system(Some("not-a-system")).is_err());
}

#[test]
fn ayanamsa_matrix_manifest_covers_remaining_44() {
    const COVERED_ELSEWHERE: [&str; 4] = ["LAHIRI", "KRISHNAMURTI", "FAGAN_BRADLEY", "USER"];
    let text = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../validation/matched-swiss/matrix/ayanamsa.json"
    ));
    let manifest: serde_json::Value = serde_json::from_str(text).expect("ayanamsa manifest parses");
    let cases = manifest["cases"]
        .as_array()
        .expect("ayanamsa manifest has cases");
    assert_eq!(cases.len(), 44);
    let mut modes = std::collections::BTreeSet::new();
    let mut ids = std::collections::BTreeSet::new();
    for case in cases {
        let mode = case["python_params"]["sidereal_mode"]
            .as_str()
            .expect("case carries a pin sidereal_mode");
        assert!(
            modes.insert(mode.to_owned()),
            "duplicate ayanamsa mode {mode}",
        );
        let id = case["id"].as_str().expect("case carries an id");
        assert!(ids.insert(id.to_owned()), "duplicate ayanamsa case id {id}",);
        assert_eq!(id, format!("ayanamsa-{}-rome", mode.to_lowercase()));
        let args = case["cli_args"].as_array().expect("case carries cli_args");
        let position = args
            .iter()
            .position(|a| a.as_str() == Some("--sidereal-mode"))
            .expect("case passes --sidereal-mode");
        assert_eq!(
            args[position + 1].as_str(),
            Some(mode.to_lowercase().as_str()),
            "CLI spelling drifts for {mode}",
        );
        let bodies: Vec<&str> = case["bodies"]
            .as_array()
            .expect("case carries a narrow body set")
            .iter()
            .map(|b| b.as_str().expect("body name is a string"))
            .collect();
        assert_eq!(
            bodies,
            vec!["sun", "moon", "saturn", "true_north_lunar_node",],
            "narrow body set drifts for {mode}",
        );
    }
    let mut expected = std::collections::BTreeSet::new();
    for mode in SiderealMode::ALL {
        if !COVERED_ELSEWHERE.contains(&mode.as_str()) {
            expected.insert(mode.as_str().to_owned());
        }
    }
    assert_eq!(expected.len(), 44);
    assert_eq!(modes, expected);
}
