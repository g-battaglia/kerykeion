//! Serialization/coercion parity vs pinned-Python reference cases.
//!
//! Inputs: owned hand-built probes in `validation/references/reference-serialization/`
//! (Kerykeion 6.0.3 schemas only, no engine; provenance in
//! `provenance.json`, see `tools/reference/dump_serialization_reference.py`). Each test
//! replays the same bounded case against the owned struct and pins either
//! parity or the recorded adaptation for null handling, string coercion
//! and derived fields.

use std::path::PathBuf;

use kerykeion_core::analysis::aspects::Aspect;
use kerykeion_core::configuration::chart_settings::CelestialPointSetting;
use kerykeion_core::foundation::angles::point_from_degree;
use kerykeion_core::foundation::enums::ZodiacType;
use kerykeion_core::foundation::models::{ChartPoint, LunarPhase, Subject};
use kerykeion_core::foundation::points::PointType;
use kerykeion_core::foundation::systems::SiderealMode;
use kerykeion_core::foundation::utilities::iso_duration_opt::parse_iso_duration;
use kerykeion_core::sky::moon_phase::MoonPhaseSunInfo;
use kerykeion_core::sky::phenomena::SolarPhaseThresholds;
use kerykeion_core::sky::planetary_hours::PlanetaryHours;
use kerykeion_core::sky::sun_times::SunTimes;
use kerykeion_core::sky::void_of_course::{VocAspect, VocAspectEvent, VocPlanet};
use kerykeion_core::subjects::composite::composite_from_model_document;
use kerykeion_core::subjects::subject::{
    check_coincident_groups, derive_coincident_groups, subject_from_model_document,
    validate_ayanamsa_fields,
};
use kerykeion_core::techniques::returns::return_subject_from_model_document;

fn workspace() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).to_owned()
}

fn cases() -> serde_json::Value {
    let text = std::fs::read_to_string(
        workspace().join("validation/references/reference-serialization/cases.json"),
    )
    .unwrap();
    serde_json::from_str(&text).unwrap()
}

fn minimal_point_json() -> serde_json::Value {
    serde_json::json!({
        "name": "Sun",
        "quality": "Cardinal",
        "element": "Fire",
        "sign": "Ari",
        "sign_num": 0,
        "position": 12.5,
        "abs_pos": 12.5,
        "emoji": "\u{2648}",
        "point_type": "AstrologicalPoint",
    })
}

#[test]
fn point_serialization_omits_none_like_exclude_none() {
    let reference = cases();
    let expected: Vec<String> =
        serde_json::from_value(reference["point_exclude_none_keys"].clone()).unwrap();
    let point = point_from_degree(12.5, "Sun", PointType::AstrologicalPoint).unwrap();
    let value = serde_json::to_value(&point).unwrap();
    // `serde_json::Value` maps sort keys (no `preserve_order`), so compare
    // as sets: the pin's exclude_none order is declaration order.
    let mut keys: Vec<String> = value.as_object().unwrap().keys().cloned().collect();
    keys.sort();
    let mut expected_sorted = expected.clone();
    expected_sorted.sort();
    assert_eq!(
        keys, expected_sorted,
        "Rust omits None exactly like exclude_none=True"
    );
    // The pin's default dump carries the same keys plus explicit nulls.
    let default_keys: Vec<String> =
        serde_json::from_value(reference["point_default_keys"].clone()).unwrap();
    assert!(default_keys.len() > keys.len());
    for key in &keys {
        assert!(default_keys.contains(key));
    }
}

#[test]
fn point_explicit_nulls_deserialize_to_none() {
    let mut payload = minimal_point_json();
    payload["house"] = serde_json::Value::Null;
    payload["speed"] = serde_json::Value::Null;
    let point: ChartPoint = serde_json::from_value(payload).unwrap();
    assert_eq!(point.house, None);
    assert_eq!(point.speed, None);
}

#[test]
fn point_integer_for_float_is_accepted() {
    let mut payload = minimal_point_json();
    payload["position"] = serde_json::json!(12);
    payload["abs_pos"] = serde_json::json!(12);
    let point: ChartPoint = serde_json::from_value(payload).unwrap();
    assert_eq!(point.position, 12.0);
    assert_eq!(cases()["int_for_float"]["value"].as_f64().unwrap(), 12.0);
}

/// Owned scalar inputs for every ordinary numeric point declaration. The
/// expected values describe field admission only; no chart is calculated.
fn numeric_point_documents() -> (serde_json::Value, serde_json::Value) {
    let mut supplied = minimal_point_json();
    let mut expected = supplied.clone();
    for field in [
        "position",
        "abs_pos",
        "speed",
        "declination",
        "ecliptic_latitude",
        "magnitude",
        "ephemeris_coverage_start_jd",
        "ephemeris_coverage_end_jd",
        "orb",
        "longitude",
        "latitude",
        "degree",
        "gauquelin_sector",
        "azimuth",
        "altitude_above_horizon",
    ] {
        supplied[field] = serde_json::json!(" 1_2.5 ");
        expected[field] = serde_json::json!(12.5);
    }
    for field in [
        "decan_number",
        "dignity_score",
        "nakshatra_number",
        "nakshatra_pada",
    ] {
        supplied[field] = serde_json::json!("-2_147_483_649.0");
        expected[field] = serde_json::json!(-2_147_483_649_i64);
    }
    for field in ["retrograde", "source_reviewed", "is_out_of_bounds"] {
        supplied[field] = serde_json::json!("TrUe");
        expected[field] = serde_json::json!(true);
    }
    supplied["near_point"] = serde_json::json!("1_0");
    expected["near_point"] = serde_json::json!("1_0");
    (supplied, expected)
}

#[test]
fn point_numeric_fields_use_shared_non_strict_admission() {
    assert_eq!(cases()["str_for_float"]["accepted"].as_f64().unwrap(), 12.5);
    let (supplied, expected) = numeric_point_documents();
    let point: ChartPoint = serde_json::from_value(supplied).unwrap();
    assert_eq!(serde_json::to_value(point).unwrap(), expected);
}

#[test]
fn point_numeric_admission_keeps_nullable_and_checked_error_boundaries() {
    let (supplied, expected) = numeric_point_documents();
    for (field, value) in expected.as_object().unwrap() {
        if value.is_number() || value.is_boolean() {
            let mut malformed = supplied.clone();
            malformed[field] = serde_json::json!([]);
            assert!(
                serde_json::from_value::<ChartPoint>(malformed).is_err(),
                "{field}"
            );
        }
    }
    let base = minimal_point_json();
    let mut nullable = base.clone();
    for field in expected.as_object().unwrap().keys() {
        if !base.as_object().unwrap().contains_key(field) {
            nullable[field] = serde_json::Value::Null;
        }
    }
    let point: ChartPoint = serde_json::from_value(nullable).unwrap();
    assert_eq!(serde_json::to_value(point).unwrap(), base);
    for field in ["position", "abs_pos"] {
        let mut missing = base.clone();
        missing.as_object_mut().unwrap().remove(field);
        assert!(
            serde_json::from_value::<ChartPoint>(missing).is_err(),
            "{field}"
        );
        let mut null = base.clone();
        null[field] = serde_json::Value::Null;
        assert!(
            serde_json::from_value::<ChartPoint>(null).is_err(),
            "{field}"
        );
    }
    for (field, raw, message) in [
        ("position", "1__2.5", "expected f64"),
        ("speed", "١.٥", "expected f64"),
        (
            "magnitude",
            "Infinity",
            "non-finite model float fields are not supported",
        ),
        (
            "decan_number",
            "9223372036854775808",
            "model integer outside native i64 capacity",
        ),
        ("nakshatra_pada", "1.5", "expected i64"),
        ("retrograde", " true ", "expected a boolean"),
        ("sign_num", "0", "a sign-number literal from 0 through 11"),
    ] {
        let mut malformed = base.clone();
        malformed[field] = serde_json::json!(raw);
        let error = serde_json::from_value::<ChartPoint>(malformed).unwrap_err();
        assert!(error.to_string().contains(message), "{field}: {error}");
    }
}

#[test]
fn subject_document_point_numeric_fields_use_shared_admission() {
    let (supplied, expected) = numeric_point_documents();
    let mut document = load_document("validation/references/reference-aspects/first_subject.json");
    document["sun"] = supplied;
    let subject = subject_from_model_document(&document).unwrap();
    assert_eq!(
        serde_json::to_value(subject.sun.as_ref().unwrap()).unwrap(),
        expected
    );
    document["sun"]["position"] = serde_json::json!("1__2.5");
    assert!(subject_from_model_document(&document).is_err());
}

#[test]
fn point_extra_fields_are_ignored() {
    assert!(cases()["extra_field_ignored"].as_bool().unwrap());
    let mut payload = minimal_point_json();
    payload["frobnicate"] = serde_json::json!(1);
    let point: ChartPoint = serde_json::from_value(payload).unwrap();
    assert_eq!(point.name, "Sun");
}

#[test]
fn aspect_missing_speeds_default_to_zero() {
    let mut payload = serde_json::json!({
        "p1_name": "Sun", "p1_owner": "First", "p1_abs_pos": 10.0,
        "p2_name": "Moon", "p2_owner": "First", "p2_abs_pos": 100.0,
        "aspect": "square", "orbit": 1.0, "aspect_degrees": 90, "diff": 91.0,
        "p1": 0, "p2": 1, "aspect_movement": "Applying",
    });
    let aspect: Aspect = serde_json::from_value(payload.clone()).unwrap();
    assert_eq!((aspect.p1_speed, aspect.p2_speed), (0.0, 0.0));
    assert_eq!(
        cases()["aspect_defaults"]["p1_speed"].as_f64().unwrap(),
        0.0
    );
    assert_eq!(
        cases()["aspect_defaults"]["p2_speed"].as_f64().unwrap(),
        0.0
    );
    // Round trip keeps the defaulted speeds (no null-vs-omit on required f64).
    payload["p1_speed"] = serde_json::json!(0.0);
    payload["p2_speed"] = serde_json::json!(0.0);
    let round_trip = serde_json::to_value(&aspect).unwrap();
    assert_eq!(round_trip, payload);
}

#[test]
fn thresholds_empty_object_takes_pin_defaults() {
    let thresholds: SolarPhaseThresholds = serde_json::from_str("{}").unwrap();
    assert_eq!(thresholds, SolarPhaseThresholds::default());
    let reference = cases()["thresholds_defaults"].clone();
    assert_eq!(reference["cazimi_deg"].as_f64().unwrap(), 0.2833);
    assert_eq!(reference["combust_deg"].as_f64().unwrap(), 8.5);
    assert_eq!(reference["under_beams_deg"].as_f64().unwrap(), 17.0);
}

#[test]
fn thresholds_bad_set_matches_pin_text() {
    let error = SolarPhaseThresholds::new(9.0, 8.5, 17.0).unwrap_err();
    let decoded = serde_json::from_value::<SolarPhaseThresholds>(serde_json::json!({
        "cazimi_deg":9.0, "combust_deg":8.5, "under_beams_deg":17.0
    }))
    .unwrap_err();
    assert_eq!(decoded.to_string(), error.to_string());
    assert_eq!(
        error.to_string(),
        "Solar-phase thresholds must widen outwards: \
         cazimi_deg (9.0) < combust_deg (8.5) < under_beams_deg (17.0)."
    );
    let fixture = cases();
    let reference_msg = fixture["thresholds_bad"]["msg"].as_str().unwrap();
    assert!(
        reference_msg.contains(
            "Solar-phase thresholds must widen outwards: \
             cazimi_deg (9.0) < combust_deg (8.5) < under_beams_deg (17.0)."
        ),
        "{reference_msg}"
    );
}

#[test]
fn thresholds_non_positive_matches_pin_refusal() {
    // Pin `gt=0` field errors (fixtures `thresholds_zero`,
    // `thresholds_negative`): one `greater_than` refusal naming the field.
    // The checked constructor reports the same field + rule; the pydantic
    // `ValidationError` wrapper stays an adaptation (see module docs).
    for (args, key) in [
        ((0.0, 8.5, 17.0), "thresholds_zero"),
        ((0.2833, -2.0, 17.0), "thresholds_negative"),
    ] {
        let error = SolarPhaseThresholds::new(args.0, args.1, args.2).unwrap_err();
        let decoded = serde_json::from_value::<SolarPhaseThresholds>(serde_json::json!({
            "cazimi_deg":args.0, "combust_deg":args.1, "under_beams_deg":args.2
        }))
        .unwrap_err();
        assert_eq!(decoded.to_string(), error.to_string());
        assert!(
            error.to_string().contains("Input should be greater than 0"),
            "{error}"
        );
        let fixture = cases();
        let reference = fixture[key].clone();
        assert_eq!(reference["error"].as_str().unwrap(), "ValidationError");
        let details = reference["errors"].as_array().unwrap();
        assert_eq!(details.len(), 1);
        assert_eq!(details[0]["type"].as_str().unwrap(), "greater_than");
        let field = details[0]["loc"].as_array().unwrap()[0]
            .as_str()
            .unwrap()
            .to_owned();
        assert!(
            error.to_string().starts_with(&format!("{field}:")),
            "{error}"
        );
        assert!(
            reference["msg"]
                .as_str()
                .unwrap()
                .contains("greater than 0"),
            "{}",
            reference["msg"]
        );
    }
}

/// Earlier field constraints precede later scalar failures regardless of the
/// producer's key order; defaults and widening remain the shared model owners.
#[test]
fn thresholds_document_fields_validate_in_declaration_order() {
    for (raw, expected) in [
        (
            r#"{"under_beams_deg":"bad","combust_deg":"bad","cazimi_deg":0}"#,
            "cazimi_deg: Input should be greater than 0 (got 0).",
        ),
        (
            r#"{"under_beams_deg":"bad","combust_deg":0,"cazimi_deg":1}"#,
            "combust_deg: Input should be greater than 0 (got 0).",
        ),
    ] {
        let error = serde_json::from_str::<SolarPhaseThresholds>(raw).unwrap_err();
        assert!(error.to_string().starts_with(expected), "{error}");
    }
    let error = serde_json::from_str::<SolarPhaseThresholds>(
        r#"{"under_beams_deg":0,"combust_deg":2,"cazimi_deg":"bad"}"#,
    )
    .unwrap_err();
    assert!(error.to_string().starts_with("cazimi_deg:"), "{error}");
    assert!(error.to_string().contains("expected f64"), "{error}");
    let admitted: SolarPhaseThresholds = serde_json::from_value(serde_json::json!({
        "cazimi_deg":" 1.0 ", "combust_deg":"0_2.0", "under_beams_deg":"3.0",
        "unused":"owned extra"
    }))
    .unwrap();
    assert_eq!(admitted, SolarPhaseThresholds::new(1.0, 2.0, 3.0).unwrap());
    assert_eq!(
        serde_json::to_value(admitted).unwrap(),
        serde_json::json!({
            "cazimi_deg":1.0, "combust_deg":2.0, "under_beams_deg":3.0
        })
    );
    let partial: SolarPhaseThresholds =
        serde_json::from_value(serde_json::json!({"cazimi_deg":true})).unwrap();
    assert_eq!(partial, SolarPhaseThresholds::new(1.0, 8.5, 17.0).unwrap());
    for field in ["cazimi_deg", "combust_deg", "under_beams_deg"] {
        let mut nullable = serde_json::json!({});
        nullable[field] = serde_json::Value::Null;
        let error = serde_json::from_value::<SolarPhaseThresholds>(nullable).unwrap_err();
        assert!(error.to_string().starts_with(field), "{error}");
    }
}

/// The actual collection field must use the same checked threshold reader;
/// no backend or planetary-phenomena operation participates in this admission.
#[test]
fn thresholds_nested_collection_uses_checked_deserializer() {
    use kerykeion_core::sky::phenomena::PlanetaryPhenomenaCollection;

    let document = serde_json::json!({
        "iso_datetime":"owned instant", "julian_day":1.0, "phenomena":[],
        "solar_phase_thresholds":{"cazimi_deg":0}
    });
    let error =
        serde_json::from_value::<PlanetaryPhenomenaCollection>(document.clone()).unwrap_err();
    assert_eq!(
        error.to_string(),
        "cazimi_deg: Input should be greater than 0 (got 0)."
    );
    let mut accepted = document;
    accepted["solar_phase_thresholds"] = serde_json::json!({
        "cazimi_deg":"1", "combust_deg":"2", "under_beams_deg":"3"
    });
    let collection: PlanetaryPhenomenaCollection = serde_json::from_value(accepted).unwrap();
    assert_eq!(
        collection.solar_phase_thresholds,
        SolarPhaseThresholds::new(1.0, 2.0, 3.0).unwrap()
    );
    assert!(collection.phenomena.is_empty());
}

#[test]
fn voc_bad_degrees_matches_pin_text() {
    use chrono::{TimeZone, Utc};
    let moment = Utc.with_ymd_and_hms(2024, 1, 1, 0, 0, 0).unwrap();
    let error = VocAspectEvent::new(VocPlanet::Mars, VocAspect::Trine, 90.0, moment).unwrap_err();
    assert_eq!(error.to_string(), "aspect_degrees must be 120 for 'trine'.");
    let fixture = cases();
    let reference_msg = fixture["voc_bad_degrees"]["msg"].as_str().unwrap();
    assert!(
        reference_msg.contains("aspect_degrees must be 120 for 'trine'."),
        "{reference_msg}"
    );
}

#[test]
fn lunar_missing_derived_fields_share_native_input_derivation() {
    // The shared before-validator fills legacy fields from the separation;
    // the former missing-major_phase refusal remains the red witness.
    let reference = cases()["lunar_derived"].clone();
    assert_eq!(reference["major_phase"].as_str().unwrap(), "Full Moon");
    let payload = serde_json::json!({
        "degrees_between_s_m": 200.0,
        "moon_phase": 15,
        "moon_emoji": "\u{1f315}",
        "moon_phase_name": "Full Moon",
    });
    let lunar = serde_json::from_value::<LunarPhase>(payload).unwrap();
    assert_eq!(
        lunar.major_phase.as_str(),
        reference["major_phase"].as_str().unwrap()
    );
    assert_eq!(
        serde_json::to_value(lunar.stage).unwrap(),
        reference["stage"]
    );
}

#[test]
fn lunar_full_payload_round_trips() {
    let payload = serde_json::json!({
        "degrees_between_s_m": 200.0,
        "moon_phase": 15,
        "moon_emoji": "\u{1f315}",
        "moon_phase_name": "Full Moon",
        "major_phase": "Full Moon",
        "stage": "waning",
    });
    let lunar: LunarPhase = serde_json::from_value(payload.clone()).unwrap();
    assert_eq!(serde_json::to_value(&lunar).unwrap(), payload);
}

/// Explicit phase literals bypass legacy derivation before numeric admission.
/// Strings and booleans must not start deriving fields after being converted.
#[test]
fn lunar_scalar_admission_preserves_the_raw_before_validator_gate() {
    let full = serde_json::json!({
        "degrees_between_s_m":200.0, "moon_phase":15, "moon_emoji":"\u{1f315}",
        "moon_phase_name":"Full Moon", "major_phase":"Full Moon", "stage":"waning"
    });
    for (degrees, day, expected_degrees, expected_day) in [
        (
            serde_json::json!(" 2_00.0 "),
            serde_json::json!("1_5.0"),
            200.0_f64,
            15_i64,
        ),
        (serde_json::json!(true), serde_json::json!(false), 1.0, 0),
    ] {
        let mut supplied = full.clone();
        supplied["degrees_between_s_m"] = degrees.clone();
        supplied["moon_phase"] = day;
        let lunar: LunarPhase = serde_json::from_value(supplied).unwrap();
        let mut expected = full.clone();
        expected["degrees_between_s_m"] = serde_json::json!(expected_degrees);
        expected["moon_phase"] = serde_json::json!(expected_day);
        assert_eq!(serde_json::to_value(lunar).unwrap(), expected);
        let mut incomplete = full.clone();
        incomplete["degrees_between_s_m"] = degrees;
        incomplete.as_object_mut().unwrap().remove("major_phase");
        incomplete.as_object_mut().unwrap().remove("stage");
        let prepared = LunarPhase::prepare_model_document(incomplete.clone()).unwrap();
        assert!(prepared.get("major_phase").is_none());
        assert!(prepared.get("stage").is_none());
        let error = serde_json::from_value::<LunarPhase>(incomplete).unwrap_err();
        assert!(
            error.to_string().contains("missing field `major_phase`"),
            "{error}"
        );
    }
    let mut legacy = full.clone();
    legacy["moon_phase"] = serde_json::json!("15");
    legacy.as_object_mut().unwrap().remove("major_phase");
    legacy.as_object_mut().unwrap().remove("stage");
    let lunar: LunarPhase = serde_json::from_value(legacy).unwrap();
    assert_eq!(serde_json::to_value(lunar).unwrap(), full);
    for (field, raw, expected) in [
        ("degrees_between_s_m", "2__00", "expected f64"),
        (
            "degrees_between_s_m",
            "Infinity",
            "non-finite model float fields are not supported",
        ),
        ("moon_phase", "15.5", "expected i64"),
        (
            "moon_phase",
            "9223372036854775808",
            "model integer outside native i64 capacity",
        ),
        ("stage", "unknown", "unknown variant"),
    ] {
        let mut malformed = full.clone();
        malformed[field] = serde_json::json!(raw);
        let error = serde_json::from_value::<LunarPhase>(malformed).unwrap_err();
        assert!(error.to_string().contains(expected), "{field}: {error}");
    }
    for field in ["degrees_between_s_m", "moon_phase", "major_phase", "stage"] {
        let mut null = full.clone();
        null[field] = serde_json::Value::Null;
        assert!(
            serde_json::from_value::<LunarPhase>(null).is_err(),
            "{field}"
        );
    }
}

/// Stored subjects consume the same lunar Deserialize owner without a chart
/// calculation or a separate scalar-normalization pass in the subject reader.
#[test]
fn lunar_nested_subject_document_uses_shared_scalar_admission() {
    let supplied = serde_json::json!({
        "degrees_between_s_m":" 2_00.0 ", "moon_phase":"1_5.0", "moon_emoji":"\u{1f315}",
        "moon_phase_name":"Full Moon", "major_phase":"Full Moon", "stage":"waning"
    });
    let mut document = load_document("validation/references/reference-aspects/first_subject.json");
    document["lunar_phase"] = supplied;
    let subject = subject_from_model_document(&document).unwrap();
    let lunar = subject.lunar_phase.as_ref().unwrap();
    assert_eq!(lunar.degrees_between_s_m, 200.0);
    assert_eq!(lunar.moon_phase, 15);
    assert_eq!(lunar.major_phase.as_str(), "Full Moon");
    assert_eq!(serde_json::to_value(lunar.stage).unwrap(), "waning");
    document["lunar_phase"]["moon_phase"] = serde_json::json!("15.5");
    assert!(subject_from_model_document(&document).is_err());
}

/// One owned overview input reaches each ordinary numeric declaration while
/// keeping numeric-looking string labels, enum names and nested model shapes.
fn moonphase_scalar_documents() -> (serde_json::Value, serde_json::Value) {
    let expected = serde_json::json!({
        "timestamp":15, "datestamp":"owned",
        "sun":{
            "position":{"altitude":12.5,"azimuth":12.5,"distance":12.5},
            "next_solar_eclipse":{"timestamp":15,"type":"owned"}
        },
        "moon":{
            "phase":12.5,"phase_name":"Full Moon","major_phase":"Full Moon",
            "stage":"waning","illumination":"1_0","age_days":15,
            "age_days_precise":12.5,"lunar_cycle":"1_0","emoji":"🌕",
            "zodiac":{"sun_sign":"Ari","moon_sign":"Tau"},
            "moonrise":"1_0","moonrise_timestamp":15,"moonset":"1_0","moonset_timestamp":15,
            "next_lunar_eclipse":{"timestamp":15,"type":"owned"},
            "detailed":{
                "position":{"altitude":12.5,"azimuth":12.5,"distance":12.5,
                    "parallactic_angle":12.5,"phase_angle":12.5},
                "visibility":{"visible_hours":12.5,"illumination":"1_0",
                    "viewing_conditions":{"phase_quality":"owned",
                        "recommended_equipment":{"telescope":"1_0"}}},
                "upcoming_phases":{"new_moon":{"last":{
                    "timestamp":15,"days_ago":15,"days_ahead":15,"name":"1_0"}}},
                "illumination_details":{"percentage":12.5,"visible_fraction":12.5,"phase_angle":12.5}
            },
            "events":{"moonrise_visible":true,"moonset_visible":true,
                "optimal_viewing_period":{"duration_hours":12.5,"recommendations":["1_0"]}}
        },
        "location":{"latitude":"1_0","longitude":"15.0","precision":15,"using_default_location":true}
    });
    let mut supplied = expected.clone();
    for path in [
        "/sun/position/altitude",
        "/sun/position/azimuth",
        "/sun/position/distance",
        "/moon/phase",
        "/moon/age_days_precise",
        "/moon/detailed/position/altitude",
        "/moon/detailed/position/azimuth",
        "/moon/detailed/position/distance",
        "/moon/detailed/position/parallactic_angle",
        "/moon/detailed/position/phase_angle",
        "/moon/detailed/visibility/visible_hours",
        "/moon/detailed/illumination_details/percentage",
        "/moon/detailed/illumination_details/visible_fraction",
        "/moon/detailed/illumination_details/phase_angle",
        "/moon/events/optimal_viewing_period/duration_hours",
    ] {
        *supplied.pointer_mut(path).unwrap() = serde_json::json!(" 1_2.5 ");
    }
    for path in [
        "/timestamp",
        "/sun/next_solar_eclipse/timestamp",
        "/moon/age_days",
        "/moon/moonrise_timestamp",
        "/moon/moonset_timestamp",
        "/moon/next_lunar_eclipse/timestamp",
        "/moon/detailed/upcoming_phases/new_moon/last/timestamp",
        "/moon/detailed/upcoming_phases/new_moon/last/days_ago",
        "/moon/detailed/upcoming_phases/new_moon/last/days_ahead",
        "/location/precision",
    ] {
        *supplied.pointer_mut(path).unwrap() = serde_json::json!("1_5.0");
    }
    for path in [
        "/moon/events/moonrise_visible",
        "/moon/events/moonset_visible",
        "/location/using_default_location",
    ] {
        *supplied.pointer_mut(path).unwrap() = serde_json::json!("TrUe");
    }
    (supplied, expected)
}

#[test]
fn moonphase_scalar_leaf_models_use_the_shared_type_readers() {
    use kerykeion_core::sky::moon_phase::{
        MoonPhaseEventMoment, MoonPhaseEvents, MoonPhaseSunPosition,
    };

    let position: MoonPhaseSunPosition = serde_json::from_value(serde_json::json!({
        "altitude":" 1_2.5 ","azimuth":false,"distance":"1"
    }))
    .unwrap();
    assert_eq!(
        serde_json::to_value(position).unwrap(),
        serde_json::json!({
            "altitude":12.5,"azimuth":0.0,"distance":1.0
        })
    );
    let event: MoonPhaseEventMoment = serde_json::from_value(serde_json::json!({
        "timestamp":"1_5.0","days_ago":"-2","days_ahead":true,"name":"1_0"
    }))
    .unwrap();
    assert_eq!(
        serde_json::to_value(event).unwrap(),
        serde_json::json!({
            "timestamp":15,"days_ago":-2,"days_ahead":1,"name":"1_0"
        })
    );
    let flags: MoonPhaseEvents = serde_json::from_value(serde_json::json!({
        "moonrise_visible":"TrUe","moonset_visible":0
    }))
    .unwrap();
    assert_eq!(
        serde_json::to_value(flags).unwrap(),
        serde_json::json!({
            "moonrise_visible":true,"moonset_visible":false
        })
    );
    for raw in [
        serde_json::json!({}),
        serde_json::json!({"altitude":null,"azimuth":null,"distance":null}),
    ] {
        let position: MoonPhaseSunPosition = serde_json::from_value(raw).unwrap();
        assert_eq!(
            serde_json::to_value(position).unwrap(),
            serde_json::json!({})
        );
    }
}

#[test]
fn moonphase_scalar_overview_keeps_all_nested_fields_and_context_ingress() {
    use kerykeion_core::sky::moon_phase::MoonPhaseOverview;

    let (supplied, expected) = moonphase_scalar_documents();
    let model: MoonPhaseOverview = serde_json::from_value(supplied).unwrap();
    assert_eq!(serde_json::to_value(&model).unwrap(), expected);
    let context = kerykeion_core::subjects::context::moon_phase_overview_to_context(&model);
    assert!(context.starts_with("<moon_phase_overview timestamp=\"15\" datestamp=\"owned\">"));
    assert!(context.contains("<age_days>15</age_days>"));
}

#[test]
fn moonphase_scalar_overview_keeps_required_null_literal_and_capacity_boundaries() {
    use kerykeion_core::sky::moon_phase::MoonPhaseOverview;

    let (supplied, _) = moonphase_scalar_documents();
    for (path, raw, expected) in [
        ("/sun/position/altitude", "1__2.5", "expected f64"),
        (
            "/moon/detailed/illumination_details/percentage",
            "Infinity",
            "non-finite model float fields are not supported",
        ),
        (
            "/moon/detailed/upcoming_phases/new_moon/last/days_ago",
            "1.5",
            "expected i64",
        ),
        (
            "/timestamp",
            "9223372036854775808",
            "model integer outside native i64 capacity",
        ),
        (
            "/moon/events/moonrise_visible",
            " true ",
            "expected a boolean",
        ),
        ("/moon/stage", "unknown", "unknown variant"),
    ] {
        let mut malformed = supplied.clone();
        *malformed.pointer_mut(path).unwrap() = serde_json::json!(raw);
        let error = serde_json::from_value::<MoonPhaseOverview>(malformed).unwrap_err();
        assert!(error.to_string().contains(expected), "{path}: {error}");
    }
    let base = serde_json::json!({"timestamp":0,"datestamp":"owned","moon":{}});
    let model: MoonPhaseOverview = serde_json::from_value(base.clone()).unwrap();
    assert_eq!(serde_json::to_value(model).unwrap(), base);
    for field in ["timestamp", "datestamp", "moon"] {
        let mut missing = base.clone();
        missing.as_object_mut().unwrap().remove(field);
        assert!(
            serde_json::from_value::<MoonPhaseOverview>(missing).is_err(),
            "{field}"
        );
        let mut null = base.clone();
        null[field] = serde_json::Value::Null;
        assert!(
            serde_json::from_value::<MoonPhaseOverview>(null).is_err(),
            "{field}"
        );
    }
    for path in [
        "/sun/position/altitude",
        "/moon/detailed/upcoming_phases/new_moon/last/days_ago",
        "/moon/events/moonrise_visible",
    ] {
        let mut nullable = supplied.clone();
        *nullable.pointer_mut(path).unwrap() = serde_json::Value::Null;
        let model: MoonPhaseOverview = serde_json::from_value(nullable).unwrap();
        assert!(
            serde_json::to_value(model).unwrap().pointer(path).is_none(),
            "{path}"
        );
    }
    let mut wrong_string = supplied;
    wrong_string["location"]["latitude"] = serde_json::json!(15);
    assert!(serde_json::from_value::<MoonPhaseOverview>(wrong_string).is_err());
}

#[test]
fn settings_point_is_active_omitted_when_none() {
    // Adaptation: the pin's default dump carries "is_active": null (see
    // fixture); Rust omits it, like exclude_none=True. Explicit null and
    // explicit bool both deserialize.
    let reference = cases()["settings_point_is_active"].clone();
    assert!(reference["present"].as_bool().unwrap());
    assert!(reference["value"].is_null());
    let point = CelestialPointSetting {
        id: 0,
        name: "Sun".to_owned(),
        color: "#fff".to_owned(),
        element_points: 10,
        label: "Sun".to_owned(),
        is_active: None,
        glyph_id: None,
    };
    let value = serde_json::to_value(&point).unwrap();
    assert!(!value.as_object().unwrap().contains_key("is_active"));
    let from_null: CelestialPointSetting = serde_json::from_str(
        r##"{"id":0,"name":"Sun","color":"#fff","element_points":10,
            "label":"Sun","is_active":null}"##,
    )
    .unwrap();
    assert_eq!(from_null.is_active, None);
}

#[test]
fn naive_sun_time_is_rejected() {
    // Both sides refuse a naive datetime; only the error type differs
    // (pydantic ValidationError vs serde parse error).
    assert_eq!(
        cases()["naive_datetime"]["error"].as_str().unwrap(),
        "ValidationError"
    );
    let error = serde_json::from_str::<MoonPhaseSunInfo>(r#"{"sunrise": "2024-01-01T06:00:00"}"#)
        .unwrap_err();
    // Rejected either way; the message is chrono's, not the pin's
    // "sun times must be timezone-aware datetimes".
    assert!(!error.to_string().is_empty());
    let aware: MoonPhaseSunInfo =
        serde_json::from_str(r#"{"sunrise": "2024-01-01T06:00:00+01:00"}"#).unwrap();
    assert!(aware.sunrise.is_some());
}

fn sun_info_with_day_length(micros: i64) -> MoonPhaseSunInfo {
    MoonPhaseSunInfo {
        sunrise: None,
        sunset: None,
        solar_noon: None,
        day_length: Some(chrono::Duration::microseconds(micros)),
        position: None,
        next_solar_eclipse: None,
    }
}

#[test]
fn day_length_emitter_matches_pin_strings() {
    let reference = cases();
    let shapes = reference["day_length_shapes"].as_array().unwrap();
    assert!(!shapes.is_empty());
    for shape in shapes {
        let micros = shape["micros"].as_i64().unwrap();
        let pin_iso = shape["iso"].as_str().unwrap();
        // Rust emits the pin's exact ISO-8601 string ...
        let value = serde_json::to_value(sun_info_with_day_length(micros)).unwrap();
        assert_eq!(value["day_length"].as_str().unwrap(), pin_iso, "{micros}");
        // ... and parses it back to the same instant count.
        let parsed = parse_iso_duration(pin_iso).unwrap();
        assert_eq!(parsed.num_microseconds().unwrap(), micros, "{pin_iso}");
    }
}

#[test]
fn day_length_number_input_matches_pin() {
    let reference = cases()["day_length_number_input"].clone();
    let micros = reference["micros"].as_i64().unwrap();
    let pin_iso = reference["iso"].as_str().unwrap();
    let info: MoonPhaseSunInfo = serde_json::from_str(r#"{"day_length": 37443.5}"#).unwrap();
    assert_eq!(info.day_length.unwrap().num_microseconds().unwrap(), micros);
    let value = serde_json::to_value(&info).unwrap();
    assert_eq!(value["day_length"].as_str().unwrap(), pin_iso);
}

#[test]
fn day_length_bool_inputs_use_shared_seconds_admission() {
    let reference = cases()["day_length_bool"].clone();
    assert!(reference["accepted"].as_bool().unwrap());
    assert_eq!(reference["iso"].as_str().unwrap(), "PT1S");
    for (raw, seconds, iso) in [(true, 1, "PT1S"), (false, 0, "PT0S")] {
        let lunar: MoonPhaseSunInfo =
            serde_json::from_value(serde_json::json!({"day_length":raw})).unwrap();
        let solar: SunTimes = serde_json::from_value(serde_json::json!({
            "date":"owned civil date", "timezone":"UTC", "latitude":0.0,
            "longitude":0.0, "day_length":raw
        }))
        .unwrap();
        assert_eq!(lunar.day_length.unwrap().num_seconds(), seconds);
        assert_eq!(solar.day_length.unwrap().num_seconds(), seconds);
        assert_eq!(serde_json::to_value(lunar).unwrap()["day_length"], iso);
        assert_eq!(serde_json::to_value(solar).unwrap()["day_length"], iso);
    }
}

#[test]
fn suntimes_scalar_admission_preserves_defaults_and_checked_errors() {
    let supplied = serde_json::json!({
        "date":"owned civil date", "timezone":"UTC", "latitude":" 1_2.5 ",
        "longitude":"-0.0", "is_polar_day":"TrUe", "is_polar_night":0,
        "day_length":1.5, "unused":"owned extra"
    });
    let solar: SunTimes = serde_json::from_value(supplied.clone()).unwrap();
    assert_eq!(solar.latitude, 12.5);
    assert_eq!(solar.longitude.to_bits(), (-0.0_f64).to_bits());
    assert!(solar.is_polar_day);
    assert!(!solar.is_polar_night);
    assert_eq!(
        solar.day_length.unwrap().num_microseconds(),
        Some(1_500_000)
    );
    assert!(
        !serde_json::to_value(solar)
            .unwrap()
            .as_object()
            .unwrap()
            .contains_key("unused")
    );
    let base = serde_json::json!({
        "date":"owned civil date", "timezone":"UTC", "latitude":12.5, "longitude":0.0
    });
    for day_length in [None, Some(serde_json::Value::Null)] {
        let mut nullable = base.clone();
        if let Some(value) = day_length {
            nullable["day_length"] = value;
        }
        let solar: SunTimes = serde_json::from_value(nullable).unwrap();
        assert_eq!(solar.day_length, None);
        assert!(!solar.is_polar_day);
        assert!(!solar.is_polar_night);
    }
    for (field, raw, message) in [
        ("latitude", "1__2.5", "expected f64"),
        (
            "longitude",
            "Infinity",
            "non-finite model float fields are not supported",
        ),
        ("is_polar_day", " true ", "expected a boolean"),
        ("is_polar_night", "unknown", "expected a boolean"),
    ] {
        let mut malformed = base.clone();
        malformed[field] = serde_json::json!(raw);
        let error = serde_json::from_value::<SunTimes>(malformed).unwrap_err();
        assert!(error.to_string().contains(message), "{field}: {error}");
    }
    for field in ["latitude", "longitude", "is_polar_day", "is_polar_night"] {
        let mut null = base.clone();
        null[field] = serde_json::Value::Null;
        assert!(serde_json::from_value::<SunTimes>(null).is_err(), "{field}");
    }
    for field in ["date", "timezone", "latitude", "longitude"] {
        let mut missing = base.clone();
        missing.as_object_mut().unwrap().remove(field);
        assert!(
            serde_json::from_value::<SunTimes>(missing).is_err(),
            "{field}"
        );
    }
}

#[test]
fn day_length_dict_and_garbage_are_rejected_both_sides() {
    assert_eq!(
        cases()["day_length_dict"]["error"].as_str().unwrap(),
        "ValidationError"
    );
    assert_eq!(
        cases()["day_length_garbage"]["error"].as_str().unwrap(),
        "ValidationError"
    );
    let error =
        serde_json::from_str::<MoonPhaseSunInfo>(r#"{"day_length": {"x": 1}}"#).unwrap_err();
    assert!(!error.to_string().is_empty());
    let error = serde_json::from_str::<MoonPhaseSunInfo>(r#"{"day_length": "not-a-duration"}"#)
        .unwrap_err();
    assert!(
        error.to_string().contains("invalid ISO-8601 duration"),
        "{error}"
    );
    // Explicit null still deserializes to `None` on both sides.
    let info: MoonPhaseSunInfo = serde_json::from_str(r#"{"day_length": null}"#).unwrap();
    assert_eq!(info.day_length, None);
}

#[test]
fn suntimes_missing_required_field_is_rejected_both_sides() {
    assert_eq!(
        cases()["suntimes_missing_field"]["error"].as_str().unwrap(),
        "ValidationError"
    );
    let error = serde_json::from_value::<SunTimes>(serde_json::json!({
        "timezone": "UTC", "latitude": 0.0, "longitude": 0.0,
    }))
    .unwrap_err();
    assert!(error.to_string().contains("date"), "{error}");
}

#[test]
fn lunar_bad_enum_is_rejected_both_sides() {
    assert_eq!(
        cases()["bad_enum"]["error"].as_str().unwrap(),
        "ValidationError"
    );
    let error = serde_json::from_value::<LunarPhase>(serde_json::json!({
        "degrees_between_s_m": 200.0,
        "moon_phase": 15,
        "moon_emoji": "\u{1f315}",
        "moon_phase_name": "Not A Phase",
        "major_phase": "Full Moon",
        "stage": "waning",
    }))
    .unwrap_err();
    assert!(error.to_string().contains("unknown variant"), "{error}");
}

// ---------------------------------------------------------------------------
// Subject-family model validators: strict ayanamsa invariant,
// coincident-group shape, pre-a88 derivation and the composite frame rule,
// all byte-exact against `validation/references/reference-serialization/cases.json`
// (pin probes in `tools/reference/dump_serialization_reference.py`).
// ---------------------------------------------------------------------------

/// Run one `subject_ayanamsa` fixture arm: refusals compare byte-exact,
/// accepted arms compare the verdict.
fn check_ayanamsa_arm(
    fixture: &serde_json::Value,
    key: &str,
    zodiac_type: ZodiacType,
    sidereal_mode: Option<SiderealMode>,
    custom_ayanamsa_t0: Option<f64>,
    custom_ayanamsa_ayan_t0: Option<f64>,
) {
    let result = validate_ayanamsa_fields(
        zodiac_type,
        sidereal_mode,
        custom_ayanamsa_t0,
        custom_ayanamsa_ayan_t0,
    );
    let reference = &fixture[key];
    match result {
        Ok(()) => assert!(
            reference["accepted"].as_bool().unwrap(),
            "{key}: pin refuses, Rust accepts"
        ),
        Err(error) => assert_eq!(
            error.to_string(),
            reference["msg"].as_str().unwrap(),
            "{key}"
        ),
    }
}

#[test]
fn subject_ayanamsa_matrix_matches_pin() {
    let fixture = cases()["subject_ayanamsa"].clone();
    // Only direct/manual construction reaches the model without the
    // factory default: sidereal without a mode is refused ...
    check_ayanamsa_arm(
        &fixture,
        "sidereal_without_mode",
        ZodiacType::Sidereal,
        None,
        None,
        None,
    );
    // ... USER without both epoch numbers is refused ...
    check_ayanamsa_arm(
        &fixture,
        "user_without_pair",
        ZodiacType::Sidereal,
        Some(SiderealMode::User),
        Some(2451545.0),
        None,
    );
    // ... and a lone epoch number is refused on any zodiac ...
    check_ayanamsa_arm(
        &fixture,
        "lone_t0",
        ZodiacType::Tropical,
        None,
        Some(2451545.0),
        None,
    );
    check_ayanamsa_arm(
        &fixture,
        "lone_ayan_t0",
        ZodiacType::Tropical,
        None,
        None,
        Some(24.0),
    );
    // ... while both-set, both-absent and named modes validate.
    check_ayanamsa_arm(
        &fixture,
        "pair_set",
        ZodiacType::Tropical,
        None,
        Some(2451545.0),
        Some(24.0),
    );
    check_ayanamsa_arm(
        &fixture,
        "both_absent",
        ZodiacType::Tropical,
        None,
        None,
        None,
    );
    check_ayanamsa_arm(
        &fixture,
        "sidereal_named",
        ZodiacType::Sidereal,
        Some(SiderealMode::Lahiri),
        None,
        None,
    );
}

/// Run one `coincident_group_shape` fixture arm: refusals compare
/// byte-exact (the pin's `{group}` list rendering matches Rust's
/// `{:?}` on the integer vecs), accepted arms compare the verdict.
fn check_group_arm(fixture: &serde_json::Value, key: &str, groups: Vec<Vec<u8>>) {
    let result = check_coincident_groups(&groups);
    let reference = &fixture[key];
    match result {
        Ok(()) => assert!(
            reference["accepted"].as_bool().unwrap(),
            "{key}: pin refuses, Rust accepts"
        ),
        Err(error) => assert_eq!(
            error.to_string(),
            reference["msg"].as_str().unwrap(),
            "{key}"
        ),
    }
}

#[test]
fn coincident_group_shape_matches_pin() {
    let fixture = cases()["coincident_group_shape"].clone();
    check_group_arm(&fixture, "singleton", vec![vec![1]]);
    check_group_arm(&fixture, "unsorted", vec![vec![3, 2]]);
    check_group_arm(&fixture, "shared_house", vec![vec![1, 2], vec![2, 3]]);
    check_group_arm(&fixture, "house_zero", vec![vec![0, 1]]);
    check_group_arm(&fixture, "house_thirteen", vec![vec![1, 13]]);
    check_group_arm(&fixture, "two_groups", vec![vec![2, 3], vec![5, 6]]);
}

/// Twelve-cusp house ring with the second cusp overridden, mirroring the
/// pin probe's `distinct`/`crowded` payloads.
fn cusp_ring(second: serde_json::Value) -> serde_json::Map<String, serde_json::Value> {
    let names = [
        "first", "second", "third", "fourth", "fifth", "sixth", "seventh", "eighth", "ninth",
        "tenth", "eleventh", "twelfth",
    ];
    let mut document = serde_json::Map::new();
    for (index, name) in names.iter().enumerate() {
        let abs_pos = if *name == "second" {
            second.clone()
        } else {
            serde_json::json!(index as f64 * 30.0)
        };
        document.insert(
            format!("{name}_house"),
            serde_json::json!({ "abs_pos": abs_pos }),
        );
    }
    document
}

#[test]
fn coincident_prea88_derivation_matches_pin() {
    let fixture = cases()["coincident_prea88"].clone();
    // Twelve distinct cusps read back as no groups ...
    let mut distinct = cusp_ring(serde_json::json!(30.0));
    derive_coincident_groups(&mut distinct).unwrap();
    assert_eq!(distinct["coincident_house_cusps"], fixture["distinct"]);
    // ... crowded cusps read back as the pin's grouping ...
    let mut crowded = cusp_ring(serde_json::json!(0.0));
    derive_coincident_groups(&mut crowded).unwrap();
    assert_eq!(crowded["coincident_house_cusps"], fixture["crowded"]);
    // ... a JSON producer may have written the degrees as strings ...
    let mut string_deg = cusp_ring(serde_json::json!("0.0"));
    derive_coincident_groups(&mut string_deg).unwrap();
    assert_eq!(
        string_deg["coincident_house_cusps"],
        fixture["string_degrees"]
    );
    // ... a payload naming the field (even as []) is taken at its word ...
    let mut named = cusp_ring(serde_json::json!(0.0));
    named.insert("coincident_house_cusps".to_owned(), serde_json::json!([]));
    derive_coincident_groups(&mut named).unwrap();
    assert_eq!(named["coincident_house_cusps"], fixture["named_empty"]);
    // ... an explicit null reads as absent, like the pin's `is not None` ...
    let mut nulled = cusp_ring(serde_json::json!(0.0));
    nulled.insert("coincident_house_cusps".to_owned(), serde_json::Value::Null);
    derive_coincident_groups(&mut nulled).unwrap();
    assert_eq!(nulled["coincident_house_cusps"], fixture["named_null"]);
    // ... and a non-chart payload passes through untouched.
    let mut non_chart = serde_json::Map::new();
    non_chart.insert("name".to_owned(), serde_json::json!("x"));
    derive_coincident_groups(&mut non_chart).unwrap();
    assert_eq!(
        non_chart.contains_key("coincident_house_cusps"),
        fixture["non_chart"]
    );
}

/// Legacy cusp derivation uses the shared native Python-float grammar before
/// the existing grouping stage. Invalid strings retain the source's filtered
/// document result; explicit groups still bypass degree conversion.
#[test]
fn coincident_derivation_numeric_string_grammar_is_pinned() {
    for degree in [" 0.0 ", "0_0.0"] {
        let mut document = cusp_ring(serde_json::json!(degree));
        derive_coincident_groups(&mut document).unwrap();
        assert_eq!(
            document["coincident_house_cusps"],
            serde_json::json!([[1, 2]]),
            "accepted degree spelling {degree:?}",
        );
        assert_eq!(document["second_house"]["abs_pos"], degree);
    }
    for degree in ["0__0.0", "0_.0", "not-a-number"] {
        let mut document = cusp_ring(serde_json::json!(degree));
        let filtered = document.clone();
        document.insert("coincident_house_cusps".into(), serde_json::Value::Null);
        derive_coincident_groups(&mut document).unwrap();
        assert_eq!(document, filtered, "invalid degree spelling {degree:?}");
    }
    let mut explicit = cusp_ring(serde_json::json!("not-a-number"));
    explicit.insert("coincident_house_cusps".into(), serde_json::json!([[1, 2]]));
    let original = explicit.clone();
    derive_coincident_groups(&mut explicit).unwrap();
    assert_eq!(explicit, original);
    // The shared typed primitive now reads booleans like the source float().
    let mut boolean = cusp_ring(serde_json::json!(0.0));
    boolean.insert("second_house".into(), serde_json::json!({"abs_pos": true}));
    derive_coincident_groups(&mut boolean).unwrap();
    assert!(boolean.contains_key("coincident_house_cusps"));
    // An explicit null with no derivable cusps is refused at deserialization
    // (the pin strips the null and refuses on the required houses instead —
    // both sides refuse, with different sentences).
    let mut non_chart = serde_json::Map::new();
    non_chart.insert("name".to_owned(), serde_json::json!("x"));
    non_chart.insert("coincident_house_cusps".to_owned(), serde_json::Value::Null);
    assert!(subject_from_model_document(&serde_json::Value::Object(non_chart)).is_err());
}

fn load_document(path: &str) -> serde_json::Value {
    let text = std::fs::read_to_string(workspace().join(path)).unwrap();
    serde_json::from_str(&text).unwrap()
}

#[test]
fn subject_document_entry_point_matches_pin() {
    // A genuine pin-serialized subject validates untouched ...
    let document = load_document("validation/references/reference-aspects/first_subject.json");
    let subject = subject_from_model_document(&document).unwrap();
    assert!(subject.coincident_house_cusps.is_empty());
    // ... a payload predating the field reads its groups off the cusps ...
    let mut stripped = document.clone();
    stripped
        .as_object_mut()
        .unwrap()
        .remove("coincident_house_cusps");
    let derived = subject_from_model_document(&stripped).unwrap();
    assert!(derived.coincident_house_cusps.is_empty());
    // ... an explicit null reads as absent too ...
    let mut nulled = document.clone();
    nulled
        .as_object_mut()
        .unwrap()
        .insert("coincident_house_cusps".to_owned(), serde_json::Value::Null);
    let nulled_subject = subject_from_model_document(&nulled).unwrap();
    assert!(nulled_subject.coincident_house_cusps.is_empty());
    // ... a malformed group is refused with the pin's sentence ...
    let mut crowded = document.clone();
    crowded.as_object_mut().unwrap().insert(
        "coincident_house_cusps".to_owned(),
        serde_json::json!([[1]]),
    );
    let error = subject_from_model_document(&crowded).unwrap_err();
    let rule_message = cases()["coincident_group_shape"]["singleton"]["msg"]
        .as_str()
        .unwrap()
        .to_owned();
    let kerykeion_core::KerykeionError::InvalidConfiguration(message) = error else {
        panic!("expected a native Kerykeion model-rule error");
    };
    assert_eq!(message, rule_message);
    // ... sidereal without a mode is refused ...
    let mut sidereal = document.clone();
    sidereal
        .as_object_mut()
        .unwrap()
        .insert("zodiac_type".to_owned(), serde_json::json!("Sidereal"));
    let error = subject_from_model_document(&sidereal).unwrap_err();
    let rule_message = cases()["subject_ayanamsa"]["sidereal_without_mode"]["msg"]
        .as_str()
        .unwrap()
        .to_owned();
    let kerykeion_core::KerykeionError::InvalidConfiguration(message) = error else {
        panic!("expected a native Kerykeion model-rule error");
    };
    assert_eq!(message, rule_message);
    // ... and a lone epoch number is refused on any zodiac.
    let mut lone = document.clone();
    lone.as_object_mut().unwrap().insert(
        "custom_ayanamsa_t0".to_owned(),
        serde_json::json!(2451545.0),
    );
    let error = subject_from_model_document(&lone).unwrap_err();
    let rule_message = cases()["subject_ayanamsa"]["lone_t0"]["msg"]
        .as_str()
        .unwrap()
        .to_owned();
    let kerykeion_core::KerykeionError::InvalidConfiguration(message) = error else {
        panic!("expected a native Kerykeion model-rule error");
    };
    assert_eq!(message, rule_message);
}

#[test]
fn composite_document_entry_point_matches_pin() {
    // `CompositeSubject` is 107 KB (two full `Subject`s inline), so its
    // derived `Deserialize` visitor overflows the 2 MB debug test stack;
    // release builds deserialize the same documents on the default stack
    // (see `doc-coverage-core02.md` for the boxing follow-up). The
    // precedent for oversized-stack conformance threads is
    // `report_conformance.rs`.
    std::thread::Builder::new()
        .stack_size(64 * 1024 * 1024)
        .spawn(composite_document_entry_point_body)
        .unwrap()
        .join()
        .unwrap();
}

fn composite_document_entry_point_body() {
    let fixture = cases()["composite_frame"].clone();
    // Both genuine pin-serialized composites validate untouched ...
    let midpoint = load_document(
        "validation/references/reference-composite-chartdata/midpoint_composite.json",
    );
    let composite = composite_from_model_document(&midpoint).unwrap();
    assert!(composite.coincident_house_cusps.is_empty());
    let davison =
        load_document("validation/references/reference-composite-chartdata/davison_composite.json");
    composite_from_model_document(&davison).unwrap();
    // ... a pre-a86 midpoint payload carrying neither field still validates ...
    let mut neither = midpoint.clone();
    let map = neither.as_object_mut().unwrap();
    map.remove("house_anchor");
    map.remove("house_frame");
    composite_from_model_document(&neither).unwrap();
    assert!(fixture["midpoint_neither"]["accepted"].as_bool().unwrap());
    // ... while half-provenance and Davison frames are refused verbatim.
    let mut anchor_only = midpoint.clone();
    anchor_only
        .as_object_mut()
        .unwrap()
        .insert("house_frame".to_owned(), serde_json::Value::Null);
    let error = composite_from_model_document(&anchor_only).unwrap_err();
    let rule_message = fixture["midpoint_anchor_only"]["msg"]
        .as_str()
        .unwrap()
        .to_owned();
    let kerykeion_core::KerykeionError::InvalidConfiguration(message) = error else {
        panic!("expected a native Kerykeion model-rule error");
    };
    assert_eq!(message, rule_message);
    let mut frame_only = midpoint.clone();
    frame_only
        .as_object_mut()
        .unwrap()
        .insert("house_anchor".to_owned(), serde_json::Value::Null);
    frame_only
        .as_object_mut()
        .unwrap()
        .insert("house_frame".to_owned(), serde_json::json!("gapped"));
    let error = composite_from_model_document(&frame_only).unwrap_err();
    let rule_message = fixture["midpoint_frame_only"]["msg"]
        .as_str()
        .unwrap()
        .to_owned();
    let kerykeion_core::KerykeionError::InvalidConfiguration(message) = error else {
        panic!("expected a native Kerykeion model-rule error");
    };
    assert_eq!(message, rule_message);
    let mut davison_anchor = davison.clone();
    davison_anchor
        .as_object_mut()
        .unwrap()
        .insert("house_anchor".to_owned(), serde_json::json!("ascendant"));
    let error = composite_from_model_document(&davison_anchor).unwrap_err();
    let rule_message = fixture["davison_with_anchor"]["msg"]
        .as_str()
        .unwrap()
        .to_owned();
    let kerykeion_core::KerykeionError::InvalidConfiguration(message) = error else {
        panic!("expected a native Kerykeion model-rule error");
    };
    assert_eq!(message, rule_message);
    let mut davison_frame = davison.clone();
    davison_frame
        .as_object_mut()
        .unwrap()
        .insert("house_frame".to_owned(), serde_json::json!("anchored"));
    let error = composite_from_model_document(&davison_frame).unwrap_err();
    let rule_message = fixture["davison_with_frame"]["msg"]
        .as_str()
        .unwrap()
        .to_owned();
    let kerykeion_core::KerykeionError::InvalidConfiguration(message) = error else {
        panic!("expected a native Kerykeion model-rule error");
    };
    assert_eq!(message, rule_message);
    assert!(fixture["davison_clean"]["accepted"].as_bool().unwrap());
    assert!(fixture["midpoint_both"]["accepted"].as_bool().unwrap());
}

#[test]
fn composite_document_preserves_all_supplied_inherited_base_metadata() {
    let fields = serde_json::json!({
        "city":"Owned composite", "nation":"XX", "lng":34.5, "lat":12.25,
        "altitude":7.0, "tz_str":"Owned/Zone",
        "iso_formatted_local_datetime":"owned local ISO text",
        "iso_formatted_utc_datetime":"owned UTC ISO text", "julian_day":42.5,
        "day_of_week":"owned weekday", "ayanamsa_value":1.25,
        "nakshatra_ayanamsa":serde_json::to_value(SiderealMode::Lahiri).unwrap(),
        "nakshatra_ayanamsa_value":2.5,
        "ephemeris_warnings":[{"code":"owned", "point_name":"Sun", "body_id":0,
            "requested_jd":42.0, "message":"owned note", "coverage_start_jd":0.0,
            "coverage_end_jd":100.0}],
        "gauquelin_sector_cusps":[0.5,1.5],
        "nutation":{"true_obliquity":3.0,"mean_obliquity":4.0,
            "nutation_longitude":5.0,"nutation_obliquity":6.0}
    });
    assert_eq!(fields.as_object().unwrap().len(), 16);
    let mut differences = Vec::new();
    for kind in ["midpoint", "davison"] {
        let mut document = load_document(&format!(
            "validation/references/reference-composite-chartdata/{kind}_composite.json"
        ));
        for (name, value) in fields.as_object().unwrap() {
            document[name] = value.clone();
        }
        for name in ["year", "month", "day", "hour", "minute"] {
            document[name] = serde_json::json!("Source-unknown civil extra");
        }
        let actual = composite_from_model_document(&document).unwrap();
        let serialized = serde_json::to_value(&actual).unwrap();
        for (name, value) in fields.as_object().unwrap() {
            if serialized.get(name) != Some(value) {
                differences.push(format!("{kind}.{name}"));
            }
        }
        for name in [
            "year",
            "month",
            "day",
            "hour",
            "minute",
            "points",
            "houses",
            "davison_body",
        ] {
            assert!(serialized.get(name).is_none(), "{kind}.{name}");
        }
    }
    assert!(
        differences.is_empty(),
        "lost supplied fields: {differences:?}"
    );
}

#[test]
fn composite_davison_optional_metadata_does_not_require_a_recast_or_civil_parts() {
    const METADATA: [&str; 10] = [
        "city",
        "nation",
        "lng",
        "lat",
        "altitude",
        "tz_str",
        "iso_formatted_local_datetime",
        "iso_formatted_utc_datetime",
        "julian_day",
        "day_of_week",
    ];
    let original =
        load_document("validation/references/reference-composite-chartdata/davison_composite.json");
    let mut round_trips = Vec::new();
    for explicit_null in [false, true] {
        let mut document = original.clone();
        for name in METADATA {
            if explicit_null {
                document[name] = serde_json::Value::Null;
            } else {
                document.as_object_mut().unwrap().remove(name);
            }
        }
        let actual = composite_from_model_document(&document).unwrap();
        let serialized = serde_json::to_value(actual).unwrap();
        for name in METADATA {
            assert!(
                serialized.get(name).is_none_or(serde_json::Value::is_null),
                "{name}"
            );
        }
        assert_eq!(
            serialized["first_house"]["name"],
            document["first_house"]["name"]
        );
        assert_eq!(serialized["composite_chart_type"], "Davison");
        for name in [
            "year",
            "month",
            "day",
            "hour",
            "minute",
            "points",
            "houses",
            "davison_body",
        ] {
            assert!(serialized.get(name).is_none(), "{name}");
        }
        assert_eq!(
            serde_json::to_value(composite_from_model_document(&serialized).unwrap()).unwrap(),
            serialized
        );
        round_trips.push(serialized);
    }
    assert_eq!(round_trips[0], round_trips[1]);
}

#[test]
fn return_document_entry_point_matches_pin() {
    // PlanetReturnModel extends the dateless base; civil extras are ignored,
    // and its optional ISO text is stored without parsing or deriving parts.
    let genuine =
        load_document("validation/references/reference-return-chartdata/solar_return_subject.json");
    assert!(!genuine.as_object().unwrap().contains_key("year"));
    let returned = return_subject_from_model_document(&genuine).unwrap();
    let canonical = serde_json::to_value(&returned).unwrap();
    assert_eq!(canonical["return_type"], serde_json::json!("Solar"));
    for field in ["year", "month", "day", "hour", "minute"] {
        assert!(canonical.get(field).is_none(), "{field}");
    }
    let mut numeric_strings = genuine.clone();
    for field in ["lng", "lat", "julian_day"] {
        numeric_strings[field] = serde_json::json!(genuine[field].to_string());
    }
    let actual = return_subject_from_model_document(&numeric_strings).unwrap();
    assert_eq!(serde_json::to_value(actual).unwrap(), canonical);
    for value in [
        serde_json::Value::Null,
        serde_json::json!("not a civil integer"),
        serde_json::json!("9223372036854775808"),
    ] {
        let mut extras = genuine.clone();
        for field in ["year", "month", "day", "hour", "minute"] {
            extras[field] = value.clone();
        }
        let actual = return_subject_from_model_document(&extras).unwrap();
        assert_eq!(serde_json::to_value(actual).unwrap(), canonical);
    }
    let mut dateless = genuine.clone();
    dateless
        .as_object_mut()
        .unwrap()
        .remove("iso_formatted_local_datetime");
    let actual = return_subject_from_model_document(&dateless).unwrap();
    assert!(serde_json::to_value(actual).unwrap()["iso_formatted_local_datetime"].is_null());
    let mut nominal_iso = genuine.clone();
    nominal_iso["iso_formatted_local_datetime"] = serde_json::json!("owned opaque ISO text");
    let actual = return_subject_from_model_document(&nominal_iso).unwrap();
    assert_eq!(
        serde_json::to_value(actual).unwrap()["iso_formatted_local_datetime"],
        "owned opaque ISO text"
    );
    // The validator verdicts below run over a Rust-shaped return document
    // — a genuine pin subject ring plus the return slot — which both sides
    // read the same way.
    let mut document = load_document("validation/references/reference-aspects/first_subject.json");
    document
        .as_object_mut()
        .unwrap()
        .insert("return_type".to_owned(), serde_json::json!("Solar"));
    let returned = return_subject_from_model_document(&document).unwrap();
    assert!(returned.subject.coincident_house_cusps.is_empty());
    // ... while the flattened subject half gets the same verdicts.
    let mut crowded = document.clone();
    crowded.as_object_mut().unwrap().insert(
        "coincident_house_cusps".to_owned(),
        serde_json::json!([[1]]),
    );
    let error = return_subject_from_model_document(&crowded).unwrap_err();
    let rule_message = cases()["coincident_group_shape"]["singleton"]["msg"]
        .as_str()
        .unwrap()
        .to_owned();
    let kerykeion_core::KerykeionError::InvalidConfiguration(message) = error else {
        panic!("expected a native Kerykeion model-rule error");
    };
    assert_eq!(message, rule_message);
    let mut sidereal = document.clone();
    sidereal
        .as_object_mut()
        .unwrap()
        .insert("zodiac_type".to_owned(), serde_json::json!("Sidereal"));
    let error = return_subject_from_model_document(&sidereal).unwrap_err();
    let rule_message = cases()["subject_ayanamsa"]["sidereal_without_mode"]["msg"]
        .as_str()
        .unwrap()
        .to_owned();
    let kerykeion_core::KerykeionError::InvalidConfiguration(message) = error else {
        panic!("expected a native Kerykeion model-rule error");
    };
    assert_eq!(message, rule_message);
}

#[test]
fn return_optional_metadata_and_natal_required_metadata_keep_their_distinct_schemas() {
    // The Source base accepts missing and explicit-null location/instant data.
    // No importer may replace that absence with a place, instant or civil date.
    const RING: [&str; 10] = [
        "city",
        "nation",
        "lng",
        "lat",
        "altitude",
        "tz_str",
        "iso_formatted_local_datetime",
        "iso_formatted_utc_datetime",
        "julian_day",
        "day_of_week",
    ];
    let genuine =
        load_document("validation/references/reference-return-chartdata/solar_return_subject.json");
    let mut canonical = Vec::new();
    for explicit_null in [false, true] {
        let mut document = genuine.clone();
        for key in RING {
            if explicit_null {
                document[key] = serde_json::Value::Null;
            } else {
                document.as_object_mut().unwrap().remove(key);
            }
        }
        let returned = return_subject_from_model_document(&document).unwrap();
        let serialized = serde_json::to_value(&returned).unwrap();
        for key in RING {
            assert!(
                serialized.get(key).is_none_or(serde_json::Value::is_null),
                "{key}"
            );
        }
        for key in ["year", "month", "day", "hour", "minute"] {
            assert!(serialized.get(key).is_none(), "{key}");
        }
        assert_eq!(serialized["return_type"], "Solar");
        assert_eq!(serialized["active_points"], document["active_points"]);
        assert_eq!(
            serialized["first_house"]["name"],
            document["first_house"]["name"]
        );
        assert_eq!(
            serialized["first_house"]["abs_pos"],
            document["first_house"]["abs_pos"]
        );
        assert!(returned.require_julian_day().is_err());
        assert_eq!(
            serde_json::to_value(return_subject_from_model_document(&serialized).unwrap()).unwrap(),
            serialized
        );
        canonical.push(serialized);
    }
    assert_eq!(canonical[0], canonical[1]);
    let natal = load_document("validation/references/reference-aspects/first_subject.json");
    for key in RING
        .into_iter()
        .filter(|key| *key != "altitude")
        .chain(["year", "month", "day", "hour", "minute"])
    {
        let mut missing = natal.clone();
        missing.as_object_mut().unwrap().remove(key);
        assert!(serde_json::from_value::<Subject>(missing).is_err(), "{key}");
        let mut null = natal.clone();
        null[key] = serde_json::Value::Null;
        assert!(serde_json::from_value::<Subject>(null).is_err(), "{key}");
    }
}

#[test]
fn subject_optional_point_fields_keep_every_stored_value_and_borrow() {
    use kerykeion_core::foundation::points::AstrologicalPoint;

    type PointField = for<'a> fn(&'a Subject) -> &'a Option<ChartPoint>;

    // The spellings are the stored public fields, independently of point().
    macro_rules! declared_fields {
        ($($point:ident => $field:ident),+ $(,)?) => {
            [$({
                let get: PointField = |subject| &subject.$field;
                (AstrologicalPoint::$point, stringify!($field), get)
            }),+]
        };
    }
    let fields = declared_fields!(
        Sun => sun,
        Moon => moon,
        Mercury => mercury,
        Venus => venus,
        Mars => mars,
        Jupiter => jupiter,
        Saturn => saturn,
        Uranus => uranus,
        Neptune => neptune,
        Pluto => pluto,
        Ascendant => ascendant,
        Descendant => descendant,
        MediumCoeli => medium_coeli,
        ImumCoeli => imum_coeli,
        Chiron => chiron,
        Earth => earth,
        Pholus => pholus,
        MeanLilith => mean_lilith,
        TrueLilith => true_lilith,
        InterpolatedLilith => interpolated_lilith,
        MeanPriapus => mean_priapus,
        TruePriapus => true_priapus,
        InterpolatedPerigee => interpolated_perigee,
        WhiteMoon => white_moon,
        Ceres => ceres,
        Pallas => pallas,
        Juno => juno,
        Vesta => vesta,
        Eris => eris,
        Sedna => sedna,
        Haumea => haumea,
        Makemake => makemake,
        Ixion => ixion,
        Orcus => orcus,
        Quaoar => quaoar,
        Cupido => cupido,
        Hades => hades,
        Zeus => zeus,
        Kronos => kronos,
        Apollon => apollon,
        Admetos => admetos,
        Vulkanus => vulkanus,
        Poseidon => poseidon,
        ParsFortunae => pars_fortunae,
        ParsSpiritus => pars_spiritus,
        ParsAmoris => pars_amoris,
        ParsFidei => pars_fidei,
        Vertex => vertex,
        AntiVertex => anti_vertex,
        MeanNorthLunarNode => mean_north_lunar_node,
        TrueNorthLunarNode => true_north_lunar_node,
        MeanSouthLunarNode => mean_south_lunar_node,
        TrueSouthLunarNode => true_south_lunar_node,
    );

    let original = load_document("validation/references/reference-aspects/first_subject.json");
    let mut absent = original.clone();
    let mut nulled = original.clone();
    let mut populated = original;
    let mut longitude = 1.25;
    for (point, key, _) in fields {
        absent.as_object_mut().unwrap().remove(key);
        nulled[key] = serde_json::Value::Null;
        let stored =
            point_from_degree(longitude, point.as_str(), PointType::AstrologicalPoint).unwrap();
        populated[key] = serde_json::to_value(&stored).unwrap();
        // Distinct coordinates ensure no field or accessor aliases a neighbor.
        longitude += 1.0;
    }
    let missing: Subject = serde_json::from_value(absent).unwrap();
    let null: Subject = serde_json::from_value(nulled).unwrap();
    let mut subject: Subject = serde_json::from_value(populated.clone()).unwrap();
    let missing_json = serde_json::to_value(&missing).unwrap();
    let null_json = serde_json::to_value(&null).unwrap();
    let stored_json = serde_json::to_value(&subject).unwrap();

    for (point, key, get) in fields {
        assert!(get(&missing).is_none() && get(&null).is_none(), "{key}");
        assert!(
            missing.point(point).is_none() && null.point(point).is_none(),
            "{key}"
        );
        assert!(
            missing_json.get(key).is_none() && null_json.get(key).is_none(),
            "{key}"
        );
        assert_eq!(stored_json[key], populated[key], "{key}");
        let borrowed = subject.point(point).unwrap();
        assert!(
            std::ptr::eq(borrowed, get(&subject).as_ref().unwrap()),
            "{key}"
        );
        let stored_longitude = populated[key]["abs_pos"].as_f64().unwrap();
        assert_eq!(
            subject.point_longitude(point),
            Some(stored_longitude),
            "{key}"
        );
        let replacement = stored_longitude + 90.0;
        subject.point_mut(point).unwrap().abs_pos = replacement;
        assert_eq!(
            get(&subject).as_ref().unwrap().abs_pos,
            replacement,
            "{key}"
        );
    }
}

#[test]
fn subject_active_midpoints_missing_empty_and_null_follow_source() {
    let mut document = load_document("validation/references/reference-aspects/first_subject.json");
    document.as_object_mut().unwrap().remove("active_midpoints");
    let omitted: Subject = serde_json::from_value(document.clone()).unwrap();
    assert!(omitted.active_midpoints.is_empty());
    assert_eq!(
        serde_json::to_value(&omitted).unwrap()["active_midpoints"],
        serde_json::json!([])
    );

    document["active_midpoints"] = serde_json::json!([]);
    let explicit_empty: Subject = serde_json::from_value(document.clone()).unwrap();
    assert_eq!(explicit_empty.active_midpoints, omitted.active_midpoints);

    document["active_midpoints"] = serde_json::Value::Null;
    assert!(serde_json::from_value::<Subject>(document).is_err());
}

#[test]
fn subject_active_midpoints_preserve_pair_names_type_longitudes_and_order() {
    let mut document = load_document("validation/references/reference-aspects/first_subject.json");
    let points = vec![
        point_from_degree(359.5, "Sun_Moon_Midpoint", PointType::Midpoint).unwrap(),
        point_from_degree(0.5, "Mercury_Venus_Midpoint", PointType::Midpoint).unwrap(),
    ];
    document["active_midpoints"] = serde_json::to_value(&points).unwrap();
    let subject: Subject = serde_json::from_value(document).unwrap();
    assert_eq!(subject.active_midpoints, points);
    let serialized = serde_json::to_value(&subject).unwrap();
    assert_eq!(
        serialized["active_midpoints"][0]["name"],
        "Sun_Moon_Midpoint"
    );
    assert_eq!(serialized["active_midpoints"][0]["point_type"], "Midpoint");
    assert_eq!(serialized["active_midpoints"][1]["abs_pos"], 0.5);
    let roundtrip: Subject = serde_json::from_value(serialized).unwrap();
    assert_eq!(roundtrip.active_midpoints, points);
}

#[test]
fn suntimes_missing_polar_flags_default_false_like_pin() {
    // Pin `SunTimesModel.is_polar_day/is_polar_night` carry `= False`, so a
    // document without those keys validates with both `False`.
    let times: SunTimes = serde_json::from_value(serde_json::json!({
        "date": "2026-01-01", "timezone": "UTC",
        "latitude": 0.0, "longitude": 0.0,
    }))
    .unwrap();
    assert!(!times.is_polar_day);
    assert!(!times.is_polar_night);
}

#[test]
fn planetary_hours_missing_hours_defaults_empty_like_pin() {
    // Pin `PlanetaryHoursModel.hours` carries `Field(default_factory=list)`,
    // so a document without the key validates with an empty list.
    let hours: PlanetaryHours = serde_json::from_value(serde_json::json!({
        "date": "2026-01-01", "timezone": "UTC",
        "latitude": 41.9, "longitude": 12.5,
        "day_ruler": "Sun", "current_index": 1, "current_ruler": "Sun",
        "sunrise": "2026-01-01T06:00:00Z",
        "sunset": "2026-01-01T18:00:00Z",
        "next_sunrise": "2026-01-02T06:00:00Z",
    }))
    .unwrap();
    assert!(hours.hours.is_empty());
}

#[test]
fn point_sign_literal_and_optional_integer_storage_match_declarations() {
    for (input, expected) in [
        (serde_json::json!(0), 0_u8),
        (serde_json::json!(11), 11),
        (serde_json::json!(false), 0),
        (serde_json::json!(true), 1),
        (serde_json::json!(0.0), 0),
        (serde_json::json!(1.0), 1),
        (serde_json::json!(11.0), 11),
    ] {
        let mut input_document = minimal_point_json();
        input_document["sign_num"] = input;
        let point: ChartPoint = serde_json::from_value(input_document).unwrap();
        assert_eq!(point.sign_num, expected);
        assert_eq!(
            serde_json::to_value(point).unwrap()["sign_num"],
            serde_json::json!(expected)
        );
    }
    for input in [
        serde_json::json!(12),
        serde_json::json!(-1),
        serde_json::json!("0"),
        serde_json::json!("11"),
        serde_json::json!(0.5),
        serde_json::json!(12.0),
        serde_json::json!(-1.0),
        serde_json::Value::Null,
        serde_json::json!([]),
        serde_json::json!({}),
    ] {
        let mut document = minimal_point_json();
        document["sign_num"] = input;
        assert!(serde_json::from_value::<ChartPoint>(document).is_err());
    }
    let mut missing = minimal_point_json();
    missing.as_object_mut().unwrap().remove("sign_num");
    assert!(serde_json::from_value::<ChartPoint>(missing).is_err());
    for value in [-129_i64, 256] {
        let mut document = minimal_point_json();
        for field in [
            "decan_number",
            "dignity_score",
            "nakshatra_number",
            "nakshatra_pada",
        ] {
            document[field] = serde_json::json!(value);
        }
        let point: ChartPoint = serde_json::from_value(document).unwrap();
        let encoded = serde_json::to_value(point).unwrap();
        for field in [
            "decan_number",
            "dignity_score",
            "nakshatra_number",
            "nakshatra_pada",
        ] {
            assert_eq!(encoded[field], serde_json::json!(value));
        }
    }
}

#[test]
fn sun_times_admit_canonical_datetime_json_and_reject_naive_values() {
    // These bounded datetime-only cases use the same JSON ingress as the CLI.
    // They preserve the independent dependency observations without SDK code.
    let accepted = [
        (
            serde_json::json!("2025-01-01T06:00:00Z"),
            "2025-01-01T06:00:00+00:00",
        ),
        (
            serde_json::json!("2025-01-01T06:00:00+05:30"),
            "2025-01-01T06:00:00+05:30",
        ),
        (
            serde_json::json!("2025-01-01 06:00:00+00:00"),
            "2025-01-01T06:00:00+00:00",
        ),
        (
            serde_json::json!("2025-01-01t06:00:00z"),
            "2025-01-01T06:00:00+00:00",
        ),
        (
            serde_json::json!("2025-01-01T06:00+00:00"),
            "2025-01-01T06:00:00+00:00",
        ),
        (
            serde_json::json!("2025-01-01T06:00:00,1234567+00:00"),
            "2025-01-01T06:00:00.123456+00:00",
        ),
        (
            serde_json::json!("2025-01-01T06:00:00.1234567+00:00"),
            "2025-01-01T06:00:00.123456+00:00",
        ),
        (serde_json::json!(0), "1970-01-01T00:00:00+00:00"),
        (serde_json::json!(-1), "1969-12-31T23:59:59+00:00"),
        (serde_json::json!(0.25), "1970-01-01T00:00:00.250000+00:00"),
        (serde_json::json!(-0.25), "1969-12-31T23:59:59.250000+00:00"),
        (serde_json::json!(1735689600), "2025-01-01T00:00:00+00:00"),
        (
            serde_json::json!(1735689600000_i64),
            "2025-01-01T00:00:00+00:00",
        ),
        (serde_json::json!("1735689600"), "2025-01-01T00:00:00+00:00"),
        (
            serde_json::json!("1735689600000"),
            "2025-01-01T00:00:00+00:00",
        ),
        (
            serde_json::json!("0.25"),
            "1970-01-01T00:00:00.250000+00:00",
        ),
    ];
    for (raw, expected) in accepted {
        let expected = chrono::DateTime::parse_from_rfc3339(expected).unwrap();
        let model: MoonPhaseSunInfo = serde_json::from_value(serde_json::json!({
            "sunrise":raw,"sunset":raw,"solar_noon":raw
        }))
        .unwrap_or_else(|error| panic!("{raw}: {error}"));
        for value in [model.sunrise, model.sunset, model.solar_noon] {
            let value = value.unwrap();
            assert_eq!(value, expected, "{raw}");
            assert_eq!(value.offset(), expected.offset(), "{raw}");
        }
    }
    for raw in [
        serde_json::json!("20250101T060000Z"),
        serde_json::json!("2025-01-01"),
        serde_json::json!("2025-01-01T06:00:00"),
        serde_json::json!("1e3"),
        serde_json::json!(" 0 "),
        serde_json::json!(" 2025-01-01T06:00:00Z "),
        serde_json::json!("2025-02-30T06:00:00Z"),
        serde_json::json!("2025-01-01T06:00:00+24:00"),
        serde_json::json!(""),
        serde_json::json!(true),
        serde_json::json!(false),
        serde_json::json!([]),
        serde_json::json!({}),
        serde_json::json!(1000000000000000_i64),
    ] {
        for field in ["sunrise", "sunset", "solar_noon"] {
            let mut input = serde_json::json!({});
            input[field] = raw.clone();
            assert!(
                serde_json::from_value::<MoonPhaseSunInfo>(input).is_err(),
                "{field}: {raw}"
            );
        }
    }
    for input in [
        serde_json::json!({}),
        serde_json::json!({"sunrise":null,"sunset":null,"solar_noon":null}),
    ] {
        let model: MoonPhaseSunInfo = serde_json::from_value(input).unwrap();
        assert_eq!(model.sunrise, None);
        assert_eq!(model.sunset, None);
        assert_eq!(model.solar_noon, None);
    }
}

#[test]
fn subject_calendar_metadata_keeps_plain_integers_until_calculation() {
    // AstrologicalSubjectModel declares these five fields as plain required int:
    // source f7608a1, schemas/models.py SHA256 01bc6e00857f2a17...0fba330.
    // All geometry and labels below are independently owned, with no backend.
    let mut document = serde_json::json!({
        "name":"Manual subject", "city":"Owned", "nation":"XX", "lng":0.0, "lat":0.0,
        "tz_str":"UTC", "iso_formatted_local_datetime":"2000-01-01T00:00:30.5+00:00",
        "iso_formatted_utc_datetime":"2000-01-01T00:00:30.5+00:00", "julian_day":0.0,
        "day_of_week":"Monday", "zodiac_type":"Tropical", "houses_system_identifier":"P",
        "houses_system_name":"Owned", "perspective_type":"Apparent Geocentric",
        "year":2000, "month":1, "day":1, "hour":0, "minute":0, "is_diurnal":true,
        "houses_names_list":[], "active_points":[], "coincident_house_cusps":[]
    });
    for (index, house) in kerykeion_core::foundation::enums::HouseName::ORDERED
        .into_iter()
        .enumerate()
    {
        let name = house.as_str();
        document[name.to_lowercase()] = serde_json::json!({
            "name":name, "quality":"Cardinal", "element":"Fire", "sign":"Ari",
            "sign_num":0, "position":0.0, "abs_pos":(index as f64)*30.0,
            "emoji":"", "point_type":"House"
        });
        document["houses_names_list"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::json!(name));
    }
    let original = document.clone();
    let fields = ["year", "month", "day", "hour", "minute"];
    for (field, value) in fields.into_iter().zip([2147483648_i64, -1, 256, -129, 256]) {
        document[field] = serde_json::json!(value);
    }
    let subject: Subject = serde_json::from_value(document.clone()).unwrap();
    let serialized = serde_json::to_value(&subject).unwrap();
    for field in fields {
        assert_eq!(serialized[field], document[field], "{field}");
    }
    assert_eq!(
        serialized["iso_formatted_local_datetime"],
        original["iso_formatted_local_datetime"]
    );
    let report = kerykeion_core::reports::report::ReportGenerator::new(
        kerykeion_core::reports::report::ReportModel::Subject(&subject),
        false,
        None,
    )
    .subject_section(
        kerykeion_core::reports::report::subject_sections::SubjectSection::Data,
        None,
    )
    .unwrap();
    assert!(report.contains("256/-1/2147483648"), "{report}");
    assert!(report.contains("-129:256"), "{report}");

    // The old calendar-service signature stays fallible. Capacity checks occur
    // in operand order and never overwrite the nominal model fields or ISO.
    for field in fields {
        let subject: Subject = serde_json::from_value(document.clone()).unwrap();
        let before = serde_json::to_value(&subject).unwrap();
        let error = kerykeion_core::foundation::time::subject_local_moment(&subject).unwrap_err();
        assert!(matches!(
            &error,
            kerykeion_core::foundation::error::KerykeionError::InvalidDateTime(_)
        ));
        assert_eq!(
            error.to_string(),
            format!(
                "Invalid birth date/time component: subject {field} is outside native calendar integer capacity"
            )
        );
        assert_eq!(serde_json::to_value(&subject).unwrap(), before);
        document[field] = original[field].clone();
    }
    let ordinary: Subject = serde_json::from_value(document.clone()).unwrap();
    let (year, month, day, hour) =
        kerykeion_core::foundation::time::subject_local_moment(&ordinary).unwrap();
    assert_eq!((year, month, day), (2000, 1, 1));
    assert_eq!(hour, 30.5 / 3600.0);
    // BCE and the previous u8 capacity are transported without a new civil-range
    // validator. Individual calculating callers still own their domain checks.
    for (year, month, day, hour, minute) in [(-500_i64, 3, 21, 12, 30), (0, 0, 255, 255, 255)] {
        for (field, value) in fields.into_iter().zip([year, month, day, hour, minute]) {
            document[field] = serde_json::json!(value);
        }
        let subject: Subject = serde_json::from_value(document.clone()).unwrap();
        let actual = kerykeion_core::foundation::time::subject_local_moment(&subject).unwrap();
        assert_eq!(
            serde_json::json!([actual.0, i32::from(actual.1), i32::from(actual.2)]),
            serde_json::json!([year, month, day])
        );
        assert_eq!(actual.3, hour as f64 + minute as f64 / 60.0 + 30.5 / 3600.0);
    }
    for value in [i64::MIN, i64::MAX] {
        for field in fields {
            document[field] = serde_json::json!(value);
        }
        let subject: Subject = serde_json::from_value(document.clone()).unwrap();
        let serialized = serde_json::to_value(subject).unwrap();
        for field in fields {
            assert_eq!(serialized[field], serde_json::json!(value));
        }
    }
    // Required and explicit-null policies are unaffected by storage width.
    for field in fields {
        let mut missing = original.clone();
        missing.as_object_mut().unwrap().remove(field);
        assert!(
            serde_json::from_value::<Subject>(missing).is_err(),
            "{field}"
        );
        let mut null = original.clone();
        null[field] = serde_json::Value::Null;
        assert!(serde_json::from_value::<Subject>(null).is_err(), "{field}");
    }
}
// Auxiliary declarations use the same previously admitted scalar grammar as
// points and subject metadata. These owned records do not calculate a chart.
mod auxiliary_numeric_admission {
    use kerykeion_core::foundation::models::{
        EphemerisWarning, NutationObliquity, PolarHouseFallback, Subject,
    };
    use serde_json::{Value, json};

    fn documents() -> [(&'static str, Value, Value); 3] {
        [
            (
                "nutation",
                json!({
                    "true_obliquity":"\u{2003}+2_3.5e0\u{2003}",
                    "mean_obliquity":false,"nutation_longitude":24,
                    "nutation_obliquity":"-0.25"
                }),
                json!({
                    "true_obliquity":23.5,"mean_obliquity":0.0,
                    "nutation_longitude":24.0,"nutation_obliquity":-0.25
                }),
            ),
            (
                "warning",
                json!({
                    "code":"123","point_name":"owned point","body_id":"-2.0",
                    "requested_jd":"2_451_545.0","message":"owned omission",
                    "coverage_start_jd":false,"coverage_end_jd":"2_452_000.25"
                }),
                json!({
                    "code":"123","point_name":"owned point","body_id":-2,
                    "requested_jd":2451545.0,"message":"owned omission",
                    "coverage_start_jd":0.0,"coverage_end_jd":2452000.25
                }),
            ),
            (
                "fallback",
                json!({
                    "strategy":"owned strategy","requested_house_system_identifier":"123",
                    "used_house_system_identifier":"owned system","latitude":"1_20.5",
                    "used_latitude":false,"threshold":"6.7e1","obliquity":24,
                    "message":"owned substitution"
                }),
                json!({
                    "strategy":"owned strategy","requested_house_system_identifier":"123",
                    "used_house_system_identifier":"owned system","latitude":120.5,
                    "used_latitude":0.0,"threshold":67.0,"obliquity":24.0,
                    "affects":[],"message":"owned substitution"
                }),
            ),
        ]
    }

    fn read(model: &str, document: Value) -> serde_json::Result<Value> {
        match model {
            "nutation" => {
                serde_json::to_value(serde_json::from_value::<NutationObliquity>(document)?)
            }
            "warning" => {
                serde_json::to_value(serde_json::from_value::<EphemerisWarning>(document)?)
            }
            "fallback" => {
                serde_json::to_value(serde_json::from_value::<PolarHouseFallback>(document)?)
            }
            _ => unreachable!("owned auxiliary model"),
        }
    }

    #[test]
    fn auxiliary_models_admit_shared_numeric_scalars() {
        for (model, supplied, expected) in documents() {
            assert_eq!(read(model, supplied).unwrap(), expected, "{model}");
        }
        let (_, supplied, _) = documents()[1].clone();
        for (raw, expected) in [
            (json!(false), 0),
            (json!(true), 1),
            (json!(42.0), 42),
            (json!("\u{a0}+2_1.0\u{a0}"), 21),
            (json!("-2147483648"), i64::from(i32::MIN)),
            (json!("2147483647.0"), i64::from(i32::MAX)),
            (json!(i64::MIN), i64::MIN),
            (json!(i64::MAX), i64::MAX),
            (json!("-9223372036854775808"), i64::MIN),
            (json!("9223372036854775807.0"), i64::MAX),
        ] {
            let mut document = supplied.clone();
            document["body_id"] = raw;
            assert_eq!(read("warning", document).unwrap()["body_id"], expected);
        }
    }

    #[test]
    fn auxiliary_models_keep_missing_null_and_capacity_boundaries() {
        for (model, supplied, expected) in documents() {
            for (field, value) in expected.as_object().unwrap() {
                if !value.is_number() {
                    continue;
                }
                let optional = matches!(
                    field.as_str(),
                    "coverage_start_jd" | "coverage_end_jd" | "threshold" | "obliquity"
                );
                let mut absent = expected.clone();
                absent.as_object_mut().unwrap().remove(field);
                let mut null = expected.clone();
                null[field] = Value::Null;
                if optional {
                    assert_eq!(
                        read(model, absent.clone()).unwrap(),
                        absent,
                        "{model}.{field}"
                    );
                    assert_eq!(read(model, null).unwrap(), absent, "{model}.{field}");
                } else {
                    assert!(read(model, absent).is_err(), "missing {model}.{field}");
                    assert!(read(model, null).is_err(), "null {model}.{field}");
                }
                for raw in [json!([]), json!({}), json!("1__2.5")] {
                    let mut malformed = supplied.clone();
                    malformed[field] = raw;
                    assert!(read(model, malformed).is_err(), "{model}.{field}");
                }
                if field != "body_id" {
                    let mut non_finite = expected.clone();
                    non_finite[field] = json!("Infinity");
                    let error = read(model, non_finite).unwrap_err();
                    assert!(
                        error
                            .to_string()
                            .contains("non-finite model float fields are not supported"),
                        "{model}.{field}: {error}"
                    );
                }
            }
        }
        let (_, supplied, _) = documents()[1].clone();
        // The Source declaration is int, not a backend body-id enum. Preserve
        // the old i32 overflow operands as ordinary accepted model metadata.
        for (raw, expected) in [
            (json!(-2147483649_i64), -2147483649_i64),
            (json!(2147483648_i64), 2147483648_i64),
            (json!("-2147483649"), -2147483649_i64),
            (json!("2147483648.0"), 2147483648_i64),
        ] {
            let mut document = supplied.clone();
            document["body_id"] = raw;
            assert_eq!(read("warning", document).unwrap()["body_id"], expected);
        }
        for raw in [json!(1.5), json!("1.5"), json!("1e1"), json!("١")] {
            let mut document = supplied.clone();
            document["body_id"] = raw;
            assert!(read("warning", document).is_err());
        }
        for raw in [
            json!("9223372036854775808"),
            json!("-9223372036854775809"),
            json!(9223372036854775808_u64),
        ] {
            let mut beyond_shared_capacity = supplied.clone();
            beyond_shared_capacity["body_id"] = raw;
            let error = read("warning", beyond_shared_capacity).unwrap_err();
            assert!(
                error
                    .to_string()
                    .contains("model integer outside native i64 capacity"),
                "{error}"
            );
        }
    }

    #[test]
    fn subject_auxiliary_models_use_same_numeric_declarations() {
        let [
            (.., nutation, expected_nutation),
            (.., warning, expected_warning),
            (.., fallback, expected_fallback),
        ] = documents();
        let mut document =
            super::load_document("validation/references/reference-aspects/first_subject.json");
        document["nutation"] = nutation;
        document["ephemeris_warnings"] = json!([warning]);
        document["polar_house_fallbacks"] = json!([fallback]);
        // Both the direct typed subject and the actual stored-document ingress
        // consume the auxiliary declarations, with no second normalization pass.
        for subject in [
            serde_json::from_value::<Subject>(document.clone()).unwrap(),
            super::subject_from_model_document(&document).unwrap(),
        ] {
            assert_eq!(
                serde_json::to_value(subject.nutation.as_ref().unwrap()).unwrap(),
                expected_nutation
            );
            assert_eq!(
                serde_json::to_value(&subject.ephemeris_warnings).unwrap(),
                json!([expected_warning])
            );
            assert_eq!(
                serde_json::to_value(&subject.polar_house_fallbacks).unwrap(),
                json!([expected_fallback])
            );
        }
        for (raw, expected) in [
            (json!(-2147483649_i64), -2147483649_i64),
            (json!(2147483648_i64), 2147483648_i64),
            (json!("-2147483649"), -2147483649_i64),
            (json!("2147483648"), 2147483648_i64),
            (json!(i64::MIN), i64::MIN),
            (json!(i64::MAX), i64::MAX),
            (json!("-9223372036854775808"), i64::MIN),
            (json!("9223372036854775807.0"), i64::MAX),
        ] {
            document["ephemeris_warnings"][0]["body_id"] = raw;
            for subject in [
                serde_json::from_value::<Subject>(document.clone()).unwrap(),
                super::subject_from_model_document(&document).unwrap(),
            ] {
                assert_eq!(json!(subject.ephemeris_warnings[0].body_id), expected);
                let serialized = serde_json::to_value(subject).unwrap();
                assert_eq!(serialized["ephemeris_warnings"][0]["body_id"], expected);
            }
        }
        for raw in [json!("9223372036854775808"), json!("-9223372036854775809")] {
            document["ephemeris_warnings"][0]["body_id"] = raw;
            assert!(serde_json::from_value::<Subject>(document.clone()).is_err());
            assert!(super::subject_from_model_document(&document).is_err());
        }
        document["ephemeris_warnings"][0]["body_id"] = json!(-2);
        document["polar_house_fallbacks"][0]["threshold"] = json!("1__2");
        assert!(super::subject_from_model_document(&document).is_err());
    }
}

/// House numbers in stored technique metadata are plain signed integers;
/// factories retain their separate calculated house-index domains.
mod report_house_metadata_width {
    use kerykeion_core::analysis::horary::{HoraryIndicators, HorarySignificator};
    use kerykeion_core::techniques::profections::{ProfectionYear, Profections};
    use serde_json::{Value, json};

    #[test]
    fn profection_house_metadata_preserves_signed_i64_direct_and_nested() {
        let original: Value = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/validation/references/reference-report/profections.input.json"
        )))
        .unwrap();
        for value in [-1_i64, 300, i64::MIN, i64::MAX] {
            let mut supplied = original.clone();
            supplied["current"]["house"] = json!(value);
            supplied["years"][0]["house"] = json!(value);
            let year: ProfectionYear = serde_json::from_value(supplied["current"].clone()).unwrap();
            assert_eq!(json!(year.house), json!(value));
            assert_eq!(serde_json::to_value(&year).unwrap()["house"], json!(value));
            let nested: Profections = serde_json::from_value(supplied).unwrap();
            assert_eq!(json!(nested.current.house), json!(value));
            assert_eq!(json!(nested.years[0].house), json!(value));
            assert_eq!(
                serde_json::to_value(nested).unwrap()["years"][0]["house"],
                json!(value)
            );
        }
        for invalid in [Value::Null, json!(1.5), json!(u64::MAX)] {
            let mut supplied = original.clone();
            supplied["current"]["house"] = invalid.clone();
            assert!(serde_json::from_value::<ProfectionYear>(supplied["current"].clone()).is_err());
            assert!(serde_json::from_value::<Profections>(supplied).is_err());
        }
    }

    #[test]
    fn horary_house_metadata_preserves_signed_i64_direct_and_nested() {
        let original: Value = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/validation/references/reference-report/horary.input.json"
        )))
        .unwrap();
        for value in [-1_i64, 300, i64::MIN, i64::MAX] {
            let mut supplied = original.clone();
            for name in ["querent", "quesited"] {
                supplied[name]["house"] = json!(value);
                supplied[name]["ruler_house_number"] = json!(value);
                let direct: HorarySignificator =
                    serde_json::from_value(supplied[name].clone()).unwrap();
                assert_eq!(json!(direct.house), json!(value));
                assert_eq!(json!(direct.ruler_house_number), json!(Some(value)));
                let encoded = serde_json::to_value(direct).unwrap();
                assert_eq!(encoded["house"], json!(value));
                assert_eq!(encoded["ruler_house_number"], json!(value));
            }
            let nested: HoraryIndicators = serde_json::from_value(supplied).unwrap();
            assert_eq!(json!(nested.querent.house), json!(value));
            assert_eq!(
                json!(nested.quesited.ruler_house_number),
                json!(Some(value))
            );
            assert_eq!(
                serde_json::to_value(nested).unwrap()["quesited"]["house"],
                json!(value)
            );
        }
        for invalid in [Value::Null, json!(1.5), json!(u64::MAX)] {
            let mut supplied = original.clone();
            supplied["querent"]["house"] = invalid;
            assert!(
                serde_json::from_value::<HorarySignificator>(supplied["querent"].clone()).is_err()
            );
            assert!(serde_json::from_value::<HoraryIndicators>(supplied).is_err());
        }
        let mut optional = original;
        optional["querent"]["ruler_house_number"] = Value::Null;
        let nested: HoraryIndicators = serde_json::from_value(optional).unwrap();
        assert_eq!(nested.querent.ruler_house_number, None);
    }
}

/// Stored technique labels retain their declared closed classical vocabulary;
/// unrelated period text and optional default/null behavior remain independent.
mod technique_classical_planet_literals {
    use kerykeion_core::analysis::horary::{HoraryIndicators, HorarySignificator};
    use kerykeion_core::foundation::model_validation::document::numeric_fields;
    use kerykeion_core::techniques::firdaria::Firdaria;
    use kerykeion_core::techniques::profections::{ProfectionYear, Profections};
    use serde_json::{Value, json};

    #[test]
    fn profection_lord_literal_admission_is_required_direct_and_nested() {
        let original: Value = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/validation/references/reference-report/profections.input.json"
        )))
        .unwrap();
        for label in [
            "Sun", "Moon", "Mercury", "Venus", "Mars", "Jupiter", "Saturn",
        ] {
            let mut supplied = original.clone();
            supplied["current"]["lord"] = json!(label);
            supplied["years"][0]["lord"] = json!(label);
            let direct: ProfectionYear =
                serde_json::from_value(supplied["current"].clone()).unwrap();
            assert_eq!(direct.lord, label);
            let nested: Profections = numeric_fields(&supplied).unwrap();
            assert_eq!(nested.current.lord, label);
            assert_eq!(nested.years[0].lord, label);
            assert_eq!(
                serde_json::to_value(nested).unwrap()["current"]["lord"],
                json!(label)
            );
        }
        for label in ["Uranus", "Moon ", " moon", "moon", "", "00031"] {
            let mut supplied = original.clone();
            supplied["current"]["lord"] = json!(label);
            let error =
                serde_json::from_value::<ProfectionYear>(supplied["current"].clone()).unwrap_err();
            assert!(error.is_data(), "{error}");
            assert!(numeric_fields::<Profections>(&supplied).is_err());
            supplied["current"] = original["current"].clone();
            supplied["years"][0]["lord"] = json!(label);
            assert!(numeric_fields::<Profections>(&supplied).is_err());
        }
        let mut null = original.clone();
        null["current"]["lord"] = Value::Null;
        assert!(serde_json::from_value::<ProfectionYear>(null["current"].clone()).is_err());
        assert!(numeric_fields::<Profections>(&null).is_err());
        let mut missing = original;
        missing["current"].as_object_mut().unwrap().remove("lord");
        assert!(serde_json::from_value::<ProfectionYear>(missing["current"].clone()).is_err());
        assert!(numeric_fields::<Profections>(&missing).is_err());
    }

    #[test]
    fn horary_ruler_literal_admission_keeps_optional_null_and_unrestricted_period_text() {
        let original: Value = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/validation/references/reference-report/horary.input.json"
        )))
        .unwrap();
        for label in [
            "Sun", "Moon", "Mercury", "Venus", "Mars", "Jupiter", "Saturn",
        ] {
            let mut supplied = original.clone();
            supplied["querent"]["ruler"] = json!(label);
            supplied["quesited"]["ruler"] = json!(label);
            let direct: HorarySignificator =
                serde_json::from_value(supplied["querent"].clone()).unwrap();
            assert_eq!(direct.ruler.as_deref(), Some(label));
            let nested: HoraryIndicators = numeric_fields(&supplied).unwrap();
            assert_eq!(nested.querent.ruler.as_deref(), Some(label));
            assert_eq!(nested.quesited.ruler.as_deref(), Some(label));
        }
        for label in ["Uranus", "Moon ", " moon", "moon", "", "00031"] {
            for name in ["querent", "quesited"] {
                let mut supplied = original.clone();
                supplied[name]["ruler"] = json!(label);
                let error = serde_json::from_value::<HorarySignificator>(supplied[name].clone())
                    .unwrap_err();
                assert!(error.is_data(), "{error}");
                assert!(numeric_fields::<HoraryIndicators>(&supplied).is_err());
            }
        }
        let mut optional = original;
        optional["querent"]["ruler"] = Value::Null;
        optional["quesited"]
            .as_object_mut()
            .unwrap()
            .remove("ruler");
        let direct: HorarySignificator =
            serde_json::from_value(optional["querent"].clone()).unwrap();
        assert_eq!(direct.ruler, None);
        let nested: HoraryIndicators = numeric_fields(&optional).unwrap();
        assert_eq!(nested.querent.ruler, None);
        assert_eq!(nested.quesited.ruler, None);

        // FirdariaPeriodModel.lord is str, unlike these two Literal fields.
        let mut period: Value = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/validation/references/reference-report/firdaria.input.json"
        )))
        .unwrap();
        period["current"]["lord"] = json!("Uranus");
        period["periods"][0]["lord"] = json!("00031");
        let firdaria: Firdaria = numeric_fields(&period).unwrap();
        assert_eq!(firdaria.current.unwrap().lord, "Uranus");
        assert_eq!(firdaria.periods[0].lord, "00031");
    }
}
