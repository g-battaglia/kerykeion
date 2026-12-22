//! Byte-exact conformance of every translated info-row panel against the
//! pinned Python reference.
//!
//! The cases under `validation/references/reference-info-rows-i18n/cases.json` are
//! owned synthetic fixtures (see
//! `tools/reference/dump_info_rows_i18n_reference.py` and `provenance.json`):
//! hand-built subjects rendered by the pinned Kerykeion 6.0.3
//! `setup_info_sections` renderer arms — Natal, Transit, Synastry (scored
//! and plain), Progression, DualReturnChart (solar and moonless lunar),
//! Composite (midpoint) and SingleReturnChart — once per chart language
//! (all ten packs), with no backend involved. The Rust
//! `*_info_sections` family rebuilt over the identical subjects through
//! `Translator::new(<language>)` must re-render every row
//! byte-identically: zero allowances.

use std::fs;
use std::path::PathBuf;

use kerykeion_core::analysis::relationship::{RelationshipScore, RelationshipScoreDescription};
use kerykeion_core::configuration::translations::{ChartLanguage, Translator};
use kerykeion_core::foundation::angles::point_from_degree;
use kerykeion_core::foundation::enums::{HouseName, ZodiacType};
use kerykeion_core::foundation::models::{LunarPhase, PolarHouseFallback, Subject};
use kerykeion_core::foundation::points::{AstrologicalPoint, PointType};
use kerykeion_core::foundation::points::{LunarPhaseEmoji, LunarPhaseName, LunarPhaseStage};
use kerykeion_core::foundation::systems::{HouseSystem, Perspective, SiderealMode};
use kerykeion_core::rendering::info_rows::{
    InfoOptions, composite_info_sections, dual_return_info_sections, natal_info_sections,
    progression_info_sections, single_return_info_sections, synastry_info_sections,
    transit_info_sections,
};
use kerykeion_core::techniques::returns::ReturnType;

fn reference_cases() -> Vec<serde_json::Value> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("validation/references/reference-info-rows-i18n/cases.json");
    serde_json::from_str(&fs::read_to_string(&path).expect("read cases.json"))
        .expect("parse cases.json")
}

/// Synthetic subject carrying only the info-row inputs of a dump payload.
///
/// Houses are twelve 30° cusps and all points are empty: the info
/// sections never read them. Missing payload keys fall back to the
/// tropical/geocentric/Placidus defaults of the dump stubs.
fn info_subject(payload: &serde_json::Value) -> Subject {
    let cusp = |index: usize| {
        point_from_degree(
            index as f64 * 30.0,
            &format!(
                "{}_House",
                [
                    "First", "Second", "Third", "Fourth", "Fifth", "Sixth", "Seventh", "Eighth",
                    "Ninth", "Tenth", "Eleventh", "Twelfth"
                ][index]
            ),
            PointType::House,
        )
        .expect("cusp")
    };
    let ring = [
        cusp(0),
        cusp(1),
        cusp(2),
        cusp(3),
        cusp(4),
        cusp(5),
        cusp(6),
        cusp(7),
        cusp(8),
        cusp(9),
        cusp(10),
        cusp(11),
    ];
    let [
        first_house,
        second_house,
        third_house,
        fourth_house,
        fifth_house,
        sixth_house,
        seventh_house,
        eighth_house,
        ninth_house,
        tenth_house,
        eleventh_house,
        twelfth_house,
    ] = ring;
    let get = |key: &str| &payload[key];
    let str_or = |key: &str, default: &str| get(key).as_str().unwrap_or(default).to_owned();
    let lunar_phase = if get("lunar").is_null() {
        None
    } else {
        Some(LunarPhase {
            degrees_between_s_m: get("lunar")[0].as_f64().unwrap(),
            moon_phase: 7,
            moon_emoji: LunarPhaseEmoji::WaxingCrescent,
            moon_phase_name: match get("lunar")[1].as_str().unwrap() {
                "New Moon" => LunarPhaseName::NewMoon,
                "Waxing Crescent" => LunarPhaseName::WaxingCrescent,
                "First Quarter" => LunarPhaseName::FirstQuarter,
                "Waxing Gibbous" => LunarPhaseName::WaxingGibbous,
                "Full Moon" => LunarPhaseName::FullMoon,
                "Waning Gibbous" => LunarPhaseName::WaningGibbous,
                "Last Quarter" => LunarPhaseName::LastQuarter,
                "Waning Crescent" => LunarPhaseName::WaningCrescent,
                other => panic!("unknown phase {other}"),
            },
            major_phase: LunarPhaseName::FirstQuarter,
            stage: LunarPhaseStage::Waxing,
        })
    };
    let polar_house_fallbacks = match get("fallback") {
        serde_json::Value::Null => vec![],
        fallback => vec![PolarHouseFallback {
            strategy: "substitute_system".to_owned(),
            requested_house_system_identifier: str_or("houses_id", "P")
                .chars()
                .next()
                .unwrap()
                .to_string(),
            requested_house_system_name: None,
            used_house_system_identifier: fallback["used_house_system_identifier"]
                .as_str()
                .unwrap()
                .to_owned(),
            used_house_system_name: Some(
                fallback["used_house_system_name"]
                    .as_str()
                    .unwrap()
                    .to_owned(),
            ),
            latitude: get("lat").as_f64().unwrap_or(0.0),
            used_latitude: get("lat").as_f64().unwrap_or(0.0),
            threshold: None,
            obliquity: None,
            affects: vec!["house_cusps".to_owned()],
            message: "polar fallback".to_owned(),
        }],
    };
    Subject {
        name: str_or("name", "?"),
        metadata: kerykeion_core::foundation::models::DatedMetadata {
            city: str_or("city", "?"),
            nation: str_or("nation", "?"),
            lng: get("lng").as_f64().unwrap_or(0.0),
            lat: get("lat").as_f64().unwrap_or(0.0),
            tz_str: "UTC".to_owned(),
            iso_formatted_local_datetime: str_or("iso_local", "2000-01-01T12:00:00+01:00"),
            iso_formatted_utc_datetime: str_or("iso_utc", "2000-01-01T11:00:00+00:00"),
            julian_day: 2451545.0,
            day_of_week: str_or("day_of_week", "Saturday"),
            year: 2000,
            month: 1,
            day: 1,
            hour: 12,
            minute: 0,
        },
        altitude: None,
        zodiac_type: if get("zodiac").as_str().unwrap_or("Tropical") == "Sidereal" {
            ZodiacType::Sidereal
        } else {
            ZodiacType::Tropical
        },
        sidereal_mode: if get("sidereal").is_null() {
            None
        } else {
            Some(SiderealMode::parse(get("sidereal").as_str().unwrap()).expect("sidereal mode"))
        },
        houses_system_identifier: HouseSystem::from_code(
            str_or("houses_id", "P").chars().next().unwrap(),
        )
        .expect("house system"),
        houses_system_name: str_or("houses_name", "Placidus"),
        perspective_type: Perspective::parse(
            get("perspective").as_str().unwrap_or("Apparent Geocentric"),
        )
        .expect("perspective"),
        ayanamsa_value: get("ayanamsa").as_f64(),
        custom_ayanamsa_t0: None,
        custom_ayanamsa_ayan_t0: None,
        nakshatra_ayanamsa: None,
        nakshatra_ayanamsa_value: None,
        // The synthetic _subject fixture defaults to known day, unlike model ingress.
        is_diurnal: payload
            .get("is_diurnal")
            .map_or(Some(true), serde_json::Value::as_bool),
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
        fixed_stars: vec![],
        active_midpoints: Vec::new(),
        pars_fortunae: None,
        pars_spiritus: None,
        pars_amoris: None,
        pars_fidei: None,
        vertex: None,
        anti_vertex: None,
        first_house,
        second_house,
        third_house,
        fourth_house,
        fifth_house,
        sixth_house,
        seventh_house,
        eighth_house,
        ninth_house,
        tenth_house,
        eleventh_house,
        twelfth_house,
        mean_north_lunar_node: None,
        true_north_lunar_node: None,
        mean_south_lunar_node: None,
        true_south_lunar_node: None,
        houses_names_list: HouseName::ORDERED.to_vec(),
        active_points: vec![AstrologicalPoint::Sun, AstrologicalPoint::Moon],
        ephemeris_warnings: vec![],
        polar_house_fallbacks,
        coincident_house_cusps: vec![],
        lunar_phase,
        gauquelin_sector_cusps: None,
        nutation: None,
    }
}

fn info_options(payload: &serde_json::Value) -> InfoOptions {
    InfoOptions {
        show_diurnality: payload["show_diurnality"].as_bool().unwrap_or(true),
        show_relationship_score: payload["show_relationship_score"]
            .as_bool()
            .unwrap_or(false),
        show_polar_fallback_note: payload["show_polar_fallback_note"]
            .as_bool()
            .unwrap_or(false),
        show_ayanamsa_value: payload["show_ayanamsa_value"].as_bool().unwrap_or(false),
    }
}

fn return_type_of(payload: &serde_json::Value) -> Option<ReturnType> {
    match payload["return_type"].as_str() {
        Some("Solar") => Some(ReturnType::Solar),
        Some("Lunar") => Some(ReturnType::Lunar),
        Some("Heliocentric") => Some(ReturnType::Heliocentric),
        Some("Lunar_Node_Crossing") | Some("Node") => Some(ReturnType::LunarNodeCrossing),
        other => panic!("unknown return_type {other:?}"),
    }
}

#[test]
fn translated_info_rows_match_python() {
    let mut seen = 0;
    for case in reference_cases() {
        seen += 1;
        let name = case["name"].as_str().unwrap_or("?").to_owned();
        let payload = &case["payload"];
        let expected = &case["expected"];
        let language = ChartLanguage::from_code(case["language"].as_str().unwrap())
            .unwrap_or_else(|| panic!("unknown language in {name}"));
        let translator = Translator::new(language);
        let params = &payload["subject_params"];
        let options = info_options(&payload["options"]);
        let renderer = payload["renderer"].as_str().unwrap();
        let (top, bottom): (Vec<String>, Vec<String>) = match renderer {
            "NatalChartRenderer" => {
                let subject = info_subject(&params[payload["subjects"][0].as_str().unwrap()]);
                let rows = natal_info_sections(&subject, &options, &translator).unwrap();
                (rows.top.into(), rows.bottom.into())
            }
            "TransitChartRenderer" => {
                let first = info_subject(&params[payload["subjects"][0].as_str().unwrap()]);
                let second = info_subject(&params[payload["subjects"][1].as_str().unwrap()]);
                let rows = transit_info_sections(&first, &second, &options, &translator).unwrap();
                (rows.top.into(), rows.bottom.into())
            }
            "SynastryChartRenderer" => {
                let first = info_subject(&params[payload["subjects"][0].as_str().unwrap()]);
                let second = info_subject(&params[payload["subjects"][1].as_str().unwrap()]);
                let score = payload.get("score").map(|pair| RelationshipScore {
                    v2: None,
                    score_value: serde_json::from_value(pair[0].clone()).unwrap(),
                    score_description: match pair[1].as_str().unwrap() {
                        "Minimal" => RelationshipScoreDescription::Minimal,
                        "Medium" => RelationshipScoreDescription::Medium,
                        "Important" => RelationshipScoreDescription::Important,
                        "Very Important" => RelationshipScoreDescription::VeryImportant,
                        "Exceptional" => RelationshipScoreDescription::Exceptional,
                        "Rare Exceptional" => RelationshipScoreDescription::RareExceptional,
                        other => panic!("unknown band {other}"),
                    },
                    is_destiny_sign: false,
                    aspects: vec![],
                    score_breakdown: vec![],
                    subjects: vec![],
                });
                let rows =
                    synastry_info_sections(&first, &second, score.as_ref(), &options, &translator)
                        .unwrap();
                (rows.top.into(), rows.bottom.into())
            }
            "ProgressionChartRenderer" => {
                let first = info_subject(&params[payload["subjects"][0].as_str().unwrap()]);
                let second = info_subject(&params[payload["subjects"][1].as_str().unwrap()]);
                let rows =
                    progression_info_sections(&first, &second, &options, &translator).unwrap();
                (rows.top.into(), rows.bottom.into())
            }
            "DualReturnChartRenderer" => {
                let first = info_subject(&params[payload["subjects"][0].as_str().unwrap()]);
                let second = info_subject(&params[payload["subjects"][1].as_str().unwrap()]);
                let rows = dual_return_info_sections(
                    &first,
                    &second,
                    return_type_of(payload),
                    &options,
                    &translator,
                )
                .unwrap();
                (rows.top.into(), rows.bottom.into())
            }
            "CompositeChartRenderer" => {
                let first = info_subject(&params["rome"]);
                let second = info_subject(&params["nyc"]);
                let wheel = info_subject(&serde_json::json!({}));
                let is_diurnal = payload["is_diurnal"].as_bool();
                let _ = &first;
                let rows = composite_info_sections(
                    &wheel,
                    &first,
                    &second,
                    is_diurnal,
                    &options,
                    &translator,
                )
                .unwrap();
                (rows.top.into(), rows.bottom.into())
            }
            "SingleReturnChartRenderer" => {
                let subject = info_subject(&params[payload["subjects"][0].as_str().unwrap()]);
                let rows = single_return_info_sections(
                    &subject,
                    return_type_of(payload),
                    &options,
                    &translator,
                )
                .unwrap();
                (rows.top.into(), rows.bottom.into())
            }
            other => panic!("unknown renderer {other} in {name}"),
        };
        let expected_top: Vec<&str> = expected["top"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect();
        let expected_bottom: Vec<&str> = expected["bottom"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect();
        assert_eq!(top, expected_top, "top row mismatch in {name}");
        assert_eq!(bottom, expected_bottom, "bottom row mismatch in {name}");
    }
    assert_eq!(seen, 140, "expected 14 specs x 10 languages");
}

/// The fixed composite wheel behind every `composite_midpoint` case is an
/// ordinary tropical/Placidus wheel: only its zodiac, houses and
/// perspective feed the panel (parents carry the moments and places).
#[test]
fn composite_wheel_shape_is_documented() {
    let wheel = info_subject(&serde_json::json!({}));
    assert_eq!(wheel.houses_system_name, "Placidus");
    assert!(wheel.lunar_phase.is_none());
}
