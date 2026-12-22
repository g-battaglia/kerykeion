//! Boundary contracts independent of any calculation or ephemeris backend.

use super::*;
use crate::convert::{construct_model, extract_model, validate_model};
use pyo3::exceptions::{PyAttributeError, PyTypeError};
use pyo3::types::{PyBytes, PyDict};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashSet};

#[derive(Debug, Deserialize, PartialEq)]
struct Scalars {
    signed: i64,
    unsigned: u64,
    real: f64,
    enabled: bool,
    optional: Option<i32>,
    pair: (i32, String),
    lookup: BTreeMap<i32, String>,
}

#[test]
fn typed_scalars_keep_integer_capacity_signed_zero_and_container_shapes() {
    let _guard = crate::PYTHON_TEST_LOCK.lock().unwrap();
    Python::initialize();
    Python::attach(|py| {
        let input = PyDict::new(py);
        input.set_item("signed", i64::MIN).unwrap();
        input.set_item("unsigned", u64::MAX).unwrap();
        input.set_item("real", -0.0_f64).unwrap();
        input.set_item("enabled", true).unwrap();
        input.set_item("optional", py.None()).unwrap();
        input.set_item("pair", (7, "seven")).unwrap();
        let lookup = PyDict::new(py);
        lookup.set_item("-2", "second").unwrap();
        input.set_item("lookup", lookup).unwrap();
        let actual: Scalars = extract_model(input.as_any()).unwrap();
        assert_eq!(actual.signed, i64::MIN);
        assert_eq!(actual.unsigned, u64::MAX);
        assert_eq!(actual.real.to_bits(), (-0.0_f64).to_bits());
        assert!(actual.enabled);
        assert_eq!(actual.optional, None);
        assert_eq!(actual.pair, (7, "seven".into()));
        assert_eq!(actual.lookup, BTreeMap::from([(-2, "second".into())]));
        let json: Value = extract_model(input.as_any()).unwrap();
        assert_eq!(json["unsigned"].as_u64(), Some(u64::MAX));
        assert_eq!(
            json["real"].as_f64().unwrap().to_bits(),
            (-0.0_f64).to_bits()
        );
    });
}

#[derive(Debug, Deserialize, PartialEq)]
struct Visibility {
    #[serde(rename = "visible_hours")]
    hours: Option<f64>,
    viewing_conditions: Option<Conditions>,
    #[serde(flatten)]
    remaining: BTreeMap<String, Value>,
}

#[derive(Debug, Deserialize, PartialEq)]
struct Conditions {
    phase_quality: Option<String>,
    recommended_equipment: Option<Equipment>,
}

#[derive(Debug, Deserialize, PartialEq)]
struct Equipment {
    filters: Option<String>,
    telescope: Option<String>,
}

#[test]
fn typed_nested_canonical_fields_remain_live_with_aliases_flatten_and_fieldsets() {
    let _guard = crate::PYTHON_TEST_LOCK.lock().unwrap();
    Python::initialize();
    Python::attach(|py| {
        let model = validate_model(
            py,
            "MoonPhaseVisibilityModel",
            &json!({
                "visible_hours": 3.5,
                "viewing_conditions": {
                    "phase_quality": "clear",
                    "recommended_equipment": {"filters": "none"}
                }
            }),
        )
        .unwrap();
        let initial_set = model
            .getattr("model_fields_set")
            .unwrap()
            .extract::<HashSet<String>>()
            .unwrap();
        let before: Visibility = extract_model(&model).unwrap();
        assert_eq!(before.hours, Some(3.5));
        let equipment = model
            .getattr("viewing_conditions")
            .unwrap()
            .getattr("recommended_equipment")
            .unwrap();
        model.setattr("visible_hours", 4.25).unwrap();
        equipment.setattr("filters", "blue").unwrap();
        let actual: Visibility = extract_model(&model).unwrap();
        assert_eq!(actual.hours, Some(4.25));
        assert_eq!(
            actual.viewing_conditions,
            Some(Conditions {
                phase_quality: Some("clear".into()),
                recommended_equipment: Some(Equipment {
                    filters: Some("blue".into()),
                    telescope: None
                }),
            })
        );
        let complete: Value = extract_model(&model).unwrap();
        let expected: Visibility = serde_json::from_value(complete).unwrap();
        assert_eq!(actual, expected);
        assert_eq!(
            model
                .getattr("model_fields_set")
                .unwrap()
                .extract::<HashSet<String>>()
                .unwrap(),
            initial_set
        );
    });
}

#[derive(Debug, Deserialize, PartialEq)]
enum Choice {
    Empty,
    Count(i64),
    Pair(i32, String),
    Named { enabled: bool },
}

#[derive(Debug, Deserialize, PartialEq)]
#[serde(tag = "kind", content = "data")]
enum Tagged {
    Count(i64),
    Label(String),
}

#[derive(Debug, Deserialize, PartialEq)]
#[serde(untagged)]
enum Untagged {
    Count(i64),
    Label(String),
}

#[test]
fn serde_enums_and_newtypes_keep_their_public_data_forms() {
    let _guard = crate::PYTHON_TEST_LOCK.lock().unwrap();
    Python::initialize();
    Python::attach(|py| {
        let input = pythonize::pythonize(
            py,
            &json!([
                "Empty", {"Count": -7}, {"Pair": [2, "two"]}, {"Named": {"enabled": true}}
            ]),
        )
        .unwrap();
        let actual: Vec<Choice> = extract_model(&input).unwrap();
        assert_eq!(
            actual,
            vec![
                Choice::Empty,
                Choice::Count(-7),
                Choice::Pair(2, "two".into()),
                Choice::Named { enabled: true }
            ]
        );
        let input = pythonize::pythonize(
            py,
            &json!([
                {"kind": "Count", "data": -8}, {"kind": "Label", "data": "eight"}
            ]),
        )
        .unwrap();
        let actual: Vec<Tagged> = extract_model(&input).unwrap();
        assert_eq!(
            actual,
            vec![Tagged::Count(-8), Tagged::Label("eight".into())]
        );
        let input = pythonize::pythonize(py, &json!([-9, "nine"])).unwrap();
        let actual: Vec<Untagged> = extract_model(&input).unwrap();
        assert_eq!(
            actual,
            vec![Untagged::Count(-9), Untagged::Label("nine".into())]
        );
        #[derive(Debug, Deserialize, PartialEq)]
        struct Count(i64);
        let number = (-10_i64).into_pyobject(py).unwrap().into_any();
        assert_eq!(extract_model::<Count>(&number).unwrap(), Count(-10));
    });
}

#[test]
fn malformed_public_data_is_refused_without_python_coercion() {
    let _guard = crate::PYTHON_TEST_LOCK.lock().unwrap();
    Python::initialize();
    Python::attach(|py| {
        for input in [json!([1, "one", 2]), json!([1]), json!("1")] {
            let input = pythonize::pythonize(py, &input).unwrap();
            assert!(
                extract_model::<(i64, String)>(&input)
                    .unwrap_err()
                    .is_instance_of::<PyTypeError>(py)
            );
        }
        // Numeric string keys retain the previous JSON admission, including
        // rejection of leading zeroes and surrounding whitespace.
        for key in [
            "0",
            "-0",
            "-2",
            "01",
            "+1",
            " 1",
            "1 ",
            "1\t",
            "-01",
            "1e0",
            "1.0",
            "9223372036854775808",
            "-9223372036854775808",
        ] {
            let input = PyDict::new(py);
            input.set_item(key, "value").unwrap();
            let actual = extract_model::<BTreeMap<i64, String>>(input.as_any());
            let previous = serde_json::from_value::<BTreeMap<i64, String>>(json!({key: "value"}));
            assert_eq!(actual.is_ok(), previous.is_ok(), "numeric key {key:?}");
            if let Ok(expected) = previous {
                assert_eq!(actual.unwrap(), expected, "numeric key {key:?}");
            }
        }
        let wrong_key = PyDict::new(py);
        wrong_key.set_item(2, "value").unwrap();
        assert!(
            extract_model::<Value>(wrong_key.as_any())
                .unwrap_err()
                .is_instance_of::<PyTypeError>(py)
        );
        let bytes = PyBytes::new(py, b"not a model");
        assert!(
            extract_model::<Value>(bytes.as_any())
                .unwrap_err()
                .is_instance_of::<PyTypeError>(py)
        );
        for value in [f64::INFINITY, f64::NEG_INFINITY, f64::NAN] {
            let number = value.into_pyobject(py).unwrap().into_any();
            assert!(
                extract_model::<f64>(&number)
                    .unwrap_err()
                    .is_instance_of::<PyTypeError>(py)
            );
        }
        let invalid_enum = pythonize::pythonize(py, &json!({"Count": 1, "Empty": null})).unwrap();
        assert!(
            extract_model::<Choice>(&invalid_enum)
                .unwrap_err()
                .is_instance_of::<PyTypeError>(py)
        );
        let real = 1.5_f64.into_pyobject(py).unwrap().into_any();
        assert!(
            extract_model::<i64>(&real)
                .unwrap_err()
                .is_instance_of::<PyTypeError>(py)
        );
    });
}

#[test]
fn missing_canonical_public_fields_keep_attribute_errors() {
    let _guard = crate::PYTHON_TEST_LOCK.lock().unwrap();
    Python::initialize();
    Python::attach(|py| {
        let fields = PyDict::new(py);
        fields.set_item("altitude", 12.5).unwrap();
        let model = construct_model(py, "MoonPhaseSunPositionModel", &fields, None).unwrap();
        model.delattr("altitude").unwrap();
        let error = extract_model::<Value>(&model).unwrap_err();
        assert!(error.is_instance_of::<PyAttributeError>(py));
        assert!(error.to_string().contains("altitude"));
    });
}

#[test]
fn conversions_do_not_reuse_values_between_canonical_instances() {
    let _guard = crate::PYTHON_TEST_LOCK.lock().unwrap();
    Python::initialize();
    Python::attach(|py| {
        let first = validate_model(
            py,
            "MoonPhaseSunPositionModel",
            &json!({
                "altitude": 12.5, "azimuth": 30.0, "distance": 1.0
            }),
        )
        .unwrap();
        let second = validate_model(
            py,
            "MoonPhaseSunPositionModel",
            &json!({
                "altitude": -2.25, "azimuth": 210.0, "distance": 2.0
            }),
        )
        .unwrap();
        let before: Value = extract_model(&first).unwrap();
        let other: Value = extract_model(&second).unwrap();
        assert_eq!(before["altitude"], json!(12.5));
        assert_eq!(other["altitude"], json!(-2.25));
        assert_eq!(other["distance"], json!(2.0));
        first.setattr("altitude", -0.0_f64).unwrap();
        second.delattr("altitude").unwrap();
        assert!(
            extract_model::<Value>(&second)
                .unwrap_err()
                .is_instance_of::<PyAttributeError>(py)
        );
        let current: Value = extract_model(&first).unwrap();
        assert_eq!(
            current["altitude"].as_f64().unwrap().to_bits(),
            (-0.0_f64).to_bits()
        );
        assert_eq!(current["azimuth"], before["azimuth"]);
        assert_eq!(current["distance"], before["distance"]);
    });
}
