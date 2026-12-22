//! Model values accepted from the CLI chart-settings arguments.

mod point_settings {
    use kerykeion_core::configuration::chart_settings::CelestialPointSetting;
    use serde_json::{Value, json};

    #[test]
    fn point_settings_typed_dict_coercion_rejects_present_null_at_field_stage() {
        use kerykeion_cli::call::cli_introspect::{CliAnnotation, coerce_value};
        use kerykeion_core::KerykeionError;
        let annotation = CliAnnotation::Sequence(Box::new(CliAnnotation::Custom(
            "_CelestialPointSetting".into(),
        )));
        let original =
            json!({"id":0,"name":"Sun","color":"#000000","element_points":50,"label":"00050"});
        assert!(coerce_value(&annotation, &json!([original]).to_string()).is_ok());
        for (field, raw) in [
            ("is_active", Value::Null),
            ("glyph_id", Value::Null),
            ("is_active", json!("maybe")),
        ] {
            let mut supplied = original.clone();
            supplied[field] = raw;
            let error = coerce_value(&annotation, &json!([supplied]).to_string()).unwrap_err();
            let KerykeionError::ModelValidation { location, .. } = error else {
                panic!("wrong field carrier: {error}")
            };
            assert_eq!(location, format!("0.{field}"));
        }
        let mut invalid = original.clone();
        invalid["id"] = json!("0.5");
        invalid["name"] = Value::Null;
        invalid["is_active"] = Value::Null;
        let KerykeionError::ModelValidation { location, .. } =
            coerce_value(&annotation, &json!([invalid]).to_string()).unwrap_err()
        else {
            panic!("ordered field failure")
        };
        assert_eq!(location, "0.id");
        let mut missing = original.clone();
        missing.as_object_mut().unwrap().remove("label");
        missing["is_active"] = Value::Null;
        let KerykeionError::ModelValidation { location, message } =
            coerce_value(&annotation, &json!([missing]).to_string()).unwrap_err()
        else {
            panic!("missing field failure")
        };
        assert_eq!(location, "0.label");
        assert_eq!(message, "Field required");
        for value in [-1_i64, 300, i64::MIN, i64::MAX] {
            for raw in [json!(value), json!(value.to_string())] {
                let mut supplied = original.clone();
                supplied["id"] = raw.clone();
                supplied["element_points"] = raw;
                let model: CelestialPointSetting =
                    serde_json::from_value(supplied.clone()).unwrap();
                assert_eq!(model.id, value);
                assert_eq!(model.element_points, value);
                assert!(coerce_value(&annotation, &json!([supplied]).to_string()).is_ok());
            }
        }
    }
}

/// Stored aspect palettes and the CLI TypedDict share scalar grammar while
/// calculation aspect settings retain their separate typed angle domain.
mod aspect_settings_scalar_admission {
    use kerykeion_cli::call::cli_introspect::{CliAnnotation, coerce_value};
    use kerykeion_core::KerykeionError;
    use kerykeion_core::configuration::chart_settings::ChartAspectSetting;
    use serde_json::{Value, json};

    fn record() -> Value {
        json!({"degree":0,"name":"000conjunction","is_major":true,"color":"#000000","orb":12.5})
    }

    fn annotation() -> CliAnnotation {
        CliAnnotation::Sequence(Box::new(CliAnnotation::Custom(
            "_ChartAspectSetting".into(),
        )))
    }

    #[test]
    fn aspect_settings_admit_declared_scalar_fields_direct_and_nested() {
        let original = record();
        let expected: ChartAspectSetting = serde_json::from_value(original.clone()).unwrap();
        for (field, raw) in [
            ("degree", json!("0")),
            ("degree", json!(0.0)),
            ("degree", json!(false)),
            ("is_major", json!("TrUe")),
            ("is_major", json!(1)),
            ("orb", json!("1_2.5")),
            ("orb", json!(12.5)),
        ] {
            let mut supplied = original.clone();
            supplied[field] = raw.clone();
            let actual: ChartAspectSetting = serde_json::from_value(supplied.clone()).unwrap();
            assert_eq!(actual, expected, "{field}={raw}");
            assert_eq!(actual.name, "000conjunction");
            let nested: Vec<ChartAspectSetting> =
                serde_json::from_value(json!([supplied.clone()])).unwrap();
            assert_eq!(nested, vec![expected.clone()]);
            assert!(coerce_value(&annotation(), &json!([supplied]).to_string()).is_ok());
        }
        for degree in [-2_147_483_649_i64, 2_147_483_648, i64::MIN, i64::MAX] {
            for raw in [json!(degree), json!(degree.to_string())] {
                let mut supplied = original.clone();
                supplied["degree"] = raw;
                let actual: ChartAspectSetting = serde_json::from_value(supplied.clone()).unwrap();
                assert_eq!(
                    serde_json::to_value(&actual).unwrap()["degree"],
                    json!(degree)
                );
                let nested: Vec<ChartAspectSetting> =
                    serde_json::from_value(json!([supplied.clone()])).unwrap();
                assert_eq!(nested, vec![actual]);
                assert!(coerce_value(&annotation(), &json!([supplied]).to_string()).is_ok());
            }
        }
    }

    #[test]
    fn aspect_settings_preserve_required_optional_and_invalid_boundaries() {
        let original = record();
        let mut omitted = original.clone();
        omitted.as_object_mut().unwrap().remove("orb");
        let model: ChartAspectSetting = serde_json::from_value(omitted.clone()).unwrap();
        assert_eq!(model.orb, None);
        assert!(coerce_value(&annotation(), &json!([omitted]).to_string()).is_ok());
        for (field, raw) in [
            ("degree", Value::Null),
            ("degree", json!("0.5")),
            ("degree", json!("9223372036854775808")),
            ("degree", json!("-9223372036854775809")),
            ("degree", json!(u64::MAX)),
            ("is_major", Value::Null),
            ("is_major", json!("maybe")),
            ("is_major", json!(2)),
            ("orb", Value::Null),
            ("orb", json!("not a number")),
            ("orb", json!("nan")),
            ("name", json!(50)),
            ("color", json!(4)),
        ] {
            let mut supplied = original.clone();
            supplied[field] = raw;
            assert!(
                serde_json::from_value::<ChartAspectSetting>(supplied.clone()).is_err(),
                "{field}"
            );
            assert!(
                serde_json::from_value::<Vec<ChartAspectSetting>>(json!([supplied])).is_err(),
                "{field}"
            );
        }
        for field in ["degree", "name", "is_major", "color"] {
            let mut supplied = original.clone();
            supplied.as_object_mut().unwrap().remove(field);
            assert!(
                serde_json::from_value::<ChartAspectSetting>(supplied.clone()).is_err(),
                "{field}"
            );
            let error = coerce_value(&annotation(), &json!([supplied]).to_string()).unwrap_err();
            let KerykeionError::ModelValidation { location, message } = error else {
                panic!("wrong missing field carrier")
            };
            assert_eq!(location, format!("0.{field}"));
            assert_eq!(message, "Field required");
        }
    }

    #[test]
    fn aspect_settings_typed_dict_errors_keep_declared_field_order() {
        for (field, raw) in [
            ("degree", json!("0.5")),
            ("name", Value::Null),
            ("is_major", Value::Null),
            ("color", Value::Null),
            ("orb", Value::Null),
        ] {
            let mut supplied = record();
            supplied[field] = raw;
            let error = coerce_value(&annotation(), &json!([supplied]).to_string()).unwrap_err();
            let KerykeionError::ModelValidation { location, .. } = error else {
                panic!("wrong typed field carrier")
            };
            assert_eq!(location, format!("0.{field}"));
        }
        let mut supplied = record();
        supplied["degree"] = json!("0.5");
        supplied["is_major"] = Value::Null;
        supplied["orb"] = Value::Null;
        let KerykeionError::ModelValidation { location, .. } =
            coerce_value(&annotation(), &json!([supplied]).to_string()).unwrap_err()
        else {
            panic!("ordered field error")
        };
        assert_eq!(location, "0.degree");
        let mut supplied = record();
        supplied.as_object_mut().unwrap().remove("color");
        supplied["orb"] = Value::Null;
        let KerykeionError::ModelValidation { location, .. } =
            coerce_value(&annotation(), &json!([supplied]).to_string()).unwrap_err()
        else {
            panic!("required before optional")
        };
        assert_eq!(location, "0.color");
    }
}
