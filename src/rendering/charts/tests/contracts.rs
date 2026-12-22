//! Check chart drawing contracts, including input validation and caller options.

use super::*;

#[test]
fn checked_comparison_origins_and_widths_reject_capacity_without_saturation() {
    use crate::rendering::aspect_grids::AspectListError;
    assert_eq!(
        cusp_comparison_grid_origins(1e308, 1e308),
        Err(AspectListError::Overflow(
            "integer exceeds native signed capacity"
        ))
    );
    assert_eq!(
        single_cusp_comparison_grid_origin(f64::NAN),
        Err(AspectListError::Value(
            "cannot convert float NaN to integer"
        ))
    );
    assert_eq!(
        single_required_width(1, 0, 1e307, None, 20),
        Err(AspectListError::Overflow(
            "integer exceeds native signed capacity"
        ))
    );
    assert_eq!(
        single_required_width(1, 0, 1e308, None, 20),
        Err(AspectListError::Overflow(
            "cannot convert float infinity to integer"
        ))
    );
    assert_eq!(
        house_comparison_grid_width(&[], false, false, 1e308, &[], ""),
        Err(AspectListError::Overflow(
            "integer exceeds native signed capacity"
        ))
    );
}

#[test]
fn comparison_factory_error_retains_application_source_and_false_gate() {
    use crate::rendering::aspect_grids::AspectListError;
    let mut data = synthetic_dual_data(ChartType::Synastry);
    let ChartData::Dual(dual) = &mut data else {
        unreachable!()
    };
    dual.second_subject.zodiac_type = crate::foundation::enums::ZodiacType::Sidereal;
    dual.second_subject.sidereal_mode = Some(crate::foundation::systems::SiderealMode::Lahiri);
    let expected = crate::analysis::house_comparison::HouseComparisonFactory::new(
        &dual.first_subject,
        &dual.second_subject,
        None,
    )
    .err()
    .unwrap();
    let hidden = ChartDrawer::with_options(
        &data,
        ChartDrawerOptions {
            show_house_position_comparison: false,
            show_cusp_position_comparison: false,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(hidden.dual_house_comparison().unwrap(), "");
    let visible = ChartDrawer::with_options(
        &data,
        ChartDrawerOptions {
            show_house_position_comparison: true,
            show_cusp_position_comparison: false,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(
        visible.dual_house_comparison(),
        Err(AspectListError::Application(expected.clone()))
    );
    let error = visible.render().unwrap_err();
    assert_eq!(error, AspectListError::Application(expected));
    assert!(std::error::Error::source(&error).is_some());
}

#[test]
fn fixed_width_render_does_not_evaluate_unused_checked_content_width() {
    for data in [
        synthetic_natal_data(),
        synthetic_dual_data(ChartType::Transit),
    ] {
        let drawer = ChartDrawer::with_options(
            &data,
            ChartDrawerOptions {
                auto_size: false,
                padding: i64::MAX,
                show_house_position_comparison: false,
                show_cusp_position_comparison: false,
                ..Default::default()
            },
        )
        .unwrap();
        assert!(drawer.render().unwrap().svg.contains("<svg"));
    }
}

#[test]
fn public_degree_formatter_keeps_finite_unbounded_floor() {
    assert_eq!(
        convert_decimal_to_degree_string(1e25, "1").unwrap(),
        "10000000000000000905969664°"
    );
}

#[test]
fn checked_mutable_point_errors_reach_classic_wheel_full_and_side_grids() {
    use crate::rendering::aspect_grids::AspectListError;
    for (position, expected) in [
        (
            f64::NAN,
            AspectListError::Value("cannot convert float NaN to integer"),
        ),
        (
            f64::INFINITY,
            AspectListError::Overflow("cannot convert float infinity to integer"),
        ),
    ] {
        let mut data = synthetic_dual_data(ChartType::Transit);
        let ChartData::Dual(dual) = &mut data else {
            unreachable!()
        };
        dual.second_subject.sun.as_mut().unwrap().position = position;
        let options = ChartDrawerOptions {
            style: ChartStyle::Classic,
            ..Default::default()
        };
        let drawer = ChartDrawer::with_options(&data, options.clone()).unwrap();
        assert_eq!(drawer.dual_classic_wheel_values(), Err(expected.clone()));
        assert_eq!(drawer.render_wheel().unwrap_err(), expected);
        assert_eq!(drawer.render().unwrap_err(), expected);
        assert_eq!(drawer.dual_side_grids().unwrap_err(), expected);
        // Degree labels are conditional in wheel-only rendering; side tables
        // remain separate consumers and still format positions in full output.
        let hidden = ChartDrawer::with_options(
            &data,
            ChartDrawerOptions {
                show_degree_indicators: false,
                ..options
            },
        )
        .unwrap();
        assert!(hidden.render_wheel().is_ok());
        assert_eq!(hidden.render().unwrap_err(), expected);
    }
}

#[test]
fn zodiac_checked_floor_errors_keep_comparison_and_visibility_gates() {
    use crate::foundation::enums::ZodiacType;
    use crate::rendering::aspect_grids::AspectListError;
    let mut first = synthetic_subject();
    first.ayanamsa_value = Some(f64::NAN);
    let translator = Translator::default();
    // Tropical and hidden-value rows never invoke the degree formatter.
    assert!(crate::rendering::info_rows::zodiac_info(&first, None, true, &translator).is_ok());
    first.zodiac_type = ZodiacType::Sidereal;
    assert!(crate::rendering::info_rows::zodiac_info(&first, None, false, &translator).is_ok());
    let mut second = first.clone();
    second.ayanamsa_value = None;
    assert!(
        crate::rendering::info_rows::zodiac_info(&first, Some(&second), true, &translator).is_ok()
    );
    second.ayanamsa_value = Some(f64::INFINITY);
    assert_eq!(
        crate::rendering::info_rows::zodiac_info(&first, Some(&second), true, &translator),
        Err(AspectListError::Overflow(
            "cannot convert float infinity to integer"
        ))
    );
    assert_eq!(
        crate::rendering::info_rows::zodiac_info(&first, None, true, &translator),
        Err(AspectListError::Value(
            "cannot convert float NaN to integer"
        ))
    );
    assert_eq!(
        crate::rendering::info_rows::natal_info_sections(
            &first,
            &InfoOptions {
                show_ayanamsa_value: true,
                ..Default::default()
            },
            &translator
        )
        .unwrap_err(),
        AspectListError::Value("cannot convert float NaN to integer")
    );
}

#[test]
fn checked_private_and_public_dual_planet_configuration_errors_are_retained() {
    use crate::rendering::aspect_grids::AspectListError;
    use crate::rendering::charts::wheel::{layers, planets};
    let cause = KerykeionError::InvalidConfiguration(
        "Secondary celestial points are required for Transit charts".into(),
    );
    assert_eq!(
        layers::draw_planets(layers::PlanetLayer {
            points: &[],
            settings: &[],
            secondary: None,
            layout: planets::Layout {
                radius: 240.0,
                third: SINGLE_WHEEL_THIRD_CIRCLE,
                seventh: 180.0,
                kind: ChartType::Transit,
                first_circle: None,
                show: true,
                motion: false,
                external: false,
            },
        }),
        Err(AspectListError::Application(cause.clone()))
    );
    assert_eq!(
        draw_dual_classic_planets(
            &[],
            &[],
            None,
            ClassicPlanetLayout {
                radius: 240.0,
                third: crate::rendering::charts::SINGLE_WHEEL_THIRD_CIRCLE,
                seventh: 180.0,
                kind: ChartType::Transit,
                first_circle: None,
                external: false,
                show: true,
                motion: false
            }
        ),
        Err(cause)
    );
}

#[test]
fn bottom_block_packing_rounds_half_pixels_like_the_source_builder() {
    let rows = || {
        [
            String::new(),
            "first".into(),
            String::new(),
            "second".into(),
            String::new(),
            String::new(),
        ]
    };
    let mut natal = rows();
    assert_eq!(
        pack_single_bottom_block(ChartType::Natal, &mut natal, true, 518.5, 0.5),
        (480, 8)
    );
    let mut transit = rows();
    assert_eq!(
        pack_single_bottom_block(ChartType::Transit, &mut transit, false, 518.5, 0.5),
        (532, 30)
    );
    let mut empty = std::array::from_fn(|_| String::new());
    assert_eq!(
        pack_single_bottom_block(ChartType::Composite, &mut empty, false, -0.5, -0.5),
        (0, 0)
    );
}

#[test]
fn comparison_labels_truncate_first_word_with_ellipsis() {
    assert_eq!(truncate_first_word("First <Name> & Co", 8), "First");
    assert_eq!(truncate_first_word("Christopher Robin", 8), "Christo…");
    assert_eq!(truncate_first_word("  Padded Name", 8), "Padded");
    assert_eq!(truncate_first_word("", 8), "");
    assert_eq!(truncate_name_ellipsis("Christopher", 8), "Christo…");
    assert_eq!(truncate_name_ellipsis("Short", 8), "Short");
}

#[test]
fn display_points_use_settings_order_and_preserve_dynamic_channels() {
    let mut data = synthetic_natal_data();
    let ChartData::Single(single) = &mut data else {
        unreachable!()
    };
    single.subject.active_points.reverse();
    single.active_points = vec!["Mercury".to_owned(), "Sun".to_owned()];
    let mut star = single.subject.sun.as_ref().unwrap().clone();
    star.name = "Catalog Star".to_owned();
    star.abs_pos = 359.5;
    single.subject.fixed_stars.push(star);
    let mut midpoint = single.subject.sun.as_ref().unwrap().clone();
    midpoint.name = "Sun_Moon_Midpoint".to_owned();
    midpoint.point_type = PointType::Midpoint;
    midpoint.abs_pos = 0.25;
    single.subject.active_midpoints.push(midpoint);
    let drawer = ChartDrawer::new(&data).unwrap();
    assert_eq!(
        drawer
            .render_points(drawer.single_subject())
            .iter()
            .map(|point| point.name.as_str())
            .collect::<Vec<_>>(),
        ["Sun", "Mercury", "Catalog Star", "Sun_Moon_Midpoint"]
    );
    let rows = drawer.grid_planets();
    assert_eq!(rows[2].glyph_id.as_deref(), Some("FixedStar"));
    assert_eq!(rows[3].glyph_id.as_deref(), Some("Midpoint"));
    assert_eq!(drawer.single_subject().active_midpoints()[0].abs_pos, 0.25);
    assert_eq!(drawer.single_subject().fixed_stars()[0].abs_pos, 359.5);
    assert_eq!(
        drawer
            .single_aspect_grid(510, 468)
            .matches("xlink:href=\"#orb0\"")
            .count(),
        1,
        "dynamic rows must not inherit Sun's numeric aspect identity"
    );
    let mut options = ChartDrawerOptions::default();
    options
        .celestial_points_settings
        .iter_mut()
        .find(|row| row.name == "Mercury")
        .unwrap()
        .id = i64::MAX;
    let drawer = ChartDrawer::with_options(&data, options).unwrap();
    assert!(
        !drawer
            .single_aspect_grid(510, 468)
            .contains("xlink:href=\"#orb0\""),
        "configured IDs must not truncate to the public grid row's ID width"
    );
}

#[test]
fn degree_difference_wraps_at_zero() {
    assert_eq!(degree_difference(350.0, 10.0).unwrap(), 20.0);
    assert_eq!(degree_difference(10.0, 350.0).unwrap(), 20.0);
    assert_eq!(degree_difference(10.0, 190.0).unwrap(), 180.0);
    assert_eq!(degree_difference(45.0, 45.0).unwrap(), 0.0);
}

#[test]
fn degree_sum_normalizes() {
    assert_eq!(degree_sum(350.0, 20.0), 10.0);
    assert_eq!(degree_sum(10.0, 20.0), 30.0);
}

#[test]
fn math_helpers_match_pin_probes() {
    // Live pin probes (`charts/utils.py` at f7608a1d, `repr` values):
    // hms_neg exercises the pin's unsigned-minute arm on negative hours
    // (`-5 + 30/60`); sum_tinyneg the shared `normalize_degree` 360.0 fold;
    // the wheel cardinals are bit-exact because `cos(π/2) ≈ 6.1e-17` vanishes
    // under the `1 +` rounding and `sin` returns exactly `1.0` both sides.
    assert_eq!(hms_to_decimal_hours(12, 30, 0), 12.5);
    assert_eq!(hms_to_decimal_hours(-5, 30, 0), -4.5);
    assert_eq!(degree_difference(0.0, 360.0).unwrap(), 0.0);
    assert_eq!(degree_sum(-1e-15, 0.0), 0.0);
    assert_eq!(degree_sum(-90.0, -90.0), 180.0);
    assert_eq!(wheel_x(0.0, 240.0, 0.0), 480.0);
    assert_eq!(wheel_y(0.0, 240.0, 0.0), 240.0);
    assert_eq!(wheel_x(3.0, 240.0, 0.0), 240.0);
    assert_eq!(wheel_y(3.0, 240.0, 0.0), 0.0);
    assert_eq!(wheel_x(0.0, 240.0, 90.0), 240.0);
    assert_eq!(wheel_y(0.0, 240.0, 90.0), 0.0);
}

#[test]
fn glyph_resolution_falls_back() {
    assert_eq!(resolve_glyph_id("Sun"), "Sun");
    assert_eq!(resolve_glyph_id("Medium_Coeli"), "Medium_Coeli");
    assert_eq!(resolve_glyph_id("Sun_Moon_Midpoint"), "Midpoint");
    assert_eq!(resolve_glyph_id("Sirius"), "FixedStar");
}

#[test]
fn template_substitution_supports_escapes() {
    use crate::rendering::aspect_grids::AspectListError;
    let mut values = HashMap::new();
    values.insert("name".to_owned(), "Rome".to_owned());
    assert_eq!(
        substitute_template("Hi $name!", &values).unwrap(),
        "Hi Rome!"
    );
    assert_eq!(
        substitute_template("Hi ${name}!", &values).unwrap(),
        "Hi Rome!"
    );
    assert_eq!(substitute_template("$$name", &values).unwrap(), "$name");
    // The actual document owner must retain the canonical missing-key error.
    assert_eq!(
        substitute_template("Hi $other!", &values),
        Err(AspectListError::TemplateKey("other".to_owned()))
    );
    assert_eq!(
        substitute_template("α\r\nβ $!", &values),
        Err(AspectListError::TemplateInvalid { line: 2, column: 3 })
    );
    // The first failed token stops before a later malformed or missing token.
    assert_eq!(
        substitute_template("$other $!", &values),
        Err(AspectListError::TemplateKey("other".to_owned()))
    );
    assert_eq!(
        substitute_template("$! $other", &values),
        Err(AspectListError::TemplateInvalid { line: 1, column: 1 })
    );
}

#[test]
fn template_byte_spans_preserve_unicode_and_do_not_rescan_insertions() {
    let values = HashMap::from([
        ("name".to_owned(), "東京 ${missing} $! 🪐".to_owned()),
        ("_n2".to_owned(), "café".to_owned()),
    ]);
    assert_eq!(
        substitute_template("α$name\0🌕${_n2}$$é$name", &values).unwrap(),
        "α東京 ${missing} $! 🪐\0🌕café$é東京 ${missing} $! 🪐"
    );
}

#[test]
fn template_error_columns_count_code_points_across_unicode_line_breaks() {
    use crate::rendering::aspect_grids::AspectListError;
    for (template, line, column) in [
        ("😀${é}", 1, 2),
        ("α🪐 $", 1, 4),
        ("α\r\n🪐 $!", 2, 3),
        ("😀\u{85}$!", 2, 1),
        ("😀\u{2028}$!", 2, 1),
        ("😀\u{2029}$!", 2, 1),
    ] {
        assert_eq!(
            substitute_template(template, &HashMap::new()),
            Err(AspectListError::TemplateInvalid { line, column }),
            "{template:?}"
        );
    }
}

#[test]
fn collapsed_wedges_keep_minimum_span() {
    // Twelve wedges sharing one collapsed degree: the thin wedge grows
    // to the minimum out of what the wide ones spare, the total stays a
    // full turn and the rebuilt boundaries stay shared.
    let boundaries = vec![
        0.0, 0.4, 30.0, 60.0, 90.0, 120.0, 150.0, 180.0, 210.0, 240.0, 270.0, 300.0,
    ];
    let spans = vec![
        0.4, 29.6, 30.0, 30.0, 30.0, 30.0, 30.0, 30.0, 30.0, 30.0, 30.0, 60.0,
    ];
    let reversed = vec![false; 12];
    let (rebuilt, out_spans) =
        separate_collapsed_wedges(&boundaries, &spans, &reversed, 1.0).unwrap();
    assert!(out_spans[0] >= 1.0);
    let total: f64 = out_spans.iter().sum();
    assert!((total - 360.0).abs() < 1e-9);
    for i in 0..11 {
        assert!((rebuilt[i + 1] - (rebuilt[i] + out_spans[i])).abs() < 1e-9);
    }
}

#[test]
fn even_wedges_pass_through_untouched() {
    let boundaries: Vec<f64> = (0..12).map(|i| i as f64 * 30.0).collect();
    let spans = vec![30.0; 12];
    let reversed = vec![false; 12];
    let (rebuilt, out_spans) =
        separate_collapsed_wedges(&boundaries, &spans, &reversed, 1.0).unwrap();
    assert_eq!(rebuilt, boundaries);
    assert_eq!(out_spans, spans);
}

#[test]
fn crossing_wedges_are_left_alone() {
    // Mixed directions mean the houses do not tile: no order to rebuild.
    let boundaries: Vec<f64> = (0..12).map(|i| i as f64 * 30.0).collect();
    let spans = vec![0.4; 12];
    let mut reversed = vec![false; 12];
    reversed[5] = true;
    let (rebuilt, out_spans) =
        separate_collapsed_wedges(&boundaries, &spans, &reversed, 1.0).unwrap();
    assert_eq!(rebuilt, boundaries);
    assert_eq!(out_spans, spans);
}

#[test]
fn planet_pairs_split_the_overlap() {
    // Sun 280° + Mercury 281.5° (the synthetic chart's conjunction):
    // room on both outer sides, so the pair splits the 1.5° overlap.
    assert_eq!(
        planet_display_adjustments(&[280.0, 281.5, 10.0]).unwrap(),
        vec![-0.95, 0.95, 0.0]
    );
}

#[test]
fn planet_conjunction_across_seam_stays_one_group() {
    // 359° + 1° straddle the seam; the scan starts after the widest gap
    // so the wrap pair still spreads instead of fragmenting.
    let out = planet_display_adjustments(&[359.0, 1.0, 180.0]).unwrap();
    assert_eq!(out[2], 0.0);
    assert!((out[0] + 0.7).abs() < 1e-9, "first {out:?}");
    assert!((out[1] - 0.7).abs() < 1e-9, "second {out:?}");
}

#[test]
fn planet_crowd_shares_tight_space() {
    // Five points inside 2°: no room for the full fan, so the arc is
    // shared evenly — a centred fan with distinct display positions.
    let out = planet_display_adjustments(&[0.0, 0.5, 1.0, 1.5, 2.0]).unwrap();
    assert_eq!(out, vec![-1.0, -0.5, 0.0, 0.5, 1.0]);
    let mut shown: Vec<f64> = [0.0, 0.5, 1.0, 1.5, 2.0]
        .iter()
        .zip(out.iter())
        .map(|(&lon, &adj)| normalize_degree(lon + adj))
        .collect();
    shown.sort_by(|a, b| a.partial_cmp(b).unwrap());
    for pair in shown.windows(2) {
        let gap = (pair[1] - pair[0]).rem_euclid(360.0);
        assert!(gap > 0.0, "{shown:?}");
    }
}

#[test]
fn indicator_wrap_run_is_one_group() {
    // 359° + 0.5° + 90°: the seam pair groups circularly, the distant
    // label is untouched.
    assert_eq!(
        indicator_display_adjustments(&[359.0, 0.5, 90.0]).unwrap(),
        vec![-1.5, 1.5, 0.0]
    );
}

#[test]
fn house_numbers_spread_on_collapsed_cusps() {
    // Four cusps sharing three degrees: numbers must separate (ink would
    // touch) yet stay centred on their houses instead of marching away.
    let subject = synthetic_subject();
    let houses = houses_list(&subject);
    let numbers: Vec<u8> = (1..=12).collect();
    let svg = draw_houses_cusps_and_numbers(
        &houses,
        &numbers,
        subject.seventh_house.abs_pos,
        ClassicCuspPalette {
            standard: "#000000",
            axis: ["#ff0000", "#008000", "#0000ff", "#800080"],
            transit: None,
        },
        ClassicCuspLayout {
            radius: MAIN_RADIUS,
            c1: SINGLE_WHEEL_FIRST_CIRCLE,
            c3: SINGLE_WHEEL_THIRD_CIRCLE,
            external: false,
        },
    )
    .unwrap();
    assert_eq!(svg.matches("kr:node=\"Cusp\"").count(), 12);
    assert_eq!(svg.matches("kr:node=\"HouseNumber\"").count(), 12);
    assert!(svg.contains("font-size: 14px"));
}

#[test]
fn aspect_movement_option_dashes_separating_lines() {
    // The drawer threads `show_aspect_movement` into both wheel styles:
    // the synthetic applying conjunction stays solid until the verdict
    // flips to separating, and the default (`false`) never dashes.
    let mut data = synthetic_natal_data();
    let plain_classic = ChartDrawer::with_options(
        &data,
        ChartDrawerOptions {
            style: ChartStyle::Classic,
            ..Default::default()
        },
    )
    .unwrap();
    let plain_svg = plain_classic.render().unwrap().svg;
    assert!(!plain_svg.contains("stroke-dasharray: 5 3.2;"));
    let plain_modern = ChartDrawer::new(&data).unwrap();
    // The modern core carries the pin's `stroke-dasharray` attribute
    // Drawer output normalises quotes to single (`svg.replace`), so
    // the attribute reads with single quotes here.
    assert!(
        !plain_modern
            .render()
            .unwrap()
            .svg
            .contains("stroke-dasharray='1.5 1'")
    );
    match &mut data {
        ChartData::Single(single) => {
            single.aspects[0].aspect_movement = AspectMovement::Separating;
        }
        ChartData::Dual(_) | ChartData::CanonicalSingle(_) | ChartData::CanonicalDual(_) => {
            unreachable!()
        }
    }
    let dashed_classic = ChartDrawer::with_options(
        &data,
        ChartDrawerOptions {
            style: ChartStyle::Classic,
            show_aspect_movement: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert!(
        dashed_classic
            .render()
            .unwrap()
            .svg
            .contains("stroke-dasharray: 5 3.2;")
    );
    let dashed_modern = ChartDrawer::with_options(
        &data,
        ChartDrawerOptions {
            show_aspect_movement: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert!(
        dashed_modern
            .render()
            .unwrap()
            .svg
            .contains("stroke-dasharray='1.5 1'")
    );
}

#[test]
fn single_full_chart_uses_grown_canvas() {
    // Five active points fit the default canvas: the auto-sized width
    // reconciles to 890 (the houses grid at 750 + 120 plus padding
    // outgrows the initial 870) framed by the dynamic viewBox, with
    // the wheel at its default origin and the top block unshifted.
    let data = synthetic_natal_data();
    let drawer = ChartDrawer::with_options(
        &data,
        ChartDrawerOptions {
            style: ChartStyle::Classic,
            ..Default::default()
        },
    )
    .unwrap();
    let rendered = drawer.render().unwrap();
    assert!(rendered.svg.contains("viewBox='0 -15 890 580'"));
    assert!(rendered.svg.contains("translate(100,50)"));
    assert!(rendered.svg.contains("translate(0,0)"));
}

#[test]
fn chart_point_tag_matching_mirrors_source_regexes() {
    // `<g` needs the word boundary; either quote style matches with a
    // boundary before `kr`; other node kinds never match.
    let svg = "<gg kr:node=\"ChartPoint\"></gg>\
             <g kr:node=\"ChartPoint\" kr:slug=\"A\"></g>\
             <g kr:node='ChartPoint' kr:slug='B'></g>\
             <g kr:node=\"Indicator\" kr:slug=\"A\"></g>\
             <gxkr:node=\"ChartPoint\"></gxkr:node=\"ChartPoint\">";
    // The trailing fragment is malformed on purpose (unterminated tag):
    // it contributes no range.
    let ranges = chart_point_tag_ranges(svg);
    assert_eq!(ranges.len(), 2, "ranges: {ranges:?}");
    assert_eq!(
        &svg[ranges[0].0..ranges[0].1],
        "<g kr:node=\"ChartPoint\" kr:slug=\"A\">"
    );
    // Attribute lookup: double/single quotes, empty value, absent name.
    let tag = "<g kr:node=\"ChartPoint\" kr:slug='Sun' kr:horoscope=\"0\">";
    assert_eq!(chart_point_attr(tag, "slug").as_deref(), Some("Sun"));
    assert_eq!(chart_point_attr(tag, "horoscope").as_deref(), Some("0"));
    assert_eq!(chart_point_attr(tag, "absoluteposition"), None);
    let empty = "<g kr:node=\"ChartPoint\" kr:slug=\"\">";
    assert_eq!(chart_point_attr(empty, "slug").as_deref(), Some(""));
    // A longer attribute name must not shadow the shorter one.
    let shadow = "<g kr:node=\"ChartPoint\" kr:slugx=\"A\" kr:slug=\"B\">";
    assert_eq!(chart_point_attr(shadow, "slug").as_deref(), Some("B"));
}

#[test]
fn rebase_identity_and_malformed_adaptation() {
    let svg = "<g kr:node=\"ChartPoint\" kr:cx=\"240.0\" kr:cy=\"120.0\"/>";
    assert_eq!(rebase_glyph_centers(svg, 1.0, 0.0, 0.0), svg);
    // Pinned adaptation: the source raises `ValueError` here, the port
    // passes the attribute through (unreachable through the renderers).
    let bad = "<g kr:cx=\"n/a\" kr:cy=\"\"/>";
    assert_eq!(rebase_glyph_centers(bad, 4.8, 100.0, 50.0), bad);
}

#[test]
fn rebase_metadata_keeps_axis_order_and_foreign_prefixes() {
    let svg = concat!(
        "🌌kr:color=\"blue\" kr:cy=\"2\" kr:cx='3' ",
        "kr:cx =\"4\" kr:cx=\" 5 \" kr:cy=\"6\" ",
        "kr:ckr:cx=\"7\" 🌕kr:c"
    );
    assert_eq!(
        rebase_glyph_centers(svg, 2.0, 10.0, 100.0),
        concat!(
            "🌌kr:color=\"blue\" kr:cy=\"104.0\" kr:cx='3' ",
            "kr:cx =\"4\" kr:cx=\"20.0\" kr:cy=\"112.0\" ",
            "kr:ckr:cx=\"24.0\" 🌕kr:c"
        )
    );
}

#[test]
fn rebase_metadata_retains_malformed_values_and_single_axis_runs() {
    let malformed = "kr:cx=\"bad kr:cy=\"2\" kr:cx=\"3\" kr:cy=\"unterminated";
    assert_eq!(
        rebase_glyph_centers(malformed, 2.0, 10.0, 100.0),
        "kr:cx=\"bad kr:cy=\"2\" kr:cx=\"16.0\" kr:cy=\"unterminated"
    );
    let prefix = "<defs>🌌 kr:color='blue'</defs>".repeat(128);
    for (axis, offset) in [("cx", "12.0"), ("cy", "102.0")] {
        let attributes = format!(" kr:{axis}=\"1\"").repeat(32);
        let expected = format!(" kr:{axis}=\"{offset}\"").repeat(32);
        assert_eq!(
            rebase_glyph_centers(&(prefix.clone() + &attributes), 2.0, 10.0, 100.0),
            prefix.clone() + &expected,
        );
    }
}

#[test]
fn drawer_translates_labels_in_selected_language() {
    let data = synthetic_natal_data();
    let drawer = ChartDrawer::with_options(
        &data,
        ChartDrawerOptions {
            chart_language: ChartLanguage::It,
            ..Default::default()
        },
    )
    .expect("natal drawer");
    assert_eq!(drawer.chart_language(), ChartLanguage::It);
    assert_eq!(drawer.translate("birth_chart", "Natal"), "Tema Natale");
    assert_eq!(
        drawer.translate("ExternalNatal", "External Natal"),
        "External Natal"
    );
    assert_eq!(drawer.translate("no_such_key", "dflt"), "dflt");
    assert_eq!(
        drawer.chart_title(None).unwrap(),
        "Test <Name> & Co - Tema Natale"
    );
}

#[test]
fn drawer_applies_language_pack_overrides() {
    let data = synthetic_natal_data();
    let drawer = ChartDrawer::with_options(
        &data,
        ChartDrawerOptions {
            chart_language: ChartLanguage::It,
            language_pack: Some(serde_json::json!({
                "birth_chart": "BIRTH-IT",
            })),
            ..Default::default()
        },
    )
    .expect("natal drawer");
    assert_eq!(
        drawer.chart_title(None).unwrap(),
        "Test <Name> & Co - BIRTH-IT"
    );
}

#[test]
fn drawer_rejects_invalid_language_pack() {
    let data = synthetic_natal_data();
    let err = ChartDrawer::with_options(
        &data,
        ChartDrawerOptions {
            language_pack: Some(serde_json::json!({"domification": 5})),
            ..Default::default()
        },
    )
    .expect_err("non-string pack leaf must fail");
    assert!(
        matches!(err, KerykeionError::InvalidConfiguration(_)),
        "unexpected error: {err}"
    );
}

#[test]
fn dual_aspect_mode_parsing_matches_source() {
    assert_eq!(
        DoubleChartAspectGridType::parse("list").unwrap(),
        DoubleChartAspectGridType::List
    );
    assert_eq!(
        DoubleChartAspectGridType::parse("table").unwrap(),
        DoubleChartAspectGridType::Table
    );
    assert_eq!(
        DoubleChartAspectGridType::default(),
        DoubleChartAspectGridType::List
    );
    assert_eq!(DoubleChartAspectGridType::List.as_str(), "list");
    assert_eq!(DoubleChartAspectGridType::Table.to_string(), "table");
    let err = DoubleChartAspectGridType::parse("TABLE").unwrap_err();
    assert_eq!(
        err.to_string(),
        "double_chart_aspect_grid_type 'TABLE' is not valid. Use 'list' or 'table'."
    );
    // The drawer default follows the source default.
    assert_eq!(
        ChartDrawerOptions::default().double_chart_aspect_grid_type,
        DoubleChartAspectGridType::List
    );
}

#[test]
fn dual_aspect_list_titles_use_raw_names() {
    let transit = synthetic_dual_data(ChartType::Transit);
    let drawer = ChartDrawer::with_options(
        &transit,
        ChartDrawerOptions {
            style: ChartStyle::Classic,
            ..ChartDrawerOptions::default()
        },
    )
    .unwrap();
    // Raw names, never truncated (unlike the chart title).
    assert_eq!(
        drawer.dual_aspect_list_title(),
        "Test <Name> & Co - Transit aspects"
    );
    let synastry = synthetic_dual_data(ChartType::Synastry);
    let drawer = ChartDrawer::with_options(
        &synastry,
        ChartDrawerOptions {
            style: ChartStyle::Classic,
            ..ChartDrawerOptions::default()
        },
    )
    .unwrap();
    assert_eq!(
        drawer.dual_aspect_list_title(),
        "Test <Name> & Co - Second <Name> & Co Synastry aspects"
    );
}

#[test]
fn dual_list_section_matches_list_arm() {
    let data = synthetic_dual_data(ChartType::Transit);
    let drawer = ChartDrawer::with_options(
        &data,
        ChartDrawerOptions {
            style: ChartStyle::Classic,
            ..ChartDrawerOptions::default()
        },
    )
    .unwrap();
    let layout = drawer.dual_grown_layout();
    let panel = right_panel_aspect_params(
        layout.height,
        layout.offsets.aspect_list,
        layout.offsets.title,
        drawer.dual_left_content_right_edge().unwrap(),
    );
    assert_eq!(
        drawer.dual_aspect_section(&panel, layout.height).unwrap(),
        (
            String::new(),
            drawer.dual_aspect_list(layout.height).unwrap()
        )
    );
}

#[test]
fn checked_dual_payload_and_render_preserve_nonfinite_orbit_errors() {
    use crate::rendering::aspect_grids::AspectListError;
    for (orbit, expected) in [
        (
            f64::NAN,
            AspectListError::Value("cannot convert float NaN to integer"),
        ),
        (
            f64::INFINITY,
            AspectListError::Overflow("cannot convert float infinity to integer"),
        ),
        (
            f64::NEG_INFINITY,
            AspectListError::Overflow("cannot convert float infinity to integer"),
        ),
    ] {
        let mut data = synthetic_dual_data(ChartType::Transit);
        let ChartData::Dual(dual) = &mut data else {
            unreachable!()
        };
        dual.aspects[0].orbit = orbit;
        let drawer = ChartDrawer::new(&data).unwrap();
        assert_eq!(
            drawer.template_payload_plain(ChartStyle::Classic),
            Err(expected.clone())
        );
        assert_eq!(
            drawer.template_payload(ChartStyle::Classic, None),
            Err(expected.clone())
        );
        assert_eq!(drawer.render().unwrap_err(), expected);
        let error = drawer
            .save_svg_with_options(
                Some(std::path::Path::new("/missing/render-first")),
                Some("unused"),
                &SvgRenderOptions::default(),
            )
            .unwrap_err();
        assert_eq!(error.to_string(), expected.to_string());
        assert_eq!(error.is_user_error(), orbit.is_nan());
        let options = ChartDrawerOptions {
            double_chart_aspect_grid_type: DoubleChartAspectGridType::Table,
            ..ChartDrawerOptions::default()
        };
        // The table branch does not convert an aspect's orbit to degree text.
        assert!(
            ChartDrawer::with_options(&data, options)
                .unwrap()
                .render()
                .is_ok()
        );
    }
}

#[test]
fn dual_union_rows_and_counts_match_source() {
    let mut data = synthetic_dual_data(ChartType::Transit);
    if let ChartData::Dual(dual) = &mut data {
        // A point living only on the outer wheel joins the union once,
        // after the first-subject rows.
        let extra = point_from_degree(11.0, "Jupiter", PointType::AstrologicalPoint).unwrap();
        dual.second_subject.jupiter = Some(extra);
        dual.active_points.push("Jupiter".to_owned());
        dual.second_subject
            .active_points
            .push(AstrologicalPoint::Jupiter);
    }
    let drawer = ChartDrawer::with_options(
        &data,
        ChartDrawerOptions {
            style: ChartStyle::Classic,
            ..ChartDrawerOptions::default()
        },
    )
    .unwrap();
    let rows = drawer.dual_aspect_grid_planets();
    let names: Vec<&str> = rows.iter().map(|row| row.name.as_str()).collect();
    assert_eq!(names.last(), Some(&"Jupiter"));
    assert_eq!(names.iter().filter(|name| **name == "Jupiter").count(), 1);
    let (first, second) = drawer.dual_active_counts();
    assert_eq!(second, first + 1);
    // Small charts stay on the standard layout in both modes.
    assert!(!drawer.is_dual_right_panel_mode());
    let table = ChartDrawer::with_options(
        &data,
        ChartDrawerOptions {
            style: ChartStyle::Classic,
            double_chart_aspect_grid_type: DoubleChartAspectGridType::Table,
            ..ChartDrawerOptions::default()
        },
    )
    .unwrap();
    assert!(!table.is_dual_right_panel_mode());
}

#[test]
fn render_options_override_title_style_and_post_processing() {
    // Per-render options: a custom title replaces the generated one,
    // the style override beats the constructor style, and minify
    // optimizes paths and groups while preserving CSS text.
    let data = synthetic_natal_data();
    let drawer = ChartDrawer::with_options(
        &data,
        ChartDrawerOptions {
            style: ChartStyle::Classic,
            ..ChartDrawerOptions::default()
        },
    )
    .unwrap();
    let rendered = drawer
        .render_with_options(&SvgRenderOptions {
            custom_title: Some("Custom Title".to_owned()),
            style: Some(ChartStyle::Modern),
            minify: true,
            ..SvgRenderOptions::default()
        })
        .unwrap();
    assert_eq!(rendered.style, ChartStyle::Modern);
    assert!(rendered.svg.contains("Custom Title"));
    assert!(!rendered.svg.contains("width=\"100%\""));
    assert!(rendered.svg.contains('"'));
    assert!(rendered.svg.contains("kr:node=\"ModernHoroscope\""));

    // Without overrides the constructor style wins and the document
    // keeps its line breaks (quote normalization still applies).
    let plain = drawer.render().unwrap();
    assert_eq!(plain.style, ChartStyle::Classic);
    assert!(!plain.svg.contains('"'));
    assert!(plain.svg.contains('\n'));
    assert!(plain.svg.contains("kr:node='ChartPoint'"));
}

#[test]
fn render_options_override_ring_and_glyph_size() {
    // A per-render small cluster stamps the modern root while the
    // drawer default (medium) stays unstamped.
    let data = synthetic_natal_data();
    let drawer = ChartDrawer::new(&data).unwrap();
    let small = drawer
        .render_with_options(&SvgRenderOptions {
            glyph_size: Some(GlyphSize::Small),
            ..SvgRenderOptions::default()
        })
        .unwrap();
    assert!(small.svg.contains("kr:glyphsize='small'"));
    let plain = drawer.render().unwrap();
    assert!(!plain.svg.contains("kr:glyphsize"));
}

#[test]
fn render_options_inline_css_variables() {
    // The themed document carries `var(--kerykeion-…)` references;
    // the CSS option resolves them inline and drops the style block.
    let data = synthetic_natal_data();
    let drawer = ChartDrawer::with_options(
        &data,
        ChartDrawerOptions {
            style: ChartStyle::Classic,
            ..ChartDrawerOptions::default()
        },
    )
    .unwrap();
    let plain = drawer.render().unwrap();
    assert!(plain.svg.contains("var(--kerykeion-chart-color-paper-1)"));
    let inlined = drawer
        .render_with_options(&SvgRenderOptions {
            remove_css_variables: true,
            ..SvgRenderOptions::default()
        })
        .unwrap();
    assert!(!inlined.svg.contains("var("));
    assert!(!inlined.svg.contains('"'));
}

#[test]
fn dual_helpers_cover_edges() {
    assert!(is_dual_chart_type(ChartType::Transit));
    assert!(is_dual_chart_type(ChartType::Synastry));
    assert!(is_dual_chart_type(ChartType::Progression));
    assert!(is_dual_chart_type(ChartType::DualReturnChart));
    assert!(!is_dual_chart_type(ChartType::Natal));
    assert_eq!(motion_state_name(MotionState::Average), "average");
    assert_eq!(
        motion_state_name(MotionState::StationaryRetrograde),
        "stationary_retrograde"
    );
    assert_eq!(station_label(MotionState::StationaryDirect), Some("SD"));
    assert_eq!(station_label(MotionState::StationaryRetrograde), Some("SR"));
    assert_eq!(station_label(MotionState::Fast), None);
    // Empty point inputs render nothing; malformed cusp rings retain Source errors.
    assert_eq!(
        draw_dual_inner_glyphs(&[], &[], 240.0, 0.0, false).unwrap(),
        ""
    );
    assert_eq!(
        draw_dual_secondary_points(&[], &[], 240.0, 0.0, ChartType::Transit, true, false).unwrap(),
        ""
    );
    assert_eq!(
        draw_dual_houses_cusps_and_numbers(
            240.0,
            &[],
            &[],
            &[],
            ClassicCuspPalette {
                standard: "#000",
                axis: ["#a", "#b", "#c", "#d"],
                transit: Some("#111")
            },
            ChartType::Transit
        )
        .unwrap_err(),
        crate::rendering::aspect_grids::AspectListError::Index("list index out of range")
    );
    assert!(
        point_state_attributes(
            &point_from_degree(10.0, "Sun", PointType::AstrologicalPoint).unwrap()
        )
        .is_empty()
    );
}

#[test]
fn dual_shapes_rejected_explicitly() {
    let single = synthetic_natal_data();
    let first = match &single {
        ChartData::Single(data) => data.subject.clone(),
        ChartData::Dual(_) | ChartData::CanonicalSingle(_) | ChartData::CanonicalDual(_) => {
            unreachable!()
        }
    };
    // A dual payload with a single-wheel chart type matches no dual
    // arm in `ChartDrawer::new`.
    let dual = ChartData::Dual(Box::new(crate::subjects::chart_data::DualChartData {
        chart_type: ChartType::Natal,
        first_subject: first.clone(),
        second_subject: first,
        aspects: Vec::new(),
        element_distribution: ElementDistribution::from_totals(&HashMap::new()).unwrap(),
        quality_distribution: QualityDistribution::from_totals(&HashMap::new()).unwrap(),
        first_subject_angularities: Vec::new(),
        first_subject_stelliums: Vec::new(),
        second_subject_angularities: Vec::new(),
        second_subject_stelliums: Vec::new(),
        house_comparison: None,
        relationship_score: None,
        second_return_type: None,
        first_return_type: None,
        active_points: Vec::new(),
        active_aspects: Vec::new(),
    }));
    let err = ChartDrawer::new(&dual).unwrap_err();
    assert!(matches!(err, KerykeionError::UnsupportedCapability { .. }));
}

#[test]
fn drawer_settings_default_to_the_source_tables() {
    // `ChartDrawerOptions` defaults mirror the constructor defaults
    // (`DEFAULT_CHART_COLORS`, `DEFAULT_CELESTIAL_POINTS_SETTINGS`,
    // `DEFAULT_CHART_ASPECTS_SETTINGS`).
    let options = ChartDrawerOptions::default();
    assert_eq!(options.colors_settings.len(), 37);
    assert_eq!(options.celestial_points_settings.len(), 53);
    assert_eq!(options.aspects_settings.len(), 11);
    let data = synthetic_natal_data();
    let drawer = ChartDrawer::with_options(&data, options).unwrap();
    // Sun/Moon carry theme inks, not the old provisional palette.
    assert_eq!(drawer.point_ink("Sun"), "var(--kerykeion-chart-color-sun)");
    assert_eq!(
        drawer.aspect_ink(0),
        "var(--kerykeion-chart-color-conjunction)"
    );
    assert_eq!(
        drawer.chart_color("paper_0"),
        "var(--kerykeion-chart-color-paper-0)"
    );
    // Axis cusps resolve by point name through the settings table.
    assert_eq!(
        drawer.axis_cusp_colors(),
        [
            "var(--kerykeion-chart-color-first-house)".to_owned(),
            "var(--kerykeion-chart-color-tenth-house)".to_owned(),
            "var(--kerykeion-chart-color-seventh-house)".to_owned(),
            "var(--kerykeion-chart-color-fourth-house)".to_owned(),
        ]
    );
}

#[test]
fn drawer_settings_overrides_reach_the_render() {
    // Caller-reduced maps flow into the template dictionary and the
    // wheel inks: a custom `paper_0` repaints the aspect grid, a custom
    // Sun ink repaints the `planets_color_0` slot and the glyph fill.
    let mut options = ChartDrawerOptions::default();
    options
        .colors_settings
        .insert("paper_0".to_owned(), "#123456".to_owned());
    if let Some(sun) = options
        .celestial_points_settings
        .iter_mut()
        .find(|setting| setting.name == "Sun")
    {
        sun.color = "#654321".to_owned();
    }
    let data = synthetic_natal_data();
    let drawer = ChartDrawer::with_options(&data, options).unwrap();
    assert_eq!(drawer.point_ink("Sun"), "#654321");
    let rendered = drawer.render().unwrap();
    // The custom Sun ink paints the wheel glyph; the custom `paper_0`
    // lands in the template's paper slot and the aspect grid stroke
    // (`planets_color_*` template keys have no slot in the shipped
    // templates — the model validates them, the wheel reads the inks
    // directly).
    assert!(rendered.svg.contains("#654321"));
    assert!(rendered.svg.contains("#123456"));
}

/// Palette overrides have the same precedence on single and dual templates;
/// their canvas dimensions and wheel transforms remain independently resolved.
#[test]
fn single_and_dual_templates_share_presentation_defaults() {
    for data in [
        synthetic_natal_data(),
        synthetic_dual_data(ChartType::Synastry),
    ] {
        for transparent in [false, true] {
            let mut options = ChartDrawerOptions {
                transparent_background: transparent,
                ..Default::default()
            };
            options
                .colors_settings
                .insert("paper_0".into(), "#123456".into());
            options
                .colors_settings
                .insert("paper_1".into(), "#abcdef".into());
            let sun = options
                .celestial_points_settings
                .iter_mut()
                .find(|setting| setting.name == "Sun")
                .unwrap();
            let sun_id = sun.id;
            sun.color = "#654321".into();
            let drawer = ChartDrawer::with_options(&data, options).unwrap();
            let fields = drawer.renderer_sections().unwrap();
            assert_eq!(
                fields["background_color"],
                if transparent {
                    "transparent"
                } else {
                    "#abcdef"
                }
            );
            assert_eq!(fields["paper_color_0"], "#123456");
            assert_eq!(fields[&format!("planets_color_{sun_id}")], "#654321");
            assert_eq!(fields["planets_color_Sun"], "#654321");
            for id in 0..62 {
                let key = format!("planets_color_{id}");
                assert!(fields.contains_key(&key));
                if !drawer
                    .planets_settings
                    .iter()
                    .any(|setting| setting.id == id)
                {
                    assert_eq!(fields[&key], "#000000");
                }
            }
            assert_eq!(fields["chart_font_family"], CHART_TEXT_FONT_FAMILY);
            for index in 0..12 {
                assert_eq!(
                    fields[&format!("zodiac_color_{index}")],
                    drawer.chart_color(&format!("zodiac_icon_{index}"))
                );
            }
            assert_eq!(fields["orb_color_0"], drawer.aspect_ink(0));
            assert_eq!(
                fields["viewbox"],
                dual_viewbox(
                    fields["chart_width"].parse().unwrap(),
                    if data.chart_type().is_dual() {
                        drawer.dual_grown_layout().height
                    } else {
                        drawer.single_grown_layout().height
                    }
                )
            );
            assert!(fields.contains_key("full_wheel_transform"));
        }
    }
}

/// An explicit empty per-render title suppresses the drawer title, whereas an
/// absent override retains it. Raw assembly leaves plain text unescaped.
#[test]
fn single_and_dual_payloads_keep_empty_and_absent_title_distinct() {
    for data in [
        synthetic_natal_data(),
        synthetic_dual_data(ChartType::Transit),
    ] {
        let drawer = ChartDrawer::with_options(
            &data,
            ChartDrawerOptions {
                custom_title: Some("Drawer <title>&".into()),
                ..Default::default()
            },
        )
        .unwrap();
        for style in [ChartStyle::Classic, ChartStyle::Modern] {
            for (title, expected) in [(None, "Drawer <title>&"), (Some(""), "")] {
                let fields = if data.chart_type().is_dual() {
                    drawer
                        .dual_template_payload_text(style, title, false, false)
                        .unwrap()
                        .0
                } else {
                    drawer
                        .single_template_payload_text(style, title, false, false)
                        .unwrap()
                        .0
                };
                assert_eq!(fields["stringTitle"], expected);
                assert!(fields.contains_key("stringDescription"));
            }
        }
    }
}

#[test]
fn drawer_materializes_dynamic_fixed_star_settings() {
    // Catalog stars on the subject's fixed-star channel gain a synthetic
    // setting (fixed-star fallback ink, `FixedStar` glyph override),
    // while catalogued names keep their dedicated entry.
    let mut data = synthetic_natal_data();
    let star =
        |lon: f64, name: &str| point_from_degree(lon, name, PointType::AstrologicalPoint).unwrap();
    match &mut data {
        ChartData::Single(single) => {
            single.subject.fixed_stars.push(star(100.0, "Sirius"));
            single.subject.fixed_stars.push(star(200.0, "Sun"));
        }
        ChartData::Dual(_) | ChartData::CanonicalSingle(_) | ChartData::CanonicalDual(_) => {
            unreachable!()
        }
    }
    let drawer = ChartDrawer::new(&data).unwrap();
    assert_eq!(
        drawer.point_ink("Sirius"),
        crate::configuration::chart_settings::DEFAULT_FIXED_STAR_COLOR
    );
    // "Sun" keeps its dedicated catalog ink, not the fallback.
    assert_eq!(drawer.point_ink("Sun"), "var(--kerykeion-chart-color-sun)");
    let synthetic: Vec<_> = drawer
        .planets_settings
        .iter()
        .filter(|setting| setting.id >= 1000)
        .collect();
    assert_eq!(synthetic.len(), 1);
    assert_eq!(synthetic[0].name, "Sirius");
    assert_eq!(synthetic[0].glyph_id.as_deref(), Some("FixedStar"));
    assert_eq!(synthetic[0].is_active, Some(true));
}

/// Slice 673 — `charts/utils.py` SVG-text/glyph arm vs the pin at `f7608a1d`.
///
/// Every literal below is a live-pin probe (`git archive` to `/tmp`, nothing
/// persisted): entity arms, `\x01` stripped, tab/LF/CR kept, case-sensitive
/// `var(` defused, the badge markup byte-exact for a truthy flag and empty
/// otherwise, the font-stack literal, the full 7-variant motion partition
/// behind the `STATION_LABELS.get` call sites, and the bare-name glyph arms
/// (`Sun` keeps itself, pair midpoints share `Midpoint`, unknown names fall
/// back to `FixedStar`).
#[test]
fn svg_text_badge_and_station_helpers_match_pin_probes() {
    use crate::rendering::side_grids::out_of_bounds_badge_svg;

    assert_eq!(escape_svg_text("A&B <C>"), "A&amp;B &lt;C&gt;");
    assert_eq!(
        escape_svg_text("O'Brian \"Jr\""),
        "O&apos;Brian &quot;Jr&quot;"
    );
    assert_eq!(escape_svg_text("a\x01b"), "ab");
    assert_eq!(escape_svg_text("a\tb\nc\rd"), "a\tb\nc\rd");
    assert_eq!(escape_svg_text("var(--x)"), "var&#40;--x)");
    assert_eq!(escape_svg_text("VAR(--x)"), "VAR(--x)");
    // Slice 702 — GAPS-673-1 closure: the pin's chart-local escape keeps DEL
    // (`charts/utils.py:69` strips only <0x20 except tab/LF/CR); the shared
    // strip dropping DEL is serializer/report parity, not chart parity.
    assert_eq!(escape_svg_text("a\x7fb"), "a\x7fb");

    assert_eq!(
        out_of_bounds_badge_svg(true, "#fff"),
        "<text text-anchor=\"start\" x=\"84\" style=\"fill:#fff; font-size: 7px; font-weight: 700;\">OOB</text>"
    );
    assert_eq!(out_of_bounds_badge_svg(false, "#fff"), "");

    assert_eq!(
        CHART_TEXT_FONT_FAMILY,
        "Arial, Helvetica, Liberation Sans, sans-serif"
    );

    assert_eq!(station_label(MotionState::StationaryRetrograde), Some("SR"));
    assert_eq!(station_label(MotionState::StationaryDirect), Some("SD"));
    for state in [
        MotionState::Retrograde,
        MotionState::Stationary,
        MotionState::Slow,
        MotionState::Average,
        MotionState::Fast,
    ] {
        assert_eq!(station_label(state), None);
    }

    assert_eq!(resolve_glyph_id("Sun"), "Sun");
    assert_eq!(resolve_glyph_id("Sun_Moon_Midpoint"), "Midpoint");
    assert_eq!(resolve_glyph_id("Nope"), "FixedStar");
}

#[test]
fn grid_geometry_helpers_match_pin_probes() {
    use crate::rendering::side_grids::planet_grid_layout_position;

    // Live pin probes (`charts/utils.py` at f7608a1d, `repr` values).
    // `label_separation_degrees`: same op order on the same doubles, so the
    // natal-ring (r=192) and biwheel-inner-ring (r=156) separations are
    // bit-exact; non-positive radii take the `0.0` arm.
    assert_eq!(
        label_separation_degrees(10.0, 192.0, 3.0).unwrap(),
        3.8794017378649492
    );
    assert_eq!(
        label_separation_degrees(10.0, 156.0, 3.0).unwrap(),
        4.7746482927568605
    );
    assert_eq!(label_separation_degrees(10.0, 0.0, 3.0).unwrap(), 0.0);
    assert_eq!(label_separation_degrees(10.0, -5.0, 3.0).unwrap(), 0.0);
    assert_eq!(
        label_separation_degrees(0.0, 192.0, 3.0).unwrap(),
        0.8952465548919113
    );

    // `planet_grid_column_width`: the empty/short arms keep the fixed 125 px
    // stride; the raw node name needs 208 px; the badge arm widens to 126 px
    // (`84 + ink("OOB", 7) = 99.68 > 87.0`, so the port's `max` is a no-op).
    let short = ["Sun".to_owned(), "Moon".to_owned()];
    assert_eq!(planet_grid_column_width(&[], false), 125);
    assert_eq!(planet_grid_column_width(&short, false), 125);
    assert_eq!(
        planet_grid_column_width(&["True_North_Lunar_Node".to_owned()], false),
        208
    );
    assert_eq!(planet_grid_column_width(&["Sun".to_owned()], true), 126);

    // `_select_planet_grid_thresholds`: dual charts disable columns, small
    // singles keep `(20, 28, 36)`, and crowded singles spread evenly.
    assert_eq!(
        select_planet_grid_thresholds(ChartType::Transit, 8),
        (1_000_000, 1_000_008, 1_000_016)
    );
    assert_eq!(
        select_planet_grid_thresholds(ChartType::Synastry, 0),
        (1_000_000, 1_000_008, 1_000_016)
    );
    assert_eq!(
        select_planet_grid_thresholds(ChartType::Natal, 8),
        (20, 28, 36)
    );
    assert_eq!(
        select_planet_grid_thresholds(ChartType::Natal, 20),
        (20, 28, 36)
    );
    assert_eq!(
        select_planet_grid_thresholds(ChartType::Natal, 21),
        (11, 22, 33)
    );
    assert_eq!(
        select_planet_grid_thresholds(ChartType::Natal, 57),
        (19, 38, 57)
    );

    // `_planet_grid_layout_position`: later columns grow leftward from the
    // grid origin; rows restart at each threshold.
    assert_eq!(
        planet_grid_layout_position(0, (20, 28, 36), 125).unwrap(),
        (0, 0)
    );
    assert_eq!(
        planet_grid_layout_position(19, (20, 28, 36), 125).unwrap(),
        (0, 19)
    );
    assert_eq!(
        planet_grid_layout_position(20, (20, 28, 36), 125).unwrap(),
        (-125, 0)
    );
    assert_eq!(
        planet_grid_layout_position(28, (20, 28, 36), 125).unwrap(),
        (-250, 0)
    );
    assert_eq!(
        planet_grid_layout_position(40, (20, 28, 36), 125).unwrap(),
        (-375, 4)
    );
}

#[test]
fn wedge_separation_helpers_match_pin_probes() {
    // Live pin probes (`charts/utils.py` at f7608a1d, `repr` values, `git
    // archive` to `/tmp`, nothing persisted): the even ring passes through
    // untouched; a single collapsed wedge grows to the minimum out of the
    // proportional surplus take (bit-exact: same left-to-right sums and the
    // same `minimum + (span - minimum) * shrink` op order); mixed
    // directions, insufficient surplus and no-deficit inputs return the
    // inputs unchanged; the all-reversed ring rebuilds with a negative step;
    // the overlap predicate is the strict 1e-4 winding rule.
    assert_eq!(MINIMUM_WEDGE_SPAN_DEGREES, 1.0);
    assert_eq!(HOUSE_WINDING_TOLERANCE_DEGREES, 1e-4);

    let even_b: Vec<f64> = (0..12).map(|i| f64::from(i) * 30.0).collect();
    let even_s = vec![30.0; 12];
    let fwd = vec![false; 12];
    assert_eq!(
        separate_collapsed_wedges(&even_b, &even_s, &fwd, 1.0).unwrap(),
        (even_b.clone(), even_s.clone())
    );

    let thin_b = vec![
        0.0, 0.4, 30.0, 60.0, 90.0, 120.0, 150.0, 180.0, 210.0, 240.0, 270.0, 300.0,
    ];
    let thin_s = vec![
        0.4, 29.6, 30.0, 30.0, 30.0, 30.0, 30.0, 30.0, 30.0, 30.0, 30.0, 60.0,
    ];
    let (rebuilt, spans) = separate_collapsed_wedges(&thin_b, &thin_s, &fwd, 1.0).unwrap();
    assert_eq!(
        spans,
        vec![
            1.0,
            29.550774526678143,
            29.950086058519794,
            29.950086058519794,
            29.950086058519794,
            29.950086058519794,
            29.950086058519794,
            29.950086058519794,
            29.950086058519794,
            29.950086058519794,
            29.950086058519794,
            59.89845094664372,
        ]
    );
    assert_eq!(
        rebuilt,
        vec![
            0.0,
            1.0,
            30.550774526678143,
            60.50086058519794,
            90.45094664371774,
            120.40103270223753,
            150.35111876075732,
            180.3012048192771,
            210.2512908777969,
            240.20137693631668,
            270.1514629948365,
            300.1015490533563,
        ]
    );
    assert_eq!(spans.iter().sum::<f64>(), 360.0);

    let mut mixed = vec![false; 12];
    mixed[5] = true;
    assert_eq!(
        separate_collapsed_wedges(&thin_b, &thin_s, &mixed, 1.0).unwrap(),
        (thin_b.clone(), thin_s.clone())
    );
    let starved = vec![0.4, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0];
    assert_eq!(
        separate_collapsed_wedges(&thin_b, &starved, &fwd, 1.0).unwrap(),
        (thin_b.clone(), starved.clone())
    );

    let rev_b: Vec<f64> = (0..12).map(|i| 300.0 - f64::from(i) * 30.0).collect();
    let rev = vec![true; 12];
    let (rev_rebuilt, rev_spans) = separate_collapsed_wedges(&rev_b, &thin_s, &rev, 1.0).unwrap();
    assert_eq!(rev_spans, {
        let mut wide = vec![29.950086058519794; 9];
        let mut v = vec![1.0, 29.550774526678143];
        v.append(&mut wide);
        v.push(59.89845094664372);
        v
    });
    assert_eq!(
        rev_rebuilt,
        vec![
            300.0,
            299.0,
            269.44922547332186,
            239.49913941480207,
            209.5490533562823,
            179.5989672977625,
            149.6488812392427,
            119.69879518072293,
            89.74870912220314,
            59.798623063683344,
            29.84853700516355,
            -0.1015490533562442,
        ]
    );

    assert!(!modern_wedges_overlap(&even_s, &fwd).unwrap());
    assert!(modern_wedges_overlap(&even_s, &mixed).unwrap());
    assert!(!modern_wedges_overlap(&[30.0 + 1e-4 / 12.0; 12], &fwd).unwrap());
    assert!(modern_wedges_overlap(&[30.0 + 1.0001e-4 / 12.0; 12], &fwd).unwrap());
    assert!(!modern_wedges_overlap(&thin_s, &fwd).unwrap());
}

#[test]
fn drawer_rejects_invalid_percentages_before_rendering() {
    let mut data = synthetic_natal_data();
    let ChartData::Single(single) = &mut data else {
        unreachable!()
    };
    single.element_distribution.fire = f64::INFINITY;
    assert!(matches!(
        ChartDrawer::new(&data),
        Err(KerykeionError::InvalidConfiguration(_))
    ));
}
/// The public chart entry must select the Source profile, independently of the
/// legacy compact optimizer retained for its existing Rust callers.
#[test]
fn configured_svg_default_public_postprocessor_uses_source_format() {
    let svg = "<svg xmlns='http://www.w3.org/2000/svg'><circle r='12.34567'/></svg>";
    assert_eq!(
        crate::rendering::charts::apply_svg_post_processing(svg, true, false),
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<svg xmlns=\"http://www.w3.org/2000/svg\">\n <circle r=\"12.346\"/>\n</svg>\n"
    );
}

/// A dateless return may enter geometry. Default titles preserve the Source
/// missing-ISO failure; caller titles bypass it without inventing an instant.
#[test]
fn canonical_return_drawers_preserve_optional_metadata_and_title_guards() {
    use crate::foundation::models::BaseMetadata;
    use crate::subjects::chart_data::{
        ChartDataOptions, create_return_chart_data, create_single_wheel_return_chart_data,
    };
    use crate::techniques::returns::{ReturnSubject, ReturnType};
    let dated = synthetic_natal_data();
    let ChartData::Single(single) = dated else {
        unreachable!()
    };
    let mut returning = ReturnSubject {
        subject: Box::new(single.subject.clone().into_base()),
        return_type: ReturnType::Solar,
    };
    returning.subject.metadata = BaseMetadata::default();
    let options = ChartDataOptions::default();
    let shapes = [
        create_single_wheel_return_chart_data(&returning, &options).unwrap(),
        create_return_chart_data(&single.subject, &returning, &options).unwrap(),
    ];
    for data in shapes {
        let drawer = ChartDrawer::new(&data).unwrap();
        let default_title = if data.chart_type().is_dual() {
            drawer.dual_chart_title(None)
        } else {
            drawer.chart_title(None)
        };
        assert_eq!(
            default_title,
            Err(
                crate::rendering::aspect_grids::AspectListError::Application(
                    KerykeionError::MissingField {
                        name: "startswith",
                        message: "'NoneType' object has no attribute 'startswith'".into(),
                    }
                )
            )
        );
        let custom = if data.chart_type().is_dual() {
            drawer.dual_chart_title(Some("Owned title"))
        } else {
            drawer.chart_title(Some("Owned title"))
        };
        assert_eq!(custom.unwrap(), "Owned title");
        let drawer = ChartDrawer::with_options(
            &data,
            ChartDrawerOptions {
                custom_title: Some("Owned title".into()),
                style: ChartStyle::Modern,
                ..ChartDrawerOptions::default()
            },
        )
        .unwrap();
        let svg = drawer.render_wheel().unwrap().svg;
        assert!(svg.contains("<svg"));
        assert!(svg.contains("Owned title"));
        if !data.chart_type().is_dual() {
            assert!(!svg.contains("1990-06-15"));
        }
    }
    assert_eq!(returning.subject.metadata, BaseMetadata::default());
}

/// Custom fields stay plain until after callback-owned rows have been packed.
#[test]
fn custom_renderer_retains_callback_packing_escaping_and_scalar_formatting() {
    struct CustomFields;
    impl TemplateRenderer for CustomFields {
        type Error = &'static str;

        fn render(
            &mut self,
            fields: &mut HashMap<String, TemplateValue>,
            prepared_sections: &HashMap<String, String>,
        ) -> std::result::Result<(), Self::Error> {
            assert!(matches!(
                fields.get("chart_width"),
                Some(TemplateValue::Float(_))
            ));
            assert!(matches!(
                fields.get("title_translate_y"),
                Some(TemplateValue::Integer(_))
            ));
            assert!(!fields.contains_key("chart_font_family"));
            assert!(!fields.contains_key("bottom_left_translate_y"));
            assert!(!fields.contains_key("lunar_phase_translate_y"));
            fields.extend(
                prepared_sections
                    .iter()
                    .map(|(key, value)| (key.clone(), TemplateValue::Text(value.clone()))),
            );
            // Missing bottom rows, unlike missing fragments, are filled by
            // the packing stage. An empty lunar field must count as absent.
            for index in 0..6 {
                fields.remove(&format!("bottom_left_{index}"));
            }
            fields.insert("bottom_left_1".into(), TemplateValue::Text("<row>&".into()));
            fields.insert("makeLunarPhase".into(), TemplateValue::Text(String::new()));
            fields.insert(
                "stringTitle".into(),
                TemplateValue::Text("<renderer>&".into()),
            );
            fields.insert("stringDescription".into(), TemplateValue::Float(12.5));
            fields.insert("title_translate_y".into(), TemplateValue::Integer(-17));
            fields.insert(
                "chart_font_family".into(),
                TemplateValue::Text("caller font".into()),
            );
            fields.insert(
                "makePlanets".into(),
                TemplateValue::Text("<g id=\"callback-fragment\"/>".into()),
            );
            Ok(())
        }
    }

    for data in [
        synthetic_natal_data(),
        synthetic_dual_data(ChartType::Transit),
    ] {
        let drawer = ChartDrawer::new(&data).unwrap();
        let offsets = if data.chart_type().is_dual() {
            drawer.dual_grown_layout().offsets
        } else {
            drawer.single_grown_layout().offsets
        };
        let mut bottom = std::array::from_fn(|_| String::new());
        bottom[1] = "<row>&".into();
        let (lunar_y, bottom_y) = pack_single_bottom_block(
            data.chart_type(),
            &mut bottom,
            false,
            offsets.lunar_phase,
            offsets.bottom_left,
        );
        let options = SvgRenderOptions {
            style: Some(ChartStyle::Classic),
            minify: true,
            remove_css_variables: true,
            ..Default::default()
        };
        let mut postprocess_calls = 0;
        let result = drawer
            .render_with_renderer_and_postprocessor(
                &options,
                &mut CustomFields,
                &mut |svg, minify, css| {
                    postprocess_calls += 1;
                    assert!(minify && css);
                    assert!(svg.contains("&lt;renderer&gt;&amp;"));
                    assert!(svg.contains("&lt;row&gt;&amp;"));
                    assert!(!svg.contains("&amp;lt;"));
                    assert!(svg.contains("<g id=\"callback-fragment\"/>"));
                    assert!(svg.contains("<desc id=\"kerykeion-chart-desc\">12.5</desc>"));
                    assert!(svg.contains("Top_Left_Text\" transform=\"translate(0,-17)"));
                    assert!(svg.contains(&format!(
                        "Bottom_Left_Text\" transform=\"translate(0,{bottom_y})"
                    )));
                    assert!(svg.contains(&format!(
                        "Lunar_Phase\" transform=\"translate(10,{lunar_y})"
                    )));
                    assert_eq!(svg.matches("<text kr:node=\"Bottom_Left_Text_").count(), 6);
                    assert!(!svg.contains("caller font"));
                    assert!(svg.contains(CHART_TEXT_FONT_FAMILY));
                    Ok(svg.to_owned())
                },
            )
            .unwrap();
        assert_eq!(postprocess_calls, 1);
        assert_eq!(result.template, ChartTemplateName::Chart);
    }
}

/// Variant overrides occur after the callback; full modern replacement does
/// not leak into the classic or standalone-document policies.
#[test]
fn custom_renderer_retains_variant_and_modern_replacement_boundaries() {
    struct MarkedSections;
    impl TemplateRenderer for MarkedSections {
        type Error = &'static str;

        fn render(
            &mut self,
            fields: &mut HashMap<String, TemplateValue>,
            prepared_sections: &HashMap<String, String>,
        ) -> std::result::Result<(), Self::Error> {
            fields.extend(
                prepared_sections
                    .iter()
                    .map(|(key, value)| (key.clone(), TemplateValue::Text(value.clone()))),
            );
            for (key, value) in [
                ("viewbox", "callback-viewbox"),
                ("background_circle", "<g id=\"callback-circle\"/>"),
                ("makePlanets", "<g id=\"callback-planets\"/>"),
                ("makeAspectGrid", "<g id=\"callback-grid\"/>"),
            ] {
                fields.insert(key.into(), TemplateValue::Text(value.into()));
            }
            Ok(())
        }
    }

    for data in [
        synthetic_natal_data(),
        synthetic_dual_data(ChartType::Transit),
    ] {
        let drawer = ChartDrawer::new(&data).unwrap();
        for style in [ChartStyle::Classic, ChartStyle::Modern] {
            for variant in [SvgVariant::Full, SvgVariant::Wheel, SvgVariant::AspectGrid] {
                let options = SvgRenderOptions {
                    style: Some(style),
                    ..Default::default()
                };
                let result = drawer
                    .render_variant_with_renderer_and_postprocessor(
                        variant,
                        &options,
                        &mut MarkedSections,
                        &mut |svg, _, _| Ok(svg.to_owned()),
                    )
                    .unwrap();
                let full = variant == SvgVariant::Full;
                let classic_wheel =
                    style == ChartStyle::Classic && variant != SvgVariant::AspectGrid;
                assert_eq!(result.svg.contains("callback-viewbox"), full);
                assert_eq!(result.svg.contains("callback-grid"), full);
                assert_eq!(result.svg.contains("callback-circle"), classic_wheel);
                assert_eq!(result.svg.contains("callback-planets"), classic_wheel);
                assert_eq!(result.style, style);
            }
        }
    }
}

/// Callback, substitution and postprocessor failures retain distinct ordering;
/// an empty fragment remains valid while an omitted required fragment fails.
#[test]
fn custom_renderer_retains_failure_order_and_missing_empty_distinction() {
    use crate::rendering::aspect_grids::AspectListError;

    struct FragmentRenderer {
        fail_callback: bool,
        omit_fragment: bool,
        calls: usize,
    }
    impl TemplateRenderer for FragmentRenderer {
        type Error = &'static str;

        fn render(
            &mut self,
            fields: &mut HashMap<String, TemplateValue>,
            prepared_sections: &HashMap<String, String>,
        ) -> std::result::Result<(), Self::Error> {
            self.calls += 1;
            if self.fail_callback {
                return Err("original callback failure");
            }
            fields.extend(
                prepared_sections
                    .iter()
                    .map(|(key, value)| (key.clone(), TemplateValue::Text(value.clone()))),
            );
            if self.omit_fragment {
                fields.remove("background_circle");
            } else {
                fields.insert(
                    "background_circle".into(),
                    TemplateValue::Text(String::new()),
                );
            }
            Ok(())
        }
    }

    let data = synthetic_natal_data();
    let drawer = ChartDrawer::new(&data).unwrap();
    let options = SvgRenderOptions {
        style: Some(ChartStyle::Classic),
        ..Default::default()
    };
    let mut renderer = FragmentRenderer {
        fail_callback: true,
        omit_fragment: true,
        calls: 0,
    };
    let mut postprocess_calls = 0;
    let mut postprocess = |_: &str, _: bool, _: bool| {
        postprocess_calls += 1;
        Err(AspectListError::Value("original postprocessor failure"))
    };
    let callback_error = drawer
        .render_with_renderer_and_postprocessor(&options, &mut renderer, &mut postprocess)
        .unwrap_err();
    assert!(matches!(
        callback_error,
        RendererError::Callback("original callback failure")
    ));
    assert_eq!(renderer.calls, 1);

    renderer.fail_callback = false;
    let missing_error = drawer
        .render_with_renderer_and_postprocessor(&options, &mut renderer, &mut postprocess)
        .unwrap_err();
    assert!(matches!(
        missing_error,
        RendererError::Template(AspectListError::TemplateKey(key)) if key == "background_circle"
    ));
    assert_eq!(renderer.calls, 2);

    renderer.omit_fragment = false;
    let postprocessor_error = drawer
        .render_with_renderer_and_postprocessor(&options, &mut renderer, &mut postprocess)
        .unwrap_err();
    assert!(matches!(
        postprocessor_error,
        RendererError::Template(AspectListError::Value("original postprocessor failure"))
    ));
    assert_eq!(renderer.calls, 3);
    assert_eq!(postprocess_calls, 1);
}

#[test]
fn degree_difference_propagates_fmod_domain_error() {
    use crate::rendering::aspect_grids::AspectListError;

    // Preserve one regression across the checked return-type transition.
    struct Outcome(std::result::Result<f64, AspectListError>);
    impl From<f64> for Outcome {
        fn from(value: f64) -> Self {
            Self(Ok(value))
        }
    }
    impl From<std::result::Result<f64, AspectListError>> for Outcome {
        fn from(value: std::result::Result<f64, AspectListError>) -> Self {
            Self(value)
        }
    }

    for (a, b) in [
        (f64::INFINITY, 0.0),
        (f64::NEG_INFINITY, 0.0),
        (f64::MAX, -f64::MAX),
    ] {
        assert_eq!(
            Outcome::from(degree_difference(a, b)).0,
            Err(AspectListError::Value("math domain error"))
        );
    }
    assert_eq!(Outcome::from(degree_difference(350.0, 10.0)).0, Ok(20.0));
    assert!(
        Outcome::from(degree_difference(f64::NAN, 0.0))
            .0
            .unwrap()
            .is_nan()
    );
}
