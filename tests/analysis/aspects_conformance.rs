//! Longitudinal + declination aspect conformance vs pinned Python.
//!
//! Inputs: owned fixtures in `validation/references/reference-aspects/` (Kerykeion
//! 6.0.3 + libephemeris 3.2.1, provenance in `provenance.json`; see
//! `tools/reference/dump_aspects_reference.py`). The Rust engine re-runs on the
//! deserialized Python subject positions, so this compares pure aspect
//! logic with identical inputs.

use std::path::PathBuf;

use kerykeion_core::analysis::aspects::{
    AspectOptions, dual_chart_aspects, dual_chart_declination_aspects, single_chart_aspects,
    single_chart_declination_aspects,
};
use kerykeion_core::foundation::models::Subject;

fn workspace() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).to_owned()
}

fn load_subject(name: &str) -> Subject {
    let text = std::fs::read_to_string(
        workspace().join(format!("validation/references/reference-aspects/{name}")),
    )
    .unwrap();
    serde_json::from_str(&text).unwrap()
}

fn load_json(name: &str) -> serde_json::Value {
    let text = std::fs::read_to_string(
        workspace().join(format!("validation/references/reference-aspects/{name}")),
    )
    .unwrap();
    serde_json::from_str(&text).unwrap()
}

fn movement_str(m: kerykeion_core::analysis::aspects::AspectMovement) -> &'static str {
    m.as_str()
}

#[test]
fn single_chart_matches_reference() {
    let subject = load_subject("first_subject.json");
    let expected = load_json("single.json");
    let result = single_chart_aspects(&subject, &AspectOptions::default()).unwrap();
    let expected_aspects = expected["aspects"].as_array().unwrap();
    assert_eq!(
        result.aspects.len(),
        expected_aspects.len(),
        "single aspect count"
    );
    for (computed, exp) in result.aspects.iter().zip(expected_aspects.iter()) {
        assert_eq!(computed.p1_name, exp["p1_name"].as_str().unwrap());
        assert_eq!(computed.p2_name, exp["p2_name"].as_str().unwrap());
        assert_eq!(computed.aspect, exp["aspect"].as_str().unwrap());
        assert_eq!(
            computed.aspect_degrees,
            exp["aspect_degrees"].as_i64().unwrap()
        );
        for (got, key) in [
            (computed.orbit, "orbit"),
            (computed.diff, "diff"),
            (computed.p1_abs_pos, "p1_abs_pos"),
            (computed.p2_abs_pos, "p2_abs_pos"),
            (computed.p1_speed, "p1_speed"),
            (computed.p2_speed, "p2_speed"),
        ] {
            let want = exp[key].as_f64().unwrap();
            assert!(
                (got - want).abs() < 1e-6,
                "{} {}-{}: got {got}, want {want}",
                key,
                computed.p1_name,
                computed.p2_name
            );
        }
        assert_eq!(
            movement_str(computed.aspect_movement),
            exp["aspect_movement"].as_str().unwrap()
        );
        assert_eq!(computed.p1, exp["p1"].as_i64().unwrap());
        assert_eq!(computed.p2, exp["p2"].as_i64().unwrap());
        assert_eq!(computed.p1_owner, exp["p1_owner"].as_str().unwrap());
        assert_eq!(computed.p2_owner, exp["p2_owner"].as_str().unwrap());
    }
    let expected_points: Vec<String> = expected["active_points"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_owned())
        .collect();
    assert_eq!(result.active_points, expected_points);
    let expected_aspect_names: Vec<(String, f64)> = expected["active_aspects"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| {
            (
                v["name"].as_str().unwrap().to_owned(),
                v["orb"].as_f64().unwrap(),
            )
        })
        .collect();
    let got_names: Vec<(String, f64)> = result
        .active_aspects
        .iter()
        .map(|a| (a.name.clone(), a.orb))
        .collect();
    assert_eq!(got_names, expected_aspect_names);
}

#[test]
fn dual_chart_matches_reference() {
    let first = load_subject("first_subject.json");
    let second = load_subject("second_subject.json");
    let expected = load_json("dual.json");
    let result =
        dual_chart_aspects(&first, &second, &AspectOptions::default(), false, false).unwrap();
    let expected_aspects = expected["aspects"].as_array().unwrap();
    assert_eq!(
        result.aspects.len(),
        expected_aspects.len(),
        "dual aspect count"
    );
    for (computed, exp) in result.aspects.iter().zip(expected_aspects.iter()) {
        assert_eq!(computed.p1_name, exp["p1_name"].as_str().unwrap());
        assert_eq!(computed.p2_name, exp["p2_name"].as_str().unwrap());
        assert_eq!(computed.aspect, exp["aspect"].as_str().unwrap());
        assert_eq!(
            computed.aspect_degrees,
            exp["aspect_degrees"].as_i64().unwrap()
        );
        for (got, key) in [
            (computed.orbit, "orbit"),
            (computed.diff, "diff"),
            (computed.p1_abs_pos, "p1_abs_pos"),
            (computed.p2_abs_pos, "p2_abs_pos"),
            (computed.p1_speed, "p1_speed"),
            (computed.p2_speed, "p2_speed"),
        ] {
            let want = exp[key].as_f64().unwrap();
            assert!(
                (got - want).abs() < 1e-6,
                "{} {}-{}: got {got}, want {want}",
                key,
                computed.p1_name,
                computed.p2_name
            );
        }
        assert_eq!(
            movement_str(computed.aspect_movement),
            exp["aspect_movement"].as_str().unwrap()
        );
    }
}

#[test]
fn declination_matches_reference() {
    let subject = load_subject("first_subject.json");
    let expected: serde_json::Value = load_json("single_declination.json");
    let result = single_chart_declination_aspects(&subject, None, 1.0).unwrap();
    let expected_list = expected.as_array().unwrap();
    assert_eq!(
        result.len(),
        expected_list.len(),
        "single declination count"
    );
    for (computed, exp) in result.iter().zip(expected_list.iter()) {
        assert_eq!(computed.p1_name, exp["p1_name"].as_str().unwrap());
        assert_eq!(computed.p2_name, exp["p2_name"].as_str().unwrap());
        assert_eq!(computed.aspect, exp["aspect"].as_str().unwrap());
        let want_orbit = exp["orbit"].as_f64().unwrap();
        assert!(
            (computed.orbit - want_orbit).abs() < 1e-9,
            "orbit {}-{}: got {}, want {}",
            computed.p1_name,
            computed.p2_name,
            computed.orbit,
            want_orbit
        );
    }
    let first = load_subject("first_subject.json");
    let second = load_subject("second_subject.json");
    let expected_dual: serde_json::Value = load_json("dual_declination.json");
    let dual = dual_chart_declination_aspects(&first, &second, None, 1.0).unwrap();
    assert_eq!(
        dual.len(),
        expected_dual.as_array().unwrap().len(),
        "dual declination count"
    );
    for (computed, exp) in dual.iter().zip(expected_dual.as_array().unwrap().iter()) {
        assert_eq!(computed.p1_name, exp["p1_name"].as_str().unwrap());
        assert_eq!(computed.p2_name, exp["p2_name"].as_str().unwrap());
        assert_eq!(computed.aspect, exp["aspect"].as_str().unwrap());
    }
}

/// Owned aspect scalars exercise declaration admission without calculating an
/// aspect. Numeric-looking text fields retain their original string values.
fn aspect_scalar_documents() -> (serde_json::Value, serde_json::Value) {
    let expected = serde_json::json!({
        "p1_name":"1_0", "p1_owner":"15.0", "p1_abs_pos":12.5,
        "p2_name":"Moon", "p2_owner":"owned", "p2_abs_pos":12.5,
        "aspect":"conjunction", "orbit":12.5, "aspect_degrees":90,
        "diff":12.5, "p1":-2_147_483_649_i64, "p2":2_147_483_648_i64,
        "p1_speed":12.5, "p2_speed":12.5, "aspect_movement":"Applying"
    });
    let mut supplied = expected.clone();
    for field in [
        "p1_abs_pos",
        "p2_abs_pos",
        "orbit",
        "diff",
        "p1_speed",
        "p2_speed",
    ] {
        supplied[field] = serde_json::json!(" 1_2.5 ");
    }
    supplied["aspect_degrees"] = serde_json::json!("9_0.0");
    supplied["p1"] = serde_json::json!("-2_147_483_649");
    supplied["p2"] = serde_json::json!("2_147_483_648.0");
    (supplied, expected)
}

/// Direct typed readers use the existing float/integer coercion owner and
/// preserve names and movement literals rather than normalizing the document.
#[test]
fn aspect_models_admit_shared_numeric_scalars() {
    use kerykeion_core::analysis::aspects::{ActiveAspectConfig, Aspect};

    let (supplied, expected) = aspect_scalar_documents();
    let model: Aspect = serde_json::from_value(supplied).unwrap();
    assert_eq!(serde_json::to_value(model).unwrap(), expected);
    let mut booleans = expected;
    booleans["p1_abs_pos"] = serde_json::json!(true);
    booleans["p1"] = serde_json::json!(false);
    let model: Aspect = serde_json::from_value(booleans).unwrap();
    assert_eq!(model.p1_abs_pos, 1.0);
    assert_eq!(model.p1, 0);
    let active: ActiveAspectConfig = serde_json::from_value(serde_json::json!({
        "name":"conjunction", "orb":true
    }))
    .unwrap();
    assert_eq!(active.name, "conjunction");
    assert_eq!(active.orb, 1.0);
}

/// Speed defaults remain zero, while explicit nulls, missing required fields,
/// malformed scalars, checked capacity and nominal failures stay errors.
#[test]
fn aspect_models_keep_defaults_and_checked_boundaries() {
    use kerykeion_core::analysis::aspects::{ActiveAspectConfig, Aspect};

    let (_, expected) = aspect_scalar_documents();
    let mut defaults = expected.clone();
    for field in ["p1_speed", "p2_speed"] {
        defaults.as_object_mut().unwrap().remove(field);
    }
    let model: Aspect = serde_json::from_value(defaults).unwrap();
    assert_eq!(model.p1_speed, 0.0);
    assert_eq!(model.p2_speed, 0.0);
    for field in [
        "p1_abs_pos",
        "p2_abs_pos",
        "orbit",
        "diff",
        "aspect_degrees",
        "p1",
        "p2",
        "p1_speed",
        "p2_speed",
    ] {
        let mut null = expected.clone();
        null[field] = serde_json::Value::Null;
        assert!(serde_json::from_value::<Aspect>(null).is_err(), "{field}");
        if !matches!(field, "p1_speed" | "p2_speed") {
            let mut missing = expected.clone();
            missing.as_object_mut().unwrap().remove(field);
            assert!(
                serde_json::from_value::<Aspect>(missing).is_err(),
                "{field}"
            );
        }
    }
    for (field, raw, message) in [
        ("p1_abs_pos", "1__2.5", "expected f64"),
        (
            "p2_speed",
            "Infinity",
            "non-finite model float fields are not supported",
        ),
        (
            "p1",
            "9223372036854775808",
            "model integer outside native i64 capacity",
        ),
        ("aspect_degrees", "1.5", "expected i64"),
        ("aspect_movement", "unknown", "unknown variant"),
    ] {
        let mut malformed = expected.clone();
        malformed[field] = serde_json::json!(raw);
        let error = serde_json::from_value::<Aspect>(malformed).unwrap_err();
        assert!(error.to_string().contains(message), "{field}: {error}");
    }
    let mut wrong_name = expected;
    wrong_name["p1_name"] = serde_json::json!(15);
    assert!(serde_json::from_value::<Aspect>(wrong_name).is_err());
    for document in [
        serde_json::json!({"name":"conjunction"}),
        serde_json::json!({"name":"conjunction", "orb":null}),
    ] {
        assert!(serde_json::from_value::<ActiveAspectConfig>(document).is_err());
    }
}

/// Both actual collection declarations consume the same aspect and active-orb
/// readers. Existing subject fixtures are read only; no chart is calculated.
#[test]
fn aspect_collection_models_admit_nested_numeric_scalars() {
    use kerykeion_core::analysis::aspects::{DualChartAspects, SingleChartAspects};

    let (supplied, expected) = aspect_scalar_documents();
    let single = serde_json::json!({
        "subject":load_json("first_subject.json"), "aspects":[supplied.clone()],
        "active_points":["Sun","Moon"],
        "active_aspects":[{"name":"conjunction", "orb":" 1_2.5 "}]
    });
    let model: SingleChartAspects = serde_json::from_value(single.clone()).unwrap();
    assert_eq!(serde_json::to_value(&model.aspects[0]).unwrap(), expected);
    assert_eq!(model.active_aspects[0].orb, 12.5);
    assert_eq!(model.active_aspects[0].name, "conjunction");
    let dual = serde_json::json!({
        "first_subject":load_json("first_subject.json"),
        "second_subject":load_json("second_subject.json"), "aspects":[supplied],
        "active_points":["Sun","Moon"],
        "active_aspects":[{"name":"conjunction", "orb":" 1_2.5 "}]
    });
    let model: DualChartAspects = serde_json::from_value(dual).unwrap();
    assert_eq!(serde_json::to_value(&model.aspects[0]).unwrap(), expected);
    assert_eq!(model.active_aspects[0].orb, 12.5);
    let mut malformed = single;
    malformed["active_aspects"][0]["orb"] = serde_json::json!("1__2.5");
    let error = serde_json::from_value::<SingleChartAspects>(malformed).unwrap_err();
    assert!(error.to_string().contains("expected f64"), "{error}");
}

/// Feed canonical collection readers without running either aspect engine.
fn aspect_name_collection_documents(
    active: serde_json::Value,
) -> (serde_json::Value, serde_json::Value) {
    (
        serde_json::json!({"subject":load_json("first_subject.json"), "aspects":[],
            "active_points":[], "active_aspects":active.clone()}),
        serde_json::json!({"first_subject":load_json("first_subject.json"),
            "second_subject":load_json("second_subject.json"), "aspects":[],
            "active_points":[], "active_aspects":active}),
    )
}

/// Deserialize the actual default single-chart model in its own test frame,
/// returning only the active entries. The non-inlined boundary avoids keeping
/// full Subject temporaries in the caller; original Serde errors pass unchanged.
#[inline(never)]
fn canonical_single_active_aspects(
    document: serde_json::Value,
) -> serde_json::Result<Vec<kerykeion_core::analysis::aspects::ActiveAspectConfig>> {
    let model: kerykeion_core::analysis::aspects::SingleChartAspects =
        serde_json::from_value(document)?;
    Ok(model.active_aspects)
}

/// Deserialize the actual default dual-chart model in a separate test frame.
/// Both original Subject fields are read; only their existing aspect entries
/// escape this frame, with no stack-size override or change to error behavior.
#[inline(never)]
fn canonical_dual_active_aspects(
    document: serde_json::Value,
) -> serde_json::Result<Vec<kerykeion_core::analysis::aspects::ActiveAspectConfig>> {
    let model: kerykeion_core::analysis::aspects::DualChartAspects =
        serde_json::from_value(document)?;
    Ok(model.active_aspects)
}

/// TypedDict name admission precedes orb admission and later malformed entries.
#[test]
fn canonical_aspect_collections_check_name_before_orb() {
    for (active, message) in [
        (
            serde_json::json!([{"name":"owned_unknown", "orb":1.0}]),
            "AspectName",
        ),
        (
            serde_json::json!([{"orb":"bad", "name":"owned_unknown"}]),
            "AspectName",
        ),
        (serde_json::json!([{"name":"owned_unknown"}]), "AspectName"),
        (serde_json::json!([{"orb":"bad"}]), "name"),
        (serde_json::json!([{"name":null, "orb":"bad"}]), "string"),
        (
            serde_json::json!([{"name":"owned_unknown", "orb":1.0}, null]),
            "AspectName",
        ),
    ] {
        let (single, dual) = aspect_name_collection_documents(active);
        for error in [
            canonical_single_active_aspects(single).unwrap_err(),
            canonical_dual_active_aspects(dual).unwrap_err(),
        ] {
            assert!(error.to_string().contains(message), "{error}");
            assert!(!error.to_string().contains("expected f64"), "{error}");
        }
    }
}

/// The existing catalog and numeric orb reader stay shared by both collections.
#[test]
fn canonical_aspect_collections_keep_catalog_and_orb_admission() {
    use kerykeion_core::analysis::aspects::CHART_ASPECT_SETTINGS;
    let names: Vec<&str> = CHART_ASPECT_SETTINGS
        .iter()
        .map(|value| value.name)
        .chain(["parallel", "contra-parallel"])
        .collect();
    let active: Vec<_> = names
        .iter()
        .map(|name| {
            serde_json::json!({
                "name":name, "orb":" 1_2.5 ", "owned_extra":"ignored"
            })
        })
        .collect();
    let (single, dual) = aspect_name_collection_documents(serde_json::Value::Array(active));
    let single = canonical_single_active_aspects(single).unwrap();
    let dual = canonical_dual_active_aspects(dual).unwrap();
    for rows in [single, dual] {
        assert_eq!(rows.len(), names.len());
        for (row, name) in rows.iter().zip(&names) {
            assert_eq!(row.name, *name);
            assert_eq!(row.orb, 12.5);
        }
    }
    let (single, dual) = aspect_name_collection_documents(serde_json::json!([
        {"name":"conjunction", "orb":"bad"}
    ]));
    for error in [
        canonical_single_active_aspects(single).unwrap_err(),
        canonical_dual_active_aspects(dual).unwrap_err(),
    ] {
        assert!(error.to_string().contains("expected f64"), "{error}");
    }
    for missing in [false, true] {
        let (mut single, mut dual) = aspect_name_collection_documents(serde_json::Value::Null);
        if missing {
            single.as_object_mut().unwrap().remove("active_aspects");
            dual.as_object_mut().unwrap().remove("active_aspects");
        }
        assert!(canonical_single_active_aspects(single).is_err());
        assert!(canonical_dual_active_aspects(dual).is_err());
    }
}

/// Raw configuration still reaches the existing factory warning/ignore policy.
#[test]
fn raw_aspect_config_keeps_unknown_factory_name_behavior() {
    use kerykeion_core::analysis::aspects::{
        ActiveAspectConfig, CHART_ASPECT_SETTINGS, computed_active_aspects, update_aspect_settings,
    };
    let unknown: ActiveAspectConfig = serde_json::from_value(serde_json::json!({
        "name":"owned_unknown", "orb":"5.0"
    }))
    .unwrap();
    let known: ActiveAspectConfig = serde_json::from_value(serde_json::json!({
        "name":"conjunction", "orb":"6.0"
    }))
    .unwrap();
    let active = [unknown.clone(), known.clone()];
    let settings = update_aspect_settings(&CHART_ASPECT_SETTINGS, &active);
    assert_eq!(settings.len(), 1);
    assert_eq!(settings[0].name, "conjunction");
    assert_eq!(settings[0].orb, 6.0);
    assert_eq!(computed_active_aspects(&active), vec![known]);
    assert_eq!(unknown.name, "owned_unknown");
    assert_eq!(unknown.orb, 5.0);
}
