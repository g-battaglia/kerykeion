//! Modern-wheel Gauquelin arms byte-exact.
//!
//! Rebuilds the owned synthetic inputs in
//! `validation/references/reference-modern-gauquelin/cases.json` (dumped from the
//! pinned Kerykeion 6.0.3 `draw_modern` Gauquelin helpers, no backend) and
//! compares the Rust ports byte-exact with zero allowances, plus the
//! single-wheel dispatch through `draw_modern_horoscope`.

use kerykeion_core::analysis::aspects::Aspect;
use kerykeion_core::foundation::models::ChartPoint;
use kerykeion_core::rendering::charts::{
    GlyphSize, MODERN_R_CUSP_OUTER, MODERN_R_HOUSE_INNER, draw_modern_gauquelin_cusp_ring,
    draw_modern_gauquelin_house_ring, draw_modern_gauquelin_sectors, draw_modern_horoscope,
    modern_gauquelin_sector_mid_angle,
};
use kerykeion_core::rendering::modern_planet_ring::DimCluster;
use kerykeion_core::rendering::modern_planet_ring::{
    MODERN_COLOR_CUSP_DIM, gauquelin_division_lines,
};
use kerykeion_core::rendering::modern_profiles::ClusterRowProfile;
use kerykeion_core::rendering::modern_separation::ClusterRowRadii;
use std::collections::HashMap;

fn fixture() -> serde_json::Value {
    let text =
        std::fs::read_to_string("validation/references/reference-modern-gauquelin/cases.json")
            .expect("reference fixture");
    serde_json::from_str(&text).expect("valid JSON")
}

fn seventh(case: &serde_json::Value) -> f64 {
    case["inputs"]["seventh"].as_f64().expect("seventh")
}

fn case_cusps(case: &serde_json::Value) -> Option<Vec<f64>> {
    case["inputs"]["cusps"]
        .as_array()
        .map(|arr| arr.iter().map(|v| v.as_f64().expect("cusp")).collect())
}

#[test]
fn gauquelin_cusp_rings_match_reference() {
    let fixture = fixture();
    for name in ["cusp_ring_default", "cusp_ring_cusps"] {
        let case = &fixture["cases"][name];
        let cusps = case_cusps(case);
        let rendered = draw_modern_gauquelin_cusp_ring(seventh(case), cusps.as_deref()).unwrap();
        assert_eq!(
            rendered,
            case["svg"].as_str().expect("svg"),
            "byte-exact {name}"
        );
    }
}

#[test]
fn gauquelin_house_rings_match_reference() {
    let fixture = fixture();
    for name in ["house_ring_default", "house_ring_cusps"] {
        let case = &fixture["cases"][name];
        let cusps = case_cusps(case);
        let rendered = draw_modern_gauquelin_house_ring(seventh(case), cusps.as_deref()).unwrap();
        assert_eq!(
            rendered,
            case["svg"].as_str().expect("svg"),
            "byte-exact {name}"
        );
    }
}

#[test]
fn gauquelin_sectors_match_reference() {
    let fixture = fixture();
    for name in ["sectors_default", "sectors_cusps"] {
        let case = &fixture["cases"][name];
        let cusps = case_cusps(case);
        let rendered = draw_modern_gauquelin_sectors(
            seventh(case),
            cusps.as_deref(),
            MODERN_R_HOUSE_INNER,
            MODERN_R_CUSP_OUTER,
        )
        .unwrap();
        assert_eq!(
            rendered,
            case["svg"].as_str().expect("svg"),
            "byte-exact {name}"
        );
    }
}

#[test]
fn gauquelin_division_lines_match_reference() {
    let fixture = fixture();
    let plain = &fixture["cases"]["division_plain"];
    let cusps = case_cusps(plain).expect("explicit cusps");
    let rendered = gauquelin_division_lines(
        Some(&cusps),
        seventh(plain),
        5.348,
        28.0,
        &[],
        &ClusterRowRadii::natal(),
        MODERN_COLOR_CUSP_DIM,
    )
    .unwrap();
    assert_eq!(
        rendered,
        plain["svg"].as_str().expect("svg"),
        "byte-exact division_plain"
    );

    let dimmed = &fixture["cases"]["division_dimmed"];
    let cusps = case_cusps(dimmed).expect("explicit cusps");
    let inputs = dimmed["inputs"]["clusters"].as_array().expect("clusters");
    assert_eq!(inputs.len(), 2);
    let profiles = [
        ClusterRowProfile {
            glyph: (6.0, 2.0),
            degrees: (5.0, 1.5),
            sign: (4.0, 2.0),
            minutes: (5.0, 1.5),
            rx: Some((3.0, 1.0)),
        },
        ClusterRowProfile {
            glyph: (2.0, 1.0),
            degrees: (2.5, 1.0),
            sign: (2.0, 1.0),
            minutes: (2.5, 1.0),
            rx: Some((1.5, 1.0)),
        },
    ];
    let clusters: Vec<DimCluster> = inputs
        .iter()
        .zip(profiles)
        .map(|(input, profile)| {
            let widths = input["row_half_widths"].as_object().expect("widths");
            assert_eq!(widths["glyph"][0].as_f64().expect("w"), profile.glyph.0);
            assert_eq!(widths["glyph"][1].as_f64().expect("h"), profile.glyph.1);
            assert_eq!(
                widths["rx"][0].as_f64().expect("w"),
                profile.rx.expect("rx").0
            );
            DimCluster {
                display_angle: input["display_angle"].as_f64().expect("angle"),
                profile: Some(profile),
            }
        })
        .collect();
    let rendered = gauquelin_division_lines(
        Some(&cusps),
        seventh(dimmed),
        5.348,
        28.0,
        &clusters,
        &ClusterRowRadii::natal(),
        MODERN_COLOR_CUSP_DIM,
    )
    .unwrap();
    assert_eq!(
        rendered,
        dimmed["svg"].as_str().expect("svg"),
        "byte-exact division_dimmed"
    );
}

#[test]
fn gauquelin_sector_mid_angles_match_reference() {
    let fixture = fixture();
    let case = &fixture["cases"]["cusp_ring_cusps"];
    let cusps = case_cusps(case).expect("explicit cusps");
    let seventh = seventh(case);
    let wheel: Vec<f64> = cusps
        .iter()
        .map(|c| {
            use kerykeion_core::rendering::modern_planet_ring::zodiac_wheel_angle;
            zodiac_wheel_angle(*c, seventh).unwrap()
        })
        .collect();
    for entry in fixture["mid_angles"].as_array().expect("mid_angles") {
        let index = entry["index"].as_u64().expect("index") as usize;
        let expected = entry["value"].as_f64().expect("value");
        assert_eq!(
            modern_gauquelin_sector_mid_angle(&wheel, index).unwrap(),
            expected,
            "mid-angle sector {}",
            index + 1
        );
    }
}

fn empty_horoscope(gauquelin: bool) -> String {
    let points: Vec<&ChartPoint> = Vec::new();
    // The ordinary Source wheel indexes all twelve house cusps, even when
    // there are no planets. Keep this dispatch fixture inside that contract.
    let house_points: Vec<ChartPoint> = kerykeion_core::foundation::enums::HouseName::ORDERED
        .iter()
        .enumerate()
        .map(|(index, house)| {
            kerykeion_core::foundation::angles::point_from_degree(
                index as f64 * 30.0,
                house.as_str(),
                kerykeion_core::foundation::points::PointType::House,
            )
            .expect("synthetic house")
        })
        .collect();
    let houses: Vec<&ChartPoint> = house_points.iter().collect();
    let aspects: Vec<Aspect> = Vec::new();
    draw_modern_horoscope(
        &points,
        &houses,
        &aspects,
        kerykeion_core::rendering::charts::ModernWheelLayout {
            seventh: 132.7,
            ring: true,
            motion: false,
            movement: false,
            glyph_size: GlyphSize::Medium,
        },
        kerykeion_core::rendering::charts::ModernWheelPalette {
            points: &HashMap::new(),
            aspects: &HashMap::new(),
            fallback: "#000",
        },
        gauquelin,
        None,
    )
    .unwrap()
}

#[test]
fn horoscope_dispatches_gauquelin_arms() {
    let plain = empty_horoscope(false);
    assert!(plain.contains("CuspRing"));
    assert!(!plain.contains("GauquelinSector"));

    let gauquelin = empty_horoscope(true);
    assert_eq!(
        gauquelin.matches("kr:node=\"GauquelinSector\"").count(),
        36,
        "sectors ride inside the modern wheel"
    );
    assert!(!gauquelin.contains("CuspRing"));
    assert!(!gauquelin.contains("ModernHouseNumberRing"));
}
