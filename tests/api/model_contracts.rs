//! Typed model projections, effective fields and ordered lookups.

use super::{SyntheticBackend, input, subjects};
use kerykeion_core::foundation::enums::ZodiacType;
use kerykeion_core::foundation::models::house_defaults::{
    effective, effective_text, first_matching, matching_index,
};
use kerykeion_core::foundation::models::star_lookup::find_index;
use kerykeion_core::foundation::models::{DatedMetadata, LunarPhase, LunarPhaseFields};
use kerykeion_core::foundation::points::AstrologicalPoint;
use kerykeion_core::foundation::systems::{HouseSystem, Perspective, SiderealMode};
use kerykeion_core::subjects::subject::{BirthData, create_subject};
use serde_json::json;
use std::cell::{Cell, RefCell};

#[test]
fn typed_point_names_and_fixed_star_indexes_have_separate_vocabularies() {
    let (subject, _) = subjects();
    let sun = subject.sun.unwrap();
    assert_eq!(sun.point_name(), Some(AstrologicalPoint::Sun));
    assert_eq!(subject.first_house.point_name(), None);
    let mut catalog = sun;
    catalog.name = "Alpha-Centauri".into();
    assert_eq!(catalog.point_name(), None);

    let names = ["Regulus", " Alpha-Centauri ", "alpha centauri", "A--B", ""];
    assert_eq!(find_index(" ALPHA_CENTAURI ", names), Some(1));
    assert_eq!(find_index("A__B", names), Some(3));
    assert_eq!(find_index("A_B", names), None);
    assert_eq!(find_index("", names), Some(4));
    let observed = Cell::new(0);
    assert_eq!(
        find_index(
            "alpha-centauri",
            names
                .into_iter()
                .inspect(|_| observed.set(observed.get() + 1))
        ),
        Some(1)
    );
    assert_eq!(observed.get(), 2);
}

#[test]
fn lunar_projection_admits_exact_fields_after_explicit_preparation() {
    let legacy = json!({
        "degrees_between_s_m": 200.0,
        "moon_phase": "1_5.0",
        "moon_emoji": "🌕",
        "moon_phase_name": "Full Moon"
    });
    let missing = serde_json::from_value::<LunarPhaseFields>(legacy.clone())
        .err()
        .unwrap();
    assert!(missing.to_string().contains("missing field `major_phase`"));

    let prepared = LunarPhase::prepare_model_document(legacy).unwrap();
    let fields: LunarPhaseFields = serde_json::from_value(prepared.clone()).unwrap();
    let projected = LunarPhase::from(fields);
    assert_eq!(projected.degrees_between_s_m.to_bits(), 200.0_f64.to_bits());
    assert_eq!(projected.moon_phase, 15);
    assert_eq!(
        serde_json::to_value(projected).unwrap(),
        json!({
            "degrees_between_s_m": 200.0,
            "moon_phase": 15,
            "moon_emoji": "🌕",
            "moon_phase_name": "Full Moon",
            "major_phase": "Full Moon",
            "stage": "waning"
        })
    );

    let mut invalid = prepared;
    invalid["stage"] = serde_json::Value::Null;
    let error = serde_json::from_value::<LunarPhaseFields>(invalid)
        .err()
        .unwrap();
    assert!(error.to_string().contains("invalid type: null"));
}

#[test]
fn subject_keeps_requested_configuration_when_its_metadata_owner_changes() {
    let backend = SyntheticBackend::default();
    let original = create_subject(
        &backend,
        &BirthData {
            zodiac_type: ZodiacType::Sidereal,
            sidereal_mode: Some(SiderealMode::User),
            custom_ayanamsa_t0: Some(2_451_545.0),
            custom_ayanamsa_ayan_t0: Some(-2.25),
            houses_system: HouseSystem::Porphyry,
            perspective_type: Perspective::TrueGeocentric,
            ..input()
        },
    )
    .unwrap();
    assert_eq!(
        original.custom_ayanamsa_ayan_t0.unwrap().to_bits(),
        (-2.25_f64).to_bits()
    );
    assert_eq!(original.houses_system_identifier, HouseSystem::Porphyry);
    assert_eq!(original.houses_system_name, "Porphyry");
    assert_eq!(original.perspective_type, Perspective::TrueGeocentric);

    let expected = original.clone();
    let owned_name = original.name.as_ptr();
    let position_name = original.sun.as_ref().unwrap().name.as_ptr();
    let original_calls = backend.calls.get();
    let conversions = Cell::new(0);
    let changed = original.map_metadata(|metadata: DatedMetadata| {
        conversions.set(conversions.get() + 1);
        assert_eq!(metadata, expected.metadata);
        (metadata, 42_u8)
    });
    assert_eq!(conversions.get(), 1);
    assert_eq!(changed.metadata.1, 42);
    assert_eq!(changed.name.as_ptr(), owned_name);
    assert_eq!(changed.sun.as_ref().unwrap().name.as_ptr(), position_name);
    assert_eq!(backend.calls.get(), original_calls);
    assert_eq!(changed.map_metadata(|(metadata, _)| metadata), expected);
}

#[test]
fn house_policy_returns_first_match_and_reads_only_the_selected_effective_field() {
    let identifiers = ["G".to_owned(), "P".to_owned(), "P".to_owned()];
    assert_eq!(matching_index(&identifiers, "P"), Some(1));
    assert_eq!(matching_index(&identifiers, "p"), None);
    assert_eq!(matching_index(&identifiers, ""), None);
    assert_eq!(effective_text(Some("declared use")), Some("declared use"));
    assert_eq!(effective_text(Some(" ")), Some(" "));
    assert_eq!(effective_text(Some("")), None);
    assert_eq!(effective_text(None), None);

    let seen = RefCell::new(Vec::new());
    let records = [Ok(10), Ok(20), Err("unread later value")];
    assert_eq!(
        first_matching(records, |row| {
            seen.borrow_mut().push(*row);
            Ok(*row == 20)
        }),
        Ok(Some(20))
    );
    assert_eq!(seen.into_inner(), [10, 20]);
    assert_eq!(
        first_matching([Ok(10), Ok(20)], |_| Err("predicate stopped")),
        Err("predicate stopped")
    );

    let seen = RefCell::new(Vec::new());
    let selected = effective(
        true,
        || {
            seen.borrow_mut().push("truth");
            Ok::<_, &str>(true)
        },
        || {
            seen.borrow_mut().push("selected");
            Ok("selected")
        },
        || panic!("selected value bypasses request field"),
    );
    assert_eq!(selected, Ok("selected"));
    assert_eq!(seen.into_inner(), ["truth", "selected"]);
    assert_eq!(
        effective(
            false,
            || panic!("absent record bypasses truth"),
            || panic!("absent record bypasses selected field"),
            || Ok::<_, &str>("requested")
        ),
        Ok("requested")
    );
    assert_eq!(
        effective(
            true,
            || Err("truth stopped"),
            || panic!("truth failure prevents selected read"),
            || panic!("truth failure prevents requested read")
        ),
        Err::<&str, _>("truth stopped")
    );
}
