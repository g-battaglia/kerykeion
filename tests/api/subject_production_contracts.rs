//! Typed point acquisition, Lot and subject diagnostic boundaries.

use super::{SyntheticBackend, input};
use kerykeion_core::backend::{EngineId, PositionRequest};
use kerykeion_core::configuration::settings::BodyId;
use kerykeion_core::foundation::enums::ZodiacType;
use kerykeion_core::foundation::models::EphemerisWarning;
use kerykeion_core::foundation::points::AstrologicalPoint;
use kerykeion_core::foundation::systems::Perspective;
use kerykeion_core::subjects::subject::preparation::{
    SubjectPositionSample, SubjectProducer, SubjectProducerEvent,
    effect_warnings::{Decision, fixed_stars_warning, optional_star_magnitude},
    enrichment_warnings,
    planet_reader::{
        Acquisition, ArabicPartDefinition, ArabicPartFormulas, ArabicPartOperand, NativeMetadata,
        arabic_part_value, default_request, native_identity_labels, native_metadata,
        native_source_flags, required_typed_error,
    },
    same_native_warning_identity,
};
use kerykeion_core::subjects::subject::{BirthData, CalculationEffect, PreparedSubject};
use kerykeion_core::{KerykeionError, Result};
use std::cell::RefCell;

#[test]
fn lot_arithmetic_preserves_numeric_kind_and_checks_intermediate_overflow() {
    use ArabicPartOperand::{Float, Integer};

    let Integer(integer) = arabic_part_value(Integer(350), Integer(25), Integer(5)).unwrap() else {
        panic!("all-integer operands must retain their numeric kind");
    };
    assert_eq!(integer, 370);

    let Float(float) = arabic_part_value(Integer(1), Float(0.25), Integer(2)).unwrap() else {
        panic!("mixed operands must retain their floating result");
    };
    assert_eq!(float.to_bits(), (-0.75_f64).to_bits());

    let overflow = KerykeionError::InvalidConfiguration(
        "Arabic part integer arithmetic exceeds signed 64-bit capacity".into(),
    );
    assert_eq!(
        arabic_part_value(Integer(i64::MAX), Integer(1), Integer(1)),
        Err(overflow.clone())
    );
    assert_eq!(
        arabic_part_value(Integer(i64::MIN), Integer(0), Integer(1)),
        Err(overflow)
    );
}

fn calculate_with_producer(
    prepared: &PreparedSubject,
    backend: &SyntheticBackend,
    producer: &mut dyn SubjectProducer,
) -> Result<kerykeion_core::foundation::models::Subject> {
    prepared
        .calculate_with_execution(
            backend,
            kerykeion_core::subjects::subject::SubjectExecution::new(
                &mut |_| Ok(()),
                &mut |_, value| Ok(value),
            )
            .with_producers(Some(producer)),
        )
        .result
}

#[test]
fn caller_lot_formulas_receive_ordered_degrees_and_retain_errors() {
    type FormulaCall = (usize, bool, Vec<u64>);

    struct Formulas {
        definition: [ArabicPartDefinition; 1],
        calls: RefCell<Vec<FormulaCall>>,
        error: Option<KerykeionError>,
    }

    impl ArabicPartFormulas for Formulas {
        fn parts(&self) -> &[ArabicPartDefinition] {
            &self.definition
        }

        fn formula(&self, index: usize, is_diurnal: bool, positions: &[f64]) -> Result<f64> {
            self.calls.borrow_mut().push((
                index,
                is_diurnal,
                positions
                    .iter()
                    .map(|position| position.to_bits())
                    .collect(),
            ));
            match &self.error {
                Some(error) => Err(error.clone()),
                None => Ok(-10.0),
            }
        }
    }

    impl SubjectProducer for Formulas {
        fn arabic_part_formulas(&self) -> Option<&dyn ArabicPartFormulas> {
            Some(self)
        }

        fn event(&mut self, _: &SubjectProducerEvent) -> Result<()> {
            Ok(())
        }

        fn gauquelin_requested(&mut self) -> Result<bool> {
            Ok(false)
        }

        fn nutation_requested(&mut self) -> Result<bool> {
            Ok(false)
        }
    }

    use AstrologicalPoint::{Moon, ParsFortunae, Sun};

    let prepared = PreparedSubject::from_civil_offset(
        &BirthData {
            active_points: Some(vec![ParsFortunae]),
            calculate_lunar_phase: false,
            ..input()
        },
        0,
    )
    .unwrap();

    let mut producer = Formulas {
        definition: [ArabicPartDefinition {
            name: ParsFortunae,
            required: vec![Moon, Sun],
        }],
        calls: RefCell::new(Vec::new()),
        error: None,
    };
    let admitted: &dyn ArabicPartFormulas = producer.arabic_part_formulas().unwrap();
    assert_eq!(admitted.parts()[0].name, ParsFortunae);
    assert_eq!(admitted.parts()[0].required, [Moon, Sun]);

    let backend = SyntheticBackend::default();
    let subject = calculate_with_producer(&prepared, &backend, &mut producer).unwrap();
    assert_eq!(
        *producer.calls.borrow(),
        [(0, false, vec![101.0_f64.to_bits(), 100.0_f64.to_bits()])]
    );
    let lot = subject.pars_fortunae.unwrap();
    assert_eq!(lot.name, ParsFortunae.as_str());
    assert_eq!(lot.abs_pos.to_bits(), 350.0_f64.to_bits());
    assert_eq!(lot.retrograde, Some(false));
    assert_eq!(subject.active_points, [ParsFortunae]);

    let refused = KerykeionError::InternalError("captured Lot formula refused".into());
    producer.error = Some(refused.clone());
    producer.calls.borrow_mut().clear();
    assert_eq!(
        calculate_with_producer(&prepared, &SyntheticBackend::default(), &mut producer)
            .unwrap_err(),
        refused
    );
    assert_eq!(producer.calls.borrow().len(), 1);
}

#[test]
fn raw_position_acquisition_keeps_native_omitted_and_supplied_arms_distinct() {
    struct Reader(Vec<AstrologicalPoint>);

    impl SubjectProducer for Reader {
        fn position(
            &mut self,
            request: &PositionRequest,
        ) -> Result<Acquisition<SubjectPositionSample>> {
            self.0.push(request.point);
            match request.point {
                AstrologicalPoint::Sun => Ok(Acquisition::Native),
                AstrologicalPoint::Chiron => Ok(Acquisition::Omitted),
                AstrologicalPoint::Moon => Ok(Acquisition::Sample(SubjectPositionSample {
                    longitude: 124.0,
                    latitude: 2.25,
                    // A nonstationary negative speed avoids a separate motion probe.
                    speed: -2.5,
                    declination: -17.5,
                    source: None,
                    precision_class: None,
                    requested_source: None,
                })),
                unexpected => panic!("unexpected acquisition of {unexpected:?}"),
            }
        }

        fn event(&mut self, _: &SubjectProducerEvent) -> Result<()> {
            Ok(())
        }

        fn gauquelin_requested(&mut self) -> Result<bool> {
            Ok(false)
        }

        fn nutation_requested(&mut self) -> Result<bool> {
            Ok(false)
        }
    }

    use AstrologicalPoint::{Chiron, Moon, Sun};

    let prepared = PreparedSubject::from_civil_offset(
        &BirthData {
            active_points: Some(vec![Sun, Moon, Chiron]),
            calculate_lunar_phase: false,
            ..input()
        },
        0,
    )
    .unwrap();

    let backend = SyntheticBackend {
        fail_chiron: true,
        ..Default::default()
    };
    let mut reader = Reader(Vec::new());
    let subject = calculate_with_producer(&prepared, &backend, &mut reader).unwrap();
    assert_eq!(reader.0, [Sun, Moon, Chiron]);
    assert_eq!(backend.calls.get(), 2); // houses and native Sun only
    assert_eq!(subject.sun.unwrap().abs_pos.to_bits(), 100.0_f64.to_bits());
    let moon = subject.moon.unwrap();
    assert_eq!(moon.abs_pos.to_bits(), 124.0_f64.to_bits());
    assert_eq!(
        moon.ecliptic_latitude.map(f64::to_bits),
        Some(2.25_f64.to_bits())
    );
    assert_eq!(moon.speed.map(f64::to_bits), Some((-2.5_f64).to_bits()));
    assert_eq!(
        moon.declination.map(f64::to_bits),
        Some((-17.5_f64).to_bits())
    );
    assert_eq!(moon.retrograde, Some(true));
    assert!(subject.chiron.is_none());
    assert!(!subject.active_points.contains(&Chiron));
    assert!(subject.ephemeris_warnings.is_empty());
}

#[test]
fn planet_request_identity_and_flags_use_only_typed_context_and_native_words() {
    let mut request = PositionRequest {
        julian_day: 2_451_545.0,
        body: BodyId(0),
        point: AstrologicalPoint::Sun,
        zodiac: ZodiacType::Tropical,
        sidereal: None,
        custom_ayanamsa_t0: None,
        custom_ayanamsa_ayan_t0: None,
        perspective: Perspective::ApparentGeocentric,
        observer: None,
        planetocentric_center: None,
    };
    assert!(default_request(&request));
    request.planetocentric_center = Some(BodyId(1));
    assert!(!default_request(&request));
    request.planetocentric_center = None;
    request.perspective = Perspective::Heliocentric;
    assert!(!default_request(&request));
    request.perspective = Perspective::ApparentGeocentric;
    request.zodiac = ZodiacType::Sidereal;
    assert!(!default_request(&request));

    assert_eq!(
        native_identity_labels("libephemeris", "leb"),
        Some(("LEB".to_owned(), "ephemeris".to_owned()))
    );
    assert_eq!(
        native_identity_labels("swiss", "analytical"),
        Some(("Moshier".to_owned(), "numerical-model".to_owned()))
    );
    assert_eq!(native_identity_labels("separate-engine", "spk"), None);

    let fallback: NativeMetadata = native_metadata("libephemeris", "spk", "leb", false).unwrap();
    assert_eq!(fallback.source, "SPK");
    assert_eq!(fallback.precision_class, "ephemeris");
    assert_eq!(fallback.requested_source.as_deref(), Some("LEB"));
    let requested = native_metadata("libephemeris", "leb", "leb", true).unwrap();
    assert_eq!(requested.source, "LEB");
    assert_eq!(requested.requested_source, None);
    assert!(native_metadata("separate-engine", "leb", "spk", false).is_none());

    // Preserve the sign bit and all non-source options.
    let options = i32::MIN | (1 << 8) | (1 << 15);
    for source_bits in 0..=7 {
        assert_eq!(
            native_source_flags(options | source_bits, true),
            options | 4
        );
        assert_eq!(
            native_source_flags(options | source_bits, false),
            options | source_bits
        );
    }
}

#[test]
fn native_position_and_optional_magnitude_errors_keep_their_original_policy() {
    let ordinary = KerykeionError::BackendFailure("selected read refused".into());
    let wrapped = required_typed_error("Sun", 2_451_545.0, ordinary.clone());
    let KerykeionError::ApplicationWithCause { message, cause } = wrapped else {
        panic!("a required ordinary failure must carry the actual cause");
    };
    assert_eq!(
        message,
        "Cannot calculate Sun for JD 2451545: Ephemeris backend failure: selected read refused. The date is likely outside the range covered by the loaded ephemeris data."
    );
    assert_eq!(*cause, ordinary);
    assert_eq!(optional_star_magnitude(Err(ordinary)), Ok(None));
    assert_eq!(optional_star_magnitude(Ok(None)), Ok(None));
    assert_eq!(
        optional_star_magnitude(Ok(Some(-1.25)))
            .unwrap()
            .map(f64::to_bits),
        Some((-1.25_f64).to_bits())
    );

    let cancelled = KerykeionError::from_callback(
        kerykeion_core::foundation::error::CallbackKind::Interrupted,
        "interrupted".into(),
        std::io::Error::other("same cancelled read"),
    );
    assert_eq!(
        required_typed_error("Sun", 2_451_545.0, cancelled.clone()),
        cancelled
    );
    assert_eq!(
        optional_star_magnitude(Err(cancelled.clone())),
        Err(cancelled)
    );
}

#[test]
fn calculation_decisions_and_warning_identities_retain_their_exact_projections() {
    let cause = KerykeionError::BackendFailure("ayanamsa unavailable in selected data".into());
    let rotation = CalculationEffect::AyanamsaUnavailable(cause.clone());
    assert_eq!(rotation.decision(), Decision::AyanamsaUnavailable);
    let CalculationEffect::AyanamsaUnavailable(retained) = rotation else {
        panic!("the decision retains its original typed cause");
    };
    assert_eq!(retained, cause);
    for (effect, decision, name) in [
        (
            CalculationEffect::AssumedDiurnal(cause),
            Decision::AssumedDiurnal,
            "assumed_diurnal",
        ),
        (
            CalculationEffect::FixedStarsIncomplete {
                attempted: 3,
                calculated: 1,
            },
            Decision::FixedStarsIncomplete,
            "fixed_stars_incomplete",
        ),
    ] {
        assert_eq!(effect.decision(), decision);
        assert_eq!(decision.name(), name);
    }
    assert_eq!(Decision::AyanamsaUnavailable.name(), "ayanamsa_unavailable");

    let warning = EphemerisWarning {
        code: "date_outside_ephemeris_coverage".into(),
        point_name: "Chiron".into(),
        body_id: 15,
        requested_jd: 2_451_545.0,
        message: "actual source warning".into(),
        coverage_start_jd: None,
        coverage_end_jd: None,
    };
    let mut same = EphemerisWarning {
        message: "another presentation".into(),
        coverage_start_jd: Some(2_400_000.0),
        coverage_end_jd: Some(2_410_000.0),
        ..warning.clone()
    };
    assert!(same_native_warning_identity(&warning, &same));
    same.code = "unsupported_by_backend".into();
    assert!(!same_native_warning_identity(&warning, &same));
    same.code.clone_from(&warning.code);
    same.point_name = "Ceres".into();
    assert!(!same_native_warning_identity(&warning, &same));
    same.point_name.clone_from(&warning.point_name);
    same.body_id = 17;
    assert!(!same_native_warning_identity(&warning, &same));
    same.body_id = warning.body_id;
    same.requested_jd = warning.requested_jd + 1.0;
    assert!(!same_native_warning_identity(&warning, &same));
    same.requested_jd = f64::NAN;
    assert!(!same_native_warning_identity(&same, &same));

    assert_eq!(
        enrichment_warnings::message(&warning.code),
        "Optional point omitted because no stored ephemeris or permitted local model produced a value for the requested date."
    );
    assert_eq!(
        enrichment_warnings::message("unsupported_by_backend"),
        "Optional point omitted because the active backend does not support it."
    );
    assert_eq!(
        enrichment_warnings::message("unknown"),
        "Optional point omitted because the active ephemeris backend could not calculate it."
    );
}

#[test]
fn swiss_catalog_notice_uses_counts_path_and_existing_repeat_policy() {
    // This is the only caller of the process-local warning gate in this test binary.
    assert!(fixed_stars_warning(EngineId::LibEphemeris, 3, 1, Some("fixture-catalog")).is_none());
    assert!(fixed_stars_warning(EngineId::Swiss, 0, 0, None).is_none());
    assert!(fixed_stars_warning(EngineId::Swiss, 3, 3, None).is_none());

    let partial = fixed_stars_warning(EngineId::Swiss, 3, 1, Some("fixture-catalog")).unwrap();
    assert!(partial.starts_with(
        "Only 1 of 3 requested fixed stars could be calculated with the swisseph backend;"
    ));
    assert!(partial.contains("KERYKEION_EPHE_PATH (currently: fixture-catalog)."));
    assert!(fixed_stars_warning(EngineId::Swiss, 3, 1, Some("fixture-catalog")).is_none());

    for path in [None, Some("")] {
        let none = fixed_stars_warning(EngineId::Swiss, 3, 0, path).unwrap();
        assert!(none.starts_with(
            "Only 0 of 3 requested fixed stars could be calculated with the swisseph backend;"
        ));
        assert!(none.contains("KERYKEION_EPHE_PATH (currently: <unset>)."));
    }
}
