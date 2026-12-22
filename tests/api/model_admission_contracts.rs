//! Exact public model dispatch, raw value preservation and selection failures.

use kerykeion_core::foundation::json::{Value, decode};
use kerykeion_core::foundation::model_validation::document::{
    chart_model_kind, distribution_from_raw_model_document, distribution_model_kind,
    is_integer_capacity, validate_base_subject_input,
};
use kerykeion_core::foundation::model_validation::inputs::house_fields;
use kerykeion_core::subjects::subject_selection::exclude;
use kerykeion_core::{KerykeionError, Result};
use serde_json::json;
use std::cell::{Cell, RefCell};

#[test]
fn model_dispatch_and_house_fields_use_exact_public_declarations() {
    for (name, expected) in [
        ("SingleChartDataModel", Some(true)),
        ("DualChartDataModel", Some(false)),
        ("singlechartdatamodel", None),
        ("DualChartDataModel ", None),
        ("CompositeSubjectModel", None),
    ] {
        assert_eq!(chart_model_kind(name), expected);
    }
    for (name, expected) in [
        ("ElementDistributionModel", Some(true)),
        ("QualityDistributionModel", Some(false)),
        ("elementdistributionmodel", None),
        ("QualityDistributionModel ", None),
        ("SingleChartDataModel", None),
    ] {
        assert_eq!(distribution_model_kind(name), expected);
    }
    assert_eq!(
        house_fields(),
        [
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
        ]
    );
}

#[test]
fn distribution_projection_normalizes_only_admitted_percentages_and_keeps_input() {
    let original = decode(
        r#"
      {"fire": "1_0.5", "earth": 1, "air": 2, "water": 0,
       "fire_percentage": " +1_2.0 ", "earth_percentage": false,
       "air_percentage": 30.0, "water_percentage": -3, "extra": "untouched"}
    "#,
    )
    .unwrap();
    let prepared =
        distribution_from_raw_model_document("ElementDistributionModel", &original).unwrap();
    let (Value::Object(input), Value::Object(output)) = (&original, prepared) else {
        panic!("distribution should preserve the object shape");
    };
    assert_eq!(output.len(), input.len());
    for (before, after) in input.iter().zip(&output) {
        assert_eq!(after.0, before.0);
        match after.0.as_str() {
            "fire_percentage" | "earth_percentage" | "air_percentage" | "water_percentage" => {
                let Value::Integer(integer) = &after.1 else {
                    panic!(
                        "percentage must be admitted as an exact integer: {}",
                        after.0
                    );
                };
                let expected = match after.0.as_str() {
                    "fire_percentage" => "12",
                    "earth_percentage" => "0",
                    "air_percentage" => "30",
                    "water_percentage" => "-3",
                    _ => unreachable!(),
                };
                assert_eq!(integer.to_string(), expected);
                assert!(!matches!(before.1, Value::Integer(_)));
            }
            _ => assert_eq!(after.1, before.1),
        }
    }

    let error = distribution_from_raw_model_document("element", &original).unwrap_err();
    assert!(
        matches!(error, KerykeionError::InvalidConfiguration(message)
        if message == "unsupported stored distribution declaration: element")
    );
    let too_wide = decode(
        r#"
      {"cardinal": 2, "fixed": 0, "mutable": 4, "cardinal_percentage": "9223372036854775808",
       "fixed_percentage": 0, "mutable_percentage": 1}
    "#,
    )
    .unwrap();
    let refusal =
        distribution_from_raw_model_document("QualityDistributionModel", &too_wide).unwrap_err();
    const CAPACITY: &str = "model integer outside native i64 capacity";
    assert!(
        matches!(&refusal, KerykeionError::InvalidConfiguration(message) if message == CAPACITY)
    );
    assert!(is_integer_capacity(&refusal));
    for other in [
        KerykeionError::InvalidConfiguration(format!("{CAPACITY}: another stage")),
        KerykeionError::InternalError(CAPACITY.into()),
        KerykeionError::InvalidConfiguration("Field required".into()),
    ] {
        assert!(!is_integer_capacity(&other));
    }
}

#[test]
fn base_document_validates_name_before_later_fields_under_the_crate_result_alias() {
    let admitted: Result<()> = validate_base_subject_input(&json!({"name": "", "sun": []}));
    let exact: std::result::Result<(), KerykeionError> = admitted;
    exact.unwrap();
    for (document, location, message) in [
        (json!([]), "", "Input should be an object"),
        (json!({"sun": false}), "name", "Field required"),
        (
            json!({"name": null, "sun": 1}),
            "name",
            "Input should be a valid string",
        ),
        (
            json!({"name": 12}),
            "name",
            "Input should be a valid string",
        ),
    ] {
        let error: Result<()> = validate_base_subject_input(&document);
        assert!(matches!(
            error,
            Err(KerykeionError::ModelValidation { location: actual, message: text })
                if actual == location && text == message
        ));
    }
}

#[test]
fn raw_json_distinguishes_booleans_null_and_invalid_unicode() {
    let raw = decode("[null,true,false]").unwrap();
    let Value::Array(values) = &raw else {
        panic!("literal array")
    };
    assert_eq!(values.len(), 3);
    assert!(matches!(values[0], Value::Null));
    for (raw, expected) in values[1..].iter().zip([true, false]) {
        let Value::Bool(payload) = raw else {
            panic!("boolean literal")
        };
        assert_eq!(*payload, expected);
        assert_eq!(raw.as_f64(), None);
        assert_eq!(raw.value().unwrap(), serde_json::Value::Bool(expected));
    }
    assert_eq!(values[0].as_f64(), None);
    assert_eq!(values[0].value().unwrap(), serde_json::Value::Null);
    assert_eq!(Value::from_value(raw.value().unwrap()), raw);

    assert!(decode(r#"["\ud800"]"#).is_err());
}

#[test]
fn exclusion_warns_before_recollection_and_keeps_the_first_caller_error() {
    let cutoff = Cell::new(1);
    let calls = RefCell::new(Vec::new());
    let survivors = exclude(
        vec![1, 2, 3],
        |points, drop| {
            calls
                .borrow_mut()
                .push(if drop { "dropped" } else { "surviving" });
            Ok::<_, &str>(
                points
                    .iter()
                    .copied()
                    .filter(|point| (*point <= cutoff.get()) == drop)
                    .collect(),
            )
        },
        |points| {
            calls.borrow_mut().push("truth");
            Ok(!points.is_empty())
        },
        |dropped| {
            calls.borrow_mut().push("warning");
            assert_eq!(dropped, &[1]);
            cutoff.set(2);
            Ok(())
        },
        |_| panic!("one point remains"),
    )
    .unwrap();
    assert_eq!(survivors, [3]);
    assert_eq!(
        calls.into_inner(),
        ["dropped", "truth", "warning", "surviving", "truth"]
    );

    let refused = exclude(
        vec![1],
        |points, drop| {
            assert!(drop, "warning failure must prevent the survivor read");
            Ok(points.clone())
        },
        |points| Ok(!points.is_empty()),
        |_| Err("warning refused"),
        |_| panic!("warning refusal precedes empty handling"),
    );
    assert_eq!(refused, Err("warning refused"));

    let empty = exclude(
        vec![1],
        |points, drop| Ok(if drop { points.clone() } else { Vec::new() }),
        |points| Ok(!points.is_empty()),
        |_| Ok(()),
        |dropped| {
            assert_eq!(dropped, &[1]);
            "no survivors"
        },
    );
    assert_eq!(empty, Err("no survivors"));
}
