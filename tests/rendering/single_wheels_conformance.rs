//! Byte-exact conformance of the single-wheel side tables, the Gauquelin
//! ring/wedges and the grid-shift wiring against the pinned Python reference.
//!
//! The cases under `validation/references/reference-single-grids/single_grids.json`
//! are owned synthetic fixtures (see
//! `tools/reference/dump_single_grids_reference.py` and `provenance.txt`):
//! hand-built point/house rows rendered by the pinned Kerykeion 6.0.3 pure
//! single-wheel grid emitters with no backend involved. The Rust emitters
//! rebuild the identical rows and must re-render them byte-identically:
//! zero allowances. The `arm_*` cases additionally run the real Python
//! `setup_grids` arms; the Rust drawer renders the equivalent full chart
//! and must contain the same grid fragments (the wheel layers stay with
//! their own suites, and the Natal disc is filled by the Rust grids pass
//! while the source fills it in its info pass — the emitted key is the
//! same).

use kerykeion_core::rendering::side_grids::PlanetGridOptions;
use std::fs;
use std::path::PathBuf;

use kerykeion_core::configuration::translations::Translator;
use kerykeion_core::foundation::angles::point_from_degree;
use kerykeion_core::foundation::enums::{HouseName, ZodiacType};
use kerykeion_core::foundation::models::{ChartPoint, LunarPhase, Subject};
use kerykeion_core::foundation::points::{
    AstrologicalPoint, LunarPhaseEmoji, LunarPhaseName, LunarPhaseStage, PointType,
};
use kerykeion_core::foundation::systems::{HouseSystem, Perspective};
use kerykeion_core::rendering::charts::{ChartDrawer, ChartDrawerOptions, ChartStyle};
use kerykeion_core::rendering::charts::{draw_gauquelin_sector_hit_areas, draw_gauquelin_sectors};
use kerykeion_core::rendering::side_grids::{
    decode_grid_point_name_en, draw_gauquelin_unified_grid, draw_main_house_grid,
    draw_main_planet_grid, gauquelin_column_width, gauquelin_grid_layout_position,
    gauquelin_grid_thresholds, main_house_grid_x, make_lunar_phase, planet_grid_column_width,
    planet_grid_layout_position, select_planet_grid_thresholds,
};
use kerykeion_core::subjects::chart_data::{ChartData, ChartType, CompositeInfo, SingleChartData};
use kerykeion_core::techniques::returns::ReturnType;

fn reference_cases() -> Vec<serde_json::Value> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("validation/references/reference-single-grids/single_grids.json");
    serde_json::from_str(&fs::read_to_string(&path).expect("read single_grids.json"))
        .expect("parse single_grids.json")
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

/// Normalize an emitter-level reference fragment for comparison against a
/// drawer render: quote normalization (source post-processing arm) plus the
/// drawer's source-correct `paper_0` chart color in place of the
/// provisional `#000000` ink the reference harness passes.
/// Only the two main side grids carry that ink; every other fragment is
/// ink-free.
fn drawer_fragment(key: &str, expected: &str) -> String {
    let with_ink = match key {
        "makeMainPlanetGrid" | "makeMainHousesGrid" => {
            expected.replace("#000000", "var(--kerykeion-chart-color-paper-0)")
        }
        _ => expected.to_owned(),
    };
    with_ink.replace('"', "'")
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

fn cusp_row(payload: &serde_json::Value) -> ChartPoint {
    let name = payload["name"].as_str().unwrap();
    let abs_pos = payload["abs_pos"].as_f64().unwrap();
    let point = point_from_degree(abs_pos, name, PointType::House).expect("cusp");
    assert_eq!(
        point.sign.code(),
        payload["sign"].as_str().unwrap(),
        "{name}: derived sign differs from the fixture"
    );
    point
}

fn astro_point(name: &str) -> AstrologicalPoint {
    match name {
        "Sun" => AstrologicalPoint::Sun,
        "Moon" => AstrologicalPoint::Moon,
        "Mercury" => AstrologicalPoint::Mercury,
        "Venus" => AstrologicalPoint::Venus,
        "Mars" => AstrologicalPoint::Mars,
        "Jupiter" => AstrologicalPoint::Jupiter,
        "Saturn" => AstrologicalPoint::Saturn,
        "Uranus" => AstrologicalPoint::Uranus,
        "Neptune" => AstrologicalPoint::Neptune,
        "Pluto" => AstrologicalPoint::Pluto,
        "Chiron" => AstrologicalPoint::Chiron,
        "Mean_Lilith" => AstrologicalPoint::MeanLilith,
        "Mean_North_Lunar_Node" => AstrologicalPoint::MeanNorthLunarNode,
        "True_North_Lunar_Node" => AstrologicalPoint::TrueNorthLunarNode,
        "Ascendant" => AstrologicalPoint::Ascendant,
        "Medium_Coeli" => AstrologicalPoint::MediumCoeli,
        "Descendant" => AstrologicalPoint::Descendant,
        "Imum_Coeli" => AstrologicalPoint::ImumCoeli,
        "Pars_Fortunae" => AstrologicalPoint::ParsFortunae,
        "Vertex" => AstrologicalPoint::Vertex,
        "Ceres" => AstrologicalPoint::Ceres,
        "Pallas" => AstrologicalPoint::Pallas,
        "Interpolated_Perigee" => AstrologicalPoint::InterpolatedPerigee,
        "Juno" => AstrologicalPoint::Juno,
        "Vesta" => AstrologicalPoint::Vesta,
        "Pholus" => AstrologicalPoint::Pholus,
        "Eris" => AstrologicalPoint::Eris,
        "Sedna" => AstrologicalPoint::Sedna,
        "Haumea" => AstrologicalPoint::Haumea,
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

/// Minimal subject carrying exactly the wheel inputs of an arm payload.
///
/// Info rows are provisional on Natal wheels and parent-dependent on
/// Composite wheels; neither is compared here, so identity/coordinate
/// fields carry fixed synthetic values while points, houses, lunar phase
/// and latitude mirror the fixture.
fn wheel_subject(
    name: &str,
    points_payload: &[serde_json::Value],
    houses_payload: &[serde_json::Value],
    lunar_degrees: Option<f64>,
    lat: f64,
) -> Subject {
    let mut subject = minimal_subject(name);
    subject.lat = lat;
    subject.lunar_phase = lunar_degrees.map(|degrees| LunarPhase {
        degrees_between_s_m: degrees,
        moon_phase: 7,
        moon_emoji: LunarPhaseEmoji::WaxingCrescent,
        moon_phase_name: LunarPhaseName::WaxingCrescent,
        major_phase: LunarPhaseName::FirstQuarter,
        stage: LunarPhaseStage::Waxing,
    });
    let mut active = Vec::with_capacity(points_payload.len());
    for payload in points_payload {
        let point = point_row(payload);
        active.push(astro_point(&point.name));
        assign_point(&mut subject, point);
    }
    subject.active_points = active;
    let mut houses = houses_payload.iter().map(cusp_row);
    subject.first_house = houses.next().unwrap();
    subject.second_house = houses.next().unwrap();
    subject.third_house = houses.next().unwrap();
    subject.fourth_house = houses.next().unwrap();
    subject.fifth_house = houses.next().unwrap();
    subject.sixth_house = houses.next().unwrap();
    subject.seventh_house = houses.next().unwrap();
    subject.eighth_house = houses.next().unwrap();
    subject.ninth_house = houses.next().unwrap();
    subject.tenth_house = houses.next().unwrap();
    subject.eleventh_house = houses.next().unwrap();
    subject.twelfth_house = houses.next().unwrap();
    subject
}

fn assign_point(subject: &mut Subject, point: ChartPoint) {
    match point.name.as_str() {
        "Sun" => subject.sun = Some(point),
        "Moon" => subject.moon = Some(point),
        "Mercury" => subject.mercury = Some(point),
        "Venus" => subject.venus = Some(point),
        "Mars" => subject.mars = Some(point),
        "Jupiter" => subject.jupiter = Some(point),
        "Saturn" => subject.saturn = Some(point),
        "Uranus" => subject.uranus = Some(point),
        "Neptune" => subject.neptune = Some(point),
        "Pluto" => subject.pluto = Some(point),
        "Chiron" => subject.chiron = Some(point),
        "Mean_Lilith" => subject.mean_lilith = Some(point),
        "Mean_North_Lunar_Node" => subject.mean_north_lunar_node = Some(point),
        "True_North_Lunar_Node" => subject.true_north_lunar_node = Some(point),
        "Ascendant" => subject.ascendant = Some(point),
        "Medium_Coeli" => subject.medium_coeli = Some(point),
        "Descendant" => subject.descendant = Some(point),
        "Imum_Coeli" => subject.imum_coeli = Some(point),
        "Pars_Fortunae" => subject.pars_fortunae = Some(point),
        "Vertex" => subject.vertex = Some(point),
        "Ceres" => subject.ceres = Some(point),
        "Pallas" => subject.pallas = Some(point),
        "Interpolated_Perigee" => subject.interpolated_perigee = Some(point),
        "Juno" => subject.juno = Some(point),
        "Vesta" => subject.vesta = Some(point),
        "Pholus" => subject.pholus = Some(point),
        "Eris" => subject.eris = Some(point),
        "Sedna" => subject.sedna = Some(point),
        "Haumea" => subject.haumea = Some(point),
        other => panic!("unexpected fixture point {other}"),
    }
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

fn grid_points(payload: &serde_json::Value) -> Vec<ChartPoint> {
    payload.as_array().unwrap().iter().map(point_row).collect()
}

fn grid_houses(payload: &serde_json::Value) -> Vec<ChartPoint> {
    payload.as_array().unwrap().iter().map(cusp_row).collect()
}

#[test]
fn single_planet_grids_match_reference() {
    let cases = reference_cases();
    for name in [
        "grid_main_planet_8",
        "grid_main_planet_22",
        "grid_main_planet_oob",
    ] {
        let case = case(&cases, name);
        let payload = &case["payload"];
        let points = grid_points(&payload["points"]);
        let refs: Vec<&ChartPoint> = points.iter().collect();
        let actual = draw_main_planet_grid(
            &refs,
            PlanetGridOptions {
                title: payload["title"].as_str().unwrap(),
                subject_name: payload["name"].as_str().unwrap(),
                chart_type: ChartType::Natal,
                text_color: payload["ink"].as_str().unwrap(),
                x_position: payload["x"].as_i64().unwrap(),
                y_position: payload["y"].as_i64().unwrap(),
                show_out_of_bounds: payload["oob"].as_bool().unwrap(),
            },
            &Translator::default(),
        )
        .unwrap();
        check(name, &actual, case["expected"].as_str().unwrap());
    }
}

#[test]
fn single_house_grid_matches_reference() {
    let cases = reference_cases();
    let case = case(&cases, "grid_main_house_12");
    let payload = &case["payload"];
    let houses = grid_houses(&payload["houses"]);
    let refs: Vec<&ChartPoint> = houses.iter().collect();
    let actual = draw_main_house_grid(
        &refs,
        payload["label"].as_str().unwrap(),
        payload["ink"].as_str().unwrap(),
        payload["x"].as_i64().unwrap(),
        payload["y"].as_i64().unwrap(),
    )
    .unwrap();
    check(
        "grid_main_house_12",
        &actual,
        case["expected"].as_str().unwrap(),
    );
}

#[test]
fn gauquelin_unified_grids_match_reference() {
    let cases = reference_cases();
    for name in ["grid_gauquelin_10", "grid_gauquelin_25"] {
        let case = case(&cases, name);
        let payload = &case["payload"];
        let points = grid_points(&payload["points"]);
        let refs: Vec<&ChartPoint> = points.iter().collect();
        let actual = draw_gauquelin_unified_grid(
            &refs,
            payload["ink"].as_str().unwrap(),
            payload["x"].as_i64().unwrap(),
            payload["y"].as_i64().unwrap(),
            payload["oob"].as_bool().unwrap(),
            &Translator::default(),
        )
        .unwrap();
        check(name, &actual, case["expected"].as_str().unwrap());
    }
}

#[test]
fn gauquelin_ring_and_wedges_match_reference() {
    let cases = reference_cases();
    for name in ["gauquelin_sectors_equal", "gauquelin_sectors_cusps"] {
        let case = case(&cases, name);
        let payload = &case["payload"];
        let cusps: Option<Vec<f64>> = payload["cusps"]
            .as_array()
            .map(|list| list.iter().map(|v| v.as_f64().unwrap()).collect());
        let actual = draw_gauquelin_sectors(
            payload["radius"].as_f64().unwrap(),
            payload["inner"].as_f64().unwrap(),
            payload["outer"].as_f64().unwrap(),
            payload["seventh"].as_f64().unwrap(),
            payload["ink"].as_str().unwrap(),
            cusps.as_deref(),
        )
        .unwrap();
        check(name, &actual, case["expected"].as_str().unwrap());
    }
    let case = case(&cases, "gauquelin_hit_areas");
    let payload = &case["payload"];
    let actual = draw_gauquelin_sector_hit_areas(
        payload["radius"].as_f64().unwrap(),
        payload["c1"].as_f64().unwrap(),
        payload["c3"].as_f64().unwrap(),
        payload["seventh"].as_f64().unwrap(),
        None,
    )
    .unwrap();
    check(
        "gauquelin_hit_areas",
        &actual,
        case["expected"].as_str().unwrap(),
    );
}

#[test]
fn single_lunar_disc_matches_reference() {
    let cases = reference_cases();
    let case = case(&cases, "lunar_single");
    let payload = &case["payload"];
    let actual = make_lunar_phase(
        payload["elongation"].as_f64().unwrap(),
        payload["latitude"].as_f64().unwrap(),
    )
    .expect("lunar disc");
    check("lunar_single", &actual, case["expected"].as_str().unwrap());
}

#[test]
fn single_grid_numbers_match_reference() {
    let cases = reference_cases();
    let payload = &case(&cases, "grid_numbers")["payload"];
    let ints = |key: &str| {
        payload[key]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_i64().unwrap() as usize)
            .collect::<Vec<_>>()
    };
    assert_eq!(gauquelin_grid_thresholds(10), (18, 36, 54));
    assert_eq!(gauquelin_grid_thresholds(40), (14, 28, 42));
    assert_eq!(ints("gauquelin_thresholds_10"), vec![18, 36, 54]);
    assert_eq!(ints("gauquelin_thresholds_40"), vec![14, 28, 42]);
    let pos = |key: &str| {
        let values = ints(key);
        (values[0] as i64, values[1])
    };
    assert_eq!(
        gauquelin_grid_layout_position(0, (18, 36, 54), 220).unwrap(),
        (0, 0)
    );
    assert_eq!(
        gauquelin_grid_layout_position(19, (18, 36, 54), 220).unwrap(),
        (-220, 1)
    );
    assert_eq!(pos("gauquelin_pos_0"), (0, 0));
    assert_eq!(pos("gauquelin_pos_19"), (-220, 1));
    assert_eq!(gauquelin_column_width(false), 220);
    assert_eq!(gauquelin_column_width(true), 246);
    assert_eq!(payload["gauquelin_width_plain"].as_i64().unwrap(), 220);
    assert_eq!(payload["gauquelin_width_oob"].as_i64().unwrap(), 246);
    assert_eq!(
        select_planet_grid_thresholds(ChartType::Natal, 8),
        (20, 28, 36)
    );
    assert_eq!(
        select_planet_grid_thresholds(ChartType::Natal, 22),
        (11, 22, 33)
    );
    assert_eq!(ints("planet_thresholds_8"), vec![20, 28, 36]);
    assert_eq!(ints("planet_thresholds_22"), vec![11, 22, 33]);
    assert_eq!(
        planet_grid_layout_position(0, (20, 28, 36), 125).unwrap(),
        (0, 0)
    );
    assert_eq!(
        planet_grid_layout_position(21, (20, 28, 36), 125).unwrap(),
        (-125, 1)
    );
    assert_eq!(pos("planet_pos_0"), (0, 0));
    assert_eq!(pos("planet_pos_21"), (-125, 1));
    let decoded: Vec<String> = [
        "Sun",
        "Moon",
        "Mercury",
        "Venus",
        "Mars",
        "Jupiter",
        "Saturn",
        "True_North_Lunar_Node",
    ]
    .iter()
    .map(|name| decode_grid_point_name_en(name).into_owned())
    .collect();
    assert_eq!(planet_grid_column_width(&decoded, false), 148);
    assert_eq!(payload["planet_width_8"].as_i64().unwrap(), 148);
    // Chained house-grid origin for the 8-point layout (dual shift is 0,
    // like the single-wheel shift there).
    let points = grid_points(&case(&cases, "grid_main_planet_8")["payload"]["points"]);
    let refs: Vec<&ChartPoint> = points.iter().collect();
    assert_eq!(main_house_grid_x(&refs, false, "Cusp").unwrap(), 750);
    assert_eq!(payload["house_origin_8"].as_i64().unwrap(), 750);
}

/// Full single-wheel render carrying the arm's grids.
///
/// The arm payload stores the shift the real `_calculate_grid_x_shift`
/// computed on the same stub; the render must place the planet table at
/// `645 + shift` and embed the stored grid fragments verbatim.
fn render_single(
    chart_type: ChartType,
    subject: Subject,
    composite_info: Option<Box<CompositeInfo>>,
    single_return_type: Option<ReturnType>,
    show_out_of_bounds: bool,
) -> String {
    use kerykeion_core::analysis::aspects::ActiveAspectConfig;
    use kerykeion_core::subjects::chart_data::{
        Angularity, ElementDistribution, QualityDistribution, Stellium,
    };
    use std::collections::HashMap;
    let mut totals = HashMap::new();
    totals.insert("fire".to_owned(), 2.0);
    totals.insert("earth".to_owned(), 1.0);
    totals.insert("air".to_owned(), 1.0);
    totals.insert("water".to_owned(), 1.0);
    let mut qt = HashMap::new();
    qt.insert("cardinal".to_owned(), 2.0);
    qt.insert("fixed".to_owned(), 2.0);
    qt.insert("mutable".to_owned(), 1.0);
    // The source fixture stub already supplies its available rows in payload
    // order. Express that selection and order through the public constructor;
    // an empty chart request intentionally renders no static point rows.
    let active_points: Vec<String> = subject
        .active_points
        .iter()
        .map(|point| point.as_str().to_owned())
        .collect();
    let defaults =
        kerykeion_core::configuration::chart_settings::default_celestial_points_settings();
    let celestial_points_settings = active_points
        .iter()
        .map(|name| {
            defaults
                .iter()
                .find(|row| row.name == *name)
                .expect("fixture point has a display setting")
                .clone()
        })
        .collect();
    let data = ChartData::Single(Box::new(SingleChartData {
        chart_type,
        subject,
        aspects: Vec::new(),
        element_distribution: ElementDistribution::from_totals(&totals).unwrap(),
        quality_distribution: QualityDistribution::from_totals(&qt).unwrap(),
        angularities: Vec::<Angularity>::new(),
        stelliums: Vec::<Stellium>::new(),
        active_points,
        active_aspects: Vec::<ActiveAspectConfig>::new(),
        single_return_type,
        composite_info,
    }));
    let drawer = ChartDrawer::with_options(
        &data,
        ChartDrawerOptions {
            style: ChartStyle::Classic,
            show_out_of_bounds,
            celestial_points_settings,
            ..Default::default()
        },
    )
    .unwrap();
    drawer.render().unwrap().svg
}

fn arm_grids(
    cases: &[serde_json::Value],
    name: &str,
) -> serde_json::Map<String, serde_json::Value> {
    serde_json::from_str(case(cases, name)["expected"].as_str().unwrap()).unwrap()
}

#[test]
fn single_arm_natal_renders_reference_grids() {
    let cases = reference_cases();
    let arm = case(&cases, "arm_natal_8");
    let payload = &arm["payload"];
    let subject = wheel_subject(
        "John Doe",
        payload["points"].as_array().unwrap(),
        payload["houses"].as_array().unwrap(),
        Some(100.0),
        41.9,
    );
    let svg = render_single(ChartType::Natal, subject, None, None, false);
    let grids = arm_grids(&cases, "arm_natal_8");
    let shift = payload["shift"].as_i64().unwrap();
    assert_eq!(shift, 0);
    for key in ["makeMainPlanetGrid", "makeMainHousesGrid"] {
        let fragment = drawer_fragment(key, grids[key].as_str().unwrap());
        assert!(
            svg.contains(&fragment),
            "{key} fragment missing from the natal render"
        );
    }
    // The disc is filled by the Rust grids pass (the source fills the same
    // key in its info pass): the phased lunar fragment must be present.
    // Reference fragments are emitter-level (double quotes); the rendered
    // document runs through the source quote-normalization arm, so the
    // comparison normalizes the fragment the same way (pinned by
    // output_variants_conformance).
    let lunar = case(&cases, "lunar_single")["expected"]
        .as_str()
        .unwrap()
        .replace('"', "'");
    assert!(
        svg.contains(&lunar),
        "lunar disc missing from the natal render"
    );
}

#[test]
fn single_arm_composite_renders_reference_grids() {
    let cases = reference_cases();
    let arm = case(&cases, "arm_composite");
    let payload = &arm["payload"];
    let subject = wheel_subject(
        "John Doe and Jane Doe",
        payload["points"].as_array().unwrap(),
        payload["houses"].as_array().unwrap(),
        None,
        41.9,
    );
    let svg = render_single(
        ChartType::Composite,
        subject,
        Some(Box::new(CompositeInfo {
            first_subject: minimal_subject("John Doe"),
            second_subject: minimal_subject("Jane Doe"),
            is_diurnal: None,
        })),
        None,
        false,
    );
    let grids = arm_grids(&cases, "arm_composite");
    for key in ["makeMainPlanetGrid", "makeMainHousesGrid"] {
        let fragment = drawer_fragment(key, grids[key].as_str().unwrap());
        assert!(
            svg.contains(&fragment),
            "{key} fragment missing from the composite render"
        );
    }
    assert!(
        !svg.contains("moonPhaseCutOffCircle"),
        "composite wheels draw no lunar disc"
    );
}

#[test]
fn single_arm_return_renders_reference_grids() {
    let cases = reference_cases();
    let arm = case(&cases, "arm_single_return_moonless");
    let payload = &arm["payload"];
    let subject = wheel_subject(
        "John Doe",
        payload["points"].as_array().unwrap(),
        payload["houses"].as_array().unwrap(),
        None,
        41.9,
    );
    let svg = render_single(
        ChartType::SingleReturnChart,
        subject,
        None,
        Some(ReturnType::Lunar),
        false,
    );
    let grids = arm_grids(&cases, "arm_single_return_moonless");
    for key in ["makeMainPlanetGrid", "makeMainHousesGrid"] {
        let fragment = drawer_fragment(key, grids[key].as_str().unwrap());
        assert!(
            svg.contains(&fragment),
            "{key} fragment missing from the return render"
        );
    }
    assert!(
        !svg.contains("moonPhaseCutOffCircle"),
        "moonless returns draw no lunar disc"
    );
}

#[test]
fn single_arm_gauquelin_renders_unified_table() {
    let cases = reference_cases();
    let arm = case(&cases, "arm_natal_gauquelin");
    let payload = &arm["payload"];
    let subject = wheel_subject(
        "John Doe",
        payload["points"].as_array().unwrap(),
        payload["houses"].as_array().unwrap(),
        Some(100.0),
        41.9,
    );
    let svg = render_single(ChartType::Natal, subject, None, None, true);
    let grids = arm_grids(&cases, "arm_natal_gauquelin");
    for key in ["makeMainPlanetGrid", "makeGauquelinSectors"] {
        let fragment = drawer_fragment(key, grids[key].as_str().unwrap());
        assert!(
            svg.contains(&fragment),
            "{key} fragment missing from the Gauquelin render"
        );
    }
    // The 12-cusp house table is replaced by the 36-sector ring.
    assert!(
        !svg.contains("Cusp &#160;"),
        "Gauquelin wheels draw no house table"
    );
    assert!(svg.contains("Gauquelin Sectors"));
}

#[test]
fn single_arm_shifted_renders_shifted_grids() {
    let cases = reference_cases();
    let arm = case(&cases, "arm_natal_22_shifted");
    let payload = &arm["payload"];
    let shift = payload["shift"].as_i64().unwrap();
    assert_eq!(shift, 118);
    let subject = wheel_subject(
        "John Doe",
        payload["points"].as_array().unwrap(),
        payload["houses"].as_array().unwrap(),
        Some(100.0),
        41.9,
    );
    let svg = render_single(ChartType::Natal, subject, None, None, false);
    let grids = arm_grids(&cases, "arm_natal_22_shifted");
    for key in ["makeMainPlanetGrid", "makeMainHousesGrid"] {
        let fragment = drawer_fragment(key, grids[key].as_str().unwrap());
        assert!(
            svg.contains(&fragment),
            "{key} fragment missing from the shifted render"
        );
    }
    assert!(
        svg.contains(&format!("translate({0},0)", 645 + shift)),
        "planet table sits at the shifted origin"
    );
}
