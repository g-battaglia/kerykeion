//! Midpoint composite conformance vs pinned Python.
//!
//! Inputs: the composite reference payloads in
//! `validation/references/reference-composites-relocation/` (see `tools/reference/dump_composites_relocation_reference.py` +
//! `provenance.json`; Kerykeion 6.0.3 + libephemeris 3.2.1). Each payload
//! carries its two parents, so the Rust factory re-runs on the
//! deserialized Python subject positions: composite geometry with
//! identical inputs.
//!
//! Predeclared criteria: chart type, name, anchor, frame, active-point
//! order, house numbers/names, signs, lunar-phase names, fallback
//! identifiers and coincident groups exactly; absolute longitudes and the
//! lunar separation within 1e-9 (same float operations as the source, so
//! bit-near-identical output is expected).

use std::path::PathBuf;

use kerykeion_core::foundation::models::Subject;
use kerykeion_core::foundation::points::AstrologicalPoint;
use kerykeion_core::subjects::composite::{CompositeHouseAnchor, CompositeSubjectFactory};

const HOUSE_KEYS: [&str; 12] = [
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
];

fn workspace() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).to_owned()
}

fn load_reference(name: &str) -> serde_json::Value {
    let text = std::fs::read_to_string(workspace().join(format!(
        "validation/references/reference-composites-relocation/{name}"
    )))
    .unwrap();
    serde_json::from_str(&text).unwrap()
}

fn assert_angle(actual: f64, expected: f64, tol: f64, what: &str) {
    let mut diff = (actual - expected).abs();
    if diff > 180.0 {
        diff = 360.0 - diff;
    }
    assert!(
        diff <= tol,
        "{what}: actual={actual} expected={expected} diff={diff} tol={tol}"
    );
}

fn check_midpoint(case: &str, anchor: CompositeHouseAnchor) {
    let reference = load_reference(case);
    let first: Subject = serde_json::from_value(reference["first_subject"].clone()).unwrap();
    let second: Subject = serde_json::from_value(reference["second_subject"].clone()).unwrap();
    let factory = CompositeSubjectFactory::new(&first, &second, None, anchor).unwrap();
    let got = factory.midpoint().unwrap();

    let context = case;
    assert_eq!(
        got.name,
        reference["name"].as_str().unwrap(),
        "{context}: name"
    );
    assert_eq!(
        got.composite_chart_type.as_str(),
        reference["composite_chart_type"].as_str().unwrap(),
        "{context}: type"
    );
    assert_eq!(
        got.house_anchor.map(|a| a.as_str().to_owned()).as_deref(),
        reference["house_anchor"].as_str(),
        "{context}: anchor"
    );
    assert_eq!(
        got.house_frame.map(|f| f.as_str().to_owned()).as_deref(),
        reference["house_frame"].as_str(),
        "{context}: frame"
    );
    let expected_active: Vec<&str> = reference["active_points"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    let got_active: Vec<String> = got
        .active_points
        .iter()
        .map(|p| p.as_str().to_owned())
        .collect();
    assert_eq!(got_active, expected_active, "{context}: active_points");

    // Every point object in the reference payload.
    let object = reference.as_object().unwrap();
    let mut checked = 0;
    for (key, value) in object {
        let point = match value {
            serde_json::Value::Object(map) if map.contains_key("abs_pos") => value,
            _ => continue,
        };
        if key == "first_subject" || key == "second_subject" {
            continue;
        }
        let name = point["name"].as_str().unwrap();
        let want_abs = point["abs_pos"].as_f64().unwrap();
        if HOUSE_KEYS.contains(&key.as_str()) {
            let index = HOUSE_KEYS.iter().position(|k| k == key).unwrap();
            let cusps = got.cusp_longitudes();
            assert_angle(
                cusps[index],
                want_abs,
                1e-9,
                &format!("{context}: cusp {name}"),
            );
        } else {
            let parsed: AstrologicalPoint = name.parse().unwrap();
            let computed = got.point(parsed).unwrap_or_else(|| {
                panic!("{context}: point {name} missing from composite");
            });
            assert_angle(
                computed.abs_pos,
                want_abs,
                1e-9,
                &format!("{context}: point {name}"),
            );
            assert_eq!(
                computed.house.map(|h| h.as_str().to_owned()).as_deref(),
                point["house"].as_str(),
                "{context}: house of {name}"
            );
            assert_eq!(
                computed.sign.code(),
                point["sign"].as_str().unwrap(),
                "{context}: sign of {name}"
            );
        }
        checked += 1;
    }
    assert!(
        checked > 20,
        "{context}: too few points checked ({checked})"
    );

    // Lunar phase.
    match reference.get("lunar_phase") {
        Some(serde_json::Value::Object(_)) => {
            let phase = got.lunar_phase.as_ref().unwrap();
            let expected = &reference["lunar_phase"];
            assert_angle(
                phase.degrees_between_s_m,
                expected["degrees_between_s_m"].as_f64().unwrap(),
                1e-9,
                &format!("{context}: lunar separation"),
            );
            assert_eq!(
                phase.moon_phase_name.as_str(),
                expected["moon_phase_name"].as_str().unwrap(),
                "{context}: phase name"
            );
            assert_eq!(
                phase.moon_phase,
                expected["moon_phase"].as_i64().unwrap(),
                "{context}: lunation day"
            );
        }
        _ => assert!(got.lunar_phase.is_none(), "{context}: lunar_phase"),
    }

    // Coincident cusps and inherited fallbacks.
    assert_eq!(
        got.coincident_house_cusps,
        serde_json::from_value::<Vec<Vec<u8>>>(reference["coincident_house_cusps"].clone())
            .unwrap_or_default(),
        "{context}: coincident cusps"
    );
    let expected_fallbacks = reference["polar_house_fallbacks"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    assert_eq!(
        got.polar_house_fallbacks.len(),
        expected_fallbacks.len(),
        "{context}: fallback count"
    );
    for (computed, exp) in got
        .polar_house_fallbacks
        .iter()
        .zip(expected_fallbacks.iter())
    {
        assert_eq!(
            computed.strategy,
            exp["strategy"].as_str().unwrap(),
            "{context}: fallback strategy"
        );
        assert_eq!(
            computed.requested_house_system_identifier,
            exp["requested_house_system_identifier"].as_str().unwrap(),
            "{context}: fallback requested"
        );
        assert_eq!(
            computed.used_house_system_identifier,
            exp["used_house_system_identifier"].as_str().unwrap(),
            "{context}: fallback used"
        );
    }
}

#[test]
fn midpoint_default_matches_reference() {
    check_midpoint("midpoint_default.json", CompositeHouseAnchor::Auto);
}

#[test]
fn midpoint_asc_anchor_matches_reference() {
    check_midpoint("midpoint_asc.json", CompositeHouseAnchor::Ascendant);
}

#[test]
fn midpoint_mc_anchor_matches_reference() {
    check_midpoint("midpoint_mc.json", CompositeHouseAnchor::Midheaven);
}

#[test]
fn midpoint_wholesign_matches_reference() {
    check_midpoint("midpoint_wholesign.json", CompositeHouseAnchor::Auto);
}

#[test]
fn midpoint_polar_matches_reference() {
    check_midpoint("midpoint_polar.json", CompositeHouseAnchor::Auto);
}

#[test]
fn mismatched_settings_rejected() {
    let reference = load_reference("midpoint_default.json");
    let first: Subject = serde_json::from_value(reference["first_subject"].clone()).unwrap();
    let mut second: Subject = serde_json::from_value(reference["second_subject"].clone()).unwrap();
    second.houses_system_name = "Other".to_owned();
    let error = CompositeSubjectFactory::new(&first, &second, None, CompositeHouseAnchor::Auto)
        .unwrap_err();
    assert!(
        error.to_string().contains("same houses system name"),
        "unexpected error: {error}"
    );

    let error_doc = load_reference("error_zodiac_mismatch.json");
    let expected = error_doc["error"].as_str().unwrap();
    assert!(
        expected.contains("same zodiac type"),
        "reference contract changed: {expected}"
    );
    let mut sidereal_second = second.clone();
    sidereal_second.houses_system_name = first.houses_system_name.clone();
    sidereal_second.zodiac_type = kerykeion_core::foundation::enums::ZodiacType::Sidereal;
    sidereal_second.sidereal_mode = Some(kerykeion_core::foundation::systems::SiderealMode::Lahiri);
    let error =
        CompositeSubjectFactory::new(&first, &sidereal_second, None, CompositeHouseAnchor::Auto)
            .unwrap_err();
    assert!(
        error.to_string().contains("same zodiac type"),
        "unexpected error: {error}"
    );
}

#[test]
fn disjoint_active_points_rejected() {
    let reference = load_reference("midpoint_default.json");
    let first: Subject = serde_json::from_value(reference["first_subject"].clone()).unwrap();
    let mut second: Subject = serde_json::from_value(reference["second_subject"].clone()).unwrap();
    second.active_points = vec![AstrologicalPoint::Cupido];
    assert!(
        !first.active_points.contains(&AstrologicalPoint::Cupido),
        "fixture assumption: ChartA has no Cupido"
    );
    let error = CompositeSubjectFactory::new(&first, &second, None, CompositeHouseAnchor::Auto)
        .unwrap_err();
    assert!(
        error.to_string().contains("no common active points"),
        "unexpected error: {error}"
    );
}

#[test]
fn factory_identity_semantics_match_pin_dunders() {
    // Mirrors `CompositeSubjectFactory.__eq__/__copy__/__str__`: same
    // parents + name + anchor compare equal, an anchor flip does not, a
    // clone carries the anchor, and the display text is exact. There is
    // no `__hash__`: the payload holds `f64` fields and nothing keys maps
    // or caches on composites.
    let reference = load_reference("midpoint_default.json");
    let first: Subject = serde_json::from_value(reference["first_subject"].clone()).unwrap();
    let second: Subject = serde_json::from_value(reference["second_subject"].clone()).unwrap();
    let name = reference["name"].as_str().unwrap();
    let left =
        CompositeSubjectFactory::new(&first, &second, Some(name), CompositeHouseAnchor::Auto)
            .unwrap();
    let right =
        CompositeSubjectFactory::new(&first, &second, Some(name), CompositeHouseAnchor::Auto)
            .unwrap();
    assert_eq!(left, right);
    let flipped =
        CompositeSubjectFactory::new(&first, &second, Some(name), CompositeHouseAnchor::Ascendant)
            .unwrap();
    assert_ne!(
        left, flipped,
        "the anchor participates in equality like the pin"
    );
    let copy = left.clone();
    assert_eq!(copy, left);
    assert_eq!(
        copy.midpoint().unwrap().house_anchor,
        Some(CompositeHouseAnchor::Auto),
        "the anchor travels with the copy"
    );
    assert_eq!(
        format!("{left}"),
        format!("Composite Chart Data for {name}")
    );
}
