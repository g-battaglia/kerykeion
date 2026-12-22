//! Receptions and horary indicators vs pinned Python.
//!
//! The reference payloads in `validation/references/reference-receptions-horary/` were produced by
//! `tools/reference/dump_receptions_horary_reference.py` (Kerykeion 6.0.3, libephemeris 3.2.1).
//! Each subject payload is deserialized into the Rust [`Subject`](kerykeion_core::foundation::models::Subject)
//! model and the reception and horary factories re-run on the same positions: this checks
//! pure-logic agreement.
//! All comparisons are exact (no tolerance): every output field is copied or
//! derived from the input signs/houses by table lookup.

use std::path::PathBuf;

use kerykeion_core::analysis::horary::HoraryIndicatorsFactory;
use kerykeion_core::analysis::receptions::MutualReceptionsFactory;
use kerykeion_core::foundation::models::Subject;
use kerykeion_core::foundation::systems::Perspective;

fn reference_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("validation/references/reference-receptions-horary")
}

fn load_subject(case: &str) -> Subject {
    let raw = std::fs::read_to_string(reference_dir().join(format!("subject_{case}.json")))
        .unwrap_or_else(|_| {
            panic!("missing subject_{case}.json; regenerate with tools/reference/dump_receptions_horary_reference.py")
        });
    serde_json::from_str(&raw).expect("reference subject deserializes into Subject")
}

fn reference_json(name: &str) -> serde_json::Value {
    let raw = std::fs::read_to_string(reference_dir().join(name)).unwrap_or_else(|_| {
        panic!(
            "missing {name}; regenerate with tools/reference/dump_receptions_horary_reference.py"
        )
    });
    serde_json::from_str(&raw).expect("reference payload is valid JSON")
}

fn check_case(case: &str) {
    let subject = load_subject(case);

    let receptions = MutualReceptionsFactory::from_subject(&subject).expect("receptions succeed");
    assert_eq!(
        serde_json::to_value(&receptions).unwrap(),
        reference_json(&format!("receptions_{case}.json")),
        "receptions mismatch for {case}",
    );

    let indicators =
        HoraryIndicatorsFactory::from_subject(&subject, None).expect("indicators succeed");
    assert_eq!(
        serde_json::to_value(&indicators).unwrap(),
        reference_json(&format!("indicators_{case}.json")),
        "indicators mismatch for {case}",
    );

    // The embedded receptions equal the standalone call (source invariant).
    assert_eq!(
        serde_json::to_value(&indicators.mutual_receptions).unwrap(),
        serde_json::to_value(&receptions.receptions).unwrap(),
    );
}

#[test]
fn early_ascendant_case_matches() {
    check_case("early");
}

#[test]
fn late_ascendant_case_matches() {
    check_case("late");
}

#[test]
fn judgeable_case_matches() {
    check_case("judgeable");
}

#[test]
fn whole_sign_case_matches() {
    // The Ascendant degree comes from the true point, not the 0° cusp.
    let subject = load_subject("whole");
    assert_eq!(subject.first_house.position, 0.0);
    assert_ne!(subject.ascendant.as_ref().unwrap().position, 0.0);
    check_case("whole");
}

#[test]
fn reception_case_matches() {
    let receptions = reference_json("receptions_reception.json");
    assert!(
        !receptions["receptions"].as_array().unwrap().is_empty(),
        "reference must contain at least one reception"
    );
    check_case("reception");
}

#[test]
fn moon_void_tristate_matches() {
    let subject = load_subject("judgeable");

    let void_true = HoraryIndicatorsFactory::from_subject(&subject, Some(true)).unwrap();
    assert_eq!(
        serde_json::to_value(&void_true).unwrap(),
        reference_json("indicators_judgeable_void.json"),
    );

    let void_false = HoraryIndicatorsFactory::from_subject(&subject, Some(false)).unwrap();
    assert_eq!(
        serde_json::to_value(&void_false).unwrap(),
        reference_json("indicators_judgeable_not_void.json"),
    );
}

#[test]
fn non_terrestrial_charts_are_refused_like_the_source() {
    // The pinned source raises KerykeionException mentioning "terrestrial"
    // for both factories (see frame_errors.json); the Rust factories must
    // refuse the same way instead of mixing frames.
    let errors = reference_json("frame_errors.json");
    for factory in ["receptions", "horary"] {
        assert!(
            errors[factory].as_str().unwrap().contains("terrestrial"),
            "Python {factory} refusal must mention the terrestrial frame"
        );
    }

    let mut subject = load_subject("judgeable");
    subject.perspective_type = Perspective::Heliocentric;
    for result in [
        MutualReceptionsFactory::from_subject(&subject).map(|_| ()),
        HoraryIndicatorsFactory::from_subject(&subject, None).map(|_| ()),
    ] {
        let err = result.expect_err("non-terrestrial chart must be refused");
        assert!(
            err.to_string().contains("terrestrial"),
            "unexpected error: {err}"
        );
    }
}

/// Stored reception models validate their declared labels independently of the
/// factory's dignity lookups, pair ordering, uniqueness and terrestrial gate.
mod stored_reception_literal_admission {
    use kerykeion_core::analysis::dignities::DIGNITY_PLANETS;
    use kerykeion_core::analysis::horary::HoraryIndicators;
    use kerykeion_core::analysis::receptions::{MutualReception, MutualReceptions};
    use kerykeion_core::reports::report::{ReportGenerator, ReportModel};
    use serde_json::{Value, json};

    /// A complete owned stored pair, without a computed subject or position.
    fn pair() -> Value {
        json!({"first_planet":"Sun", "second_planet":"Moon", "reception_type":"domicile"})
    }

    #[test]
    fn stored_reception_classical_labels_validate_both_leaf_and_list_slots() {
        for name in DIGNITY_PLANETS {
            for field in ["first_planet", "second_planet"] {
                for kind in ["domicile", "exaltation"] {
                    let mut value = pair();
                    value[field] = json!(name);
                    value["reception_type"] = json!(kind);
                    let leaf: MutualReception = serde_json::from_value(value.clone()).unwrap();
                    assert_eq!(serde_json::to_value(&leaf).unwrap(), value);
                    let ring = json!([value.clone(), value.clone()]);
                    let rows: Vec<MutualReception> = serde_json::from_value(ring.clone()).unwrap();
                    let model: MutualReceptions =
                        serde_json::from_value(json!({"receptions":ring.clone()})).unwrap();
                    assert_eq!(rows, model.receptions);
                    assert_eq!(serde_json::to_value(model).unwrap()["receptions"], ring);
                }
            }
        }
        // Plain model validation neither sorts nor deduplicates the supplied pair.
        let reversed =
            json!({"first_planet":"Saturn", "second_planet":"Sun", "reception_type":"exaltation"});
        let model: MutualReceptions =
            serde_json::from_value(json!({"receptions":[reversed.clone(), reversed.clone()]}))
                .unwrap();
        assert_eq!(
            serde_json::to_value(model).unwrap()["receptions"],
            json!([reversed.clone(), reversed])
        );
    }

    #[test]
    fn stored_reception_required_null_defaults_and_literal_errors_stay_separate() {
        for field in ["first_planet", "second_planet"] {
            for invalid in [
                json!("Uranus"),
                json!("sun"),
                json!(" Sun"),
                json!("Sun "),
                json!(""),
                Value::Null,
                json!(31),
            ] {
                let mut value = pair();
                value[field] = invalid;
                assert!(
                    serde_json::from_value::<MutualReception>(value.clone()).is_err(),
                    "{field}={value}"
                );
                assert!(
                    serde_json::from_value::<Vec<MutualReception>>(json!([pair(), value.clone()]))
                        .is_err()
                );
                assert!(
                    serde_json::from_value::<MutualReceptions>(
                        json!({"receptions":[value.clone()]})
                    )
                    .is_err()
                );
                let mut horary: Value = serde_json::from_str(include_str!(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/validation/references/reference-report/horary.input.json"
                )))
                .unwrap();
                horary["mutual_receptions"] = json!([value]);
                assert!(serde_json::from_value::<HoraryIndicators>(horary).is_err());
            }
        }
        for field in ["first_planet", "second_planet", "reception_type"] {
            let mut value = pair();
            value.as_object_mut().unwrap().remove(field);
            assert!(
                serde_json::from_value::<MutualReception>(value).is_err(),
                "missing {field}"
            );
        }
        for invalid in [json!("Domicile"), json!("mixed"), json!(""), Value::Null] {
            let mut value = pair();
            value["reception_type"] = invalid;
            assert!(serde_json::from_value::<MutualReception>(value).is_err());
        }
        let empty: MutualReceptions = serde_json::from_value(json!({})).unwrap();
        assert!(empty.receptions.is_empty());
        let explicit: MutualReceptions =
            serde_json::from_value(json!({"receptions":[], "extra":"ignored"})).unwrap();
        assert_eq!(empty, explicit);
        assert!(serde_json::from_value::<MutualReceptions>(json!({"receptions":null})).is_err());
        assert!(serde_json::from_value::<MutualReceptions>(json!({"receptions":[null]})).is_err());
    }

    #[test]
    fn stored_reception_models_reach_actual_report_without_a_factory() {
        let model: MutualReceptions =
            serde_json::from_value(json!({"receptions":[pair()]})).unwrap();
        let report = ReportGenerator::with_defaults(ReportModel::Receptions(&model))
            .generate_report(None, None)
            .unwrap();
        for text in ["Mutual Receptions", "Sun", "Moon", "Domicile"] {
            assert!(report.contains(text), "missing stored report field {text}");
        }
        let empty: MutualReceptions = serde_json::from_value(json!({})).unwrap();
        let report = ReportGenerator::with_defaults(ReportModel::Receptions(&empty))
            .generate_report(None, None)
            .unwrap();
        assert!(report.contains("No mutual receptions between the classical planets."));
    }
}
