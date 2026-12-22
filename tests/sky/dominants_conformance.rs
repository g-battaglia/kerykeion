//! Dominants calculator vs pinned Python.
//!
//! Inputs: `validation/references/reference-dominants/` (Kerykeion 6.0.3 + libephemeris
//! 3.2.1; see `tools/reference/dump_dominants_reference.py` + `provenance.json`).
//! `cases.json` drives the matrix: the Rust factory re-runs each case on the
//! deserialized Python subject with the dumped configuration (the dumped
//! prenatal syzygy feeds the Almuten), so this compares dominant calculations with
//! identical inputs.
//!
//! Predeclared criteria: strategy name, method, every winner, category
//! lengths, entry names/ranks/dominant flags and integer percentages
//! exactly; float scores and breakdown points within 1e-9 (exact-decimal
//! halfway rounding at the 4th place cannot occur for these sums, and the
//! epsilon sits far below any scoring step); breakdown
//! category/target/rule/detail strings exactly, in order.

use std::collections::HashMap;
use std::path::PathBuf;

use kerykeion_core::analysis::dominants::{
    DominantMethod, DominantSelection, DominantsConfig, DominantsFactory, SyzygyInfo, SyzygyKind,
};
use kerykeion_core::foundation::models::Subject;
use kerykeion_core::subjects::chart_data::DistributionMethod;

const SCORE_TOL: f64 = 1e-9;

fn workspace() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).to_owned()
}

fn load(name: &str) -> serde_json::Value {
    let text = std::fs::read_to_string(
        workspace().join(format!("validation/references/reference-dominants/{name}")),
    )
    .unwrap();
    serde_json::from_str(&text).unwrap()
}

fn load_subject(name: &str) -> Subject {
    let text = std::fs::read_to_string(
        workspace().join(format!("validation/references/reference-dominants/{name}")),
    )
    .unwrap();
    serde_json::from_str(&text).unwrap()
}

fn opt_str(value: &serde_json::Value) -> Option<String> {
    value.as_str().map(str::to_owned)
}

#[test]
fn dominants_matrix_matches_reference() {
    let cases = load("cases.json");
    let cases = cases.as_array().unwrap();
    assert!(!cases.is_empty(), "reference matrix must not be empty");
    for case in cases {
        let file = case["file"].as_str().unwrap();
        let context = format!(
            "{} strategy={} config={}",
            file,
            case["strategy"].as_str().unwrap(),
            case["config"]
        );
        let subject = load_subject(case["subject"].as_str().unwrap());
        let config_value = &case["config"];
        let custom_weights: Option<HashMap<String, f64>> =
            config_value["custom_weights"].as_object().map(|map| {
                map.iter()
                    .map(|(key, value)| (key.clone(), value.as_f64().unwrap()))
                    .collect()
            });
        let config = DominantsConfig {
            active_points: config_value["active_points"].as_array().map(|names| {
                names
                    .iter()
                    .map(|name| name.as_str().unwrap().to_owned())
                    .collect()
            }),
            distribution_method: DistributionMethod::parse(
                config_value["distribution_method"].as_str().unwrap(),
            )
            .unwrap(),
            custom_weights,
            include_accidental_dignities: config_value["include_accidental_dignities"]
                .as_bool()
                .unwrap(),
            include_score_breakdown: config_value["include_score_breakdown"].as_bool().unwrap(),
            dominant_planet_count: config_value["dominant_planet_count"].as_u64().unwrap() as usize,
        };
        let syzygy_value = load(case["syzygy"].as_str().unwrap());
        let syzygy = SyzygyInfo {
            degree: syzygy_value["degree"].as_f64().unwrap(),
            kind: match syzygy_value["kind"].as_str().unwrap() {
                "New" => SyzygyKind::New,
                "Full" => SyzygyKind::Full,
                other => panic!("unknown syzygy kind {other}"),
            },
            julian_day: syzygy_value["julian_day"].as_f64().unwrap(),
        };
        let method = DominantMethod::parse(case["strategy"].as_str().unwrap()).unwrap();
        let got = DominantsFactory::from_subject(
            &subject,
            DominantSelection::Method(method),
            &config,
            Some(&syzygy),
        )
        .unwrap();
        let expected = load(file);

        assert_eq!(
            got.strategy_name,
            expected["strategy_name"].as_str().unwrap(),
            "{context}"
        );
        assert_eq!(
            got.method.map(|m| m.as_str().to_owned()),
            opt_str(&expected["method"]),
            "{context}: method"
        );
        for (winner, key) in [
            (&got.dominant_planet, "dominant_planet"),
            (&got.dominant_sign, "dominant_sign"),
            (&got.dominant_element, "dominant_element"),
            (&got.dominant_quality, "dominant_quality"),
            (&got.dominant_house, "dominant_house"),
        ] {
            assert_eq!(winner.clone(), opt_str(&expected[key]), "{context}: {key}");
        }

        let got_value = serde_json::to_value(&got).unwrap();
        for category in [
            "planets",
            "signs",
            "elements",
            "qualities",
            "houses",
            "polarities",
            "hemispheres",
            "quadrants",
        ] {
            let got_entries = got_value[category].as_array().unwrap();
            let expected_entries = expected[category].as_array().unwrap();
            assert_eq!(
                got_entries.len(),
                expected_entries.len(),
                "{context}: {category} length"
            );
            for (entry, exp) in got_entries.iter().zip(expected_entries.iter()) {
                assert_eq!(
                    entry["name"].as_str(),
                    exp["name"].as_str(),
                    "{context}: {category} name"
                );
                assert_eq!(
                    entry["rank"].as_u64(),
                    exp["rank"].as_u64(),
                    "{context}: {category} rank"
                );
                assert_eq!(
                    entry["is_dominant"].as_bool(),
                    exp["is_dominant"].as_bool(),
                    "{context}: {category} flag"
                );
                assert_eq!(
                    entry["percentage"].as_f64(),
                    exp["percentage"].as_f64(),
                    "{context}: {category} percentage"
                );
                let (score, want) = (
                    entry["score"].as_f64().unwrap(),
                    exp["score"].as_f64().unwrap(),
                );
                assert!(
                    (score - want).abs() <= SCORE_TOL,
                    "{context}: {category} score {score} vs {want}"
                );
            }
        }

        let got_breakdown = got_value["score_breakdown"].as_array().unwrap();
        let expected_breakdown = expected["score_breakdown"].as_array().unwrap();
        assert_eq!(
            got_breakdown.len(),
            expected_breakdown.len(),
            "{context}: breakdown length"
        );
        for (item, exp) in got_breakdown.iter().zip(expected_breakdown.iter()) {
            for key in ["category", "target", "rule"] {
                assert_eq!(
                    item[key].as_str(),
                    exp[key].as_str(),
                    "{context}: breakdown {key}"
                );
            }
            // Absent and null details both mean "no detail".
            assert_eq!(
                opt_str(&item["detail"]),
                opt_str(&exp["detail"]),
                "{context}: breakdown detail"
            );
            let (points, want) = (
                item["points"].as_f64().unwrap(),
                exp["points"].as_f64().unwrap(),
            );
            assert!(
                (points - want).abs() <= SCORE_TOL,
                "{context}: breakdown points {points} vs {want}"
            );
        }
    }
}

#[test]
fn unknown_method_is_rejected_with_valid_names() {
    let error = DominantMethod::parse("vedic").unwrap_err();
    let message = error.to_string();
    assert!(message.contains("modern"), "names modern: {message}");
    assert!(
        message.contains("almuten_figuris"),
        "names almuten: {message}"
    );
    assert!(message.contains("elemental"), "names elemental: {message}");
}

/// Stored result models admit declared scalars before the existing report
/// reads them. These owned documents do not run a calculator or ephemeris.
mod stored_dominants_admission {
    use kerykeion_core::analysis::dominants::{DominantBreakdownItem, DominantScore, Dominants};
    use kerykeion_core::reports::report::{ReportGenerator, ReportModel};
    use serde_json::{Value, json};

    /// One complete owned category entry with numeric-looking ordinary text.
    fn score() -> Value {
        json!({"name":"00031", "score":25.0, "percentage":100.0,
               "rank":1, "is_dominant":true})
    }

    /// One complete audit item; only its detail has an omitted default.
    fn breakdown() -> Value {
        json!({"category":"manual", "target":"00031", "rule":"owned",
               "points":-25.5})
    }

    /// Read scalars both directly and through every stored category ring.
    /// Rank is signed metadata, independent of a calculator's one-based order.
    #[test]
    fn dominants_stored_scalars_reach_all_nested_categories_and_audit_items() {
        let raw = json!({"name":"00031", "score":" \t2_5.0\n",
                         "percentage":true, "rank":"-4_294_967_296.0",
                         "is_dominant":"off"});
        let direct: DominantScore = serde_json::from_value(raw.clone()).unwrap();
        assert_eq!(direct.name, "00031");
        assert_eq!((direct.score, direct.percentage), (25.0, 1.0));
        assert_eq!(json!(direct.rank), json!(-4_294_967_296_i64));
        assert!(!direct.is_dominant);
        let mut document = json!({"strategy_name":"owned"});
        for category in [
            "planets",
            "signs",
            "elements",
            "qualities",
            "houses",
            "polarities",
            "hemispheres",
            "quadrants",
        ] {
            document[category] = json!([raw.clone()]);
        }
        let mut audit = breakdown();
        audit["points"] = json!(" -2_5.5 ");
        document["score_breakdown"] = json!([audit.clone()]);
        let nested: Dominants = serde_json::from_value(document.clone()).unwrap();
        for ring in [
            &nested.planets,
            &nested.signs,
            &nested.elements,
            &nested.qualities,
            &nested.houses,
            &nested.polarities,
            &nested.hemispheres,
            &nested.quadrants,
        ] {
            assert_eq!(ring.as_slice(), std::slice::from_ref(&direct));
        }
        let direct_audit: DominantBreakdownItem = serde_json::from_value(audit).unwrap();
        assert_eq!(direct_audit.points, -25.5);
        assert_eq!(direct_audit.detail, None);
        assert_eq!(nested.score_breakdown, vec![direct_audit]);
        for rank in [i64::MIN, -1, 4_294_967_296, i64::MAX] {
            let mut entry = score();
            entry["rank"] = json!(rank);
            let got: DominantScore = serde_json::from_value(entry).unwrap();
            assert_eq!(json!(got.rank), json!(rank));
            assert_eq!(serde_json::to_value(got).unwrap()["rank"], json!(rank));
        }
        let mut audit = breakdown();
        audit["points"] = json!(true);
        let got: DominantBreakdownItem = serde_json::from_value(audit).unwrap();
        assert_eq!(got.points, 1.0);
    }

    /// Each required leaf field remains required inside the enclosing model.
    /// A missing scoring field cannot silently become a zero or empty label.
    #[test]
    fn dominants_stored_score_and_breakdown_fields_are_required() {
        for field in ["name", "score", "percentage", "rank", "is_dominant"] {
            let mut entry = score();
            entry.as_object_mut().unwrap().remove(field);
            let error = serde_json::from_value::<DominantScore>(entry.clone()).unwrap_err();
            assert!(error.to_string().contains(field), "{field}: {error}");
            let document = json!({"strategy_name":"owned", "planets":[entry]});
            assert!(
                serde_json::from_value::<Dominants>(document).is_err(),
                "{field}"
            );
        }
        for field in ["category", "target", "rule", "points"] {
            let mut item = breakdown();
            item.as_object_mut().unwrap().remove(field);
            let error = serde_json::from_value::<DominantBreakdownItem>(item.clone()).unwrap_err();
            assert!(error.to_string().contains(field), "{field}: {error}");
            let document = json!({"strategy_name":"owned", "score_breakdown":[item]});
            assert!(
                serde_json::from_value::<Dominants>(document).is_err(),
                "{field}"
            );
        }
    }

    /// Scalar additions leave strings, defaults, nulls and capacity checked.
    /// Extra fields remain ignored, while required container/name shapes fail.
    #[test]
    fn dominants_stored_defaults_and_checked_scalar_boundaries_remain_distinct() {
        let minimal: Dominants = serde_json::from_value(json!({"strategy_name":"owned"})).unwrap();
        let encoded = serde_json::to_value(minimal).unwrap();
        for category in [
            "planets",
            "signs",
            "elements",
            "qualities",
            "houses",
            "polarities",
            "hemispheres",
            "quadrants",
            "score_breakdown",
        ] {
            assert_eq!(encoded[category], json!([]));
            let mut null = json!({"strategy_name":"owned"});
            null[category] = Value::Null;
            assert!(serde_json::from_value::<Dominants>(null).is_err());
        }
        for (field, invalid) in [
            ("name", json!(31)),
            ("score", json!("NaN")),
            ("percentage", json!("not a number")),
            ("rank", json!(1.5)),
            ("rank", json!(u64::MAX)),
            ("is_dominant", json!("2")),
            ("score", Value::Null),
            ("rank", Value::Null),
        ] {
            let mut entry = score();
            entry[field] = invalid;
            assert!(
                serde_json::from_value::<DominantScore>(entry.clone()).is_err(),
                "{field}"
            );
            assert!(
                serde_json::from_value::<Dominants>(
                    json!({"strategy_name":"owned", "planets":[entry]})
                )
                .is_err(),
                "{field}"
            );
        }
        let mut audit = breakdown();
        audit["detail"] = Value::Null;
        audit["extra"] = json!("ignored");
        let got: DominantBreakdownItem = serde_json::from_value(audit.clone()).unwrap();
        assert_eq!(got.detail, None);
        audit["detail"] = json!(31);
        assert!(serde_json::from_value::<DominantBreakdownItem>(audit).is_err());
        assert!(serde_json::from_value::<Dominants>(json!({})).is_err());
    }

    /// Winner strings retain their public storage but use existing literal
    /// vocabularies. The planet winner is separately unrestricted plain text.
    #[test]
    fn dominants_stored_winners_and_method_keep_declared_literal_domains() {
        let original = json!({"strategy_name":"owned", "dominant_planet":"caller body",
                              "dominant_sign":"Ari", "dominant_element":"Fire",
                              "dominant_quality":"Cardinal", "dominant_house":"First_House"});
        let got: Dominants = serde_json::from_value(original.clone()).unwrap();
        assert_eq!(got.dominant_planet.as_deref(), Some("caller body"));
        assert_eq!(got.dominant_sign.as_deref(), Some("Ari"));
        assert_eq!(got.dominant_element.as_deref(), Some("Fire"));
        assert_eq!(got.dominant_quality.as_deref(), Some("Cardinal"));
        assert_eq!(got.dominant_house.as_deref(), Some("First_House"));
        for (field, invalid) in [
            ("dominant_sign", "ari"),
            ("dominant_element", "fire"),
            ("dominant_quality", "cardinal"),
            ("dominant_house", "first_house"),
        ] {
            for value in [json!(invalid), json!(""), json!(31)] {
                let mut document = original.clone();
                document[field] = value;
                assert!(
                    serde_json::from_value::<Dominants>(document).is_err(),
                    "{field}"
                );
            }
            let mut document = original.clone();
            document[field] = Value::Null;
            assert!(serde_json::from_value::<Dominants>(document.clone()).is_ok());
            document.as_object_mut().unwrap().remove(field);
            assert!(serde_json::from_value::<Dominants>(document).is_ok());
        }
        for method in ["modern", "almuten_figuris", "elemental"] {
            let mut document = original.clone();
            document["method"] = json!(method);
            let got: Dominants = serde_json::from_value(document).unwrap();
            assert_eq!(got.method.unwrap().as_str(), method);
        }
        let mut invalid = original;
        invalid["method"] = json!("Modern");
        assert!(serde_json::from_value::<Dominants>(invalid).is_err());
    }

    /// A real report consumes the decoded owned model without computing it.
    /// Scalar spelling changes must not lose fields or select another model.
    #[test]
    fn dominants_stored_scalar_model_reaches_the_actual_report_consumer() {
        let numeric = json!({"strategy_name":"owned", "planets":[score()],
                             "dominant_planet":"00031"});
        let mut raw = numeric.clone();
        raw["planets"][0]["score"] = json!("2_5.0");
        raw["planets"][0]["percentage"] = json!("100");
        raw["planets"][0]["rank"] = json!("1.0");
        raw["planets"][0]["is_dominant"] = json!("TrUe");
        let baseline: Dominants = serde_json::from_value(numeric).unwrap();
        let supplied: Dominants = serde_json::from_value(raw).unwrap();
        let render = |model: &Dominants| {
            ReportGenerator::with_defaults(ReportModel::Dominants(model))
                .generate_report(None, None)
                .unwrap()
        };
        let expected = render(&baseline);
        assert!(expected.contains("Chart Dominants"));
        assert!(expected.contains("00031"));
        assert_eq!(render(&supplied), expected);
    }
}
