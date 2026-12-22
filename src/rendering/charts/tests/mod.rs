//! Shared subject and chart fixtures for renderer and layout tests.

use crate::foundation::utilities::{available_points, houses_list};

/// Pure pinned-Python references over nominal, seam, collapsed, reversed,
/// crossing and >180-degree sectors; no astronomical backend participates.
fn svg_renderer_reference() -> serde_json::Value {
    serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/validation/references/reference-svg-renderer/cases.json"
    )))
    .unwrap()
}
use super::*;
use crate::analysis::aspects::ActiveAspectConfig;
use crate::foundation::angles::point_from_degree;
use crate::foundation::enums::{HouseName, ZodiacType};
use crate::foundation::points::{AstrologicalPoint, PointType};
use crate::foundation::systems::{HouseSystem, Perspective};
use crate::subjects::chart_data::{
    CompositeInfo, DualChartData, ElementDistribution, QualityDistribution, SingleChartData,
};

/// Minimal synthetic natal subject: twelve 30° cusps from ASC 120°,
/// five planets, no backend involved.
fn synthetic_subject() -> Subject {
    let cusp = |lon: f64, name: &str| point_from_degree(lon, name, PointType::House).unwrap();
    let planet =
        |lon: f64, name: &str| point_from_degree(lon, name, PointType::AstrologicalPoint).unwrap();
    Subject {
        name: "Test <Name> & Co".to_owned(),
        metadata: crate::foundation::models::DatedMetadata {
            city: "Rome".to_owned(),
            nation: "IT".to_owned(),
            lng: 12.5,
            lat: 41.9,
            tz_str: "Europe/Rome".to_owned(),
            iso_formatted_local_datetime: "2000-01-01T12:00:00+01:00".to_owned(),
            iso_formatted_utc_datetime: "2000-01-01T11:00:00+00:00".to_owned(),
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
        sun: Some(planet(280.0, "Sun")),
        moon: Some(planet(10.0, "Moon")),
        mercury: Some(planet(281.5, "Mercury")),
        venus: Some(planet(300.0, "Venus")),
        mars: Some(planet(100.0, "Mars")),
        jupiter: None,
        saturn: None,
        uranus: None,
        neptune: None,
        pluto: None,
        ascendant: Some(planet(120.0, "Ascendant")),
        descendant: Some(planet(300.0, "Descendant")),
        medium_coeli: Some(planet(30.0, "Medium_Coeli")),
        imum_coeli: Some(planet(210.0, "Imum_Coeli")),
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
        first_house: cusp(120.0, "First_House"),
        second_house: cusp(150.0, "Second_House"),
        third_house: cusp(180.0, "Third_House"),
        fourth_house: cusp(210.0, "Fourth_House"),
        fifth_house: cusp(240.0, "Fifth_House"),
        sixth_house: cusp(270.0, "Sixth_House"),
        seventh_house: cusp(300.0, "Seventh_House"),
        eighth_house: cusp(330.0, "Eighth_House"),
        ninth_house: cusp(0.0, "Ninth_House"),
        tenth_house: cusp(30.0, "Tenth_House"),
        eleventh_house: cusp(60.0, "Eleventh_House"),
        twelfth_house: cusp(90.0, "Twelfth_House"),
        mean_north_lunar_node: None,
        true_north_lunar_node: None,
        mean_south_lunar_node: None,
        true_south_lunar_node: None,
        houses_names_list: HouseName::ORDERED.to_vec(),
        active_points: vec![
            AstrologicalPoint::Sun,
            AstrologicalPoint::Moon,
            AstrologicalPoint::Mercury,
            AstrologicalPoint::Venus,
            AstrologicalPoint::Mars,
        ],
        ephemeris_warnings: Vec::new(),
        polar_house_fallbacks: Vec::new(),
        coincident_house_cusps: Vec::new(),
        lunar_phase: None,
        gauquelin_sector_cusps: None,
        nutation: None,
    }
}

fn synthetic_natal_data() -> ChartData {
    let subject = synthetic_subject();
    let mut totals = HashMap::new();
    totals.insert("fire".to_owned(), 2.0);
    totals.insert("earth".to_owned(), 1.0);
    totals.insert("air".to_owned(), 1.0);
    totals.insert("water".to_owned(), 1.0);
    let mut qt = HashMap::new();
    qt.insert("cardinal".to_owned(), 2.0);
    qt.insert("fixed".to_owned(), 2.0);
    qt.insert("mutable".to_owned(), 1.0);
    ChartData::Single(Box::new(SingleChartData {
        chart_type: ChartType::Natal,
        subject,
        aspects: vec![Aspect {
            p1_name: "Sun".to_owned(),
            p1_owner: "first".to_owned(),
            p1_abs_pos: 280.0,
            p2_name: "Mercury".to_owned(),
            p2_owner: "first".to_owned(),
            p2_abs_pos: 281.5,
            aspect: "conjunction".to_owned(),
            orbit: 1.5,
            aspect_degrees: 0,
            diff: 1.5,
            p1: 0,
            p2: 2,
            p1_speed: 1.0,
            p2_speed: 1.2,
            aspect_movement: AspectMovement::Applying,
        }],
        element_distribution: ElementDistribution::from_totals(&totals).unwrap(),
        quality_distribution: QualityDistribution::from_totals(&qt).unwrap(),
        angularities: Vec::new(),
        stelliums: Vec::new(),
        active_points: ["Sun", "Moon", "Mercury", "Venus", "Mars"]
            .map(String::from)
            .to_vec(),
        active_aspects: vec![ActiveAspectConfig {
            name: "conjunction".to_owned(),
            orb: 10.0,
        }],
        single_return_type: None,
        composite_info: None,
    }))
}

/// Collect every glyph `kr:cx`/`kr:cy` centre in emission order.
///
/// The rendered-centre attributes are root-space coordinates at any
/// glyph scale (the `<use>` pair lives in scale-normalized space, so
/// it only coincides with the centre at scale 1.0).
fn glyph_uses(svg: &str) -> Vec<(f64, f64)> {
    let mut out = Vec::new();
    let mut rest = svg;
    while let Some(i) = rest.find("kr:cx=\"") {
        rest = &rest[i + 7..];
        let end_x = rest.find('"').expect("cx value");
        let x: f64 = rest[..end_x].parse().expect("cx number");
        rest = &rest[end_x..];
        let start_y = rest.find("kr:cy=\"").expect("cy key") + 7;
        rest = &rest[start_y..];
        let end_y = rest.find('"').expect("cy value");
        let y: f64 = rest[..end_y].parse().expect("cy number");
        out.push((x, y));
        rest = &rest[end_y..];
    }
    out
}

fn two_point_layer() -> (ChartPoint, ChartPoint) {
    let sun = point_from_degree(280.0, "Sun", PointType::AstrologicalPoint).unwrap();
    let moon = point_from_degree(100.0, "Moon", PointType::AstrologicalPoint).unwrap();
    (sun, moon)
}

fn synthetic_dual_data(chart_type: ChartType) -> ChartData {
    let single = synthetic_natal_data();
    let (first, aspects) = match &single {
        ChartData::Single(data) => (data.subject.clone(), data.aspects.clone()),
        ChartData::Dual(_) | ChartData::CanonicalSingle(_) | ChartData::CanonicalDual(_) => {
            unreachable!()
        }
    };
    let mut second = first.clone();
    second.name = "Second <Name> & Co".to_owned();
    let totals = HashMap::new();
    ChartData::Dual(Box::new(DualChartData {
        chart_type,
        first_subject: first,
        second_subject: second,
        aspects,
        element_distribution: ElementDistribution::from_totals(&totals).unwrap(),
        quality_distribution: QualityDistribution::from_totals(&totals).unwrap(),
        first_subject_angularities: Vec::new(),
        first_subject_stelliums: Vec::new(),
        second_subject_angularities: Vec::new(),
        second_subject_stelliums: Vec::new(),
        house_comparison: None,
        relationship_score: None,
        second_return_type: None,
        first_return_type: None,
        active_points: ["Sun", "Moon", "Mercury", "Venus", "Mars"]
            .map(String::from)
            .to_vec(),
        active_aspects: vec![ActiveAspectConfig {
            name: "conjunction".to_owned(),
            orb: 10.0,
        }],
    }))
}

fn synthetic_single_return_data(return_type: Option<ReturnType>) -> ChartData {
    let single = synthetic_natal_data();
    let mut data = match single {
        ChartData::Single(data) => *data,
        ChartData::Dual(_) | ChartData::CanonicalSingle(_) | ChartData::CanonicalDual(_) => {
            unreachable!()
        }
    };
    data.chart_type = ChartType::SingleReturnChart;
    data.single_return_type = return_type;
    ChartData::Single(Box::new(data))
}

fn synthetic_composite_data() -> ChartData {
    let single = synthetic_natal_data();
    let (wheel, _) = match &single {
        ChartData::Single(data) => (data.subject.clone(), data.aspects.clone()),
        ChartData::Dual(_) | ChartData::CanonicalSingle(_) | ChartData::CanonicalDual(_) => {
            unreachable!()
        }
    };
    let mut second = wheel.clone();
    second.name = "Second <Name> & Co".to_owned();
    let mut data = match single {
        ChartData::Single(data) => *data,
        ChartData::Dual(_) | ChartData::CanonicalSingle(_) | ChartData::CanonicalDual(_) => {
            unreachable!()
        }
    };
    data.chart_type = ChartType::Composite;
    data.composite_info = Some(Box::new(CompositeInfo {
        first_subject: wheel,
        second_subject: second,
        is_diurnal: None,
    }));
    ChartData::Single(Box::new(data))
}

/// Synthetic dual inputs behind the pure modern-dual renderer.
#[allow(clippy::type_complexity)]
fn synthetic_modern_dual_parts(
    chart_type: ChartType,
) -> (
    Vec<ChartPoint>,
    Vec<ChartPoint>,
    Vec<ChartPoint>,
    Vec<Aspect>,
) {
    let data = synthetic_dual_data(chart_type);
    match data {
        ChartData::Dual(dual) => {
            let first_points: Vec<ChartPoint> = available_points(&dual.first_subject)
                .into_iter()
                .cloned()
                .collect();
            let second_points: Vec<ChartPoint> = available_points(&dual.second_subject)
                .into_iter()
                .cloned()
                .collect();
            let houses: Vec<ChartPoint> = houses_list(&dual.first_subject)
                .into_iter()
                .cloned()
                .collect();
            (first_points, second_points, houses, dual.aspects.clone())
        }
        ChartData::Single(_) | ChartData::CanonicalSingle(_) | ChartData::CanonicalDual(_) => {
            unreachable!()
        }
    }
}

/// Radii of every `ChartPoint` glyph centre in one SVG section.
///
/// Reads the `kr:cx`/`kr:cy` wheel-local centres the planet-ring
/// clusters stamp (composing the cluster rotation, the
/// zodiac-background wrapper and the global −90° rotation, which
/// preserves the radius about the centre).
fn chart_point_radii(section: &str) -> Vec<f64> {
    let mut out = Vec::new();
    let mut rest = section;
    while let Some(found) = rest.find("<g kr:node=\"ChartPoint\"") {
        let after = &rest[found..];
        let cx_at = after.find("kr:cx=\"").unwrap() + "kr:cx=\"".len();
        let cx_rest = &after[cx_at..];
        let (x_str, cy_rest) = cx_rest.split_once("\" kr:cy=\"").unwrap();
        let (y_str, _) = cy_rest.split_once('"').unwrap();
        let x: f64 = x_str.parse().unwrap();
        let y: f64 = y_str.parse().unwrap();
        out.push(((x - MODERN_CENTER).powi(2) + (y - MODERN_CENTER).powi(2)).sqrt());
        rest = cy_rest;
    }
    out
}
mod classic;
mod commands;
mod contracts;
mod layout;
mod modern;
mod output;
mod sky;
