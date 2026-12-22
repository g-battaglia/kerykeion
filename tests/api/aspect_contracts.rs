//! Public aspect selection, frame and ordered orb contracts.

use std::cell::RefCell;
use std::collections::HashMap;

use kerykeion_core::KerykeionError;
use kerykeion_core::analysis::aspects::{
    AspectDiagnosticArguments, AspectDiagnosticLevel, AspectFrame, AspectPointField, AspectSetting,
    OrbAdjustmentStrategy, PointOrbAdjustment, all_active_aspects, aspect_input_fields,
    default_natal_point_orb_adjustments, get_aspect_from_two_points, lookup_aspect_point_id,
    lookup_point_adjustment, orb_adjustments, planet_id, require_same_frame_values,
    resolve_pair_orb_adjustments_for_aspects, select_active_aspect_points,
    validate_point_orb_adjustments,
};
use kerykeion_core::configuration::chart_settings::CelestialPointSetting;
use kerykeion_core::foundation::enums::{HouseName, ZodiacType};
use kerykeion_core::foundation::models::Subject;
use kerykeion_core::foundation::points::AstrologicalPoint;
use kerykeion_core::foundation::systems::{Perspective, SiderealMode};

#[test]
fn ordered_orb_lookup_retains_keys_missingness_and_pair_side() {
    let entries = vec![
        ("*".into(), -0.0),
        ("square".to_owned(), 2.0),
        ("square".to_owned(), 3.0),
    ];
    let table = HashMap::from([
        (
            "Sun".into(),
            PointOrbAdjustment::OrderedPerAspect(entries.clone()),
        ),
        ("Moon".into(), PointOrbAdjustment::Scalar(2.0)),
    ]);
    let PointOrbAdjustment::OrderedPerAspect(retained) = &table["Sun"] else {
        panic!("expected ordered per-aspect entries");
    };
    assert_eq!(retained, &entries);
    assert_eq!(
        orb_adjustments::lookup_ordered_index(retained, Some("square")),
        Some(1)
    );
    assert_eq!(
        orb_adjustments::lookup_ordered_index(retained, Some("trine")),
        Some(0)
    );
    assert_eq!(
        orb_adjustments::lookup_ordered_index(&retained[1..], None),
        None
    );
    assert_eq!(
        orb_adjustments::lookup(table.get("Sun"), Some("square")),
        Some(2.0)
    );
    assert_eq!(
        orb_adjustments::lookup(table.get("Sun"), None)
            .unwrap()
            .to_bits(),
        (-0.0_f64).to_bits()
    );
    assert_eq!(
        lookup_point_adjustment(table.get("Sun"), Some("trine"))
            .unwrap()
            .to_bits(),
        (-0.0_f64).to_bits()
    );
    assert_eq!(
        lookup_point_adjustment(table.get("Mars"), Some("square")),
        None
    );

    let resolve = |first, second, strategy, aspect| {
        orb_adjustments::resolve_projection(first, second, Some(&table), strategy, Some(aspect))
            .unwrap()
    };
    let orb_adjustments::OrbResolution::Explicit { second, leaf } =
        resolve("Sun", "Moon", OrbAdjustmentStrategy::MaxExplicit, "square")
    else {
        panic!("expected tied explicit resolution");
    };
    assert!(second);
    assert_eq!(leaf.aspect_key, None);
    let orb_adjustments::OrbResolution::Explicit { second, leaf } =
        resolve("Sun", "Mars", OrbAdjustmentStrategy::MaxExplicit, "square")
    else {
        panic!("expected one explicit resolution");
    };
    assert!(!second);
    assert_eq!(leaf.aspect_key, Some("square"));

    let orb_adjustments::OrbResolution::Sum {
        value,
        first,
        second,
    } = resolve("Sun", "Moon", OrbAdjustmentStrategy::Sum, "trine")
    else {
        panic!("expected sum projection");
    };
    assert_eq!(value.to_bits(), 2.0_f64.to_bits());
    let first = first.expect("wildcard leaf");
    assert_eq!(first.aspect_key, Some("*"));
    assert_eq!(first.value.to_bits(), (-0.0_f64).to_bits());
    let second = second.expect("scalar leaf");
    assert_eq!(second.aspect_key, None);
    assert_eq!(second.value.to_bits(), 2.0_f64.to_bits());
    let orb_adjustments::OrbResolution::Sum { first, second, .. } =
        resolve("Mars", "Moon", OrbAdjustmentStrategy::Sum, "square")
    else {
        panic!("expected sum with a missing first operand");
    };
    assert!(first.is_none());
    assert_eq!(second.unwrap().value.to_bits(), 2.0_f64.to_bits());
    let orb_adjustments::OrbResolution::Sum { first, second, .. } =
        resolve("Sun", "Mars", OrbAdjustmentStrategy::Sum, "square")
    else {
        panic!("expected sum with a missing second operand");
    };
    assert_eq!(first.unwrap().aspect_key, Some("square"));
    assert!(second.is_none());
}

#[test]
fn orb_collection_preserves_ordered_duplicates_empty_validation_and_integer_errors() {
    let defaults = default_natal_point_orb_adjustments();
    assert_eq!(
        defaults,
        HashMap::from([
            ("Sun".into(), PointOrbAdjustment::Scalar(1.5)),
            ("Moon".into(), PointOrbAdjustment::Scalar(1.5)),
        ])
    );
    let names = ["square", "trine", "square"].map(str::to_owned);
    let table = HashMap::from([(
        "Sun".into(),
        PointOrbAdjustment::OrderedPerAspect(vec![("*".into(), 1.5), ("square".to_owned(), 2.5)]),
    )]);
    let strategy = OrbAdjustmentStrategy::MaxExplicit;
    assert_eq!(
        orb_adjustments::resolve_ordered_aspects("Sun", "Mars", Some(&table), strategy, &names)
            .unwrap(),
        [
            ("square".to_owned(), 2.5),
            ("trine".to_owned(), 1.5),
            ("square".to_owned(), 2.5)
        ]
    );
    let expected = HashMap::from([("square".to_owned(), 2.5), ("trine".to_owned(), 1.5)]);
    assert_eq!(
        orb_adjustments::resolve_aspects("Sun", "Mars", Some(&table), strategy, &names).unwrap(),
        expected
    );
    assert_eq!(
        resolve_pair_orb_adjustments_for_aspects("Sun", "Mars", Some(&table), strategy, &names)
            .unwrap(),
        expected
    );

    let invalid = HashMap::from([("Sun".into(), PointOrbAdjustment::Scalar(f64::INFINITY))]);
    let empty_error =
        orb_adjustments::resolve_ordered_aspects("Sun", "Mars", Some(&invalid), strategy, &[])
            .unwrap_err();
    assert_eq!(
        empty_error.kind(),
        kerykeion_core::foundation::error::ErrorKind::InvalidValue
    );
    assert_eq!(
        empty_error.to_string(),
        "point_orb_adjustments['Sun'] must be a finite number, got inf."
    );
    assert_eq!(
        resolve_pair_orb_adjustments_for_aspects("Sun", "Mars", Some(&invalid), strategy, &[])
            .unwrap_err(),
        empty_error
    );
    assert!(matches!(
        OrbAdjustmentStrategy::parse("none").unwrap(),
        OrbAdjustmentStrategy::None_
    ));
    for (strategy, name) in [
        (OrbAdjustmentStrategy::MaxExplicit, "max_explicit"),
        (OrbAdjustmentStrategy::MinExplicit, "min_explicit"),
        (OrbAdjustmentStrategy::Sum, "sum"),
        (OrbAdjustmentStrategy::None_, "none"),
    ] {
        assert_eq!(strategy.as_str(), name);
    }
    assert!(
        orb_adjustments::resolve_aspects(
            "Sun",
            "Mars",
            Some(&invalid),
            OrbAdjustmentStrategy::None_,
            &[]
        )
        .unwrap()
        .is_empty()
    );
    assert_eq!(
        orb_adjustments::integer_sum(Some(2), Some(-3)).unwrap(),
        Some(-1)
    );
    assert_eq!(
        orb_adjustments::integer_sum(Some(0), Some(1)).unwrap(),
        None
    );
    assert_eq!(orb_adjustments::integer_sum(Some(1), None).unwrap(), None);
    assert_eq!(
        orb_adjustments::integer_sum(Some(i64::MAX), Some(1)).unwrap_err(),
        KerykeionError::NumericalOverflow(
            "point-orb integer sum exceeds signed i64 capacity".into()
        )
    );
}

#[test]
fn orb_validation_emits_ordered_warnings_before_the_first_checked_error() {
    let mars = PointOrbAdjustment::OrderedPerAspect(vec![
        ("first-typo".to_owned(), 1.0),
        ("second-typo".into(), f64::NAN),
        ("unused-typo".to_owned(), 2.0),
    ]);
    let table = HashMap::from([
        ("Mars".into(), mars.clone()),
        (
            "Sun".into(),
            PointOrbAdjustment::OrderedPerAspect(vec![("sun-typo".to_owned(), 0.0)]),
        ),
    ]);
    let messages = RefCell::new(Vec::new());
    let capture = |record: kerykeion_core::analysis::aspects::AspectDiagnostic| {
        assert_eq!(record.logger, "kerykeion.aspects.orb_utils");
        assert!(matches!(record.level, AspectDiagnosticLevel::Warning));
        assert!(matches!(record.arguments, AspectDiagnosticArguments::None));
        messages.borrow_mut().push(record.message);
        Ok(())
    };
    let error = orb_adjustments::validate_entry("Mars", &mars, Some(&capture)).unwrap_err();
    assert_eq!(
        error.kind(),
        kerykeion_core::foundation::error::ErrorKind::InvalidValue
    );
    assert_eq!(
        error.to_string(),
        "point_orb_adjustments['Mars']['second-typo'] must be a finite number, got NaN."
    );
    let expected_warning = |point: &str, aspect: &str| {
        format!(
            "point_orb_adjustments['{point}'] has an unrecognized aspect name '{aspect}'; it will never match a computed aspect. Check for a typo."
        )
    };
    assert_eq!(
        messages.take(),
        [
            expected_warning("Mars", "first-typo"),
            expected_warning("Mars", "second-typo")
        ]
    );
    assert_eq!(
        orb_adjustments::validate(
            Some(&table),
            Some(&["Sun".into(), "Mars".into()]),
            Some(&capture)
        )
        .unwrap_err(),
        error
    );
    assert_eq!(
        messages.take(),
        [
            expected_warning("Sun", "sun-typo"),
            expected_warning("Mars", "first-typo"),
            expected_warning("Mars", "second-typo"),
        ]
    );
    assert_eq!(
        validate_point_orb_adjustments(Some(&table)).unwrap_err(),
        error
    );
    assert!(validate_point_orb_adjustments(None).is_ok());
}

#[test]
fn aspect_fields_and_selection_keep_setting_order_and_actual_stored_points() {
    let setting = |name| CelestialPointSetting::new(0, name, "black", 0, name);
    let fields = aspect_input_fields(
        &["SUN", "First_House", "Sun", "Regulus", "Guide Star"].map(setting),
        &["Sun", "Moon", "Second_House", "Other Star"].map(str::to_owned),
    );
    let [
        AspectPointField::Point(sun),
        AspectPointField::House(first),
        AspectPointField::Point(moon),
        AspectPointField::House(second),
    ] = fields.as_slice()
    else {
        panic!("expected canonical point and cusp fields in capture order");
    };
    assert_eq!(
        (*sun, *moon),
        (AstrologicalPoint::Sun, AstrologicalPoint::Moon)
    );
    assert_eq!(
        (*first, *second),
        (HouseName::FirstHouse, HouseName::SecondHouse)
    );
    assert_eq!(
        fields.iter().map(|field| field.key()).collect::<Vec<_>>(),
        ["sun", "first_house", "moon", "second_house"]
    );

    let mut subject: Subject = serde_json::from_str(include_str!(
        "../../validation/references/reference-aspects/first_subject.json"
    ))
    .unwrap();
    subject.saturn = None;
    let mut star = subject.sun.as_ref().unwrap().clone();
    star.name = "guide-star".into();
    subject.fixed_stars = vec![star.clone(), star];
    let diagnostics = RefCell::new(Vec::new());
    let selected = select_active_aspect_points(
        (&subject).into(),
        &["Sun", "Guide Star", "Saturn", "Unknown", "Saturn"].map(str::to_owned),
        &["Guide Star", "Sun", "Saturn", "Unknown"].map(setting),
        Some(&|diagnostic| {
            diagnostics.borrow_mut().push(diagnostic);
            Ok(())
        }),
    )
    .unwrap();
    assert_eq!(selected.len(), 2);
    assert!(std::ptr::eq(selected[0], &subject.fixed_stars[1]));
    assert!(std::ptr::eq(selected[1], subject.sun.as_ref().unwrap()));
    let diagnostics = diagnostics.into_inner();
    assert_eq!(diagnostics.len(), 2);
    assert_eq!(diagnostics[0].logger, "kerykeion.aspects.utils");
    assert!(matches!(diagnostics[0].level, AspectDiagnosticLevel::Debug));
    assert!(
        matches!(&diagnostics[0].arguments, AspectDiagnosticArguments::Name(name) if name == "Saturn")
    );
    assert!(matches!(
        diagnostics[1].level,
        AspectDiagnosticLevel::Warning
    ));
    assert!(
        matches!(&diagnostics[1].arguments, AspectDiagnosticArguments::Name(name) if name == "Unknown")
    );
}

#[test]
fn aspect_frames_check_perspective_sidereal_mode_and_each_user_operand() {
    let reference = AspectFrame {
        zodiac_type: ZodiacType::Sidereal,
        perspective_type: Perspective::ApparentGeocentric,
        sidereal_mode: Some(SiderealMode::User),
        custom_ayanamsa_t0: Some(2_451_545.0),
        custom_ayanamsa_ayan_t0: Some(12.5),
    };
    assert!(require_same_frame_values(reference, reference).is_ok());
    assert_eq!(
        require_same_frame_values(reference, AspectFrame { perspective_type: Perspective::Topocentric, sidereal_mode: None, ..reference }).unwrap_err(),
        KerykeionError::InvalidConfiguration("Both subjects must share the same perspective_type to be compared (got 'Apparent Geocentric' and 'Topocentric').".into())
    );
    assert_eq!(
        require_same_frame_values(
            reference,
            AspectFrame {
                sidereal_mode: None,
                ..reference
            }
        )
        .unwrap_err(),
        KerykeionError::InvalidConfiguration(
            "Both subjects must share the same sidereal_mode to be compared (got 'USER' and None)."
                .into()
        )
    );
    for changed in [
        AspectFrame {
            custom_ayanamsa_t0: Some(2_451_546.0),
            ..reference
        },
        AspectFrame {
            custom_ayanamsa_ayan_t0: None,
            ..reference
        },
    ] {
        assert_eq!(
            require_same_frame_values(reference, changed).unwrap_err(),
            KerykeionError::InvalidConfiguration(
                "Both subjects must share the same custom ayanamsa (t0 and offset) to be compared."
                    .into()
            )
        );
    }
    let tropical = AspectFrame {
        zodiac_type: ZodiacType::Tropical,
        ..reference
    };
    assert!(
        require_same_frame_values(
            tropical,
            AspectFrame {
                sidereal_mode: None,
                custom_ayanamsa_ayan_t0: None,
                ..tropical
            }
        )
        .is_ok()
    );
}

#[test]
fn public_aspect_presets_endpoint_ids_and_distance_keep_their_declared_values() {
    assert_eq!(
        all_active_aspects()
            .into_iter()
            .map(|row| (row.name, row.orb))
            .collect::<Vec<_>>(),
        [
            ("conjunction".to_owned(), 6.0),
            ("opposition".to_owned(), 6.0),
            ("trine".to_owned(), 6.0),
            ("sextile".to_owned(), 5.0),
            ("square".to_owned(), 6.0),
            ("quintile".to_owned(), 2.0),
            ("semi-sextile".to_owned(), 2.0),
            ("semi-square".to_owned(), 2.0),
            ("sesquiquadrate".to_owned(), 2.0),
            ("biquintile".to_owned(), 2.0),
            ("quincunx".to_owned(), 2.0),
        ]
    );
    assert_eq!(
        (
            planet_id("Moon"),
            planet_id("moon"),
            planet_id("Guide Star")
        ),
        (1, 0, 0)
    );
    let settings = [("Moon".into(), -10), ("Moon".into(), 7), ("moon".into(), 5)];
    assert_eq!(lookup_aspect_point_id(&settings, "Moon").unwrap(), -10);
    assert_eq!(lookup_aspect_point_id(&settings, "moon").unwrap(), 5);
    assert_eq!(
        lookup_aspect_point_id(&settings, "Unknown").unwrap_err(),
        KerykeionError::InvalidConfiguration("Planet Unknown not found in the settings".into())
    );

    let settings = [AspectSetting {
        name: "sextile".into(),
        degree: 60,
        orb: 1.0,
    }];
    let miss = get_aspect_from_two_points(&settings, 359.0, 61.0, &HashMap::new());
    assert!(!miss.verdict);
    assert_eq!(miss.distance.to_bits(), 62.0_f64.to_bits());
    let hit = get_aspect_from_two_points(
        &settings,
        359.0,
        61.0,
        &HashMap::from([("sextile".to_owned(), 1.0)]),
    );
    assert!(hit.verdict);
    assert_eq!(hit.name.as_deref(), Some("sextile"));
    assert_eq!(hit.diff.to_bits(), 62.0_f64.to_bits());
    assert_eq!(hit.distance.to_bits(), 2.0_f64.to_bits());
    assert_eq!(hit.distance.to_bits(), hit.orbit.to_bits());
}
