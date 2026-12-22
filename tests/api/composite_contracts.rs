//! Owned composite inputs, diagnostics and relocation projection.

use super::{SyntheticBackend, input, subjects};
use kerykeion_core::foundation::enums::{HouseName, ZodiacType};
use kerykeion_core::foundation::models::PolarHouseFallback;
use kerykeion_core::foundation::points::AstrologicalPoint;
use kerykeion_core::foundation::systems::{HouseSystem, SiderealMode};
use kerykeion_core::subjects::composite::{
    CompositeChartType, CompositeConfiguration, CompositeDiagnosticLevel, CompositeFactoryIdentity,
    CompositeHouseAnchor, CompositeHouseFrame, CompositeMidpointParent, CompositeRequest,
    CompositeSubjectFactory, DavisonLocation, RelocatedPointProjection, RelocationOutcome,
    composite_davison_request, composite_midpoint, composite_midpoint_from_inputs,
    relocate_subject_with_formulas, validate_composite_model,
};
use kerykeion_core::subjects::subject::create_subject;
use kerykeion_core::subjects::subject::preparation::planet_reader::{
    ArabicPartDefinition, ArabicPartFormulas,
};
use kerykeion_core::techniques::progressions::NativeProgressionCalendar;
use kerykeion_core::{KerykeionError, Result};
use serde_json::json;
use std::cell::Cell;

#[test]
fn factory_keeps_first_parent_order_name_anchor_and_user_configuration() {
    let (mut first, mut second) = subjects();
    first.active_points.swap(0, 1);
    let factory =
        CompositeSubjectFactory::new(&first, &second, None, CompositeHouseAnchor::Midheaven)
            .unwrap();
    assert_eq!(factory.name(), "Ada and Grace Composite Chart");
    assert_eq!(factory.house_anchor(), CompositeHouseAnchor::Midheaven);
    assert_eq!(
        factory.active_points(),
        [AstrologicalPoint::Moon, AstrologicalPoint::Sun]
    );
    let named =
        CompositeSubjectFactory::new(&first, &second, Some("Pair"), CompositeHouseAnchor::Auto)
            .unwrap();
    assert_eq!(named.name(), "Pair");

    for parent in [&mut first, &mut second] {
        parent.zodiac_type = ZodiacType::Sidereal;
        parent.sidereal_mode = Some(SiderealMode::User);
        parent.custom_ayanamsa_t0 = Some(2_451_545.25);
        parent.custom_ayanamsa_ayan_t0 = Some(-1.5);
    }
    let captured = CompositeConfiguration::from_subject(&first);
    assert_eq!(
        captured.custom_ayanamsa_t0.unwrap().to_bits(),
        2_451_545.25_f64.to_bits()
    );
    assert_eq!(
        captured.custom_ayanamsa_ayan_t0.unwrap().to_bits(),
        (-1.5_f64).to_bits()
    );
    assert!(
        CompositeSubjectFactory::new(&first, &second, None, CompositeHouseAnchor::Auto).is_ok()
    );
    for (epoch, offset) in [(2_451_546.25, -1.5), (2_451_545.25, -2.5)] {
        second.custom_ayanamsa_t0 = Some(epoch);
        second.custom_ayanamsa_ayan_t0 = Some(offset);
        assert!(matches!(
            CompositeSubjectFactory::new(&first, &second, None, CompositeHouseAnchor::Auto),
            Err(KerykeionError::ApplicationError(message))
                if message == "Both subjects must have the same custom ayanamsa values"
        ));
    }

    let identity = CompositeFactoryIdentity {
        first: json!({"name": "Ada"}),
        second: json!({"name": "Grace"}),
        name: "Pair".into(),
        anchor: "auto".into(),
    };
    assert_eq!(identity.first["name"], "Ada");
    assert_eq!(identity.second["name"], "Grace");
    let swapped = CompositeFactoryIdentity {
        first: identity.second.clone(),
        second: identity.first.clone(),
        name: identity.name.clone(),
        anchor: identity.anchor.clone(),
    };
    assert!(identity != swapped);
}

#[test]
fn midpoint_field_projection_and_diagnostics_share_the_factory_contract() {
    let (mut first, mut second) = subjects();
    first.sun.as_mut().unwrap().abs_pos = 0.0;
    second.sun.as_mut().unwrap().abs_pos = 0.0;
    let no_frame = "No single frame spans these two subjects' houses, so this composite has none: every position is its own near midpoint except a cusp kept opposite its partner, and the angles follow the cusp ring where the subjects put them on a cusp.";
    // Only the second parent's house ring is invalid. The midpoint ring still
    // divides the circle, so the midpoint kernel emits the no-frame record.
    second.second_house.abs_pos = second.first_house.abs_pos;
    let factory =
        CompositeSubjectFactory::new(&first, &second, None, CompositeHouseAnchor::Ascendant)
            .unwrap();
    let mut records = Vec::new();
    let chart = factory
        .midpoint_with_diagnostics(&mut |record| {
            records.push(record);
            Ok(())
        })
        .unwrap();
    assert_eq!(records.len(), 1);
    assert!(matches!(records[0].level, CompositeDiagnosticLevel::Info));
    assert_eq!(records[0].logger, "kerykeion.composite_subject.factory");
    assert_eq!(records[0].message, no_frame);
    assert_eq!(chart.house_frame, Some(CompositeHouseFrame::Midpoints));
    assert_eq!(
        chart
            .point_longitude(AstrologicalPoint::Sun)
            .unwrap()
            .to_bits(),
        0.0_f64.to_bits()
    );
    assert_eq!(chart.point_longitude(AstrologicalPoint::Mercury), None);

    let mut rejected_calls = 0;
    let error = factory
        .midpoint_with_diagnostics(&mut |record| {
            rejected_calls += 1;
            assert_eq!(record.message, no_frame);
            Err(KerykeionError::InternalError(
                "midpoint sink stopped".into(),
            ))
        })
        .unwrap_err();
    assert_eq!(rejected_calls, 1);
    assert!(
        matches!(error, KerykeionError::InternalError(message) if message == "midpoint sink stopped")
    );

    let configuration = CompositeConfiguration::from_subject(&first);
    let request = || CompositeRequest {
        name: factory.name(),
        house_anchor: factory.house_anchor(),
        active_points: factory.active_points(),
        configuration: &configuration,
    };
    let base = composite_midpoint(&first, &second, request(), &mut |record| {
        assert!(matches!(record.level, CompositeDiagnosticLevel::Info));
        assert_eq!(record.message, no_frame);
        Ok(())
    })
    .unwrap();
    assert_eq!(&base.subject, chart.subject.as_ref());
    assert_eq!(base.house_frame, CompositeHouseFrame::Midpoints);

    let accepted = validate_composite_model(chart).unwrap();
    assert_eq!(accepted.house_anchor, Some(CompositeHouseAnchor::Ascendant));
    let mut invalid = accepted;
    invalid.composite_chart_type = CompositeChartType::Davison;
    invalid.zodiac_type = ZodiacType::Sidereal;
    invalid.sidereal_mode = None;
    assert!(matches!(
        validate_composite_model(invalid.clone()),
        Err(KerykeionError::InvalidConfiguration(message))
            if message == "sidereal_mode is required when zodiac_type='Sidereal'."
    ));
    invalid.sidereal_mode = Some(SiderealMode::Lahiri);
    assert!(matches!(
        validate_composite_model(invalid),
        Err(KerykeionError::InvalidConfiguration(message))
            if message == "A Davison composite has no house frame to record: it is cast as an ordinary chart. Got house_anchor='ascendant', house_frame='midpoints'."
    ));
}

#[test]
fn midpoint_effective_house_fields_keep_declared_fallback_in_diagnostics() {
    let (mut first, second) = subjects();
    let requested = first.houses_system_identifier;
    assert_ne!(requested, HouseSystem::Porphyry);
    let fallback = PolarHouseFallback {
        strategy: "substitute_system".into(),
        requested_house_system_identifier: requested.code().to_string(),
        requested_house_system_name: Some(first.houses_system_name.clone()),
        used_house_system_identifier: HouseSystem::Porphyry.code().to_string(),
        used_house_system_name: Some("Fixture Porphyry".into()),
        latitude: 70.0,
        used_latitude: 70.0,
        threshold: None,
        obliquity: None,
        affects: vec!["house_cusps".into()],
        message: "substituted chart fixture".into(),
    };
    first.polar_house_fallbacks = vec![fallback];
    let first_geometry = CompositeMidpointParent::from_subject(&first, &first.active_points);
    let second_geometry = CompositeMidpointParent::from_subject(&second, &first.active_points);
    assert_eq!(first_geometry.name, "Ada");
    assert_eq!(second_geometry.name, "Grace");
    assert_eq!(first_geometry.effective_house_system, HouseSystem::Porphyry);
    assert_eq!(
        first_geometry.effective_house_system_name,
        "Fixture Porphyry"
    );
    assert_eq!(second_geometry.effective_house_system, requested);
    assert_eq!(
        second_geometry.effective_house_system_name,
        second.houses_system_name
    );

    let configuration = CompositeConfiguration::from_subject(&second);
    let result = composite_midpoint_from_inputs(
        &first_geometry,
        &second_geometry,
        CompositeRequest {
            name: "Incompatible ring",
            house_anchor: CompositeHouseAnchor::Auto,
            active_points: &first.active_points,
            configuration: &configuration,
        },
        &mut |_| panic!("effective-house refusal must precede diagnostic callbacks"),
    );
    let expected = format!(
        "Both subjects must have the same houses system: Ada's cusps were computed with 'Fixture Porphyry' and Grace's with '{}'. A house system undefined at one subject's latitude was substituted there; see polar_house_fallbacks on that subject.",
        second.houses_system_name
    );
    assert!(
        matches!(result, Err(KerykeionError::ApplicationError(message)) if message == expected)
    );
}

#[test]
fn davison_recast_uses_explicit_parent_locations_and_warning_category() {
    let (mut first, mut second) = subjects();
    first.sun.as_mut().unwrap().nakshatra = Some("first fixture".into());
    second.sun.as_mut().unwrap().nakshatra = Some("second fixture".into());
    first.nakshatra_ayanamsa = Some(SiderealMode::Lahiri);
    second.nakshatra_ayanamsa = None;
    let configuration = CompositeConfiguration::from_subject(&first);
    let mut warnings = Vec::new();
    let recast = composite_davison_request(
        (
            &first,
            DavisonLocation {
                julian_day: 2_451_544.5,
                lat: 10.0,
                lng: 0.0,
                city: "First City",
                nation: "FR",
            },
        ),
        (
            &second,
            DavisonLocation {
                julian_day: 2_451_546.5,
                lat: 30.0,
                lng: 0.0,
                city: "Second City",
                nation: "IT",
            },
        ),
        CompositeRequest {
            name: "Davison test",
            house_anchor: CompositeHouseAnchor::Ascendant,
            active_points: &first.active_points,
            configuration: &configuration,
        },
        None,
        &NativeProgressionCalendar,
        &mut |record| {
            warnings.push(record);
            Ok(())
        },
    )
    .unwrap();
    assert_eq!(
        (recast.year, recast.month, recast.day),
        (Some(2000), Some(1), Some(2))
    );
    assert_eq!(
        (recast.hour, recast.minute, recast.seconds),
        (Some(0), Some(0), 0)
    );
    assert_eq!(recast.lat, Some(20.0));
    assert_eq!(recast.lng, Some(0.0));
    assert_eq!(
        recast.city.as_deref(),
        Some("Davison(First City-Second City)")
    );
    assert_eq!(recast.nation.as_deref(), Some("FR"));
    assert_eq!(recast.tz_str.as_deref(), Some("Etc/GMT"));
    assert_eq!(warnings.len(), 1);
    assert!(matches!(
        warnings[0].level,
        CompositeDiagnosticLevel::Warning
    ));
    assert_eq!(warnings[0].logger, "kerykeion.composite_subject.factory");
    assert_eq!(
        warnings[0].message,
        "The two subjects placed their nakshatras with different ayanamsas ('LAHIRI' and None); the Davison chart falls back to the default rather than choosing between them."
    );
}

#[test]
fn relocation_records_rebuilt_field_order_lot_provenance_and_formula_failure() {
    struct Formula {
        parts: Vec<ArabicPartDefinition>,
        calls: Cell<usize>,
        reject: bool,
    }

    impl ArabicPartFormulas for Formula {
        fn parts(&self) -> &[ArabicPartDefinition] {
            &self.parts
        }

        fn formula(&self, index: usize, is_diurnal: bool, positions: &[f64]) -> Result<f64> {
            self.calls.set(self.calls.get() + 1);
            assert_eq!(index, 0);
            assert!(!is_diurnal);
            assert_eq!(positions, [101.0, 10.0, 100.0]);
            if self.reject {
                Err(KerykeionError::InternalError(
                    "custom relocation formula stopped".into(),
                ))
            } else {
                Ok(361.25)
            }
        }
    }

    let backend = SyntheticBackend::default();
    let mut natal = create_subject(
        &backend,
        &kerykeion_core::subjects::subject::BirthData {
            active_points: Some(vec![
                AstrologicalPoint::Sun,
                AstrologicalPoint::Moon,
                AstrologicalPoint::ParsFortunae,
            ]),
            ..input()
        },
    )
    .unwrap();
    let old_lot = natal.pars_fortunae.as_mut().unwrap();
    old_lot.source = Some("carried source".into());
    old_lot.precision_class = None;
    old_lot.ephemeris_coverage_start_jd = Some(2_000_000.0);
    old_lot.ephemeris_coverage_end_jd = None;
    old_lot.source_reviewed = Some(false);

    let mut formula = Formula {
        parts: vec![ArabicPartDefinition {
            name: AstrologicalPoint::ParsFortunae,
            required: vec![
                AstrologicalPoint::Moon,
                AstrologicalPoint::Ascendant,
                AstrologicalPoint::Sun,
            ],
        }],
        calls: Cell::new(0),
        reject: false,
    };
    let relocate = |formula: &Formula| {
        relocate_subject_with_formulas(
            &backend,
            &natal,
            kerykeion_core::subjects::composite::RelocationDestination {
                latitude: 30.0,
                longitude: 40.0,
                city: "New place",
                nation: None,
                timezone: None,
            },
            None,
            None,
            &mut |_| panic!("synthetic relocation needs no diagnostic"),
            Some(formula),
        )
    };
    let RelocationOutcome {
        subject,
        rebuilt_points,
    } = relocate(&formula).unwrap();
    let expected_fields = HouseName::ORDERED
        .map(|house| house.as_str().to_lowercase())
        .into_iter()
        .chain(
            [
                "ascendant",
                "medium_coeli",
                "descendant",
                "imum_coeli",
                "pars_fortunae",
            ]
            .map(str::to_owned),
        )
        .collect::<Vec<_>>();
    assert_eq!(rebuilt_points.len(), expected_fields.len());
    for (index, (row, name)) in rebuilt_points.iter().zip(&expected_fields).enumerate() {
        let RelocatedPointProjection {
            field,
            retains_provenance,
        } = row;
        assert_eq!(field, name);
        assert_eq!(*retains_provenance, index == 16);
    }
    assert_eq!(subject.city, "New place");
    assert_eq!(subject.julian_day.to_bits(), natal.julian_day.to_bits());
    assert_eq!(
        subject.sun.as_ref().unwrap().abs_pos.to_bits(),
        100.0_f64.to_bits()
    );
    let lot = subject.pars_fortunae.as_ref().unwrap();
    assert_eq!(lot.abs_pos.to_bits(), 1.25_f64.to_bits());
    assert_eq!(lot.source.as_deref(), Some("carried source"));
    assert_eq!(lot.precision_class, None);
    assert_eq!(lot.ephemeris_coverage_start_jd, Some(2_000_000.0));
    assert_eq!(lot.ephemeris_coverage_end_jd, None);
    assert_eq!(lot.source_reviewed, Some(false));
    assert_eq!(formula.calls.get(), 1);

    formula.reject = true;
    assert!(matches!(
        relocate(&formula),
        Err(KerykeionError::InternalError(message)) if message == "custom relocation formula stopped"
    ));
    assert_eq!(formula.calls.get(), 2);
}
