//! Check wheel and canvas sizing for chart data and display options.

use super::*;

#[test]
fn configured_grid_symbols_and_aspect_aliases_survive_full_documents() {
    for mut data in [
        synthetic_natal_data(),
        synthetic_dual_data(ChartType::Synastry),
    ] {
        let aspects = match &mut data {
            ChartData::Single(single) => &mut single.aspects,
            ChartData::Dual(dual) => &mut dual.aspects,
            ChartData::CanonicalSingle(_) | ChartData::CanonicalDual(_) => {
                unreachable!("this synthetic fixture contains dated subjects")
            }
        };
        for aspect in aspects
            .iter_mut()
            .filter(|aspect| aspect.aspect == "conjunction")
        {
            aspect.aspect = "custom conjunction".to_owned();
        }
        let mut options = ChartDrawerOptions::default();
        options
            .celestial_points_settings
            .iter_mut()
            .find(|setting| setting.name == "Sun")
            .unwrap()
            .glyph_id = Some("Moon".to_owned());
        options
            .aspects_settings
            .iter_mut()
            .find(|setting| setting.name == "conjunction")
            .unwrap()
            .name = "custom conjunction".to_owned();
        let drawer = ChartDrawer::with_options(&data, options).unwrap();
        let rows = match &data {
            ChartData::Single(_) => drawer.grid_planets(),
            ChartData::Dual(_) => drawer.dual_aspect_grid_planets(),
            ChartData::CanonicalSingle(_) | ChartData::CanonicalDual(_) => {
                unreachable!("this synthetic fixture contains dated subjects")
            }
        };
        assert_eq!(
            rows.iter()
                .find(|row| row.name == "Sun")
                .unwrap()
                .glyph_id
                .as_deref(),
            Some("Moon")
        );
        assert!(
            drawer
                .aspect_grid_settings()
                .iter()
                .any(|row| row.name == "custom conjunction" && row.degree == 0)
        );
        for style in [ChartStyle::Classic, ChartStyle::Modern] {
            let svg = drawer
                .render_with_options(&SvgRenderOptions {
                    style: Some(style),
                    ..Default::default()
                })
                .unwrap()
                .svg;
            assert!(svg.contains("xlink:href='#orb0'"));
            assert!(svg.contains("kr:node='Aspect"));
        }
    }
}

#[test]
fn sparse_dual_grid_preserves_global_order_and_unpopulated_rows() {
    let mut data = synthetic_dual_data(ChartType::Synastry);
    let ChartData::Dual(dual) = &mut data else {
        unreachable!()
    };
    dual.active_points = ["Moon", "Mars", "Sun", "Venus"].map(String::from).to_vec();
    dual.first_subject.moon = None;
    dual.first_subject.venus = None;
    dual.second_subject.sun = None;
    dual.second_subject.mars = None;
    dual.second_subject.venus = None;
    let defaults = default_celestial_points_settings();
    let options = ChartDrawerOptions {
        celestial_points_settings: ["Sun", "Moon", "Mars", "Venus"]
            .iter()
            .map(|name| {
                defaults
                    .iter()
                    .find(|row| row.name == *name)
                    .unwrap()
                    .clone()
            })
            .collect(),
        ..Default::default()
    };
    let drawer = ChartDrawer::with_options(&data, options).unwrap();
    let rows = drawer.dual_aspect_grid_planets();
    assert_eq!(
        rows.iter().map(|row| row.name.as_str()).collect::<Vec<_>>(),
        ["Sun", "Moon", "Mars", "Venus"],
    );
    assert_eq!(drawer.dual_active_counts(), (2, 1));
    assert_eq!(drawer.grid_setting_ids(), [0, 1, 4, 3]);
    assert_eq!(drawer.dual_aspect_grid().matches("<rect ").count(), 28);
}

#[test]
fn repeated_grid_settings_retain_independent_ids_and_glyphs() {
    for mut data in [
        synthetic_natal_data(),
        synthetic_dual_data(ChartType::Synastry),
    ] {
        match &mut data {
            ChartData::Single(single) => {
                single.active_points = ["Sun", "Mercury"].map(String::from).to_vec();
            }
            ChartData::Dual(dual) => {
                dual.active_points = ["Sun", "Mercury"].map(String::from).to_vec();
            }
            ChartData::CanonicalSingle(_) | ChartData::CanonicalDual(_) => {
                unreachable!("this synthetic fixture contains dated subjects")
            }
        }
        let defaults = default_celestial_points_settings();
        let mut first = defaults
            .iter()
            .find(|row| row.name == "Sun")
            .unwrap()
            .clone();
        first.glyph_id = Some("Sun".to_owned());
        let mut duplicate = first.clone();
        duplicate.id = 1000;
        duplicate.glyph_id = Some("Mars".to_owned());
        let mercury = defaults
            .iter()
            .find(|row| row.name == "Mercury")
            .unwrap()
            .clone();
        let options = ChartDrawerOptions {
            celestial_points_settings: vec![first, duplicate, mercury],
            ..Default::default()
        };
        let drawer = ChartDrawer::with_options(&data, options).unwrap();
        let (rows, grid) = match &data {
            ChartData::Single(_) => (drawer.grid_planets(), drawer.single_aspect_grid(50, 250)),
            ChartData::Dual(_) => (drawer.dual_aspect_grid_planets(), drawer.dual_aspect_grid()),
            ChartData::CanonicalSingle(_) | ChartData::CanonicalDual(_) => {
                unreachable!("this synthetic fixture contains dated subjects")
            }
        };
        assert_eq!(drawer.grid_setting_ids(), [0, 1000, 2]);
        assert_eq!(rows[0].glyph_id.as_deref(), Some("Sun"));
        assert_eq!(rows[1].glyph_id.as_deref(), Some("Mars"));
        assert_eq!(grid.matches("xlink:href=\"#orb0\"").count(), 1);
    }
}

#[test]
fn grid_activation_keeps_new_channel_rows_before_existing_names() {
    let mut data = synthetic_natal_data();
    let ChartData::Single(single) = &mut data else {
        unreachable!()
    };
    single.active_points = vec!["Mercury".to_owned()];
    for name in ["Sun", "Catalog Star"] {
        let mut point = single.subject.sun.as_ref().unwrap().clone();
        point.name = name.to_owned();
        single.subject.fixed_stars.push(point);
    }
    for name in ["Venus", "Sun_Moon_Midpoint"] {
        let mut point = single.subject.sun.as_ref().unwrap().clone();
        point.name = name.to_owned();
        point.point_type = PointType::Midpoint;
        single.subject.active_midpoints.push(point);
    }
    let drawer = ChartDrawer::new(&data).unwrap();
    assert_eq!(
        drawer
            .grid_planets()
            .iter()
            .map(|row| row.name.as_str())
            .collect::<Vec<_>>(),
        [
            "Mercury",
            "Catalog Star",
            "Sun",
            "Sun_Moon_Midpoint",
            "Venus"
        ],
    );
}

#[test]
fn wide_grid_ids_remain_aligned_after_inactive_filtering() {
    let ChartData::Single(single) = synthetic_natal_data() else {
        unreachable!()
    };
    let mut aspect = single.aspects[0].clone();
    aspect.p1 = 1000;
    let rows = [
        GridPlanet {
            name: "Sun".to_owned(),
            id: 0,
            is_active: false,
            glyph_id: None,
        },
        GridPlanet {
            name: "Sun".to_owned(),
            id: 0,
            is_active: true,
            glyph_id: None,
        },
        GridPlanet {
            name: "Mercury".to_owned(),
            id: 0,
            is_active: true,
            glyph_id: None,
        },
    ];
    let ids = [i64::MAX, 1000, 2];
    for grid in [
        draw_aspect_grid_with_ids(
            "black",
            &rows,
            &[aspect.clone()],
            AspectGridLayout::Triangular { x: 50, y: 250 },
            None,
            Some(&ids),
        ),
        draw_aspect_grid_with_ids(
            "black",
            &rows,
            &[aspect],
            AspectGridLayout::Rectangular {
                x: 50,
                y: 250,
                cell_size: 14,
            },
            None,
            Some(&ids),
        ),
    ] {
        assert_eq!(grid.matches("xlink:href=\"#orb0\"").count(), 1);
    }
}

#[test]
fn single_full_chart_fixed_width_keeps_initial_canvas() {
    // `auto_size` off freezes the width at the initial 870 (same
    // height, no grid shift) while the wheel stays at its origin.
    let data = synthetic_natal_data();
    let drawer = ChartDrawer::with_options(
        &data,
        ChartDrawerOptions {
            style: ChartStyle::Classic,
            auto_size: false,
            ..Default::default()
        },
    )
    .unwrap();
    let rendered = drawer.render().unwrap();
    assert!(rendered.svg.contains("viewBox='0 -15 870 580'"));
    assert!(rendered.svg.contains("translate(100,50)"));
}

#[test]
fn grid_only_document_frames_tight_viewbox() {
    // Five active planets at the (50, 250) origin: the tight viewBox
    // is "40 170 90 104"; the grid carries the conjunction glyph and
    // no template token survives.
    let data = synthetic_natal_data();
    let drawer = ChartDrawer::with_options(
        &data,
        ChartDrawerOptions {
            style: ChartStyle::Classic,
            ..Default::default()
        },
    )
    .unwrap();
    let rendered = drawer.render_aspect_grid().unwrap();
    assert_eq!(rendered.template, ChartTemplateName::AspectGridOnly);
    assert!(rendered.svg.contains("viewBox='40 170 90 104'"));
    assert!(rendered.svg.contains("xlink:href='#orb0'"));
    assert!(rendered.svg.contains("Test &lt;Name&gt; &amp; Co"));
    assert!(!rendered.svg.contains("$makeAspectGrid"));
    assert!(!rendered.svg.contains("$viewbox"));
}

#[test]
fn grid_only_document_renders_dual_transit_grid() {
    // Dual grid-only document (`generate_aspect_grid_only_svg_string`
    // dual arm): the rectangular transit grid over the five union rows
    // at the (50, 250) origin inside the dual tight viewBox, with the
    // dual title substituted and no template token surviving. The left
    // header column at x = 50 - 14 = 36 and the left-grown viewBox
    // "26 170 104 104" discriminate against the triangular single-wheel
    // grid, which has neither.
    let data = synthetic_dual_data(ChartType::Transit);
    let drawer = ChartDrawer::with_options(
        &data,
        ChartDrawerOptions {
            style: ChartStyle::Classic,
            ..Default::default()
        },
    )
    .unwrap();
    let rendered = drawer.render_aspect_grid().unwrap();
    assert_eq!(rendered.template, ChartTemplateName::AspectGridOnly);
    assert!(rendered.svg.contains("viewBox='26 170 104 104'"));
    assert!(rendered.svg.contains("x='36'"));
    assert!(rendered.svg.contains("xlink:href='#orb0'"));
    assert!(rendered.svg.contains("Test &lt;Name&gt; &amp; Co"));
    assert!(!rendered.svg.contains("$makeAspectGrid"));
    assert!(!rendered.svg.contains("$viewbox"));
}

#[test]
fn natal_single_render_packs_info_panel() {
    // The synthetic subject is moonless, diurnal, tropical and
    // geocentric: four filled rows pack to slots 2..5, the block
    // drops 7 px and the glyph rides one step below its template
    // height (438 + 14).
    let data = synthetic_natal_data();
    let drawer = ChartDrawer::new(&data).unwrap();
    let rendered = drawer.render().unwrap();
    assert!(rendered.svg.contains(">Location:</text>"));
    assert!(rendered.svg.contains("Test &lt;Name&gt; &amp; Co"));
    assert!(rendered.svg.contains(">Zodiac: Tropical</text>"));
    assert!(rendered.svg.contains("transform='translate(0,7)'"));
    assert!(rendered.svg.contains("transform='translate(10,452)'"));
    assert!(!rendered.svg.contains("$top_left_0"));
    assert!(!rendered.svg.contains("$bottom_left_0"));
}

#[test]
fn italian_natal_render_carries_translated_info_panel() {
    // Factory → drawer wiring for a non-English pack: the same
    // synthetic moonless subject renders its info rows through the
    // drawer translator (source `InfoSectionBuilder._translate`).
    let data = synthetic_natal_data();
    let drawer = ChartDrawer::with_options(
        &data,
        ChartDrawerOptions {
            chart_language: ChartLanguage::It,
            ..ChartDrawerOptions::default()
        },
    )
    .unwrap();
    let rendered = drawer.render().unwrap();
    assert!(rendered.svg.contains(">Località:</text>"));
    assert!(rendered.svg.contains(">Zodiaco: Tropicale</text>"));
    assert!(
        rendered
            .svg
            .contains(">Prospettiva: Geocentrico Apparente</text>")
    );
    assert!(!rendered.svg.contains(">Location:</text>"));
    assert!(!rendered.svg.contains("$top_left_0"));
}

#[test]
fn italian_transit_render_carries_translated_info_panel() {
    // Dual wiring: the Transit panel reads the translated natal /
    // transit wheel names and the `Transit`-keyed lunar prefix.
    let data = synthetic_dual_data(ChartType::Transit);
    let drawer = ChartDrawer::with_options(
        &data,
        ChartDrawerOptions {
            style: ChartStyle::Classic,
            chart_language: ChartLanguage::It,
            ..ChartDrawerOptions::default()
        },
    )
    .unwrap();
    let rendered = drawer.render().unwrap();
    assert!(rendered.svg.contains(">Zodiaco: Tropicale</text>"));
    assert!(!rendered.svg.contains(">Zodiac: Tropical</text>"));
    assert!(!rendered.svg.contains("$bottom_left_0"));
}

#[test]
fn italian_transit_render_carries_translated_side_grids() {
    // Drawer wiring for translated side grids: the Transit outer-wheel
    // header, the single comparison tables and their estimator-driven
    // cusp origin all resolve through the drawer translator (source
    // `setup_grids` / `setup_house_comparison` over `_translate` and
    // the drawer's language model).
    let data = synthetic_dual_data(ChartType::Transit);
    let drawer = ChartDrawer::with_options(
        &data,
        ChartDrawerOptions {
            style: ChartStyle::Classic,
            chart_language: ChartLanguage::It,
            ..ChartDrawerOptions::default()
        },
    )
    .unwrap();
    assert_eq!(drawer.dual_outer_wheel_label(), "Transito");
    assert_eq!(drawer.dual_comparison_point_label(), "Punto di transito");
    assert_eq!(drawer.dual_comparison_cusp_label(), "Cuspide di transito");
    let rendered = drawer.render().unwrap();
    assert!(rendered.svg.contains("Transito (Cerchio Esterno)</text>"));
    assert!(rendered.svg.contains(">Punto di transito</text>"));
    assert!(rendered.svg.contains(">Posizione in casa</text>"));
    assert!(
        rendered
            .svg
            .contains(">Confronto posizioni nelle case</text>")
    );
    assert!(!rendered.svg.contains("(Inner Wheel)"));
    assert!(!rendered.svg.contains(">Transit Point</text>"));
    assert!(!rendered.svg.contains("$makeHouseComparisonGrid"));
}

#[test]
fn translated_cusp_label_drives_house_grid_chaining() {
    // Drawer wiring for the translated chaining estimators: with an
    // out-of-bounds Moon on display, the house grid chains past the
    // badge through the translated `cusp` label (source
    // `_house_grid_left_extent` over `self._translate`), so the
    // Italian grid lands at x=760 while the English grid stays at the
    // 750 px default (pinned-Python `chain_oob` arms).
    let mut data = synthetic_natal_data();
    if let ChartData::Single(single) = &mut data
        && let Some(moon) = single.subject.moon.as_mut()
    {
        moon.is_out_of_bounds = Some(true);
    }
    for (language, x) in [(ChartLanguage::En, 750), (ChartLanguage::It, 760)] {
        let drawer = ChartDrawer::with_options(
            &data,
            ChartDrawerOptions {
                chart_language: language,
                show_out_of_bounds: true,
                ..ChartDrawerOptions::default()
            },
        )
        .unwrap();
        let rendered = drawer.render().unwrap();
        assert!(
            rendered
                .svg
                .contains(&format!("<g transform='translate({x},30)'>")),
            "{language:?} house grid at x={x}",
        );
    }
    let english = ChartDrawer::with_options(
        &data,
        ChartDrawerOptions {
            show_out_of_bounds: true,
            ..ChartDrawerOptions::default()
        },
    )
    .unwrap()
    .render()
    .unwrap();
    assert!(!english.svg.contains("<g transform='translate(760,30)'>"));
}

/// The selected right margin applies once, whichever panel sets the automatic width.
#[test]
fn dual_padding_follows_the_drawer_and_preserves_fixed_widths() {
    for kind in [
        ChartType::Synastry,
        ChartType::Transit,
        ChartType::DualReturnChart,
        ChartType::Progression,
    ] {
        let data = synthetic_dual_data(kind);
        for comparisons in [false, true] {
            let width = |padding, auto_size| {
                let drawer = ChartDrawer::with_options(
                    &data,
                    ChartDrawerOptions {
                        padding,
                        auto_size,
                        show_house_position_comparison: comparisons,
                        show_cusp_position_comparison: comparisons,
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
                drawer.dual_canvas_width(layout.height, panel).unwrap()
            };
            assert_eq!(width(85, true) - width(20, true), 65, "{kind:?}");
            assert_eq!(width(0, true) + 20, width(20, true), "{kind:?}");
            assert_eq!(width(85, false), width(20, false), "{kind:?}");
        }
    }
}

#[test]
fn dual_transit_render_packs_info_panel() {
    // The synthetic pair is moonless, so no disc is drawn: the `elif`
    // filled arm drifts 14 px off the legacy last row and reclaims the
    // 30 px disc footprint on the default canvas (518/0 offsets).
    let data = synthetic_dual_data(ChartType::Transit);
    let drawer = ChartDrawer::with_options(
        &data,
        ChartDrawerOptions {
            style: ChartStyle::Classic,
            ..ChartDrawerOptions::default()
        },
    )
    .unwrap();
    let rendered = drawer.render().unwrap();
    assert!(rendered.svg.contains(">Zodiac: Tropical</text>"));
    assert!(rendered.svg.contains("translate(10,532)"));
    assert!(rendered.svg.contains("translate(0,30)"));
    assert!(!rendered.svg.contains("$bottom_left_0"));
    assert!(!rendered.svg.contains("$lunar_phase_translate_y"));
}

#[test]
fn dual_progression_renders_transit_layout_with_progression_labels() {
    let data = synthetic_dual_data(ChartType::Progression);
    let drawer = ChartDrawer::with_options(
        &data,
        ChartDrawerOptions {
            style: ChartStyle::Classic,
            ..ChartDrawerOptions::default()
        },
    )
    .unwrap();
    let rendered = drawer.render().unwrap();
    // Title: em dash, both raw names, no transit date.
    assert!(
        rendered
            .svg
            .contains("Progression: Test &lt;Name&gt; &amp; Co — Second &lt;Name&gt; &amp; Co")
    );
    assert!(!rendered.svg.contains("Transits for"));
    // Aspect list, outer wheel, comparison and info rows relabelled.
    assert!(
        rendered
            .svg
            .contains("Test &lt;Name&gt; &amp; Co - Progression Aspects:")
    );
    assert!(rendered.svg.contains(">Progression (Outer Wheel)</text>"));
    assert!(rendered.svg.contains(">Progressed Point</text>"));
    assert!(
        rendered
            .svg
            .contains(">Progression: 2000-01-01 12:00 [+01:00]</text>")
    );
    assert!(!rendered.svg.contains(">Transit (Outer Wheel)"));
    assert!(!rendered.svg.contains(">Transit Point"));
    assert!(!rendered.svg.contains(" - Transit aspects"));
    // Both synthetic wheels share the natal instant, so the directed
    // gate blanks the sect line like a solar arc.
    assert!(!rendered.svg.contains("Diurnal"));
    // Transit-only exclusions do not apply: inner house numbers stay
    // visible and the outer-ring houses stay drawn.
    assert!(rendered.svg.contains("fill-opacity: .4;"));
    assert!(rendered.svg.contains("class='transit-planet-name'"));
    // Transit-like side tables: chained main houses, no secondary
    // houses grid, same canvas floor as Transit.
    assert!(rendered.svg.contains("<g transform='translate(750,30)'>"));
    assert!(!rendered.svg.contains("$makeSecondaryHousesGrid"));
    assert!(rendered.svg.contains("viewBox='0 -15 1244 580'"));
    assert!(!rendered.svg.contains("$makeHouseComparisonGrid"));
}

#[test]
fn progression_minimum_width_matches_transit() {
    let wheel_right = 100.0 + 2.0 * MAIN_RADIUS + DUAL_CANVAS_PADDING as f64;
    let transit = synthetic_dual_data(ChartType::Transit);
    let transit_drawer = ChartDrawer::with_options(
        &transit,
        ChartDrawerOptions {
            style: ChartStyle::Classic,
            ..ChartDrawerOptions::default()
        },
    )
    .unwrap();
    let data = synthetic_dual_data(ChartType::Progression);
    let drawer = ChartDrawer::with_options(
        &data,
        ChartDrawerOptions {
            style: ChartStyle::Classic,
            ..ChartDrawerOptions::default()
        },
    )
    .unwrap();
    // The Progression renderer inherits the Transit floor.
    assert_eq!(
        drawer.dual_minimum_width(wheel_right),
        transit_drawer.dual_minimum_width(wheel_right)
    );
    assert_eq!(drawer.dual_minimum_width(wheel_right), 600);
    assert_eq!(drawer.dual_minimum_width(10.0), 450);
}

#[test]
fn dual_return_minimum_width_is_ultra_wide_half() {
    let data = synthetic_dual_data(ChartType::DualReturnChart);
    let drawer = ChartDrawer::with_options(
        &data,
        ChartDrawerOptions {
            style: ChartStyle::Classic,
            ..ChartDrawerOptions::default()
        },
    )
    .unwrap();
    // The ultra-wide canvas (1320) halves to a 660 floor, above the
    // default wheel footprint.
    let wheel_right = 100.0 + 2.0 * MAIN_RADIUS + DUAL_CANVAS_PADDING as f64;
    assert_eq!(drawer.dual_minimum_width(wheel_right), 660);
    assert_eq!(drawer.dual_minimum_width(10.0), 660);
}

#[test]
fn element_quality_panel_wiring_matches_source_branches() {
    // Only the Transit renderer blanks the pre-filled statistics panel
    // via `_clear_element_quality_strings` (Progression inherits the
    // call through `super().setup_info_sections`); single wheels and
    // every other dual type keep it. Synthetic natal totals are fire
    // 2 / earth 1 / air 1 / water 1 (40/20/20/20) and cardinal 2 /
    // fixed 2 / mutable 1 (40/40/20).
    let data = synthetic_natal_data();
    let drawer = ChartDrawer::new(&data).expect("natal drawer");
    let rendered = drawer.render().unwrap();
    // Note: the `*_string` rows after the first sit on their own
    // template line, so whitespace precedes the text (only the header
    // row follows its `>` inline).
    assert!(rendered.svg.contains("Elements:</text>"), "natal panel");
    assert!(rendered.svg.contains("Fire 40%</text>"), "natal fire");
    assert!(rendered.svg.contains("Fixed 40%</text>"), "natal fixed");
    assert!(
        !rendered.svg.contains("$elements_string"),
        "no token survives"
    );

    // Dual wheels with empty totals render the zero-total arm
    // (all shares 0%) unless their renderer clears the panel.
    let synastry = synthetic_dual_data(ChartType::Synastry);
    let drawer = ChartDrawer::new(&synastry).expect("synastry drawer");
    let rendered = drawer.render().unwrap();
    assert!(rendered.svg.contains("Elements:</text>"), "synastry panel");
    assert!(rendered.svg.contains("Fire 0%</text>"), "synastry zero arm");

    for chart_type in [ChartType::Transit, ChartType::Progression] {
        let data = synthetic_dual_data(chart_type);
        let drawer = ChartDrawer::new(&data).expect("dual drawer");
        let rendered = drawer.render().unwrap();
        assert!(
            !rendered.svg.contains("Elements:"),
            "{chart_type:?} panel must stay blank"
        );
        assert!(
            !rendered.svg.contains("$elements_string"),
            "{chart_type:?} no token survives"
        );
    }
}

#[test]
fn element_quality_panel_escapes_pack_overrides() {
    // Panel strings are plain text in `_PLAIN_TEXT_TEMPLATE_FIELDS`,
    // so a pack override carrying markup must render escaped.
    let data = synthetic_natal_data();
    let drawer = ChartDrawer::with_options(
        &data,
        ChartDrawerOptions {
            language_pack: Some(serde_json::json!({"fire": "Fu&<oco"})),
            ..Default::default()
        },
    )
    .expect("natal drawer");
    let rendered = drawer.render().unwrap();
    assert!(
        rendered.svg.contains("Fu&amp;&lt;oco 40%</text>"),
        "override escaped"
    );
}

#[test]
fn dual_table_mode_renders_union_grid_at_fixed_origin() {
    // Table mode with the default comparison grids on: the comparison
    // block (Transit 1244, Synastry 1560 with padding) outgrows the
    // aspect table in both shapes.
    for (chart_type, width) in [(ChartType::Transit, 1244), (ChartType::Synastry, 1560)] {
        let data = synthetic_dual_data(chart_type);
        let drawer = ChartDrawer::with_options(
            &data,
            ChartDrawerOptions {
                style: ChartStyle::Classic,
                double_chart_aspect_grid_type: DoubleChartAspectGridType::Table,
                ..ChartDrawerOptions::default()
            },
        )
        .unwrap();
        // Dispatch parity: the section is exactly the table arm.
        let layout = drawer.dual_grown_layout();
        let panel = right_panel_aspect_params(
            layout.height,
            layout.offsets.aspect_list,
            layout.offsets.title,
            drawer.dual_left_content_right_edge().unwrap(),
        );
        assert_eq!(
            drawer.dual_aspect_section(&panel, layout.height).unwrap(),
            (String::new(), drawer.dual_aspect_grid())
        );
        let rendered = drawer.render().unwrap();
        assert!(
            rendered
                .svg
                .contains(&format!("viewBox='0 -15 {width} 580'"))
        );
        // Union rows at the (550, 450) origin; the list title is gone.
        assert!(rendered.svg.contains("<rect x='550' y='436'"));
        assert!(!rendered.svg.contains("Transit aspects:"));
        assert!(!rendered.svg.contains("Synastry aspects:"));
    }
}

#[test]
fn dual_minimum_widths_follow_chart_type() {
    // Wheel right edge at the standard layout: 100 + 2 × 240.
    let wheel_right = 100.0 + 2.0 * MAIN_RADIUS;
    let transit = synthetic_dual_data(ChartType::Transit);
    let drawer = ChartDrawer::with_options(
        &transit,
        ChartDrawerOptions {
            style: ChartStyle::Classic,
            ..ChartDrawerOptions::default()
        },
    )
    .unwrap();
    assert_eq!(drawer.dual_minimum_width(wheel_right), 580);
    assert_eq!(drawer.dual_minimum_width(100.0), 450);
    let synastry = synthetic_dual_data(ChartType::Synastry);
    let drawer = ChartDrawer::with_options(
        &synastry,
        ChartDrawerOptions {
            style: ChartStyle::Classic,
            ..ChartDrawerOptions::default()
        },
    )
    .unwrap();
    assert_eq!(drawer.dual_minimum_width(wheel_right), 785);
    assert_eq!(drawer.dual_minimum_width(100.0), 785);
}

#[test]
fn dual_left_edge_matches_layout_table() {
    for (kind, house_right, cusp_right, baseline) in [
        (ChartType::Transit, 1224.0, 1524.0, 990.0),
        (ChartType::Progression, 1224.0, 1524.0, 990.0),
        (ChartType::Synastry, 1540.0, 1955.0, 1135.0),
        (ChartType::DualReturnChart, 1540.0, 1955.0, 1135.0),
    ] {
        let data = synthetic_dual_data(kind);
        for (house, cusp, expected) in [
            (false, false, baseline),
            (true, false, house_right),
            (true, true, cusp_right),
        ] {
            let drawer = ChartDrawer::with_options(
                &data,
                ChartDrawerOptions {
                    style: ChartStyle::Classic,
                    show_house_position_comparison: house,
                    show_cusp_position_comparison: cusp,
                    ..Default::default()
                },
            )
            .unwrap();
            assert_eq!(
                drawer.dual_left_content_right_edge().unwrap(),
                expected,
                "{kind:?}/{house}/{cusp}"
            );
        }
    }
}

#[test]
fn dual_right_panel_params_match_source_math() {
    // Standard 550 canvas: compact 12 px / 85 px spacing.
    let params = right_panel_aspect_params(550.0, 50.0, 0.0, 990.0);
    assert_eq!(
        params,
        RightPanelAspectParams {
            x_offset: 970,
            y_offset: -17,
            aspects_per_column: 41,
            line_height: 12,
            column_width: 85,
        }
    );
    // Tall charts use the roomy 14 px / 100 px spacing.
    let tall = right_panel_aspect_params(1200.0, 50.0, 0.0, 990.0);
    assert_eq!((tall.line_height, tall.column_width), (14, 100));
    assert_eq!(tall.aspects_per_column, 81);
    assert_eq!((tall.x_offset, tall.y_offset), (970, -17));
    // Boundary predicate: strictly above 24 on the deciding count.
    assert!(!right_panel_triggered(
        DoubleChartAspectGridType::List,
        24,
        24,
        30
    ));
    assert!(right_panel_triggered(
        DoubleChartAspectGridType::List,
        24,
        25,
        25
    ));
    assert!(right_panel_triggered(
        DoubleChartAspectGridType::Table,
        1,
        1,
        25
    ));
    assert!(!right_panel_triggered(
        DoubleChartAspectGridType::Table,
        24,
        24,
        24
    ));
}

#[test]
fn dual_canvas_layout_defaults_match_source() {
    // Five active points, one aspect: no growth, only the drift that
    // fires on every dual chart (grid +48, title −10 + 12).
    let layout = dual_canvas_layout(5, 1, DoubleChartAspectGridType::List, false, 240.0);
    assert_eq!(layout.height, 550.0);
    assert_eq!(
        (
            layout.offsets.wheel,
            layout.offsets.grid,
            layout.offsets.aspect_grid,
            layout.offsets.aspect_list,
        ),
        (50.0, 48.0, 50.0, 50.0)
    );
    assert_eq!(
        (
            layout.offsets.title,
            layout.offsets.elements,
            layout.offsets.qualities,
        ),
        (2.0, 12.0, 12.0)
    );
    assert_eq!(
        (layout.offsets.lunar_phase, layout.offsets.bottom_left),
        (518.0, 0.0)
    );
}

#[test]
fn dual_canvas_layout_grows_standard_mode() {
    // Twenty active points: six extra rows stack the wheel below the
    // grids and push every bottom-anchored group down by the growth.
    let layout = dual_canvas_layout(20, 3, DoubleChartAspectGridType::List, false, 240.0);
    assert_eq!(layout.height, 664.0);
    assert_eq!((layout.offsets.grid, layout.offsets.title), (84.0, 38.0));
    assert_eq!(
        (
            layout.offsets.wheel,
            layout.offsets.aspect_grid,
            layout.offsets.aspect_list,
        ),
        (164.0, 164.0, 164.0)
    );
    assert_eq!(
        (layout.offsets.lunar_phase, layout.offsets.bottom_left),
        (632.0, 114.0)
    );
}

#[test]
fn dual_canvas_layout_right_panel_overlaps() {
    // Thirty active points in right-panel mode: the wheel bottom aligns
    // with the grid content bottom, the height fits the taller of the
    // two, and the aspect list keeps its default origin.
    let layout = dual_canvas_layout(30, 200, DoubleChartAspectGridType::List, true, 240.0);
    assert_eq!(layout.height, 684.0);
    assert_eq!((layout.offsets.grid, layout.offsets.title), (144.0, 98.0));
    assert_eq!(
        (layout.offsets.wheel, layout.offsets.aspect_grid),
        (134.0, 134.0)
    );
    assert_eq!(layout.offsets.aspect_list, 50.0);
    assert_eq!(
        (layout.offsets.lunar_phase, layout.offsets.bottom_left),
        (652.0, 134.0)
    );
}

#[test]
fn dual_canvas_layout_grows_for_tall_aspect_columns() {
    // Past 154 aspects the standard list columns extend upward, so the
    // canvas grows to 761 and every bottom-anchored group follows.
    let layout = dual_canvas_layout(5, 200, DoubleChartAspectGridType::List, false, 240.0);
    assert_eq!(layout.height, 761.0);
    assert_eq!(
        (
            layout.offsets.wheel,
            layout.offsets.aspect_grid,
            layout.offsets.aspect_list,
        ),
        (261.0, 261.0, 261.0)
    );
    assert_eq!(
        (layout.offsets.lunar_phase, layout.offsets.bottom_left),
        (729.0, 211.0)
    );
    // Table mode never takes this branch; right-panel mode renders
    // full-height from the top.
    let table = dual_canvas_layout(5, 200, DoubleChartAspectGridType::Table, false, 240.0);
    assert_eq!(table.height, 550.0);
    let panel = dual_canvas_layout(30, 200, DoubleChartAspectGridType::List, true, 240.0);
    assert_eq!(panel.height, 684.0);
}

#[test]
fn dual_right_panel_table_origins_match_source() {
    // Transit hangs the grid off the panel origin (union of 3 rows).
    assert_eq!(transit_right_panel_grid_origin(970, -17, 3), (970, 55));
    // Synastry aligns the grid top near the chart title instead.
    assert_eq!(
        synastry_right_panel_grid_origin(970, 50.0, 2.0, 3),
        (970, 28)
    );
    // Empty charts still size one row.
    assert_eq!(transit_right_panel_grid_origin(970, -17, 0), (970, 27));
}

#[test]
fn dual_required_width_matches_layout_table() {
    let panel = right_panel_aspect_params(550.0, 50.0, 0.0, 990.0);
    let width = |chart_type, mode, right_panel, union_rows, aspect_count, canvas_height| {
        dual_required_width(DualWidthInputs {
            chart_type,
            mode,
            right_panel,
            union_rows,
            aspect_count,
            canvas_height,
            panel,
            main_radius: 240.0,
        })
        .unwrap()
    };
    // Standard Transit list: the secondary grid (990) wins over the
    // single-column list.
    assert_eq!(
        width(
            ChartType::Transit,
            DoubleChartAspectGridType::List,
            false,
            8,
            3,
            550.0
        ),
        1010
    );
    // Standard Synastry table: the secondary houses grid (1135) wins.
    assert_eq!(
        width(
            ChartType::Synastry,
            DoubleChartAspectGridType::Table,
            false,
            8,
            0,
            550.0
        ),
        1155
    );
    // Right-panel Transit list with 100 aspects: 3 compact columns past
    // the panel origin.
    assert_eq!(
        width(
            ChartType::Transit,
            DoubleChartAspectGridType::List,
            true,
            30,
            100,
            684.0
        ),
        1295
    );
    // Column counting: legacy rows first, full-height capacity after.
    assert_eq!(double_chart_aspect_columns(140, 550.0), 10);
    assert_eq!(double_chart_aspect_columns(150, 550.0), 11);
}
