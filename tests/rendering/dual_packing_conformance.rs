//! Byte-exact conformance of the dual-wheel info packing block against
//! the pinned Python reference.
//!
//! The cases under `validation/references/reference-dual-packing/cases.json` are owned
//! synthetic fixtures (see `tools/reference/dump_dual_packing_reference.py`): the
//! pinned Kerykeion 6.0.3 dual renderers' `setup_info_sections` run over
//! hand-built subjects with no backend, then the drawer's real
//! post-renderer packing block (exec-ed verbatim from the pinned source)
//! packs the rows at zero and grown canvas offsets. The Rust
//! `transit_info_sections` / `synastry_info_sections` /
//! `progression_info_sections` plus `pack_single_bottom_block` rebuild the
//! identical rows and must re-render them byte-identically: zero
//! allowances. Dual wheels never take the Natal arm; the `elif filled`
//! drift off the legacy last row plus the disc-less 30 px reclaim ride on
//! top of the grown offsets, and an all-blank block keeps the offsets.

use std::fs;
use std::path::PathBuf;

use kerykeion_core::configuration::translations::Translator;
use kerykeion_core::foundation::angles::point_from_degree;
use kerykeion_core::foundation::enums::{HouseName, ZodiacType};
use kerykeion_core::foundation::models::{LunarPhase, Subject};
use kerykeion_core::foundation::points::{AstrologicalPoint, PointType};
use kerykeion_core::foundation::points::{LunarPhaseEmoji, LunarPhaseName, LunarPhaseStage};
use kerykeion_core::foundation::systems::{HouseSystem, Perspective, SiderealMode};
use kerykeion_core::rendering::charts::pack_single_bottom_block;
use kerykeion_core::rendering::info_rows::{
    InfoOptions, progression_info_sections, synastry_info_sections, transit_info_sections,
};
use kerykeion_core::subjects::chart_data::ChartType;

fn reference_cases() -> Vec<serde_json::Value> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("validation/references/reference-dual-packing/cases.json");
    serde_json::from_str(&fs::read_to_string(&path).expect("read cases.json"))
        .expect("parse cases.json")
}

/// Synthetic subject carrying only the info-row inputs of a dump payload.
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

#[test]
fn dual_packing_matches_python() {
    let options = InfoOptions {
        show_diurnality: true,
        show_relationship_score: false,
        show_polar_fallback_note: false,
        show_ayanamsa_value: false,
    };
    let mut seen = 0;
    for case in reference_cases() {
        seen += 1;
        let name = case["name"].as_str().unwrap_or("?").to_owned();
        let payload = &case["payload"];
        let expected = &case["expected"];
        let chart_type = match payload["chart_type"].as_str().unwrap_or("?") {
            "Transit" => ChartType::Transit,
            "Synastry" => ChartType::Synastry,
            "Progression" => ChartType::Progression,
            other => panic!("{name}: unknown chart type {other}"),
        };
        let mut bottom: [String; 6] = if payload["renderer"].as_str() == Some("synthetic") {
            ["", "", "", "", "", ""].map(str::to_owned)
        } else {
            let first = info_subject(&payload["first"]);
            let second = info_subject(&payload["second"]);
            let rows = match payload["renderer"].as_str().unwrap() {
                "TransitChartRenderer" => {
                    transit_info_sections(&first, &second, &options, &Translator::default())
                        .unwrap()
                }
                "SynastryChartRenderer" => {
                    synastry_info_sections(&first, &second, None, &options, &Translator::default())
                        .unwrap()
                }
                "ProgressionChartRenderer" => {
                    progression_info_sections(&first, &second, &options, &Translator::default())
                        .unwrap()
                }
                other => panic!("{name}: unknown renderer {other}"),
            };
            // The packing block runs over the renderer's rows: compare the
            // pre-pack rows too, so a packing mismatch cannot hide a row
            // defect (or vice versa).
            let expected_pre: Vec<&str> = payload["rows"]
                .as_array()
                .expect("pre-pack rows")
                .iter()
                .map(|row| row.as_str().expect("row text"))
                .collect();
            let actual_pre: Vec<&str> = rows.bottom.iter().map(String::as_str).collect();
            assert_eq!(actual_pre, expected_pre, "{name} pre-pack bottom rows");
            rows.bottom.clone()
        };
        let disc_present = payload["disc_present"].as_bool().unwrap();
        let offset_lunar = payload["offsets"]["lunar_phase"].as_f64().unwrap();
        let offset_bottom = payload["offsets"]["bottom_left"].as_f64().unwrap();
        let (lunar_y, bottom_y) = pack_single_bottom_block(
            chart_type,
            &mut bottom,
            disc_present,
            offset_lunar,
            offset_bottom,
        );
        let expected_bottom: Vec<&str> = expected["bottom"]
            .as_array()
            .expect("bottom rows")
            .iter()
            .map(|row| row.as_str().expect("row text"))
            .collect();
        let actual_bottom: Vec<&str> = bottom.iter().map(String::as_str).collect();
        assert_eq!(actual_bottom, expected_bottom, "{name} packed bottom rows");
        assert_eq!(
            lunar_y,
            expected["lunar_phase_translate_y"]
                .as_i64()
                .expect("lunar y"),
            "{name} lunar_phase_translate_y"
        );
        assert_eq!(
            bottom_y,
            expected["bottom_left_translate_y"]
                .as_i64()
                .expect("bottom y"),
            "{name} bottom_left_translate_y"
        );
    }
    assert_eq!(seen, 10, "expected 10 dual packing cases");
}
