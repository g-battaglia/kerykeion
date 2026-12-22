//! Relationship score + house comparison conformance vs pinned Python.
//!
//! Inputs: subjects shared with `validation/references/reference-chartdata/`
//! (ChartA/ChartB, Kerykeion 6.0.3 + libephemeris 3.2.1) and
//! reference outputs in `validation/references/reference-relationship-score-house-comparison/` (see
//! `tools/reference/dump_relationship_score_house_comparison_reference.py` + `provenance.json`). The Rust
//! factories re-run on the deserialized Python subject positions, so this
//! compares the two analyses with identical subject positions.
//!
//! Predeclared criteria: counts, names, rules, descriptions, details
//! strings, score values and house numbers/names exactly; floating orbs
//! and in-sign degrees within 1e-6 (same budget as the aspects
//! conformance); symmetry holds for score value/description only —
//! endpoint order follows subject order by source design.

use std::path::PathBuf;

use kerykeion_core::analysis::house_comparison::{
    HouseComparison, HouseComparisonFactory, PointInHouse,
};
use kerykeion_core::analysis::relationship::{
    RelationshipScore, RelationshipScoreFactoryV1 as RelationshipScoreFactory,
};
use kerykeion_core::foundation::models::Subject;
use kerykeion_core::foundation::points::AstrologicalPoint;
use kerykeion_core::subjects::chart_data::{
    ChartData, ChartDataOptions, ChartType, create_chart_data,
};
use kerykeion_core::techniques::returns::{ReturnSubject, ReturnType};

fn workspace() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).to_owned()
}

fn load_subject(name: &str) -> Subject {
    let text = std::fs::read_to_string(
        workspace().join(format!("validation/references/reference-chartdata/{name}")),
    )
    .unwrap();
    serde_json::from_str(&text).unwrap()
}

fn load_port12(name: &str) -> serde_json::Value {
    let text = std::fs::read_to_string(workspace().join(format!(
        "validation/references/reference-relationship-score-house-comparison/{name}"
    )))
    .unwrap();
    serde_json::from_str(&text).unwrap()
}

fn check_score(got: &RelationshipScore, expected: &serde_json::Value, context: &str) {
    assert_eq!(
        serde_json::json!(got.score_value),
        expected["score_value"],
        "{context}: score_value"
    );
    assert_eq!(
        got.score_description.as_str(),
        expected["score_description"].as_str().unwrap(),
        "{context}: score_description"
    );
    assert_eq!(
        got.is_destiny_sign,
        expected["is_destiny_sign"].as_bool().unwrap(),
        "{context}: is_destiny_sign"
    );
    let expected_aspects = expected["aspects"].as_array().unwrap();
    assert_eq!(
        got.aspects.len(),
        expected_aspects.len(),
        "{context}: aspect count"
    );
    for (computed, exp) in got.aspects.iter().zip(expected_aspects.iter()) {
        assert_eq!(
            computed.p1_name,
            exp["p1_name"].as_str().unwrap(),
            "{context}"
        );
        assert_eq!(
            computed.p2_name,
            exp["p2_name"].as_str().unwrap(),
            "{context}"
        );
        assert_eq!(
            computed.aspect,
            exp["aspect"].as_str().unwrap(),
            "{context}"
        );
        let want = exp["orbit"].as_f64().unwrap();
        assert!(
            (computed.orbit - want).abs() < 1e-6,
            "{context}: orbit {}-{}: got {}, want {want}",
            computed.p1_name,
            computed.p2_name,
            computed.orbit
        );
    }
    let expected_breakdown = expected["score_breakdown"].as_array().unwrap();
    assert_eq!(
        got.score_breakdown.len(),
        expected_breakdown.len(),
        "{context}: breakdown count"
    );
    for (computed, exp) in got.score_breakdown.iter().zip(expected_breakdown.iter()) {
        assert_eq!(computed.rule, exp["rule"].as_str().unwrap(), "{context}");
        assert_eq!(
            computed.description,
            exp["description"].as_str().unwrap(),
            "{context}"
        );
        assert_eq!(
            serde_json::json!(computed.points),
            exp["points"],
            "{context}"
        );
        assert_eq!(
            computed.details.as_deref(),
            exp["details"].as_str(),
            "{context}"
        );
    }
    // Both input subjects travel with the score, in order.
    assert_eq!(got.subjects.len(), 2, "{context}: subjects");
}

fn check_point_in_house(got: &PointInHouse, expected: &serde_json::Value, context: &str) {
    assert_eq!(
        got.point_name,
        expected["point_name"].as_str().unwrap(),
        "{context}"
    );
    let want_degree = expected["point_degree"].as_f64().unwrap();
    assert!(
        (got.point_degree - want_degree).abs() < 1e-6,
        "{context}: point_degree {}: got {}, want {want_degree}",
        got.point_name,
        got.point_degree
    );
    assert_eq!(
        got.point_sign.as_str(),
        expected["point_sign"].as_str().unwrap(),
        "{context}"
    );
    assert_eq!(
        got.point_owner_name,
        expected["point_owner_name"].as_str().unwrap(),
        "{context}"
    );
    assert_eq!(
        got.point_owner_house_number,
        expected["point_owner_house_number"].as_i64(),
        "{context}"
    );
    assert_eq!(
        got.point_owner_house_name.as_deref(),
        expected["point_owner_house_name"].as_str(),
        "{context}"
    );
    assert_eq!(
        got.projected_house_number,
        expected["projected_house_number"].as_i64().unwrap(),
        "{context}"
    );
    assert_eq!(
        got.projected_house_name.as_str(),
        expected["projected_house_name"].as_str().unwrap(),
        "{context}"
    );
    assert_eq!(
        got.projected_house_owner_name,
        expected["projected_house_owner_name"].as_str().unwrap(),
        "{context}"
    );
}

fn check_house_comparison(got: &HouseComparison, expected: &serde_json::Value, context: &str) {
    assert_eq!(
        got.first_subject_name,
        expected["first_subject_name"].as_str().unwrap(),
        "{context}"
    );
    assert_eq!(
        got.second_subject_name,
        expected["second_subject_name"].as_str().unwrap(),
        "{context}"
    );
    for (got_list, key) in [
        (
            &got.first_points_in_second_houses,
            "first_points_in_second_houses",
        ),
        (
            &got.second_points_in_first_houses,
            "second_points_in_first_houses",
        ),
        (
            &got.first_cusps_in_second_houses,
            "first_cusps_in_second_houses",
        ),
        (
            &got.second_cusps_in_first_houses,
            "second_cusps_in_first_houses",
        ),
    ] {
        let expected_list = expected[key].as_array().unwrap();
        assert_eq!(
            got_list.len(),
            expected_list.len(),
            "{context}: {key} count"
        );
        for (computed, exp) in got_list.iter().zip(expected_list.iter()) {
            check_point_in_house(computed, exp, &format!("{context} {key}"));
        }
    }
}

#[test]
fn relationship_score_default_matches_reference() {
    let first = load_subject("first_subject.json");
    let second = load_subject("second_subject.json");
    let expected = load_port12("score_default.json");
    let score = RelationshipScoreFactory::new(&first, &second, true, None)
        .unwrap()
        .get_relationship_score()
        .unwrap();
    check_score(&score, &expected, "score_default");
}

#[test]
fn relationship_score_variants_match_reference() {
    let first = load_subject("first_subject.json");
    let second = load_subject("second_subject.json");

    // Minor aspects enabled: the extra semi-sextile-class hits score too.
    let expected = load_port12("score_all_aspects.json");
    let score = RelationshipScoreFactory::new(&first, &second, false, None)
        .unwrap()
        .get_relationship_score()
        .unwrap();
    check_score(&score, &expected, "score_all_aspects");

    // Tighter axis orb: no scoring aspect touches an axis here, so the
    // result equals the default — the reference pins that, not the test.
    let expected = load_port12("score_axis2.json");
    let score = RelationshipScoreFactory::new(&first, &second, true, Some(2.0))
        .unwrap()
        .get_relationship_score()
        .unwrap();
    check_score(&score, &expected, "score_axis2");
}

#[test]
fn relationship_score_symmetry_is_value_only() {
    // Source design: the value/description are symmetric, but
    // endpoint and destiny-sign detail order follows subject order.
    let first = load_subject("first_subject.json");
    let second = load_subject("second_subject.json");
    let expected = load_port12("score_swapped.json");
    let score = RelationshipScoreFactory::new(&second, &first, true, None)
        .unwrap()
        .get_relationship_score()
        .unwrap();
    check_score(&score, &expected, "score_swapped");
    let straight = RelationshipScoreFactory::new(&first, &second, true, None)
        .unwrap()
        .get_relationship_score()
        .unwrap();
    assert_eq!(score.score_value, straight.score_value);
    assert_eq!(score.score_description, straight.score_description);
}

#[test]
fn house_comparison_matches_reference() {
    let first = load_subject("first_subject.json");
    let second = load_subject("second_subject.json");
    let expected = load_port12("house_default.json");
    let comparison = HouseComparisonFactory::new(&first, &second, None)
        .unwrap()
        .get_house_comparison()
        .unwrap();
    check_house_comparison(&comparison, &expected, "house_default");

    let expected = load_port12("house_subset.json");
    let comparison = HouseComparisonFactory::new(
        &first,
        &second,
        Some(vec![
            AstrologicalPoint::Sun,
            AstrologicalPoint::Moon,
            AstrologicalPoint::Ascendant,
        ]),
    )
    .unwrap()
    .get_house_comparison()
    .unwrap();
    check_house_comparison(&comparison, &expected, "house_subset");
}

#[test]
fn return_inner_subject_compares_like_direct_subject() {
    // The pin types planetary return subjects on `HouseComparisonFactory`
    // (`house_comparison/factory.py:51-54`); the borrowed native base reads
    // the actual return points/configuration without creating a dated subject,
    // with the same result as a directly supplied subject.
    let first = load_subject("first_subject.json");
    let second = load_subject("second_subject.json");
    let returned = ReturnSubject {
        subject: first.clone().into_base().into(),
        return_type: ReturnType::Solar,
    };
    let via_return = HouseComparisonFactory::new(returned.subject.as_ref(), &second, None)
        .unwrap()
        .get_house_comparison()
        .unwrap();
    let direct = HouseComparisonFactory::new(&first, &second, None)
        .unwrap()
        .get_house_comparison()
        .unwrap();
    assert_eq!(via_return, direct);
    check_house_comparison(
        &via_return,
        &load_port12("house_default.json"),
        "house_default via return subject",
    );
}

#[test]
fn chart_data_embeds_port12_analyses() {
    // The synastry chart carries the same analyses the standalone
    // factories produce (and the same payloads the pinned Python embeds
    // in its own synastry output).
    let first = load_subject("first_subject.json");
    let second = load_subject("second_subject.json");
    let options = ChartDataOptions {
        include_house_comparison: true,
        include_relationship_score: true,
        score_version: kerykeion_core::analysis::relationship::ScoreVersion::V1,
        ..ChartDataOptions::default()
    };
    let data = create_chart_data(ChartType::Synastry, &first, Some(&second), &options).unwrap();
    let ChartData::Dual(dual) = data else {
        panic!("expected dual chart data");
    };
    let comparison = dual.house_comparison.as_ref().expect("house comparison");
    check_house_comparison(
        comparison,
        &load_port12("house_default.json"),
        "synastry house_comparison",
    );
    let score = dual.relationship_score.as_ref().expect("score");
    check_score(score, &load_port12("score_default.json"), "synastry score");

    // Cross-check against the pinned Python synastry payload itself.
    let text = std::fs::read_to_string(
        workspace().join("validation/references/reference-chartdata/synastry.json"),
    )
    .unwrap();
    let expected: serde_json::Value = serde_json::from_str(&text).unwrap();
    check_house_comparison(
        comparison,
        &expected["house_comparison"],
        "reference synastry house_comparison",
    );
    check_score(
        score,
        &expected["relationship_score"],
        "reference synastry relationship_score",
    );

    // Opt-out flags leave both analyses absent without failing the chart.
    let options = ChartDataOptions {
        include_house_comparison: false,
        include_relationship_score: false,
        ..ChartDataOptions::default()
    };
    let data = create_chart_data(ChartType::Synastry, &first, Some(&second), &options).unwrap();
    let ChartData::Dual(dual) = data else {
        panic!("expected dual chart data");
    };
    assert!(dual.house_comparison.is_none());
    assert!(dual.relationship_score.is_none());
}

#[test]
fn port12_frame_and_sun_errors_match_source() {
    let first = load_subject("first_subject.json");

    // Mixed Tropical/Sidereal frames are rejected, not scored.
    let text = std::fs::read_to_string(
        workspace().join("validation/references/reference-chartdata/first_subject.json"),
    )
    .unwrap();
    let mut sidereal_value: serde_json::Value = serde_json::from_str(&text).unwrap();
    sidereal_value["zodiac_type"] = serde_json::json!("Sidereal");
    sidereal_value["sidereal_mode"] = serde_json::json!("LAHIRI");
    let sidereal: Subject = serde_json::from_value(sidereal_value).unwrap();
    let err = RelationshipScoreFactory::new(&first, &sidereal, true, None).unwrap_err();
    assert!(err.to_string().contains("zodiac_type"), "{err}");
    let err = HouseComparisonFactory::new(&first, &sidereal, None).unwrap_err();
    assert!(err.to_string().contains("zodiac_type"), "{err}");

    // A partner without a Sun cannot be scored (geocentric technique),
    // while the chart-data path skips the score with the chart intact.
    let text = std::fs::read_to_string(
        workspace().join("validation/references/reference-chartdata/second_subject.json"),
    )
    .unwrap();
    let mut sunless_value: serde_json::Value = serde_json::from_str(&text).unwrap();
    sunless_value["sun"] = serde_json::Value::Null;
    let sunless: Subject = serde_json::from_value(sunless_value).unwrap();
    assert!(sunless.sun.is_none());
    let factory = RelationshipScoreFactory::new(&first, &sunless, true, None).unwrap();
    let err = factory.get_relationship_score().unwrap_err();
    assert!(err.to_string().contains("include the Sun"), "{err}");

    let options = ChartDataOptions {
        include_house_comparison: true,
        include_relationship_score: true,
        score_version: kerykeion_core::analysis::relationship::ScoreVersion::V1,
        ..ChartDataOptions::default()
    };
    let data = create_chart_data(ChartType::Synastry, &first, Some(&sunless), &options).unwrap();
    let ChartData::Dual(dual) = data else {
        panic!("expected dual chart data");
    };
    assert!(dual.relationship_score.is_none(), "sunless score skipped");
    assert!(dual.house_comparison.is_some(), "houses need no Sun");
}

/// Owned stored score results exercise scalar and width admission independently
/// of the scoring policy and its retained subject/aspect calculations.
mod stored_relationship_result_admission {
    use kerykeion_core::analysis::relationship::{
        RelationshipScore, RelationshipScoreAspect, RelationshipScoreView, ScoreBreakdownItem,
    };
    use kerykeion_core::foundation::json::Value as RawValue;
    use kerykeion_core::reports::report::{ReportGenerator, ReportModel};
    use kerykeion_core::subjects::chart_data::{
        AnySubject, ChartData, DualChartData, StoredChartDocument, chart_data_from_model_document,
    };
    use kerykeion_core::subjects::context::{dual_chart_data_to_context, stored_chart_to_context};
    use serde_json::{Value, json};

    /// Endpoint and aspect identifiers are plain caller text in this declaration.
    fn aspect() -> Value {
        json!({"p1_name":"00031", "p2_name":"00022", "aspect":"owned aspect", "orbit":12.5})
    }

    /// A complete required audit record with nullable optional details.
    fn breakdown() -> Value {
        json!({"rule":"00031", "description":"owned rule", "points":-4_294_967_296_i64})
    }

    /// Recorded values need not be recalculated into the supplied description.
    /// An empty subjects list is valid storage; no factory cardinality is added.
    fn score() -> Value {
        json!({"score_value":4_294_967_296_i64, "score_description":"Minimal",
               "is_destiny_sign":false, "aspects":[aspect()],
               "score_breakdown":[breakdown()], "subjects":[]})
    }

    /// Vary only the four declared numeric/boolean fields in the owned score.
    fn raw_score() -> Value {
        let mut value = score();
        value["score_value"] = json!("4_294_967_296.0");
        value["is_destiny_sign"] = json!("off");
        value["aspects"][0]["orbit"] = json!(" \t1_2.5\n");
        value["score_breakdown"][0]["points"] = json!("-4_294_967_296.0");
        value
    }

    #[test]
    fn stored_relationship_scalars_reach_direct_leaves_and_nested_result() {
        let mut supplied = aspect();
        supplied["orbit"] = json!("1_2.5");
        let direct: RelationshipScoreAspect = serde_json::from_value(supplied).unwrap();
        assert_eq!(direct.p1_name, "00031");
        assert_eq!(direct.aspect, "owned aspect");
        assert_eq!(direct.orbit, 12.5);
        let mut supplied = breakdown();
        supplied["points"] = json!("-4_294_967_296.0");
        let direct: ScoreBreakdownItem = serde_json::from_value(supplied).unwrap();
        assert_eq!(json!(direct.points), json!(-4_294_967_296_i64));
        assert_eq!(direct.details, None);
        let expected: Box<RelationshipScore> = serde_json::from_value(score()).unwrap();
        let actual: Box<RelationshipScore> = serde_json::from_value(raw_score()).unwrap();
        assert_eq!(actual, expected);
        assert_eq!(actual.score_description.as_str(), "Minimal");
        let mut boolean = score();
        boolean["score_value"] = json!(true);
        boolean["is_destiny_sign"] = json!(1);
        boolean["aspects"][0]["orbit"] = json!(true);
        boolean["score_breakdown"][0]["points"] = json!(true);
        let actual: Box<RelationshipScore> = serde_json::from_value(boolean).unwrap();
        assert_eq!(json!(actual.score_value), json!(1));
        assert!(actual.is_destiny_sign);
        assert_eq!(actual.aspects[0].orbit, 1.0);
        assert_eq!(json!(actual.score_breakdown[0].points), json!(1));
    }

    #[test]
    fn stored_relationship_integer_metadata_keeps_checked_i64_width() {
        for value in [i64::MIN, -1, 4_294_967_296, i64::MAX] {
            for raw in [json!(value), json!(value.to_string())] {
                let mut supplied = score();
                supplied["score_value"] = raw.clone();
                supplied["score_breakdown"][0]["points"] = raw.clone();
                let decoded: Box<RelationshipScore> = serde_json::from_value(supplied).unwrap();
                assert_eq!(json!(decoded.score_value), json!(value));
                assert_eq!(json!(decoded.score_breakdown[0].points), json!(value));
                let encoded = serde_json::to_value(decoded).unwrap();
                assert_eq!(encoded["score_value"], json!(value));
                assert_eq!(encoded["score_breakdown"][0]["points"], json!(value));
                let mut item = breakdown();
                item["points"] = raw;
                let decoded: ScoreBreakdownItem = serde_json::from_value(item).unwrap();
                assert_eq!(json!(decoded.points), json!(value));
            }
        }
    }

    #[test]
    fn stored_relationship_required_defaults_null_labels_and_literals_remain_declared() {
        let mut minimal = score();
        minimal.as_object_mut().unwrap().remove("score_breakdown");
        let decoded: Box<RelationshipScore> = serde_json::from_value(minimal).unwrap();
        assert!(decoded.score_breakdown.is_empty());
        for field in [
            "score_value",
            "score_description",
            "is_destiny_sign",
            "aspects",
            "subjects",
        ] {
            let mut supplied = score();
            supplied.as_object_mut().unwrap().remove(field);
            assert!(
                serde_json::from_value::<Box<RelationshipScore>>(supplied).is_err(),
                "missing {field}"
            );
        }
        for field in ["rule", "description", "points"] {
            let mut item = breakdown();
            item.as_object_mut().unwrap().remove(field);
            assert!(
                serde_json::from_value::<ScoreBreakdownItem>(item).is_err(),
                "missing {field}"
            );
        }
        for (pointer, invalid) in [
            ("/score_value", Value::Null),
            ("/score_value", json!("1.5")),
            ("/score_value", json!(u64::MAX)),
            ("/is_destiny_sign", Value::Null),
            ("/is_destiny_sign", json!("2")),
            ("/aspects", Value::Null),
            ("/aspects/0/orbit", json!("NaN")),
            ("/aspects/0/p1_name", json!(31)),
            ("/score_breakdown", Value::Null),
            ("/score_breakdown/0/points", json!(u64::MAX)),
            ("/score_breakdown/0/points", Value::Null),
            ("/score_breakdown/0/rule", json!(31)),
            ("/subjects", Value::Null),
        ] {
            let mut supplied = score();
            *supplied.pointer_mut(pointer).unwrap() = invalid;
            assert!(
                serde_json::from_value::<Box<RelationshipScore>>(supplied).is_err(),
                "{pointer}"
            );
        }
        let mut nullable = breakdown();
        nullable["details"] = Value::Null;
        let item: ScoreBreakdownItem = serde_json::from_value(nullable.clone()).unwrap();
        assert_eq!(item.details, None);
        nullable["details"] = json!(31);
        assert!(serde_json::from_value::<ScoreBreakdownItem>(nullable).is_err());
        for label in [
            "Minimal",
            "Medium",
            "Important",
            "Very Important",
            "Exceptional",
            "Rare Exceptional",
        ] {
            let mut supplied = score();
            supplied["score_description"] = json!(label);
            let decoded: Box<RelationshipScore> = serde_json::from_value(supplied).unwrap();
            assert_eq!(decoded.score_description.as_str(), label);
        }
        for label in ["minimal", "Minimal ", "unknown"] {
            let mut supplied = score();
            supplied["score_description"] = json!(label);
            assert!(serde_json::from_value::<Box<RelationshipScore>>(supplied).is_err());
        }
    }

    /// Retain existing nominal subjects, supplying analyses without calculating.
    fn chart(raw: bool) -> Value {
        let mut value: Value = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/validation/references/reference-chartdata/synastry.json"
        )))
        .unwrap();
        let mut model = if raw { raw_score() } else { score() };
        model["subjects"] = json!([
            value["first_subject"].clone(),
            value["second_subject"].clone()
        ]);
        value["relationship_score"] = model;
        value["aspects"] = json!([]);
        value["active_aspects"] = json!([]);
        value
    }

    #[test]
    fn stored_relationship_score_reaches_canonical_chart_context_and_public_report() {
        let raw = chart(true);
        let canonical = chart_data_from_model_document(&raw).unwrap();
        let ChartData::CanonicalDual(canonical) = canonical else {
            panic!("dual owner");
        };
        assert!(matches!(&canonical.first_subject, AnySubject::Dated(_)));
        assert!(matches!(&canonical.second_subject, AnySubject::Dated(_)));
        let model = canonical.relationship_score.as_ref().unwrap();
        assert_eq!(json!(model.score_value), json!(4_294_967_296_i64));
        assert_eq!(model.subjects.len(), 2);
        let expected: Box<DualChartData> = serde_json::from_value(chart(false)).unwrap();
        let actual: Box<DualChartData> = serde_json::from_value(raw).unwrap();
        assert_eq!(actual, expected);
        let model = actual.relationship_score.as_ref().unwrap();
        assert_eq!(model.subjects[0].name, actual.first_subject.name);
        assert_eq!(model.subjects[1].name, actual.second_subject.name);
        let context = dual_chart_data_to_context(&expected);
        assert!(context.contains("4294967296"));
        assert_eq!(dual_chart_data_to_context(&actual), context);
        let report = |model: &DualChartData| {
            ReportGenerator::with_defaults(ReportModel::DualChart(model))
                .generate_report(None, None)
                .unwrap()
        };
        let expected_report = report(&expected);
        assert!(expected_report.contains("Relationship Score Summary"));
        assert!(expected_report.contains("4294967296"));
        assert!(expected_report.contains("00031"));
        assert_eq!(report(&actual), expected_report);
    }

    #[test]
    fn stored_summary_coercions_are_canonical_before_context_rendering() {
        let raw = RawValue::from_value(chart(true));
        let owner = StoredChartDocument::from_model_document("DualChartDataModel", &raw).unwrap();
        assert!(matches!(
            owner.relationship_score(),
            Some(RelationshipScoreView::Stored(_))
        ));

        // This public stored renderer reaches all four invariant-only summary
        // matches. Successful output proves canonical object/integer/string/bool
        // admission without exposing the stored owner's private document.
        // Exercise this path, not only the independently typed score decoder.
        let context = stored_chart_to_context("DualChartDataModel", &raw).unwrap();
        for attribute in [
            "value=\"4294967296\"",
            "description=\"Minimal\"",
            "destiny_sign=\"false\"",
        ] {
            assert!(context.contains(attribute));
        }
        for absent in [false, true] {
            let mut input = chart(true);
            if absent {
                input.as_object_mut().unwrap().remove("relationship_score");
            } else {
                input["relationship_score"] = Value::Null;
            }
            let raw = RawValue::from_value(input);
            let owner =
                StoredChartDocument::from_model_document("DualChartDataModel", &raw).unwrap();
            assert!(owner.relationship_score().is_none());
            assert!(
                !stored_chart_to_context("DualChartDataModel", &raw)
                    .unwrap()
                    .contains("<relationship_score")
            );
        }
    }

    #[test]
    fn stored_summary_missing_fields_and_wrong_shapes_fail_before_rendering() {
        let mut invalid = Vec::new();
        for field in ["score_value", "score_description", "is_destiny_sign"] {
            let mut input = chart(true);
            input["relationship_score"]
                .as_object_mut()
                .unwrap()
                .remove(field);
            invalid.push(input);
        }
        for value in [json!(42), json!("not a score"), json!([]), json!(true)] {
            let mut input = chart(true);
            input["relationship_score"] = value;
            invalid.push(input);
        }
        for (field, value) in [
            ("score_value", json!("1.5")),
            ("score_description", json!(42)),
            ("is_destiny_sign", json!("2")),
        ] {
            let mut input = chart(true);
            input["relationship_score"][field] = value;
            invalid.push(input);
        }
        // Each error must be returned by admission, before any stored field match.
        for input in invalid {
            let raw = RawValue::from_value(input);
            assert!(StoredChartDocument::from_model_document("DualChartDataModel", &raw).is_err());
            assert!(stored_chart_to_context("DualChartDataModel", &raw).is_err());
        }
    }
}
