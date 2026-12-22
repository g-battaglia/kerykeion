//! Secondary progressions and solar arc vs pinned Python.
//!
//! The reference payloads in `validation/references/reference-progressions-solar-arc/` were produced by
//! `tools/reference/dump_progressions_solar_arc_reference.py` (Kerykeion 6.0.3, libephemeris 3.2.1).
//! Natal and progressed-subject payloads are deserialized into the Rust
//! [`Subject`](kerykeion_core::foundation::models::Subject) model and the progression and solar arc factories
//! re-run on the same positions to check the calculations independently.
//!
//! BCE targets cannot be cast by the reference ephemeris (LEB range starts
//! in 1549), so BCE date mapping is covered by Rust unit tests instead.

use std::collections::HashMap;
use std::path::PathBuf;

use kerykeion_core::analysis::aspects::{OrbAdjustmentStrategy, PointOrbAdjustment};
use kerykeion_core::analysis::midpoints::{MidpointFactory, shorter_arc_midpoint};
use kerykeion_core::foundation::models::Subject;
use kerykeion_core::techniques::progressions::{
    DAYS_PER_TROPICAL_YEAR, ProgressionOptions, SolarArcOptions, directed_subject_from_arc,
    progressed_jd, secondary_full_from_subjects, solar_arc_from_progressed_sun, target_to_jd,
};

fn reference_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("validation/references/reference-progressions-solar-arc")
}

fn reference_json(name: &str) -> serde_json::Value {
    let raw = std::fs::read_to_string(reference_dir().join(name)).unwrap_or_else(|_| {
        panic!("missing {name}; regenerate with tools/reference/dump_progressions_solar_arc_reference.py")
    });
    serde_json::from_str(&raw).expect("reference payload is valid JSON")
}

fn load_subject(name: &str) -> Subject {
    let raw = std::fs::read_to_string(reference_dir().join(format!("subject_{name}.json")))
        .unwrap_or_else(|_| {
            panic!("missing subject_{name}.json; regenerate with tools/reference/dump_progressions_solar_arc_reference.py")
        });
    serde_json::from_str(&raw).expect("reference subject deserializes into Subject")
}

fn load_prog(payload: &str) -> Subject {
    let stem = payload.strip_suffix(".json").unwrap();
    let raw = std::fs::read_to_string(reference_dir().join(format!("prog_{stem}.json")))
        .unwrap_or_else(|_| {
            panic!(
                "missing prog_{stem}.json; regenerate with tools/reference/dump_progressions_solar_arc_reference.py"
            )
        });
    serde_json::from_str(&raw).expect("reference progressed subject deserializes")
}

fn reference_cases() -> Vec<serde_json::Value> {
    let raw = std::fs::read_to_string(reference_dir().join("cases.json"))
        .expect("missing cases.json; regenerate with tools/reference/dump_progressions_solar_arc_reference.py");
    serde_json::from_str(&raw).expect("cases.json is valid JSON")
}

fn case_params(payload: &str) -> serde_json::Value {
    reference_cases()
        .iter()
        .find(|case| case["payload"] == payload)
        .unwrap_or_else(|| panic!("missing case {payload} in cases.json"))["params"]
        .clone()
}

fn string_list(value: &serde_json::Value) -> Option<Vec<String>> {
    value.as_array().map(|items| {
        items
            .iter()
            .map(|item| item.as_str().unwrap().to_owned())
            .collect()
    })
}

fn orb_table(value: &serde_json::Value) -> Option<HashMap<String, PointOrbAdjustment>> {
    value.as_object().map(|map| {
        map.iter()
            .map(|(key, entry)| {
                let adjustment = match entry {
                    serde_json::Value::Number(number) => {
                        PointOrbAdjustment::Scalar(number.as_f64().unwrap())
                    }
                    serde_json::Value::Object(leaves) => {
                        let mut table = HashMap::new();
                        for (aspect, delta) in leaves {
                            table.insert(aspect.clone(), delta.as_f64().unwrap());
                        }
                        PointOrbAdjustment::PerAspect(table)
                    }
                    other => panic!("unexpected orb-table entry {other:?}"),
                };
                (key.clone(), adjustment)
            })
            .collect()
    })
}

fn progression_options(params: &serde_json::Value) -> ProgressionOptions {
    ProgressionOptions {
        active_points: params.get("active_points").and_then(string_list),
        compute_aspects: params
            .get("compute_aspects")
            .and_then(|value| value.as_bool())
            .unwrap_or(true),
        aspect_orb: params
            .get("aspect_orb")
            .and_then(|value| value.as_f64())
            .unwrap_or(3.0),
        aspects: params.get("aspects").and_then(string_list),
        point_orb_adjustments: params.get("point_orb_adjustments").and_then(orb_table),
        point_orb_adjustment_strategy: params
            .get("point_orb_adjustment_strategy")
            .and_then(|value| value.as_str())
            .map(|name| OrbAdjustmentStrategy::parse(name).unwrap())
            .unwrap_or_default(),
    }
}

fn solar_options(params: &serde_json::Value) -> SolarArcOptions {
    let progression = progression_options(params);
    SolarArcOptions {
        active_points: progression.active_points,
        compute_aspects: progression.compute_aspects,
        aspect_orb: progression.aspect_orb,
        aspects: progression.aspects,
        point_orb_adjustments: progression.point_orb_adjustments,
        point_orb_adjustment_strategy: progression.point_orb_adjustment_strategy,
    }
}

fn target_selection(params: &serde_json::Value) -> (Option<String>, Option<i32>) {
    let iso = params
        .get("target_iso_utc_datetime")
        .and_then(|value| value.as_str())
        .map(str::to_owned);
    let year = params
        .get("target_year")
        .and_then(|value| value.as_i64())
        .map(|value| value as i32);
    (iso, year)
}

/// Strict structural comparison with a documented 1-ulp float allowance.
///
/// Everything must match exactly
/// except floats, which may deviate by exactly one ulp — the `serde_json`
/// decimal-parse artifact on long literals (the implementation double
/// re-serializes to the reference file text verbatim). Counts are pinned
/// per payload below so a real divergence still fails.
fn assert_value_eq(actual: &serde_json::Value, expected: &serde_json::Value, path: &str) -> u32 {
    match (actual, expected) {
        (serde_json::Value::Object(actual_map), serde_json::Value::Object(expected_map)) => {
            assert_eq!(
                actual_map.len(),
                expected_map.len(),
                "object size mismatch at {path}"
            );
            let mut tolerated = 0;
            for (key, actual_entry) in actual_map {
                let expected_entry = expected_map
                    .get(key)
                    .unwrap_or_else(|| panic!("unexpected key {path}.{key}"));
                tolerated +=
                    assert_value_eq(actual_entry, expected_entry, &format!("{path}.{key}"));
            }
            tolerated
        }
        (serde_json::Value::Array(actual_items), serde_json::Value::Array(expected_items)) => {
            assert_eq!(
                actual_items.len(),
                expected_items.len(),
                "array length mismatch at {path}"
            );
            actual_items
                .iter()
                .zip(expected_items.iter())
                .enumerate()
                .map(|(index, (actual_item, expected_item))| {
                    assert_value_eq(actual_item, expected_item, &format!("{path}[{index}]"))
                })
                .sum()
        }
        (serde_json::Value::Number(actual_num), serde_json::Value::Number(expected_num)) => {
            match (actual_num.as_f64(), expected_num.as_f64()) {
                (Some(actual_f), Some(expected_f)) if actual_f != expected_f => {
                    let gap = actual_f.to_bits().abs_diff(expected_f.to_bits());
                    assert_eq!(
                        gap, 1,
                        "float mismatch beyond 1 ulp at {path}: {actual_f:?} vs {expected_f:?}"
                    );
                    1
                }
                (Some(_), Some(_)) => 0,
                _ => {
                    assert_eq!(actual, expected, "number mismatch at {path}");
                    0
                }
            }
        }
        _ => {
            assert_eq!(actual, expected, "value mismatch at {path}");
            0
        }
    }
}

/// Re-run one progressed-aspects/points case over reference subjects.
fn check_full(payload: &str, subject_key: &str) -> u32 {
    let params = case_params(payload);
    let expected = reference_json(payload);
    let natal = load_subject(subject_key);
    let progressed = load_prog(payload);
    let (iso, year) = target_selection(&params);
    let target_jd = target_to_jd(iso.as_deref(), year).expect("reference target parses");
    let progressed_jd_value = progressed_jd(natal.julian_day, target_jd);
    let options = progression_options(&params);
    let result =
        secondary_full_from_subjects(&natal, progressed, target_jd, progressed_jd_value, &options)
            .expect("pure full result builds");
    let actual = serde_json::to_value(&result).unwrap();
    assert_eq!(
        actual["natal_name"], expected["natal_name"],
        "natal_name for {payload}"
    );
    assert_eq!(
        actual["target_iso_utc_datetime"], expected["target_iso_utc_datetime"],
        "target ISO for {payload}"
    );
    assert_eq!(
        actual["ephemeris_iso_utc_datetime"], expected["ephemeris_iso_utc_datetime"],
        "ephemeris ISO for {payload}"
    );
    let mut tolerated = assert_value_eq(
        &actual["progressed_points"],
        &expected["progressed_points"],
        &format!("{payload}.progressed_points"),
    );
    tolerated += assert_value_eq(
        &actual["progressed_to_natal_aspects"],
        &expected["progressed_to_natal_aspects"],
        &format!("{payload}.progressed_to_natal_aspects"),
    );
    tolerated
}

/// Reference error cases fail in the target parser with the source message.
fn check_target_error(payload: &str) {
    let params = case_params(payload);
    let expected = reference_json(payload);
    let (iso, year) = target_selection(&params);
    let message = target_to_jd(iso.as_deref(), year)
        .expect_err("reference error case must also fail in Rust")
        .to_string();
    assert_eq!(
        message,
        expected["error"].as_str().unwrap(),
        "error mismatch for {payload}"
    );
}

/// Re-run one solar-arc case from the reference progressed Sun.
fn check_solar(payload: &str, subject_key: &str, prog_payload: &str) -> u32 {
    let params = case_params(payload);
    let expected = reference_json(payload);
    let natal = load_subject(subject_key);
    let progressed = load_prog(prog_payload);
    let (iso, year) = target_selection(&params);
    let target_jd = target_to_jd(iso.as_deref(), year).expect("reference target parses");
    let progressed_sun = progressed
        .sun
        .as_ref()
        .expect("reference progressed chart carries the Sun")
        .abs_pos;
    let options = solar_options(&params);
    let result = solar_arc_from_progressed_sun(&natal, progressed_sun, target_jd, &options)
        .expect("pure solar result builds");
    let actual = serde_json::to_value(&result).unwrap();
    assert_eq!(
        actual["natal_name"], expected["natal_name"],
        "natal_name for {payload}"
    );
    assert_eq!(
        actual["target_iso_utc_datetime"], expected["target_iso_utc_datetime"],
        "target ISO for {payload}"
    );
    let mut tolerated = assert_value_eq(
        &actual["solar_arc"],
        &expected["solar_arc"],
        &format!("{payload}.solar_arc"),
    );
    tolerated += assert_value_eq(
        &actual["directed_points"],
        &expected["directed_points"],
        &format!("{payload}.directed_points"),
    );
    tolerated += assert_value_eq(
        &actual["directed_to_natal_aspects"],
        &expected["directed_to_natal_aspects"],
        &format!("{payload}.directed_to_natal_aspects"),
    );
    tolerated
}

/// Natal-subject fields shifted by the solar arc (source `_DIRECTABLE_FIELDS`).
const DIRECTABLE_JSON_FIELDS: [&str; 53] = [
    "sun",
    "moon",
    "mercury",
    "venus",
    "mars",
    "jupiter",
    "saturn",
    "uranus",
    "neptune",
    "pluto",
    "chiron",
    "earth",
    "pholus",
    "mean_lilith",
    "true_lilith",
    "interpolated_lilith",
    "mean_priapus",
    "true_priapus",
    "interpolated_perigee",
    "white_moon",
    "ceres",
    "pallas",
    "juno",
    "vesta",
    "eris",
    "sedna",
    "haumea",
    "makemake",
    "ixion",
    "orcus",
    "quaoar",
    "cupido",
    "hades",
    "zeus",
    "kronos",
    "apollon",
    "admetos",
    "vulkanus",
    "poseidon",
    "mean_north_lunar_node",
    "true_north_lunar_node",
    "mean_south_lunar_node",
    "true_south_lunar_node",
    "pars_fortunae",
    "pars_spiritus",
    "pars_amoris",
    "pars_fidei",
    "vertex",
    "anti_vertex",
    "ascendant",
    "medium_coeli",
    "descendant",
    "imum_coeli",
];

/// Chart-point fields recomputed (or nulled) by the directed-subject shift.
const DIRECTED_POINT_FIELDS: [&str; 25] = [
    "name",
    "quality",
    "element",
    "sign",
    "sign_num",
    "position",
    "abs_pos",
    "emoji",
    "point_type",
    "house",
    "speed",
    "retrograde",
    "motion_state",
    "essential_dignity",
    "dignity_score",
    "decan_number",
    "decan_ruler",
    "term_ruler",
    "nakshatra",
    "nakshatra_number",
    "nakshatra_pada",
    "nakshatra_lord",
    "azimuth",
    "altitude_above_horizon",
    "gauquelin_sector",
];

#[test]
fn full_results_match_pinned_python() {
    let cases = [
        ("full_day_iso.json", "day"),
        ("full_day_year.json", "day"),
        ("full_night_iso.json", "night"),
        ("full_feb29_iso.json", "feb29"),
        ("full_sidereal_iso.json", "sidereal"),
        ("full_day_noaspects.json", "day"),
        ("full_day_tight.json", "day"),
        ("full_day_orbadj.json", "day"),
        ("full_day_subset.json", "day"),
    ];
    let mut tolerated = 0;
    for (payload, subject_key) in cases {
        tolerated += check_full(payload, subject_key);
    }
    // No 1-ulp allowance is expected here: every compared float is copied
    // from (or derived by sign comparison of) the reference positions, and
    // orbs stay exact because both sides read the same parsed doubles...
    // unless the JSON parser itself rounds a literal. The pin below makes
    // any such artifact explicit rather than silently absorbed.
    assert_eq!(tolerated, 0, "unexpected 1-ulp allowances in full results");
}

#[test]
fn target_errors_match_pinned_python() {
    for payload in [
        "err_both.json",
        "err_neither.json",
        "err_naive.json",
        "err_garbage.json",
        "err_feb30.json",
    ] {
        check_target_error(payload);
    }
}

#[test]
fn solar_results_match_pinned_python() {
    let cases = [
        ("solar_day_iso.json", "day", "full_day_iso.json"),
        ("solar_day_year.json", "day", "full_day_year.json"),
        ("solar_night_iso.json", "night", "full_night_iso.json"),
        (
            "solar_sidereal_iso.json",
            "sidereal",
            "full_sidereal_iso.json",
        ),
        ("solar_day_tight.json", "day", "full_day_iso.json"),
        ("solar_day_keyed.json", "day", "full_day_iso.json"),
        ("solar_day_noaspects.json", "day", "full_day_iso.json"),
        ("solar_day_subset.json", "day", "full_day_iso.json"),
        ("solar_day_zero_arc.json", "day", "solar_day_zero_arc.json"),
    ];
    let mut tolerated = 0;
    for (payload, subject_key, prog_payload) in cases {
        tolerated += check_solar(payload, subject_key, prog_payload);
    }
    assert_eq!(tolerated, 0, "unexpected 1-ulp allowances in solar results");
}

#[test]
fn zero_arc_skips_tautological_contacts() {
    let payload = reference_json("solar_day_zero_arc.json");
    let aspects = payload["directed_to_natal_aspects"].as_array().unwrap();
    assert!(
        aspects
            .iter()
            .all(|hit| hit["directed_point"] != hit["natal_point"]),
        "same-name contacts at ~zero arc must be skipped"
    );
    assert!(
        payload["solar_arc"].as_f64().unwrap() < 1.0,
        "zero-arc target must sit within a degree of birth"
    );
}

#[test]
fn directed_subject_matches_pinned_python() {
    let natal = load_subject("day");
    let progressed = load_prog("full_day_iso.json");
    let solar = reference_json("solar_day_iso.json");
    let expected = reference_json("directed_day_iso.json");
    let arc = solar["solar_arc"].as_f64().unwrap();
    let sun_speed = progressed
        .sun
        .as_ref()
        .and_then(|sun| sun.speed)
        .expect("reference progressed Sun carries speed");
    let directed =
        directed_subject_from_arc(&natal, arc, sun_speed / DAYS_PER_TROPICAL_YEAR).unwrap();
    let actual = serde_json::to_value(&directed).unwrap();
    assert_eq!(actual["name"], expected["name"]);
    let mut tolerated = 0;
    for field in DIRECTABLE_JSON_FIELDS {
        let actual_point = actual.get(field).unwrap_or(&serde_json::Value::Null);
        let expected_point = expected.get(field).unwrap_or(&serde_json::Value::Null);
        if actual_point.is_null() || expected_point.is_null() {
            assert_eq!(
                actual_point, expected_point,
                "presence mismatch for directed point {field}"
            );
            continue;
        }
        for point_field in DIRECTED_POINT_FIELDS {
            let actual_value = actual_point
                .get(point_field)
                .unwrap_or(&serde_json::Value::Null);
            let expected_value = expected_point
                .get(point_field)
                .unwrap_or(&serde_json::Value::Null);
            tolerated += assert_value_eq(
                actual_value,
                expected_value,
                &format!("directed.{field}.{point_field}"),
            );
        }
    }
    // House cusps stay on the natal frame: bit-exact clones of the parsed
    // natal ring.
    for cusp in [
        "first_house",
        "second_house",
        "third_house",
        "fourth_house",
        "fifth_house",
        "sixth_house",
        "seventh_house",
        "eighth_house",
        "ninth_house",
        "tenth_house",
        "eleventh_house",
        "twelfth_house",
    ] {
        tolerated += assert_value_eq(
            &actual[cusp]["abs_pos"],
            &expected[cusp]["abs_pos"],
            &format!("directed.{cusp}.abs_pos"),
        );
    }
    assert_eq!(
        tolerated, 0,
        "unexpected 1-ulp allowances in directed subject"
    );
}

#[test]
fn missing_natal_sun_refuses_solar_arc() {
    let raw = std::fs::read_to_string(reference_dir().join("subject_day.json")).unwrap();
    let mut value: serde_json::Value = serde_json::from_str(&raw).unwrap();
    value["sun"] = serde_json::Value::Null;
    let sunless: Subject = serde_json::from_value(value).unwrap();
    assert!(sunless.sun.is_none());
    let target_jd = target_to_jd(Some("2026-06-04T00:00:00Z"), None).unwrap();
    let error =
        solar_arc_from_progressed_sun(&sunless, 118.0, target_jd, &SolarArcOptions::default())
            .expect_err("a Sun-less natal must refuse the solar arc");
    assert_eq!(
        error.to_string(),
        "Natal subject is missing the Sun — cannot compute solar arc."
    );
}

#[test]
fn case_manifest_lists_every_dumped_case() {
    let cases = reference_cases();
    assert_eq!(cases.len(), 27, "unexpected case count in cases.json");
}

#[test]
fn directed_subject_recomputes_active_midpoints_like_pin() {
    // Pin `SolarArcFactory.compute_directed_subject` tail
    // (`solar_arc.py:467-475`): retained `A_B_Midpoint` names map back to
    // their `A_B` pair keys and the channel is rebuilt against the directed
    // planets instead of keeping stale natal positions.
    let mut natal = load_subject("day");
    natal.active_midpoints =
        MidpointFactory::compute_active_midpoint_points(&natal, &["Sun_Moon".to_owned()]).unwrap();
    assert_eq!(
        natal.active_midpoints.len(),
        1,
        "day subject must carry Sun+Moon"
    );
    let natal_mid = natal.active_midpoints[0].abs_pos;

    let solar = reference_json("solar_day_iso.json");
    let progressed = load_prog("full_day_iso.json");
    let arc = solar["solar_arc"].as_f64().unwrap();
    assert!(
        arc.abs() > 1.0,
        "day arc must move points off natal longitudes"
    );
    let sun_speed = progressed
        .sun
        .as_ref()
        .and_then(|sun| sun.speed)
        .expect("reference progressed Sun carries speed");
    let directed =
        directed_subject_from_arc(&natal, arc, sun_speed / DAYS_PER_TROPICAL_YEAR).unwrap();

    assert_eq!(directed.active_midpoints.len(), 1);
    let midpoint = &directed.active_midpoints[0];
    assert_eq!(midpoint.name, "Sun_Moon_Midpoint");
    let sun = directed.sun.as_ref().expect("directed Sun present");
    let moon = directed.moon.as_ref().expect("directed Moon present");
    assert_eq!(
        midpoint.abs_pos,
        shorter_arc_midpoint(sun.abs_pos, moon.abs_pos),
        "midpoint must sit on the directed Sun/Moon arc, not the natal one"
    );
    assert!(
        (midpoint.abs_pos - natal_mid).abs() > 1e-9,
        "recomputed midpoint must differ from the stale natal position"
    );

    // An empty channel stays empty (pin `if directed.active_midpoints:`).
    let bare = load_subject("day");
    assert!(bare.active_midpoints.is_empty());
    let bare_directed =
        directed_subject_from_arc(&bare, arc, sun_speed / DAYS_PER_TROPICAL_YEAR).unwrap();
    assert!(bare_directed.active_midpoints.is_empty());
}

#[test]
fn directed_subject_rejects_non_finite_rebuilt_midpoint() {
    let mut natal = load_subject("day");
    natal.active_midpoints =
        MidpointFactory::compute_active_midpoint_points(&natal, &["Sun_Moon".into()]).unwrap();
    natal.sun.as_mut().unwrap().abs_pos = f64::NAN;
    let error = directed_subject_from_arc(&natal, 0.0, 0.0).unwrap_err();
    // Non-finite positions require a clear native error, without reproducing
    // the interpreter's float-to-integer conversion diagnostics.
    assert!(matches!(
        error,
        kerykeion_core::foundation::error::KerykeionError::InvalidConfiguration(_)
    ));
    assert!(error.to_string().contains("native integer capacity"));
}

/// Owned stored point values, with no progression or position calculation.
fn stored_progressed_point() -> serde_json::Value {
    serde_json::json!({"name":"owned point", "natal_abs_pos":12.5,"progressed_abs_pos":1.0,
        "natal_sign":"free natal sign","progressed_sign":"free progressed sign","sign_changed":true})
}

/// Full ordinary aspect metadata, independent of the calculated aspect catalog.
fn stored_progressed_aspect() -> serde_json::Value {
    serde_json::json!({"progressed_point":"owned moving", "natal_point":"owned natal",
        "progressed_abs_pos":12.5,"natal_abs_pos":0.0,"aspect":"free aspect",
        "aspect_degrees":2147483648_i64,"orb":1.25})
}

/// Source SolarArcSubjectModel and nested point/aspect values, all caller-owned.
fn stored_solar_arc() -> serde_json::Value {
    serde_json::json!({"natal_name":"owned natal", "target_iso_utc_datetime":"owned stamp", "solar_arc":12.5,
        "directed_points":[{"name":"owned directed", "natal_abs_pos":12.5,"directed_abs_pos":0.0,
            "natal_sign":"free natal sign","directed_sign":"free directed sign","directed_position":1.0,"sign_changed":false}],
        "directed_to_natal_aspects":[{"directed_point":"owned directed","natal_point":"owned natal",
            "directed_abs_pos":12.5,"natal_abs_pos":1.0,"aspect":"free aspect",
            "aspect_degrees":9007199254740993_i64,"orb":0.25}]})
}

#[test]
fn stored_progression_leaf_models_admit_all_declared_scalars() {
    use kerykeion_core::techniques::progressions::{ProgressedPoint, ProgressedToNatalAspect};
    use serde_json::json;
    let point = stored_progressed_point();
    let mut raw = point.clone();
    raw["natal_abs_pos"] = json!("1_2.5");
    raw["progressed_abs_pos"] = json!(true);
    raw["sign_changed"] = json!("on");
    let actual: ProgressedPoint = serde_json::from_value(raw).unwrap();
    assert_eq!(serde_json::to_value(actual).unwrap(), point);
    let aspect = stored_progressed_aspect();
    let mut raw = aspect.clone();
    raw["progressed_abs_pos"] = json!("1_2.5");
    raw["natal_abs_pos"] = json!(false);
    raw["aspect_degrees"] = json!("2_147_483_648.0");
    raw["orb"] = json!(" 1.25 ");
    let actual: ProgressedToNatalAspect = serde_json::from_value(raw).unwrap();
    assert_eq!(serde_json::to_value(actual).unwrap(), aspect);
}

#[test]
fn stored_solar_arc_leaf_models_admit_all_declared_scalars() {
    use kerykeion_core::techniques::progressions::{SolarArcDirectedAspect, SolarArcDirectedPoint};
    use serde_json::json;
    let result = stored_solar_arc();
    let mut point = result["directed_points"][0].clone();
    point["natal_abs_pos"] = json!("1_2.5");
    point["directed_abs_pos"] = json!(false);
    point["directed_position"] = json!(true);
    point["sign_changed"] = json!("off");
    let actual: SolarArcDirectedPoint = serde_json::from_value(point).unwrap();
    assert_eq!(
        serde_json::to_value(actual).unwrap(),
        result["directed_points"][0]
    );
    let mut aspect = result["directed_to_natal_aspects"][0].clone();
    aspect["directed_abs_pos"] = json!("12.5");
    aspect["natal_abs_pos"] = json!(true);
    aspect["orb"] = json!("2.5e-1");
    aspect["aspect_degrees"] = json!("9007199254740993");
    let actual: SolarArcDirectedAspect = serde_json::from_value(aspect).unwrap();
    assert_eq!(
        serde_json::to_value(actual).unwrap(),
        result["directed_to_natal_aspects"][0]
    );
}

#[test]
fn stored_progression_result_reuses_canonical_subject_and_list_defaults() {
    use kerykeion_core::techniques::progressions::SecondaryProgressionsResult;
    use serde_json::{Value, json};
    let subject: Value = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/validation/references/reference-report/subject_enriched.input.json"
    )))
    .unwrap();
    let minimal = json!({"natal_name":"owned natal","target_iso_utc_datetime":"owned target",
        "ephemeris_iso_utc_datetime":"owned ephemeris","progressed_subject":subject});
    let mut raw = minimal.clone();
    raw["progressed_subject"]["is_diurnal"] = json!(if minimal["progressed_subject"]["is_diurnal"]
        .as_bool()
        .unwrap()
    {
        "TrUe"
    } else {
        "off"
    });
    let actual: Box<SecondaryProgressionsResult> = serde_json::from_value(raw).unwrap();
    let expected: Box<SecondaryProgressionsResult> =
        serde_json::from_value(minimal.clone()).unwrap();
    assert_eq!(actual, expected);
    assert!(actual.progressed_points.is_empty() && actual.progressed_to_natal_aspects.is_empty());
    for field in ["progressed_points", "progressed_to_natal_aspects"] {
        let mut null = minimal.clone();
        null[field] = Value::Null;
        assert!(serde_json::from_value::<Box<SecondaryProgressionsResult>>(null).is_err());
    }
    for missing_sect in [true, false] {
        let mut invalid = minimal.clone();
        if missing_sect {
            invalid["progressed_subject"]
                .as_object_mut()
                .unwrap()
                .remove("is_diurnal");
        } else {
            invalid["progressed_subject"]["is_diurnal"] = Value::Null;
        }
        assert!(
            serde_json::from_value::<Box<SecondaryProgressionsResult>>(invalid)
                .unwrap_err()
                .to_string()
                .contains("is_diurnal")
        );
    }
    for field in [
        "natal_name",
        "target_iso_utc_datetime",
        "ephemeris_iso_utc_datetime",
        "progressed_subject",
    ] {
        let mut missing = minimal.clone();
        missing.as_object_mut().unwrap().remove(field);
        assert!(serde_json::from_value::<Box<SecondaryProgressionsResult>>(missing).is_err());
        let mut null = minimal.clone();
        null[field] = Value::Null;
        assert!(serde_json::from_value::<Box<SecondaryProgressionsResult>>(null).is_err());
    }
}

#[test]
fn stored_progression_results_retain_nested_order_and_solar_context() {
    use kerykeion_core::techniques::progressions::{SecondaryProgressionsResult, SolarArcResult};
    use serde_json::{Value, json};
    let subject: Value = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/validation/references/reference-report/subject_enriched.input.json"
    )))
    .unwrap();
    let point = stored_progressed_point();
    let aspect = stored_progressed_aspect();
    let mut rawpoint = point.clone();
    rawpoint["natal_abs_pos"] = json!("12.5");
    rawpoint["sign_changed"] = json!(1);
    let mut rawaspect = aspect.clone();
    rawaspect["orb"] = json!("1.25");
    rawaspect["aspect_degrees"] = json!("2147483648");
    let raw = json!({"natal_name":"owned natal","target_iso_utc_datetime":"owned target",
        "ephemeris_iso_utc_datetime":"owned ephemeris","progressed_subject":subject,
        "progressed_points":[rawpoint.clone(),rawpoint],"progressed_to_natal_aspects":[rawaspect]});
    let result: Box<SecondaryProgressionsResult> = serde_json::from_value(raw).unwrap();
    assert_eq!(result.progressed_points.len(), 2);
    assert_eq!(result.progressed_points[0], result.progressed_points[1]);
    let canonical = serde_json::to_value(&result).unwrap();
    assert_eq!(
        canonical["progressed_points"],
        json!([point.clone(), point])
    );
    assert_eq!(canonical["progressed_to_natal_aspects"], json!([aspect]));
    assert_eq!(
        serde_json::from_value::<Box<SecondaryProgressionsResult>>(canonical).unwrap(),
        result
    );
    let expected = stored_solar_arc();
    let mut raw = expected.clone();
    raw["solar_arc"] = json!("1_2.5");
    raw["directed_points"][0]["sign_changed"] = json!("off");
    raw["directed_to_natal_aspects"][0]["orb"] = json!("0.25");
    let actual: SolarArcResult = serde_json::from_value(raw).unwrap();
    let numeric: SolarArcResult = serde_json::from_value(expected.clone()).unwrap();
    assert_eq!(actual, numeric);
    assert_eq!(serde_json::to_value(&actual).unwrap(), expected);
    let context = kerykeion_core::subjects::context::solar_arc_to_context(&actual);
    assert_eq!(
        context,
        kerykeion_core::subjects::context::solar_arc_to_context(&numeric)
    );
    assert!(context.contains("owned directed") && context.contains("9007199254740993"));
    assert_eq!(
        context,
        kerykeion_core::subjects::context::to_context(
            kerykeion_core::subjects::context::ContextValue::SolarArc(&actual)
        )
    );
}

#[test]
fn stored_progression_models_keep_required_null_and_checked_scalar_errors() {
    use kerykeion_core::techniques::progressions::{
        ProgressedPoint, ProgressedToNatalAspect, SolarArcDirectedAspect, SolarArcDirectedPoint,
        SolarArcResult,
    };
    use serde_json::{Value, json};
    let solar = stored_solar_arc();
    for (base, fields, kind) in [
        (
            stored_progressed_point(),
            &[
                "name",
                "natal_abs_pos",
                "progressed_abs_pos",
                "natal_sign",
                "progressed_sign",
                "sign_changed",
            ][..],
            0,
        ),
        (
            stored_progressed_aspect(),
            &[
                "progressed_point",
                "natal_point",
                "progressed_abs_pos",
                "natal_abs_pos",
                "aspect",
                "aspect_degrees",
                "orb",
            ][..],
            1,
        ),
        (
            solar["directed_points"][0].clone(),
            &[
                "name",
                "natal_abs_pos",
                "directed_abs_pos",
                "natal_sign",
                "directed_sign",
                "directed_position",
                "sign_changed",
            ][..],
            2,
        ),
        (
            solar["directed_to_natal_aspects"][0].clone(),
            &[
                "directed_point",
                "natal_point",
                "directed_abs_pos",
                "natal_abs_pos",
                "aspect",
                "aspect_degrees",
                "orb",
            ][..],
            3,
        ),
    ] {
        let decode_error = |raw| match kind {
            0 => serde_json::from_value::<ProgressedPoint>(raw).unwrap_err(),
            1 => serde_json::from_value::<ProgressedToNatalAspect>(raw).unwrap_err(),
            2 => serde_json::from_value::<SolarArcDirectedPoint>(raw).unwrap_err(),
            _ => serde_json::from_value::<SolarArcDirectedAspect>(raw).unwrap_err(),
        };
        for field in fields {
            let mut missing = base.clone();
            missing.as_object_mut().unwrap().remove(*field);
            assert!(decode_error(missing).to_string().contains(*field));
            let mut null = base.clone();
            null[*field] = Value::Null;
            let _ = decode_error(null);
        }
    }
    for (base, directed) in [
        (stored_progressed_aspect(), false),
        (solar["directed_to_natal_aspects"][0].clone(), true),
    ] {
        for integer in [i64::MIN, i64::MAX] {
            let mut wide = base.clone();
            wide["aspect_degrees"] = json!(integer.to_string());
            let canonical = if directed {
                serde_json::to_value(
                    serde_json::from_value::<SolarArcDirectedAspect>(wide).unwrap(),
                )
                .unwrap()
            } else {
                serde_json::to_value(
                    serde_json::from_value::<ProgressedToNatalAspect>(wide).unwrap(),
                )
                .unwrap()
            };
            assert_eq!(canonical["aspect_degrees"], json!(integer));
        }
        for invalid in [json!("1.25"), json!(1.25), json!("9223372036854775808")] {
            let mut raw = base.clone();
            raw["aspect_degrees"] = invalid;
            assert!(if directed {
                serde_json::from_value::<SolarArcDirectedAspect>(raw).is_err()
            } else {
                serde_json::from_value::<ProgressedToNatalAspect>(raw).is_err()
            });
        }
    }
    for (field, invalid) in [
        ("natal_abs_pos", json!("bad")),
        ("sign_changed", json!(" true ")),
        ("sign_changed", json!(2)),
        ("name", json!(true)),
        ("natal_sign", json!(1)),
    ] {
        let mut raw = stored_progressed_point();
        raw[field] = invalid;
        assert!(serde_json::from_value::<ProgressedPoint>(raw).is_err());
    }
    let minimal = json!({"natal_name":"owned natal","target_iso_utc_datetime":"owned target","solar_arc":12.5});
    let model: SolarArcResult = serde_json::from_value(minimal.clone()).unwrap();
    assert!(model.directed_points.is_empty() && model.directed_to_natal_aspects.is_empty());
    for field in ["directed_points", "directed_to_natal_aspects"] {
        let mut null = minimal.clone();
        null[field] = Value::Null;
        assert!(serde_json::from_value::<SolarArcResult>(null).is_err());
    }
    for field in ["natal_name", "target_iso_utc_datetime", "solar_arc"] {
        let mut missing = minimal.clone();
        missing.as_object_mut().unwrap().remove(field);
        assert!(serde_json::from_value::<SolarArcResult>(missing).is_err());
        let mut null = minimal.clone();
        null[field] = Value::Null;
        assert!(serde_json::from_value::<SolarArcResult>(null).is_err());
    }
}
