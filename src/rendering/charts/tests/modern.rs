//! Check the modern chart wheel and its labels, glyphs and indicators.

use super::*;

#[test]
fn modern_ruler_matches_pinned_python() {
    assert_eq!(
        draw_modern_ruler_ring().unwrap(),
        svg_renderer_reference()["ruler"].as_str().unwrap()
    );
}

#[test]
fn modern_house_ring_matches_pinned_python() {
    for case in svg_renderer_reference()["modern"].as_array().unwrap() {
        let cusps: Vec<f64> = serde_json::from_value(case["cusps"].clone()).unwrap();
        let actual = draw_modern_house_number_ring(
            &cusps,
            &(1..=12).collect::<Vec<u8>>(),
            case["seventh"].as_f64().unwrap(),
            case["inner"].as_f64().unwrap(),
            case["outer"].as_f64().unwrap(),
            case["text_y"].as_f64().unwrap(),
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
fn modern_wheel_puts_ascendant_at_nine_oclock() {
    // Wheel-local Ascendant is at the top (chart angle 90°); the outer
    // rotate(−90°) group then carries it to 9 o'clock, like the source.
    // The Descendant sits opposite, wheel-local bottom.
    assert_eq!(zodiac_wheel_angle(120.0, 300.0).unwrap(), 0.0);
    assert_eq!(zodiac_wheel_angle(300.0, 300.0).unwrap(), 180.0);
}

#[test]
fn modern_natal_renders_distinct_root() {
    let data = synthetic_natal_data();
    let drawer = ChartDrawer::new(&data).unwrap();
    let rendered = drawer.render().unwrap();
    assert_eq!(rendered.style, ChartStyle::Modern);
    assert!(rendered.svg.contains("kr:node='ModernHoroscope'"));
    assert!(rendered.svg.contains("kr:node='CuspRing'"));
    assert!(rendered.svg.contains("kr:node='PlanetRing'"));
    assert!(rendered.svg.contains("kr:node='AspectCore'"));
    // Classic wheel groups are blanked on the modern path; the twelve
    // `ZodiacSign` groups are the pin's zodiac-background wedges.
    assert_eq!(rendered.svg.matches("kr:node='ZodiacSign'").count(), 12);
    assert!(!rendered.svg.contains("$makeZodiac"));
    // Medium size stays unstamped; non-default stamps itself.
    assert!(!rendered.svg.contains("kr:glyphsize"));
}

#[test]
fn wheel_only_and_modern_wheel_templates_render() {
    let data = synthetic_natal_data();
    let classic = ChartDrawer::with_options(
        &data,
        ChartDrawerOptions {
            style: ChartStyle::Classic,
            ..Default::default()
        },
    )
    .unwrap();
    let wheel = classic.render_wheel().unwrap();
    assert_eq!(wheel.template, ChartTemplateName::WheelOnly);
    assert!(wheel.svg.contains("kr:node='ChartPoint'"));
    assert!(!wheel.svg.contains("$makeZodiac"));

    let modern = ChartDrawer::new(&data).unwrap();
    let standalone = modern.render_modern_wheel().unwrap();
    assert_eq!(standalone.template, ChartTemplateName::ModernWheel);
    assert!(standalone.svg.contains("kr:node='ModernHoroscope'"));
    assert!(!standalone.svg.contains("$makeModernHoroscope"));
}

#[test]
fn dual_progression_accepted_in_classic_and_modern() {
    let data = synthetic_dual_data(ChartType::Progression);
    assert!(
        ChartDrawer::with_options(
            &data,
            ChartDrawerOptions {
                style: ChartStyle::Classic,
                ..ChartDrawerOptions::default()
            },
        )
        .is_ok()
    );
    // Modern dual wheels draw through `draw_modern_dual_horoscope`.
    let drawer = ChartDrawer::with_options(
        &data,
        ChartDrawerOptions {
            style: ChartStyle::Modern,
            ..ChartDrawerOptions::default()
        },
    )
    .unwrap();
    let rendered = drawer.render().unwrap();
    assert!(
        rendered
            .svg
            .contains("<g kr:node='ModernDualHoroscope' kr:charttype='Progression'")
    );
}

#[test]
fn dual_return_accepts_classic_and_modern() {
    let data = synthetic_dual_data(ChartType::DualReturnChart);
    assert!(
        ChartDrawer::with_options(
            &data,
            ChartDrawerOptions {
                style: ChartStyle::Classic,
                ..ChartDrawerOptions::default()
            },
        )
        .is_ok()
    );
    // Modern dual wheels draw through `draw_modern_dual_horoscope`
    // (default options carry the modern style).
    let drawer = ChartDrawer::new(&data).unwrap();
    let rendered = drawer.render().unwrap();
    assert!(
        rendered
            .svg
            .contains("<g kr:node='ModernDualHoroscope' kr:charttype='DualReturnChart'")
    );
}

#[test]
fn dual_modern_accepted_for_all_dual_types() {
    for chart_type in [
        ChartType::Transit,
        ChartType::Synastry,
        ChartType::Progression,
        ChartType::DualReturnChart,
    ] {
        let data = synthetic_dual_data(chart_type);
        // Default options carry the modern style (the source default);
        // modern dual wheels now draw through
        // `draw_modern_dual_horoscope`.
        let drawer = ChartDrawer::new(&data).unwrap();
        let rendered = drawer.render().unwrap();
        assert_eq!(rendered.style, ChartStyle::Modern);
        assert!(
            rendered.svg.contains("kr:node='ModernDualHoroscope'"),
            "missing dual root for {chart_type:?}"
        );
    }
}

#[test]
fn modern_dual_constants_nest_without_gaps() {
    // The dual layout tiles the disc with shared boundaries: core →
    // house ring → inner planet ring → outer planet ring → ruler.
    assert_eq!(MODERN_SYN_R_ASPECT, 12.5);
    assert_eq!(MODERN_SYN_R_HOUSE_INNER, MODERN_SYN_R_ASPECT);
    assert_eq!(MODERN_SYN_R_HOUSE_OUTER, 15.5);
    assert_eq!(MODERN_SYN_R_INNER_PLANET_INNER, MODERN_SYN_R_HOUSE_OUTER);
    assert_eq!(MODERN_SYN_R_INNER_PLANET_OUTER, 29.5);
    assert_eq!(
        MODERN_SYN_R_OUTER_PLANET_INNER,
        MODERN_SYN_R_INNER_PLANET_OUTER
    );
    assert_eq!(MODERN_SYN_R_OUTER_PLANET_OUTER, MODERN_R_RULER_INNER);
    assert_eq!(MODERN_SYN_HOUSE_TEXT_Y, 36.0);
}

#[test]
fn modern_dual_root_rings_and_labels() {
    let (first, second, houses, aspects) = synthetic_modern_dual_parts(ChartType::Synastry);
    let first_refs: Vec<&ChartPoint> = first.iter().collect();
    let second_refs: Vec<&ChartPoint> = second.iter().collect();
    let house_refs: Vec<&ChartPoint> = houses.iter().collect();
    let colors: HashMap<String, String> = HashMap::new();
    let aspect_name_inks: HashMap<String, String> = HashMap::new();
    for chart_type in [
        ChartType::Transit,
        ChartType::Synastry,
        ChartType::Progression,
        ChartType::DualReturnChart,
    ] {
        let svg = draw_modern_dual_horoscope(
            &first_refs,
            &second_refs,
            &house_refs,
            &aspects,
            crate::rendering::charts::ModernWheelLayout {
                seventh: 300.0,
                ring: true,
                motion: false,
                movement: false,
                glyph_size: GlyphSize::Medium,
            },
            crate::rendering::charts::ModernWheelPalette {
                points: &colors,
                aspects: &aspect_name_inks,
                fallback: "#000",
            },
            chart_type,
        )
        .unwrap();
        // Root carries the dual node, the source chart-type literal,
        // the -90° Ascendant rotation and the text family.
        assert!(
            svg.contains(&format!(
                "<g kr:node=\"ModernDualHoroscope\" kr:charttype=\"{}\"",
                chart_type.as_str()
            )),
            "missing dual root for {chart_type:?}"
        );
        assert!(svg.contains("transform=\"rotate(-90 50.0 50.0)\""));
        // Medium stays unstamped (its absence is the default).
        assert!(!svg.contains("kr:glyphsize"));
        // Shared rings first, then the outer (second-subject) ring,
        // then the inner (first-subject) ring, then numbers and core.
        let cusp = svg.find("<g kr:node=\"CuspRing\">").unwrap();
        let ruler = svg.find("<g kr:node=\"RulerRing\">").unwrap();
        let outer = svg
            .find("<g kr:node=\"PlanetRing\" kr:horoscope=\"1\">")
            .unwrap();
        let inner = svg
            .find("<g kr:node=\"PlanetRing\" kr:horoscope=\"0\">")
            .unwrap();
        let house = svg.find("<g kr:node=\"HouseRing\">").unwrap();
        let core = svg.find("<g kr:node=\"AspectCore\">").unwrap();
        assert!(cusp < ruler && ruler < outer && outer < inner && inner < house && house < core);
        // All twelve house numbers and the zodiac background ship.
        for n in 1..=12u8 {
            assert!(svg.contains(&format!("kr:house=\"{n}\"")));
        }
        assert!(svg.contains("<g kr:node=\"ZodiacBackgrounds\">"));
    }
    // Non-default sizes stamp the root; dropping the background ring
    // drops the wedges but keeps both planet rings.
    let stamped = draw_modern_dual_horoscope(
        &first_refs,
        &second_refs,
        &house_refs,
        &aspects,
        crate::rendering::charts::ModernWheelLayout {
            seventh: 300.0,
            ring: false,
            motion: false,
            movement: false,
            glyph_size: GlyphSize::Small,
        },
        crate::rendering::charts::ModernWheelPalette {
            points: &colors,
            aspects: &aspect_name_inks,
            fallback: "#000",
        },
        ChartType::Transit,
    )
    .unwrap();
    assert!(stamped.contains("kr:glyphsize=\"small\""));
    assert!(!stamped.contains("ZodiacBackgrounds"));
    assert!(stamped.contains("kr:horoscope=\"1\""));
    assert!(stamped.contains("kr:horoscope=\"0\""));
}

#[test]
fn modern_dual_rings_hold_their_bands() {
    let (first, second, houses, aspects) = synthetic_modern_dual_parts(ChartType::Transit);
    let first_refs: Vec<&ChartPoint> = first.iter().collect();
    let second_refs: Vec<&ChartPoint> = second.iter().collect();
    let house_refs: Vec<&ChartPoint> = houses.iter().collect();
    let colors: HashMap<String, String> = HashMap::new();
    // Production default inks so the synthetic cross-chart aspects draw:
    // the endpoint geometry below needs at least one rendered chord.
    let aspect_name_inks: HashMap<String, String> = default_chart_aspects_settings()
        .into_iter()
        .map(|setting| (setting.name, setting.color))
        .collect();
    let svg = draw_modern_dual_horoscope(
        &first_refs,
        &second_refs,
        &house_refs,
        &aspects,
        crate::rendering::charts::ModernWheelLayout {
            seventh: 300.0,
            ring: true,
            motion: false,
            movement: false,
            glyph_size: GlyphSize::Medium,
        },
        crate::rendering::charts::ModernWheelPalette {
            points: &colors,
            aspects: &aspect_name_inks,
            fallback: "#000",
        },
        ChartType::Transit,
    )
    .unwrap();
    let outer_open = "<g kr:node=\"PlanetRing\" kr:horoscope=\"1\">";
    let inner_open = "<g kr:node=\"PlanetRing\" kr:horoscope=\"0\">";
    let house_open = "<g kr:node=\"HouseRing\">";
    let core_open = "<g kr:node=\"AspectCore\">";
    let outer_at = svg.find(outer_open).unwrap();
    let inner_at = svg.find(inner_open).unwrap();
    let house_at = svg.find(house_open).unwrap();
    let core_at = svg.find(core_open).unwrap();
    // Each subject's five active points lands in its own band: the
    // glyph-centre radius always stays strictly inside the ring
    // (through the zodiac-background wrapper, which preserves it).
    let outer_radii = chart_point_radii(&svg[outer_at..inner_at]);
    let inner_radii = chart_point_radii(&svg[inner_at..house_at]);
    assert_eq!(outer_radii.len(), 5);
    assert_eq!(inner_radii.len(), 5);
    for radius in outer_radii {
        assert!(
            radius > MODERN_SYN_R_OUTER_PLANET_INNER && radius < MODERN_SYN_R_OUTER_PLANET_OUTER,
            "outer glyph outside its band: {radius}"
        );
    }
    for radius in inner_radii {
        assert!(
            radius > MODERN_SYN_R_INNER_PLANET_INNER && radius < MODERN_SYN_R_INNER_PLANET_OUTER,
            "inner glyph outside its band: {radius}"
        );
    }
    // House numbers sit mid-ring (`CENTER − 36 = 14`); aspect endpoints
    // sit on the written-frame core circle (`12.5 / 0.37`): the chords
    // compute on the wheel circle and map into the centred
    // `0.37` local frame, like the source.
    let mut rest = &svg[house_at..core_at];
    let mut house_radii = Vec::new();
    while let Some(found) =
        rest.find("<text text-anchor=\"middle\" dominant-baseline=\"middle\" x=\"")
    {
        let coords =
            &rest[found + "<text text-anchor=\"middle\" dominant-baseline=\"middle\" x=\"".len()..];
        let (x_str, y_rest) = coords.split_once("\" y=\"").unwrap();
        let (y_str, _) = y_rest.split_once('"').unwrap();
        let x: f64 = x_str.parse().unwrap();
        let y: f64 = y_str.parse().unwrap();
        house_radii.push(((x - MODERN_CENTER).powi(2) + (y - MODERN_CENTER).powi(2)).sqrt());
        rest = &coords[x_str.len()..];
    }
    assert_eq!(house_radii.len(), 12);
    for radius in house_radii {
        assert!(
            (radius - 14.0).abs() < 1e-6,
            "house number off its ring: {radius}"
        );
    }
    let core = &svg[core_at..];
    let line_at = core.find("<line x1=\"").unwrap();
    let line = &core[line_at + "<line x1=\"".len()..];
    let (x1_str, rest) = line.split_once("\" y1=\"").unwrap();
    let (y1_str, rest) = rest.split_once("\" x2=\"").unwrap();
    let (x2_str, rest) = rest.split_once("\" y2=\"").unwrap();
    let (y2_str, _) = rest.split_once('"').unwrap();
    let (x1, y1, x2, y2): (f64, f64, f64, f64) = (
        x1_str.parse().unwrap(),
        y1_str.parse().unwrap(),
        x2_str.parse().unwrap(),
        y2_str.parse().unwrap(),
    );
    let written = MODERN_SYN_R_ASPECT / MODERN_ASPECT_CORE_SCALE;
    for (x, y) in [(x1, y1), (x2, y2)] {
        let radius = ((x - MODERN_CENTER).powi(2) + (y - MODERN_CENTER).powi(2)).sqrt();
        assert!(
            (radius - written).abs() < 1e-6,
            "aspect endpoint off the dual core: {radius} vs {written}"
        );
    }
}

#[test]
fn dual_modern_full_chart_and_wheel_string() {
    let data = synthetic_dual_data(ChartType::Transit);
    let drawer = ChartDrawer::with_options(
        &data,
        ChartDrawerOptions {
            style: ChartStyle::Modern,
            ..ChartDrawerOptions::default()
        },
    )
    .unwrap();
    // Explicit override agrees with the constructor style.
    let rendered = drawer
        .render_with_options(&SvgRenderOptions {
            style: Some(ChartStyle::Modern),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(rendered.template, ChartTemplateName::Chart);
    assert_eq!(rendered.style, ChartStyle::Modern);
    assert!(rendered.svg.contains("kr:node='ModernDualHoroscope'"));
    assert!(rendered.svg.contains("kr:charttype='Transit'"));
    // The modern content rides the background-circle slot at the
    // single-wheel page scale; the classic ring keys stay blank.
    assert!(rendered.svg.contains("<g transform='scale(4.8"));
    assert!(!rendered.svg.contains("$background_circle"));
    assert!(!rendered.svg.contains("$makeZodiac"));
    assert!(!rendered.svg.contains("$makePlanets"));
    assert!(!rendered.svg.contains("$makeAspects"));
    assert!(!rendered.svg.contains("$makeHouses"));
    // Info rows and the aspect panel still ship on modern wheels.
    assert!(
        rendered
            .svg
            .contains("Test &lt;Name&gt; &amp; Co - Transit aspects:")
    );
    // The standalone modern wheel renders the dual layout too.
    let wheel = drawer.render_modern_wheel().unwrap();
    assert_eq!(wheel.template, ChartTemplateName::ModernWheel);
    assert_eq!(wheel.style, ChartStyle::Modern);
    assert!(wheel.svg.contains("kr:node='ModernDualHoroscope'"));
    assert!(!wheel.svg.contains("$makeModernHoroscope"));
}
