//! Public settings fields and renderer rows over deterministic inputs.

use kerykeion_core::analysis::relationship::{RelationshipScore, RelationshipScoreDescription};
use kerykeion_core::configuration::chart_settings::{ChartTemplate, DynamicSettingKind};
use kerykeion_core::configuration::translations::{ChartLanguage, Translator};
use kerykeion_core::foundation::angles::calculate_moon_phase;
use kerykeion_core::foundation::enums::ZodiacType;
use kerykeion_core::foundation::models::PolarHouseFallback;
use kerykeion_core::foundation::systems::{HouseSystem, Perspective, SiderealMode};
use kerykeion_core::rendering::aspect_grids::AspectListError;
use kerykeion_core::rendering::info_rows::{
    DiurnalWheel, InfoOptions, SiderealNameLookup, SiderealNameRowPrefix, diurnality_info,
    domification_info, dual_diurnality_info, fit_house_row, format_location_string_signed,
    houses_system_info, lunar_phase_info_line, marks_a_polar_fallback, perspective_info,
    refit_perspective_to_landing, relationship_score_info, translated_house_system,
    translated_house_systems, zodiac_info_with_name_lookup, zodiac_info_with_subjects,
    zodiac_row_carries_an_ayanamsa,
};
use kerykeion_core::{ChartDataFactory, ChartDrawer};
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};

fn required_template_fields() -> Map<String, Value> {
    // Required fragments unrelated to the optional color slots under test.
    let mut fields = Map::new();
    for key in [
        "transitRing",
        "degreeRing",
        "background_circle",
        "first_circle",
        "second_circle",
        "third_circle",
        "makeAspects",
        "makeAspectGrid",
        "makeDoubleChartAspectList",
        "makeHouseComparisonGrid",
        "full_wheel_transform",
        "viewbox",
        "stringTitle",
        "top_left_0",
        "bottom_left_0",
        "bottom_left_1",
        "bottom_left_2",
        "bottom_left_3",
        "bottom_left_4",
        "bottom_left_5",
        "top_left_1",
        "top_left_2",
        "top_left_3",
        "top_left_4",
        "top_left_5",
        "paper_color_0",
        "background_color",
        "makeZodiac",
        "makeHouses",
        "makePlanets",
        "makeMainPlanetGrid",
        "makeSecondaryPlanetGrid",
        "makeMainHousesGrid",
        "makeSecondaryHousesGrid",
        "color_style_tag",
        "elements_string",
        "fire_string",
        "earth_string",
        "air_string",
        "water_string",
        "qualities_string",
        "cardinal_string",
        "fixed_string",
        "mutable_string",
        "makeLunarPhase",
        "chart_font_family",
    ] {
        fields.insert(key.to_owned(), json!(""));
    }
    for slot in 0..42 {
        fields.insert(format!("planets_color_{slot}"), json!("#334455"));
    }
    for slot in 0..12 {
        fields.insert(format!("zodiac_color_{slot}"), json!("#334455"));
    }
    for angle in [0, 30, 45, 60, 72, 90, 120, 135, 144, 150, 180] {
        fields.insert(format!("orb_color_{angle}"), json!("#334455"));
    }
    for key in [
        "houses_and_planets_translate_y",
        "aspect_grid_translate_y",
        "aspect_list_translate_y",
        "title_translate_y",
        "elements_translate_y",
        "qualities_translate_y",
        "lunar_phase_translate_y",
        "bottom_left_translate_y",
        "chart_height",
        "chart_width",
    ] {
        fields.insert(key.to_owned(), json!(0));
    }
    fields
}

fn optional_planet_colors(template: &ChartTemplate) -> [&str; 18] {
    [
        &template.planets_color_43,
        &template.planets_color_44,
        &template.planets_color_45,
        &template.planets_color_46,
        &template.planets_color_47,
        &template.planets_color_48,
        &template.planets_color_49,
        &template.planets_color_50,
        &template.planets_color_51,
        &template.planets_color_52,
        &template.planets_color_53,
        &template.planets_color_54,
        &template.planets_color_55,
        &template.planets_color_56,
        &template.planets_color_57,
        &template.planets_color_58,
        &template.planets_color_59,
        &template.planets_color_60,
    ]
}

#[test]
fn optional_planet_colors_have_independent_default_and_serialized_slots() {
    let mut fields = required_template_fields();
    let defaults: ChartTemplate = serde_json::from_value(fields.clone().into()).unwrap();
    assert_eq!(optional_planet_colors(&defaults), ["#000000"; 18]);

    for slot in 43..=60 {
        fields.insert(
            format!("planets_color_{slot}"),
            json!(format!("#1200{slot}")),
        );
    }
    let supplied: ChartTemplate = serde_json::from_value(fields.into()).unwrap();
    let serialized = serde_json::to_value(&supplied).unwrap();
    for (slot, color) in (43..=60).zip(optional_planet_colors(&supplied)) {
        let expected = format!("#1200{slot}");
        assert_eq!(color, expected);
        assert_eq!(serialized[format!("planets_color_{slot}")], json!(expected));
    }
}

#[test]
fn dynamic_setting_labels_apply_only_their_family_replacements() {
    let fixed = DynamicSettingKind::FixedStar;
    assert_eq!(fixed.label(" Étoile__β "), " Étoile  β ");
    assert_eq!(fixed.label(""), "");
    let midpoint = DynamicSettingKind::Midpoint;
    assert_eq!(midpoint.label("Sun_Moon_Midpoint"), "Sun/Moon");
    assert_eq!(midpoint.label("Sun_Midpoint_Midpoint"), "Sun/Midpoint");
    assert_eq!(midpoint.label("Sun_Moon_midpoint"), "Sun/Moon/midpoint");
    assert_eq!(midpoint.label("Midpoint"), "Midpoint");
    assert_eq!(midpoint.label(""), "");
}

#[test]
fn signed_location_budget_preserves_unicode_prefix_and_comma_treatment() {
    assert_eq!(format_location_string_signed("É 🌙", 3), "É 🌙");
    assert_eq!(format_location_string_signed("É🌙京", -1), "É🌙...");
    assert_eq!(format_location_string_signed("É🌙京", i64::MIN), "...");
    assert_eq!(
        format_location_string_signed("Rome, metropolitan city, Italy", 13),
        "Rome,  Italy"
    );
}

#[test]
fn borrowed_zodiac_row_resolves_names_only_after_visibility_gates() {
    let labels = Translator::new(ChartLanguage::En);
    let (mut first, mut second) = super::subjects();
    let calls = AtomicUsize::new(0);
    let supply_name = |mode, rows: SiderealNameRowPrefix<'_>| {
        calls.fetch_add(1, Ordering::Relaxed);
        assert_eq!(mode, SiderealMode::Lahiri);
        assert_eq!(rows.fields().count(), 0);
        assert_eq!(rows.retained_keys().count(), 0);
        Ok("Catalog <&>".to_owned())
    };
    let lookup: &SiderealNameLookup<'_> = &supply_name;
    first.ayanamsa_value = Some(f64::NAN);
    assert!(!zodiac_row_carries_an_ayanamsa(&first));
    assert_eq!(
        zodiac_info_with_name_lookup((&first).into(), None, true, &labels, Some(lookup)).unwrap(),
        "Zodiac: Tropical"
    );
    first.zodiac_type = ZodiacType::Sidereal;
    first.sidereal_mode = None;
    assert!(zodiac_row_carries_an_ayanamsa(&first));
    assert_eq!(
        zodiac_info_with_name_lookup((&first).into(), None, false, &labels, Some(lookup)).unwrap(),
        "Ayanamsa: "
    );
    assert_eq!(calls.load(Ordering::Relaxed), 0);

    first.sidereal_mode = Some(SiderealMode::Lahiri);
    assert_eq!(
        zodiac_info_with_name_lookup((&first).into(), None, false, &labels, Some(lookup)).unwrap(),
        "Ayanamsa: Catalog <&>"
    );
    assert_eq!(calls.load(Ordering::Relaxed), 1);
    assert_eq!(
        zodiac_info_with_subjects((&first).into(), None, true, &labels),
        Err(AspectListError::Value(
            "cannot convert float NaN to integer"
        ))
    );
    first.ayanamsa_value = Some(23.5);
    second.ayanamsa_value = Some(24.0);
    assert_eq!(
        zodiac_info_with_subjects((&first).into(), Some((&second).into()), true, &labels).unwrap(),
        "Ayanamsa: Lahiri"
    );
    second.ayanamsa_value = Some(23.5);
    let same =
        zodiac_info_with_subjects((&first).into(), Some((&second).into()), true, &labels).unwrap();
    assert!(same.starts_with("Ayanamsa: Lahiri (23°30"), "{same}");
    assert!(same.ends_with(')'), "{same}");

    let fail = |_, _: SiderealNameRowPrefix<'_>| Err(AspectListError::Value("catalog absent"));
    assert_eq!(
        zodiac_info_with_name_lookup((&first).into(), None, false, &labels, Some(&fail)),
        Err(AspectListError::Value("catalog absent"))
    );
}

#[test]
fn progression_name_service_receives_ordered_raw_rows_and_rewritten_key() {
    let (mut first, mut second) = super::subjects();
    first.metadata.city = "Rome <&>".into();
    second.metadata.city = "Paris <&>".into();
    for subject in [&mut first, &mut second] {
        subject.zodiac_type = ZodiacType::Sidereal;
        subject.sidereal_mode = Some(SiderealMode::Lahiri);
        subject.ayanamsa_value = Some(23.5);
    }
    let progression = ChartDataFactory::new()
        .progression(&first, &second)
        .unwrap();
    let calls = AtomicUsize::new(0);
    let supply_name = |mode, prefix: SiderealNameRowPrefix<'_>| {
        calls.fetch_add(1, Ordering::Relaxed);
        assert_eq!(mode, SiderealMode::Lahiri);
        let entries: Vec<_> = prefix.fields().collect();
        assert_eq!(
            entries.iter().map(|(key, _)| *key).collect::<Vec<_>>(),
            [
                "top_left_0",
                "top_left_1",
                "top_left_2",
                "top_left_3",
                "top_left_4",
                "top_left_5",
                "bottom_left_0",
            ]
        );
        assert!(entries[0].1.starts_with("Natal: "));
        assert!(entries[1].1.starts_with("Rome <&>, "));
        assert!(entries[3].1.starts_with("Transit: "));
        assert!(entries[4].1.starts_with("Paris <&>, "));
        assert_eq!(entries[6].1, "");
        assert_eq!(
            prefix.retained_keys().collect::<Vec<_>>(),
            [
                "top_left_0",
                "top_left_1",
                "top_left_2",
                "top_left_4",
                "top_left_5",
                "bottom_left_0",
            ]
        );
        Ok("Catalog <&>".to_owned())
    };
    let lookup: &SiderealNameLookup<'_> = &supply_name;
    let mut rows = HashMap::new();
    ChartDrawer::new(&progression)
        .unwrap()
        .with_sidereal_name_lookup(lookup)
        .set_renderer_info_rows(&mut rows)
        .unwrap();
    assert_eq!(calls.load(Ordering::Relaxed), 1);
    assert!(rows["top_left_3"].starts_with("Progression: "));
    assert_eq!(rows["bottom_left_1"], "Ayanamsa: Catalog <&>");
}

#[test]
fn house_rows_use_effective_system_notes_and_marked_only_fitting() {
    let labels = Translator::new(ChartLanguage::En);
    let (mut first, mut second) = super::subjects();
    first.houses_system_identifier = HouseSystem::Placidus;
    first.houses_system_name = "Placidus".into();
    second.houses_system_identifier = HouseSystem::Porphyry;
    second.houses_system_name = "Porphyry".into();
    let mut fallback = PolarHouseFallback {
        strategy: "substitute_system".into(),
        requested_house_system_identifier: "K".into(),
        requested_house_system_name: Some("Koch".into()),
        used_house_system_identifier: "O".into(),
        used_house_system_name: Some("Porphyry".into()),
        latitude: 72.0,
        used_latitude: 72.0,
        threshold: None,
        obliquity: None,
        affects: vec!["house_cusps".into()],
        message: "supplied polar fallback".into(),
    };
    first.polar_house_fallbacks = vec![fallback.clone()];
    assert!(!marks_a_polar_fallback(&first, None, true));
    assert_eq!(
        translated_house_system(&first, false, true, &labels),
        "Placidus"
    );

    fallback.requested_house_system_identifier = "P".into();
    fallback.requested_house_system_name = Some("Placidus".into());
    first.polar_house_fallbacks.push(fallback);
    assert!(marks_a_polar_fallback(&first, None, true));
    assert!(marks_a_polar_fallback(&second, Some(&first), true));
    assert!(!marks_a_polar_fallback(&first, Some(&second), false));
    assert_eq!(
        translated_house_system(&first, false, true, &labels),
        "Porphyry* (polar fallback)"
    );
    assert_eq!(
        translated_house_system(&first, true, true, &labels),
        "Porphyry*"
    );
    assert_eq!(
        translated_house_systems(&first, Some(&second), true, true, &labels),
        "Porphyry* / Porphyry"
    );
    assert_eq!(
        translated_house_systems(&first, Some(&second), false, false, &labels),
        "Porphyry"
    );

    let long = "W".repeat(200);
    let fit = |verbose: &str, terse: &str, show| {
        fit_house_row(verbose.into(), terse.into(), &first, Some(&second), show, 1).unwrap()
    };
    assert_eq!(fit(&long, "T*", false), long);
    assert_eq!(fit("V*", "T*", true), "V*");
    assert_eq!(fit(&long, "T*", true), "T*");
    let truncated = fit(&long, &long, true);
    assert!(truncated.ends_with('…') && truncated.chars().count() < long.len());
    assert!(truncated.trim_end_matches('…').chars().all(|ch| ch == 'W'));

    let plain = InfoOptions::default();
    let marked = InfoOptions {
        show_polar_fallback_note: true,
        ..plain
    };
    assert_eq!(
        domification_info(&first, Some(&second), &plain, 1, &labels).unwrap(),
        "Domification: Porphyry"
    );
    assert_eq!(
        domification_info(&first, None, &marked, 1, &labels).unwrap(),
        "Domification: Porphyry*"
    );
    assert_eq!(
        houses_system_info(&first, Some(&second), &plain, 1, &labels).unwrap(),
        "Porphyry Houses"
    );
    let marked_houses = houses_system_info(&first, None, &marked, 1, &labels).unwrap();
    assert!(marked_houses.starts_with("Porphyry*"), "{marked_houses}");
    assert!(marked_houses.ends_with(" Houses"), "{marked_houses}");
}

#[test]
fn perspective_refits_only_for_empty_lower_slots() {
    let labels = Translator::with_pack(
        ChartLanguage::En,
        &json!({"apparent_geocentric": "W".repeat(100)}),
    )
    .unwrap();
    let perspective = Perspective::ApparentGeocentric;
    let written = perspective_info(perspective, Some(3), 0.0, &labels).unwrap();
    let landing = perspective_info(perspective, Some(4), 0.0, &labels).unwrap();
    assert_ne!(written, landing);
    let mut rows = [
        "A".into(),
        "B".into(),
        "C".into(),
        written,
        " ".into(),
        "".into(),
    ];
    let mut expected = rows.clone();
    expected[3] = landing;
    refit_perspective_to_landing(&mut rows, perspective, 3, 0.0, &labels).unwrap();
    assert_eq!(rows, expected);
    rows[5] = "phase".into();
    rows[3] = "existing".into();
    let original = rows.clone();
    refit_perspective_to_landing(&mut rows, perspective, 3, 0.0, &labels).unwrap();
    assert_eq!(rows, original);
}

#[test]
fn lunar_and_sect_rows_preserve_optional_subject_metadata() {
    let labels = Translator::new(ChartLanguage::En);
    let (mut subject, _) = super::subjects();
    subject.lunar_phase = None;
    assert_eq!(
        lunar_phase_info_line(&subject, "Natal ", &labels).unwrap(),
        ""
    );
    subject.lunar_phase = Some(calculate_moon_phase(180.0, 0.0));
    assert_eq!(
        lunar_phase_info_line(&subject, "Natal ", &labels).unwrap(),
        "Natal Lunar phase: Full Moon"
    );
    subject.perspective_type = Perspective::ApparentGeocentric;
    subject.is_diurnal = Some(true);
    assert_eq!(
        diurnality_info(&subject, true, &labels),
        "Diurnality: Diurnal"
    );
    assert_eq!(diurnality_info(&subject, false, &labels), "");
    subject.is_diurnal = Some(false);
    assert_eq!(
        diurnality_info(&subject, true, &labels),
        "Diurnality: Nocturnal"
    );
    subject.is_diurnal = None;
    assert_eq!(diurnality_info(&subject, true, &labels), "");
    subject.is_diurnal = Some(true);
    subject.perspective_type = Perspective::Heliocentric;
    assert_eq!(diurnality_info(&subject, true, &labels), "");
}

#[test]
fn dual_sect_line_checks_directed_instants_and_visible_owners() {
    let labels = Translator::new(ChartLanguage::En);
    let options = InfoOptions::default();
    let epoch = "2000-01-01T00:00:00+00:00";
    let first = DiurnalWheel {
        perspective: Perspective::ApparentGeocentric,
        is_diurnal: Some(false),
        wheel_name: "A".into(),
        utc_datetime: epoch,
    };
    let second = DiurnalWheel {
        is_diurnal: Some(true),
        wheel_name: "B".into(),
        ..first.clone()
    };
    let render = |second, directed| {
        dual_diurnality_info(
            Some(first.clone()),
            Some(second),
            directed,
            5,
            &options,
            &labels,
        )
        .unwrap()
    };
    assert_eq!(render(second.clone(), false), "A Nocturnal · B Diurnal");
    assert_eq!(render(second.clone(), true), "");
    assert_eq!(
        render(
            DiurnalWheel {
                utc_datetime: "2000-01-02T00:00:00+00:00",
                ..second.clone()
            },
            true
        ),
        "A Nocturnal · B Diurnal"
    );
    assert_eq!(
        render(
            DiurnalWheel {
                wheel_name: " ".into(),
                ..second.clone()
            },
            false
        ),
        ""
    );
    assert_eq!(
        render(
            DiurnalWheel {
                is_diurnal: None,
                ..second
            },
            false
        ),
        "A Nocturnal"
    );
}

#[test]
fn relationship_score_rows_display_only_an_admitted_visible_score() {
    let labels = Translator::new(ChartLanguage::En);
    let score = RelationshipScore {
        score_value: 12,
        score_description: RelationshipScoreDescription::Important,
        is_destiny_sign: false,
        aspects: vec![],
        score_breakdown: vec![],
        subjects: vec![],
        v2: None,
    };
    let absent = (String::new(), String::new());
    assert_eq!(
        relationship_score_info(false, Some(&score), &labels).unwrap(),
        absent
    );
    assert_eq!(
        relationship_score_info(true, None, &labels).unwrap(),
        absent
    );
    assert_eq!(
        relationship_score_info(true, Some(&score), &labels).unwrap(),
        ("Relationship Score: 12".into(), "Important".into())
    );
}
