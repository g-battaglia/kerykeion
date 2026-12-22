//! Handler conformance: per-command validations match the pin.
//!
//! The reference (`validation/references/reference-cli-handlers/cases.json`, dumped by
//! `tools/reference/dump_cli_handlers_reference.py` by running the real pinned
//! `commands/_shared.py`, `charts.py`, `subject.py` and `series.py` helpers
//! with stubbed `kerykeion_cli` / `kerykeion` imports and an AST-extracted
//! `ALL_ACTIVE_ASPECTS`, no backend) encodes the shared parsing helpers, the
//! stored-subject spec guard, the chart-handler guards, the subject `save`
//! store-name guard, the series range validation and the `transits` flag
//! exclusions. This suite asserts [`kerykeion_cli::call::cli_handlers`] reproduces
//! every case with zero allowances: a changed message is a port defect,
//! because the CLI maps these texts to exit 4 verbatim. The aspect-default
//! table additionally pins [`kerykeion_core::configuration::settings::ALL_ACTIVE_ASPECTS`]
//! against the pinned `config_constants`.

use kerykeion_cli::call::cli_handlers::{
    RETURN_TYPES, STEP_TYPES, active_aspects, aspect_names, check_profile_store_name,
    check_progression_target, check_relocation, check_return_place, check_return_year,
    check_stored_subject_spec, check_transit_moment, check_transits_flags, choose, parse_aspects,
    parse_iso_dt, resolve_return_type, series_range, split_csv,
};
use kerykeion_core::configuration::settings::ALL_ACTIVE_ASPECTS;
use kerykeion_core::foundation::error::KerykeionError;
use serde::Deserialize;
use std::collections::HashMap;

#[derive(Deserialize)]
struct Reference {
    tables: Tables,
    cases: HashMap<String, Vec<serde_json::Value>>,
}

#[derive(Deserialize)]
struct Tables {
    return_types: Vec<String>,
    step_types: Vec<String>,
    active_aspect_defaults: HashMap<String, f64>,
    active_aspect_names_sorted: Vec<String>,
}

fn reference() -> Reference {
    let text = include_str!("../../../validation/references/reference-cli-handlers/cases.json");
    serde_json::from_str(text).expect("reference-cli-handlers/cases.json parses")
}

fn err_text(result: Result<(), KerykeionError>) -> String {
    match result.expect_err("reference records an error") {
        KerykeionError::InvalidConfiguration(text) => text,
        other => panic!("expected InvalidConfiguration, got {other:?}"),
    }
}

fn opt_strings(value: &serde_json::Value) -> Option<Vec<String>> {
    match value {
        serde_json::Value::Null => None,
        serde_json::Value::Array(items) => Some(
            items
                .iter()
                .map(|item| item.as_str().expect("string item").to_owned())
                .collect(),
        ),
        other => panic!("expected null or string list, got {other:?}"),
    }
}

#[test]
fn tables_match_source_constants() {
    let tables = reference().tables;
    assert_eq!(tables.return_types, RETURN_TYPES);
    assert_eq!(tables.step_types, STEP_TYPES);
    let mut rust_defaults = HashMap::new();
    for entry in ALL_ACTIVE_ASPECTS {
        rust_defaults.insert(entry.name.to_owned(), entry.orb);
    }
    assert_eq!(tables.active_aspect_defaults, rust_defaults);
    let mut rust_names: Vec<String> = ALL_ACTIVE_ASPECTS
        .iter()
        .map(|entry| entry.name.to_owned())
        .collect();
    rust_names.sort_unstable();
    assert_eq!(tables.active_aspect_names_sorted, rust_names);
}

#[test]
fn split_csv_cases() {
    for record in &reference().cases["split_csv"] {
        let input = opt_strings(&record["in"]);
        let expected = opt_strings(&record["ok"]);
        assert_eq!(
            split_csv(input.as_deref()),
            expected,
            "split_csv({})",
            record["in"]
        );
    }
}

#[test]
fn parse_dt_cases() {
    for record in &reference().cases["parse_dt"] {
        let input = record["in"].as_str().expect("string input");
        match record.get("ok") {
            Some(ok) => {
                let moment = parse_iso_dt(input).expect("reference records success");
                assert_eq!(moment.isoformat(), ok["iso"].as_str().expect("iso"));
                assert_eq!(moment.is_aware(), ok["aware"].as_bool().expect("aware"));
            }
            None => {
                let err = parse_iso_dt(input).expect_err("reference records an error");
                match err {
                    KerykeionError::InvalidConfiguration(text) => {
                        assert_eq!(text, record["err"].as_str().expect("err text"));
                    }
                    other => panic!("expected InvalidConfiguration, got {other:?}"),
                }
            }
        }
    }
}

#[test]
fn choose_cases() {
    let allowed = ["fortune", "spirit"];
    for record in &reference().cases["choose"] {
        let value = record["value"].as_str().map(str::to_owned);
        let result = choose(value.as_deref(), &allowed, "lot");
        match record.get("ok") {
            Some(ok) => match (result.expect("reference records success"), ok) {
                (Some(canonical), serde_json::Value::String(expected)) => {
                    assert_eq!(&canonical, expected);
                }
                (None, serde_json::Value::Null) => {}
                (got, expected) => panic!("choose mismatch: {got:?} vs {expected:?}"),
            },
            None => assert_eq!(
                err_text(result.map(|_| ())),
                record["err"].as_str().expect("err text")
            ),
        }
    }
}

#[test]
fn parse_aspects_cases() {
    for record in &reference().cases["parse_aspects"] {
        let input = opt_strings(&record["in"]);
        let result = parse_aspects(input.as_deref());
        match record.get("ok") {
            Some(serde_json::Value::Null) => assert_eq!(result.expect("ok"), None),
            Some(serde_json::Value::Array(expected)) => {
                let parsed = result.expect("reference records success").expect("list");
                assert_eq!(parsed.len(), expected.len(), "arity for {}", record["in"]);
                for (item, want) in parsed.iter().zip(expected) {
                    assert_eq!(item.name, want[0].as_str().expect("name"));
                    match &want[1] {
                        serde_json::Value::Null => assert_eq!(item.orb, None),
                        serde_json::Value::Number(number) => {
                            assert_eq!(item.orb, Some(number.as_f64().expect("orb")));
                        }
                        other => panic!("unexpected orb {other:?}"),
                    }
                }
            }
            _ => assert_eq!(
                err_text(result.map(|_| ())),
                record["err"].as_str().expect("err text")
            ),
        }
    }
}

#[test]
fn aspect_names_cases() {
    for record in &reference().cases["aspect_names"] {
        let context = record
            .get("context")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("solar arc");
        // Error records carry no `in` (the dumper fed a shared
        // `["conjunction", "trine:6"]` parse); success records carry theirs.
        let input = match record.get("in") {
            Some(_) => opt_strings(&record["in"]),
            None => Some(vec!["conjunction".to_owned(), "trine:6".to_owned()]),
        };
        let parsed = parse_aspects(input.as_deref()).expect("battery tokens parse");
        let result = aspect_names(parsed.as_deref(), context);
        match record.get("ok") {
            Some(serde_json::Value::Null) => assert_eq!(result.expect("ok"), None),
            Some(serde_json::Value::Array(expected)) => {
                let names = result.expect("reference records success").expect("list");
                let want: Vec<String> = expected
                    .iter()
                    .map(|item| item.as_str().expect("name").to_owned())
                    .collect();
                assert_eq!(names, want);
            }
            _ => assert_eq!(
                err_text(result.map(|_| ())),
                record["err"].as_str().expect("err text")
            ),
        }
    }
}

#[test]
fn active_aspects_cases() {
    for record in &reference().cases["active_aspects"] {
        let input = opt_strings(&record["in"]);
        let parsed = parse_aspects(input.as_deref()).expect("battery tokens parse");
        let result = active_aspects(parsed.as_deref());
        match record.get("ok") {
            Some(serde_json::Value::Null) => assert_eq!(result.expect("ok"), None),
            Some(serde_json::Value::Array(expected)) => {
                let active = result.expect("reference records success").expect("list");
                assert_eq!(active.len(), expected.len(), "arity for {}", record["in"]);
                for (item, want) in active.iter().zip(expected) {
                    assert_eq!(item.name, want["name"].as_str().expect("name"));
                    assert_eq!(item.orb, want["orb"].as_f64().expect("orb"));
                }
            }
            _ => assert_eq!(
                err_text(result.map(|_| ())),
                record["err"].as_str().expect("err text")
            ),
        }
    }
}

#[test]
fn stored_spec_cases() {
    for record in &reference().cases["stored_spec"] {
        let spec = record["spec"].as_str().map(str::to_owned);
        let cmd = record["cmd"].as_str().expect("cmd");
        let flag = record["flag"].as_str().expect("flag");
        assert_eq!(
            err_text(check_stored_subject_spec(spec.as_deref(), cmd, flag)),
            record["err"].as_str().expect("err text")
        );
    }
}

#[test]
fn relocation_cases() {
    for record in &reference().cases["relocation"] {
        let flags = &record["flags"];
        let coordinates = [
            flags["lat"].as_f64().is_some(),
            flags["lng"].as_f64().is_some(),
            flags["tz"].as_str().is_some(),
        ];
        let city = flags["city"].as_str().is_some();
        let offline =
            flags["offline"].as_bool() == Some(true) || flags["online"].as_bool() == Some(false);
        let cmd = flags["cmd"].as_str().expect("cmd");
        let result = check_relocation(coordinates, city, offline, cmd);
        match record.get("ok") {
            Some(ok) => assert_eq!(
                result.expect("reference records success"),
                ok.as_bool().expect("relocated")
            ),
            None => assert_eq!(
                result.expect_err("reference records refusal"),
                record["err"].as_str().expect("err text")
            ),
        }
    }
}

#[test]
fn chart_command_guards() {
    for record in &reference().cases["transit_pairing"] {
        let to_date = record["to_date"].as_str();
        let to_time = record["to_time"].as_str();
        assert_eq!(
            check_transit_moment(to_date, to_time).expect_err("reference records refusal"),
            record["err"].as_str().expect("err text")
        );
    }
    for record in &reference().cases["return_checks"] {
        if record["year"].is_null() {
            assert_eq!(
                check_return_year(None).expect_err("reference records refusal"),
                record["err"].as_str().expect("err text")
            );
        } else if record.get("spec").is_some() {
            assert_eq!(
                err_text(check_stored_subject_spec(None, "return", "-s")),
                record["err"].as_str().expect("err text")
            );
        } else {
            let kind = record["type"].as_str().expect("type");
            assert_eq!(
                err_text(resolve_return_type(Some(kind)).map(|_| ())),
                record["err"].as_str().expect("err text")
            );
        }
    }
    for record in &reference().cases["progression_check"] {
        assert_eq!(
            check_progression_target(None).expect_err("reference records refusal"),
            record["err"].as_str().expect("err text")
        );
    }
    for record in &reference().cases["save_name"] {
        let name = record["store_name"].as_str().expect("store name");
        match record.get("err") {
            Some(expected) => assert_eq!(
                err_text(check_profile_store_name(name).map(|_| ())),
                expected.as_str().expect("err text")
            ),
            None => {
                assert!(
                    record["ok"]
                        .as_str()
                        .expect("ok")
                        .starts_with("passed-suffix-guard"),
                    "X.JSON must pass the pinned suffix guard"
                );
                check_profile_store_name(name).expect("X.JSON passes the guard");
            }
        }
    }
    // Success arms the battery cannot reach without the factory/store.
    assert_eq!(resolve_return_type(None).expect("default"), "Solar");
    assert_eq!(
        resolve_return_type(Some(" Lunar ")).expect("canonical"),
        "Lunar"
    );
    assert_eq!(check_return_year(Some(2025)).expect("year"), 2025);
    assert_eq!(check_progression_target(Some(2030)).expect("target"), 2030);
    check_stored_subject_spec(Some("natal"), "synastry", "-s").expect("spec given");
    check_return_place(true, None, None, None).expect("city geocodes");
    assert!(
        check_return_place(false, Some(41.9), Some(12.5), None).is_err(),
        "incomplete triple without a city fails"
    );
    check_return_place(false, Some(41.9), Some(12.5), Some("Europe/Rome"))
        .expect("complete triple");
}

#[test]
fn series_cases() {
    for record in &reference().cases["series"] {
        let cmd = record["cmd"].as_str().expect("cmd");
        let from = record["from"].as_str();
        let to = record["to"].as_str();
        let step_type = record["step_type"].as_str();
        let step = record["step"].as_i64();
        let result = series_range(cmd, from, to, step_type, step);
        match record.get("ok") {
            Some(ok) => {
                let (start, end, kind, count) = result.expect("reference records success");
                assert_eq!(start.isoformat(), ok[0]["iso"].as_str().expect("start iso"));
                assert_eq!(end.isoformat(), ok[1]["iso"].as_str().expect("end iso"));
                assert_eq!(kind.as_str(), ok[2].as_str().expect("step type"));
                assert_eq!(count, ok[3].as_i64().expect("step"));
            }
            None => assert_eq!(
                err_text(result.map(|_| ())),
                record["err"].as_str().expect("err text")
            ),
        }
    }
}

#[test]
fn transits_exclusions_cases() {
    for record in &reference().cases["transits_exclusions"] {
        let flags = &record["flags"];
        let flag = |key: &str| {
            flags
                .get(key)
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false)
        };
        let events_given = match flags.get("events") {
            None => false,
            Some(serde_json::Value::Bool(value)) => *value,
            Some(_) => true,
        };
        assert_eq!(
            err_text(
                check_transits_flags(
                    flag("refine"),
                    events_given,
                    flag("include_subjects"),
                    flag("calculate_dignities")
                )
                .map(|_| ())
            ),
            record["err"].as_str().expect("err text")
        );
    }
    check_transits_flags(false, false, false, false).expect("no flags pass");
    check_transits_flags(true, true, false, false).expect("refine with events passes");
}
