//! Byte-exact conformance of the dual-wheel classic emitters against the
//! pinned Python reference.
//!
//! The cases under `validation/references/reference-dual/dual.json` are owned
//! synthetic fixtures (see `tools/reference/dump_dual_reference.py` and
//! `provenance.txt`): hand-built points rendered by the pinned Kerykeion
//! 6.0.3 pure dual-wheel emitters with no backend involved. The Rust
//! emitters deserialize the same rows into their own models and must
//! re-render them byte-identically: zero allowances.

use kerykeion_core::rendering::charts::{ClassicCuspPalette, ClassicPlanetLayout};
use kerykeion_core::rendering::side_grids::{ComparisonGridOptions, PlanetGridOptions};
use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;

use kerykeion_core::analysis::aspects::{Aspect, AspectSetting};
use kerykeion_core::analysis::house_comparison::HouseComparison;
use kerykeion_core::analysis::relationship::{RelationshipScore, RelationshipScoreDescription};
use kerykeion_core::configuration::translations::Translator;
use kerykeion_core::foundation::angles::point_from_degree;
use kerykeion_core::foundation::enums::{HouseName, ZodiacType};
use kerykeion_core::foundation::models::{ChartPoint, LunarPhase, PolarHouseFallback, Subject};
use kerykeion_core::foundation::points::PointType;
use kerykeion_core::foundation::points::{LunarPhaseEmoji, LunarPhaseName, LunarPhaseStage};
use kerykeion_core::foundation::systems::{HouseSystem, Perspective, SiderealMode};
use kerykeion_core::rendering::aspect_grids::{
    GridPlanet, TransitAspectListOptions, draw_transit_aspect_grid, draw_transit_aspect_list,
};
use kerykeion_core::rendering::charts::{
    DUAL_CANVAS_PADDING, DoubleChartAspectGridType, DualPointSetting, DualWidthInputs, MAIN_RADIUS,
    PointGlyph, RightPanelAspectParams, cusp_comparison_grid_origins, double_chart_aspect_columns,
    draw_dual_classic_planets, draw_dual_houses_cusps_and_numbers, draw_transit_ring,
    draw_transit_ring_degree_steps, dual_canvas_layout, dual_required_width,
    dual_return_chart_title, dual_viewbox, generate_dual_point_svg, house_comparison_extents,
    house_comparison_grid_width, point_state_attributes, right_panel_aspect_params,
    single_cusp_comparison_grid_origin, synastry_right_panel_grid_origin,
    transit_right_panel_grid_origin,
};
use kerykeion_core::rendering::info_rows::{
    InfoOptions, dual_return_info_sections, lunar_phase_info, progression_info_sections,
    synastry_info_sections, transit_info_sections,
};
use kerykeion_core::rendering::side_grids::{
    draw_cusp_comparison_grid, draw_house_comparison_grid, draw_main_house_grid,
    draw_main_planet_grid, draw_secondary_house_grid, draw_secondary_planet_grid,
    draw_single_cusp_comparison_grid, draw_single_house_comparison_grid, house_grid_left_extent,
    main_house_grid_x, make_lunar_phase, planet_grid_right_edge, secondary_house_grid_x,
};
use kerykeion_core::subjects::chart_data::ChartType;
use kerykeion_core::techniques::returns::ReturnType;

fn reference_cases() -> Vec<serde_json::Value> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("validation/references/reference-dual/dual.json");
    serde_json::from_str(&fs::read_to_string(&path).expect("read dual.json"))
        .expect("parse dual.json")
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

fn points(value: &serde_json::Value) -> Vec<ChartPoint> {
    serde_json::from_value(value.clone()).expect("parse points")
}

fn settings(value: &serde_json::Value) -> Vec<DualPointSetting> {
    serde_json::from_value(value.clone()).expect("parse settings")
}

fn chart_type(name: &str) -> ChartType {
    ChartType::parse(name).expect("parse chart type")
}

#[test]
fn dual_ring_and_steps_match_python() {
    for case in reference_cases() {
        let name = case["name"].as_str().unwrap_or("?");
        let payload = &case["payload"];
        let Some(expected) = case["expected"].as_str() else {
            continue;
        };
        match name {
            "ring" => {
                let actual = draw_transit_ring(
                    payload["radius"].as_f64().unwrap(),
                    payload["paper_1"].as_str().unwrap(),
                    payload["ring_3"].as_str().unwrap(),
                );
                check(name, &actual, expected);
            }
            "steps" => {
                let actual = draw_transit_ring_degree_steps(
                    payload["radius"].as_f64().unwrap(),
                    payload["seventh"].as_f64().unwrap(),
                );
                check(name, &actual, expected);
            }
            _ => {}
        }
    }
}

#[test]
fn dual_point_svg_and_state_attrs_match_python() {
    for case in reference_cases() {
        let name = case["name"].as_str().unwrap_or("?");
        let payload = &case["payload"];
        let Some(expected) = case["expected"].as_str() else {
            continue;
        };
        match name {
            "point_svg" | "point_svg_station" | "point_svg_star" => {
                let point: ChartPoint =
                    serde_json::from_value(payload["point"].clone()).expect("parse point");
                let horoscope = payload["horoscope"].as_str().unwrap();
                let glyph = payload["glyph_id"].as_str();
                let actual = generate_dual_point_svg(PointGlyph {
                    point: &point,
                    x: payload["x"].as_f64().unwrap(),
                    y: payload["y"].as_f64().unwrap(),
                    scale: payload["scale"].as_f64().unwrap(),
                    name: payload["name"].as_str().unwrap(),
                    owner: Some(horoscope),
                    glyph,
                    motion: payload["motion"].as_bool().unwrap(),
                })
                .unwrap();
                check(name, &actual, expected);
            }
            "state_attrs_full" => {
                let point: ChartPoint =
                    serde_json::from_value(payload["point"].clone()).expect("parse point");
                let actual = format!("X{}X", point_state_attributes(&point));
                check(name, &actual, expected);
            }
            "state_attrs_empty" => {
                let point: ChartPoint =
                    serde_json::from_value(payload["point"].clone()).expect("parse point");
                assert_eq!(
                    point_state_attributes(&point),
                    "",
                    "empty point states nothing"
                );
                assert_eq!(expected, "XEMPTYX");
            }
            _ => {}
        }
    }
}

#[test]
fn dual_planet_layers_match_python() {
    for case in reference_cases() {
        let name = case["name"].as_str().unwrap_or("?");
        if !name.starts_with("planets_") {
            continue;
        }
        let payload = &case["payload"];
        let Some(expected) = case["expected"].as_str() else {
            continue;
        };
        let chart = chart_type(payload["chart_type"].as_str().unwrap());
        let radius = payload["radius"].as_f64().unwrap();
        let seventh = payload["seventh"].as_f64().unwrap();
        let indicators = payload["indicators"].as_bool().unwrap();
        let motion = payload["motion"].as_bool().unwrap();
        let first = points(&payload["points"]);
        let first_settings = settings(&payload["settings"]);
        let second = points(&payload["second_points"]);
        let second_settings = settings(&payload["second_settings"]);
        let first_refs: Vec<&ChartPoint> = first.iter().collect();
        let second_refs: Vec<&ChartPoint> = second.iter().collect();
        // The orchestrator mirrors `draw_planets` (dual arm), including
        // the inner-glyphs → secondary ring → inner-indicators order.
        let actual = draw_dual_classic_planets(
            &first_refs,
            &first_settings,
            Some((&second_refs, &second_settings)),
            ClassicPlanetLayout {
                radius,
                third: kerykeion_core::rendering::charts::SINGLE_WHEEL_THIRD_CIRCLE,
                seventh,
                kind: chart,
                first_circle: None,
                external: false,
                show: indicators,
                motion,
            },
        )
        .expect("dual planets render");
        check(name, &actual, expected);
    }
}

#[test]
fn dual_house_rings_match_python() {
    for case in reference_cases() {
        let name = case["name"].as_str().unwrap_or("?");
        if !name.starts_with("houses_") {
            continue;
        }
        let payload = &case["payload"];
        let Some(expected) = case["expected"].as_str() else {
            continue;
        };
        let chart = chart_type(payload["chart_type"].as_str().unwrap());
        let first = points(&payload["first"]);
        let second = points(&payload["second"]);
        let first_refs: Vec<&ChartPoint> = first.iter().collect();
        let second_refs: Vec<&ChartPoint> = second.iter().collect();
        let numbers: Vec<u8> = (1..=12).collect();
        let axis: [&str; 4] = [
            payload["axis"][0].as_str().unwrap(),
            payload["axis"][1].as_str().unwrap(),
            payload["axis"][2].as_str().unwrap(),
            payload["axis"][3].as_str().unwrap(),
        ];
        let actual = draw_dual_houses_cusps_and_numbers(
            payload["radius"].as_f64().unwrap(),
            &first_refs,
            &numbers,
            &second_refs,
            ClassicCuspPalette {
                standard: payload["standard"].as_str().unwrap(),
                transit: payload["transit"].as_str(),
                axis,
            },
            chart,
        )
        .unwrap();
        check(name, &actual, expected);
    }
}

#[test]
fn dual_aspect_panels_match_python() {
    for case in reference_cases() {
        let name = case["name"].as_str().unwrap_or("?");
        let payload = &case["payload"];
        let Some(expected) = case["expected"].as_str() else {
            continue;
        };
        match name {
            "aspect_list_transit" | "aspect_list_synastry" | "aspect_list_dual_return" => {
                let aspects: Vec<Aspect> =
                    serde_json::from_value(payload["aspects"].clone()).expect("parse aspects");
                let settings: Vec<AspectSetting> =
                    serde_json::from_value(payload["settings"].clone()).expect("parse settings");
                // The drawer list arm passes only `chart_height` (the fixed
                // canvas height) plus the DualReturnChart seven-column wrap;
                // every other knob keeps its source default.
                let options = TransitAspectListOptions {
                    chart_height: Some(payload["chart_height"].as_f64().unwrap()),
                    max_columns: payload
                        .get("max_columns")
                        .and_then(|max| max.as_u64())
                        .map(|max| max as usize)
                        .unwrap_or(TransitAspectListOptions::default().max_columns),
                    ..TransitAspectListOptions::default()
                };
                let actual = draw_transit_aspect_list(
                    payload["title"].as_str().unwrap(),
                    &aspects,
                    &settings,
                    &options,
                )
                .unwrap();
                check(name, &actual, expected);
            }
            "aspect_table_union" => {
                let rows: Vec<GridPlanet> =
                    serde_json::from_value(payload["planets"].clone()).expect("parse rows");
                let aspects: Vec<Aspect> =
                    serde_json::from_value(payload["aspects"].clone()).expect("parse aspects");
                let settings: Vec<AspectSetting> =
                    serde_json::from_value(payload["settings"].clone()).expect("parse settings");
                // The drawer table arm anchors the union rows at (550, 450).
                let actual = draw_transit_aspect_grid(
                    "#000000",
                    &rows,
                    &aspects,
                    payload["x"].as_i64().unwrap() as i32,
                    payload["y"].as_i64().unwrap() as i32,
                    payload["box"].as_i64().unwrap() as i32,
                    Some(&settings),
                );
                check(name, &actual, expected);
            }
            _ => {}
        }
    }
}

/// Rebuilt drawer inputs for a right-panel/layout case: the grown canvas
/// layout plus the panel geometry derived from it.
struct DualLayoutInputs {
    chart_type: ChartType,
    mode: DoubleChartAspectGridType,
    right_panel: bool,
    union_rows: usize,
    aspect_count: usize,
    left_edge: f64,
    height: f64,
    aspect_list_y: f64,
    title_y: f64,
    panel_x: i64,
    panel_y: i64,
    per_column: usize,
    line_height: i64,
    column_width: i64,
}

fn layout_inputs(payload: &serde_json::Value) -> DualLayoutInputs {
    // Layout cases carry the numbers at the top level; fragment cases nest
    // them under `layout` next to the rendered inputs.
    let layout = payload.get("layout").unwrap_or(payload);
    let chart_type = chart_type(layout["chart_type"].as_str().unwrap());
    let mode = if layout["mode"].as_str().unwrap() == "table" {
        DoubleChartAspectGridType::Table
    } else {
        DoubleChartAspectGridType::List
    };
    // Same pipeline as `ChartDrawer::render_dual_full`: grown layout, then
    // the panel geometry off its group origins and the left edge.
    let active = layout["active_points"].as_u64().unwrap() as usize;
    let aspect_count = layout["aspect_count"].as_u64().unwrap() as usize;
    let right_panel = layout["right_panel"].as_bool().unwrap();
    let grown = dual_canvas_layout(active, aspect_count, mode, right_panel, MAIN_RADIUS);
    let left_edge = match chart_type {
        ChartType::Transit => 990.0,
        _ => 1135.0,
    };
    let panel = right_panel_aspect_params(
        grown.height,
        grown.offsets.aspect_list,
        grown.offsets.title,
        left_edge,
    );
    DualLayoutInputs {
        chart_type,
        mode,
        right_panel,
        union_rows: layout["union_rows"].as_u64().unwrap() as usize,
        aspect_count,
        left_edge,
        height: grown.height,
        aspect_list_y: grown.offsets.aspect_list,
        title_y: grown.offsets.title,
        panel_x: panel.x_offset,
        panel_y: panel.y_offset,
        per_column: panel.aspects_per_column,
        line_height: panel.line_height,
        column_width: panel.column_width,
    }
}

fn num(value: &serde_json::Value) -> f64 {
    value.as_f64().expect("numeric layout value")
}

#[test]
fn dual_dynamic_layout_matches_python() {
    for case in reference_cases() {
        let name = case["name"].as_str().unwrap_or("?");
        if !name.starts_with("dual_layout_") {
            continue;
        }
        let payload = &case["payload"];
        let inputs = layout_inputs(payload);
        // Every number below comes out of the real unbound drawer methods
        // (see tools/reference/dump_dual_reference.py); the stubs carry only counts
        // and flags. Floats are integer-valued, so exact equality holds.
        assert_eq!(
            num(&payload["left_edge"]),
            inputs.left_edge,
            "{name} left edge"
        );
        assert_eq!(num(&payload["height"]), inputs.height, "{name} height");
        let offsets = &payload["offsets"];
        let grown = dual_canvas_layout(
            payload["active_points"].as_u64().unwrap() as usize,
            payload["aspect_count"].as_u64().unwrap() as usize,
            inputs.mode,
            inputs.right_panel,
            MAIN_RADIUS,
        );
        assert_eq!(num(&offsets["wheel"]), grown.offsets.wheel, "{name} wheel");
        assert_eq!(num(&offsets["grid"]), grown.offsets.grid, "{name} grid");
        assert_eq!(
            num(&offsets["aspect_grid"]),
            grown.offsets.aspect_grid,
            "{name} aspect_grid"
        );
        assert_eq!(
            num(&offsets["aspect_list"]),
            grown.offsets.aspect_list,
            "{name} aspect_list"
        );
        assert_eq!(num(&offsets["title"]), grown.offsets.title, "{name} title");
        assert_eq!(
            num(&offsets["elements"]),
            grown.offsets.elements,
            "{name} elements"
        );
        assert_eq!(
            num(&offsets["qualities"]),
            grown.offsets.qualities,
            "{name} qualities"
        );
        assert_eq!(
            num(&offsets["lunar_phase"]),
            grown.offsets.lunar_phase,
            "{name} lunar_phase"
        );
        assert_eq!(
            num(&offsets["bottom_left"]),
            grown.offsets.bottom_left,
            "{name} bottom_left"
        );
        let panel = &payload["panel"];
        assert_eq!(
            panel["x_offset"].as_i64().unwrap(),
            inputs.panel_x,
            "{name} panel x"
        );
        assert_eq!(
            panel["y_offset"].as_i64().unwrap(),
            inputs.panel_y,
            "{name} panel y"
        );
        assert_eq!(
            panel["aspects_per_column"].as_u64().unwrap() as usize,
            inputs.per_column,
            "{name} per-column"
        );
        assert_eq!(
            panel["line_height"].as_i64().unwrap(),
            inputs.line_height,
            "{name} line height"
        );
        assert_eq!(
            panel["column_width"].as_i64().unwrap(),
            inputs.column_width,
            "{name} column width"
        );
        let columns = double_chart_aspect_columns(inputs.aspect_count, inputs.height);
        assert_eq!(
            payload["columns"].as_u64().unwrap() as usize,
            columns,
            "{name} columns"
        );
        let panel_params = right_panel_aspect_params(
            inputs.height,
            inputs.aspect_list_y,
            inputs.title_y,
            inputs.left_edge,
        );
        let required = dual_required_width(DualWidthInputs {
            chart_type: inputs.chart_type,
            mode: inputs.mode,
            right_panel: inputs.right_panel,
            union_rows: inputs.union_rows,
            aspect_count: inputs.aspect_count,
            canvas_height: inputs.height,
            panel: panel_params,
            main_radius: MAIN_RADIUS,
        })
        .unwrap();
        assert_eq!(
            payload["required_width"].as_i64().unwrap(),
            required,
            "{name} required width"
        );
        // Minimum width per type over the padded wheel edge
        // (100 + 2r + 20); the per-type rule itself is unit-pinned.
        let minimum = match inputs.chart_type {
            ChartType::Transit => (100.0 + 2.0 * MAIN_RADIUS + 20.0) as i64,
            _ => 785,
        }
        .max(match inputs.chart_type {
            ChartType::Transit => 450,
            _ => 785,
        });
        assert_eq!(
            payload["minimum_width"].as_i64().unwrap(),
            minimum,
            "{name} minimum width"
        );
        let width = required.max(minimum);
        assert_eq!(payload["width"].as_i64().unwrap(), width, "{name} width");
        assert_eq!(
            payload["viewbox"].as_str().unwrap(),
            dual_viewbox(width, inputs.height),
            "{name} viewBox"
        );
        // The summary string pins the same triple against staleness.
        let Some(expected) = case["expected"].as_str() else {
            continue;
        };
        assert!(
            expected.contains(payload["viewbox"].as_str().unwrap()),
            "{name} summary pins {expected:?}"
        );
    }
}

#[test]
fn dual_right_panel_fragments_match_python() {
    for case in reference_cases() {
        let name = case["name"].as_str().unwrap_or("?");
        let payload = &case["payload"];
        let Some(expected) = case["expected"].as_str() else {
            continue;
        };
        match name {
            "aspect_list_right_panel" => {
                let inputs = layout_inputs(payload);
                let aspects: Vec<Aspect> =
                    serde_json::from_value(payload["aspects"].clone()).expect("parse aspects");
                let settings: Vec<AspectSetting> =
                    serde_json::from_value(payload["settings"].clone()).expect("parse settings");
                // The right-panel list arm passes the panel geometry plus
                // the grown canvas height.
                let options = TransitAspectListOptions {
                    aspects_per_column: inputs.per_column,
                    column_width: inputs.column_width,
                    line_height: inputs.line_height,
                    chart_height: Some(inputs.height),
                    x_offset: inputs.panel_x,
                    y_offset: inputs.panel_y,
                    ..TransitAspectListOptions::default()
                };
                let actual = draw_transit_aspect_list(
                    payload["title"].as_str().unwrap(),
                    &aspects,
                    &settings,
                    &options,
                )
                .unwrap();
                check(name, &actual, expected);
            }
            "aspect_table_right_panel_transit" | "aspect_table_right_panel_synastry" => {
                let inputs = layout_inputs(payload);
                let rows: Vec<GridPlanet> =
                    serde_json::from_value(payload["planets"].clone()).expect("parse rows");
                let aspects: Vec<Aspect> =
                    serde_json::from_value(payload["aspects"].clone()).expect("parse aspects");
                let settings: Vec<AspectSetting> =
                    serde_json::from_value(payload["settings"].clone()).expect("parse settings");
                // Per-type right-panel origins: Transit hangs off the panel
                // origin, Synastry aligns near the chart title.
                let (grid_x, grid_y) = match inputs.chart_type {
                    ChartType::Transit => {
                        transit_right_panel_grid_origin(inputs.panel_x, inputs.panel_y, rows.len())
                    }
                    _ => synastry_right_panel_grid_origin(
                        inputs.panel_x,
                        inputs.aspect_list_y,
                        inputs.title_y,
                        rows.len(),
                    ),
                };
                assert_eq!(payload["x"].as_i64().unwrap() as i32, grid_x, "{name} x");
                assert_eq!(payload["y"].as_i64().unwrap() as i32, grid_y, "{name} y");
                let actual = draw_transit_aspect_grid(
                    "#000000",
                    &rows,
                    &aspects,
                    grid_x,
                    grid_y,
                    payload["box"].as_i64().unwrap() as i32,
                    Some(&settings),
                );
                check(name, &actual, expected);
            }
            _ => {}
        }
    }
}

#[test]
fn dual_side_grids_match_python() {
    for case in reference_cases() {
        let name = case["name"].as_str().unwrap_or("?");
        let payload = &case["payload"];
        let expected = match case["expected"].as_str() {
            Some(expected) => expected,
            None => continue,
        };
        if name == "side_main_houses" || name == "side_second_houses" {
            let houses: Vec<ChartPoint> =
                serde_json::from_value(payload["houses"].clone()).expect("parse houses");
            let rows: Vec<&ChartPoint> = houses.iter().collect();
            let actual = if payload["main"].as_bool().unwrap() {
                draw_main_house_grid(
                    &rows,
                    payload["label"].as_str().unwrap(),
                    payload["ink"].as_str().unwrap(),
                    payload["x"].as_i64().unwrap(),
                    payload["y"].as_i64().unwrap(),
                )
                .unwrap()
            } else {
                draw_secondary_house_grid(
                    &rows,
                    payload["label"].as_str().unwrap(),
                    payload["ink"].as_str().unwrap(),
                    payload["x"].as_i64().unwrap(),
                    payload["y"].as_i64().unwrap(),
                )
                .unwrap()
            };
            check(name, &actual, expected);
        } else if name.starts_with("side_main_planets_") || name.starts_with("side_second_planets_")
        {
            let all: Vec<ChartPoint> =
                serde_json::from_value(payload["points"].clone()).expect("parse points");
            let rows: Vec<&ChartPoint> = all.iter().collect();
            let kind = chart_type(payload["chart_type"].as_str().unwrap());
            let ink = payload["ink"].as_str().unwrap();
            let x = payload["x"].as_i64().unwrap();
            let y = payload["y"].as_i64().unwrap();
            let oob = payload["oob"].as_bool().unwrap();
            let actual = if name.starts_with("side_main_planets_") {
                draw_main_planet_grid(
                    &rows,
                    PlanetGridOptions {
                        title: payload["title"].as_str().unwrap(),
                        subject_name: payload["name"].as_str().unwrap(),
                        chart_type: kind,
                        text_color: ink,
                        x_position: x,
                        y_position: y,
                        show_out_of_bounds: oob,
                    },
                    &Translator::default(),
                )
                .unwrap()
            } else {
                draw_secondary_planet_grid(
                    &rows,
                    PlanetGridOptions {
                        title: payload["title"].as_str().unwrap(),
                        subject_name: payload["name"].as_str().unwrap(),
                        chart_type: kind,
                        text_color: ink,
                        x_position: x,
                        y_position: y,
                        show_out_of_bounds: oob,
                    },
                    &Translator::default(),
                )
                .unwrap()
            };
            check(name, &actual, expected);
        } else if name.starts_with("side_lunar_") {
            let actual = make_lunar_phase(
                payload["degrees"].as_f64().unwrap(),
                payload["latitude"].as_f64().unwrap(),
            )
            .expect("finite elongation");
            check(name, &actual, expected);
        }
    }
}

#[test]
fn dual_side_grid_origins_match_python() {
    for case in reference_cases() {
        let name = case["name"].as_str().unwrap_or("?");
        if !name.starts_with("side_grid_origin_") {
            continue;
        }
        let payload = &case["payload"];
        let Some(expected) = case["expected"].as_str() else {
            continue;
        };
        let all: Vec<ChartPoint> =
            serde_json::from_value(payload["points"].clone()).expect("parse points");
        let second: Vec<ChartPoint> =
            serde_json::from_value(payload["second_points"].clone()).expect("parse points");
        let rows: Vec<&ChartPoint> = all.iter().collect();
        let second_rows: Vec<&ChartPoint> = second.iter().collect();
        let oob = payload["oob"].as_bool().unwrap();
        // Table edges and chained origins out of the same helpers the
        // drawer feeds; floats are IEEE-exact (same table, same order).
        assert_eq!(
            planet_grid_right_edge(&rows, oob),
            payload["right"].as_f64().unwrap(),
            "{name} right"
        );
        assert_eq!(
            planet_grid_right_edge(&second_rows, oob),
            payload["second_right"].as_f64().unwrap(),
            "{name} second_right"
        );
        assert_eq!(
            house_grid_left_extent("Cusp"),
            payload["left"].as_f64().unwrap(),
            "{name} left"
        );
        let main_x = main_house_grid_x(&rows, oob, "Cusp").unwrap();
        let second_x = secondary_house_grid_x(&second_rows, oob, "Cusp").unwrap();
        assert_eq!(payload["main_x"].as_i64().unwrap(), main_x, "{name} main_x");
        assert_eq!(
            payload["second_x"].as_i64().unwrap(),
            second_x,
            "{name} second_x"
        );
        let actual = format!(
            "main={main_x} second={second_x} right={:?} second_right={:?} left={:?}",
            planet_grid_right_edge(&rows, oob),
            planet_grid_right_edge(&second_rows, oob),
            house_grid_left_extent("Cusp"),
        );
        check(name, &actual, expected);
    }
}

#[test]
fn dual_comparison_grids_match_python() {
    for case in reference_cases() {
        let kind = case["kind"].as_str().unwrap_or("?");
        if kind != "comparison_grid"
            && kind != "comparison_single_grid"
            && kind != "comparison_cusp_grid"
        {
            continue;
        }
        let name = case["name"].as_str().unwrap_or("?");
        let payload = &case["payload"];
        let Some(expected) = case["expected"].as_str() else {
            continue;
        };
        let comparison: HouseComparison =
            serde_json::from_value(payload["comparison"].clone()).expect("parse comparison");
        let active: HashSet<String> =
            serde_json::from_value(payload["active"].clone()).expect("parse active");
        let ink = payload["ink"].as_str().unwrap();
        let x = payload["x"].as_i64().unwrap();
        let y = payload["y"].as_i64().unwrap();
        let owner = payload["owner"].as_u64().unwrap() as u8;
        let actual = if kind == "comparison_grid" {
            draw_house_comparison_grid(
                &comparison,
                &active,
                ComparisonGridOptions {
                    owner_subject_number: owner,
                    text_color: ink,
                    title: payload["title"].as_str().unwrap(),
                    x_position: x,
                    y_position: y,
                },
                payload["point_label"].as_str().unwrap(),
                [
                    payload["first_label"].as_str().unwrap(),
                    payload["second_label"].as_str().unwrap(),
                ],
                &Translator::default(),
            )
            .unwrap()
        } else if kind == "comparison_single_grid" {
            draw_single_house_comparison_grid(
                &comparison,
                &active,
                ComparisonGridOptions {
                    owner_subject_number: owner,
                    text_color: ink,
                    title: payload["title"].as_str().unwrap(),
                    x_position: x,
                    y_position: y,
                },
                payload["point_label"].as_str().unwrap(),
                payload["house_label"].as_str().unwrap(),
                &Translator::default(),
            )
            .unwrap()
        } else if payload
            .get("single")
            .and_then(|v| v.as_bool())
            .unwrap_or(false)
        {
            draw_single_cusp_comparison_grid(
                &comparison,
                ComparisonGridOptions {
                    owner_subject_number: owner,
                    text_color: ink,
                    title: payload["title"].as_str().unwrap(),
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
                    title: payload["title"].as_str().unwrap(),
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

fn string_list(value: &serde_json::Value) -> Vec<String> {
    serde_json::from_value(value.clone()).expect("parse string list")
}

#[test]
fn dual_comparison_origins_match_python() {
    for case in reference_cases() {
        if case["kind"].as_str().unwrap_or("?") != "comparison_origins" {
            continue;
        }
        let name = case["name"].as_str().unwrap_or("?");
        let payload = &case["payload"];
        let Some(expected) = case["expected"].as_str() else {
            continue;
        };
        let display: Vec<String> = string_list(&payload["display_names"]);
        if payload["chart_type"].as_str().unwrap() == "Transit" {
            let columns: Vec<String> = string_list(&payload["columns"]);
            let width = house_comparison_grid_width(
                &columns,
                false,
                true,
                170.0,
                &display,
                "House Position Comparison",
            )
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
            let first_columns: Vec<String> = string_list(&payload["first_columns"]);
            let second_columns: Vec<String> = string_list(&payload["second_columns"]);
            let first = house_comparison_grid_width(
                &first_columns,
                true,
                true,
                250.0,
                &display,
                "House Position Comparison",
            )
            .unwrap();
            let second = house_comparison_grid_width(
                &second_columns,
                true,
                false,
                250.0,
                &display,
                "House Position Comparison",
            )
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

#[test]
fn dual_comparison_required_width_matches_python() {
    for case in reference_cases() {
        if case["kind"].as_str().unwrap_or("?") != "comparison_required" {
            continue;
        }
        let name = case["name"].as_str().unwrap_or("?");
        let payload = &case["payload"];
        let Some(expected) = case["expected"].as_str() else {
            continue;
        };
        let chart_type = chart_type(payload["chart_type"].as_str().unwrap());
        let mode = match payload["mode"].as_str().unwrap() {
            "table" => DoubleChartAspectGridType::Table,
            _ => DoubleChartAspectGridType::List,
        };
        let panel = &payload["panel"];
        let mut required = dual_required_width(DualWidthInputs {
            chart_type,
            mode,
            right_panel: payload["right_panel"].as_bool().unwrap(),
            union_rows: payload["union_rows"].as_u64().unwrap() as usize,
            aspect_count: payload["aspect_count"].as_u64().unwrap() as usize,
            canvas_height: payload["canvas_height"].as_f64().unwrap(),
            panel: RightPanelAspectParams {
                x_offset: panel["x_offset"].as_i64().unwrap(),
                y_offset: panel["y_offset"].as_i64().unwrap(),
                aspects_per_column: panel["aspects_per_column"].as_u64().unwrap() as usize,
                line_height: panel["line_height"].as_i64().unwrap(),
                column_width: panel["column_width"].as_i64().unwrap(),
            },
            main_radius: payload["main_radius"].as_f64().unwrap(),
        })
        .unwrap();
        let display: Vec<String> = string_list(&payload["display_names"]);
        for edge in house_comparison_extents(
            chart_type,
            payload["house"].as_bool().unwrap(),
            payload["cusp"].as_bool().unwrap(),
            payload["first_name"].as_str().unwrap(),
            payload["second_name"].as_str().unwrap(),
            &display,
            &Translator::default(),
        )
        .unwrap()
        {
            required = required.max((edge + DUAL_CANVAS_PADDING as f64) as i64);
        }
        assert_eq!(
            payload["required"].as_i64().unwrap(),
            required,
            "{name} required width"
        );
        check(name, &format!("required={required}"), expected);
    }
}

/// Synthetic subject carrying only the info-row inputs of a dump payload.
///
/// Houses are twelve 30° cusps and all points are empty: the info
/// sections never read them. Missing payload keys fall back to the
/// tropical/geocentric/Placidus defaults of the dump stubs.
fn info_subject(payload: &serde_json::Value) -> Subject {
    let cusp = |index: usize| {
        point_from_degree(
            index as f64 * 30.0,
            &format!(
                "{}_House",
                [
                    "First", "Second", "Third", "Fourth", "Fifth", "Sixth", "Seventh", "Eighth",
                    "Ninth", "Tenth", "Eleventh", "Twelfth"
                ][index]
            ),
            PointType::House,
        )
        .expect("cusp")
    };
    let ring = [
        cusp(0),
        cusp(1),
        cusp(2),
        cusp(3),
        cusp(4),
        cusp(5),
        cusp(6),
        cusp(7),
        cusp(8),
        cusp(9),
        cusp(10),
        cusp(11),
    ];
    let [
        first_house,
        second_house,
        third_house,
        fourth_house,
        fifth_house,
        sixth_house,
        seventh_house,
        eighth_house,
        ninth_house,
        tenth_house,
        eleventh_house,
        twelfth_house,
    ] = ring;
    let get = |key: &str| &payload[key];
    let str_or = |key: &str, default: &str| get(key).as_str().unwrap_or(default).to_owned();
    let lunar_phase = if get("lunar").is_null() {
        None
    } else {
        Some(LunarPhase {
            degrees_between_s_m: get("lunar")[0].as_f64().unwrap(),
            moon_phase: 7,
            moon_emoji: LunarPhaseEmoji::WaxingCrescent,
            moon_phase_name: match get("lunar")[1].as_str().unwrap() {
                "New Moon" => LunarPhaseName::NewMoon,
                "Waxing Crescent" => LunarPhaseName::WaxingCrescent,
                "First Quarter" => LunarPhaseName::FirstQuarter,
                "Waxing Gibbous" => LunarPhaseName::WaxingGibbous,
                "Full Moon" => LunarPhaseName::FullMoon,
                "Waning Gibbous" => LunarPhaseName::WaningGibbous,
                "Last Quarter" => LunarPhaseName::LastQuarter,
                "Waning Crescent" => LunarPhaseName::WaningCrescent,
                other => panic!("unknown phase {other}"),
            },
            major_phase: LunarPhaseName::FirstQuarter,
            stage: LunarPhaseStage::Waxing,
        })
    };
    let polar_house_fallbacks = if get("fallback").is_null() {
        vec![]
    } else {
        let fallback = &get("fallback");
        vec![PolarHouseFallback {
            strategy: "substitute_system".to_owned(),
            requested_house_system_identifier: str_or("houses_id", "P"),
            requested_house_system_name: None,
            used_house_system_identifier: fallback["used_house_system_identifier"]
                .as_str()
                .unwrap()
                .to_owned(),
            used_house_system_name: Some(
                fallback["used_house_system_name"]
                    .as_str()
                    .unwrap()
                    .to_owned(),
            ),
            latitude: 69.6,
            used_latitude: 69.6,
            threshold: None,
            obliquity: None,
            affects: vec!["house_cusps".to_owned()],
            message: "test fallback".to_owned(),
        }]
    };
    Subject {
        name: str_or("name", "?"),
        metadata: kerykeion_core::foundation::models::DatedMetadata {
            city: str_or("city", "?"),
            nation: str_or("nation", "?"),
            lng: get("lng").as_f64().unwrap(),
            lat: get("lat").as_f64().unwrap(),
            tz_str: "UTC".to_owned(),
            iso_formatted_local_datetime: str_or("iso_local", "?"),
            iso_formatted_utc_datetime: str_or("iso_utc", "?"),
            julian_day: 2451545.0,
            day_of_week: "Saturday".to_owned(),
            year: 2000,
            month: 1,
            day: 1,
            hour: 12,
            minute: 0,
        },
        altitude: None,
        zodiac_type: if get("zodiac").as_str().unwrap_or("Tropical") == "Sidereal" {
            ZodiacType::Sidereal
        } else {
            ZodiacType::Tropical
        },
        sidereal_mode: if get("sidereal").is_null() {
            None
        } else {
            Some(SiderealMode::parse(get("sidereal").as_str().unwrap()).expect("sidereal mode"))
        },
        houses_system_identifier: HouseSystem::from_code(
            str_or("houses_id", "P").chars().next().unwrap(),
        )
        .expect("house system"),
        houses_system_name: str_or("houses_name", "Placidus"),
        perspective_type: Perspective::parse(
            get("perspective").as_str().unwrap_or("Apparent Geocentric"),
        )
        .expect("perspective"),
        ayanamsa_value: get("ayanamsa").as_f64(),
        custom_ayanamsa_t0: None,
        custom_ayanamsa_ayan_t0: None,
        nakshatra_ayanamsa: None,
        nakshatra_ayanamsa_value: None,
        // The synthetic _subject fixture defaults to known day, unlike model ingress.
        is_diurnal: payload
            .get("is_diurnal")
            .map_or(Some(true), serde_json::Value::as_bool),
        sun: None,
        moon: None,
        mercury: None,
        venus: None,
        mars: None,
        jupiter: None,
        saturn: None,
        uranus: None,
        neptune: None,
        pluto: None,
        ascendant: None,
        descendant: None,
        medium_coeli: None,
        imum_coeli: None,
        chiron: None,
        earth: None,
        pholus: None,
        mean_lilith: None,
        true_lilith: None,
        interpolated_lilith: None,
        mean_priapus: None,
        true_priapus: None,
        interpolated_perigee: None,
        white_moon: None,
        ceres: None,
        pallas: None,
        juno: None,
        vesta: None,
        eris: None,
        sedna: None,
        haumea: None,
        makemake: None,
        ixion: None,
        orcus: None,
        quaoar: None,
        cupido: None,
        hades: None,
        zeus: None,
        kronos: None,
        apollon: None,
        admetos: None,
        vulkanus: None,
        poseidon: None,
        fixed_stars: vec![],
        active_midpoints: Vec::new(),
        pars_fortunae: None,
        pars_spiritus: None,
        pars_amoris: None,
        pars_fidei: None,
        vertex: None,
        anti_vertex: None,
        first_house,
        second_house,
        third_house,
        fourth_house,
        fifth_house,
        sixth_house,
        seventh_house,
        eighth_house,
        ninth_house,
        tenth_house,
        eleventh_house,
        twelfth_house,
        mean_north_lunar_node: None,
        true_north_lunar_node: None,
        mean_south_lunar_node: None,
        true_south_lunar_node: None,
        houses_names_list: HouseName::ORDERED.to_vec(),
        active_points: vec![],
        ephemeris_warnings: vec![],
        polar_house_fallbacks,
        coincident_house_cusps: vec![],
        lunar_phase,
        gauquelin_sector_cusps: None,
        nutation: None,
    }
}

fn info_options(payload: &serde_json::Value) -> InfoOptions {
    InfoOptions {
        show_diurnality: payload["show_diurnality"].as_bool().unwrap(),
        show_relationship_score: payload["show_relationship_score"].as_bool().unwrap(),
        show_polar_fallback_note: payload["show_polar_fallback_note"].as_bool().unwrap(),
        show_ayanamsa_value: payload["show_ayanamsa_value"].as_bool().unwrap(),
    }
}

#[test]
fn dual_info_sections_match_python() {
    for case in reference_cases() {
        if case["kind"].as_str() != Some("info") {
            continue;
        }
        let name = case["name"].as_str().unwrap_or("?").to_owned();
        let payload = &case["payload"];
        let expected = &case["expected"];
        let options = info_options(&payload["options"]);
        let first = info_subject(&payload["first"]);
        let second = info_subject(&payload["second"]);
        let score = payload.get("score").and_then(|score| {
            if score.is_null() {
                None
            } else {
                Some(RelationshipScore {
                    v2: None,
                    score_value: serde_json::from_value(score["score_value"].clone()).unwrap(),
                    score_description: match score["score_description"].as_str().unwrap() {
                        "Minimal" => RelationshipScoreDescription::Minimal,
                        "Medium" => RelationshipScoreDescription::Medium,
                        "Important" => RelationshipScoreDescription::Important,
                        "Very Important" => RelationshipScoreDescription::VeryImportant,
                        "Exceptional" => RelationshipScoreDescription::Exceptional,
                        "Rare Exceptional" => RelationshipScoreDescription::RareExceptional,
                        other => panic!("unknown band {other}"),
                    },
                    is_destiny_sign: false,
                    aspects: vec![],
                    score_breakdown: vec![],
                    subjects: vec![],
                })
            }
        });
        let rows = match payload["renderer"].as_str().unwrap() {
            "TransitChartRenderer" => {
                transit_info_sections(&first, &second, &options, &Translator::default()).unwrap()
            }
            "ProgressionChartRenderer" => {
                progression_info_sections(&first, &second, &options, &Translator::default())
                    .unwrap()
            }
            "DualReturnChartRenderer" => {
                let return_type = payload
                    .get("return_type")
                    .and_then(|kind| kind.as_str())
                    .map(|kind| ReturnType::parse(kind).expect("parse return type"));
                dual_return_info_sections(
                    &first,
                    &second,
                    return_type,
                    &options,
                    &Translator::default(),
                )
                .unwrap()
            }
            "SynastryChartRenderer" => synastry_info_sections(
                &first,
                &second,
                score.as_ref(),
                &options,
                &Translator::default(),
            )
            .unwrap(),
            other => panic!("{name}: unknown renderer {other}"),
        };
        for (index, row) in rows.top.iter().enumerate() {
            let want = expected["top"][index].as_str().unwrap();
            assert_eq!(row, want, "{name} top_left_{index}");
        }
        for (index, row) in rows.bottom.iter().enumerate() {
            let want = expected["bottom"][index].as_str().unwrap();
            assert_eq!(row, want, "{name} bottom_left_{index}");
        }
    }
}

#[test]
fn dual_return_titles_match_python() {
    for case in reference_cases() {
        if case["kind"].as_str() != Some("title") {
            continue;
        }
        let name = case["name"].as_str().unwrap_or("?");
        let payload = &case["payload"];
        let expected = case["expected"].as_str().expect("expected title");
        let return_type = payload
            .get("return_type")
            .and_then(|kind| kind.as_str())
            .map(|kind| ReturnType::parse(kind).expect("parse return type"));
        let actual = dual_return_chart_title(
            payload["first_name"].as_str().unwrap(),
            payload["second_iso"].as_str().unwrap(),
            return_type,
            &Translator::default(),
        );
        assert_eq!(actual, expected, "{name} title");
    }
}

#[test]
fn info_builder_lunar_prefix_matches_python() {
    for case in reference_cases() {
        if case["kind"].as_str() != Some("info_builder") {
            continue;
        }
        let name = case["name"].as_str().unwrap_or("?");
        let payload = &case["payload"];
        let expected = case["expected"]["row"].as_str().expect("expected row");
        let phase = LunarPhase {
            degrees_between_s_m: payload["lunar"]["degrees"].as_f64().unwrap(),
            moon_phase: 7,
            moon_emoji: LunarPhaseEmoji::WaxingCrescent,
            moon_phase_name: LunarPhaseName::WaxingCrescent,
            major_phase: LunarPhaseName::FirstQuarter,
            stage: LunarPhaseStage::Waxing,
        };
        let actual = lunar_phase_info(
            Some(&phase),
            payload["prefix"].as_str().unwrap(),
            Some(5),
            &Translator::default(),
        )
        .unwrap();
        check(name, &actual, expected);
    }
}
