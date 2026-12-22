//! Byte-exact conformance of the single-wheel planet layer against the
//! pinned Python reference.
//!
//! The cases under `validation/references/reference-single-planets/single_planets.json`
//! are owned synthetic fixtures (see
//! `tools/reference/dump_single_planets_reference.py` and `provenance.txt`):
//! hand-built point rows rendered by the pinned Kerykeion 6.0.3
//! single-wheel arms of `kerykeion.charts.draw_planets.draw_planets`
//! (Natal / Composite / SingleReturnChart, internal + external view,
//! indicators on/off) with no backend involved. The Rust
//! `charts::draw_classic_planets` rebuilds the identical rows and must
//! re-render them byte-identically: zero allowances.

use kerykeion_core::rendering::charts::ClassicPlanetLayout;
use std::fs;
use std::path::PathBuf;

use kerykeion_core::foundation::models::ChartPoint;
use kerykeion_core::rendering::charts::{
    DualPointSetting, PointGlyph, draw_classic_planets, generate_dual_point_svg,
};

fn reference_cases() -> Vec<serde_json::Value> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("validation/references/reference-single-planets/single_planets.json");
    serde_json::from_str(&fs::read_to_string(&path).expect("read single_planets.json"))
        .expect("parse single_planets.json")
}

fn case<'a>(cases: &'a [serde_json::Value], name: &str) -> &'a serde_json::Value {
    cases
        .iter()
        .find(|c| c["name"] == name)
        .unwrap_or_else(|| panic!("missing case {name}"))
}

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

/// Full single-wheel planet layer for one fixture case.
fn render(payload: &serde_json::Value) -> String {
    let owned = points(&payload["points"]);
    let refs: Vec<&ChartPoint> = owned.iter().collect();
    let rows = settings(&payload["settings"]);
    draw_classic_planets(
        &refs,
        &rows,
        ClassicPlanetLayout {
            radius: payload["radius"].as_f64().unwrap(),
            third: payload["third_circle"].as_f64().unwrap(),
            seventh: payload["seventh"].as_f64().unwrap(),
            kind: kerykeion_core::subjects::chart_data::ChartType::Natal,
            first_circle: Some(kerykeion_core::rendering::charts::SINGLE_WHEEL_FIRST_CIRCLE),
            external: payload["external"].as_bool().unwrap(),
            show: payload["indicators"].as_bool().unwrap(),
            motion: payload["motion"].as_bool().unwrap(),
        },
    )
    .unwrap()
}

#[test]
fn single_planet_layers_match_python() {
    let cases = reference_cases();
    for name in [
        "planets_natal",
        "planets_external",
        "planets_no_indicators",
        "planets_composite",
        "planets_return",
    ] {
        let entry = case(&cases, name);
        let actual = render(&entry["payload"]);
        check(name, &actual, entry["expected"].as_str().unwrap());
    }
}

#[test]
fn single_point_svg_identities_match_python() {
    let cases = reference_cases();
    for name in ["point_svg_single", "point_svg_external"] {
        let entry = case(&cases, name);
        let payload = &entry["payload"];
        let expected = entry["expected"].as_str().unwrap();
        let point: ChartPoint =
            serde_json::from_value(payload["point"].clone()).expect("parse point");
        assert!(
            payload["horoscope"].is_null(),
            "{name}: single-wheel glyphs carry no horoscope"
        );
        let actual = generate_dual_point_svg(PointGlyph {
            point: &point,
            x: payload["x"].as_f64().unwrap(),
            y: payload["y"].as_f64().unwrap(),
            scale: payload["scale"].as_f64().unwrap(),
            name: payload["name"].as_str().unwrap(),
            owner: None,
            glyph: payload["glyph_id"].as_str(),
            motion: payload["motion"].as_bool().unwrap(),
        })
        .unwrap();
        check(name, &actual, expected);
    }
}

#[test]
fn empty_string_glyph_id_falls_back_like_python() {
    // GAPS-325-1: the pin renders `glyph_id or (...)`, so an explicit
    // empty-string override falls back to the resolved glyph instead of
    // emitting `xlink:href="#"`. A non-empty override still wins.
    let cases = reference_cases();
    let payload = &case(&cases, "point_svg_single")["payload"];
    let point: ChartPoint = serde_json::from_value(payload["point"].clone()).expect("parse point");
    let (x, y, scale, name, motion) = (
        payload["x"].as_f64().unwrap(),
        payload["y"].as_f64().unwrap(),
        payload["scale"].as_f64().unwrap(),
        payload["name"].as_str().unwrap(),
        payload["motion"].as_bool().unwrap(),
    );
    let render_with = |glyph_id: Option<&str>| {
        generate_dual_point_svg(PointGlyph {
            point: &point,
            x,
            y,
            scale,
            name,
            owner: None,
            glyph: glyph_id,
            motion,
        })
        .unwrap()
    };
    let absent = render_with(None);
    assert_eq!(
        render_with(Some("")),
        absent,
        "empty-string glyph_id must fall back exactly like None"
    );
    assert!(
        !absent.contains("xlink:href=\"#\""),
        "fallback must resolve a real glyph id"
    );
    assert!(
        render_with(Some("CustomGlyph")).contains("xlink:href=\"#CustomGlyph\""),
        "non-empty glyph_id override must still win"
    );
}
