//! Check the classic chart wheel, grids and their glyph placement.

use super::*;

#[test]
fn classic_annular_sectors_match_pinned_python() {
    for case in svg_renderer_reference()["classic"].as_array().unwrap() {
        let cusps: Vec<f64> = serde_json::from_value(case["cusps"].clone()).unwrap();
        let actual = classic_house_sectors(
            &cusps,
            case["radius"].as_f64().unwrap(),
            case["outer_offset"].as_f64().unwrap(),
            case["inner_offset"].as_f64().unwrap(),
            case["seventh"].as_f64().unwrap(),
            case["owner"].as_str(),
            case["quantize"].as_bool().unwrap(),
        )
        .unwrap();
        assert_eq!(
            actual,
            case["expected"].as_str().unwrap(),
            "{}",
            case["name"]
        );
    }
}

#[test]
fn classic_aspects_select_name_and_skip_missing_or_empty_inks() {
    let data = synthetic_natal_data();
    let ChartData::Single(single) = data else {
        unreachable!()
    };
    let mut settings = default_chart_aspects_settings();
    let first = settings
        .iter_mut()
        .find(|s| s.name == "conjunction")
        .unwrap();
    first.name = "different-name-same-degree".to_owned();
    assert!(
        classic_aspect_lines(240.0, 120.0, &single.aspects, &settings, 0.0, true, false)
            .unwrap()
            .is_empty()
    );
    let first = settings.iter_mut().find(|s| s.degree == 0).unwrap();
    first.name = "conjunction".to_owned();
    first.color.clear();
    assert!(
        classic_aspect_lines(240.0, 120.0, &single.aspects, &settings, 0.0, true, false)
            .unwrap()
            .is_empty()
    );
    settings.iter_mut().find(|s| s.degree == 0).unwrap().color = "#123456".to_owned();
    assert!(
        classic_aspect_lines(240.0, 120.0, &single.aspects, &settings, 0.0, true, false)
            .unwrap()
            .contains("stroke: #123456")
    );
}

#[test]
fn classic_duplicate_rows_keep_each_glyph_and_indicator_ink() {
    use quick_xml::events::Event;

    let glyphs = |svg: &str| {
        let mut reader = quick_xml::Reader::from_str(svg);
        let mut pending_point = false;
        let mut result = Vec::new();
        loop {
            match reader.read_event().unwrap() {
                Event::Start(element) | Event::Empty(element) => {
                    let attributes: HashMap<_, _> = element
                        .attributes()
                        .map(|attribute| {
                            let attribute = attribute.unwrap();
                            (
                                attribute.key.as_ref().to_owned(),
                                attribute
                                    .normalized_value(quick_xml::XmlVersion::Implicit1_0)
                                    .unwrap()
                                    .into_owned(),
                            )
                        })
                        .collect();
                    if attributes
                        .get("kr:node")
                        .is_some_and(|node| node == "ChartPoint")
                    {
                        pending_point = true;
                    }
                    if pending_point && element.name().as_ref() == "use" {
                        result.push(attributes["xlink:href"].clone());
                        pending_point = false;
                    }
                }
                Event::Eof => break,
                _ => {}
            }
        }
        result
    };
    for mut data in [
        synthetic_natal_data(),
        synthetic_dual_data(ChartType::Synastry),
    ] {
        let subject_count = match &mut data {
            ChartData::Single(single) => {
                single.active_points = ["Sun", "Mercury"].map(String::from).to_vec();
                1
            }
            ChartData::Dual(dual) => {
                dual.active_points = ["Sun", "Mercury"].map(String::from).to_vec();
                2
            }
            ChartData::CanonicalSingle(_) | ChartData::CanonicalDual(_) => {
                unreachable!("this synthetic fixture contains dated subjects")
            }
        };
        let defaults = default_celestial_points_settings();
        let mut first = defaults
            .iter()
            .find(|row| row.name == "Sun")
            .unwrap()
            .clone();
        first.color = "#123456".to_owned();
        let mut second = first.clone();
        second.id = 1000;
        second.glyph_id = Some("Moon".to_owned());
        second.color = "#abcdef".to_owned();
        let mercury = defaults
            .iter()
            .find(|row| row.name == "Mercury")
            .unwrap()
            .clone();
        let options = ChartDrawerOptions {
            style: ChartStyle::Classic,
            celestial_points_settings: vec![first, second, mercury],
            ..Default::default()
        };
        let drawer = ChartDrawer::with_options(&data, options).unwrap();
        let first_subject = match &data {
            ChartData::Single(single) => &single.subject,
            ChartData::Dual(dual) => &dual.first_subject,
            ChartData::CanonicalSingle(_) | ChartData::CanonicalDual(_) => {
                unreachable!("this synthetic fixture contains dated subjects")
            }
        };
        let rows = drawer.dual_point_settings(first_subject);
        assert_eq!(rows[0].color, "#123456");
        assert_eq!(rows[1].color, "#abcdef");
        assert_eq!(rows[0].glyph_id, None);
        assert_eq!(rows[1].glyph_id.as_deref(), Some("Moon"));
        let expected: Vec<_> = (0..subject_count)
            .flat_map(|_| ["#Sun", "#Moon", "#Mercury"].map(String::from))
            .collect();
        for svg in [
            drawer.render().unwrap().svg,
            drawer.render_wheel().unwrap().svg,
        ] {
            assert_eq!(glyphs(&svg), expected);
            assert!(svg.contains("stroke: #123456"));
            assert!(svg.contains("stroke: #abcdef"));
        }
    }
}

#[test]
fn wheel_projection_hits_cardinal_points() {
    assert!((wheel_x(0.0, 240.0, 0.0) - 480.0).abs() < 1e-9);
    assert!((wheel_y(0.0, 240.0, 0.0) - 240.0).abs() < 1e-9);
    // One sector (30°) counter-clockwise from angle zero.
    assert!(
        (wheel_x(1.0, 100.0, 0.0) - 100.0 * (1.0 + (std::f64::consts::PI / 6.0).cos())).abs()
            < 1e-9
    );
}

#[test]
fn zodiac_slices_cover_all_signs() {
    let svg = draw_zodiac_circle_slices(MAIN_RADIUS, 0.0, 300.0);
    for id in ZODIAC_SIGN_IDS {
        assert!(svg.contains(&format!("kr:sign=\"{id}\"")), "missing {id}");
    }
    assert_eq!(svg.matches("kr:node=\"ZodiacSign\"").count(), 12);
}

#[test]
fn single_wheel_planets_use_alternating_lanes_around_centre() {
    // Seventh 300°: sorted emission is Moon (100°) then Sun (280°), so
    // the Moon takes the even-position 94 lane and the Sun the odd 74
    // lane, both centred on the wheel (240, 240) with truncated
    // whole-degree offsets (`-300 + 100 = -200`, `-300 + 280 = -20`).
    let (sun, moon) = two_point_layer();
    let points = vec![&sun, &moon];
    let settings: Vec<DualPointSetting> = points
        .iter()
        .map(|p| DualPointSetting::new(&p.name, "#000000"))
        .collect();
    let svg = draw_classic_planets(
        &points,
        &settings,
        ClassicPlanetLayout {
            radius: MAIN_RADIUS,
            third: SINGLE_WHEEL_THIRD_CIRCLE,
            seventh: 300.0,
            kind: ChartType::Natal,
            first_circle: Some(crate::rendering::charts::SINGLE_WHEEL_FIRST_CIRCLE),
            external: false,
            show: false,
            motion: false,
        },
    )
    .unwrap();
    assert_eq!(svg.matches("kr:node=\"ChartPoint\"").count(), 2);
    let moon_pos = svg.find("kr:slug=\"Moon\"").expect("moon marker");
    let sun_pos = svg.find("kr:slug=\"Sun\"").expect("sun marker");
    assert!(moon_pos < sun_pos, "sorted paint order");
    let uses = glyph_uses(&svg);
    assert_eq!(uses.len(), 2);
    let lane = |lon: f64, seventh: f64, adj: f64| -> f64 { -seventh.trunc() + (lon + adj).trunc() };
    let expect = |abs: f64, ring: f64| -> (f64, f64) {
        let shown = lane(abs, 300.0, 0.0);
        (
            wheel_x(0.0, MAIN_RADIUS - ring, shown) + ring,
            wheel_y(0.0, MAIN_RADIUS - ring, shown) + ring,
        )
    };
    let (moon_x, moon_y) = expect(100.0, SINGLE_WHEEL_PLANET_RADIUS_B);
    let (sun_x, sun_y) = expect(280.0, SINGLE_WHEEL_PLANET_RADIUS_A);
    assert!((uses[0].0 - moon_x).abs() < 1e-6, "{uses:?}");
    assert!((uses[0].1 - moon_y).abs() < 1e-6, "{uses:?}");
    assert!((uses[1].0 - sun_x).abs() < 1e-6, "{uses:?}");
    assert!((uses[1].1 - sun_y).abs() < 1e-6, "{uses:?}");
    // Lanes differ: the pair spreads across two rings by construction.
    let moon_r = (uses[0].0 - MAIN_RADIUS).hypot(uses[0].1 - MAIN_RADIUS);
    let sun_r = (uses[1].0 - MAIN_RADIUS).hypot(uses[1].1 - MAIN_RADIUS);
    assert!((moon_r - sun_r).abs() > 1.0, "{moon_r} vs {sun_r}");
}

#[test]
fn single_wheel_external_view_draws_connectors_without_indicators() {
    // External view: every point shares the outer ring and gains its
    // two-segment connector; the degree-indicator pass is skipped even
    // when requested, like the source.
    let (sun, moon) = two_point_layer();
    let points = vec![&sun, &moon];
    let settings: Vec<DualPointSetting> = points
        .iter()
        .map(|p| DualPointSetting::new(&p.name, "#000000"))
        .collect();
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
            show: true,
            motion: false,
        },
    )
    .unwrap();
    assert_eq!(svg.matches("kr:node=\"ConnectingLine\"").count(), 2);
    assert_eq!(svg.matches("kr:node=\"ChartPoint\"").count(), 2);
    assert_eq!(svg.matches("kr:node=\"Indicator\"").count(), 0);
    let uses = glyph_uses(&svg);
    assert_eq!(uses.len(), 2);
    // Shared outer ring: both glyphs sit at the same radius from centre.
    let radii: Vec<f64> = uses
        .iter()
        .map(|&(x, y)| (x - MAIN_RADIUS).hypot(y - MAIN_RADIUS))
        .collect();
    assert!((radii[0] - radii[1]).abs() < 1e-6, "{radii:?}");
}

#[test]
fn single_wheel_internal_view_draws_indicators_without_connectors() {
    let (sun, moon) = two_point_layer();
    let points = vec![&sun, &moon];
    let settings: Vec<DualPointSetting> = points
        .iter()
        .map(|p| DualPointSetting::new(&p.name, "#000000"))
        .collect();
    let svg = draw_classic_planets(
        &points,
        &settings,
        ClassicPlanetLayout {
            radius: MAIN_RADIUS,
            third: SINGLE_WHEEL_THIRD_CIRCLE,
            seventh: 300.0,
            kind: ChartType::Natal,
            first_circle: Some(crate::rendering::charts::SINGLE_WHEEL_FIRST_CIRCLE),
            external: false,
            show: true,
            motion: false,
        },
    )
    .unwrap();
    assert_eq!(svg.matches("kr:node=\"Indicator\"").count(), 2);
    assert_eq!(svg.matches("kr:node=\"ConnectingLine\"").count(), 0);
}

#[test]
fn single_wheel_glyphs_carry_full_point_metadata() {
    // The single-wheel arm shares `_generate_point_svg` with the dual
    // path: house/sign/positions/slug metadata plus rendered-centre
    // attributes, no per-point fill, no wrapper group (the template
    // owns `Planets_Wheel`).
    let (sun, _) = two_point_layer();
    let points = vec![&sun];
    let settings = vec![DualPointSetting::new("Sun", "#ff0000")];
    let svg = draw_classic_planets(
        &points,
        &settings,
        ClassicPlanetLayout {
            radius: MAIN_RADIUS,
            third: SINGLE_WHEEL_THIRD_CIRCLE,
            seventh: 300.0,
            kind: ChartType::Natal,
            first_circle: Some(crate::rendering::charts::SINGLE_WHEEL_FIRST_CIRCLE),
            external: false,
            show: false,
            motion: false,
        },
    )
    .unwrap();
    assert!(!svg.contains("<g id=\"planets\">"), "{svg}");
    assert!(svg.contains("kr:node=\"ChartPoint\""), "{svg}");
    // Sun at 280°: Capricorn, house unset renders like the source
    // subscript (`point["house"]` on a `None` field).
    assert!(svg.contains("kr:house=\"None\""), "{svg}");
    assert!(svg.contains("kr:sign=\"Cap\""), "{svg}");
    assert!(svg.contains("kr:signposition=\"10.0\""), "{svg}");
    assert!(svg.contains("kr:slug=\"Sun\""), "{svg}");
    assert!(!svg.contains("kr:horoscope"), "{svg}");
    assert!(svg.contains("kr:cx=\""), "{svg}");
    assert!(svg.contains("kr:cy=\""), "{svg}");
    // Internal single wheels render at full scale; glyphs carry no
    // per-point fill (ink comes from the theme, like the source).
    assert!(svg.contains("scale(1.0)"), "{svg}");
    assert!(!svg.contains("style=\"fill:"), "{svg}");
    // The settings-row `glyph_id` override wins over name resolution
    // (dynamic catalog stars share the generic `FixedStar` symbol).
    let star_settings = vec![DualPointSetting {
        name: "Sun".to_owned(),
        color: "#ff0000".to_owned(),
        glyph_id: Some("FixedStar".to_owned()),
    }];
    let star_svg = draw_classic_planets(
        &points,
        &star_settings,
        ClassicPlanetLayout {
            radius: MAIN_RADIUS,
            third: SINGLE_WHEEL_THIRD_CIRCLE,
            seventh: 300.0,
            kind: ChartType::Natal,
            first_circle: Some(crate::rendering::charts::SINGLE_WHEEL_FIRST_CIRCLE),
            external: false,
            show: false,
            motion: false,
        },
    )
    .unwrap();
    assert!(star_svg.contains("xlink:href=\"#FixedStar\""), "{star_svg}");
}

#[test]
fn classic_natal_renders_without_placeholders() {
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
    assert_eq!(rendered.style, ChartStyle::Classic);
    assert!(rendered.svg.contains("kr:node='ZodiacSign'"));
    assert!(rendered.svg.contains("kr:node='ChartPoint'"));
    assert!(rendered.svg.contains("kr:node='Aspect'"));
    assert!(rendered.svg.contains("kr:node='Cusp'"));
    assert!(rendered.svg.contains("kr:node='HouseNumber'"));
    // Twelve houses, five planet markers plus indicators.
    assert_eq!(rendered.svg.matches("kr:node='Cusp'").count(), 12);
    assert!(rendered.svg.matches("kr:node='ChartPoint'").count() >= 5);
    // User text is escaped; no template token survives.
    assert!(rendered.svg.contains("Test &lt;Name&gt; &amp; Co"));
    assert!(!rendered.svg.contains("$makeZodiac"));
    assert!(!rendered.svg.contains("$makePlanets"));
    assert!(!rendered.svg.contains("$top_left_0"));
}

#[test]
fn aspect_movement_option_dashes_dual_wheels() {
    // Dual wheels share the same option on both styles: the classic
    // dual ring and the modern dual core dash the separating verdict.
    let mut data = synthetic_dual_data(ChartType::Transit);
    let aspects = match &mut data {
        ChartData::Dual(dual) => &mut dual.aspects,
        ChartData::Single(_) | ChartData::CanonicalSingle(_) | ChartData::CanonicalDual(_) => {
            unreachable!()
        }
    };
    aspects[0].aspect_movement = AspectMovement::Separating;
    for (style, dash) in [
        (ChartStyle::Classic, "stroke-dasharray: 5 3.2;"),
        (ChartStyle::Modern, "stroke-dasharray='1.5 1'"),
    ] {
        let plain = ChartDrawer::with_options(
            &data,
            ChartDrawerOptions {
                style,
                ..Default::default()
            },
        )
        .unwrap();
        assert!(!plain.render().unwrap().svg.contains(dash));
        let dashed = ChartDrawer::with_options(
            &data,
            ChartDrawerOptions {
                style,
                show_aspect_movement: true,
                ..Default::default()
            },
        )
        .unwrap();
        assert!(dashed.render().unwrap().svg.contains(dash));
    }
}

#[test]
fn full_chart_carries_single_wheel_aspect_grid() {
    // The synthetic conjunction (Sun–Mercury, ids 0/2) renders one
    // orb0 cell in the triangular grid at the (510, 468) origin; the
    // dual list stays empty on single-wheel charts.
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
    assert!(rendered.svg.contains("kr:node='AspectsGridRect'"));
    assert!(rendered.svg.contains("xlink:href='#orb0'"));
    // Five active planets: 5 diagonal + 10 pair cells = 15 boxes.
    assert_eq!(
        rendered.svg.matches("kr:node='AspectsGridRect'").count(),
        15
    );
}

#[test]
fn classic_gauquelin_wheel_export_preserves_every_click_sector() {
    for theme in ChartThemeName::ALL {
        for external_view in [false, true] {
            for explicit_cusps in [false, true] {
                let mut data = synthetic_natal_data();
                let ChartData::Single(single) = &mut data else {
                    unreachable!()
                };
                single.subject.sun.as_mut().unwrap().gauquelin_sector = Some(1.25);
                // Nonuniform descending cusps also cross the 0° seam.
                single.subject.gauquelin_sector_cusps = explicit_cusps.then(|| {
                    (0..36)
                        .map(|i| (353.7 - i as f64 * 10.0 - (i % 3) as f64).rem_euclid(360.0))
                        .collect()
                });
                let drawer = ChartDrawer::with_options(
                    &data,
                    ChartDrawerOptions {
                        style: ChartStyle::Classic,
                        theme: Some(theme),
                        external_view,
                        ..ChartDrawerOptions::default()
                    },
                )
                .unwrap();
                let (c1, _, c3) = drawer.classic_radii();
                let subject = drawer.single_subject();
                let expected = draw_gauquelin_sector_hit_areas(
                    MAIN_RADIUS,
                    c1,
                    c3,
                    subject.seventh_house().abs_pos,
                    subject.gauquelin_sector_cusps(),
                )
                .unwrap()
                .replace('"', "'");
                for svg in [
                    drawer.render().unwrap().svg,
                    drawer.render_wheel().unwrap().svg,
                ] {
                    assert_eq!(svg.matches("kr:node='GauquelinSector'").count(), 36);
                    assert_eq!(svg.matches("kr:node='HouseSector'").count(), 0);
                    assert!(
                        svg.contains(&expected),
                        "same exact cusp geometry in both exports"
                    );
                    for sector in 1..=36 {
                        assert_eq!(svg.matches(&format!("kr:sector='{sector}'")).count(), 1);
                    }
                }
            }
        }
    }
    // Cusps alone do not activate the layer; a drawn point must carry a sector.
    let mut data = synthetic_natal_data();
    if let ChartData::Single(single) = &mut data {
        single.subject.gauquelin_sector_cusps =
            Some((0..36).map(|i| 350.0 - i as f64 * 10.0).collect());
    }
    let drawer = ChartDrawer::with_options(
        &data,
        ChartDrawerOptions {
            style: ChartStyle::Classic,
            ..ChartDrawerOptions::default()
        },
    )
    .unwrap();
    let svg = drawer.render_wheel().unwrap().svg;
    assert_eq!(svg.matches("kr:node='GauquelinSector'").count(), 0);
    assert_eq!(svg.matches("kr:node='HouseSector'").count(), 12);
}

#[test]
fn classic_only_warnings_drain_once_per_drawer() {
    let data = synthetic_natal_data();
    let options = ChartDrawerOptions {
        external_view: true,
        show_aspect_icons: false,
        ..ChartDrawerOptions::default()
    };
    let drawer = ChartDrawer::with_options(&data, options).unwrap();
    let pending = drawer.pending_classic_only_warnings(ChartStyle::Modern);
    assert_eq!(
        pending.iter().map(|(name, _)| *name).collect::<Vec<_>>(),
        vec!["external_view", "show_aspect_icons"]
    );
    assert_eq!(
        pending[0].1,
        "external_view is a classic-style option and the modern style ignores it; \
             pass style=\"classic\" to keep the external layout."
    );
    drawer.warn_classic_only_options(ChartStyle::Modern);
    assert!(
        drawer
            .pending_classic_only_warnings(ChartStyle::Modern)
            .is_empty()
    );
    // Any other style reports nothing, even with the options set.
    let fresh = ChartDrawer::with_options(
        &data,
        ChartDrawerOptions {
            external_view: true,
            show_degree_indicators: false,
            show_aspect_icons: false,
            ..ChartDrawerOptions::default()
        },
    )
    .unwrap();
    assert!(
        fresh
            .pending_classic_only_warnings(ChartStyle::Classic)
            .is_empty()
    );
}

#[test]
fn dual_transit_renders_full_classic_chart() {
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
    assert_eq!(rendered.template, ChartTemplateName::Chart);
    assert_eq!(rendered.style, ChartStyle::Classic);
    // Transit stack: ring band, red degree steps, both house-number
    // rings, both planet rings, the default aspect list, no leftovers.
    assert!(rendered.svg.contains("<circle cx='240' cy='240' r='222'"));
    assert!(rendered.svg.contains("<g id='transitRingDegreeSteps'>"));
    assert!(
        rendered
            .svg
            .contains("kr:node='HouseNumber' kr:house='1' kr:horoscope='0'")
    );
    assert!(
        rendered
            .svg
            .contains("kr:node='HouseNumber' kr:house='1' kr:horoscope='1'")
    );
    assert!(rendered.svg.contains("kr:horoscope='0'"));
    assert!(rendered.svg.contains("class='transit-planet-name'"));
    // Auto-sized canvas: the comparison grid (1224 + 20 padding)
    // outgrows the secondary grid (990), framed by the dynamic viewBox;
    // the wheel parks at its default origin with the drifted grid/title
    // translates.
    assert!(rendered.svg.contains("viewBox='0 -15 1244 580'"));
    assert!(rendered.svg.contains("translate(100,50)"));
    // Default panel shape is the list (source default), with the raw
    // subject name escaped by the emitter.
    assert!(
        rendered
            .svg
            .contains("Test &lt;Name&gt; &amp; Co - Transit aspects:")
    );
    assert!(!rendered.svg.contains("$makeDoubleChartAspectList"));
    assert!(!rendered.svg.contains("$transitRing"));
    assert!(!rendered.svg.contains("$degreeRing"));
    assert!(!rendered.svg.contains("$makeHouses"));
    assert!(!rendered.svg.contains("$makePlanets"));
    // Side tables: main/secondary planet grids with the Transit titles
    // at their default origins, the chained main houses grid (short
    // names keep the 750 default here), no secondary houses on
    // Transit, and no lunar disc (synthetic subjects carry no phase).
    assert!(
        rendered
            .svg
            .contains("Test &lt;Name&gt; &amp; Co (Inner Wheel)</text>")
    );
    assert!(rendered.svg.contains(">Transit (Outer Wheel)</text>"));
    assert!(rendered.svg.contains("<g transform='translate(645,0)'>"));
    assert!(rendered.svg.contains("<g transform='translate(910,0)'>"));
    assert!(rendered.svg.contains("<g transform='translate(750,30)'>"));
    assert!(!rendered.svg.contains("$makeMainPlanetGrid"));
    assert!(!rendered.svg.contains("$makeSecondaryPlanetGrid"));
    assert!(!rendered.svg.contains("$makeMainHousesGrid"));
    assert!(!rendered.svg.contains("$makeSecondaryHousesGrid"));
    assert!(!rendered.svg.contains("$makeLunarPhase"));
    assert!(!rendered.svg.contains("moonPhaseCutOffCircle"));
    // House comparison: the single outer-wheel table at x=980 with
    // the Transit labels (source defaults: house on, cusp off).
    assert!(rendered.svg.contains("House Position Comparison</text>"));
    assert!(rendered.svg.contains(">Transit Point</text>"));
    assert!(rendered.svg.contains("<g transform='translate(980,0)'>"));
    assert!(!rendered.svg.contains("$makeHouseComparisonGrid"));
    // Info rows: Transit `setup_info_sections` arms (escaped). The
    // top block carries moments/places/coordinates (no subject names)
    // and the bottom block the zodiac/houses/perspective/sect rows;
    // both synthetic wheels are diurnal with no lunar phase.
    assert!(
        rendered
            .svg
            .contains("Natal: 2000-01-01 12:00 [+01:00]</text>")
    );
    assert!(
        rendered
            .svg
            .contains(">Transit: 2000-01-01 12:00 [+01:00]</text>")
    );
    assert!(rendered.svg.contains("Zodiac: Tropical</text>"));
    assert!(rendered.svg.contains("Domification: Placidus</text>"));
    assert!(
        rendered
            .svg
            .contains("Perspective: Apparent Geocentric</text>")
    );
    assert!(
        rendered
            .svg
            .contains("Natal Diurnal · Transit Diurnal</text>")
    );
    // The partner name labels no Transit info row (places and wheel
    // labels do); it survives only where the source prints it.
    assert!(!rendered.svg.contains("Second &lt;Name&gt;"));
    // Inner glyphs render at ×0.8, outer glyphs at ×0.5.
    assert!(rendered.svg.contains("scale(0.8)"));
    assert!(rendered.svg.contains("scale(0.5)"));
}

#[test]
fn dual_output_variants_cover_wheel_and_grid_docs() {
    // Dual charts render every output variant. The classic
    // wheel-only document reuses the full-chart ring fragments inside
    // the tight wheel viewBox; the modern dispatch reaches the
    // standalone dual-ring layout; the grid-only document carries the
    // rectangular union grid at the (50, 250) origin.
    let data = synthetic_dual_data(ChartType::Synastry);
    let drawer = ChartDrawer::with_options(
        &data,
        ChartDrawerOptions {
            style: ChartStyle::Classic,
            ..ChartDrawerOptions::default()
        },
    )
    .unwrap();
    let wheel = drawer.render_wheel().unwrap();
    assert_eq!(wheel.template, ChartTemplateName::WheelOnly);
    assert_eq!(wheel.style, ChartStyle::Classic);
    assert!(wheel.svg.contains("viewBox='75 25 530 530'"));
    assert!(wheel.svg.contains("kr:node='ChartPoint'"));
    assert!(wheel.svg.contains("kr:horoscope='1'"));
    assert!(!wheel.svg.contains("$makeZodiac"));
    assert!(!wheel.svg.contains("$viewbox"));

    let modern = drawer
        .render_wheel_with_options(&SvgRenderOptions {
            style: Some(ChartStyle::Modern),
            ..SvgRenderOptions::default()
        })
        .unwrap();
    assert_eq!(modern.template, ChartTemplateName::ModernWheel);
    assert!(modern.svg.contains("kr:node='ModernDualHoroscope'"));

    let grid = drawer.render_aspect_grid().unwrap();
    assert_eq!(grid.template, ChartTemplateName::AspectGridOnly);
    assert!(grid.svg.contains("<rect x='50' y='236'"));
    assert!(!grid.svg.contains("$makeAspectGrid"));
    assert!(!grid.svg.contains("$viewbox"));
}

#[test]
fn single_wheel_only_uses_tight_viewbox() {
    // The classic wheel-only document frames the wheel group
    // (`translate(100,50)`, diameter 480) with the 25 px margin —
    // not the full-chart canvas framing.
    let data = synthetic_natal_data();
    let drawer = ChartDrawer::with_options(
        &data,
        ChartDrawerOptions {
            style: ChartStyle::Classic,
            ..ChartDrawerOptions::default()
        },
    )
    .unwrap();
    let wheel = drawer.render_wheel().unwrap();
    assert_eq!(wheel.template, ChartTemplateName::WheelOnly);
    assert_eq!(wheel.style, ChartStyle::Classic);
    assert!(wheel.svg.contains("viewBox='75 25 530 530'"));
    assert!(wheel.svg.contains("kr:node='ChartPoint'"));
    assert!(!wheel.svg.contains("$makeZodiac"));
    assert!(!wheel.svg.contains("$viewbox"));
}

#[test]
fn dual_classic_planets_requires_secondary_points() {
    let single = synthetic_natal_data();
    let (subject, _) = match &single {
        ChartData::Single(data) => (&data.subject, &data.aspects),
        ChartData::Dual(_) | ChartData::CanonicalSingle(_) | ChartData::CanonicalDual(_) => {
            unreachable!()
        }
    };
    let points: Vec<&ChartPoint> = available_points(subject);
    let settings: Vec<DualPointSetting> = points
        .iter()
        .map(|p| DualPointSetting::new(&p.name, "#000000"))
        .collect();
    let err = draw_dual_classic_planets(
        &points,
        &settings,
        None,
        ClassicPlanetLayout {
            radius: MAIN_RADIUS,
            third: crate::rendering::charts::SINGLE_WHEEL_THIRD_CIRCLE,
            seventh: subject.seventh_house.abs_pos,
            kind: ChartType::Transit,
            first_circle: None,
            external: false,
            show: true,
            motion: false,
        },
    )
    .unwrap_err();
    assert!(matches!(err, KerykeionError::InvalidConfiguration(_)));
}

#[test]
fn checked_classic_line_errors_propagate_to_borrowed_wheel_and_payload() {
    use crate::rendering::aspect_grids::AspectListError;
    for (position, error) in [
        (
            f64::NAN,
            AspectListError::Value("cannot convert float NaN to integer"),
        ),
        (
            f64::INFINITY,
            AspectListError::Overflow("cannot convert float infinity to integer"),
        ),
    ] {
        let mut data = synthetic_natal_data();
        let ChartData::Single(single) = &mut data else {
            unreachable!()
        };
        single.aspects[0].p1_abs_pos = position;
        let aspect = &single.aspects[0];
        assert_eq!(
            draw_aspect_line(
                aspect,
                "INK",
                ClassicAspectLineLayout {
                    radius: 240.0,
                    aspect_ring: 80.0,
                    seventh_house_degree_ut: 0.0,
                    show_aspect_icons: false,
                    show_aspect_movement: false,
                },
                &mut Vec::new()
            ),
            Err(error.clone())
        );
        let drawer = ChartDrawer::with_options(
            &data,
            ChartDrawerOptions {
                style: ChartStyle::Classic,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(drawer.render_wheel().unwrap_err(), error);
        assert_eq!(drawer.render().unwrap_err(), error);
        assert_eq!(
            drawer
                .template_payload_plain(ChartStyle::Classic)
                .unwrap_err(),
            error
        );
    }
}

#[test]
fn classic_line_integer_offsets_cancel_before_float_coordinate_conversion() {
    let data = synthetic_natal_data();
    let ChartData::Single(single) = data else {
        unreachable!()
    };
    let mut aspect = single.aspects[0].clone();
    aspect.p1_abs_pos = 1e25;
    let svg = draw_aspect_line(
        &aspect,
        "INK",
        ClassicAspectLineLayout {
            radius: 240.0,
            aspect_ring: 80.0,
            seventh_house_degree_ut: 1e25,
            show_aspect_icons: false,
            show_aspect_movement: false,
        },
        &mut Vec::new(),
    )
    .unwrap();
    let tag = svg.split("<line ").nth(1).unwrap();
    assert!(
        tag.starts_with("class=\"aspect\" x1=\"320.0\" y1=\"240.0\""),
        "{svg}"
    );
}
