//! Byte-exact conformance of the translated side-grid emitters against the
//! pinned Python reference.
//!
//! The cases under `validation/references/reference-side-grids-i18n/cases.json` are
//! owned synthetic fixtures (see `tools/reference/dump_side_grids_i18n_reference.py`
//! and `provenance.json`): hand-built points rendered by the pinned
//! Kerykeion 6.0.3 pure grid emitters once per chart language (all ten
//! packs), with grid titles and comparison labels produced by the real
//! renderer label hooks and the real `ChartDrawer._translate`. No backend,
//! no ephemeris, no network. The Rust emitters deserialize the same rows
//! into their own models, resolve the same labels through
//! `Translator::new(<language>)`, and must re-render them byte-identically:
//! zero allowances.

use kerykeion_core::rendering::side_grids::{ComparisonGridOptions, PlanetGridOptions};
use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;

use kerykeion_core::analysis::house_comparison::HouseComparison;
use kerykeion_core::configuration::translations::{ChartLanguage, Translator};
use kerykeion_core::foundation::models::ChartPoint;
use kerykeion_core::rendering::charts::{
    cusp_comparison_grid_origins, house_comparison_grid_width, single_cusp_comparison_grid_origin,
};
use kerykeion_core::rendering::side_grids::{
    draw_cusp_comparison_grid, draw_house_comparison_grid, draw_main_planet_grid,
    draw_secondary_planet_grid, draw_single_cusp_comparison_grid,
    draw_single_house_comparison_grid,
};
use kerykeion_core::subjects::chart_data::ChartType;
use kerykeion_core::techniques::returns::{ReturnType, return_label_keys};

fn reference_cases() -> Vec<serde_json::Value> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("validation/references/reference-side-grids-i18n/cases.json");
    serde_json::from_str(&fs::read_to_string(&path).expect("read cases.json"))
        .expect("parse cases.json")
}

/// Byte-exact comparison with a located first difference.
fn check(name: &str, actual: &str, expected: &str) {
    if actual != expected {
        let actual_lines: Vec<&str> = actual.split('>').collect();
        let expected_lines: Vec<&str> = expected.split('>').collect();
        let first = actual_lines
            .iter()
            .zip(expected_lines.iter())
            .position(|(a, e)| a != e)
            .unwrap_or(actual_lines.len().min(expected_lines.len()));
        panic!(
            "case {name}: mismatch at segment {first}:\n  actual:   {:?}\n  expected: {:?}",
            actual_lines.get(first),
            expected_lines.get(first),
        );
    }
}

fn translator(language: &str) -> Translator {
    Translator::new(ChartLanguage::from_code(language).unwrap_or(ChartLanguage::En))
}

fn string_list(value: &serde_json::Value) -> Vec<String> {
    serde_json::from_value(value.clone()).expect("parse string list")
}

#[test]
fn translated_planet_grids_match_python() {
    for case in reference_cases() {
        if case["kind"].as_str().unwrap_or("?") != "planet_grid" {
            continue;
        }
        let name = case["name"].as_str().unwrap_or("?");
        let payload = &case["payload"];
        let Some(expected) = case["expected"].as_str() else {
            continue;
        };
        let points: Vec<ChartPoint> =
            serde_json::from_value(payload["points"].clone()).expect("parse points");
        let rows: Vec<&ChartPoint> = points.iter().collect();
        let labels = translator(case["language"].as_str().unwrap_or("EN"));
        let kind =
            ChartType::parse(payload["chart_type"].as_str().unwrap()).expect("parse chart type");
        let title = payload["title"].as_str().unwrap();
        let grid_name = payload["name"].as_str().unwrap();
        let ink = payload["ink"].as_str().unwrap();
        let x = payload["x"].as_i64().unwrap();
        let y = payload["y"].as_i64().unwrap();
        let oob = payload["oob"].as_bool().unwrap();
        let actual = if name.starts_with("transit_second@")
            || name.starts_with("synastry_second@")
            || name.starts_with("dualreturn_second@")
        {
            draw_secondary_planet_grid(
                &rows,
                PlanetGridOptions {
                    title,
                    subject_name: grid_name,
                    chart_type: kind,
                    text_color: ink,
                    x_position: x,
                    y_position: y,
                    show_out_of_bounds: oob,
                },
                &labels,
            )
            .unwrap()
        } else {
            draw_main_planet_grid(
                &rows,
                PlanetGridOptions {
                    title,
                    subject_name: grid_name,
                    chart_type: kind,
                    text_color: ink,
                    x_position: x,
                    y_position: y,
                    show_out_of_bounds: oob,
                },
                &labels,
            )
            .unwrap()
        };
        check(name, &actual, expected);
    }
}

#[test]
fn translated_comparison_grids_match_python() {
    for case in reference_cases() {
        if case["kind"].as_str().unwrap_or("?") != "comparison_grid" {
            continue;
        }
        let name = case["name"].as_str().unwrap_or("?");
        let payload = &case["payload"];
        let Some(expected) = case["expected"].as_str() else {
            continue;
        };
        let comparison: HouseComparison =
            serde_json::from_value(payload["comparison"].clone()).expect("parse comparison");
        let active: HashSet<String> = string_list(&payload["active"]).into_iter().collect();
        let labels = translator(case["language"].as_str().unwrap_or("EN"));
        let ink = payload["ink"].as_str().unwrap();
        let x = payload["x"].as_i64().unwrap();
        let y = payload["y"].as_i64().unwrap();
        let owner = payload["owner"].as_u64().unwrap_or(2) as u8;
        let title = payload["title"].as_str().unwrap_or("");
        let actual = if name.contains("comparison_house@")
            || name.contains("comparison_house1@")
            || name.contains("comparison_house2@")
        {
            if name.contains("transit_") || name.contains("progression_") {
                draw_single_house_comparison_grid(
                    &comparison,
                    &active,
                    ComparisonGridOptions {
                        owner_subject_number: owner,
                        text_color: ink,
                        title,
                        x_position: x,
                        y_position: y,
                    },
                    payload["point_label"].as_str().unwrap(),
                    payload["house_label"].as_str().unwrap(),
                    &labels,
                )
                .unwrap()
            } else {
                draw_house_comparison_grid(
                    &comparison,
                    &active,
                    ComparisonGridOptions {
                        owner_subject_number: owner,
                        text_color: ink,
                        title,
                        x_position: x,
                        y_position: y,
                    },
                    payload["point_label"].as_str().unwrap(),
                    [
                        payload["first_label"].as_str().unwrap(),
                        payload["second_label"].as_str().unwrap(),
                    ],
                    &labels,
                )
                .unwrap()
            }
        } else if name.contains("transit_") || name.contains("progression_") {
            draw_single_cusp_comparison_grid(
                &comparison,
                ComparisonGridOptions {
                    owner_subject_number: owner,
                    text_color: ink,
                    title,
                    x_position: x,
                    y_position: y,
                },
                payload["owner_label"].as_str().unwrap(),
                payload["projected_label"].as_str().unwrap(),
            )
            .unwrap()
        } else {
            draw_cusp_comparison_grid(
                &comparison,
                ComparisonGridOptions {
                    owner_subject_number: owner,
                    text_color: ink,
                    title,
                    x_position: x,
                    y_position: y,
                },
                payload["owner_label"].as_str().unwrap(),
                payload["projected_label"].as_str().unwrap(),
            )
            .unwrap()
        };
        check(name, &actual, expected);
    }
}

#[test]
fn translated_comparison_origins_match_python() {
    for case in reference_cases() {
        if case["kind"].as_str().unwrap_or("?") != "origins" {
            continue;
        }
        let name = case["name"].as_str().unwrap_or("?");
        let payload = &case["payload"];
        let Some(expected) = case["expected"].as_str() else {
            continue;
        };
        let labels = translator(case["language"].as_str().unwrap_or("EN"));
        let title = labels.translate("house_position_comparison", "House Position Comparison");
        let display = string_list(&payload["display_names"]);
        if name.starts_with("origins_transit@") {
            let columns = string_list(&payload["columns"]);
            let width = house_comparison_grid_width(&columns, false, true, 170.0, &display, &title)
                .unwrap();
            assert_eq!(
                payload["width"].as_i64().unwrap(),
                width as i64,
                "{name} width"
            );
            let cusp_x = single_cusp_comparison_grid_origin(width as f64).unwrap();
            assert_eq!(payload["cusp_x"].as_i64().unwrap(), cusp_x, "{name} cusp_x");
            check(name, &format!("width={width} cusp_x={cusp_x}"), expected);
        } else {
            let first_columns = string_list(&payload["first_columns"]);
            let second_columns = string_list(&payload["second_columns"]);
            let first =
                house_comparison_grid_width(&first_columns, true, true, 250.0, &display, &title)
                    .unwrap();
            let second =
                house_comparison_grid_width(&second_columns, true, false, 250.0, &display, &title)
                    .unwrap();
            assert_eq!(
                payload["first_width"].as_i64().unwrap(),
                first as i64,
                "{name} first width"
            );
            assert_eq!(
                payload["second_width"].as_i64().unwrap(),
                second as i64,
                "{name} second width"
            );
            let (first_x, second_x) =
                cusp_comparison_grid_origins(first as f64, second as f64).unwrap();
            assert_eq!(
                payload["first_x"].as_i64().unwrap(),
                first_x,
                "{name} first_x"
            );
            assert_eq!(
                payload["second_x"].as_i64().unwrap(),
                second_x,
                "{name} second_x"
            );
            check(
                name,
                &format!("first={first} second={second} first_x={first_x} second_x={second_x}"),
                expected,
            );
        }
    }
}

/// 18-char ellipsis truncation, mirroring the drawer's synastry titles.
fn ellipsis_18(name: &str) -> String {
    let chars: Vec<char> = name.chars().collect();
    if chars.len() <= 18 {
        return name.to_owned();
    }
    chars[..17].iter().collect::<String>() + "…"
}

#[test]
fn translated_grid_labels_match_python() {
    for case in reference_cases() {
        if case["kind"].as_str().unwrap_or("?") != "labels" {
            continue;
        }
        let name = case["name"].as_str().unwrap_or("?");
        let payload = &case["payload"];
        let Some(expected) = case["expected"].as_str() else {
            continue;
        };
        let labels = translator(case["language"].as_str().unwrap_or("EN"));
        let t = |key: &str, default: &str| labels.translate(key, default);
        let inner = t("inner_wheel", "Inner Wheel");
        let outer = t("outer_wheel", "Outer Wheel");
        let transit_outer = t("transit", "Transit");
        let progression_outer = t("progression", "Progression");
        let (specific_key, specific_default) = return_label_keys(Some(ReturnType::Solar));
        let specific_return = t(specific_key, specific_default);
        let first_name = "Johnathan Doe the Elder";
        let second_name = "Jane Doe";
        let and_word = t("and_word", "&");
        let mut composed = std::collections::BTreeMap::new();
        composed.insert("planets_title", t("planets_and_house", "Points for"));
        composed.insert("inner", inner.clone());
        composed.insert("outer", outer.clone());
        composed.insert("cusp", t("cusp", "Cusp"));
        composed.insert("point", t("point", "Point"));
        composed.insert("house", t("house", "House"));
        composed.insert("house_position", t("house_position", "House Position"));
        composed.insert(
            "house_title",
            t("house_position_comparison", "House Position Comparison"),
        );
        composed.insert(
            "cusp_title",
            t("cusp_position_comparison", "Cusp Position Comparison"),
        );
        composed.insert("natal_house", t("natal_house", "Natal House"));
        composed.insert("natal", t("Natal", "Natal"));
        composed.insert("return_generic", t("Return", "Return"));
        composed.insert("return_cusp", t("return_cusp", "Return Cusp"));
        composed.insert("and_word", and_word.clone());
        composed.insert("transit_outer", transit_outer.clone());
        composed.insert("progression_outer", progression_outer.clone());
        composed.insert("transit_point", t("transit_point", "Transit Point"));
        composed.insert("transit_cusp", t("transit_cusp", "Transit Cusp"));
        composed.insert(
            "progressed_point",
            t("progressed_point", "Progressed Point"),
        );
        composed.insert("progressed_cusp", t("progressed_cusp", "Progressed Cusp"));
        composed.insert("specific_return", specific_return.clone());
        composed.insert("transit_first_title", format!("{first_name} ({inner})"));
        composed.insert("transit_second_title", format!("{transit_outer} ({outer})"));
        composed.insert(
            "syn_first_title",
            format!("{} ({inner})", ellipsis_18(first_name)),
        );
        composed.insert(
            "syn_second_title",
            format!("{} ({outer})", ellipsis_18(second_name)),
        );
        composed.insert("dr_second_title", format!("{specific_return} ({outer})"));
        composed.insert(
            "composite_name",
            format!("{first_name} {and_word} {second_name}"),
        );
        // The reference joins the same sorted key=value pairs; every value
        // must match, including the translated wheel words inside titles.
        let actual = composed
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join("|");
        // The reference payload carries the identical key set; compare
        // value-by-value for a located first difference.
        for (key, value) in &composed {
            let reference = payload.get(key).and_then(|v| v.as_str()).unwrap_or("");
            assert_eq!(value, reference, "{name} label {key}");
        }
        check(name, &actual, expected);
    }
}
