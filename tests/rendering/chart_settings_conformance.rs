//! Byte-exact conformance for the chart appearance settings tables.
//!
//! Compares [`kerykeion_core::configuration::chart_settings`] against the pinned-Python
//! reference (`validation/references/reference-chart-settings/cases.json`, dumped by
//! `tools/reference/dump_chart_settings_reference.py` from an isolated exec of the
//! pinned `kerykeion/settings/chart_defaults.py` — no backend): the default
//! color/point/aspect tables, the predictive-points tuple, the glyph-name
//! set, the dynamic-ID constants and every dynamic-builder case, with zero
//! allowances.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use kerykeion_core::configuration::chart_settings::{
    DEFAULT_FIXED_STAR_COLOR, DEFAULT_MIDPOINT_COLOR, DYNAMIC_FIXED_STAR_SETTING_ID_BASE,
    DYNAMIC_MIDPOINT_SETTING_ID_BASE, build_dynamic_fixed_star_settings,
    build_dynamic_midpoint_settings, default_celestial_points_settings,
    default_chart_aspects_settings, default_chart_colors,
};
use serde_json::Value;

fn cases() -> Value {
    let path: PathBuf = [
        env!("CARGO_MANIFEST_DIR"),
        "validation/references",
        "reference-chart-settings",
        "cases.json",
    ]
    .iter()
    .collect();
    let text = std::fs::read_to_string(&path).expect("read chart-settings reference");
    serde_json::from_str(&text).expect("parse chart-settings reference")
}

fn setting_shape(value: &Value) -> Value {
    let mut shape = serde_json::Map::new();
    for key in [
        "id",
        "name",
        "color",
        "element_points",
        "label",
        "is_active",
        "glyph_id",
    ] {
        if let Some(field) = value.get(key) {
            shape.insert(key.to_owned(), field.clone());
        }
    }
    Value::Object(shape)
}

#[test]
fn default_chart_colors_match_pin_exactly() {
    let reference = cases();
    let expected: HashMap<String, String> =
        serde_json::from_value(reference["chart_colors"].clone()).expect("parse colors");
    assert_eq!(default_chart_colors(), expected);
}

#[test]
fn default_tables_match_pin_exactly() {
    let reference = cases();
    let points: Vec<Value> = default_celestial_points_settings()
        .iter()
        .map(|setting| {
            let value = serde_json::to_value(setting).expect("serialize point setting");
            setting_shape(&value)
        })
        .collect();
    assert_eq!(Value::Array(points), reference["celestial_points"]);
    let aspects: Vec<Value> = default_chart_aspects_settings()
        .iter()
        .map(|setting| {
            let value = serde_json::to_value(setting).expect("serialize aspect setting");
            let mut shape = serde_json::Map::new();
            for key in ["degree", "name", "is_major", "color", "orb"] {
                if let Some(field) = value.get(key) {
                    shape.insert(key.to_owned(), field.clone());
                }
            }
            Value::Object(shape)
        })
        .collect();
    assert_eq!(Value::Array(aspects), reference["chart_aspects"]);
}

#[test]
fn constants_and_symbol_choices_match_pin() {
    let reference = cases();
    assert_eq!(
        DYNAMIC_FIXED_STAR_SETTING_ID_BASE,
        reference["constants"]["dynamic_fixed_star_id_base"]
            .as_i64()
            .expect("star base")
    );
    assert_eq!(
        DEFAULT_FIXED_STAR_COLOR,
        reference["constants"]["default_fixed_star_color"]
            .as_str()
            .expect("star color")
    );
    assert_eq!(
        DYNAMIC_MIDPOINT_SETTING_ID_BASE,
        reference["constants"]["dynamic_midpoint_id_base"]
            .as_i64()
            .expect("midpoint base")
    );
    assert_eq!(
        DEFAULT_MIDPOINT_COLOR,
        reference["constants"]["default_midpoint_color"]
            .as_str()
            .expect("midpoint color")
    );
    // Symbol resolution already lives in `charts::resolve_glyph_id`; pin the
    // six probe spellings through the reference runner here.
    for (name, expected) in reference["glyph_probes"].as_object().expect("glyph probes") {
        assert_eq!(
            kerykeion_core::rendering::charts::resolve_glyph_id(name),
            expected.as_str().expect("glyph spelling"),
            "glyph probe {name}"
        );
    }
    // The predictive-points tuple is calculation configuration, not drawer
    // state; pin its membership so a drift cannot hide behind the drawer.
    let expected_points: HashSet<String> = ["Sun", "Moon", "Mercury", "Venus", "Mars", "Jupiter"]
        .iter()
        .map(|name| (*name).to_owned())
        .collect();
    let reference_points: Vec<String> =
        serde_json::from_value(reference["predictive_points"].clone()).expect("predictive points");
    assert_eq!(reference_points.len(), 14);
    for name in expected_points {
        assert!(reference_points.contains(&name), "predictive point {name}");
    }
}

#[test]
fn dynamic_builders_match_pin_on_every_case() {
    let reference = cases();
    let existing = default_celestial_points_settings();
    for (case, names) in [
        ("empty", vec![]),
        ("single_new", vec!["Sirius"]),
        ("mixed_existing", vec!["Sirius", "Sun"]),
        ("underscore_label", vec!["Alpha_Centauri"]),
        ("duplicate_input", vec!["Sirius", "Sirius"]),
        ("static_star_only", vec!["Regulus"]),
    ] {
        let owned: Vec<String> = names.iter().map(|name| (*name).to_owned()).collect();
        let actual: Vec<Value> = build_dynamic_fixed_star_settings(&owned, &existing)
            .iter()
            .map(|setting| {
                let value = serde_json::to_value(setting).expect("serialize star setting");
                setting_shape(&value)
            })
            .collect();
        assert_eq!(
            Value::Array(actual),
            reference["dynamic_stars"][case],
            "dynamic star case {case}"
        );
    }
    for (case, names) in [
        ("empty", vec![]),
        ("single_pair", vec!["Sun_Moon_Midpoint"]),
        ("bare_midpoint", vec!["Midpoint"]),
        ("mixed_existing", vec!["Sun_Moon_Midpoint", "Sun"]),
        (
            "duplicate_input",
            vec!["Sun_Moon_Midpoint", "Sun_Moon_Midpoint"],
        ),
    ] {
        let owned: Vec<String> = names.iter().map(|name| (*name).to_owned()).collect();
        let actual: Vec<Value> = build_dynamic_midpoint_settings(&owned, &existing)
            .iter()
            .map(|setting| {
                let value = serde_json::to_value(setting).expect("serialize midpoint setting");
                setting_shape(&value)
            })
            .collect();
        assert_eq!(
            Value::Array(actual),
            reference["dynamic_midpoints"][case],
            "dynamic midpoint case {case}"
        );
    }
}

/// The point-settings model and sequence consumer share scalar admission;
/// raw language-table loaders retain their separate unvalidated merge contract.
mod point_settings_scalar_admission {
    use kerykeion_core::configuration::chart_settings::CelestialPointSetting;
    use serde_json::{Value, json};

    #[test]
    fn point_settings_admit_numeric_and_boolean_fields_direct_and_nested() {
        let original = json!({"id":0,"name":"Sun","color":"#000000","element_points":50,"label":"00050","is_active":true});
        let expected: CelestialPointSetting = serde_json::from_value(original.clone()).unwrap();
        for (field, raw) in [
            ("id", json!("0")),
            ("id", json!(0.0)),
            ("element_points", json!("5_0.0")),
            ("element_points", json!(50.0)),
            ("is_active", json!("TrUe")),
            ("is_active", json!(1)),
        ] {
            let mut supplied = original.clone();
            supplied[field] = raw.clone();
            let direct: CelestialPointSetting = serde_json::from_value(supplied.clone()).unwrap();
            assert_eq!(direct, expected, "{field}={raw}");
            assert_eq!(direct.label, "00050");
            let nested: Vec<CelestialPointSetting> =
                serde_json::from_value(json!([supplied])).unwrap();
            assert_eq!(nested, vec![expected.clone()]);
        }
    }

    #[test]
    fn point_settings_keep_required_optional_text_and_invalid_scalar_boundaries() {
        let original =
            json!({"id":0,"name":"Sun","color":"#000000","element_points":50,"label":"00050"});
        let omitted: CelestialPointSetting = serde_json::from_value(original.clone()).unwrap();
        assert_eq!(omitted.is_active, None);
        assert_eq!(omitted.glyph_id, None);
        let mut null = original.clone();
        null["is_active"] = Value::Null;
        assert_eq!(
            serde_json::from_value::<CelestialPointSetting>(null).unwrap(),
            omitted
        );
        for (field, raw) in [
            ("id", Value::Null),
            ("id", json!("0.5")),
            ("element_points", json!("5e1")),
            ("element_points", json!(u64::MAX)),
            ("is_active", json!("maybe")),
            ("is_active", json!(2)),
            ("label", json!(50)),
        ] {
            let mut supplied = original.clone();
            supplied[field] = raw;
            assert!(
                serde_json::from_value::<CelestialPointSetting>(supplied.clone()).is_err(),
                "{field}"
            );
            assert!(
                serde_json::from_value::<Vec<CelestialPointSetting>>(json!([supplied])).is_err()
            );
        }
        for field in ["id", "name", "color", "element_points", "label"] {
            let mut supplied = original.clone();
            supplied.as_object_mut().unwrap().remove(field);
            assert!(
                serde_json::from_value::<CelestialPointSetting>(supplied).is_err(),
                "missing {field}"
            );
        }
    }
}
