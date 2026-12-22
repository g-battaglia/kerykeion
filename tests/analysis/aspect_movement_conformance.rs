//! Byte-exact aspect dashes controlled by `show_aspect_movement`.
//!
//! Rebuilds the owned synthetic inputs in
//! `validation/references/reference-aspect-movement/cases.json` (dumped from the pinned
//! Kerykeion 6.0.3 `utils.draw_aspect_line` and
//! `draw_modern._draw_aspect_core` helpers, no backend). The classic emitter
//! re-renders byte-exact with zero allowances; the modern core line matches
//! the pin's `stroke-dasharray` attribute value and the separating-only
//! condition structurally on both wheel shapes. Both horoscope entry points
//! take the flag in pin order (after `show_motion_state`) and forward it to
//! the core.

use kerykeion_core::analysis::aspects::{Aspect, AspectMovement};
use kerykeion_core::foundation::angles::point_from_degree;
use kerykeion_core::foundation::models::ChartPoint;
use kerykeion_core::foundation::points::PointType;
use kerykeion_core::rendering::charts::{
    ClassicAspectLineLayout, GlyphSize, SEPARATING_DASH_ARRAY, SEPARATING_DASH_ARRAY_SCALED,
    draw_aspect_line, draw_modern_dual_horoscope, draw_modern_horoscope,
};
use kerykeion_core::subjects::chart_data::ChartType;
use std::collections::HashMap;

fn fixture() -> serde_json::Value {
    let text =
        std::fs::read_to_string("validation/references/reference-aspect-movement/cases.json")
            .expect("reference fixture");
    serde_json::from_str(&text).expect("valid JSON")
}

fn movement(name: &str) -> AspectMovement {
    match name {
        "Separating" => AspectMovement::Separating,
        "Applying" => AspectMovement::Applying,
        "Static" => AspectMovement::Static,
        other => panic!("unknown movement {other}"),
    }
}

fn classic_aspect(case: &serde_json::Value) -> Aspect {
    let aspect = &case["inputs"]["aspect"];
    Aspect {
        p1_name: aspect["p1_name"].as_str().expect("p1").to_owned(),
        p1_owner: aspect["p1_owner"].as_str().expect("owner").to_owned(),
        p1_abs_pos: aspect["p1_abs_pos"].as_f64().expect("pos"),
        p2_name: aspect["p2_name"].as_str().expect("p2").to_owned(),
        p2_owner: aspect["p2_owner"].as_str().expect("owner").to_owned(),
        p2_abs_pos: aspect["p2_abs_pos"].as_f64().expect("pos"),
        aspect: aspect["aspect"].as_str().expect("name").to_owned(),
        orbit: aspect["orbit"].as_f64().expect("orb"),
        aspect_degrees: aspect["aspect_degrees"].as_i64().expect("degrees"),
        diff: aspect["diff"].as_f64().expect("diff"),
        p1: aspect["p1"].as_i64().expect("p1 id"),
        p2: aspect["p2"].as_i64().expect("p2 id"),
        p1_speed: 0.0,
        p2_speed: 0.0,
        aspect_movement: movement(aspect["aspect_movement"].as_str().expect("movement")),
    }
}

#[test]
fn separator_constants_match_pin() {
    assert_eq!(SEPARATING_DASH_ARRAY, "5 3.2");
    assert_eq!(SEPARATING_DASH_ARRAY_SCALED, "1.5 1");
}

#[test]
fn classic_emitter_matches_reference() {
    let fixture = fixture();
    for name in [
        "classic_separating_off",
        "classic_separating_on",
        "classic_applying_off",
        "classic_applying_on",
        "classic_static_off",
        "classic_static_on",
    ] {
        let case = &fixture["cases"][name];
        let inputs = &case["inputs"];
        let aspect = classic_aspect(case);
        let rendered = draw_aspect_line(
            &aspect,
            inputs["color"].as_str().expect("color"),
            ClassicAspectLineLayout {
                radius: inputs["r"].as_f64().expect("r"),
                aspect_ring: inputs["ar"].as_f64().expect("ar"),
                seventh_house_degree_ut: inputs["seventh"].as_f64().expect("seventh"),
                show_aspect_icons: true,
                show_aspect_movement: case["movement_flag"].as_bool().expect("flag"),
            },
            &mut Vec::new(),
        )
        .unwrap();
        assert_eq!(
            rendered,
            case["svg"].as_str().expect("svg"),
            "byte-exact {name}"
        );
    }
}

fn modern_aspects(case: &serde_json::Value) -> Vec<Aspect> {
    case["inputs"]["aspects"]
        .as_array()
        .expect("aspects")
        .iter()
        .map(|entry| Aspect {
            p1_name: entry["p1_name"].as_str().expect("p1").to_owned(),
            p1_owner: "first".to_owned(),
            p1_abs_pos: entry["p1_abs_pos"].as_f64().expect("pos"),
            p2_name: entry["p2_name"].as_str().expect("p2").to_owned(),
            p2_owner: "first".to_owned(),
            p2_abs_pos: entry["p2_abs_pos"].as_f64().expect("pos"),
            aspect: entry["aspect"].as_str().expect("name").to_owned(),
            orbit: 0.5,
            aspect_degrees: 0,
            diff: 1.5,
            p1: 0,
            p2: 2,
            p1_speed: 0.0,
            p2_speed: 0.0,
            aspect_movement: movement(entry["aspect_movement"].as_str().expect("movement")),
        })
        .collect()
}

fn modern_name_inks(case: &serde_json::Value) -> HashMap<String, String> {
    // The horoscope entry points resolve ink per aspect name, like the
    // pin's `color_map` over the drawer settings.
    let mut inks = HashMap::new();
    for entry in case["inputs"]["settings"]
        .as_array()
        .expect("settings")
        .iter()
    {
        inks.insert(
            entry["name"].as_str().expect("name").to_owned(),
            entry["color"].as_str().expect("color").to_owned(),
        );
    }
    inks
}

fn horoscope_pair(flag: bool) -> (String, String) {
    let fixture = fixture();
    let case = &fixture["cases"]["modern_on"];
    let aspects = modern_aspects(case);
    let inks = modern_name_inks(case);
    let seventh = case["inputs"]["seventh"].as_f64().expect("seventh");
    let points: Vec<&ChartPoint> = Vec::new();
    let houses: Vec<ChartPoint> = (0..12)
        .map(|house| {
            point_from_degree(
                house as f64 * 30.0,
                &format!("Test_House_{}", house + 1),
                PointType::House,
            )
            .expect("house point")
        })
        .collect();
    let house_refs: Vec<&ChartPoint> = houses.iter().collect();
    let single = draw_modern_horoscope(
        &points,
        &house_refs,
        &aspects,
        kerykeion_core::rendering::charts::ModernWheelLayout {
            seventh,
            ring: false,
            motion: false,
            movement: flag,
            glyph_size: GlyphSize::Medium,
        },
        kerykeion_core::rendering::charts::ModernWheelPalette {
            points: &HashMap::new(),
            aspects: &inks,
            fallback: "#000",
        },
        false,
        None,
    )
    .unwrap();
    let dual = draw_modern_dual_horoscope(
        &points,
        &points,
        &house_refs,
        &aspects,
        kerykeion_core::rendering::charts::ModernWheelLayout {
            seventh,
            ring: false,
            motion: false,
            movement: flag,
            glyph_size: GlyphSize::Medium,
        },
        kerykeion_core::rendering::charts::ModernWheelPalette {
            points: &HashMap::new(),
            aspects: &inks,
            fallback: "#000",
        },
        ChartType::Transit,
    )
    .unwrap();
    (single, dual)
}

#[test]
fn modern_dash_value_and_condition_match_reference() {
    let fixture = fixture();
    // The pin dashes exactly the separating line with the scaled pattern.
    let pin_on = fixture["cases"]["modern_on"]["svg"].as_str().expect("svg");
    assert_eq!(pin_on.matches(" stroke-dasharray=\"1.5 1\"").count(), 1);
    let pin_off = fixture["cases"]["modern_off"]["svg"].as_str().expect("svg");
    assert!(!pin_off.contains("stroke-dasharray"));
    // The port carries the pin's `stroke-dasharray` attribute value, on
    // the same separating-only condition, on both wheel shapes.
    let (single_off, dual_off) = horoscope_pair(false);
    for wheel in [&single_off, &dual_off] {
        // The complete wheel includes three dashed ruler circles regardless
        // of aspect movement. The movement option controls line elements.
        assert_eq!(wheel.matches("stroke-dasharray").count(), 3);
        assert!(
            wheel
                .split("<line ")
                .skip(1)
                .all(|tail| { !tail.split('>').next().unwrap().contains("stroke-dasharray") })
        );
    }
    let (single_on, dual_on) = horoscope_pair(true);
    assert_eq!(
        single_on.matches(" stroke-dasharray=\"1.5 1\"").count(),
        1,
        "only the separating core line dashes"
    );
    assert_eq!(
        dual_on.matches(" stroke-dasharray=\"1.5 1\"").count(),
        1,
        "only the separating core line dashes"
    );
}

#[test]
fn aspect_wide_integer_survives_icon_collision_and_color_lookup() {
    let document = serde_json::json!({
        "p1_name":"First", "p1_owner":"Owned", "p1_abs_pos":0.0,
        "p2_name":"Second", "p2_owner":"Owned", "p2_abs_pos":10.0,
        "aspect":"owned", "orbit":0.0, "aspect_degrees":i64::MAX,
        "diff":10.0, "p1":i64::MIN, "p2":i64::MAX, "aspect_movement":"Static"
    });
    let aspect: Aspect =
        serde_json::from_value(document.clone()).expect("full native integer model");
    let encoded = serde_json::to_value(&aspect).unwrap();
    assert_eq!(encoded["aspect_degrees"], serde_json::json!(i64::MAX));
    assert_eq!(encoded["p1"], serde_json::json!(i64::MIN));
    assert_eq!(encoded["p2"], serde_json::json!(i64::MAX));
    assert_eq!(aspect.p1_speed, 0.0);
    assert_eq!(aspect.p2_speed, 0.0);
    let mut positions = Vec::new();
    let layout = ClassicAspectLineLayout {
        radius: 200.0,
        aspect_ring: 50.0,
        seventh_house_degree_ut: 0.0,
        show_aspect_icons: true,
        show_aspect_movement: false,
    };
    let first = draw_aspect_line(&aspect, "owned", layout, &mut positions).unwrap();
    assert!(first.contains(&format!("#orb{}", i64::MAX)));
    assert_eq!(positions.len(), 1);
    assert_eq!(positions[0].2.to_string(), i64::MAX.to_string());
    let second = draw_aspect_line(&aspect, "owned", layout, &mut positions).unwrap();
    assert!(!second.contains("xlink:href=\"#orb"));
    assert_eq!(positions.len(), 1);
    let mut other_document = document;
    other_document["aspect_degrees"] = serde_json::json!(i64::MIN);
    let other: Aspect = serde_json::from_value(other_document).unwrap();
    draw_aspect_line(&other, "owned", layout, &mut positions).unwrap();
    assert_eq!(positions.len(), 2);
    assert_eq!(positions[1].2.to_string(), i64::MIN.to_string());
    // Existing i32 color keys cannot match this degree; existing fallback wins.
    let colors = HashMap::from([(0_i32, "unused".to_owned())]);
    let rendered = kerykeion_core::rendering::charts::draw_all_aspect_lines(
        &[aspect],
        &colors,
        "owned-fallback",
        layout,
    )
    .unwrap();
    assert!(rendered.contains("owned-fallback"));
}
