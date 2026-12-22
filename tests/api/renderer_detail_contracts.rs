//! Public side-grid, modern divider and packaged SVG resource contracts.

use kerykeion_core::configuration::translations::{ChartLanguage, Translator};
use kerykeion_core::foundation::angles::point_from_degree;
use kerykeion_core::foundation::points::PointType;
use kerykeion_core::rendering::chart_assets::{ASSET_MANIFEST, ChartTemplateName, ChartThemeName};
use kerykeion_core::rendering::glyph_metrics::block_ceiling;
use kerykeion_core::rendering::modern_planet_ring::{
    DimCluster, cusp_line_svg, house_division_lines, reading_span_on_line,
};
use kerykeion_core::rendering::modern_profiles::ClusterRowProfile;
use kerykeion_core::rendering::modern_separation::ClusterRowRadii;
use kerykeion_core::rendering::side_grids::{
    calculate_moon_phase_chart_params, draw_gauquelin_grid_with_ink,
    gauquelin_grid_carries_oob_badges, is_double_chart_type, is_transit_like_header,
    planet_grid_column_width_at_font,
};
use kerykeion_core::subjects::chart_data::ChartType;

#[test]
fn side_grid_type_policy_keeps_dual_headers_and_transit_headers_distinct() {
    use ChartType::{
        Composite, DualReturnChart, Natal, Progression, SingleReturnChart, Synastry, Transit,
    };
    let cases = [
        (Natal, false, false),
        (Synastry, true, false),
        (Transit, true, true),
        (Composite, false, false),
        (DualReturnChart, true, false),
        (SingleReturnChart, false, false),
        (Progression, true, true),
    ];
    for (chart, dual, transit_header) in cases {
        assert_eq!(is_double_chart_type(chart), dual, "{chart:?}");
        assert_eq!(is_transit_like_header(chart), transit_header, "{chart:?}");
    }
}

#[test]
fn moon_icon_parameters_keep_the_signed_terminator_and_exact_endpoints() {
    for (elongation, angle, illuminated, radius) in [
        (0.0, 0.0, 0.0_f64, 10.0_f64),
        (-180.0, 180.0, 1.0, -10.0),
        (540.0, 180.0, 1.0, -10.0),
        (720.0, 0.0, 0.0, 10.0),
    ] {
        let params = calculate_moon_phase_chart_params(elongation).unwrap();
        assert_eq!(params.phase_angle, angle);
        assert_eq!(params.illuminated_fraction.to_bits(), illuminated.to_bits());
        assert_eq!(params.shadow_ellipse_rx.to_bits(), radius.to_bits());
    }
}

#[test]
fn public_gauquelin_table_applies_plus_zone_ink_and_actual_badge_presence() {
    let translator = Translator::new(ChartLanguage::En);
    let mut sun = point_from_degree(12.25, "Sun", PointType::AstrologicalPoint).unwrap();
    sun.gauquelin_sector = Some(9.25);
    sun.is_out_of_bounds = Some(true);
    let mut moon = point_from_degree(13.25, "Moon", PointType::AstrologicalPoint).unwrap();
    moon.gauquelin_sector = Some(14.50);
    moon.is_out_of_bounds = Some(false);
    let absent = point_from_degree(14.25, "Mercury", PointType::AstrologicalPoint).unwrap();
    assert!(gauquelin_grid_carries_oob_badges(&[&sun, &moon], true));
    assert!(!gauquelin_grid_carries_oob_badges(&[&sun, &moon], false));
    assert!(!gauquelin_grid_carries_oob_badges(&[&moon, &absent], true));

    let draw = |points: &[&kerykeion_core::foundation::models::ChartPoint], show| {
        draw_gauquelin_grid_with_ink(
            points,
            "ink",
            30,
            40,
            show,
            Some(&translator),
            "warning-ink",
        )
        .unwrap()
    };
    assert_eq!(draw(&[&absent], true), "");
    let visible = draw(&[&sun, &absent, &moon], true);
    assert!(visible.starts_with("<g transform=\"translate(30,40)\">"));
    assert!(visible.contains("x=\"238\""));
    assert!(visible.contains("fill:warning-ink; font-size:10px; font-weight:bold;\">9.25"));
    assert!(visible.contains("fill:ink; font-size:10px; font-weight:normal;\">14.50"));
    assert_eq!(visible.matches("warning-ink").count(), 1);
    assert_eq!(visible.matches(" OOB").count(), 1);
    assert!(!visible.contains("Mercury"));
    assert!(visible.find(">Sun</text>").unwrap() < visible.find(">Moon</text>").unwrap());
    let hidden = draw(&[&sun, &moon], false);
    assert!(hidden.contains("x=\"212\""));
    assert!(!hidden.contains(" OOB"));
    assert!(draw(&[&moon], true).contains("x=\"212\""));
}

#[test]
fn column_budget_and_font_block_advances_preserve_their_boundaries() {
    for (code_point, em) in [
        (0x0000, 1.02_f64),
        (0x00ff, 1.02),
        (0x0100, 1.34),
        (0x01ff, 1.34),
        (0x0200, 1.04),
        (0x1f600, 2.26),
        (u32::MAX, 2.26),
    ] {
        assert_eq!(block_ceiling(code_point).to_bits(), em.to_bits());
    }

    let names = ["11111".to_owned(), "1".to_owned()];
    assert_eq!(planet_grid_column_width_at_font(&names, false, 10.0), 125);
    assert_eq!(planet_grid_column_width_at_font(&names, false, 20.0), 151);
    assert!(planet_grid_column_width_at_font(&names, true, 20.0) > 151);
    assert_eq!(planet_grid_column_width_at_font(&[], false, 20.0), 125);
}

#[test]
fn modern_dividers_keep_a_continuous_dim_span_and_ordered_angular_widths() {
    let radii = ClusterRowRadii {
        glyph: 40.0,
        degrees: 36.0,
        sign: 32.0,
        minutes: 28.0,
        rx: 24.0,
    };
    let reach = (0.25, 0.5);
    let cluster = DimCluster {
        display_angle: 0.0,
        profile: Some(ClusterRowProfile {
            glyph: reach,
            degrees: reach,
            sign: reach,
            minutes: reach,
            rx: None,
        }),
    };
    assert_eq!(
        reading_span_on_line(0.0, 5.0, 28.0, &[cluster], &radii).unwrap(),
        Some((9.05, 22.95))
    );
    assert_eq!(
        reading_span_on_line(0.0, 9.5, 22.0, &[cluster], &radii).unwrap(),
        Some((9.5, 22.0))
    );
    assert_eq!(
        reading_span_on_line(90.0, 5.0, 28.0, &[cluster], &radii).unwrap(),
        None
    );
    let unprofiled = DimCluster {
        profile: None,
        ..cluster
    };
    assert_eq!(
        reading_span_on_line(0.0, 5.0, 28.0, &[unprofiled], &radii).unwrap(),
        None
    );

    let svg = cusp_line_svg(0.0, 0.6, 5.0, 28.0, &[cluster], Some(&radii), "dim-ink").unwrap();
    let segments: Vec<_> = svg.lines().collect();
    assert_eq!(segments.len(), 3);
    assert!(segments[0].contains("y1=\"5.000\" x2=\"50.0\" y2=\"9.050\""));
    assert!(segments[1].contains("y1=\"9.050\" x2=\"50.0\" y2=\"22.950\" stroke=\"dim-ink\""));
    assert!(segments[2].contains("y1=\"22.950\" x2=\"50.0\" y2=\"28.000\""));
    assert_eq!(svg.matches("rotate(-0.000000 50.0 50.0)").count(), 3);
    let whole = cusp_line_svg(0.0, 0.6, 28.0, 5.0, &[cluster], None, "dim-ink").unwrap();
    assert!(whole.contains("y1=\"28.0\" x2=\"50.0\" y2=\"5.0\""));
    assert_eq!(whole.lines().count(), 1);
    assert!(!whole.contains("dim-ink"));

    let cusps: Vec<f64> = (0..12).map(|index| f64::from(index) * 30.0).collect();
    let all = house_division_lines(&cusps, 180.0, 5.0, 28.0, &[], &radii, "dim-ink").unwrap();
    let lines: Vec<_> = all.lines().collect();
    assert_eq!(lines.len(), 12);
    for (index, (line, angle)) in lines.iter().zip(cusps).enumerate() {
        let width = if index % 3 == 0 { "0.6" } else { "0.07" };
        assert!(line.contains(&format!("stroke-width=\"{width}\"")));
        assert!(line.contains(&format!("rotate(-{angle:.6} 50.0 50.0)")));
    }
}

#[test]
fn asset_manifest_preserves_upstream_paths_and_independently_recorded_digests() {
    use ChartTemplateName::{AspectGridOnly, Chart, ModernWheel, WheelOnly};
    use ChartThemeName::{BlackAndWhite, Classic, Dark};
    let templates = [
        (Chart, "kerykeion/charts/templates/chart.xml"),
        (ModernWheel, "kerykeion/charts/templates/modern_wheel.xml"),
        (WheelOnly, "kerykeion/charts/templates/wheel_only.xml"),
        (
            AspectGridOnly,
            "kerykeion/charts/templates/aspect_grid_only.xml",
        ),
    ];
    let themes = [
        (Classic, "kerykeion/charts/themes/classic.css"),
        (Dark, "kerykeion/charts/themes/dark.css"),
        (BlackAndWhite, "kerykeion/charts/themes/black-and-white.css"),
    ];
    for (template, expected) in templates {
        assert_eq!(template.source_path(), expected);
    }
    for (theme, expected) in themes {
        assert_eq!(theme.source_path(), expected);
    }
    let paths = templates
        .into_iter()
        .map(|(_, path)| path)
        .chain(themes.into_iter().map(|(_, path)| path))
        .chain([
            "NOTICE",
            "licenses/NotoSans-OFL.txt",
            "licenses/NotoSansSymbols2-OFL.txt",
        ]);
    // SHA-256 values checked separately over the release's packaged bytes.
    let digests = [
        "6420f107562c11964555c1bd8bd4e3a547200e919f118030c7dafffea48c3fe8",
        "f0a9ebf209d133e1036b47947303398aa4b88836016fecc803ab485588ce07f5",
        "61f2a838d95e2908271d48383a12e075e6448780ddd88a5fb8b1274b3c16b50d",
        "74f061236f78480169a66665e03039cc39f88a52a62aef81f45c9bb042d4dba1",
        "d1e8a69cd1cfd67f84cba3da8d19874b92ffeb42cf4ea350fa21ddade911c6ae",
        "ea295623908552dfa2470694e9c9d2b288f3a343f603ae3c88ab5cac676c1a51",
        "94e75f04b2323f8d590def4261bea62f0ec900ed82815035cdd606e9103b8649",
        "fc676f76db6891e5182c921332e30f041333eceaac32fb49e4a3550d9332f57a",
        "4bcd2048d7290dab388dae758e5b2f9a1cc66822e619257d4372ad9e5087ef70",
        "5e04a224d33901175b4efa8b8276b2b87830939f46697b51efea416cab2268ae",
    ];
    assert_eq!(ASSET_MANIFEST.len(), digests.len());
    for (record, (path, digest)) in ASSET_MANIFEST.iter().zip(paths.zip(digests)) {
        assert_eq!(record.source_path, path, "{}", record.local_path);
        assert_eq!(record.sha256, digest, "{}", record.local_path);
    }
}
