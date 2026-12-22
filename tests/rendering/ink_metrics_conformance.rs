//! Byte-exact conformance for the modern glyph-ink tables and row profiles.
//!
//! Compares [`kerykeion_core::rendering::glyph_ink_metrics`] and the row-profile port in
//! [`kerykeion_core::rendering::modern_profiles`] against the pinned-Python reference
//! (`validation/references/reference-ink-metrics/cases.json`, dumped by
//! `tools/reference/dump_ink_metrics_reference.py` from an AST-scoped eval of the pinned
//! `kerykeion/charts/glyph_ink_metrics.py` data segment plus the real
//! `draw_modern` helpers `_text_ink_reach` / `_cluster_row_profile` /
//! `_text_ink_offset` closed over the real ink tables, scale maps and
//! `resolve_glyph_id` — no package import, no backend).
//!
//! Every value compares with zero allowances: all twelve ink tables entry by
//! entry, the reference font size, the three `_FALLBACK_*` maxima, the glyph
//! and zodiac scale maps, 64 text-reach cases (natal + dual sizes, measured
//! strings and the live SR/SD/`99º` fallback probes), 16 ink-offset cases
//! (measured strings plus the unknown-string zero arm) and 40 cluster-row
//! profiles (10 points × natal/dual scales × marker hidden/shown, incl. the
//! House-cusp glyph fallback and the live SR/SD text fallbacks). All reference
//! floats round-trip through JSON shortest-repr, so exact `f64` equality is
//! well-defined.

use std::path::PathBuf;

use kerykeion_core::foundation::angles::point_from_degree;
use kerykeion_core::foundation::enums::Sign;
use kerykeion_core::foundation::models::ChartPoint;
use kerykeion_core::foundation::points::{MotionState, PointType};
use kerykeion_core::rendering::glyph_ink_metrics::{
    TEXT_INK_REFERENCE_FONT_SIZE, fallback_glyph_ink, fallback_sign_ink, fallback_text_ink,
    text_ink_offset, text_ink_reach,
};
use kerykeion_core::rendering::modern_profiles::{
    MODERN_DEGREES_FONT_SIZE, MODERN_MINUTES_FONT_SIZE, MODERN_PLANET_SCALE_BASE,
    MODERN_RX_FONT_SIZE, MODERN_SIGN_SCALE_BASE, MODERN_SYN_DEGREES_FONT_SIZE,
    MODERN_SYN_MINUTES_FONT_SIZE, MODERN_SYN_PLANET_SCALE, MODERN_SYN_RX_FONT_SIZE,
    MODERN_SYN_SIGN_SCALE, ModernScaleConfig, cluster_row_profile, modern_glyph_size_factor,
    modern_zodiac_cluster_scale,
};
use serde_json::Value;

fn cases() -> Value {
    let path: PathBuf = [
        env!("CARGO_MANIFEST_DIR"),
        "validation/references",
        "reference-ink-metrics",
        "cases.json",
    ]
    .iter()
    .collect();
    let text = std::fs::read_to_string(&path).expect("read ink-metrics reference");
    serde_json::from_str(&text).expect("parse ink-metrics reference")
}

fn f64_value(value: &Value) -> f64 {
    value.as_f64().expect("float field")
}

fn pair(value: &Value) -> (f64, f64) {
    let items = value.as_array().expect("pair array");
    assert_eq!(items.len(), 2, "pair has two entries");
    (f64_value(&items[0]), f64_value(&items[1]))
}

fn sign_from_code(code: &str) -> Sign {
    match code {
        "Ari" => Sign::Ari,
        "Tau" => Sign::Tau,
        "Gem" => Sign::Gem,
        "Can" => Sign::Can,
        "Leo" => Sign::Leo,
        "Vir" => Sign::Vir,
        "Lib" => Sign::Lib,
        "Sco" => Sign::Sco,
        "Sag" => Sign::Sag,
        "Cap" => Sign::Cap,
        "Aqu" => Sign::Aqu,
        "Pis" => Sign::Pis,
        other => panic!("unknown sign code {other}"),
    }
}

fn point_type_from_name(name: &str) -> PointType {
    match name {
        "AstrologicalPoint" => PointType::AstrologicalPoint,
        "House" => PointType::House,
        "Midpoint" => PointType::Midpoint,
        other => panic!("unknown point type {other}"),
    }
}

fn motion_state_from_name(name: &str) -> MotionState {
    match name {
        "stationary_direct" => MotionState::StationaryDirect,
        "stationary_retrograde" => MotionState::StationaryRetrograde,
        other => panic!("unexpected motion state {other}"),
    }
}

/// Rebuild the stub point the dumper ran the real `_cluster_row_profile` over.
///
/// The dumper passes `position` (degrees within the sign) straight through, so
/// the reconstruction writes the reference floats verbatim instead of
/// re-deriving them from an absolute longitude (which could round a least
/// significant bit off the truncation-sensitive row texts). `quality`,
/// `element`, `abs_pos` and `emoji` are unused by the profile and come from a
/// throwaway `point_from_degree` in the same sign.
fn stub_point(spec: &Value) -> ChartPoint {
    let name = spec["name"].as_str().expect("point name");
    let sign = sign_from_code(spec["sign"].as_str().expect("sign code"));
    let representative = f64::from(sign.number()) * 30.0 + 1.0;
    let point_type = point_type_from_name(spec["point_type"].as_str().expect("point type"));
    let mut point = point_from_degree(representative, name, point_type)
        .expect("stub point builds")
        .clone();
    point.name = name.to_owned();
    point.point_type = point_type;
    point.sign = sign;
    point.sign_num = sign.number();
    point.quality = sign.quality();
    point.element = sign.element();
    point.position = f64_value(&spec["position"]);
    point.retrograde = spec["retrograde"].as_bool();
    point.motion_state = spec["motion_state"].as_str().map(motion_state_from_name);
    point
}

fn scales_for(key: &str) -> ModernScaleConfig {
    match key {
        "natal" => ModernScaleConfig {
            planet_scale_base: MODERN_PLANET_SCALE_BASE,
            degrees_font_size: MODERN_DEGREES_FONT_SIZE,
            sign_scale_base: MODERN_SIGN_SCALE_BASE,
            minutes_font_size: MODERN_MINUTES_FONT_SIZE,
            rx_font_size: MODERN_RX_FONT_SIZE,
        },
        "dual" => ModernScaleConfig {
            planet_scale_base: MODERN_SYN_PLANET_SCALE,
            degrees_font_size: MODERN_SYN_DEGREES_FONT_SIZE,
            sign_scale_base: MODERN_SYN_SIGN_SCALE,
            minutes_font_size: MODERN_SYN_MINUTES_FONT_SIZE,
            rx_font_size: MODERN_SYN_RX_FONT_SIZE,
        },
        other => panic!("unknown scales key {other}"),
    }
}

/// A pinned ink table with its Rust lookup.
type TableLookup = (&'static str, fn(&str) -> Option<f64>);

const TABLE_CONSTS: [TableLookup; 12] = [
    (
        "GLYPH_INK_HALF_WIDTH",
        kerykeion_core::rendering::glyph_ink_metrics::glyph_ink_half_width,
    ),
    (
        "GLYPH_INK_HALF_HEIGHT",
        kerykeion_core::rendering::glyph_ink_metrics::glyph_ink_half_height,
    ),
    (
        "SIGN_INK_HALF_WIDTH",
        kerykeion_core::rendering::glyph_ink_metrics::sign_ink_half_width,
    ),
    (
        "SIGN_INK_HALF_HEIGHT",
        kerykeion_core::rendering::glyph_ink_metrics::sign_ink_half_height,
    ),
    (
        "TEXT_INK_HALF_WIDTH",
        kerykeion_core::rendering::glyph_ink_metrics::text_ink_half_width,
    ),
    (
        "TEXT_INK_HALF_HEIGHT",
        kerykeion_core::rendering::glyph_ink_metrics::text_ink_half_height,
    ),
    (
        "GLYPH_INK_CENTRE",
        kerykeion_core::rendering::glyph_ink_metrics::glyph_ink_centre,
    ),
    (
        "SIGN_INK_CENTRE",
        kerykeion_core::rendering::glyph_ink_metrics::sign_ink_centre,
    ),
    (
        "TEXT_INK_CENTRE",
        kerykeion_core::rendering::glyph_ink_metrics::text_ink_centre,
    ),
    (
        "GLYPH_INK_CENTRE_Y",
        kerykeion_core::rendering::glyph_ink_metrics::glyph_ink_centre_y,
    ),
    (
        "SIGN_INK_CENTRE_Y",
        kerykeion_core::rendering::glyph_ink_metrics::sign_ink_centre_y,
    ),
    (
        "TEXT_INK_CENTRE_Y",
        kerykeion_core::rendering::glyph_ink_metrics::text_ink_centre_y,
    ),
];

#[test]
fn ink_tables_and_fallbacks_byte_exact() {
    let reference = cases();
    assert_eq!(
        f64_value(&reference["reference_font_size"]),
        TEXT_INK_REFERENCE_FONT_SIZE,
        "reference font size"
    );
    let tables = reference["tables"].as_object().expect("tables map");
    for (name, lookup) in TABLE_CONSTS {
        let entries = tables[name].as_object().expect("table entries");
        let mut seen = 0_usize;
        for (key, expected) in entries {
            assert_eq!(
                lookup(key),
                Some(f64_value(expected)),
                "table {name} key {key}"
            );
            seen += 1;
        }
        assert!(seen > 0, "table {name} is non-empty");
        // No silent extra keys: the lookup misses a probe no table carries.
        assert_eq!(
            lookup("definitely-not-a-key"),
            None,
            "table {name} miss arm"
        );
    }
    assert_eq!(
        tables["GLYPH_INK_HALF_WIDTH"]
            .as_object()
            .expect("glyph width")
            .len(),
        56,
        "glyph table size pins additions/removals"
    );
    assert_eq!(
        tables["TEXT_INK_HALF_WIDTH"]
            .as_object()
            .expect("text width")
            .len(),
        91,
        "text catalog size pins additions/removals"
    );
    assert_eq!(
        pair(&reference["fallbacks"]["glyph"]),
        fallback_glyph_ink(),
        "glyph fallback"
    );
    assert_eq!(
        pair(&reference["fallbacks"]["sign"]),
        fallback_sign_ink(),
        "sign fallback"
    );
    assert_eq!(
        pair(&reference["fallbacks"]["text"]),
        fallback_text_ink(),
        "text fallback"
    );

    // The scale maps the profile closes over travel with the reference so a
    // future table edit fails here rather than surfacing as a profile drift.
    let glyph_map = reference["glyph_scale_map"]
        .as_object()
        .expect("glyph scale map");
    for (key, expected) in glyph_map {
        assert_eq!(
            modern_glyph_size_factor(key),
            f64_value(expected),
            "glyph scale {key}"
        );
    }
    let zodiac_map = reference["zodiac_inner_scale_map"]
        .as_object()
        .expect("zodiac scale map");
    for (key, expected) in zodiac_map {
        assert_eq!(
            modern_zodiac_cluster_scale(key),
            f64_value(expected),
            "zodiac scale {key}"
        );
    }
}

#[test]
fn text_ink_reach_byte_exact() {
    let reference = cases();
    let reach_cases = reference["reach_cases"].as_array().expect("reach cases");
    assert_eq!(reach_cases.len(), 64, "reach case count pins the battery");
    for case in reach_cases {
        let text = case["text"].as_str().expect("reach text");
        let font_size = f64_value(&case["font_size"]);
        assert_eq!(
            text_ink_reach(text, font_size),
            pair(&case["reach"]),
            "reach of {text:?} at {font_size}"
        );
    }
}

#[test]
fn text_ink_offset_byte_exact() {
    let reference = cases();
    let offset_cases = reference["offset_cases"].as_array().expect("offset cases");
    assert_eq!(offset_cases.len(), 16, "offset case count pins the battery");
    for case in offset_cases {
        let text = case["text"].as_str().expect("offset text");
        let font_size = f64_value(&case["font_size"]);
        assert_eq!(
            text_ink_offset(text, font_size),
            f64_value(&case["offset"]),
            "offset of {text:?} at {font_size}"
        );
    }
}

#[test]
fn cluster_row_profiles_byte_exact() {
    let reference = cases();
    let profile_cases = reference["profile_cases"]
        .as_array()
        .expect("profile cases");
    assert_eq!(
        profile_cases.len(),
        40,
        "profile case count pins the battery"
    );
    for case in profile_cases {
        let point = stub_point(&case["spec"]);
        let scales = scales_for(case["scales"].as_str().expect("scales key"));
        let show = case["show_motion_state"].as_bool().expect("show flag");
        let profile = cluster_row_profile(&point, scales, show).unwrap();
        let label = format!(
            "{}/{}/show={show}",
            case["point"].as_str().expect("point key"),
            case["scales"].as_str().expect("scales key"),
        );
        assert_eq!(profile.glyph, pair(&case["glyph"]), "glyph row {label}");
        assert_eq!(
            profile.degrees,
            pair(&case["degrees"]),
            "degrees row {label}"
        );
        assert_eq!(profile.sign, pair(&case["sign"]), "sign row {label}");
        assert_eq!(
            profile.minutes,
            pair(&case["minutes"]),
            "minutes row {label}"
        );
        assert_eq!(
            profile.rx,
            case["rx"].as_array().map(|_| pair(&case["rx"])),
            "marker row {label}"
        );
    }
}
