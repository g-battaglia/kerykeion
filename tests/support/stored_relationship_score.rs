//! Manual renderer chart data for stored score transport; no backend is used.
//! The subject reuses the existing renderer's five-point/twelve-cusp fixture.

use kerykeion_core::{foundation::{angles::point_from_degree, enums::{HouseName, ZodiacType}, models::Subject, points::{AstrologicalPoint, PointType}, systems::{HouseSystem, Perspective}}, subjects::chart_data::{ChartType, DualChartData, ElementDistribution, QualityDistribution}};
use std::collections::HashMap;

/// Supply fixed civil metadata and manual longitudes, independent of a solver.
fn subject() -> Subject {
    let cusp = |lon: f64, name: &str| point_from_degree(lon, name, PointType::House).unwrap();
    let planet =
        |lon: f64, name: &str| point_from_degree(lon, name, PointType::AstrologicalPoint).unwrap();
    Subject {
        name: "Test <Name> & Co".to_owned(),
        metadata: kerykeion_core::foundation::models::DatedMetadata {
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

/// Serialize a manual dual chart, using the existing native declaration only.
/// Aspects/ancillary results are empty and distributions use fixed input totals;
/// no ephemeris, factory, relationship rule or stored score is computed.
pub(super) fn chart() -> serde_json::Value {
    let first = subject();
    let mut second = first.clone();
    second.name = "Second <Name> & Co".into();
    let elements = HashMap::from([
        ("fire".to_owned(), 2.0),
        ("earth".to_owned(), 1.0),
        ("air".to_owned(), 1.0),
        ("water".to_owned(), 1.0),
    ]);
    let qualities = HashMap::from([
        ("cardinal".to_owned(), 2.0),
        ("fixed".to_owned(), 2.0),
        ("mutable".to_owned(), 1.0),
    ]);
    serde_json::to_value(DualChartData {
        chart_type: ChartType::Synastry,
        first_subject: first,
        second_subject: second,
        aspects: Vec::new(),
        element_distribution: ElementDistribution::from_totals(&elements).unwrap(),
        quality_distribution: QualityDistribution::from_totals(&qualities).unwrap(),
        first_subject_angularities: Vec::new(),
        first_subject_stelliums: Vec::new(),
        second_subject_angularities: Vec::new(),
        second_subject_stelliums: Vec::new(),
        house_comparison: None,
        relationship_score: None,
        first_return_type: None,
        second_return_type: None,
        active_points: vec![
            "Sun".into(),
            "Moon".into(),
            "Mercury".into(),
            "Venus".into(),
            "Mars".into(),
        ],
        active_aspects: Vec::new(),
    })
    .unwrap()
}

/// Attach a supplied score without evaluating its description or point rules.
pub(super) fn with_score(field: &str, value: &str) -> serde_json::Value {
    let mut chart = chart();
    chart["relationship_score"] = serde_json::json!({
        "score_value": if field == "score_value" { serde_json::json!(value) } else { serde_json::json!(1) },
        "score_description": "Minimal",
        "is_destiny_sign": false,
        "aspects": [],
        "score_breakdown": [{"rule":"owned", "description":"owned contribution", "points": if field == "points" { serde_json::json!(value) } else { serde_json::json!(2) }}],
        "subjects": [chart["first_subject"].clone()],
    });
    chart
}
