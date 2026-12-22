//! Byte-exact conformance of the modern planet-ring emission against the
//! pinned Python reference.
//!
//! Reference: `validation/references/reference-planet-ring/cases.json`, produced by
//! `tools/reference/dump_planet_ring_reference.py` from the real
//! `draw_modern._draw_planet_ring` (plus the single-planet, indicator-line
//! and division-line helpers it calls) at the pin — read-only `git show`,
//! no package import, no backend. Eleven ring cases cover the natal ring at
//! all three glyph sizes, both dual rings, comfortable/tight/seam
//! geometries, retrograde and station marker rows (both motion-state arms),
//! house-typed points, Gauquelin-sector metadata, state-attribute splicing,
//! the missing-setting fallback ink, the zodiac-background on/off arms, the
//! uniform-separation arm, and the empty/singleton shapes.
//!
//! Comparison is exact on structure (tags, attributes, order, counts) and
//! on number *formatting*; numeric *values* carry the predeclared
//! [`NUMERIC_ALLOWANCE`] platform allowance, because host `sin`/`cos`
//! implementations may differ by a unit in the last place on the
//! full-precision `kr:cx`/`kr:cy`/arc outputs (same doubles in, 1 ulp out
//! — the separation battery predeclared the same allowance for the same
//! reason). Every float crosses JSON in shortest-repr form.

use std::collections::HashMap;

use kerykeion_core::foundation::angles::point_from_degree;
use kerykeion_core::foundation::enums::HouseName;
use kerykeion_core::foundation::models::ChartPoint;
use kerykeion_core::foundation::points::{MotionState, PointType};
use kerykeion_core::rendering::charts::{
    GlyphSize, MODERN_R_PLANET_INNER, MODERN_R_PLANET_OUTER, MODERN_SYN_R_INNER_PLANET_INNER,
    MODERN_SYN_R_INNER_PLANET_OUTER, MODERN_SYN_R_OUTER_PLANET_INNER,
    MODERN_SYN_R_OUTER_PLANET_OUTER,
};
use kerykeion_core::rendering::modern_planet_ring::{
    MODERN_ANGULAR_HOUSES, MODERN_ANGULAR_STROKE_WIDTH, MODERN_COLOR_CUSP, MODERN_COLOR_CUSP_DIM,
    MODERN_COLOR_CUSP_DIM_OUTER, MODERN_COLOR_INDICATOR, MODERN_COLOR_OUTER_PLANET_RING,
    MODERN_COLOR_PLANET_RING, MODERN_COLOR_RETROGRADE, MODERN_COLOR_STATIONARY,
    MODERN_COLOR_STROKE, MODERN_COLOR_TEXT, MODERN_CUSP_DIM_MARGIN, MODERN_CUSP_DIM_TOLERANCE,
    MODERN_HOUSE_LINE_INNER_Y, MODERN_NATAL_INDICATOR_ARC_DROP, MODERN_NATAL_INDICATOR_TICK,
    MODERN_NORMAL_STROKE_WIDTH, MODERN_PLANET_GLYPH_BOX, MODERN_STRAIGHT_TETHER_THRESHOLD,
    MODERN_SYN_HOUSE_LINE_INNER_Y1, MODERN_SYN_HOUSE_LINE_INNER_Y2, MODERN_SYN_HOUSE_LINE_OUTER_Y1,
    MODERN_SYN_HOUSE_LINE_OUTER_Y2, draw_planet_ring,
};
use kerykeion_core::rendering::modern_profiles::{
    MODERN_HOUSE_LINE_OUTER_Y, ModernClusterRing, cluster_profile,
};
use serde_json::Value;

/// Predeclared platform allowance for trig-derived numerics, in absolute
/// wheel units.
///
/// Host `sin`/`cos` may differ by a unit in the last place on the
/// full-precision outputs (`kr:cx`/`kr:cy`, arc endpoints); fixed-decimal
/// fields round the ulp away. Structure, counts and number *formatting*
/// stay exact — see [`assert_svg_near`].
const NUMERIC_ALLOWANCE: f64 = 1e-9;

/// Whether a byte glues a numeric run to an identifier (hex inks, glyph
/// ids, words): such runs are structural text, not numbers.
fn is_word_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'#'
}

/// Split `s` into its non-numeric skeleton plus its numeric tokens, in
/// order.
///
/// A run counts as numeric only when it starts at a digit (or a sign/point
/// leading into one) and stands free of identifiers on both sides, so
/// `"#c0101"`, `"#orb0"` and `"evenodd"` keep their digits in the skeleton
/// while `"50.0"`, `"-12"`, `"445.000000"` and `"14º"` tokenize.
fn split_numbers(s: &str) -> (String, Vec<String>) {
    let bytes = s.as_bytes();
    let mut skeleton = String::with_capacity(s.len());
    let mut tokens: Vec<String> = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let byte = bytes[i];
        let leads_into_digit = i + 1 < bytes.len()
            && (bytes[i + 1].is_ascii_digit()
                || (bytes[i + 1] == b'.' && i + 2 < bytes.len() && bytes[i + 2].is_ascii_digit()));
        let starts = byte.is_ascii_digit()
            || ((byte == b'-' || byte == b'+' || byte == b'.') && leads_into_digit);
        if starts && (i == 0 || !is_word_byte(bytes[i - 1])) {
            let mut j = i + 1;
            while j < bytes.len() && (bytes[j].is_ascii_digit() || bytes[j] == b'.') {
                j += 1;
            }
            if j >= bytes.len() || !is_word_byte(bytes[j]) {
                tokens.push(s[i..j].to_owned());
                skeleton.push('\0');
                i = j;
                continue;
            }
        }
        skeleton.push(bytes[i] as char);
        i += 1;
    }
    (skeleton, tokens)
}

/// Compare two SVGs: exact skeleton, exact token count, and tokens that are
/// either string-identical or within [`NUMERIC_ALLOWANCE`].
///
/// Differing spellings of the same value (e.g. `"-12"` vs `"-12.0"`) fail:
/// only a non-zero deviation inside the allowance passes, which is exactly
/// the host-libm ulp population.
fn assert_svg_near(rendered: &str, expected: &str, case: &str) {
    let (rendered_skeleton, rendered_tokens) = split_numbers(rendered);
    let (expected_skeleton, expected_tokens) = split_numbers(expected);
    assert_eq!(
        rendered_skeleton, expected_skeleton,
        "ring case {case} differs structurally from the pin"
    );
    assert_eq!(
        rendered_tokens.len(),
        expected_tokens.len(),
        "ring case {case} carries a different number of numerics"
    );
    for (index, (got, want)) in rendered_tokens
        .iter()
        .zip(expected_tokens.iter())
        .enumerate()
    {
        if got == want {
            continue;
        }
        let got_value: f64 = got.parse().unwrap_or(f64::NAN);
        let want_value: f64 = want.parse().unwrap_or(f64::NAN);
        let deviation = (got_value - want_value).abs();
        assert!(
            deviation > 0.0 && deviation <= NUMERIC_ALLOWANCE,
            "ring case {case} token {index} differs beyond the allowance: {got} vs {want}"
        );
    }
}

fn manifest() -> Vec<Value> {
    let text = include_str!("../../validation/references/reference-planet-ring/cases.json");
    serde_json::from_str(text).expect("planet-ring reference must parse")
}

fn house_by_name(name: &str) -> HouseName {
    HouseName::ORDERED
        .iter()
        .find(|h| h.as_str() == name)
        .copied()
        .unwrap_or_else(|| panic!("unknown house literal {name}"))
}

fn motion_by_name(name: &str) -> MotionState {
    match name {
        "retrograde" => MotionState::Retrograde,
        "stationary" => MotionState::Stationary,
        "stationary_retrograde" => MotionState::StationaryRetrograde,
        "stationary_direct" => MotionState::StationaryDirect,
        "slow" => MotionState::Slow,
        "average" => MotionState::Average,
        "fast" => MotionState::Fast,
        other => panic!("unknown motion state {other}"),
    }
}

fn build_point(spec: &Value) -> ChartPoint {
    let name = spec["name"].as_str().expect("point name");
    let point_type = match spec
        .get("point_type")
        .and_then(Value::as_str)
        .unwrap_or("AstrologicalPoint")
    {
        "House" => PointType::House,
        "AstrologicalPoint" => PointType::AstrologicalPoint,
        other => panic!("unknown point type {other}"),
    };
    let mut point = point_from_degree(spec["abs_pos"].as_f64().expect("abs_pos"), name, point_type)
        .expect("synthetic point builds");
    assert_eq!(
        point.sign.code(),
        spec["sign"].as_str().expect("sign"),
        "case sign must match the longitude"
    );
    if let Some(house) = spec.get("house").and_then(Value::as_str) {
        point.house = Some(house_by_name(house));
    }
    if let Some(retrograde) = spec.get("retrograde").and_then(Value::as_bool) {
        point.retrograde = Some(retrograde);
    }
    if let Some(state) = spec.get("motion_state").and_then(Value::as_str) {
        point.motion_state = Some(motion_by_name(state));
    }
    if let Some(v) = spec.get("gauquelin_sector").and_then(Value::as_f64) {
        point.gauquelin_sector = Some(v);
    }
    if let Some(v) = spec.get("speed").and_then(Value::as_f64) {
        point.speed = Some(v);
    }
    if let Some(v) = spec.get("declination").and_then(Value::as_f64) {
        point.declination = Some(v);
    }
    if let Some(v) = spec.get("magnitude").and_then(Value::as_f64) {
        point.magnitude = Some(v);
    }
    if let Some(v) = spec.get("near_point").and_then(Value::as_str) {
        point.near_point = Some(v.to_owned());
    }
    if let Some(v) = spec.get("orb").and_then(Value::as_f64) {
        point.orb = Some(v);
    }
    if let Some(v) = spec.get("is_out_of_bounds").and_then(Value::as_bool) {
        point.is_out_of_bounds = Some(v);
    }
    point
}

fn ring_geometry(
    ring: &str,
) -> (
    f64,
    f64,
    &'static str,
    f64,
    f64,
    &'static str,
    Option<&'static str>,
) {
    match ring {
        // (inner_r, outer_r, fill, line_outer_y, line_inner_y, dim, horoscope)
        // — the source `draw_modern_horoscope` / `draw_modern_dual_horoscope`
        // call sites.
        "natal" => (
            MODERN_R_PLANET_INNER,
            MODERN_R_PLANET_OUTER,
            MODERN_COLOR_PLANET_RING,
            MODERN_HOUSE_LINE_OUTER_Y,
            MODERN_HOUSE_LINE_INNER_Y,
            MODERN_COLOR_CUSP_DIM,
            None,
        ),
        "dual_outer" => (
            MODERN_SYN_R_OUTER_PLANET_INNER,
            MODERN_SYN_R_OUTER_PLANET_OUTER,
            MODERN_COLOR_OUTER_PLANET_RING,
            MODERN_SYN_HOUSE_LINE_OUTER_Y1,
            MODERN_SYN_HOUSE_LINE_OUTER_Y2,
            MODERN_COLOR_CUSP_DIM_OUTER,
            Some("1"),
        ),
        "dual_inner" => (
            MODERN_SYN_R_INNER_PLANET_INNER,
            MODERN_SYN_R_INNER_PLANET_OUTER,
            MODERN_COLOR_PLANET_RING,
            MODERN_SYN_HOUSE_LINE_INNER_Y1,
            MODERN_SYN_HOUSE_LINE_INNER_Y2,
            MODERN_COLOR_CUSP_DIM,
            Some("0"),
        ),
        other => panic!("unknown ring {other}"),
    }
}

#[test]
fn planet_rings_match_pinned_python_byte_exact() {
    let cases = manifest();
    assert_eq!(cases.len(), 11, "reference must carry all ring cases");
    for case in &cases {
        let name = case["name"].as_str().unwrap_or("?");
        let ring = case["ring"].as_str().expect("ring");
        let size = match case["size"].as_str().expect("size") {
            "small" => GlyphSize::Small,
            "medium" => GlyphSize::Medium,
            "large" => GlyphSize::Large,
            other => panic!("unknown size {other}"),
        };
        let cluster_ring = match ring {
            "natal" => ModernClusterRing::Natal,
            "dual_outer" => ModernClusterRing::DualOuter,
            "dual_inner" => ModernClusterRing::DualInner,
            other => panic!("unknown ring {other}"),
        };
        let points: Vec<ChartPoint> = case["points"]
            .as_array()
            .expect("points")
            .iter()
            .map(build_point)
            .collect();
        let refs: Vec<&ChartPoint> = points.iter().collect();
        let mut colors: HashMap<String, String> = HashMap::new();
        for setting in case["settings"].as_array().expect("settings") {
            colors.insert(
                setting["name"].as_str().expect("name").to_owned(),
                setting["color"].as_str().expect("color").to_owned(),
            );
        }
        let cusps: Vec<f64> = case["house_cusps"]
            .as_array()
            .expect("cusps")
            .iter()
            .map(|v| v.as_f64().expect("cusp"))
            .collect();
        let (inner_r, outer_r, fill, line_outer, line_inner, dim, horoscope) = ring_geometry(ring);
        let rendered = draw_planet_ring(&refs, &colors, MODERN_COLOR_TEXT, kerykeion_core::rendering::modern_planet_ring::ModernPlanetRingLayout { seventh_house_degree_ut: case["seventh"].as_f64().expect("seventh"), house_cusps: &cusps, profile: cluster_profile(size, cluster_ring), ring_inner_r: inner_r, ring_outer_r: outer_r, ring_fill_color: fill, line_outer_y: line_outer, line_inner_y: line_inner, horoscope_id: horoscope, show_zodiac_background_ring: case["show_zodiac_background_ring"]
                .as_bool()
                .expect("zodiac flag"), show_motion_state: case["show_motion_state"].as_bool().expect("motion flag"), content_aware_separation: case["content_aware_separation"]
                .as_bool()
                .expect("awareness flag"), cusp_dim_stroke: dim, gauquelin_sectors: // None of the pinned ring cases run Gauquelin mode.
            false, gauquelin_cusps: None })
        .unwrap();
        let expected = case["svg"].as_str().expect("svg");
        assert_svg_near(&rendered, expected, name);
    }
}

#[test]
fn planet_ring_constants_match_the_pin() {
    assert_eq!(MODERN_PLANET_GLYPH_BOX, 24.0);
    assert_eq!(MODERN_STRAIGHT_TETHER_THRESHOLD, 0.5);
    assert_eq!(MODERN_NATAL_INDICATOR_TICK, 1.075);
    assert_eq!(MODERN_NATAL_INDICATOR_ARC_DROP, 1.0);
    assert_eq!(MODERN_HOUSE_LINE_INNER_Y, 28.0);
    assert_eq!(MODERN_SYN_HOUSE_LINE_OUTER_Y1, 5.348);
    assert_eq!(MODERN_SYN_HOUSE_LINE_OUTER_Y2, 20.5);
    assert_eq!(MODERN_SYN_HOUSE_LINE_INNER_Y1, 20.5);
    assert_eq!(MODERN_SYN_HOUSE_LINE_INNER_Y2, 34.5);
    assert_eq!(MODERN_ANGULAR_HOUSES, [1, 4, 7, 10]);
    assert_eq!(MODERN_ANGULAR_STROKE_WIDTH, 0.6);
    assert_eq!(MODERN_NORMAL_STROKE_WIDTH, 0.07);
    assert_eq!(MODERN_CUSP_DIM_TOLERANCE, 0.10);
    assert_eq!(MODERN_CUSP_DIM_MARGIN, 0.45);
    assert_eq!(
        MODERN_COLOR_PLANET_RING,
        "var(--kerykeion-modern-planet-ring, #e8e8ed)"
    );
    assert_eq!(
        MODERN_COLOR_OUTER_PLANET_RING,
        "var(--kerykeion-modern-planet-ring-outer, #d8d9e4)"
    );
    assert_eq!(
        MODERN_COLOR_STROKE,
        "var(--kerykeion-modern-stroke, #b0b0bf)"
    );
    assert_eq!(
        MODERN_COLOR_CUSP,
        "var(--kerykeion-modern-cusp, var(--kerykeion-modern-stroke, #81818d))"
    );
    assert_eq!(
        MODERN_COLOR_CUSP_DIM,
        "var(--kerykeion-modern-cusp-dim, #c4c4cb)"
    );
    assert_eq!(
        MODERN_COLOR_CUSP_DIM_OUTER,
        "var(--kerykeion-modern-cusp-dim-outer, #babac6)"
    );
    assert_eq!(
        MODERN_COLOR_TEXT,
        "var(--kerykeion-chart-color-paper-0, #333333)"
    );
    assert_eq!(
        MODERN_COLOR_RETROGRADE,
        "var(--kerykeion-modern-retrograde, #c43a5e)"
    );
    assert_eq!(
        MODERN_COLOR_STATIONARY,
        "var(--kerykeion-modern-stationary, #c07c1e)"
    );
    assert_eq!(
        MODERN_COLOR_INDICATOR,
        "var(--kerykeion-modern-indicator, #8a8a9e)"
    );
}
