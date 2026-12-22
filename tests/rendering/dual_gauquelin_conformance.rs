//! Byte-exact conformance of the dual-wheel Gauquelin contract against the
//! pinned Python reference.
//!
//! The cases under `validation/references/reference-dual-gauquelin/cases.json` are
//! owned synthetic fixtures (see `tools/reference/dump_dual_gauquelin_reference.py`
//! and `provenance.txt`): hand-built point/house rows rendered by the
//! pinned Kerykeion 6.0.3 dual-wheel grid entry points with no backend
//! involved. Dual wheels never draw the unified Gauquelin table or the
//! 36-sector ring: the main planet grid stays the standard table even
//! when points carry sectors, while the shared houses-grid arm blanks the
//! main houses table. Required widths are identical with and without
//! sectors (the secondary planet grid dominates the estimate).
//!
//! The grid-fragment cases compare byte-exact (zero allowances); the
//! drawer cases render full Transit/Synastry charts from hand-built data
//! and must embed the reference planet-table fragment verbatim while
//! omitting the houses table, the unified-table title and the sector
//! wedges.

use kerykeion_core::rendering::side_grids::PlanetGridOptions;
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

use kerykeion_core::analysis::aspects::ActiveAspectConfig;
use kerykeion_core::configuration::translations::Translator;
use kerykeion_core::foundation::angles::point_from_degree;
use kerykeion_core::foundation::enums::{HouseName, ZodiacType};
use kerykeion_core::foundation::models::{ChartPoint, Subject};
use kerykeion_core::foundation::points::{AstrologicalPoint, PointType};
use kerykeion_core::foundation::systems::{HouseSystem, Perspective};
use kerykeion_core::rendering::charts::{
    ChartDrawer, ChartDrawerOptions, ChartStyle, DoubleChartAspectGridType, DualWidthInputs,
    MAIN_RADIUS, dual_required_width, right_panel_aspect_params,
};
use kerykeion_core::rendering::side_grids::draw_main_planet_grid;
use kerykeion_core::subjects::chart_data::{
    Angularity, ChartData, ChartType, DualChartData, ElementDistribution, QualityDistribution,
    Stellium,
};

fn reference_cases() -> Vec<serde_json::Value> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("validation/references/reference-dual-gauquelin/cases.json");
    serde_json::from_str(&fs::read_to_string(&path).expect("read cases.json"))
        .expect("parse cases.json")
}

fn case<'a>(cases: &'a [serde_json::Value], name: &str) -> &'a serde_json::Value {
    cases
        .iter()
        .find(|c| c["name"] == name)
        .unwrap_or_else(|| panic!("missing case {name}"))
}

fn check(name: &str, actual: &str, expected: &str) {
    assert_eq!(actual, expected, "{name} differs from the pinned reference");
}

/// One grid row from a dumped point model.
///
/// The sign and in-sign position derive from the absolute longitude exactly
/// like the factory would; the strict checks below fail the test when the
/// fixture and the rebuild disagree, so a silent sign/rounding drift can
/// never hide inside a grid comparison.
fn point_row(payload: &serde_json::Value) -> ChartPoint {
    let name = payload["name"].as_str().unwrap();
    let abs_pos = payload["abs_pos"].as_f64().unwrap();
    let mut point = point_from_degree(abs_pos, name, PointType::AstrologicalPoint).expect("point");
    assert_eq!(
        point.sign.code(),
        payload["sign"].as_str().unwrap(),
        "{name}: derived sign differs from the fixture"
    );
    assert!(
        (point.position - payload["position"].as_f64().unwrap()).abs() < 1e-9,
        "{name}: derived in-sign position differs from the fixture"
    );
    point.retrograde = payload.get("retrograde").and_then(|v| v.as_bool());
    point.declination = payload.get("declination").and_then(|v| v.as_f64());
    point.is_out_of_bounds = payload.get("is_out_of_bounds").and_then(|v| v.as_bool());
    point.gauquelin_sector = payload.get("gauquelin_sector").and_then(|v| v.as_f64());
    point
}

fn astro_point(name: &str) -> AstrologicalPoint {
    match name {
        "Sun" => AstrologicalPoint::Sun,
        "Moon" => AstrologicalPoint::Moon,
        "Mars" => AstrologicalPoint::Mars,
        "Saturn" => AstrologicalPoint::Saturn,
        "True_North_Lunar_Node" => AstrologicalPoint::TrueNorthLunarNode,
        other => panic!("unexpected fixture point {other}"),
    }
}

fn house_name(index: usize) -> &'static str {
    [
        "First_House",
        "Second_House",
        "Third_House",
        "Fourth_House",
        "Fifth_House",
        "Sixth_House",
        "Seventh_House",
        "Eighth_House",
        "Ninth_House",
        "Tenth_House",
        "Eleventh_House",
        "Twelfth_House",
    ][index]
}

fn minimal_subject(name: &str) -> Subject {
    let cusp = |index: usize| {
        point_from_degree(index as f64 * 30.0, house_name(index), PointType::House).unwrap()
    };
    Subject {
        name: name.to_owned(),
        metadata: kerykeion_core::foundation::models::DatedMetadata {
            city: "Rome".to_owned(),
            nation: "IT".to_owned(),
            lng: 12.5,
            lat: 41.9,
            tz_str: "UTC".to_owned(),
            iso_formatted_local_datetime: "2000-01-01T12:00:00+00:00".to_owned(),
            iso_formatted_utc_datetime: "2000-01-01T12:00:00+00:00".to_owned(),
            julian_day: 2451545.0,
            day_of_week: "Saturday".to_owned(),
            year: 2000,
            month: 1,
            day: 1,
            hour: 12,
            minute: 0,
        },
        altitude: None,
        zodiac_type: ZodiacType::Tropical,
        sidereal_mode: None,
        houses_system_identifier: HouseSystem::Placidus,
        houses_system_name: "Placidus".to_owned(),
        perspective_type: Perspective::ApparentGeocentric,
        ayanamsa_value: None,
        custom_ayanamsa_t0: None,
        custom_ayanamsa_ayan_t0: None,
        nakshatra_ayanamsa: None,
        nakshatra_ayanamsa_value: None,
        is_diurnal: Some(true),
        sun: None,
        moon: None,
        mercury: None,
        venus: None,
        mars: None,
        jupiter: None,
        saturn: None,
        uranus: None,
        neptune: None,
        pluto: None,
        ascendant: None,
        descendant: None,
        medium_coeli: None,
        imum_coeli: None,
        chiron: None,
        earth: None,
        pholus: None,
        mean_lilith: None,
        true_lilith: None,
        interpolated_lilith: None,
        mean_priapus: None,
        true_priapus: None,
        interpolated_perigee: None,
        white_moon: None,
        ceres: None,
        pallas: None,
        juno: None,
        vesta: None,
        eris: None,
        sedna: None,
        haumea: None,
        makemake: None,
        ixion: None,
        orcus: None,
        quaoar: None,
        cupido: None,
        hades: None,
        zeus: None,
        kronos: None,
        apollon: None,
        admetos: None,
        vulkanus: None,
        poseidon: None,
        fixed_stars: Vec::new(),
        active_midpoints: Vec::new(),
        pars_fortunae: None,
        pars_spiritus: None,
        pars_amoris: None,
        pars_fidei: None,
        vertex: None,
        anti_vertex: None,
        first_house: cusp(0),
        second_house: cusp(1),
        third_house: cusp(2),
        fourth_house: cusp(3),
        fifth_house: cusp(4),
        sixth_house: cusp(5),
        seventh_house: cusp(6),
        eighth_house: cusp(7),
        ninth_house: cusp(8),
        tenth_house: cusp(9),
        eleventh_house: cusp(10),
        twelfth_house: cusp(11),
        mean_north_lunar_node: None,
        true_north_lunar_node: None,
        mean_south_lunar_node: None,
        true_south_lunar_node: None,
        houses_names_list: HouseName::ORDERED.to_vec(),
        active_points: Vec::new(),
        ephemeris_warnings: Vec::new(),
        polar_house_fallbacks: Vec::new(),
        coincident_house_cusps: Vec::new(),
        lunar_phase: None,
        gauquelin_sector_cusps: None,
        nutation: None,
    }
}

/// First subject carrying exactly the fixture's sector points; the second
/// subject carries three plain Aries points (its tables are unaffected by
/// the first subject's sectors either way).
fn dual_subjects(
    points_payload: &[serde_json::Value],
    houses_payload: &[serde_json::Value],
) -> (Subject, Subject) {
    let mut first = minimal_subject("John Doe");
    let mut active = Vec::with_capacity(points_payload.len());
    for payload in points_payload {
        let point = point_row(payload);
        active.push(astro_point(&point.name));
        match point.name.as_str() {
            "Sun" => first.sun = Some(point),
            "Moon" => first.moon = Some(point),
            "Mars" => first.mars = Some(point),
            "Saturn" => first.saturn = Some(point),
            "True_North_Lunar_Node" => first.true_north_lunar_node = Some(point),
            other => panic!("unexpected fixture point {other}"),
        }
    }
    first.active_points = active;
    let mut houses = houses_payload.iter().map(|payload| {
        let name = payload["name"].as_str().unwrap();
        let abs_pos = payload["abs_pos"].as_f64().unwrap();
        let point = point_from_degree(abs_pos, name, PointType::House).expect("cusp");
        assert_eq!(
            point.sign.code(),
            payload["sign"].as_str().unwrap(),
            "{name}: derived sign differs from the fixture"
        );
        point
    });
    first.first_house = houses.next().unwrap();
    first.second_house = houses.next().unwrap();
    first.third_house = houses.next().unwrap();
    first.fourth_house = houses.next().unwrap();
    first.fifth_house = houses.next().unwrap();
    first.sixth_house = houses.next().unwrap();
    first.seventh_house = houses.next().unwrap();
    first.eighth_house = houses.next().unwrap();
    first.ninth_house = houses.next().unwrap();
    first.tenth_house = houses.next().unwrap();
    first.eleventh_house = houses.next().unwrap();
    first.twelfth_house = houses.next().unwrap();
    let mut second = minimal_subject("Jane Doe");
    for (name, abs_pos) in [("Sun", 15.0), ("Mars", 15.4), ("Venus", 15.2)] {
        let point = point_from_degree(abs_pos, name, PointType::AstrologicalPoint).expect("point");
        match name {
            "Sun" => second.sun = Some(point),
            "Mars" => second.mars = Some(point),
            "Venus" => second.venus = Some(point),
            _ => unreachable!(),
        }
    }
    second.active_points = vec![
        AstrologicalPoint::Sun,
        AstrologicalPoint::Mars,
        AstrologicalPoint::Venus,
    ];
    (first, second)
}

fn render_dual(chart_type: ChartType, first: Subject, second: Subject) -> String {
    let mut totals = HashMap::new();
    totals.insert("fire".to_owned(), 2.0);
    totals.insert("earth".to_owned(), 1.0);
    totals.insert("air".to_owned(), 1.0);
    totals.insert("water".to_owned(), 1.0);
    let mut qt = HashMap::new();
    qt.insert("cardinal".to_owned(), 2.0);
    qt.insert("fixed".to_owned(), 2.0);
    qt.insert("mutable".to_owned(), 1.0);
    // The drawer selects rows from chart-data requests, not the subject's
    // calculation list. Request the union so each populated side keeps its
    // source fixture rows even when the other side did not compute them.
    let mut active_points: Vec<String> = first
        .active_points
        .iter()
        .map(|point| point.as_str().to_owned())
        .collect();
    for point in &second.active_points {
        let name = point.as_str().to_owned();
        if !active_points.contains(&name) {
            active_points.push(name);
        }
    }
    let data = ChartData::Dual(Box::new(DualChartData {
        chart_type,
        first_subject: first,
        second_subject: second,
        aspects: Vec::new(),
        element_distribution: ElementDistribution::from_totals(&totals).unwrap(),
        quality_distribution: QualityDistribution::from_totals(&qt).unwrap(),
        first_subject_angularities: Vec::<Angularity>::new(),
        first_subject_stelliums: Vec::<Stellium>::new(),
        second_subject_angularities: Vec::<Angularity>::new(),
        second_subject_stelliums: Vec::<Stellium>::new(),
        house_comparison: None,
        relationship_score: None,
        second_return_type: None,
        first_return_type: None,
        active_points,
        active_aspects: Vec::<ActiveAspectConfig>::new(),
    }));
    let drawer = ChartDrawer::with_options(
        &data,
        ChartDrawerOptions {
            style: ChartStyle::Classic,
            ..Default::default()
        },
    )
    .unwrap();
    drawer.render().unwrap().svg
}

#[test]
fn dual_gauquelin_main_planet_tables_match_python() {
    let cases = reference_cases();
    for name in [
        "dual_gauquelin_main_planets_transit",
        "dual_gauquelin_main_planets_synastry",
    ] {
        let case = case(&cases, name);
        let payload = &case["payload"];
        let expected = case["expected"].as_str().unwrap();
        let points: Vec<ChartPoint> = payload["points"]
            .as_array()
            .unwrap()
            .iter()
            .map(point_row)
            .collect();
        let rows: Vec<&ChartPoint> = points.iter().collect();
        let kind = match payload["chart_type"].as_str().unwrap() {
            "Synastry" => ChartType::Synastry,
            _ => ChartType::Transit,
        };
        let actual = draw_main_planet_grid(
            &rows,
            PlanetGridOptions {
                title: payload["title"].as_str().unwrap(),
                subject_name: payload["name"].as_str().unwrap(),
                chart_type: kind,
                text_color: payload["ink"].as_str().unwrap(),
                x_position: payload["x"].as_i64().unwrap(),
                y_position: payload["y"].as_i64().unwrap(),
                show_out_of_bounds: payload["oob"].as_bool().unwrap(),
            },
            &Translator::default(),
        )
        .unwrap();
        check(name, &actual, expected);
    }
}

#[test]
fn dual_gauquelin_transit_render_keeps_normal_grids() {
    let cases = reference_cases();
    let grid = case(&cases, "dual_gauquelin_main_planets_transit");
    let payload = &grid["payload"];
    let houses = case(&cases, "dual_plain_main_houses_present")["payload"]["houses"]
        .as_array()
        .unwrap()
        .clone();
    let (first, second) = dual_subjects(payload["points"].as_array().unwrap(), &houses);
    let svg = render_dual(ChartType::Transit, first, second);
    // The standard planet table embeds verbatim at its default origin,
    // even though every row carries a sector. The reference fragment is
    // emitter-level (double quotes, provisional `#000000` ink); the
    // rendered document runs through the source quote-normalization arm
    // and the drawer passes its `paper_0` chart color like the source
    // so the comparison normalizes the fragment the same
    // way plus the source-correct ink (pinned by
    // output_variants_conformance).
    let fragment = grid["expected"]
        .as_str()
        .unwrap()
        .replace("#000000", "var(--kerykeion-chart-color-paper-0)")
        .replace('"', "'");
    assert!(
        svg.contains(&fragment),
        "normal main planet table missing from the Gauquelin Transit render"
    );
    // No unified table, no sector wedges, no main houses table; the wheel
    // keeps its house rings. (The static template carries a
    // "<!-- Gauquelin Sectors Overlay -->" comment on every chart, so the
    // absence probe targets the emitted title element, not the words.)
    assert!(!svg.contains(">Gauquelin Sectors</text>"));
    assert!(!svg.contains("kr:node='GauquelinSector'"));
    assert!(!svg.contains("<g transform='translate(750,30)'>"));
    assert!(svg.contains("kr:node='HouseNumber'"));
    assert!(!svg.contains("$makeMainPlanetGrid"));
    assert!(!svg.contains("$makeMainHousesGrid"));
    assert!(!svg.contains("$makeGauquelinSectors"));
}

#[test]
fn dual_gauquelin_synastry_render_keeps_normal_grids() {
    let cases = reference_cases();
    let grid = case(&cases, "dual_gauquelin_main_planets_synastry");
    let payload = &grid["payload"];
    let houses = case(&cases, "dual_plain_main_houses_present")["payload"]["houses"]
        .as_array()
        .unwrap()
        .clone();
    let (first, second) = dual_subjects(payload["points"].as_array().unwrap(), &houses);
    let svg = render_dual(ChartType::Synastry, first, second);
    // Emitter-level reference fragment vs quote-normalized document with
    // the source-correct `paper_0` ink (see the Transit case above).
    let fragment = grid["expected"]
        .as_str()
        .unwrap()
        .replace("#000000", "var(--kerykeion-chart-color-paper-0)")
        .replace('"', "'");
    assert!(
        svg.contains(&fragment),
        "normal main planet table missing from the Gauquelin Synastry render"
    );
    assert!(!svg.contains(">Gauquelin Sectors</text>"));
    assert!(!svg.contains("kr:node='GauquelinSector'"));
    assert!(!svg.contains("<g transform='translate(750,30)'>"));
    // The secondary houses grid is unaffected by the first subject's sectors.
    assert!(svg.contains("<g transform='translate(1015,30)'>"));
    assert!(svg.contains("kr:node='HouseNumber'"));
    assert!(!svg.contains("$makeMainPlanetGrid"));
    assert!(!svg.contains("$makeMainHousesGrid"));
    assert!(!svg.contains("$makeGauquelinSectors"));
}

#[test]
fn dual_gauquelin_widths_match_python() {
    let cases = reference_cases();
    for name in [
        "dual_gauquelin_width_transit",
        "dual_gauquelin_width_synastry",
    ] {
        let case = case(&cases, name);
        let payload = &case["payload"];
        let expected = case["expected"].as_str().unwrap();
        let chart_type = match payload["chart_type"].as_str().unwrap() {
            "Synastry" => ChartType::Synastry,
            _ => ChartType::Transit,
        };
        let panel = right_panel_aspect_params(550.0, 50.0, 0.0, 990.0);
        let required = dual_required_width(DualWidthInputs {
            chart_type,
            mode: DoubleChartAspectGridType::List,
            right_panel: false,
            union_rows: payload["union_rows"].as_u64().unwrap() as usize,
            aspect_count: payload["aspect_count"].as_u64().unwrap() as usize,
            canvas_height: payload["canvas_height"].as_f64().unwrap(),
            panel,
            main_radius: MAIN_RADIUS,
        })
        .unwrap();
        check(name, &format!("required={required}"), expected);
    }
}
