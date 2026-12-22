//! Typed subject document, presentation, acquisition and diagnostic boundaries.

use super::{SyntheticBackend, input};
use kerykeion_core::backend::{HouseRequest, HouseRing, HouseService, PositionRequest};
use kerykeion_core::foundation::enums::ZodiacType;
use kerykeion_core::foundation::models::Subject;
use kerykeion_core::foundation::points::AstrologicalPoint;
use kerykeion_core::subjects::subject::preparation::{
    CalculationHooks, LiveLotProducts, LiveSubjectHooks, LuminaryEvent, SubjectMappingEvent,
    SubjectPositionSample, SubjectProducer, SubjectProducerEvent, Validated,
    planet_reader::ArabicPartFormulas, sect,
};
use kerykeion_core::subjects::subject::{
    BirthData, CalculationEffect, PreparedSubject, SubjectStarReader, SubjectStarSample,
    dated_subject_from_model_document, subject_from_model_document_with, validate_subject_model,
};
use kerykeion_core::{KerykeionError, Result};
use std::cell::{Cell, RefCell};

#[test]
fn dated_subject_documents_require_sect_and_admit_non_strict_numbers() {
    let prepared = PreparedSubject::from_civil_offset(&input(), 0).unwrap();
    let expected = prepared
        .calculate(&SyntheticBackend::default())
        .result
        .unwrap();
    let mut document = serde_json::to_value(&expected).unwrap();
    document["year"] = serde_json::Value::String("1990".into());
    let actual: Box<Subject> = dated_subject_from_model_document(&document).unwrap();
    assert_eq!(*actual, expected);

    document["is_diurnal"] = serde_json::Value::Null;
    assert_eq!(
        dated_subject_from_model_document(&document).unwrap_err(),
        KerykeionError::InvalidConfiguration(
            "is_diurnal must not be null in an AstrologicalSubjectModel".into()
        )
    );
    document.as_object_mut().unwrap().remove("is_diurnal");
    assert_eq!(
        dated_subject_from_model_document(&document).unwrap_err(),
        KerykeionError::InvalidConfiguration("missing field `is_diurnal`".into())
    );
}

#[test]
fn subject_document_derivation_precedes_decoder_and_model_guards() {
    let prepared = PreparedSubject::from_civil_offset(&input(), 0).unwrap();
    let model = prepared
        .calculate(&SyntheticBackend::default())
        .result
        .unwrap();
    assert_eq!(validate_subject_model(model.clone()).unwrap(), model);
    let mut document = serde_json::to_value(&model).unwrap();
    document["second_house"]["abs_pos"] = document["first_house"]["abs_pos"].clone();
    document
        .as_object_mut()
        .unwrap()
        .remove("coincident_house_cusps");

    let decoded = Box::new(model.clone());
    let owner = std::ptr::from_ref(decoded.as_ref());
    let returned = subject_from_model_document_with(&document, |projected| {
        assert_eq!(
            projected["coincident_house_cusps"],
            serde_json::json!([[1, 2]])
        );
        Ok(decoded)
    })
    .unwrap();
    assert!(std::ptr::eq(owner, returned.as_ref()));

    let decode_error = KerykeionError::InternalError("caller decoder refused".into());
    assert_eq!(
        subject_from_model_document_with(&document, |_| Err::<Subject, _>(decode_error.clone()))
            .unwrap_err(),
        decode_error
    );

    let mut rejected = model;
    rejected.zodiac_type = ZodiacType::Sidereal;
    rejected.sidereal_mode = None;
    rejected.coincident_house_cusps = vec![vec![1]];
    let first = validate_subject_model(rejected.clone()).unwrap_err();
    assert_eq!(
        first,
        kerykeion_core::subjects::subject::check_coincident_groups(&[vec![1]]).unwrap_err()
    );
    assert_eq!(
        subject_from_model_document_with(&document, |_| Ok(Box::new(rejected.clone())))
            .unwrap_err(),
        first
    );
    rejected.coincident_house_cusps.clear();
    assert_eq!(
        validate_subject_model(rejected).unwrap_err(),
        KerykeionError::InvalidConfiguration(
            "sidereal_mode is required when zodiac_type='Sidereal'.".into()
        )
    );
}

#[test]
fn civil_branch_and_sect_comparison_keep_original_scalars_and_errors() {
    let admitted = chrono::NaiveDate::from_ymd_opt(2000, 2, 29)
        .unwrap()
        .and_hms_opt(3, 4, 5)
        .unwrap();
    let validated: Validated<chrono::NaiveDateTime> = Validated::Ce(admitted);
    let Validated::Ce(local) = validated else {
        panic!("a CE branch must carry the accepted civil value");
    };
    assert_eq!(local, admitted);
    let events = RefCell::new(Vec::new());
    let measured = sect::classify(
        || {
            events.borrow_mut().push("acquire");
            Ok::<_, &str>(-0.5_f64)
        },
        |value| {
            events.borrow_mut().push("compare");
            assert_eq!(value.to_bits(), (-0.5_f64).to_bits());
            Ok(value >= 0.0)
        },
        |_| panic!("a measured nocturnal result has no failure"),
    )
    .unwrap();
    assert!(!measured);
    assert_eq!(*events.borrow(), ["acquire", "compare"]);

    for acquire_fails in [false, true] {
        events.borrow_mut().clear();
        let refused = sect::classify(
            || {
                events.borrow_mut().push("acquire");
                if acquire_fails {
                    Err("acquisition failed")
                } else {
                    Ok(0.0_f64)
                }
            },
            |_| {
                events.borrow_mut().push("compare");
                Err("comparison failed")
            },
            |cause| {
                events.borrow_mut().push("fallback");
                assert_eq!(
                    cause,
                    if acquire_fails {
                        "acquisition failed"
                    } else {
                        "comparison failed"
                    }
                );
                Err::<bool, _>("fallback refused")
            },
        )
        .unwrap_err();
        assert_eq!(refused, "fallback refused");
        if acquire_fails {
            assert_eq!(*events.borrow(), ["acquire", "fallback"]);
        } else {
            assert_eq!(*events.borrow(), ["acquire", "compare", "fallback"]);
        }
    }
}

#[test]
fn house_and_sect_notifications_publish_exact_ordered_payloads() {
    struct RingProducer;

    impl SubjectProducer for RingProducer {
        fn houses(&mut self, request: &HouseRequest) -> Result<Option<HouseRing>> {
            let mut ring = SyntheticBackend::default().houses(request)?;
            ring.cusps[1] = ring.cusps[0];
            ring.coincident_cusps = vec![vec![1, 2]];
            Ok(Some(ring))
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

    let prepared = PreparedSubject::from_civil_offset(&input(), 0).unwrap();
    let stages = RefCell::new(Vec::new());
    let mut mapping = |event: &SubjectMappingEvent| {
        if let SubjectMappingEvent::HouseRing(groups) = event {
            assert_eq!(groups, &[vec![1_u8, 2]]);
            stages.borrow_mut().push("ring");
        }
        Ok(())
    };
    let mut expected_cusps: [f64; 12] = std::array::from_fn(|index| 10.0 + index as f64 * 30.0);
    expected_cusps[1] = expected_cusps[0];
    let mut luminaries = |event: &LuminaryEvent| {
        match event {
            LuminaryEvent::Houses(cusps) => {
                assert_eq!(cusps.map(f64::to_bits), expected_cusps.map(f64::to_bits));
                assert!(!event.captures_houses());
                stages.borrow_mut().push("cusps");
            }
            LuminaryEvent::Begin => {
                assert!(event.captures_houses());
                stages.borrow_mut().push("begin");
            }
            LuminaryEvent::Sect(diurnal) => {
                assert!(!*diurnal);
                assert!(!event.captures_houses());
                stages.borrow_mut().push("sect");
            }
            _ => (),
        }
        Ok(())
    };
    let outcome = prepared.calculate_with_execution(
        &SyntheticBackend::default(),
        kerykeion_core::subjects::subject::SubjectExecution::new(
            &mut |_| Ok(()),
            &mut |_, magnitude| Ok(magnitude),
        )
        .with_live(LiveSubjectHooks {
            ordinary_models: true,
            luminaries: Some(&mut luminaries),
            ..Default::default()
        })
        .with_mapping(Some(&mut mapping))
        .with_producers(Some(&mut RingProducer)),
    );
    let subject = outcome.result.unwrap();
    assert_eq!(subject.coincident_house_cusps, vec![vec![1, 2]]);
    assert_eq!(subject.is_diurnal, Some(false));
    assert_eq!(*stages.borrow(), ["ring", "cusps", "sect", "begin"]);
}

#[test]
fn complete_lot_products_supersede_formulas_and_preserve_provenance_policy() {
    struct Lots {
        keep_provenance: bool,
        calls: Cell<usize>,
        definitions_read: Cell<usize>,
    }

    impl ArabicPartFormulas for Lots {
        fn parts(
            &self,
        ) -> &[kerykeion_core::subjects::subject::preparation::planet_reader::ArabicPartDefinition]
        {
            self.definitions_read.set(self.definitions_read.get() + 1);
            &[]
        }

        fn formula(&self, _: usize, _: bool, _: &[f64]) -> Result<f64> {
            panic!("complete products bypass formula evaluation");
        }
    }

    impl SubjectProducer for Lots {
        fn presents_provenance(&self) -> bool {
            self.keep_provenance
        }

        fn arabic_parts(
            &mut self,
            filter: &[AstrologicalPoint],
            julian_day: f64,
        ) -> Result<Option<LiveLotProducts>> {
            self.calls.set(self.calls.get() + 1);
            use AstrologicalPoint::{Mercury, Moon, ParsFortunae, ParsSpiritus, Sun};
            assert_eq!(filter, &[Sun, Moon, ParsFortunae]);
            assert!(julian_day.is_finite());
            Ok(Some(LiveLotProducts {
                prerequisites: vec![(
                    Mercury,
                    SubjectPositionSample {
                        longitude: 116.125,
                        latitude: 2.25,
                        speed: 1.125,
                        declination: -10.0,
                        source: Some("Moshier".into()),
                        precision_class: Some("analytical".into()),
                        requested_source: Some("Swiss".into()),
                    },
                )],
                lots: vec![
                    (ParsSpiritus, 40.25, vec![Mercury]),
                    (ParsFortunae, 60.25, vec![Mercury]),
                ],
            }))
        }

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

    use AstrologicalPoint::{Moon, ParsFortunae, ParsSpiritus, Sun};
    let prepared = PreparedSubject::from_civil_offset(
        &BirthData {
            active_points: Some(vec![Sun, Moon, ParsFortunae]),
            ..input()
        },
        0,
    )
    .unwrap();
    for keep_provenance in [true, false] {
        let backend = SyntheticBackend::default();
        let mut producer = Lots {
            keep_provenance,
            calls: Cell::new(0),
            definitions_read: Cell::new(0),
        };
        let subject = prepared
            .calculate_with_execution(
                &backend,
                kerykeion_core::subjects::subject::SubjectExecution::new(
                    &mut |_| Ok(()),
                    &mut |_, magnitude| Ok(magnitude),
                )
                .with_producers(Some(&mut producer)),
            )
            .result
            .unwrap();
        assert_eq!(producer.calls.get(), 1);
        assert_eq!(producer.definitions_read.get(), 1);
        assert!(
            subject
                .active_points
                .ends_with(&[ParsSpiritus, ParsFortunae])
        );
        assert_eq!(
            subject.pars_fortunae.unwrap().abs_pos.to_bits(),
            60.25_f64.to_bits()
        );
        assert_eq!(
            subject.pars_spiritus.unwrap().abs_pos.to_bits(),
            40.25_f64.to_bits()
        );
        let mercury = subject.mercury.unwrap();
        assert_eq!(mercury.abs_pos.to_bits(), 116.125_f64.to_bits());
        assert_eq!(
            mercury.source.as_deref(),
            keep_provenance.then_some("Moshier")
        );
        assert_eq!(
            mercury.precision_class.as_deref(),
            keep_provenance.then_some("analytical")
        );
        assert_eq!(subject.ephemeris_warnings.len(), 1);
        let warning = &subject.ephemeris_warnings[0];
        assert_eq!(warning.point_name, "Mercury");
        assert_eq!(warning.body_id, 2);
        assert_eq!(warning.code, "ephemeris_source_fallback");
        assert_eq!(
            warning.message,
            "requested Swiss data but the backend served Moshier; the position uses the served source"
        );
        assert_eq!(backend.calls.get(), 3);
    }
}

#[test]
fn provided_trace_rows_reach_debug_in_canonical_order_and_stop_on_sink_error() {
    struct Trace {
        calls: usize,
        refusal: KerykeionError,
    }

    impl SubjectProducer for Trace {
        fn trace_sources(&mut self) -> Option<Result<Vec<(i32, String)>>> {
            Some(Ok(vec![
                (1, "SPK".into()),
                (0, "LEB".into()),
                (999, "unknown".into()),
            ]))
        }
        fn trace_debug<'a>(
            &mut self,
            subject: &str,
            rows: &mut dyn Iterator<Item = (&'a str, f64, &'a str)>,
        ) -> Result<()> {
            self.calls += 1;
            assert_eq!(subject, "Ada");
            let words = rows
                .map(|(point, longitude, source)| (point, longitude.to_bits(), source))
                .collect::<Vec<_>>();
            assert_eq!(
                words,
                [
                    ("Sun", 100.0_f64.to_bits(), "LEB"),
                    ("Moon", 101.0_f64.to_bits(), "SPK"),
                ]
            );
            Err(self.refusal.clone())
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

    let prepared = PreparedSubject::from_civil_offset(&input(), 0).unwrap();
    let mut trace = Trace {
        calls: 0,
        refusal: KerykeionError::InternalError("trace sink refused".into()),
    };
    let mut completion = || panic!("an earlier trace error must stop the group before cleanup");
    let outcome = prepared.calculate_with_execution(
        &SyntheticBackend::default(),
        kerykeion_core::subjects::subject::SubjectExecution::new(
            &mut |_| Ok(()),
            &mut |_, magnitude| Ok(magnitude),
        )
        .with_hooks(CalculationHooks {
            star_completion: Some(&mut completion),
            ..Default::default()
        })
        .with_live(LiveSubjectHooks {
            ordinary_models: true,
            ..Default::default()
        })
        .with_producers(Some(&mut trace)),
    );
    assert_eq!(trace.calls, 1);
    assert_eq!(outcome.result.unwrap_err(), trace.refusal);
}

#[test]
fn captured_star_samples_and_native_diagnostics_preserve_their_owned_values() {
    struct Presenter(Vec<String>);
    impl SubjectProducer for Presenter {
        fn presents_fixed_star_warnings(&self) -> bool {
            true
        }
        fn fixed_star_warning(&mut self, message: &str) -> Result<()> {
            self.0.push(message.to_owned());
            Ok(())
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

    let prepared = PreparedSubject::from_civil_offset(
        &BirthData {
            active_fixed_stars: Some(vec![
                "Regulus".into(),
                "Absent_Star".into(),
                "Reader_Error".into(),
            ]),
            ..input()
        },
        0,
    )
    .unwrap();
    let calls = RefCell::new(Vec::new());
    let mut read_star = |name: &str, query: &str, request: &PositionRequest| {
        calls.borrow_mut().push(name.to_owned());
        assert_eq!(request.body.raw(), -1);
        assert_eq!(
            request.julian_day.to_bits(),
            prepared.julian_day().to_bits()
        );
        assert_eq!(query, name.replace('_', " "));
        match name {
            "Regulus" => Ok(Some(SubjectStarSample {
                longitude: 46.25,
                latitude: Some(5.125),
                speed: -2.5,
                declination: Some(-12.125),
                magnitude: Some(1.25),
                source: None,
                precision_class: None,
            })),
            "Absent_Star" => Ok(None),
            "Reader_Error" => Err(KerykeionError::BackendFailure(
                "selected star read refused".into(),
            )),
            _ => panic!("unexpected catalog name {name}"),
        }
    };
    let reader: &mut SubjectStarReader<'_> = &mut read_star;
    let mut producer = Presenter(Vec::new());
    let outcome = prepared.calculate_with_execution(
        &SyntheticBackend::default(),
        kerykeion_core::subjects::subject::SubjectExecution::new(
            &mut |_| Ok(()),
            &mut |name, magnitude| {
                assert_eq!(name, "Regulus");
                assert_eq!(magnitude, Some(1.25));
                calls.borrow_mut().push("magnitude".into());
                Ok(Some(1.5))
            },
        )
        .with_star_reader(Some(reader))
        .with_producers(Some(&mut producer)),
    );
    assert_eq!(
        *calls.borrow(),
        ["Regulus", "magnitude", "Absent_Star", "Reader_Error"]
    );
    let subject = outcome.result.unwrap();
    assert_eq!(subject.fixed_stars.len(), 1);
    let sample = &subject.fixed_stars[0];
    assert_eq!(sample.name, "Regulus");
    assert_eq!(
        sample.ecliptic_latitude.map(f64::to_bits),
        Some(5.125_f64.to_bits())
    );
    assert_eq!(
        sample.declination.map(f64::to_bits),
        Some((-12.125_f64).to_bits())
    );
    assert_eq!(sample.speed.map(f64::to_bits), Some((-2.5_f64).to_bits()));
    assert_eq!(sample.magnitude.map(f64::to_bits), Some(1.5_f64.to_bits()));
    assert_eq!(
        producer.0,
        [
            "Could not calculate Reader_Error (Reader Error) position: Ephemeris backend failure: selected star read refused"
        ]
    );
    assert_eq!(
        outcome.effects,
        [CalculationEffect::FixedStarsIncomplete {
            attempted: 3,
            calculated: 1
        }]
    );
}
