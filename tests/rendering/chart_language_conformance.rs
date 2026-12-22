//! Byte-exact conformance of the drawer language plumbing, chart titles,
//! aspect-list titles and chart descriptions against the pinned Python
//! reference.
//!
//! The cases under `validation/references/reference-chart-language/cases.json` are owned
//! synthetic fixtures (see `tools/reference/dump_chart_language_reference.py`): the
//! pinned Kerykeion 6.0.3 `ChartDrawer._load_language_settings` /
//! `_translate` / `_get_chart_title` / `_get_chart_description` methods and
//! the Transit/Progression renderer `_aspect_list_title` methods run on
//! hand-built namespaces with no backend involved, plus the verbatim
//! Synastry/DualReturn aspect-title expressions. The Rust `Translator` and
//! title/description builders must reproduce them byte-identically: zero
//! allowances. The settings error arms pin the failure itself (the Rust
//! `InvalidConfiguration` shape is a documented adaptation of the source
//! `ValidationError`/`ValueError` texts).

use std::fs;
use std::path::PathBuf;

use kerykeion_core::configuration::translations::{ChartLanguage, Translator};
use kerykeion_core::foundation::angles::point_from_degree;
use kerykeion_core::foundation::enums::{HouseName, ZodiacType};
use kerykeion_core::foundation::models::{PolarHouseFallback, Subject};
use kerykeion_core::foundation::points::PointType;
use kerykeion_core::foundation::systems::{HouseSystem, Perspective};
use kerykeion_core::rendering::charts::{
    composite_chart_title, describe_chart, dual_return_chart_title, natal_chart_title,
    progression_aspect_list_title, progression_chart_title, render_chart_contents,
    return_aspect_list_title, single_return_chart_title, synastry_aspect_list_title,
    synastry_chart_title, transit_aspect_list_title, transit_chart_title,
};
use kerykeion_core::techniques::returns::ReturnType;

fn reference_cases() -> Vec<serde_json::Value> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("validation/references")
        .join("reference-chart-language")
        .join("cases.json");
    let text = fs::read_to_string(&path).expect("read chart-language reference");
    serde_json::from_str(&text).expect("parse chart-language reference")
}

fn translator_for(payload: &serde_json::Value) -> Translator {
    let language = ChartLanguage::from_code(payload["language"].as_str().unwrap())
        .expect("reference language code");
    match payload.get("pack") {
        Some(pack) if !pack.is_null() => {
            Translator::with_pack(language, pack).expect("reference pack validates")
        }
        _ => Translator::new(language),
    }
}

fn return_type_for(value: &serde_json::Value) -> Option<ReturnType> {
    match value.as_str() {
        Some("Solar") => Some(ReturnType::Solar),
        Some("Lunar") => Some(ReturnType::Lunar),
        Some("Heliocentric") => Some(ReturnType::Heliocentric),
        Some("Lunar_Node_Crossing") => Some(ReturnType::LunarNodeCrossing),
        _ => None,
    }
}

#[test]
fn translator_matches_python_battery() {
    let mut seen = 0;
    for case in reference_cases() {
        if case["kind"].as_str() != Some("translate") {
            continue;
        }
        seen += 1;
        let name = case["name"].as_str().unwrap_or("?");
        let payload = &case["payload"];
        let expected = &case["expected"];
        let labels = translator_for(payload);
        let values = expected["values"].as_object().expect("values map");
        assert!(!values.is_empty(), "{name}: empty battery");
        for (key, value) in values {
            assert_eq!(
                labels.translate(key, ""),
                value.as_str().unwrap(),
                "{name}: key {key}"
            );
        }
        for pair in payload["unknowns"].as_array().expect("unknown probes") {
            let key = pair[0].as_str().unwrap();
            let default = pair[1].as_str().unwrap();
            assert_eq!(
                labels.translate(key, default),
                expected["unknowns"][key].as_str().unwrap(),
                "{name}: unknown key {key}"
            );
        }
    }
    assert_eq!(seen, 9, "expected 9 translate batteries");
}

#[test]
fn settings_errors_match_python() {
    let mut seen = 0;
    for case in reference_cases() {
        if case["kind"].as_str() != Some("settings") {
            continue;
        }
        seen += 1;
        let name = case["name"].as_str().unwrap_or("?");
        let payload = &case["payload"];
        let expected = &case["expected"];
        let result = Translator::with_pack(ChartLanguage::It, &payload["pack"]);
        if expected["ok"].as_bool() == Some(true) {
            assert!(result.is_ok(), "{name}: pack must validate");
            // Unknown keys never surface, whatever their shape.
            let labels = result.unwrap();
            assert_eq!(labels.translate("a", "dflt"), "dflt", "{name}");
        } else {
            assert!(result.is_err(), "{name}: pack must fail");
        }
    }
    assert_eq!(seen, 11, "expected 11 settings cases");
}

#[test]
fn custom_pack_overrides_transit_progression_labels_like_pin() {
    // GAPS-323-1: `transit_point`/`transit_cusp`/`progressed_point`/
    // `progressed_cusp` are `KerykeionLanguageModel` fields (pin
    // `schemas/settings_models.py` with English defaults), so a caller
    // `language_pack` overrides them and the drawer `_translate` honors
    // the overrides. Live pin probe (`_load_language_settings` +
    // `_translate` on a stub drawer at `f7608a1d`): all four return the
    // override, unknown keys fall through to the caller default.
    let pack = serde_json::json!({
        "transit_point": "TP-OVERRIDE",
        "transit_cusp": "TC-OVERRIDE",
        "progressed_point": "PP-OVERRIDE",
        "progressed_cusp": "PC-OVERRIDE",
    });
    let labels = Translator::with_pack(ChartLanguage::En, &pack).expect("pack validates");
    assert_eq!(
        labels.translate("transit_point", "Transit Point"),
        "TP-OVERRIDE"
    );
    assert_eq!(
        labels.translate("transit_cusp", "Transit Cusp"),
        "TC-OVERRIDE"
    );
    assert_eq!(
        labels.translate("progressed_point", "Progressed Point"),
        "PP-OVERRIDE"
    );
    assert_eq!(
        labels.translate("progressed_cusp", "Progressed Cusp"),
        "PC-OVERRIDE"
    );
    assert_eq!(labels.translate("no_such_key", "dflt"), "dflt");
    // Whole-new-language arm: the shipped English block plus the same
    // overrides validates as a complete pack and resolves identically.
    let table = kerykeion_core::configuration::translations::load_language_settings(None)
        .expect("shipped table builds");
    let mut full = table["EN"].clone();
    for (key, value) in [
        ("transit_point", "TP-OVERRIDE"),
        ("transit_cusp", "TC-OVERRIDE"),
        ("progressed_point", "PP-OVERRIDE"),
        ("progressed_cusp", "PC-OVERRIDE"),
    ] {
        full[key] = serde_json::Value::String(value.to_owned());
    }
    let custom = Translator::with_custom_language("JP", &full).expect("complete pack validates");
    assert_eq!(
        custom.translate("transit_point", "Transit Point"),
        "TP-OVERRIDE"
    );
    assert_eq!(
        custom.translate("transit_cusp", "Transit Cusp"),
        "TC-OVERRIDE"
    );
    assert_eq!(
        custom.translate("progressed_point", "Progressed Point"),
        "PP-OVERRIDE"
    );
    assert_eq!(
        custom.translate("progressed_cusp", "Progressed Cusp"),
        "PC-OVERRIDE"
    );
}

#[test]
fn unknown_language_code_has_no_drawer_spelling() {
    // The pinned constructor guard rejects an unknown chart_language without
    // a pack; in typed Rust the code never reaches the drawer: parsing
    // rejects it first, and anything unparseable resolves to English only
    // through resolve_code (the _select_language analogue, pinned in the
    // translations suite).
    assert_eq!(ChartLanguage::from_code("XX"), None);
}

#[test]
fn titles_match_python() {
    let mut seen = 0;
    for case in reference_cases() {
        if case["kind"].as_str() != Some("title") {
            continue;
        }
        seen += 1;
        let name = case["name"].as_str().unwrap_or("?");
        let payload = &case["payload"];
        let expected = case["expected"].as_str().expect("expected title");
        if let Some(over) = payload["override"].as_str() {
            assert_eq!(over, expected, "{name}: render-time override wins");
            continue;
        }
        if let Some(custom) = payload["custom_title"].as_str() {
            assert_eq!(custom, expected, "{name}: constructor custom title wins");
            continue;
        }
        let labels = translator_for(payload);
        let first = &payload["first"];
        let actual = match payload["chart_type"].as_str().unwrap_or("?") {
            "Natal" => natal_chart_title(first["name"].as_str().unwrap(), &labels),
            "Composite" => composite_chart_title(
                first["first_name"].as_str().unwrap(),
                first["second_name"].as_str().unwrap(),
                &labels,
            ),
            "Transit" => transit_chart_title(
                first["name"].as_str().unwrap(),
                payload["second"]["iso"].as_str().unwrap(),
                &labels,
            ),
            "Synastry" => synastry_chart_title(
                first["name"].as_str().unwrap(),
                payload["second"]["name"].as_str().unwrap(),
                &labels,
            ),
            "Progression" => progression_chart_title(
                first["name"].as_str().unwrap(),
                payload
                    .get("second")
                    .and_then(|second| second["name"].as_str())
                    .unwrap_or(""),
                &labels,
            ),
            "DualReturnChart" => dual_return_chart_title(
                first["name"].as_str().unwrap(),
                payload["second"]["iso"].as_str().unwrap(),
                return_type_for(&payload["second"]["return_type"]),
                &labels,
            ),
            "SingleReturnChart" => single_return_chart_title(
                first["name"].as_str().unwrap(),
                first["iso"].as_str().unwrap(),
                return_type_for(&first["return_type"]),
                &labels,
            ),
            other => panic!("{name}: unknown title chart type {other}"),
        };
        assert_eq!(actual, expected, "{name} title");
    }
    assert_eq!(seen, 22, "expected 22 title cases");
}

#[test]
fn aspect_titles_match_python() {
    let mut seen = 0;
    for case in reference_cases() {
        if case["kind"].as_str() != Some("aspect_title") {
            continue;
        }
        seen += 1;
        let name = case["name"].as_str().unwrap_or("?");
        let payload = &case["payload"];
        let expected = case["expected"].as_str().expect("expected title");
        let labels = translator_for(payload);
        let first_name = payload["first_name"].as_str().unwrap();
        let actual = match payload["chart_type"].as_str().unwrap_or("?") {
            "Transit" => transit_aspect_list_title(first_name, &labels),
            "Progression" => progression_aspect_list_title(first_name, &labels),
            "Synastry" => synastry_aspect_list_title(
                first_name,
                payload["second_name"].as_str().unwrap(),
                &labels,
            ),
            "DualReturnChart" => return_aspect_list_title(&labels),
            other => panic!("{name}: unknown aspect title chart type {other}"),
        };
        assert_eq!(actual, expected, "{name} aspect title");
    }
    assert_eq!(seen, 7, "expected 7 aspect-title cases");
}

#[test]
fn chart_contents_pattern_matches_python_format() {
    // The render helper behind the description contents line: the two
    // fields fill in, doubled braces escape, anything else brace-shaped
    // fails so the caller takes the plain fallback line.
    assert_eq!(
        render_chart_contents("{points} points, {aspects} aspects", 14, 5),
        Some("14 points, 5 aspects".to_owned())
    );
    assert_eq!(
        render_chart_contents("{{points}}: {points}", 14, 5),
        Some("{points}: 14".to_owned())
    );
    assert_eq!(
        render_chart_contents("plain", 14, 5),
        Some("plain".to_owned())
    );
    for broken in [
        "{points",
        "{unknown}",
        "{points.foo}",
        "{points[0]}",
        "{}",
        "{points} }",
        "}",
    ] {
        assert_eq!(render_chart_contents(broken, 14, 5), None, "{broken}");
    }
}

/// Minimal subject carrying the description inputs: place, moment and
/// house system. Every other field is inert filler (the description reads
/// no points).
fn description_subject(
    city: &str,
    nation: &str,
    iso: &str,
    system: HouseSystem,
    system_name: &str,
) -> Subject {
    let cusp = |lon: f64, name: &str| {
        point_from_degree(lon, name, PointType::House).expect("synthetic cusp")
    };
    Subject {
        name: "John Doe".to_owned(),
        metadata: kerykeion_core::foundation::models::DatedMetadata {
            city: city.to_owned(),
            nation: nation.to_owned(),
            lng: 12.5,
            lat: 41.9,
            tz_str: "Europe/Rome".to_owned(),
            iso_formatted_local_datetime: iso.to_owned(),
            iso_formatted_utc_datetime: iso.to_owned(),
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
        houses_system_identifier: system,
        houses_system_name: system_name.to_owned(),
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
        active_points: Vec::new(),
        ephemeris_warnings: Vec::new(),
        polar_house_fallbacks: Vec::new(),
        coincident_house_cusps: Vec::new(),
        lunar_phase: None,
        gauquelin_sector_cusps: None,
        nutation: None,
    }
}

#[test]
fn descriptions_match_python() {
    let mut seen = 0;
    for case in reference_cases() {
        if case["kind"].as_str() != Some("description") {
            continue;
        }
        seen += 1;
        let name = case["name"].as_str().unwrap_or("?");
        let payload = &case["payload"];
        let expected = case["expected"].as_str().expect("expected text");
        let labels = translator_for(payload);
        let subject_json = &payload["subject"];
        let system = match subject_json["effective_houses_system_identifier"]
            .as_str()
            .unwrap_or("P")
        {
            "W" => HouseSystem::WholeSign,
            _ => HouseSystem::Placidus,
        };
        let mut subject = description_subject(
            subject_json["city"].as_str().unwrap_or(""),
            subject_json["nation"].as_str().unwrap_or(""),
            subject_json["iso_formatted_local_datetime"]
                .as_str()
                .unwrap_or(""),
            system,
            subject_json["effective_houses_system_name"]
                .as_str()
                .unwrap_or("Placidus"),
        );
        if name == "description-polar-en" {
            // The oracle stub requests Placidus with an effective Koch
            // substitution; mirror it through a fallback record so the
            // effective-system selection (not just the label) is pinned.
            subject.polar_house_fallbacks.push(PolarHouseFallback {
                strategy: "substitute_system".to_owned(),
                requested_house_system_identifier: "P".to_owned(),
                requested_house_system_name: Some("Placidus".to_owned()),
                used_house_system_identifier: "K".to_owned(),
                used_house_system_name: Some("Koch".to_owned()),
                latitude: 78.22,
                used_latitude: 78.22,
                threshold: None,
                obliquity: None,
                affects: vec!["house_cusps".to_owned()],
                message: "polar fallback".to_owned(),
            });
            assert_eq!(
                subject.effective_house_system(),
                HouseSystem::Koch,
                "{name}: effective system"
            );
        }
        let actual = describe_chart(
            payload["title"].as_str().unwrap(),
            &subject,
            payload["points"].as_u64().unwrap() as usize,
            payload["aspects"].as_u64().unwrap() as usize,
            &labels,
        );
        if name == "description-broken-pattern" {
            // The broken pack pattern is the fallback arm, not the
            // translator: prove the translator still resolves its own key.
            assert_eq!(
                labels.translate("chart_contents", "{points} points, {aspects} aspects"),
                "{points"
            );
        }
        assert_eq!(actual, expected, "{name} description");
    }
    assert_eq!(seen, 6, "expected 6 description cases");
}
