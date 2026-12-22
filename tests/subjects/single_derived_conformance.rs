//! Byte-exact conformance of the Composite/SingleReturnChart single-wheel
//! emitters against the pinned Python reference.
//!
//! The cases under `validation/references/reference-single-derived/single.json` are
//! owned synthetic fixtures (see
//! `tools/reference/dump_single_derived_reference.py` and `provenance.txt`):
//! hand-built subjects rendered by the pinned Kerykeion 6.0.3 pure
//! single-wheel derived emitters with no backend involved. The Rust
//! emitters deserialize the same rows into their own models and must
//! re-render them byte-identically: zero allowances. The reference also
//! pins the lunar-disc SVG for the phased single-return case; only the
//! twelve row strings are compared here because the disc renders in the
//! full chart via `single_side_grids` (Natal/SingleReturnChart), not in
//! these row emitters.

use std::fs;
use std::path::PathBuf;

use kerykeion_core::configuration::translations::Translator;
use kerykeion_core::foundation::angles::point_from_degree;
use kerykeion_core::foundation::enums::{HouseName, ZodiacType};
use kerykeion_core::foundation::models::{LunarPhase, Subject};
use kerykeion_core::foundation::points::{AstrologicalPoint, PointType};
use kerykeion_core::foundation::points::{LunarPhaseEmoji, LunarPhaseName, LunarPhaseStage};
use kerykeion_core::foundation::systems::{HouseSystem, Perspective, SiderealMode};
use kerykeion_core::rendering::charts::{
    composite_chart_title, natal_chart_title, progression_aspect_list_title,
    progression_chart_title, return_aspect_list_title, single_return_chart_title,
    synastry_aspect_list_title, synastry_chart_title, transit_aspect_list_title,
    transit_chart_title,
};
use kerykeion_core::rendering::info_rows::{
    InfoOptions, composite_info_sections, single_return_info_sections,
};
use kerykeion_core::techniques::returns::ReturnType;

fn reference_cases() -> Vec<serde_json::Value> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("validation/references/reference-single-derived/single.json");
    serde_json::from_str(&fs::read_to_string(&path).expect("read single.json"))
        .expect("parse single.json")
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
            day_of_week: "Saturday".to_owned(),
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
        polar_house_fallbacks: vec![],
        coincident_house_cusps: vec![],
        lunar_phase,
        gauquelin_sector_cusps: None,
        nutation: None,
    }
}

fn return_type(payload: &serde_json::Value) -> Option<ReturnType> {
    payload
        .get("return_type")
        .and_then(|kind| kind.as_str())
        .map(|kind| ReturnType::parse(kind).expect("parse return type"))
}

fn info_options(payload: &serde_json::Value) -> InfoOptions {
    InfoOptions {
        show_diurnality: payload["show_diurnality"].as_bool().unwrap(),
        show_relationship_score: false,
        show_polar_fallback_note: payload["show_polar_fallback_note"].as_bool().unwrap(),
        show_ayanamsa_value: payload["show_ayanamsa_value"].as_bool().unwrap(),
    }
}

#[test]
fn single_derived_titles_match_python() {
    let mut seen = 0;
    for case in reference_cases() {
        if case["kind"].as_str() != Some("title") {
            continue;
        }
        seen += 1;
        let name = case["name"].as_str().unwrap_or("?");
        let payload = &case["payload"];
        let expected = case["expected"].as_str().expect("expected title");
        let chart_type = payload["chart_type"].as_str().unwrap_or("?");
        let labels = Translator::default();
        let actual = match chart_type {
            "Composite" => composite_chart_title(
                payload["first_name"].as_str().unwrap(),
                payload["second_name"].as_str().unwrap(),
                &labels,
            ),
            "SingleReturnChart" => single_return_chart_title(
                payload["name"].as_str().unwrap(),
                payload["iso"].as_str().unwrap(),
                return_type(payload),
                &labels,
            ),
            "Natal" => natal_chart_title(payload["name"].as_str().unwrap(), &labels),
            "Transit" => transit_chart_title(
                payload["first_name"].as_str().unwrap(),
                payload["second_iso"].as_str().unwrap(),
                &labels,
            ),
            "Synastry" => synastry_chart_title(
                payload["first_name"].as_str().unwrap(),
                payload["second_name"].as_str().unwrap(),
                &labels,
            ),
            "Progression" => progression_chart_title(
                payload["first_name"].as_str().unwrap(),
                payload["second_name"].as_str().unwrap(),
                &labels,
            ),
            other => panic!("{name}: unknown title chart type {other}"),
        };
        assert_eq!(actual, expected, "{name} title");
    }
    assert_eq!(seen, 11, "expected 11 title cases");
}

#[test]
fn dual_aspect_list_titles_match_python() {
    let mut seen = 0;
    for case in reference_cases() {
        if case["kind"].as_str() != Some("aspect_title") {
            continue;
        }
        seen += 1;
        let name = case["name"].as_str().unwrap_or("?");
        let payload = &case["payload"];
        let expected = case["expected"].as_str().expect("expected title");
        let labels = Translator::default();
        let actual = match payload["chart_type"].as_str().unwrap_or("?") {
            "Transit" => {
                transit_aspect_list_title(payload["first_name"].as_str().unwrap(), &labels)
            }
            "Synastry" => synastry_aspect_list_title(
                payload["first_name"].as_str().unwrap(),
                payload["second_name"].as_str().unwrap(),
                &labels,
            ),
            "DualReturnChart" => return_aspect_list_title(&labels),
            "Progression" => {
                progression_aspect_list_title(payload["first_name"].as_str().unwrap(), &labels)
            }
            other => panic!("{name}: unknown aspect title chart type {other}"),
        };
        assert_eq!(actual, expected, "{name} aspect title");
    }
    assert_eq!(seen, 4, "expected 4 aspect-title cases");
}

#[test]
fn composite_info_sections_match_python() {
    let mut seen = 0;
    for case in reference_cases() {
        if case["kind"].as_str() != Some("info") {
            continue;
        }
        if case["payload"]["renderer"].as_str() != Some("CompositeChartRenderer") {
            continue;
        }
        seen += 1;
        let name = case["name"].as_str().unwrap_or("?").to_owned();
        let payload = &case["payload"];
        let expected = &case["expected"];
        let options = info_options(&payload["options"]);
        let wheel = info_subject(&payload["wheel"]);
        let first = info_subject(&payload["first"]);
        let second = info_subject(&payload["second"]);
        let is_diurnal = payload["is_diurnal"].as_bool();
        let rows = composite_info_sections(
            &wheel,
            &first,
            &second,
            is_diurnal,
            &options,
            &Translator::default(),
        )
        .unwrap();
        for (index, row) in rows.top.iter().enumerate() {
            let want = expected["top"][index].as_str().unwrap();
            assert_eq!(row, want, "{name} top_left_{index}");
        }
        for (index, row) in rows.bottom.iter().enumerate() {
            let want = expected["bottom"][index].as_str().unwrap();
            assert_eq!(row, want, "{name} bottom_left_{index}");
        }
    }
    assert_eq!(seen, 3, "expected 3 composite info cases");
}

#[test]
fn single_return_info_sections_match_python() {
    let mut seen = 0;
    for case in reference_cases() {
        if case["kind"].as_str() != Some("info") {
            continue;
        }
        if case["payload"]["renderer"].as_str() != Some("SingleReturnChartRenderer") {
            continue;
        }
        seen += 1;
        let name = case["name"].as_str().unwrap_or("?").to_owned();
        let payload = &case["payload"];
        let expected = &case["expected"];
        let options = info_options(&payload["options"]);
        let subject = info_subject(&payload["subject"]);
        let rows = single_return_info_sections(
            &subject,
            return_type(payload),
            &options,
            &Translator::default(),
        )
        .unwrap();
        for (index, row) in rows.top.iter().enumerate() {
            let want = expected["top"][index].as_str().unwrap();
            assert_eq!(row, want, "{name} top_left_{index}");
        }
        for (index, row) in rows.bottom.iter().enumerate() {
            let want = expected["bottom"][index].as_str().unwrap();
            assert_eq!(row, want, "{name} bottom_left_{index}");
        }
    }
    assert_eq!(seen, 3, "expected 3 single-return info cases");
}
