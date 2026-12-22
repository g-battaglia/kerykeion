//! Direct consumer assertions for predictive helpers and borrowed presentation fields.

use kerykeion_core::analysis::aspects::{ActiveAspectConfig, Aspect, AspectMovement};
use kerykeion_core::analysis::midpoints::{
    MidpointSettings, active_with_settings, build_midpoint_aspect_settings,
};
use kerykeion_core::analysis::receptions::{
    MutualReceptionsFactory, ReceptionType, classical_planets,
};
use kerykeion_core::configuration::translations::{
    ChartLanguage, ParseLanguageError, TranslationTree, captured_translation,
    load_captured_languages,
};
use kerykeion_core::foundation::angles::point_from_degree;
use kerykeion_core::foundation::enums::HouseName;
use kerykeion_core::foundation::points::PointType;
use kerykeion_core::rendering::spreading::isotonic_blocks;
use kerykeion_core::subjects::chart_data::ChartType;
use kerykeion_core::subjects::context::{
    ChartContext, ChartSubject, ContextDateTime, ContextDuration, MoonContext, SunContext,
    moon_fields_to_context, stored_distribution_to_context,
};
use kerykeion_core::techniques::predictive::{
    calendar_components_with, gather_active_points, gather_active_points_with_settings,
    is_iso_date_candidate,
};
use kerykeion_core::techniques::progressions::ProgressionCalendar;
use kerykeion_core::techniques::zodiacal_releasing::{Lot, lot_degree};
use kerykeion_core::{KerykeionError, Result};
use std::cell::RefCell;

#[test]
fn chart_context_preserves_supplied_aspects_and_active_configuration_order() {
    let (subject, _) = super::subjects();
    let aspects = ["first", "second"].map(|name| Aspect {
        p1_name: "Sun".into(),
        p1_owner: subject.name.clone(),
        p1_abs_pos: 10.0,
        p2_name: "Moon".into(),
        p2_owner: subject.name.clone(),
        p2_abs_pos: 45.0,
        aspect: name.into(),
        orbit: 1.25,
        aspect_degrees: 36,
        diff: 35.0,
        p1: 0,
        p2: 1,
        p1_speed: 1.0,
        p2_speed: 12.0,
        aspect_movement: AspectMovement::Applying,
    });
    let configurations = [
        ActiveAspectConfig {
            name: "square".into(),
            orb: 6.0,
        },
        ActiveAspectConfig {
            name: "".into(),
            orb: 10.5,
        },
        ActiveAspectConfig {
            name: "conjunction".into(),
            orb: 5.5,
        },
    ];
    let fields = ChartContext {
        chart_type: ChartType::Natal,
        aspects: &aspects,
        element_percentages: [0; 4],
        quality_percentages: [0; 3],
        active_points: &[],
        active_aspects: &configurations,
    };
    let xml = fields.render_single(ChartSubject::Subject(&subject));
    assert!(xml.contains("<aspects count=\"2\">"));
    let first = xml.find("<aspect type=\"first\"").unwrap();
    let second = xml.find("<aspect type=\"second\"").unwrap();
    assert!(first < second);
    assert!(xml[first..second].contains("orb=\"1.25\" angle=\"36\" movement=\"applying\""));
    assert!(xml.contains("<active_aspects>square (6.0), conjunction (5.5)</active_aspects>"));

    let empty = ChartContext {
        aspects: &[],
        ..fields
    }
    .render_single(ChartSubject::Subject(&subject));
    assert!(!empty.contains("<aspects"));
    assert!(empty.contains("<active_aspects>square (6.0), conjunction (5.5)</active_aspects>"));
}

#[test]
fn context_reads_supplied_sunset_and_large_stored_percentages_verbatim() {
    let moon = serde_json::from_value(serde_json::json!({})).unwrap();
    let offset = ContextDuration::from_components(0, 3661, 0).unwrap();
    let sunset = ContextDateTime::from_components(
        kerykeion_core::subjects::context::ContextCivilLabel {
            year: 2024,
            month: 6,
            day: 1,
            hour: 20,
            minute: 31,
            second: 9,
            microsecond: 1200,
        },
        offset,
    )
    .unwrap();
    let sun = SunContext {
        sunrise: None,
        sunset: Some(sunset),
        solar_noon: None,
        day_length: None,
        position: None,
        next_solar_eclipse: None,
    };
    let view = MoonContext {
        timestamp: 0,
        datestamp: "caller date",
        sun: Some(sun),
        moon: &moon,
        location: None,
    };
    assert!(
        moon_fields_to_context(view)
            .contains("<sunset>2024-06-01T20:31:09.001200+01:01:01</sunset>")
    );
    let absent = MoonContext {
        sun: Some(SunContext {
            sunset: None,
            ..sun
        }),
        ..view
    };
    assert!(!moon_fields_to_context(absent).contains("<sunset>"));

    let distribution = kerykeion_core::foundation::json::decode(
        r#"{
        "water": 100.0, "fire": 0.0, "air": 0.0, "earth": 0.0,
        "water_percentage": 10, "fire_percentage": 9223372036854775807,
        "air_percentage": 3, "earth_percentage": -2
    }"#,
    )
    .unwrap();
    assert_eq!(
        stored_distribution_to_context("ElementDistributionModel", &distribution).unwrap(),
        "<element_distribution fire=\"9223372036854775807%\" earth=\"-2%\" air=\"3%\" water=\"10%\" />"
    );
    assert!(stored_distribution_to_context("QualityDistributionModel", &distribution).is_err());
    let outside = kerykeion_core::foundation::json::decode(
        r#"{"water":100.0,"fire":0.0,"air":0.0,"earth":0.0,"water_percentage":10,
            "fire_percentage":9223372036854775808,"air_percentage":3,"earth_percentage":-2}"#,
    )
    .unwrap();
    assert_eq!(
        stored_distribution_to_context("ElementDistributionModel", &outside)
            .unwrap_err()
            .to_string(),
        "model integer outside native i64 capacity"
    );
}

#[test]
fn captured_translation_distinguishes_falsy_overrides_and_successful_falsy_leaves() {
    fn key(text: &str) -> Vec<u32> {
        text.chars().map(u32::from).collect()
    }
    let error: ParseLanguageError = "it".parse::<ChartLanguage>().unwrap_err();
    assert_eq!(error.to_string(), "unknown chart language: \"it\"");
    assert_eq!("IT".parse::<ChartLanguage>(), Ok(ChartLanguage::It));
    let empty = TranslationTree::empty();
    assert_eq!(
        empty,
        TranslationTree::Mapping {
            id: None,
            entries: vec![]
        }
    );
    assert_eq!(empty.original(), None);
    let falsy = TranslationTree::Leaf {
        id: 7,
        null: false,
        truth: false,
    };
    let table = TranslationTree::Mapping {
        id: Some(1),
        entries: vec![(
            key("EN"),
            TranslationTree::Mapping {
                id: Some(2),
                entries: vec![(key("label"), falsy.clone())],
            },
        )],
    };
    assert_eq!(
        load_captured_languages(&table, Some(&falsy)).unwrap(),
        table
    );
    assert_eq!(
        load_captured_languages(&table, Some(&empty)).unwrap(),
        table
    );
    let truthy = TranslationTree::Leaf {
        id: 7,
        null: false,
        truth: true,
    };
    assert!(load_captured_languages(&table, Some(&truthy)).is_err());
    assert_eq!(
        captured_translation(&table, &key("label"), None, None, None),
        Some(7)
    );
}

struct CalendarProbe {
    calls: RefCell<Vec<(f64, bool)>>,
    refuse_carry: bool,
}

impl ProgressionCalendar for CalendarProbe {
    fn julday(&self, _: i32, _: u8, _: u8, _: f64, _: bool) -> Result<f64> {
        panic!("predictive carry should add half a second to the supplied JD")
    }

    fn revjul(&self, jd: f64, gregorian: bool) -> Result<(i32, u8, u8, f64)> {
        let mut calls = self.calls.borrow_mut();
        calls.push((jd, gregorian));
        match (calls.len(), self.refuse_carry) {
            (1, _) => Ok((2024, 12, 31, 23.9999)),
            (2, false) => Ok((2025, 1, 1, 12.0)),
            (2, true) => Err(KerykeionError::BackendFailure(
                "calendar carry refused".into(),
            )),
            _ => panic!("unexpected calendar retry"),
        }
    }
}

#[test]
fn predictive_calendar_carries_midnight_through_the_same_service() {
    let jd = 2_460_676.5;
    let shifted = jd + 0.5 / 86_400.0;
    for (gregorian, refusal) in [(false, false), (true, true)] {
        let calendar = CalendarProbe {
            calls: RefCell::default(),
            refuse_carry: refusal,
        };
        let result = calendar_components_with(&calendar, jd, gregorian);
        if refusal {
            assert!(
                matches!(result, Err(KerykeionError::BackendFailure(message))
                if message == "calendar carry refused")
            );
        } else {
            assert_eq!(result.unwrap(), (2025, 1, 1, 0, 0, 0));
        }
        assert_eq!(
            calendar.calls.into_inner(),
            [(jd, gregorian), (shifted, gregorian)]
        );
    }
    assert!(is_iso_date_candidate(Some("2024-02-29")));
    assert!(!is_iso_date_candidate(Some("2023-02-29")));
    assert!(!is_iso_date_candidate(Some("2024-02-29T00:00:00")));
    assert!(!is_iso_date_candidate(None));
}

#[test]
fn predictive_point_selection_respects_explicit_empty_and_custom_default_order() {
    let (mut subject, _) = super::subjects();
    subject.mars = None;
    let moon = subject.moon.as_ref().unwrap().abs_pos;
    let sun = subject.sun.as_ref().unwrap().abs_pos;
    let selection = ["moon", "Mars", "MOON", "SUN"].map(str::to_owned);
    let expected = [("Moon".to_owned(), moon), ("Sun".to_owned(), sun)];
    assert_eq!(gather_active_points(&subject, Some(&selection)), expected);
    assert!(gather_active_points(&subject, Some(&[])).is_empty());
    let defaults = ["Sun", "Unknown", "Moon", "sun"].map(str::to_owned);
    assert_eq!(
        gather_active_points_with_settings(&subject, Some(&selection), &defaults),
        expected
    );
    assert!(gather_active_points_with_settings(&subject, Some(&[]), &defaults).is_empty());
    assert_eq!(
        gather_active_points_with_settings(&subject, None, &defaults),
        [("Sun".into(), sun), ("Moon".into(), moon)]
    );
}

#[test]
fn midpoint_options_preserve_all_aspect_filters_and_selected_house_fields() {
    let defaults = build_midpoint_aspect_settings(1.25, None).unwrap();
    assert_eq!(defaults.len(), 11);
    assert!(defaults.iter().all(|row| row.orb == 1.25));
    let filter = ["opposition", "unknown", "conjunction"].map(str::to_owned);
    let filtered = build_midpoint_aspect_settings(2.25, Some(&filter)).unwrap();
    assert_eq!(
        filtered
            .iter()
            .map(|row| (row.name.as_str(), row.orb))
            .collect::<Vec<_>>(),
        [("conjunction", 2.25), ("opposition", 2.25)]
    );
    assert!(build_midpoint_aspect_settings(f64::NAN, None).is_err());

    let (subject, _) = super::subjects();
    let pair = ["Sun_Moon".into()];
    let settings = MidpointSettings::default();
    let with_houses = active_with_settings(&subject, &pair, &settings, &|_| Ok(())).unwrap();
    assert_eq!(with_houses[0].house, Some(HouseName::FourthHouse));
    let settings = MidpointSettings {
        house_fields: Vec::new(),
        ..settings
    };
    let without_houses = active_with_settings(&subject, &pair, &settings, &|_| Ok(())).unwrap();
    assert_eq!(
        (&without_houses[0].name, without_houses[0].abs_pos),
        (&with_houses[0].name, with_houses[0].abs_pos)
    );
    assert_eq!(without_houses[0].house, None);
}

#[test]
fn reception_selection_keeps_borrowed_planets_and_requested_pair_order() {
    let (mut subject, _) = super::subjects();
    let point =
        |name, degree| point_from_degree(degree, name, PointType::AstrologicalPoint).unwrap();
    subject.sun = Some(point("Sun", 95.0));
    subject.moon = Some(point("Moon", 125.0));
    subject.mercury = None;
    subject.mars = Some(point("Mars", 5.0));
    let planets = classical_planets(&subject);
    assert_eq!(
        planets
            .iter()
            .map(|point| point.name.as_str())
            .collect::<Vec<_>>(),
        ["Sun", "Moon", "Mars"]
    );
    assert!(std::ptr::eq(planets[1], subject.moon.as_ref().unwrap()));
    let fields = ["moon", "mercury", "sun"].map(str::to_owned);
    let allowed = ["Apparent Geocentric".to_owned()];
    let pair = MutualReceptionsFactory::with_settings(&subject, &fields, &allowed).unwrap();
    assert_eq!(pair.receptions.len(), 1);
    let reception = &pair.receptions[0];
    assert_eq!(
        (
            reception.first_planet.as_str(),
            reception.second_planet.as_str()
        ),
        ("Moon", "Sun")
    );
    assert_eq!(reception.reception_type, ReceptionType::Domicile);
    assert_eq!(reception.reception_type.as_str(), "domicile");
    assert_eq!(ReceptionType::Exaltation.as_str(), "exaltation");
    assert!(MutualReceptionsFactory::with_settings(&subject, &fields, &[]).is_err());
}

#[test]
fn isotonic_blocks_keep_equal_neighbors_unmerged() {
    assert_eq!(
        isotonic_blocks(&[3.0, 1.0, 2.0]).unwrap(),
        [(2.0, 2), (2.0, 1)]
    );
    assert_eq!(
        isotonic_blocks(&[1.0, 2.0, 3.0]).unwrap(),
        [(1.0, 1), (2.0, 1), (3.0, 1)]
    );
    assert!(isotonic_blocks(&[]).unwrap().is_empty());
}

#[test]
fn releasing_lot_uses_stored_fortune_and_the_opposite_sect_formulas() {
    let (mut subject, _) = super::subjects();
    let point =
        |name, degree| point_from_degree(degree, name, PointType::AstrologicalPoint).unwrap();
    subject.ascendant = Some(point("Ascendant", 355.0));
    subject.sun = Some(point("Sun", 10.0));
    subject.moon = Some(point("Moon", 50.0));
    subject.pars_fortunae = None;
    assert_eq!(
        (Lot::Fortune.as_str(), Lot::Spirit.as_str()),
        ("fortune", "spirit")
    );
    subject.is_diurnal = Some(true);
    assert_eq!(lot_degree(&subject, Lot::Fortune), Some(35.0));
    assert_eq!(lot_degree(&subject, Lot::Spirit), Some(315.0));
    subject.is_diurnal = Some(false);
    assert_eq!(lot_degree(&subject, Lot::Fortune), Some(315.0));
    assert_eq!(lot_degree(&subject, Lot::Spirit), Some(35.0));
    subject.moon = None;
    assert_eq!(lot_degree(&subject, Lot::Fortune), None);
    assert_eq!(lot_degree(&subject, Lot::Spirit), None);
    subject.pars_fortunae = Some(point("Pars_Fortunae", 123.0));
    assert_eq!(lot_degree(&subject, Lot::Fortune), Some(123.0));
}
