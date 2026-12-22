//! Contracts of the public Classic wheel fragments and their typed inputs.

use kerykeion_core::analysis::aspects::{Aspect, AspectMovement};
use kerykeion_core::foundation::angles::point_from_degree;
use kerykeion_core::foundation::error::KerykeionError;
use kerykeion_core::foundation::models::ChartPoint;
use kerykeion_core::foundation::points::PointType;
use kerykeion_core::rendering::aspect_grids::AspectListError;
use kerykeion_core::rendering::charts::{
    ClassicAspectLineLayout, ClassicCuspLayout, ClassicCuspPalette, ClassicHouseSectorInput,
    ClassicLayoutDiagnostic, ClassicPlanetLayout, ClassicPointSetting, DoubleChartAspectGridType,
    DualPointSetting, DualWidthInputs, StateNumber, StructuralCircle, VerticalOffsets,
    classic_gauquelin_mid_offset, draw_dual_house_sectors_outer, draw_dual_inner_indicators,
    draw_gauquelin_sector_hit_areas, draw_gauquelin_sector_hit_areas_with_radii,
    draw_house_sectors, draw_supplied_planets, draw_supplied_planets_with_diagnostics,
    draw_zodiac_slice, dual_required_width, right_panel_aspect_params,
    secondary_indicator_display_adjustments, supplied_aspect_line, supplied_circle,
    supplied_house_cusps, supplied_house_sectors, supplied_zodiac_slice,
    validate_classic_secondary,
};
use kerykeion_core::subjects::chart_data::ChartType;
use std::sync::Mutex;

#[test]
fn typed_circles_keep_numeric_kind_offsets_and_layer_order() {
    use StateNumber::{Float, Integer};
    use StructuralCircle::{Background, First, Second, Third, Transit};

    let render = |kind, radius, offset, chart_type| {
        supplied_circle(kind, radius, offset, "#abc123", "#def456", chart_type)
    };
    let wide = Integer(9_007_199_254_740_993);
    let Integer(value) = wide else {
        unreachable!("the supplied radius is an integer");
    };
    assert_eq!(value, 9_007_199_254_740_993);
    assert_eq!(
        render(Background, wide, None, ChartType::Natal).unwrap(),
        r#"<circle cx="9007199254740993" cy="9007199254740993" r="9007199254740993" style="fill: #def456; stroke: #abc123; stroke-width: 1px;" />"#
    );
    assert!(
        render(Background, Float(240.0), None, ChartType::Natal)
            .unwrap()
            .contains(r#"cx="240.0" cy="240.0" r="240.0""#)
    );

    for (kind, missing, single_radius, dual_radius, dual_style) in [
        (First, "c1 is None", 229, 204, "fill: none;"),
        (Second, "c2 is None", 229, 168, "fill-opacity:.4;"),
    ] {
        assert_eq!(
            render(kind, Integer(240), None, ChartType::Natal),
            Err(AspectListError::Application(
                KerykeionError::InvalidConfiguration(missing.into())
            ))
        );
        let single = render(kind, Integer(240), Some(Integer(11)), ChartType::Natal).unwrap();
        assert!(
            single.contains(&format!(r#"r="{single_radius}""#)),
            "{single}"
        );
        let dual = render(kind, Integer(240), Some(Integer(11)), ChartType::Synastry).unwrap();
        assert!(dual.contains(&format!(r#"r="{dual_radius}""#)), "{dual}");
        assert!(dual.contains(dual_style), "{dual}");
    }
    let third = render(Third, Integer(240), Some(Integer(11)), ChartType::Synastry).unwrap();
    assert!(
        third.contains(r#"r="80" style="fill: #def456; fill-opacity:.8;"#),
        "{third}"
    );
    let transit = render(Transit, Integer(240), None, ChartType::Transit).unwrap();
    let band = transit
        .find(r#"r="222" style="fill: none; stroke: #def456; stroke-width: 36px;"#)
        .unwrap();
    let line = transit
        .find(r#"r="240" style="fill: none; stroke: #abc123; stroke-width: 1px;"#)
        .unwrap();
    assert!(band < line);
}

#[test]
fn typed_zodiac_slices_preserve_metadata_and_distinct_dual_insets() {
    use StateNumber::{Float, Integer};
    let style = "fill: #abc123";
    let single = supplied_zodiac_slice(
        Integer(24),
        ChartType::Natal,
        180.0,
        0,
        Integer(240),
        style,
        "Ari",
    );
    let dual = supplied_zodiac_slice(
        Integer(24),
        ChartType::Synastry,
        180.0,
        0,
        Integer(240),
        style,
        "Ari",
    );
    for svg in [&single, &dual] {
        assert!(svg.contains(r#"<g kr:node="ZodiacSign" kr:sign="Ari" kr:signnumber="0">"#));
        assert!(svg.contains(r##"xlink:href="#Ari""##));
        assert!(svg.contains(r#"style="fill: #abc123""#));
    }
    assert!(single.contains("M240,240") && single.contains("A216,216"));
    assert!(dual.contains("M240,240") && dual.contains("A240,240"));

    for (chart_type, is_dual) in [(ChartType::Natal, false), (ChartType::Synastry, true)] {
        assert_eq!(
            supplied_zodiac_slice(
                Float(24.0),
                chart_type,
                180.0,
                0,
                Float(240.0),
                style,
                "Ari"
            ),
            draw_zodiac_slice(24.0, is_dual, 180.0, 0, 240.0, style, "Ari")
        );
    }
}

#[test]
fn supplied_and_ordinary_house_fragments_share_cusp_ownership() {
    use StateNumber::{Float, Integer};
    let axes = ["#A1", "#A2", "#A3", "#A4"];
    let inks = ["#base", axes[0], axes[1], axes[2], axes[3]];
    let mut houses: Vec<ChartPoint> = (0..12)
        .map(|i| {
            point_from_degree(
                f64::from(i) * 30.0 + 0.25,
                &format!("House_{i}"),
                PointType::House,
            )
            .unwrap()
        })
        .collect();
    houses[0] = point_from_degree(0.75, "House_0", PointType::House).unwrap();
    let cusps: Vec<_> = houses.iter().map(|p| p.abs_pos).collect();
    let houses: Vec<_> = houses.iter().collect();
    let seventh = cusps[6];

    let ordinary = draw_house_sectors(&cusps, 240.0, 24.0, seventh, &axes, inks[0]).unwrap();
    assert_eq!(
        ordinary,
        supplied_house_sectors(ClassicHouseSectorInput {
            radius: Float(240.0),
            cusps: &cusps,
            c1: Float(24.0),
            c3: Float(120.0),
            kind: ChartType::Natal,
            owner: None,
            seventh: None,
            outer_offset: None,
            inner_offset: None,
            quantize: true
        })
        .unwrap()
    );
    assert_eq!(ordinary.matches(r#"kr:node="HouseSector""#).count(), 12);
    assert!(ordinary.contains(" A 216.0,216.0 ") && ordinary.contains(" A 120.0,120.0 "));
    assert!(!ordinary.contains("kr:horoscope"));

    let outer = draw_dual_house_sectors_outer(&cusps, 240.0, seventh, &axes, inks[0]).unwrap();
    assert_eq!(
        outer,
        supplied_house_sectors(ClassicHouseSectorInput {
            radius: Float(240.0),
            cusps: &cusps,
            c1: Float(24.0),
            c3: Float(120.0),
            kind: ChartType::Synastry,
            owner: Some("1"),
            seventh: Some(seventh),
            outer_offset: Some(Float(36.0)),
            inner_offset: Some(Float(72.0)),
            quantize: false
        })
        .unwrap()
    );
    assert_eq!(outer.matches(r#"kr:horoscope="1""#).count(), 12);
    assert!(outer.contains(" A 204.0,204.0 ") && outer.contains(" A 168.0,168.0 "));
    let override_radii = supplied_house_sectors(ClassicHouseSectorInput {
        radius: Integer(240),
        cusps: &cusps,
        c1: Integer(24),
        c3: Integer(120),
        kind: ChartType::Synastry,
        owner: Some("supplied"),
        seventh: Some(seventh),
        outer_offset: Some(Integer(40)),
        inner_offset: Some(Integer(90)),
        quantize: false,
    })
    .unwrap();
    assert_eq!(
        override_radii.matches(r#"kr:horoscope="supplied""#).count(),
        12
    );
    assert!(override_radii.contains(" A 200,200 ") && override_radii.contains(" A 150,150 "));
    assert_eq!(
        draw_house_sectors(&cusps[..6], 240.0, 24.0, seventh, &axes, inks[0]),
        Err(AspectListError::Index("list index out of range"))
    );

    let single = supplied_house_cusps(
        &houses,
        None,
        ClassicCuspPalette {
            standard: inks[0],
            axis: axes,
            transit: None,
        },
        ClassicCuspLayout {
            radius: 240.0,
            c1: 24.0,
            c3: 120.0,
            external: false,
        },
        ChartType::Natal,
    )
    .unwrap();
    let double = supplied_house_cusps(
        &houses,
        Some(&houses),
        ClassicCuspPalette {
            standard: inks[0],
            axis: axes,
            transit: Some("#outer"),
        },
        ClassicCuspLayout {
            radius: 240.0,
            c1: 24.0,
            c3: 120.0,
            external: false,
        },
        ChartType::Synastry,
    )
    .unwrap();
    assert_eq!(single.matches(r#"kr:node="Cusp""#).count(), 12);
    assert_eq!(double.matches(r#"kr:node="Cusp""#).count(), 24);
    assert_eq!(double.matches(r#"kr:horoscope="1""#).count(), 24);
    assert!(double.contains("stroke: #outer;"));
    for ink in axes {
        assert_eq!(single.matches(&format!("stroke: {ink};")).count(), 1);
        assert_eq!(double.matches(&format!("stroke: {ink};")).count(), 2);
    }
    assert_eq!(
        supplied_house_cusps(&houses, Some(&houses), ClassicCuspPalette { standard: inks[0], axis: axes, transit: None }, ClassicCuspLayout { radius: 240.0, c1: 24.0, c3: 120.0, external: false }, ChartType::Synastry),
        Err(AspectListError::Application(KerykeionError::InvalidConfiguration(
            "second_subject_houses_list or transit_house_cusp_color is None for dual-wheel chart".into()
        )))
    );
}

#[test]
fn gauquelin_fragments_keep_descending_wedges_and_supplied_radius_kinds() {
    use StateNumber::{Float, Integer};
    let cusps: Vec<_> = (0..36).map(|i| 350.0 - f64::from(i) * 10.0).collect();
    assert_eq!(
        classic_gauquelin_mid_offset(&cusps, 0).unwrap().to_bits(),
        345.0_f64.to_bits()
    );
    assert_eq!(
        classic_gauquelin_mid_offset(&cusps, 35).unwrap().to_bits(),
        355.0_f64.to_bits()
    );
    assert_eq!(
        classic_gauquelin_mid_offset(&cusps, 36),
        Err(AspectListError::Index("list index out of range"))
    );

    let integers = draw_gauquelin_sector_hit_areas_with_radii(
        Integer(240),
        Integer(24),
        Integer(120),
        180.0,
        Some(&cusps),
    )
    .unwrap();
    let floats = draw_gauquelin_sector_hit_areas_with_radii(
        Float(240.0),
        Float(24.0),
        Float(120.0),
        180.0,
        Some(&cusps),
    )
    .unwrap();
    assert_eq!(
        integers,
        draw_gauquelin_sector_hit_areas(240.0, 24.0, 120.0, 180.0, Some(&cusps)).unwrap()
    );
    assert_eq!(integers.matches(" A 216,216 0 0,1 ").count(), 36);
    assert_eq!(integers.matches(" A 120,120 0 0,0 ").count(), 36);
    assert_eq!(floats.matches(" A 216.0,216.0 0 0,1 ").count(), 36);
    assert_eq!(floats.matches(" A 120.0,120.0 0 0,0 ").count(), 36);
    for sector in 1..=36 {
        let tag = format!("kr:node=\"GauquelinSector\" kr:sector=\"{sector}\"");
        assert_eq!(integers.matches(&tag).count(), 1);
    }
}

#[test]
fn classic_point_rows_and_diagnostics_keep_typed_inputs_and_failure_order() {
    let points = [(4.0, "Sun"), (5.0, "Moon"), (60.0, "Mars")].map(|(longitude, name)| {
        point_from_degree(longitude, name, PointType::AstrologicalPoint).unwrap()
    });
    let refs = [&points[0], &points[1], &points[2]];
    let settings = [
        ClassicPointSetting {
            name: "Sun".into(),
            color: "#123456".into(),
            label: "custom Sun".into(),
            glyph_id: Some("FixedStar".into()),
        },
        ClassicPointSetting {
            name: "Moon".into(),
            color: "#abcdef".into(),
            label: "custom Moon".into(),
            glyph_id: None,
        },
        ClassicPointSetting {
            name: "Saturn".into(),
            color: "#a1b2c3".into(),
            label: "isolated".into(),
            glyph_id: None,
        },
    ];

    let baseline = draw_supplied_planets(
        &refs,
        &settings,
        None,
        ClassicPlanetLayout {
            radius: 240.0,
            third: 120.0,
            seventh: 180.0,
            kind: ChartType::Natal,
            first_circle: Some(0.0),
            external: false,
            show: true,
            motion: false,
        },
    )
    .unwrap();
    let messages = Mutex::new(Vec::new());
    let rendered = draw_supplied_planets_with_diagnostics(
        &refs,
        &settings,
        None,
        ClassicPlanetLayout {
            radius: 240.0,
            third: 120.0,
            seventh: 180.0,
            kind: ChartType::Natal,
            first_circle: Some(0.0),
            external: false,
            show: true,
            motion: false,
        },
        Some(&|record: &ClassicLayoutDiagnostic| {
            messages.lock().unwrap().push(record.message.clone());
            Ok(())
        }),
    )
    .unwrap();
    assert_eq!(rendered, baseline);
    assert_eq!(
        messages.into_inner().unwrap(),
        [
            "Layout overlap groups",
            "  group 1: custom Sun(4.00) custom Moon(5.00)"
        ]
    );
    assert!(rendered.contains(r##"xlink:href="#FixedStar""##));
    assert!(rendered.contains(r##"xlink:href="#Saturn""##));
    assert!(rendered.contains(r#"kr:slug="Mars""#));
    assert!(rendered.contains("stroke: #123456;"));
    assert!(rendered.contains("fill: #abcdef;"));
    assert_eq!(rendered.matches(r#"kr:node="Indicator""#).count(), 3);

    let calls = Mutex::new(0);
    let declined = draw_supplied_planets_with_diagnostics(
        &refs,
        &settings,
        None,
        ClassicPlanetLayout {
            radius: 240.0,
            third: 120.0,
            seventh: 180.0,
            kind: ChartType::Natal,
            first_circle: Some(0.0),
            external: false,
            show: true,
            motion: false,
        },
        Some(&|record| {
            assert_eq!(record.message, "Layout overlap groups");
            *calls.lock().unwrap() += 1;
            Err(AspectListError::Value("original layout callback error"))
        }),
    );
    assert_eq!(
        declined,
        Err(AspectListError::Value("original layout callback error"))
    );
    assert_eq!(calls.into_inner().unwrap(), 1);

    assert_eq!(validate_classic_secondary(ChartType::Natal, false), Ok(()));
    assert_eq!(validate_classic_secondary(ChartType::Transit, true), Ok(()));
    let missing = AspectListError::Application(KerykeionError::InvalidConfiguration(
        "Secondary celestial points are required for Transit charts".into(),
    ));
    assert_eq!(
        validate_classic_secondary(ChartType::Transit, false),
        Err(missing.clone())
    );
    assert_eq!(
        draw_supplied_planets_with_diagnostics(
            &refs,
            &settings,
            None,
            ClassicPlanetLayout {
                radius: 240.0,
                third: 120.0,
                seventh: 180.0,
                kind: ChartType::Transit,
                first_circle: None,
                external: false,
                show: true,
                motion: false
            },
            Some(&|_| panic!("missing channel must precede the sink"))
        ),
        Err(missing)
    );
}

#[test]
fn dual_indicators_and_canvas_consume_supplied_names_offsets_and_radius() {
    let sun = point_from_degree(4.0, "Sun", PointType::AstrologicalPoint).unwrap();
    let moon = point_from_degree(5.0, "Moon", PointType::AstrologicalPoint).unwrap();
    let supplied = DualPointSetting::new("Supplied & name", "#d4e5f6");
    assert_eq!(supplied.name, "Supplied & name");
    assert_eq!(supplied.color, "#d4e5f6");
    assert_eq!(supplied.glyph_id, None);
    let svg = draw_dual_inner_indicators(&[&sun, &moon], &[supplied], 240.0, 180.0).unwrap();
    assert_eq!(svg.matches(r#"kr:node="Indicator""#).count(), 1);
    assert!(
        svg.contains(r#"kr:slug="Supplied &amp; name" kr:absoluteposition="4.0" kr:horoscope="0""#)
    );
    assert!(svg.contains(r#"class="planet-degree-line-inner""#));
    assert!(svg.contains("stroke: #d4e5f6;"));

    assert_eq!(
        secondary_indicator_display_adjustments(&[359.5, 0.5, 80.0]).unwrap(),
        [-1.0, 1.0, 0.0],
    );

    let mut offsets = VerticalOffsets::default();
    offsets.shift_top_elements(25.5);
    assert_eq!(
        offsets,
        VerticalOffsets {
            grid: 25.5,
            title: 12.75,
            elements: 12.75,
            qualities: 12.75,
            ..VerticalOffsets::default()
        }
    );

    let small = DualWidthInputs {
        chart_type: ChartType::Transit,
        mode: DoubleChartAspectGridType::List,
        right_panel: false,
        union_rows: 8,
        aspect_count: 3,
        canvas_height: 550.0,
        panel: right_panel_aspect_params(550.0, 50.0, 0.0, 990.0),
        main_radius: 240.0,
    };
    assert_eq!(dual_required_width(small).unwrap(), 1010);
    assert_eq!(
        dual_required_width(DualWidthInputs {
            main_radius: 700.0,
            ..small
        })
        .unwrap(),
        1520
    );
}

#[test]
fn supplied_aspect_threshold_controls_only_conflicting_icon_placement() {
    let aspect = Aspect {
        p1_name: "Sun".into(),
        p1_owner: "First".into(),
        p1_abs_pos: 4.0,
        p2_name: "Moon".into(),
        p2_owner: "Second".into(),
        p2_abs_pos: 94.0,
        aspect: "square".into(),
        orbit: 0.0,
        aspect_degrees: 90,
        diff: 90.0,
        p1: 0,
        p2: 1,
        p1_speed: 1.0,
        p2_speed: 12.0,
        aspect_movement: AspectMovement::Separating,
    };
    let mut positions = Vec::new();
    let layout = ClassicAspectLineLayout {
        radius: 240.0,
        aspect_ring: 120.0,
        seventh_house_degree_ut: 180.0,
        show_aspect_icons: true,
        show_aspect_movement: true,
    };
    let first = supplied_aspect_line(&aspect, "#abc123", layout, &mut positions, 16.0).unwrap();
    let collision = supplied_aspect_line(&aspect, "#abc123", layout, &mut positions, 16.0).unwrap();
    assert_eq!(positions.len(), 1);
    assert!(first.contains(r##"xlink:href="#orb90""##));
    assert!(!collision.contains("#orb90"));
    assert!(collision.contains(r#"<line class="aspect""#));
    assert!(collision.contains("stroke-dasharray: 5 3.2;"));

    let equality = supplied_aspect_line(&aspect, "#abc123", layout, &mut positions, 0.0).unwrap();
    assert_eq!(equality, first);
    assert_eq!(positions.len(), 2);
    assert_eq!(positions[0], positions[1]);
    assert_eq!(positions[0].2, 90);
}
