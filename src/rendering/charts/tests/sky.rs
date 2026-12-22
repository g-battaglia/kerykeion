//! Check that chart labels and geometry reflect the subject ephemeris data.

use super::*;

#[test]
fn single_wheel_external_view_uses_reduced_scale_and_station_ink() {
    // External view shrinks glyphs ×0.8; a stopping body takes the
    // glyph foot with its station mark when `show_motion_state` is
    // set, otherwise a retrograde body keeps the ℞.
    let mut mars = point_from_degree(280.0, "Mars", PointType::AstrologicalPoint).unwrap();
    mars.retrograde = Some(true);
    mars.motion_state = Some(MotionState::StationaryRetrograde);
    let points = vec![&mars];
    let settings = vec![DualPointSetting::new("Mars", "#ff0000")];
    let svg = draw_classic_planets(
        &points,
        &settings,
        ClassicPlanetLayout {
            radius: MAIN_RADIUS,
            third: SINGLE_WHEEL_THIRD_CIRCLE,
            seventh: 300.0,
            kind: ChartType::Natal,
            first_circle: Some(crate::rendering::charts::SINGLE_WHEEL_FIRST_CIRCLE),
            external: true,
            show: false,
            motion: true,
        },
    )
    .unwrap();
    assert!(svg.contains("scale(0.8)"), "{svg}");
    assert!(svg.contains(">SR</text>"), "{svg}");
    assert!(!svg.contains("#retrograde"), "{svg}");
    let plain = draw_classic_planets(
        &points,
        &settings,
        ClassicPlanetLayout {
            radius: MAIN_RADIUS,
            third: SINGLE_WHEEL_THIRD_CIRCLE,
            seventh: 300.0,
            kind: ChartType::Natal,
            first_circle: Some(crate::rendering::charts::SINGLE_WHEEL_FIRST_CIRCLE),
            external: true,
            show: false,
            motion: false,
        },
    )
    .unwrap();
    assert!(plain.contains("#retrograde"), "{plain}");
    assert!(!plain.contains(">SR</text>"), "{plain}");
}

#[test]
fn style_and_glyph_size_vocabularies() {
    assert_eq!(ChartStyle::parse("classic").unwrap(), ChartStyle::Classic);
    assert_eq!(GlyphSize::parse("large").unwrap(), GlyphSize::Large);
    assert!(ChartStyle::parse("CLASSIC").is_err());
    assert!(GlyphSize::parse("huge").is_err());
}
