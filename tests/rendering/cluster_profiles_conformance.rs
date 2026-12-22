//! Byte-exact conformance for the modern cluster-profile tables.
//!
//! Compares [`kerykeion_core::rendering::modern_profiles`] against the pinned-Python
//! reference (`validation/references/reference-cluster-profiles/cases.json`, dumped by
//! `tools/reference/dump_cluster_profiles_reference.py` from an AST-scoped eval of the
//! pinned `kerykeion/charts/draw_modern.py` data segment plus
//! `STATION_LABELS` — no package import, no backend): the cluster base
//! constants, the zodiac default scale and sign order, the glyph scale map,
//! all nine `GLYPH_SIZE_PROFILES` entries (scale/row configs, separation
//! ceilings, tether geometry with its `None`/missing-key arms) and the pure
//! row-text helpers, with zero allowances. All reference floats round-trip
//! through JSON shortest-repr, so exact `f64` equality is well-defined.

use std::path::PathBuf;

use kerykeion_core::foundation::angles::point_from_degree;
use kerykeion_core::foundation::points::{MotionState, PointType};
use kerykeion_core::rendering::charts::{GlyphSize, MODERN_ZODIAC_BG_SCALE};
use kerykeion_core::rendering::modern_profiles::{
    MODERN_DEGREES_FONT_SIZE, MODERN_MINUTES_FONT_SIZE, MODERN_NATAL_DEGREES_Y,
    MODERN_NATAL_MINUTES_Y, MODERN_NATAL_PLANET_GLYPH_Y, MODERN_NATAL_RX_Y, MODERN_NATAL_SIGN_Y,
    MODERN_PAGE_SCALE, MODERN_PLANET_MIN_SEPARATION, MODERN_PLANET_SCALE_BASE, MODERN_RX_FONT_SIZE,
    MODERN_SIGN_SCALE_BASE, MODERN_SYN_DEGREES_FONT_SIZE, MODERN_SYN_DEGREES_FONT_SIZE_INNER,
    MODERN_SYN_INNER_MIN_SEPARATION, MODERN_SYN_MINUTES_FONT_SIZE, MODERN_SYN_OUTER_MIN_SEPARATION,
    MODERN_SYN_PLANET_SCALE, MODERN_SYN_PLANET_SCALE_INNER, MODERN_SYN_RX_FONT_SIZE,
    MODERN_SYN_SIGN_SCALE, ModernClusterRing, cluster_profile, format_modern_degrees_text,
    format_modern_minutes_text, modern_glyph_size_factor, modern_motion_marker,
    modern_zodiac_cluster_scale,
};
use serde_json::Value;

fn cases() -> Value {
    let path: PathBuf = [
        env!("CARGO_MANIFEST_DIR"),
        "validation/references",
        "reference-cluster-profiles",
        "cases.json",
    ]
    .iter()
    .collect();
    let text = std::fs::read_to_string(&path).expect("read cluster-profiles reference");
    serde_json::from_str(&text).expect("parse cluster-profiles reference")
}

fn f64_value(value: &Value) -> f64 {
    value.as_f64().expect("float field")
}

const PROFILE_KEYS: [(&str, GlyphSize, ModernClusterRing); 9] = [
    ("small/natal", GlyphSize::Small, ModernClusterRing::Natal),
    (
        "small/dual_outer",
        GlyphSize::Small,
        ModernClusterRing::DualOuter,
    ),
    (
        "small/dual_inner",
        GlyphSize::Small,
        ModernClusterRing::DualInner,
    ),
    ("medium/natal", GlyphSize::Medium, ModernClusterRing::Natal),
    (
        "medium/dual_outer",
        GlyphSize::Medium,
        ModernClusterRing::DualOuter,
    ),
    (
        "medium/dual_inner",
        GlyphSize::Medium,
        ModernClusterRing::DualInner,
    ),
    ("large/natal", GlyphSize::Large, ModernClusterRing::Natal),
    (
        "large/dual_outer",
        GlyphSize::Large,
        ModernClusterRing::DualOuter,
    ),
    (
        "large/dual_inner",
        GlyphSize::Large,
        ModernClusterRing::DualInner,
    ),
];

#[test]
fn base_constants_match_pin_exactly() {
    let reference = cases();
    let expected = &reference["constants"];
    let scalars: [(&str, f64); 40] = [
        ("PLANET_SCALE_BASE", MODERN_PLANET_SCALE_BASE),
        ("DEGREES_FONT_SIZE", MODERN_DEGREES_FONT_SIZE),
        ("SIGN_SCALE_BASE", MODERN_SIGN_SCALE_BASE),
        ("MINUTES_FONT_SIZE", MODERN_MINUTES_FONT_SIZE),
        ("RX_FONT_SIZE", MODERN_RX_FONT_SIZE),
        ("NATAL_PLANET_GLYPH_Y", MODERN_NATAL_PLANET_GLYPH_Y),
        ("NATAL_DEGREES_Y", MODERN_NATAL_DEGREES_Y),
        ("NATAL_SIGN_Y", MODERN_NATAL_SIGN_Y),
        ("NATAL_MINUTES_Y", MODERN_NATAL_MINUTES_Y),
        ("NATAL_RX_Y", MODERN_NATAL_RX_Y),
        ("PLANET_MIN_SEPARATION", MODERN_PLANET_MIN_SEPARATION),
        ("SYN_OUTER_MIN_SEPARATION", MODERN_SYN_OUTER_MIN_SEPARATION),
        ("SYN_INNER_MIN_SEPARATION", MODERN_SYN_INNER_MIN_SEPARATION),
        ("SYN_PLANET_SCALE", MODERN_SYN_PLANET_SCALE),
        ("SYN_PLANET_SCALE_INNER", MODERN_SYN_PLANET_SCALE_INNER),
        ("SYN_DEGREES_FONT_SIZE", MODERN_SYN_DEGREES_FONT_SIZE),
        (
            "SYN_DEGREES_FONT_SIZE_INNER",
            MODERN_SYN_DEGREES_FONT_SIZE_INNER,
        ),
        ("SYN_SIGN_SCALE", MODERN_SYN_SIGN_SCALE),
        ("SYN_MINUTES_FONT_SIZE", MODERN_SYN_MINUTES_FONT_SIZE),
        ("SYN_RX_FONT_SIZE", MODERN_SYN_RX_FONT_SIZE),
        (
            "SYN_INDICATOR_OUTER_START_Y",
            kerykeion_core::rendering::modern_profiles::MODERN_SYN_INDICATOR_OUTER_START_Y,
        ),
        (
            "SYN_INDICATOR_OUTER_TICK",
            kerykeion_core::rendering::modern_profiles::MODERN_SYN_INDICATOR_OUTER_TICK,
        ),
        (
            "SYN_INDICATOR_OUTER_ARC_R",
            kerykeion_core::rendering::modern_profiles::MODERN_SYN_INDICATOR_OUTER_ARC_R,
        ),
        (
            "SYN_INDICATOR_INNER_START_Y",
            kerykeion_core::rendering::modern_profiles::MODERN_SYN_INDICATOR_INNER_START_Y,
        ),
        (
            "SYN_INDICATOR_INNER_TICK",
            kerykeion_core::rendering::modern_profiles::MODERN_SYN_INDICATOR_INNER_TICK,
        ),
        (
            "SYN_INDICATOR_INNER_ARC_R",
            kerykeion_core::rendering::modern_profiles::MODERN_SYN_INDICATOR_INNER_ARC_R,
        ),
        (
            "SYN_OUTER_PLANET_GLYPH_Y",
            kerykeion_core::rendering::modern_profiles::MODERN_SYN_OUTER_PLANET_GLYPH_Y,
        ),
        (
            "SYN_OUTER_DEGREES_Y",
            kerykeion_core::rendering::modern_profiles::MODERN_SYN_OUTER_DEGREES_Y,
        ),
        (
            "SYN_OUTER_SIGN_Y",
            kerykeion_core::rendering::modern_profiles::MODERN_SYN_OUTER_SIGN_Y,
        ),
        (
            "SYN_OUTER_MINUTES_Y",
            kerykeion_core::rendering::modern_profiles::MODERN_SYN_OUTER_MINUTES_Y,
        ),
        (
            "SYN_OUTER_RX_Y",
            kerykeion_core::rendering::modern_profiles::MODERN_SYN_OUTER_RX_Y,
        ),
        (
            "SYN_INNER_PLANET_GLYPH_Y",
            kerykeion_core::rendering::modern_profiles::MODERN_SYN_INNER_PLANET_GLYPH_Y,
        ),
        (
            "SYN_INNER_DEGREES_Y",
            kerykeion_core::rendering::modern_profiles::MODERN_SYN_INNER_DEGREES_Y,
        ),
        (
            "SYN_INNER_SIGN_Y",
            kerykeion_core::rendering::modern_profiles::MODERN_SYN_INNER_SIGN_Y,
        ),
        (
            "SYN_INNER_MINUTES_Y",
            kerykeion_core::rendering::modern_profiles::MODERN_SYN_INNER_MINUTES_Y,
        ),
        (
            "SYN_INNER_RX_Y",
            kerykeion_core::rendering::modern_profiles::MODERN_SYN_INNER_RX_Y,
        ),
        (
            "HOUSE_LINE_OUTER_Y",
            kerykeion_core::rendering::modern_profiles::MODERN_HOUSE_LINE_OUTER_Y,
        ),
        ("MODERN_PAGE_SCALE", MODERN_PAGE_SCALE),
        (
            "MIN_INDICATOR_TICK",
            kerykeion_core::rendering::modern_profiles::MODERN_MIN_INDICATOR_TICK,
        ),
        ("ZODIAC_BG_SCALE", MODERN_ZODIAC_BG_SCALE),
    ];
    assert_eq!(scalars.len(), 40);
    for (name, actual) in scalars {
        assert_eq!(actual, f64_value(&expected[name]), "{name}");
    }
    assert_eq!(
        reference["constants"]["RETROGRADE_LABEL"].as_str(),
        Some(kerykeion_core::rendering::modern_profiles::MODERN_RETROGRADE_LABEL)
    );
}

#[test]
fn scale_maps_match_pin_exactly() {
    let reference = cases();
    assert_eq!(
        reference["zodiac_default_scale"].as_f64(),
        Some(kerykeion_core::rendering::modern_profiles::MODERN_ZODIAC_CLUSTER_SCALE)
    );
    let ids: Vec<&str> = reference["zodiac_sign_ids"]
        .as_array()
        .expect("sign ids")
        .iter()
        .map(|v| v.as_str().expect("sign id"))
        .collect();
    assert_eq!(
        ids,
        vec![
            "Ari", "Tau", "Gem", "Can", "Leo", "Vir", "Lib", "Sco", "Sag", "Cap", "Aqu", "Pis"
        ]
    );
    for id in &ids {
        assert_eq!(
            modern_zodiac_cluster_scale(id),
            f64_value(&reference["zodiac_scale_maps"][id]),
            "{id}"
        );
    }
    assert_eq!(modern_zodiac_cluster_scale("Xyz"), 1.0);
    let map = reference["glyph_scale_map"].as_object().expect("glyph map");
    assert_eq!(map.len(), 17);
    for (id, value) in map {
        assert_eq!(modern_glyph_size_factor(id), f64_value(value), "{id}");
    }
    assert_eq!(modern_glyph_size_factor("Cupido"), 1.0);
    assert_eq!(modern_glyph_size_factor("First_House"), 1.0);
}

#[test]
fn profiles_match_pin_exactly() {
    let reference = cases();
    assert_eq!(
        reference["profiles"].as_object().expect("profiles").len(),
        9
    );
    for (key, size, ring) in PROFILE_KEYS {
        let expected = &reference["profiles"][key];
        let profile = cluster_profile(size, ring);
        let scales = profile.scale_config();
        let rows = profile.planet_y_config();
        let expected_scales = &expected["scale_config"];
        assert_eq!(
            scales.planet_scale_base,
            f64_value(&expected_scales["planet_scale_base"]),
            "{key} planet_scale_base"
        );
        assert_eq!(
            scales.degrees_font_size,
            f64_value(&expected_scales["degrees_font_size"]),
            "{key} degrees_font_size"
        );
        assert_eq!(
            scales.sign_scale_base,
            f64_value(&expected_scales["sign_scale_base"]),
            "{key} sign_scale_base"
        );
        assert_eq!(
            scales.minutes_font_size,
            f64_value(&expected_scales["minutes_font_size"]),
            "{key} minutes_font_size"
        );
        assert_eq!(
            scales.rx_font_size,
            f64_value(&expected_scales["rx_font_size"]),
            "{key} rx_font_size"
        );
        let expected_rows = &expected["planet_y_config"];
        assert_eq!(
            rows.glyph_y,
            f64_value(&expected_rows["glyph_y"]),
            "{key} glyph_y"
        );
        assert_eq!(
            rows.degrees_y,
            f64_value(&expected_rows["degrees_y"]),
            "{key} degrees_y"
        );
        assert_eq!(
            rows.sign_y,
            f64_value(&expected_rows["sign_y"]),
            "{key} sign_y"
        );
        assert_eq!(
            rows.minutes_y,
            f64_value(&expected_rows["minutes_y"]),
            "{key} minutes_y"
        );
        assert_eq!(rows.rx_y, f64_value(&expected_rows["rx_y"]), "{key} rx_y");
        assert_eq!(
            profile.min_separation,
            f64_value(&expected["min_separation"]),
            "{key} min_separation"
        );
        match (profile.indicator_config(), &expected["indicator"]) {
            (None, Value::Null) => {}
            (Some(indicator), expected) => {
                assert_eq!(
                    indicator.start_y,
                    f64_value(&expected["start_y"]),
                    "{key} start_y"
                );
                assert_eq!(
                    indicator.tick_length,
                    f64_value(&expected["tick_length"]),
                    "{key} tick_length"
                );
                assert_eq!(
                    indicator.arc_radius,
                    f64_value(&expected["arc_radius"]),
                    "{key} arc_radius"
                );
                match (indicator.start_tick_length, &expected["start_tick_length"]) {
                    (None, Value::Null) => {}
                    (Some(actual), expected) => assert_eq!(actual, f64_value(expected), "{key}"),
                    (actual, expected) => {
                        panic!("{key} start_tick_length mismatch: {actual:?} vs {expected}")
                    }
                }
            }
            (actual, expected) => panic!("{key} indicator mismatch: {actual:?} vs {expected}"),
        }
    }
}

#[test]
fn row_text_helpers_match_pin_exactly() {
    let reference = cases();
    for case in reference["text_cases"].as_array().expect("text cases") {
        let position = f64_value(&case["position"]);
        assert_eq!(
            format_modern_degrees_text(position).unwrap(),
            case["degrees"].as_str().expect("degrees"),
            "degrees at {position}"
        );
        assert_eq!(
            format_modern_minutes_text(position).unwrap(),
            case["minutes"].as_str().expect("minutes"),
            "minutes at {position}"
        );
    }
    assert_eq!(reference["station_labels"]["stationary_retrograde"], "SR");
    assert_eq!(reference["station_labels"]["stationary_direct"], "SD");
    for case in reference["marker_cases"].as_array().expect("marker cases") {
        let motion_state = match case["motion_state"].as_str() {
            None => None,
            Some("average") => Some(MotionState::Average),
            Some("fast") => Some(MotionState::Fast),
            Some("stationary_direct") => Some(MotionState::StationaryDirect),
            Some("stationary_retrograde") => Some(MotionState::StationaryRetrograde),
            Some(other) => panic!("unexpected motion state in reference: {other}"),
        };
        let retrograde = case["retrograde"].as_bool();
        let show = case["show_motion_state"].as_bool().expect("show flag");
        let mut point =
            point_from_degree(100.0, "Mars", PointType::AstrologicalPoint).expect("stub point");
        point.motion_state = motion_state;
        point.retrograde = retrograde;
        let expected = case["marker"].as_str();
        assert_eq!(modern_motion_marker(&point, show), expected, "{case}");
    }
}
