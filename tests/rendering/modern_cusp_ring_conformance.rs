//! Modern cusp-reading ring byte-exact.
//!
//! Rebuilds the owned synthetic house models in
//! `validation/references/reference-modern-cusp-ring/cases.json` (dumped from the
//! pinned Kerykeion 6.0.3 `draw_modern._draw_cusp_ring` helper, no backend)
//! and compares the Rust port byte-exact with zero allowances: the annulus
//! background, the twelve `Cusp` reading groups (`[minutes'][sign][degrees]`
//! spread, shrink-fit scale, staggered lanes, upper/lower-half layouts,
//! `kr:horoscope` stamp) and the intercepted-sign pass.

use kerykeion_core::foundation::angles::point_from_degree;
use kerykeion_core::foundation::models::ChartPoint;
use kerykeion_core::foundation::points::PointType;
use kerykeion_core::rendering::charts::draw_modern_cusp_ring;

fn fixture() -> serde_json::Value {
    let text =
        std::fs::read_to_string("validation/references/reference-modern-cusp-ring/cases.json")
            .expect("reference fixture");
    serde_json::from_str(&text).expect("valid JSON")
}

fn render(name: &str) -> String {
    let fixture = fixture();
    let case = &fixture["cases"][name];
    let inputs = &case["inputs"];
    let houses: Vec<ChartPoint> = inputs["houses"]
        .as_array()
        .expect("houses")
        .iter()
        .map(|house| {
            point_from_degree(
                house["abs_pos"].as_f64().expect("abs_pos"),
                house["name"].as_str().expect("name"),
                PointType::House,
            )
            .expect("house point")
        })
        .collect();
    let refs: Vec<&ChartPoint> = houses.iter().collect();
    let horoscope = inputs["horoscope_id"].as_str();
    draw_modern_cusp_ring(
        &refs,
        inputs["seventh"].as_f64().expect("seventh"),
        inputs["show_zodiac_background_ring"]
            .as_bool()
            .expect("background"),
        horoscope,
    )
    .unwrap()
}

#[test]
fn typical_cusp_readings_match_reference() {
    let fixture = fixture();
    let expected = fixture["cases"]["typical"]["svg"].as_str().expect("svg");
    assert_eq!(render("typical"), expected, "byte-exact typical");
}

#[test]
fn crowded_cusp_readings_match_reference() {
    let fixture = fixture();
    let expected = fixture["cases"]["crowded"]["svg"].as_str().expect("svg");
    let rendered = render("crowded");
    assert_eq!(rendered, expected, "byte-exact crowded");
    // The shrink-fit device engaged here: readings draw at the stagger
    // scale (1.9 x 0.8558 = 1.6259), not full size.
    assert!(rendered.contains("font-size=\"1.6259\""));
}

#[test]
fn reversed_cusp_readings_match_reference() {
    let fixture = fixture();
    let expected = fixture["cases"]["reversed"]["svg"].as_str().expect("svg");
    assert_eq!(render("reversed"), expected, "byte-exact reversed");
}

#[test]
fn intercepted_signs_match_reference() {
    let fixture = fixture();
    let expected = fixture["cases"]["no_background"]["svg"]
        .as_str()
        .expect("svg");
    let rendered = render("no_background");
    assert_eq!(rendered, expected, "byte-exact no_background");
    assert!(!rendered.contains("kr:horoscope"));
    assert_eq!(
        rendered
            .matches("fill=\"var(--kerykeion-chart-color-paper-0, #333333)\"/>")
            .count(),
        6
    );
}
