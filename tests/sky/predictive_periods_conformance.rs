//! Profections, firdaria and zodiacal releasing vs pinned Python.
//!
//! The reference payloads in `validation/references/reference-predictive-periods/` were produced by
//! `tools/reference/dump_predictive_periods_reference.py` (Kerykeion 6.0.3, libephemeris 3.2.1).
//! Each subject payload is deserialized into the Rust [`Subject`](kerykeion_core::foundation::models::Subject)
//! model and the predictive-period factories re-run on the same positions: this checks
//! pure-logic agreement.
//! All comparisons are exact (no tolerance): every output field is copied or
//! derived from the input signs/houses by table lookup, calendar arithmetic
//! or datetime arithmetic.
//!
//! BCE subjects cannot be cast by the reference ephemeris (LEB range starts
//! in 1549), so BCE timelines are covered by Rust unit tests plus an
//! ephemeral bit-exact check of the civil JD/revjul arithmetic (see the
//! dump script header); the cases here run over CE subjects only.

use std::path::PathBuf;

use kerykeion_core::foundation::models::Subject;
use kerykeion_core::techniques::firdaria::FirdariaFactory;
use kerykeion_core::techniques::profections::ProfectionsFactory;
use kerykeion_core::techniques::zodiacal_releasing::ZodiacalReleasingFactory;

fn reference_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("validation/references/reference-predictive-periods")
}

fn load_subject(name: &str) -> Subject {
    let raw = std::fs::read_to_string(reference_dir().join(format!("subject_{name}.json")))
        .unwrap_or_else(|_| {
            panic!("missing subject_{name}.json; regenerate with tools/reference/dump_predictive_periods_reference.py")
        });
    serde_json::from_str(&raw).expect("reference subject deserializes into Subject")
}

fn reference_json(name: &str) -> serde_json::Value {
    let raw = std::fs::read_to_string(reference_dir().join(name)).unwrap_or_else(|_| {
        panic!(
            "missing {name}; regenerate with tools/reference/dump_predictive_periods_reference.py"
        )
    });
    serde_json::from_str(&raw).expect("reference payload is valid JSON")
}

fn reference_cases() -> Vec<serde_json::Value> {
    let raw = std::fs::read_to_string(reference_dir().join("cases.json")).expect(
        "missing cases.json; regenerate with tools/reference/dump_predictive_periods_reference.py",
    );
    serde_json::from_str(&raw).expect("cases.json is valid JSON")
}

/// Re-run one dumped case and compare the full payload (or the error text).
///
/// Returns the number of tolerated 1-ulp float pairs (see
/// [`assert_value_eq`]).
fn check_case(case: &serde_json::Value) -> u32 {
    let payload = case["payload"].as_str().unwrap();
    let factory = case["factory"].as_str().unwrap();
    let params = &case["params"];
    let subject = load_subject(params["subject"].as_str().unwrap());
    let expected = reference_json(payload);

    let target = params.get("target_date").and_then(|value| value.as_str());
    let actual: Result<serde_json::Value, String> = match factory {
        "profections" => ProfectionsFactory::from_subject(
            &subject,
            target,
            params["years_before"].as_i64().unwrap(),
            params["years_after"].as_i64().unwrap(),
        )
        .map(|result| serde_json::to_value(&result).unwrap())
        .map_err(|err| err.to_string()),
        "firdaria" => FirdariaFactory::from_subject(
            &subject,
            target,
            params["life_cap_years"].as_i64().unwrap(),
        )
        .map(|result| serde_json::to_value(&result).unwrap())
        .map_err(|err| err.to_string()),
        "zodiacal_releasing" => ZodiacalReleasingFactory::from_subject(
            &subject,
            params["lot"].as_str().unwrap(),
            params["levels"].as_i64().unwrap(),
            target,
            params["life_cap_years"].as_i64().unwrap(),
        )
        .map(|result| serde_json::to_value(&result).unwrap())
        .map_err(|err| err.to_string()),
        other => panic!("unknown factory {other}"),
    };

    if case["error"].as_bool().unwrap() {
        let message = actual.expect_err("reference error case must also fail in Rust");
        let expected_message = expected["error"].as_str().unwrap();
        // `InvalidDateTime` carries a display prefix; the inner text must
        // match the source message exactly.
        assert!(
            message == expected_message
                || message == format!("Invalid birth date/time component: {expected_message}"),
            "error mismatch for {payload}: {message:?} vs {expected_message:?}",
        );
        0
    } else {
        assert_value_eq(&actual.unwrap(), &expected, payload)
    }
}

/// Strict structural comparison with a documented 1-ulp float allowance.
///
/// Everything (object keys, array lengths, strings, integers, booleans,
/// nulls) must match exactly. Floats must be bit-equal, except for a
/// narrowly scoped harness artifact: `serde_json`'s float parser is not
/// correctly rounded for a few long decimal literals in the ZR payloads
/// (e.g. `0.10416666666666667`, `0.20833333333333334`,
/// `0.011574074074074073` — the file texts verified by grep), parsing them
/// 1 ulp above the double Python's parser (and the Rust computation, e.g.
/// `15.0 / 144.0`) produces. This was verified bit-for-bit: every
/// tolerated pair's Rust double re-serializes (Ryu shortest) to text found
/// verbatim in the reference file, i.e. the implementation double *is*
/// Python's double and only the Rust-side JSON parse deviates. Such pairs
/// are tolerated and counted; the caller pins the per-payload totals so a
/// real divergence still fails.
///
/// Returns the number of tolerated 1-ulp pairs.
fn assert_value_eq(actual: &serde_json::Value, expected: &serde_json::Value, path: &str) -> u32 {
    match (actual, expected) {
        (serde_json::Value::Object(actual_map), serde_json::Value::Object(expected_map)) => {
            assert_eq!(
                actual_map.len(),
                expected_map.len(),
                "object size mismatch at {path}"
            );
            let mut tolerated = 0;
            for (key, actual_entry) in actual_map {
                let expected_entry = expected_map
                    .get(key)
                    .unwrap_or_else(|| panic!("unexpected key {path}.{key}"));
                tolerated +=
                    assert_value_eq(actual_entry, expected_entry, &format!("{path}.{key}"));
            }
            tolerated
        }
        (serde_json::Value::Array(actual_items), serde_json::Value::Array(expected_items)) => {
            assert_eq!(
                actual_items.len(),
                expected_items.len(),
                "array length mismatch at {path}"
            );
            actual_items
                .iter()
                .zip(expected_items.iter())
                .enumerate()
                .map(|(index, (actual_item, expected_item))| {
                    assert_value_eq(actual_item, expected_item, &format!("{path}[{index}]"))
                })
                .sum()
        }
        (serde_json::Value::Number(actual_num), serde_json::Value::Number(expected_num)) => {
            match (actual_num.as_f64(), expected_num.as_f64()) {
                (Some(actual_f), Some(expected_f)) if actual_f != expected_f => {
                    let gap = actual_f.to_bits().abs_diff(expected_f.to_bits());
                    assert_eq!(
                        gap, 1,
                        "float mismatch beyond 1 ulp at {path}: {actual_f:?} vs {expected_f:?}"
                    );
                    1
                }
                (Some(_), Some(_)) => 0,
                _ => {
                    assert_eq!(actual, expected, "number mismatch at {path}");
                    0
                }
            }
        }
        _ => {
            assert_eq!(actual, expected, "value mismatch at {path}");
            0
        }
    }
}

#[test]
fn profections_shared_stages_match_existing_full_references() {
    let cases: Vec<_> = reference_cases()
        .into_iter()
        .filter(|case| case["factory"] == "profections")
        .collect();
    assert_eq!(cases.len(), 8);
    for case in cases {
        assert_eq!(check_case(&case), 0, "exact profection payload");
    }
}

#[test]
fn zodiacal_shared_stages_match_existing_full_references() {
    let cases: Vec<_> = reference_cases()
        .into_iter()
        .filter(|case| case["factory"] == "zodiacal_releasing")
        .collect();
    assert!(!cases.is_empty());
    for case in cases {
        assert_eq!(check_case(&case), 0, "exact zodiacal-releasing payload");
    }
}

#[test]
fn all_dumped_cases_match_pinned_python_exactly() {
    let cases = reference_cases();
    assert!(!cases.is_empty(), "cases.json must list reference cases");
    // The dump script asserts its own coverage; the test pins the count so
    // a silently shrunk manifest cannot pass.
    assert_eq!(cases.len(), 20, "unexpected case count in cases.json");
    let ulp_allowances: std::collections::HashMap<&str, u32> = cases
        .iter()
        .map(|case| {
            let payload = case["payload"].as_str().unwrap();
            (payload, check_case(case))
        })
        .collect();
    // No 1-ulp allowance remains anywhere: the seventeen/nineteen
    // allowances previously pinned for `zr_day_fortune_l4.json` /
    // `zr_night_spirit_l3.json` were the `serde_json` fast float-parser
    // artifact (see `assert_value_eq`), eliminated by the crate-wide
    // `float_roundtrip` feature. Every float is now bit-exact.
    for (payload, tolerated) in &ulp_allowances {
        let expected = match *payload {
            "zr_day_fortune_l4.json" => 0,
            "zr_night_spirit_l3.json" => 0,
            _ => 0,
        };
        assert_eq!(
            *tolerated, expected,
            "unexpected 1-ulp allowance count for {payload}"
        );
    }
}

#[test]
fn profection_ages_follow_the_civil_anniversary() {
    let payload = reference_json("profections_day_default.json");
    assert_eq!(payload["current"]["age"], 35);
    assert_eq!(
        reference_json("profections_day_on_anniversary.json")["current"]["age"],
        36
    );
    assert_eq!(
        reference_json("profections_feb29_common_before.json")["current"]["age"],
        24
    );
    assert_eq!(
        reference_json("profections_feb29_common_rolled.json")["current"]["age"],
        25
    );
}

#[test]
fn firdaria_sequences_follow_sect() {
    assert_eq!(
        reference_json("firdaria_day.json")["periods"][0]["lord"],
        "Sun"
    );
    assert_eq!(
        reference_json("firdaria_night.json")["periods"][0]["lord"],
        "Moon"
    );
    // A far-past target selects no current period.
    assert!(reference_json("firdaria_day_far_past.json")["current"].is_null());
}

#[test]
fn zodiacal_releasing_paths_have_full_depth() {
    assert_eq!(
        reference_json("zr_day_fortune_l2.json")["current_path"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        reference_json("zr_day_fortune_l4.json")["current_path"]
            .as_array()
            .unwrap()
            .len(),
        4
    );
    assert!(
        reference_json("zr_day_fortune_l1_no_target.json")["current_path"]
            .as_array()
            .unwrap()
            .is_empty()
    );
}

/// Owned stored-result metadata exercises model admission and report consumption,
/// independently of astronomical positions, factory parameters or calculations.
mod stored_zodiacal_result_admission {
    use kerykeion_core::reports::report::{ReportGenerator, ReportModel};
    use kerykeion_core::techniques::zodiacal_releasing::{ZodiacalPeriod, ZodiacalReleasing};
    use serde_json::{Value, json};

    /// A complete owned period, with deliberate unrestricted numeric-looking
    /// string fields and a non-classical ruler permitted by this declaration.
    fn period() -> Value {
        json!({
            "sign": "Ari", "ruler": "Uranus", "level": 2,
            "start": "00012", "end": "00013", "years": 10.25,
            "is_angular": true, "is_loosing_the_bond": false,
            "subperiods": []
        })
    }

    /// Retain a child plus both result rings, without calculating a timeline.
    fn document() -> Value {
        let mut parent = period();
        parent["subperiods"] = json!([period()]);
        json!({
            "lot": "00031", "lot_sign": "Ari", "lot_degree": 12.5,
            "periods": [parent], "current_path": [period()]
        })
    }

    /// The actual public generator consumes the stored model directly; the CLI's
    /// earlier overlapping union arms are unrelated to this result boundary.
    fn report(model: &ZodiacalReleasing) -> String {
        ReportGenerator::with_defaults(ReportModel::ZodiacalReleasing(model))
            .generate_report(None, None)
            .unwrap()
    }

    #[test]
    fn stored_zodiacal_period_and_result_admit_shared_scalar_grammar() {
        let original = period();
        let expected: ZodiacalPeriod = serde_json::from_value(original.clone()).unwrap();
        for (pointer, raw) in [
            ("/level", json!("2")),
            ("/level", json!("2.0")),
            ("/level", json!(2.0)),
            ("/years", json!("\t1_0.25\n")),
            ("/years", json!("10.25e0")),
            ("/is_angular", json!("TrUe")),
            ("/is_angular", json!(1)),
            ("/is_loosing_the_bond", json!("off")),
            ("/is_loosing_the_bond", json!(0)),
        ] {
            let mut supplied = original.clone();
            *supplied.pointer_mut(pointer).unwrap() = raw.clone();
            let actual: ZodiacalPeriod = serde_json::from_value(supplied).unwrap();
            assert_eq!(actual, expected, "{pointer}={raw}");
        }
        let original = document();
        let expected: ZodiacalReleasing = serde_json::from_value(original.clone()).unwrap();
        for (pointer, raw) in [
            ("/lot_degree", json!("\t1_2.5\n")),
            ("/periods/0/level", json!("2")),
            ("/periods/0/years", json!("1_0.25")),
            ("/periods/0/is_angular", json!(1)),
            ("/periods/0/subperiods/0/level", json!("2.0")),
            ("/periods/0/subperiods/0/years", json!("10.25")),
            ("/periods/0/subperiods/0/is_loosing_the_bond", json!("off")),
            ("/current_path/0/level", json!(2.0)),
            ("/current_path/0/years", json!("10.25e0")),
            ("/current_path/0/is_angular", json!("TrUe")),
            ("/current_path/0/is_loosing_the_bond", json!(0)),
        ] {
            let mut supplied = original.clone();
            *supplied.pointer_mut(pointer).unwrap() = raw.clone();
            let actual: ZodiacalReleasing = serde_json::from_value(supplied).unwrap();
            assert_eq!(actual, expected, "{pointer}={raw}");
        }
        assert_eq!(expected.lot, "00031");
        assert_eq!(expected.periods[0].ruler.as_deref(), Some("Uranus"));
        assert_eq!(expected.periods[0].start, "00012");
    }

    #[test]
    fn stored_zodiacal_levels_retain_signed_i64_without_factory_clamping() {
        for value in [-1_i64, 300, i64::MIN, i64::MAX] {
            for raw in [json!(value), json!(value.to_string())] {
                let mut direct = period();
                direct["level"] = raw.clone();
                let decoded: ZodiacalPeriod = serde_json::from_value(direct).unwrap();
                assert_eq!(json!(decoded.level), json!(value));
                assert_eq!(
                    serde_json::to_value(decoded).unwrap()["level"],
                    json!(value)
                );
                let mut supplied = document();
                for pointer in [
                    "/periods/0/level",
                    "/periods/0/subperiods/0/level",
                    "/current_path/0/level",
                ] {
                    *supplied.pointer_mut(pointer).unwrap() = raw.clone();
                }
                let decoded: ZodiacalReleasing = serde_json::from_value(supplied).unwrap();
                assert_eq!(json!(decoded.periods[0].level), json!(value));
                assert_eq!(json!(decoded.periods[0].subperiods[0].level), json!(value));
                assert_eq!(json!(decoded.current_path[0].level), json!(value));
            }
        }
    }

    #[test]
    fn stored_zodiacal_defaults_null_errors_and_sign_literals_remain_declared() {
        let minimal = json!({"sign":"Ari", "level":1, "start":"00012", "end":"00013", "years":1});
        let decoded: ZodiacalPeriod = serde_json::from_value(minimal.clone()).unwrap();
        assert_eq!(decoded.ruler, None);
        assert!(!decoded.is_angular);
        assert!(!decoded.is_loosing_the_bond);
        assert!(decoded.subperiods.is_empty());
        let minimal_result = json!({"lot":"00031", "lot_sign":"Ari", "lot_degree":12.5});
        let decoded: ZodiacalReleasing = serde_json::from_value(minimal_result.clone()).unwrap();
        assert!(decoded.periods.is_empty());
        assert!(decoded.current_path.is_empty());
        for (field, raw) in [
            ("level", Value::Null),
            ("level", json!("2.5")),
            ("level", json!("2e0")),
            ("level", json!(u64::MAX)),
            ("years", Value::Null),
            ("years", json!("not-years")),
            ("is_angular", Value::Null),
            ("is_angular", json!("maybe")),
            ("is_loosing_the_bond", json!(2)),
            ("subperiods", Value::Null),
            ("sign", json!("ARI")),
        ] {
            let mut supplied = minimal.clone();
            supplied[field] = raw.clone();
            assert!(
                serde_json::from_value::<ZodiacalPeriod>(supplied).is_err(),
                "{field}={raw}"
            );
        }
        for field in ["level", "years", "sign", "start", "end"] {
            let mut supplied = minimal.clone();
            supplied.as_object_mut().unwrap().remove(field);
            assert!(
                serde_json::from_value::<ZodiacalPeriod>(supplied).is_err(),
                "missing {field}"
            );
        }
        for (field, raw) in [
            ("lot", Value::Null),
            ("lot_sign", json!("ARI")),
            ("lot_degree", Value::Null),
            ("lot_degree", json!("not-degree")),
            ("periods", Value::Null),
            ("current_path", Value::Null),
        ] {
            let mut supplied = minimal_result.clone();
            supplied[field] = raw.clone();
            assert!(
                serde_json::from_value::<ZodiacalReleasing>(supplied).is_err(),
                "{field}={raw}"
            );
        }
        let mut nullable = minimal;
        nullable["ruler"] = Value::Null;
        let decoded: ZodiacalPeriod = serde_json::from_value(nullable).unwrap();
        assert_eq!(decoded.ruler, None);
    }

    #[test]
    fn public_zodiacal_report_consumes_admitted_stored_result_without_recalculation() {
        let original = document();
        let baseline: ZodiacalReleasing = serde_json::from_value(original.clone()).unwrap();
        let expected = report(&baseline);
        for text in ["Zodiacal Releasing", "00031", "Uranus", "00012", "L2"] {
            assert!(expected.contains(text), "lost stored field {text}");
        }
        for (pointer, raw) in [
            ("/lot_degree", json!("1_2.5")),
            ("/periods/0/level", json!("2.0")),
            ("/periods/0/years", json!("1_0.25")),
            ("/periods/0/is_angular", json!("TrUe")),
            ("/current_path/0/level", json!(2.0)),
            ("/current_path/0/is_loosing_the_bond", json!("off")),
        ] {
            let mut supplied = original.clone();
            *supplied.pointer_mut(pointer).unwrap() = raw;
            let decoded: ZodiacalReleasing = serde_json::from_value(supplied).unwrap();
            assert_eq!(decoded, baseline, "{pointer}");
            assert_eq!(report(&decoded), expected, "{pointer}");
        }
        for level in [-1_i64, 300] {
            let mut supplied = original.clone();
            supplied["periods"][0]["level"] = json!(level);
            supplied["current_path"][0]["level"] = json!(level);
            let decoded: ZodiacalReleasing = serde_json::from_value(supplied.clone()).unwrap();
            let expected = report(&decoded);
            assert!(expected.contains(&format!("L{level}")));
            supplied["periods"][0]["level"] = json!(level.to_string());
            supplied["current_path"][0]["level"] = json!(level.to_string());
            let decoded: ZodiacalReleasing = serde_json::from_value(supplied).unwrap();
            assert_eq!(report(&decoded), expected);
        }
    }
}

/// Direct stored technique leaves and their result containers share the same
/// scalar schema even when no CLI-wide NumericFields wrapper is involved.
mod stored_technique_scalar_admission {
    use kerykeion_core::analysis::horary::{HoraryIndicators, HorarySignificator};
    use kerykeion_core::reports::report::{ReportGenerator, ReportModel};
    use kerykeion_core::techniques::firdaria::{Firdaria, FirdariaPeriod};
    use kerykeion_core::techniques::profections::{ProfectionYear, Profections};
    use serde::de::DeserializeOwned;
    use serde_json::{Value, json};

    /// Read owned JSON through the public declaration's actual Deserialize.
    fn decode<T: DeserializeOwned>(input: &Value) -> T {
        serde_json::from_value(input.clone()).unwrap()
    }

    /// Consume a stored model through the public native report generator.
    fn report(model: ReportModel<'_>) -> String {
        ReportGenerator::with_defaults(model)
            .generate_report(None, None)
            .unwrap()
    }

    #[test]
    fn direct_stored_profections_admit_numeric_fields_and_retain_report_identity() {
        let mut original: Value = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/validation/references/reference-report/profections.input.json"
        )))
        .unwrap();
        original["current"]["year_start"] = json!("00035");
        let expected: Profections = decode(&original);
        let text = report(ReportModel::Profections(&expected));
        assert!(text.contains("Annual Profections"));
        assert!(text.contains("00035"));
        for (field, raw) in [
            ("age", json!("3_5.0")),
            ("age", json!(35.0)),
            ("house", json!("12")),
            ("house", json!(12.0)),
        ] {
            let mut supplied = original["current"].clone();
            supplied[field] = raw;
            let year: ProfectionYear = decode(&supplied);
            assert_eq!(year, expected.current, "{field}");
        }
        for (pointer, raw) in [
            ("/current/age", json!("35")),
            ("/current/house", json!("1_2.0")),
            ("/years/0/age", json!("32")),
            ("/years/0/house", json!(9.0)),
        ] {
            let mut supplied = original.clone();
            *supplied.pointer_mut(pointer).unwrap() = raw;
            let actual: Profections = decode(&supplied);
            assert_eq!(actual, expected, "{pointer}");
            assert_eq!(report(ReportModel::Profections(&actual)), text, "{pointer}");
        }
    }

    #[test]
    fn direct_stored_firdaria_admit_numeric_fields_and_retain_report_identity() {
        let mut original: Value = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/validation/references/reference-report/firdaria.input.json"
        )))
        .unwrap();
        original["current"]["lord"] = json!("00031");
        let expected: Firdaria = decode(&original);
        let text = report(ReportModel::Firdaria(&expected));
        assert!(text.contains("Firdaria"));
        assert!(text.contains("00031"));
        for (field, raw) in [
            ("years", json!("9")),
            ("age_start", json!("3_1.0")),
            ("age_end", json!(40.0)),
        ] {
            let mut supplied = original["current"].clone();
            supplied[field] = raw;
            let period: FirdariaPeriod = decode(&supplied);
            assert_eq!(&period, expected.current.as_ref().unwrap(), "{field}");
        }
        for (pointer, raw) in [
            ("/is_diurnal", json!("TrUe")),
            ("/is_diurnal", json!(1)),
            ("/current/years", json!("9")),
            ("/current/age_start", json!(31.0)),
            ("/current/age_end", json!("40")),
            ("/periods/0/years", json!("10")),
            ("/periods/0/age_start", json!("0")),
            ("/periods/0/age_end", json!("1_0.0")),
        ] {
            let mut supplied = original.clone();
            *supplied.pointer_mut(pointer).unwrap() = raw;
            let actual: Firdaria = decode(&supplied);
            assert_eq!(actual, expected, "{pointer}");
            assert_eq!(report(ReportModel::Firdaria(&actual)), text, "{pointer}");
        }
    }

    #[test]
    fn direct_stored_horary_admit_numeric_fields_and_retain_report_identity() {
        let mut original: Value = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/validation/references/reference-report/horary.input.json"
        )))
        .unwrap();
        original["querent"]["essential_dignity"] = json!("00023");
        let expected: HoraryIndicators = decode(&original);
        let text = report(ReportModel::Horary(&expected));
        assert!(text.contains("Horary Indicators"));
        assert!(text.contains("00023"));
        for (field, raw) in [
            ("house", json!("1")),
            ("house", json!(true)),
            ("ruler_house_number", json!("11.0")),
            ("ruler_retrograde", json!("off")),
        ] {
            let mut supplied = original["querent"].clone();
            supplied[field] = raw;
            let significator: HorarySignificator = decode(&supplied);
            assert_eq!(significator, expected.querent, "{field}");
        }
        for (pointer, raw) in [
            ("/ascendant_degree", json!("\t2_3.623748696555452\n")),
            ("/querent/house", json!("1.0")),
            ("/querent/ruler_house_number", json!(11.0)),
            ("/querent/ruler_retrograde", json!(0)),
            ("/quesited/house", json!(7.0)),
            ("/quesited/ruler_house_number", json!("5")),
            ("/quesited/ruler_retrograde", json!("TrUe")),
            ("/quesited/ruler_retrograde", json!(1)),
        ] {
            let mut supplied = original.clone();
            *supplied.pointer_mut(pointer).unwrap() = raw;
            let actual: HoraryIndicators = decode(&supplied);
            assert_eq!(actual, expected, "{pointer}");
            assert_eq!(report(ReportModel::Horary(&actual)), text, "{pointer}");
        }
    }

    #[test]
    fn direct_stored_technique_defaults_null_and_literal_errors_remain_owned() {
        let year = json!({"age":35,"house":12,"sign":"Can","lord":"Moon","year_start":"00035","year_end":"00036"});
        let profections: Profections = decode(&json!({"current":year}));
        assert!(profections.years.is_empty());
        for (field, raw) in [
            ("age", json!("35.5")),
            ("age", Value::Null),
            ("house", json!("12e0")),
            ("house", json!(u64::MAX)),
            ("lord", json!("Uranus")),
            ("lord", Value::Null),
            ("sign", json!("CAN")),
        ] {
            let mut supplied = year.clone();
            supplied[field] = raw;
            assert!(
                serde_json::from_value::<ProfectionYear>(supplied.clone()).is_err(),
                "{field}"
            );
            assert!(serde_json::from_value::<Profections>(json!({"current":supplied})).is_err());
        }
        let minimal: Firdaria = decode(&json!({"is_diurnal":true}));
        assert!(minimal.periods.is_empty());
        assert_eq!(minimal.current, None);
        assert_eq!(minimal.current_sub, None);
        let nulls: Firdaria = decode(&json!({"is_diurnal":true,"current":null,"current_sub":null}));
        assert_eq!(nulls, minimal);
        for raw in [Value::Null, json!("maybe"), json!(2)] {
            assert!(serde_json::from_value::<Firdaria>(json!({"is_diurnal":raw})).is_err());
        }
        let period = json!({"lord":"00031","years":9,"age_start":31,"age_end":40,"start":"00031","end":"00040"});
        let decoded: FirdariaPeriod = decode(&period);
        assert!(decoded.sub_periods.is_empty());
        assert_eq!(decoded.lord, "00031");
        for field in ["years", "age_start", "age_end"] {
            for invalid in [Value::Null, json!("1.5"), json!("bad")] {
                let mut supplied = period.clone();
                supplied[field] = invalid;
                assert!(serde_json::from_value::<FirdariaPeriod>(supplied.clone()).is_err());
                assert!(
                    serde_json::from_value::<Firdaria>(
                        json!({"is_diurnal":true,"periods":[supplied]})
                    )
                    .is_err()
                );
            }
        }
        let horary: HoraryIndicators =
            decode(&json!({"querent":{"house":1},"quesited":{"house":7}}));
        assert_eq!(horary.ascendant_degree, None);
        assert!(horary.considerations.is_empty());
        assert!(horary.mutual_receptions.is_empty());
        assert_eq!(horary.querent.ruler, None);
        assert_eq!(horary.querent.ruler_house_number, None);
        assert_eq!(horary.querent.ruler_retrograde, None);
        let nulls: HoraryIndicators = decode(
            &json!({"querent":{"house":1,"ruler":null,"ruler_house_number":null,"ruler_retrograde":null},"quesited":{"house":7},"ascendant_degree":null}),
        );
        assert_eq!(nulls, horary);
        for (field, raw) in [
            ("house", json!("1.5")),
            ("ruler", json!("Uranus")),
            ("ruler_house_number", json!("bad")),
            ("ruler_retrograde", json!("maybe")),
        ] {
            let mut supplied = json!({"house":1});
            supplied[field] = raw;
            assert!(serde_json::from_value::<HorarySignificator>(supplied.clone()).is_err());
            assert!(
                serde_json::from_value::<HoraryIndicators>(
                    json!({"querent":supplied,"quesited":{"house":7}})
                )
                .is_err()
            );
        }
        assert!(serde_json::from_value::<ProfectionYear>(json!({"house":12,"sign":"Can","lord":"Moon","year_start":"00035","year_end":"00036"})).is_err());
        assert!(serde_json::from_value::<Firdaria>(json!({})).is_err());
        assert!(
            serde_json::from_value::<HoraryIndicators>(
                json!({"querent":{},"quesited":{"house":7}})
            )
            .is_err()
        );
    }
}

/// Stored sub-lords share the exact classical-planet vocabulary. Major-period
/// rulers and date labels remain strings; these controls never build a timeline.
mod stored_firdaria_subperiod_admission {
    use kerykeion_core::reports::report::{ReportGenerator, ReportModel};
    use kerykeion_core::techniques::firdaria::{Firdaria, FirdariaPeriod, FirdariaSubPeriod};
    use serde_json::{Value, json};

    fn sub_period() -> Value {
        json!({"lord":"Moon","start":"00012","end":"00013"})
    }

    fn period() -> Value {
        json!({"lord":"North_Node","years":3,"age_start":12,"age_end":15,"start":"00012","end":"00015","sub_periods":[sub_period()]})
    }

    fn document() -> Value {
        json!({"is_diurnal":true,"periods":[period()],"current":period(),"current_sub":sub_period()})
    }

    #[test]
    fn classical_sub_lords_are_admitted_at_each_stored_path() {
        for lord in kerykeion_core::analysis::dignities::DIGNITY_PLANETS {
            let mut leaf = sub_period();
            leaf["lord"] = json!(lord);
            let decoded: FirdariaSubPeriod = serde_json::from_value(leaf.clone()).unwrap();
            assert_eq!(decoded.lord, lord);
            assert_eq!(serde_json::to_value(&decoded).unwrap(), leaf);
            for pointer in [
                "/current_sub/lord",
                "/current/sub_periods/0/lord",
                "/periods/0/sub_periods/0/lord",
            ] {
                let mut supplied = document();
                *supplied.pointer_mut(pointer).unwrap() = json!(lord);
                let decoded: Firdaria = serde_json::from_value(supplied.clone()).unwrap();
                assert_eq!(
                    serde_json::to_value(&decoded).unwrap(),
                    supplied,
                    "{pointer}"
                );
            }
        }
        for lord in ["North_Node", "South_Node", "Uranus", "00031", " Moon "] {
            let mut supplied = period();
            supplied["lord"] = json!(lord);
            let decoded: FirdariaPeriod = serde_json::from_value(supplied.clone()).unwrap();
            assert_eq!(decoded.lord, lord);
            assert_eq!(serde_json::to_value(&decoded).unwrap(), supplied);
        }
    }

    #[test]
    fn invalid_sub_lords_fail_without_changing_required_strings_or_defaults() {
        for invalid in [
            json!("Uranus"),
            json!("North_Node"),
            json!("moon"),
            json!(" Moon"),
            json!("Moon "),
            json!(""),
            Value::Null,
            json!(31),
        ] {
            let mut leaf = sub_period();
            leaf["lord"] = invalid.clone();
            assert!(serde_json::from_value::<FirdariaSubPeriod>(leaf).is_err());
            for pointer in [
                "/current_sub/lord",
                "/current/sub_periods/0/lord",
                "/periods/0/sub_periods/0/lord",
            ] {
                let mut supplied = document();
                *supplied.pointer_mut(pointer).unwrap() = invalid.clone();
                assert!(
                    serde_json::from_value::<Firdaria>(supplied).is_err(),
                    "{pointer}"
                );
            }
        }
        for field in ["lord", "start", "end"] {
            let mut missing = sub_period();
            missing.as_object_mut().unwrap().remove(field);
            assert!(
                serde_json::from_value::<FirdariaSubPeriod>(missing).is_err(),
                "{field}"
            );
            for invalid in [Value::Null, json!(31)] {
                let mut supplied = sub_period();
                supplied[field] = invalid;
                assert!(
                    serde_json::from_value::<FirdariaSubPeriod>(supplied).is_err(),
                    "{field}"
                );
            }
        }
        let minimal: Firdaria = serde_json::from_value(json!({"is_diurnal":true})).unwrap();
        assert!(minimal.periods.is_empty());
        assert_eq!(minimal.current, None);
        assert_eq!(minimal.current_sub, None);
        let nulls: Firdaria =
            serde_json::from_value(json!({"is_diurnal":true,"current":null,"current_sub":null}))
                .unwrap();
        assert_eq!(nulls, minimal);
        let mut supplied = period();
        supplied.as_object_mut().unwrap().remove("sub_periods");
        let empty: FirdariaPeriod = serde_json::from_value(supplied.clone()).unwrap();
        assert!(empty.sub_periods.is_empty());
        supplied["sub_periods"] = Value::Null;
        assert!(serde_json::from_value::<FirdariaPeriod>(supplied).is_err());
    }

    #[test]
    fn public_report_consumes_stored_sub_lords_and_unparsed_date_labels() {
        let supplied = document();
        let model: Firdaria = serde_json::from_value(supplied.clone()).unwrap();
        let report = ReportGenerator::with_defaults(ReportModel::Firdaria(&model))
            .generate_report(None, None)
            .unwrap();
        for text in [
            "Firdaria Summary",
            "Current Sub-Lord",
            "Moon",
            "00012",
            "00013",
        ] {
            assert!(report.contains(text), "missing stored report field {text}");
        }
        assert_eq!(serde_json::to_value(model).unwrap(), supplied);
    }
}

/// Stored report integer strings stay within the documented native i64 domain.
mod stored_firdaria_integer_strings {
    use kerykeion_core::foundation::json::Value;
    use kerykeion_core::foundation::model_validation::document::firdaria_from_raw_model_document;
    use serde_json::json;

    fn document(text: &str) -> Value {
        Value::from_value(json!({"is_diurnal":true,"current":{
            "lord":"Sun","years":text,"age_start":0,"age_end":1,
            "start":"START","end":"END"}}))
    }

    #[test]
    fn native_integer_strings_preserve_ordinary_normalization() {
        for text in ["1", "+1", " 1 ", "1.0", "0_1", "0001"] {
            let before = document(text);
            assert!(firdaria_from_raw_model_document(&before).is_ok());
            assert_eq!(before, document(text));
        }
    }

    #[test]
    fn oversized_integer_strings_fail_clearly_without_runtime_emulation() {
        for text in ["9223372036854775808", "-9223372036854775809"] {
            assert!(firdaria_from_raw_model_document(&document(text)).is_err());
        }
    }
}
