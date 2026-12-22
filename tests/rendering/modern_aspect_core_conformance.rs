//! Byte-exact conformance for the modern aspect core.
//!
//! Replays the pinned-Python `_draw_aspect_core` reference
//! (`validation/references/reference-modern-aspect-core/cases.json`, dumped from the
//! read-only Kerykeion 6.0.3 checkout by
//! `tools/reference/dump_modern_aspect_core_reference.py` on hand-built synthetic
//! aspect dicts — no backend, no network) through
//! [`kerykeion_core::rendering::charts::draw_modern_aspect_core`]: zero allowances.
//!
//! Chords compute on the wheel circle,
//! map into the centred `0.37` local frame, and each aspect group carries
//! the `translate(50.0 50.0) scale(0.37) translate(-50.0 -50.0)` transform,
//! so the core renders on the central disk instead of drifting toward the
//! SVG origin.

use std::collections::{BTreeMap, HashMap};

use kerykeion_core::analysis::aspects::{Aspect, AspectMovement};
use kerykeion_core::foundation::angles::point_from_degree;
use kerykeion_core::foundation::models::ChartPoint;
use kerykeion_core::foundation::points::PointType;
use kerykeion_core::rendering::aspect_grids::AspectListError;
use kerykeion_core::rendering::charts::{
    ModernAspect, ModernAspectSetting, ModernAspectValue, draw_modern_aspect_core,
    draw_modern_dual_parts, draw_modern_single_parts,
};
use serde::Deserialize;

const ASPECT_CORE_FIXTURE: &str = "validation/references/reference-modern-aspect-core/cases.json";

#[derive(Debug, Deserialize)]
struct AspectRow {
    aspect: String,
    p1_name: String,
    p2_name: String,
    p1_abs_pos: f64,
    p2_abs_pos: f64,
    orbit: f64,
    aspect_degrees: i32,
    diff: f64,
    aspect_movement: AspectMovement,
}

#[derive(Debug, Deserialize)]
struct SettingRow {
    name: String,
    color: String,
}

#[derive(Debug, Deserialize)]
struct Inputs<A, S> {
    aspects: Vec<A>,
    settings: Vec<S>,
    seventh: f64,
    core_radius: f64,
    show_aspect_movement: bool,
}

#[derive(Debug, Deserialize)]
struct Case<A, S> {
    inputs: Inputs<A, S>,
    expected: String,
}

fn aspect_from(row: &AspectRow) -> Aspect {
    Aspect {
        p1_name: row.p1_name.clone(),
        p1_owner: String::new(),
        p1_abs_pos: row.p1_abs_pos,
        p2_name: row.p2_name.clone(),
        p2_owner: String::new(),
        p2_abs_pos: row.p2_abs_pos,
        aspect: row.aspect.clone(),
        orbit: row.orbit,
        aspect_degrees: i64::from(row.aspect_degrees),
        diff: row.diff,
        p1: 0,
        p2: 0,
        p1_speed: 0.0,
        p2_speed: 0.0,
        aspect_movement: row.aspect_movement,
    }
}

#[test]
fn modern_aspect_core_matches_pin_byte_exact() {
    let text = std::fs::read_to_string(ASPECT_CORE_FIXTURE)
        .expect("aspect-core reference fixture must exist");
    let cases: HashMap<String, Case<AspectRow, SettingRow>> =
        serde_json::from_str(&text).expect("aspect-core fixture must deserialize");
    assert_eq!(cases.len(), 6, "fixture must hold all six dumped cases");
    let mut names: Vec<&String> = cases.keys().collect();
    names.sort();
    assert_eq!(
        names,
        [
            "basic",
            "collision",
            "escaped",
            "movement_on",
            "syn",
            "unknown_skipped"
        ],
        "fixture case set must be complete",
    );
    for name in names {
        let case = &cases[name];
        let aspects: Vec<Aspect> = case.inputs.aspects.iter().map(aspect_from).collect();
        let inks: HashMap<String, String> = case
            .inputs
            .settings
            .iter()
            .map(|setting| (setting.name.clone(), setting.color.clone()))
            .collect();
        let rendered = draw_modern_aspect_core(
            &aspects,
            &inks,
            case.inputs.seventh,
            case.inputs.core_radius,
            case.inputs.show_aspect_movement,
        )
        .unwrap();
        assert_eq!(
            rendered, case.expected,
            "aspect-core case '{name}' must match the pin byte-exact"
        );
    }
}

const ASPECT_CORE_START: &str = "<g kr:node=\"AspectCore\">\n";
const DEFAULT_INK: &str = "var(--kerykeion-modern-stroke, #b0b0bf)";

fn regular_houses() -> Vec<ChartPoint> {
    (0..12)
        .map(|i| point_from_degree(f64::from(i) * 30.0, "First_House", PointType::House).unwrap())
        .collect()
}

fn draw_supplied_parts(
    dual: bool,
    houses: &[&ChartPoint],
    aspects: &[ModernAspect],
    settings: &[ModernAspectSetting],
    seventh: f64,
    movement: bool,
    glyph_size: &str,
) -> Result<String, AspectListError> {
    if dual {
        draw_modern_dual_parts(
            &[],
            houses,
            &[],
            aspects,
            kerykeion_core::rendering::charts::ModernWheelLayout {
                seventh,
                ring: false,
                motion: false,
                movement,
                glyph_size,
            },
            kerykeion_core::rendering::charts::ModernWheelSettings {
                points: &[],
                aspects: settings,
            },
            "Synastry",
        )
    } else {
        draw_modern_single_parts(
            &[],
            houses,
            aspects,
            kerykeion_core::rendering::charts::ModernWheelLayout {
                seventh,
                ring: false,
                motion: false,
                movement,
                glyph_size,
            },
            kerykeion_core::rendering::charts::ModernWheelSettings {
                points: &[],
                aspects: settings,
            },
            false,
            None,
        )
    }
}

// Background is disabled in both calls, so only the wheel's closing tag follows
// the last aspect section. Keep all bytes inside that section for the oracle.
fn aspect_core_body(wheel: &str) -> &str {
    wheel
        .split_once(ASPECT_CORE_START)
        .unwrap()
        .1
        .strip_suffix("</g>\n")
        .unwrap()
}

#[test]
fn supplied_modern_parts_match_pinned_aspect_sections_byte_exact() {
    let fixture = std::fs::read_to_string(ASPECT_CORE_FIXTURE).unwrap();
    let cases: BTreeMap<String, Case<ModernAspect, ModernAspectSetting>> =
        serde_json::from_str(&fixture).unwrap();
    assert_eq!(cases.len(), 6);
    let houses = regular_houses();
    let houses: Vec<_> = houses.iter().collect();
    for (name, case) in cases {
        let dual = match case.inputs.core_radius {
            19.5 => false,
            12.5 => true,
            radius => panic!("unexpected aspect radius {radius} in {name}"),
        };
        let wheel = draw_supplied_parts(
            dual,
            &houses,
            &case.inputs.aspects,
            &case.inputs.settings,
            case.inputs.seventh,
            case.inputs.show_aspect_movement,
            "medium",
        )
        .unwrap();
        assert_eq!(
            aspect_core_body(&wheel),
            case.expected.strip_prefix(ASPECT_CORE_START).unwrap(),
            "supplied aspect section of {name}"
        );
    }
}

#[test]
fn supplied_modern_aspects_retain_scalar_spelling_and_distinguish_missing_ink() {
    use ModernAspectValue::{Boolean, Float, Integer, None as Null, Text};

    let aspects: Vec<ModernAspect> = serde_json::from_str(
        r#"[
            {"aspect":"trine","p1_abs_pos":1,"p2_abs_pos":0.0,"orbit":2,"aspect_degrees":120,
                "diff":-0.0,"aspect_movement":"Separating"},
            {"aspect":"trine","p1_abs_pos":true,"p2_abs_pos":false,"orbit":2.0},
            {"aspect":"trine","orbit":"note"},
            {"aspect":"trine","orbit":true},
            {"aspect":"trine","orbit":false},
            {"aspect":"trine","orbit":null},
            {"aspect":"trine"},
            {"aspect":"square","orbit":8},
            {"aspect":"sextile","orbit":42},
            {"aspect":"unconfigured","orbit":43}
        ]"#,
    )
    .unwrap();
    assert!(matches!(aspects[0].orbit, Integer(2)));
    assert!(matches!(aspects[1].orbit, Float(value) if value.to_bits() == 2.0_f64.to_bits()));
    assert!(matches!(&aspects[2].orbit, Text(value) if value == "note"));
    assert!(matches!(aspects[3].orbit, Boolean(true)));
    assert!(matches!(aspects[4].orbit, Boolean(false)));
    assert!(matches!(aspects[5].orbit, Null));
    assert!(matches!(&aspects[6].orbit, Text(value) if value.is_empty()));
    assert!(matches!(aspects[6].p1_abs_pos, Integer(0)));
    assert!(matches!(aspects[6].p2_abs_pos, Integer(0)));

    let settings: Vec<ModernAspectSetting> = serde_json::from_str(
        r##"[{"name":"trine"},{"name":"square","color":"#123456"},{"name":"sextile","color":null}]"##,
    )
    .unwrap();
    assert_eq!(settings[0].color.as_deref(), Some(DEFAULT_INK));
    assert_eq!(settings[1].color.as_deref(), Some("#123456"));
    assert!(settings[2].color.is_none());

    let houses = regular_houses();
    let houses: Vec<_> = houses.iter().collect();
    for dual in [false, true] {
        let wheel = draw_supplied_parts(dual, &houses, &aspects, &settings, 180.0, false, "medium")
            .unwrap();
        let section = aspect_core_body(&wheel);
        let rows: Vec<_> = section
            .lines()
            .filter(|line| line.starts_with("<g kr:node=\"Aspect\" "))
            .collect();
        let orbs: Vec<_> = rows
            .iter()
            .map(|line| {
                line.split_once("kr:orb=\"")
                    .unwrap()
                    .1
                    .split_once('"')
                    .unwrap()
                    .0
            })
            .collect();
        assert_eq!(orbs, ["2", "2.0", "note", "True", "False", "None", "", "8"]);
        assert!(rows[0].contains(concat!(
            r#"kr:orb="2" kr:aspectdegrees="120" "#,
            r#"kr:planetsdiff="-0.0" kr:aspectmovement="Separating""#
        )));
        assert!(
            rows[0].contains(r#"kr:tooriginaldegrees="1" kr:from="" kr:fromoriginaldegrees="0.0""#)
        );
        assert!(rows[1].contains(concat!(
            r#"kr:tooriginaldegrees="True" kr:from="" "#,
            r#"kr:fromoriginaldegrees="False""#
        )));
        assert!(rows[6].contains(concat!(
            r#"kr:tooriginaldegrees="0" kr:from="" kr:fromoriginaldegrees="0" "#,
            r#"kr:orb="" kr:aspectdegrees="" kr:planetsdiff="" kr:aspectmovement="""#
        )));
        let lines: Vec<_> = section
            .lines()
            .filter(|line| line.starts_with("  <line "))
            .collect();
        assert_eq!(lines.len(), 8);
        assert_eq!(
            lines[0], lines[1],
            "boolean and numeric endpoint coordinates"
        );
        assert!(lines[0].ends_with(
            r#"stroke="var(--kerykeion-modern-stroke, #b0b0bf)" stroke-width="0.32"/>"#
        ));
        assert!(lines[7].ends_with(r##"stroke="#123456" stroke-width="0.32"/>"##));
    }
}

#[test]
fn supplied_modern_parts_validate_endpoints_after_ink_selection() {
    let houses = regular_houses();
    let houses: Vec<_> = houses.iter().collect();
    let settings = [ModernAspectSetting {
        name: "trine".into(),
        color: Some("#123456".into()),
    }];
    let null_ink = [ModernAspectSetting {
        name: "trine".into(),
        color: None,
    }];
    let empty_ink = [ModernAspectSetting {
        name: "trine".into(),
        color: Some(String::new()),
    }];
    for dual in [false, true] {
        for input in [
            r#"{"aspect":"trine","p1_abs_pos":"1.0","p2_abs_pos":0}"#,
            r#"{"aspect":"trine","p1_abs_pos":1,"p2_abs_pos":null}"#,
        ] {
            let aspects: [ModernAspect; 1] = [serde_json::from_str(input).unwrap()];
            for disabled in [&[][..], null_ink.as_slice(), empty_ink.as_slice()] {
                let empty =
                    draw_supplied_parts(dual, &houses, &[], disabled, 180.0, false, "medium")
                        .unwrap();
                assert_eq!(
                    draw_supplied_parts(dual, &houses, &aspects, disabled, 180.0, false, "medium")
                        .unwrap(),
                    empty
                );
            }
            assert_eq!(
                draw_supplied_parts(dual, &houses, &aspects, &settings, 180.0, false, "medium")
                    .unwrap_err(),
                AspectListError::Value("modern aspect endpoints must be numeric")
            );
            assert_eq!(
                draw_supplied_parts(dual, &houses, &aspects, &settings, 180.0, false, "wide")
                    .unwrap_err(),
                AspectListError::TemplateKey("wide".into())
            );
        }
    }
}
