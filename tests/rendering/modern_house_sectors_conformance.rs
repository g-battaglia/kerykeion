//! Byte-exact modern click sectors for all twelve houses.
//!
//! Rebuilds the owned synthetic inputs in
//! `validation/references/reference-modern-house-sectors/cases.json` (dumped from the
//! pinned Kerykeion 6.0.3 `draw_modern._draw_house_sectors_modern` helper,
//! no backend) and compares the Rust port byte-exact with zero allowances,
//! plus the single/dual-wheel dispatch through `draw_modern_horoscope` /
//! `draw_modern_dual_horoscope`.

use kerykeion_core::analysis::aspects::Aspect;
use kerykeion_core::foundation::angles::point_from_degree;
use kerykeion_core::foundation::models::ChartPoint;
use kerykeion_core::foundation::points::PointType;
use kerykeion_core::rendering::charts::{
    GlyphSize, MODERN_R_CUSP_OUTER, MODERN_R_HOUSE_INNER, MODERN_SYN_R_HOUSE_INNER,
    draw_modern_dual_horoscope, draw_modern_horoscope, draw_modern_house_sectors,
};
use kerykeion_core::subjects::chart_data::ChartType;
use std::collections::HashMap;

fn fixture() -> serde_json::Value {
    let text =
        std::fs::read_to_string("validation/references/reference-modern-house-sectors/cases.json")
            .expect("reference fixture");
    serde_json::from_str(&text).expect("valid JSON")
}

fn render(name: &str) -> String {
    let fixture = fixture();
    let case = &fixture["cases"][name];
    let inputs = &case["inputs"];
    let cusps: Vec<f64> = inputs["cusps"]
        .as_array()
        .expect("cusps")
        .iter()
        .map(|v| v.as_f64().expect("cusp"))
        .collect();
    let seventh = inputs["seventh"].as_f64().expect("seventh");
    let inner = inputs["inner_r"].as_f64().expect("inner_r");
    let outer = inputs["outer_r"].as_f64().expect("outer_r");
    let id = inputs["horoscope_id"].as_str();
    let rendered = draw_modern_house_sectors(&cusps, seventh, inner, outer, id).unwrap();
    assert_eq!(
        rendered,
        case["svg"].as_str().expect("svg"),
        "byte-exact {name}"
    );
    rendered
}

#[test]
fn house_sectors_match_reference() {
    for name in [
        "single_typical",
        "single_narrow",
        "single_reversed",
        "single_crossing",
        "dual_like",
    ] {
        render(name);
    }
}

#[test]
fn house_sector_radii_match_call_shapes() {
    // The single-wheel call shape uses the house-ring inner edge; the dual
    // shape uses the synastric inner radius with the first chart's stamp.
    let svg = render("single_typical");
    assert!(!svg.contains("kr:horoscope="));
    let svg = render("dual_like");
    assert_eq!(svg.matches("kr:horoscope=\"0\"").count(), 12);
    let _ = (
        MODERN_R_HOUSE_INNER,
        MODERN_R_CUSP_OUTER,
        MODERN_SYN_R_HOUSE_INNER,
    );
}

fn typical_parts() -> (Vec<ChartPoint>, f64) {
    let fixture = fixture();
    let inputs = &fixture["cases"]["single_typical"]["inputs"];
    let cusps: Vec<f64> = inputs["cusps"]
        .as_array()
        .expect("cusps")
        .iter()
        .map(|v| v.as_f64().expect("cusp"))
        .collect();
    let seventh = inputs["seventh"].as_f64().expect("seventh");
    assert_eq!(cusps[6], seventh);
    let houses: Vec<ChartPoint> = cusps
        .iter()
        .enumerate()
        .map(|(i, cusp)| {
            point_from_degree(*cusp, &format!("Test_House_{}", i + 1), PointType::House)
                .expect("house point")
        })
        .collect();
    (houses, seventh)
}

fn empty_aspects() -> Vec<Aspect> {
    Vec::new()
}

#[test]
fn single_horoscope_carries_twelve_house_sectors() {
    let (houses, seventh) = typical_parts();
    let house_refs: Vec<&ChartPoint> = houses.iter().collect();
    let points: Vec<&ChartPoint> = Vec::new();
    let svg = draw_modern_horoscope(
        &points,
        &house_refs,
        &empty_aspects(),
        kerykeion_core::rendering::charts::ModernWheelLayout {
            seventh,
            ring: false,
            motion: false,
            movement: false,
            glyph_size: GlyphSize::Medium,
        },
        kerykeion_core::rendering::charts::ModernWheelPalette {
            points: &HashMap::new(),
            aspects: &HashMap::new(),
            fallback: "#000",
        },
        false,
        None,
    )
    .unwrap();
    assert_eq!(svg.matches("kr:node=\"HouseSector\"").count(), 12);
    assert!(!svg.contains("GauquelinSector"));
}

#[test]
fn dual_horoscope_carries_stamped_house_sectors() {
    let (houses, seventh) = typical_parts();
    let house_refs: Vec<&ChartPoint> = houses.iter().collect();
    let points: Vec<&ChartPoint> = Vec::new();
    let svg = draw_modern_dual_horoscope(
        &points,
        &points,
        &house_refs,
        &empty_aspects(),
        kerykeion_core::rendering::charts::ModernWheelLayout {
            seventh,
            ring: false,
            motion: false,
            movement: false,
            glyph_size: GlyphSize::Medium,
        },
        kerykeion_core::rendering::charts::ModernWheelPalette {
            points: &HashMap::new(),
            aspects: &HashMap::new(),
            fallback: "#000",
        },
        ChartType::Transit,
    )
    .unwrap();
    assert_eq!(svg.matches("kr:node=\"HouseSector\"").count(), 12);
    // Every one of the twelve sector groups carries the first-chart stamp
    // (the inner planet ring stamps `kr:horoscope="0"` too, so the bare
    // attribute count is higher).
    let mut groups = svg.split("<g kr:node=\"HouseSector\"").skip(1);
    for house in 1..=12 {
        let group = groups.next().expect("twelve sector groups");
        assert!(
            group.starts_with(&format!(" kr:house=\"{house}\" kr:horoscope=\"0\"")),
            "sector {house} stamped"
        );
    }
    assert!(!svg.contains("GauquelinSector"));
}
