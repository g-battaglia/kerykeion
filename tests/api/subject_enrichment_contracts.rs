//! Opt-in subject enrichments and their typed producer diagnostics.

use super::{HostIsoPaths, SyntheticBackend, input};
use kerykeion_core::analysis::vedic::enrichment::Diagnostic;
use kerykeion_core::backend::{
    EphemerisSource, GauquelinRing, HorizontalPosition, HorizontalRequest, PositionRequest,
};
use kerykeion_core::foundation::enums::ZodiacType;
use kerykeion_core::foundation::models::{NutationObliquity, PolarHouseFallback};
use kerykeion_core::foundation::points::AstrologicalPoint;
use kerykeion_core::foundation::systems::SiderealMode;
use kerykeion_core::subjects::location::{
    CitySearchQuery, DEFAULT_GEONAMES_USERNAME, GEONAMES_DEFAULT_USERNAME_WARNING,
    GeonamesTransport, TimezoneQuery, TransportError,
};
use kerykeion_core::subjects::subject::preparation::{
    CalculationHooks, LiveSubjectHooks, SubjectPositionSample, SubjectProducer,
    SubjectProducerEvent,
};
use kerykeion_core::subjects::subject::{
    BirthData, CurrentData, HostSubjectError, PreparedSubject,
    prepare_complete_current_host_with_transport_and_warning,
};
use kerykeion_core::{KerykeionError, Result};
use std::cell::{Cell, RefCell};

#[test]
fn request_nakshatra_options_feed_exact_diagnostic_and_borrowed_table() {
    struct Presenter {
        table: Vec<(String, String)>,
        calls: RefCell<Vec<&'static str>>,
        refuse: bool,
    }
    impl SubjectProducer for Presenter {
        fn nakshatra_table(&self) -> Option<&[(String, String)]> {
            self.calls.borrow_mut().push("table");
            Some(&self.table)
        }

        fn nakshatra_diagnostic(&mut self, diagnostic: &Diagnostic) -> Result<()> {
            self.calls.borrow_mut().push("diagnostic");
            let Diagnostic::Selected {
                mode,
                zodiac,
                offset,
            } = *diagnostic
            else {
                panic!("a tropical cast must use the requested mansion-only rotation");
            };
            assert_eq!(mode, SiderealMode::Lahiri);
            assert_eq!(zodiac, ZodiacType::Tropical);
            assert_eq!(offset.to_bits(), 24.0_f64.to_bits());
            if self.refuse {
                Err(KerykeionError::InternalError(
                    "mansion diagnostic refused".into(),
                ))
            } else {
                Ok(())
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

    let mut producer = Presenter {
        table: (1..=27)
            .map(|index| (format!("mansion {index}"), format!("deity {index}")))
            .collect(),
        calls: RefCell::new(Vec::new()),
        refuse: false,
    };
    let mut data = BirthData {
        nakshatra_ayanamsa: Some(SiderealMode::Lahiri),
        ..input()
    };
    for enabled in [false, true] {
        data.calculate_nakshatra = enabled;
        let prepared = PreparedSubject::from_civil_offset(&data, 0).unwrap();
        let subject = prepared
            .calculate_with_execution(
                &SyntheticBackend::default(),
                kerykeion_core::subjects::subject::SubjectExecution::new(
                    &mut |_| Ok(()),
                    &mut |_, value| Ok(value),
                )
                .with_producers(Some(&mut producer)),
            )
            .result
            .unwrap();
        let sun = subject.sun.unwrap();
        assert_eq!(sun.abs_pos.to_bits(), 100.0_f64.to_bits());
        if enabled {
            assert_eq!(subject.nakshatra_ayanamsa, Some(SiderealMode::Lahiri));
            assert_eq!(
                subject.nakshatra_ayanamsa_value.map(f64::to_bits),
                Some(24.0_f64.to_bits())
            );
            assert_eq!(sun.nakshatra.as_deref(), Some("mansion 6"));
            assert_eq!(sun.nakshatra_number, Some(6));
            assert_eq!(*producer.calls.borrow(), ["diagnostic", "table"]);
        } else {
            assert_eq!(subject.nakshatra_ayanamsa, None);
            assert!(sun.nakshatra.is_none());
            assert!(producer.calls.borrow().is_empty());
        }
    }

    producer.calls.borrow_mut().clear();
    producer.refuse = true;
    let error = PreparedSubject::from_civil_offset(&data, 0)
        .unwrap()
        .calculate_with_execution(
            &SyntheticBackend::default(),
            kerykeion_core::subjects::subject::SubjectExecution::new(
                &mut |_| Ok(()),
                &mut |_, value| Ok(value),
            )
            .with_producers(Some(&mut producer)),
        )
        .result
        .unwrap_err();
    assert_eq!(
        error,
        KerykeionError::InternalError("mansion diagnostic refused".into())
    );
    assert_eq!(*producer.calls.borrow(), ["diagnostic"]);
}

#[test]
fn local_space_uses_captured_rotation_when_native_metadata_is_absent() {
    struct Producer {
        offsets: Cell<usize>,
        planets: Vec<u64>,
    }
    impl SubjectProducer for Producer {
        fn local_space_ayanamsa(&mut self) -> Result<Option<f64>> {
            self.offsets.set(self.offsets.get() + 1);
            Ok(Some(22.0))
        }

        fn horizontal(
            &mut self,
            request: &HorizontalRequest,
        ) -> Result<Option<HorizontalPosition>> {
            if request.ecliptic_latitude.to_bits() == 1.0_f64.to_bits() {
                self.planets.push(request.tropical_longitude.to_bits());
            }
            Ok(Some(HorizontalPosition {
                azimuth: 23.125,
                altitude: -4.25,
            }))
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

    let data = BirthData {
        zodiac_type: ZodiacType::Sidereal,
        sidereal_mode: Some(SiderealMode::Lahiri),
        calculate_local_space: true,
        ..input()
    };
    let prepared = PreparedSubject::from_civil_offset(&data, 0).unwrap();
    let mut producer = Producer {
        offsets: Cell::new(0),
        planets: Vec::new(),
    };
    let mut publish = || Ok(());
    let subject = prepared
        .calculate_with_execution(
            &SyntheticBackend::default(),
            kerykeion_core::subjects::subject::SubjectExecution::new(
                &mut |_| Ok(()),
                &mut |_, value| Ok(value),
            )
            .with_hooks(CalculationHooks {
                ayanamsa: Some(&mut publish),
                ..Default::default()
            })
            .with_producers(Some(&mut producer)),
        )
        .result
        .unwrap();
    assert_eq!(producer.offsets.get(), 1);
    producer.planets.sort_unstable();
    assert_eq!(producer.planets, [122.0_f64.to_bits(), 123.0_f64.to_bits()]);
    assert!(subject.ayanamsa_value.is_none());
    let sun = subject.sun.unwrap();
    assert_eq!(sun.abs_pos.to_bits(), 100.0_f64.to_bits());
    assert_eq!(sun.azimuth.map(f64::to_bits), Some(23.125_f64.to_bits()));
    assert_eq!(
        sun.altitude_above_horizon.map(f64::to_bits),
        Some((-4.25_f64).to_bits())
    );
}

#[test]
fn gauquelin_and_nutation_events_keep_words_and_exact_failure_diagnostics() {
    type RingEvent = (Vec<f64>, Option<PolarHouseFallback>);
    struct Producer {
        rings: Vec<RingEvent>,
        nutation: Vec<NutationObliquity>,
        failures: Vec<String>,
        stages: Vec<&'static str>,
    }
    impl SubjectProducer for Producer {
        fn event(&mut self, event: &SubjectProducerEvent) -> Result<()> {
            match event {
                SubjectProducerEvent::Gauquelin { cusps, polar } => {
                    self.rings.push((cusps.clone(), polar.clone()));
                }
                SubjectProducerEvent::NutationBegin => self.stages.push("begin"),
                SubjectProducerEvent::Nutation(words) => {
                    self.stages.push("nutation");
                    self.nutation.push(words.clone());
                }
                SubjectProducerEvent::NutationFailed(error) => {
                    self.stages.push("failed");
                    self.failures.push(error.clone());
                }
                _ => (),
            }
            Ok(())
        }
        fn gauquelin_requested(&mut self) -> Result<bool> {
            Ok(true)
        }
        fn nutation_requested(&mut self) -> Result<bool> {
            self.stages.push("gate");
            Ok(true)
        }
    }

    let cusps = std::array::from_fn(|index| 350.123456 - index as f64 * 10.0);
    let ring = GauquelinRing {
        cusps,
        polar_fallback: Some(PolarHouseFallback {
            strategy: "clamp_latitude".into(),
            requested_house_system_identifier: "G".into(),
            requested_house_system_name: None,
            used_house_system_identifier: "G".into(),
            used_house_system_name: None,
            latitude: 70.0,
            used_latitude: 65.0,
            threshold: Some(66.0),
            obliquity: Some(24.0),
            affects: vec!["backend ring".into()],
            message: "native ring scope".into(),
        }),
        source: EphemerisSource::Analytical,
        source_is_requested: true,
    };
    let words = NutationObliquity {
        true_obliquity: 23.4375,
        mean_obliquity: 23.46875,
        nutation_longitude: -0.015625,
        nutation_obliquity: -0.03125,
    };
    let prepared = PreparedSubject::from_civil_offset(
        &BirthData {
            lat: Some(70.0),
            ..input()
        },
        0,
    )
    .unwrap();
    for (raw_motion, cache) in [(false, true), (false, false), (true, true)] {
        let backend = SyntheticBackend {
            gauquelin_fixture: Some(ring.clone()),
            nutation_fixture: cache.then(|| words.clone()),
            ..Default::default()
        };
        let mut producer = Producer {
            rings: Vec::new(),
            nutation: Vec::new(),
            failures: Vec::new(),
            stages: Vec::new(),
        };
        let mut copied = 0;
        let mut copy = |_: &kerykeion_core::subjects::subject::preparation::LuminaryUpdates| {
            copied += 1;
            Ok(())
        };
        let subject = prepared
            .calculate_with_execution(
                &backend,
                kerykeion_core::subjects::subject::SubjectExecution::new(
                    &mut |_| Ok(()),
                    &mut |_, value| Ok(value),
                )
                .with_live(LiveSubjectHooks {
                    raw_motion,
                    model_copy: Some(&mut copy),
                    ..Default::default()
                })
                .with_producers(Some(&mut producer)),
            )
            .result
            .unwrap();
        assert_eq!(copied, 1);
        let [(raw_cusps, polar)] = producer.rings.as_slice() else {
            panic!("one successful observer ring must produce one event");
        };
        assert_eq!(
            raw_cusps
                .iter()
                .map(|value| value.to_bits())
                .collect::<Vec<_>>(),
            cusps.map(f64::to_bits)
        );
        let polar = polar.as_ref().unwrap();
        assert_eq!(
            polar.affects,
            ["gauquelin_sector_cusps", "gauquelin_sectors"]
        );
        assert_eq!(polar.used_latitude.to_bits(), 65.0_f64.to_bits());
        assert_eq!(subject.lat.to_bits(), 70.0_f64.to_bits());
        assert!(subject.polar_house_fallbacks.contains(polar));
        assert_eq!(
            subject.gauquelin_sector_cusps.as_ref().unwrap()[0].to_bits(),
            350.1235_f64.to_bits()
        );

        if raw_motion {
            assert!(producer.stages.is_empty());
            assert!(producer.nutation.is_empty());
            assert!(producer.failures.is_empty());
            assert!(subject.nutation.is_none());
        } else if cache {
            assert_eq!(producer.stages, ["gate", "begin", "nutation"]);
            assert_eq!(producer.nutation.as_slice(), std::slice::from_ref(&words));
            assert_eq!(subject.nutation, Some(words.clone()));
            assert!(producer.failures.is_empty());
        } else {
            assert_eq!(producer.stages, ["gate", "begin", "failed"]);
            assert_eq!(
                producer.failures,
                [
                    "Unsupported capability: ecliptic nutation words: this backend serves no ECL_NUT composition"
                ]
            );
            assert!(subject.nutation.is_none());
        }
    }
}

#[test]
fn ordinary_optional_position_error_reaches_sink_before_omission() {
    struct Producer {
        stages: Vec<&'static str>,
        refuse: bool,
    }

    impl SubjectProducer for Producer {
        fn typed_position(
            &mut self,
            request: &PositionRequest,
        ) -> Option<Result<SubjectPositionSample>> {
            (request.point == AstrologicalPoint::Chiron).then(|| {
                self.stages.push("position");
                Err(KerykeionError::BackendFailure(
                    "supplied Chiron position".into(),
                ))
            })
        }

        fn optional_position_error(&mut self, point: &str, error: &KerykeionError) -> Result<()> {
            assert_eq!(point, "Chiron");
            assert_eq!(
                error,
                &KerykeionError::BackendFailure("supplied Chiron position".into())
            );
            self.stages.push("optional");
            if self.refuse {
                Err(KerykeionError::InternalError(
                    "optional sink refused".into(),
                ))
            } else {
                Ok(())
            }
        }
        fn omission_diagnostic(&mut self, _: &str, _: &KerykeionError) -> Result<()> {
            self.stages.push("omission");
            Ok(())
        }
        fn event(&mut self, event: &SubjectProducerEvent) -> Result<()> {
            if let SubjectProducerEvent::Warning(warning) = event {
                assert_eq!(warning.point_name, "Chiron");
                self.stages.push("warning");
            }
            Ok(())
        }
        fn gauquelin_requested(&mut self) -> Result<bool> {
            Ok(false)
        }
        fn nutation_requested(&mut self) -> Result<bool> {
            Ok(false)
        }
    }

    let mut data = input();
    data.active_points
        .as_mut()
        .unwrap()
        .push(AstrologicalPoint::Chiron);
    let prepared = PreparedSubject::from_civil_offset(&data, 0).unwrap();
    for refuse in [false, true] {
        let mut producer = Producer {
            stages: Vec::new(),
            refuse,
        };
        let backend = SyntheticBackend {
            fail_chiron: true,
            ..Default::default()
        };
        let result = prepared
            .calculate_with_execution(
                &backend,
                kerykeion_core::subjects::subject::SubjectExecution::new(
                    &mut |_| Ok(()),
                    &mut |_, value| Ok(value),
                )
                .with_producers(Some(&mut producer)),
            )
            .result;
        assert_eq!(backend.calls.get(), 3);
        if refuse {
            assert_eq!(
                result.unwrap_err(),
                KerykeionError::InternalError("optional sink refused".into())
            );
            assert_eq!(producer.stages, ["position", "optional"]);
        } else {
            let subject = result.unwrap();
            assert!(subject.chiron.is_none());
            assert_eq!(subject.ephemeris_warnings.len(), 1);
            assert_eq!(
                producer.stages,
                ["position", "optional", "omission", "warning"]
            );
        }
    }
}

#[test]
fn birth_warning_suppression_leaves_the_same_selected_geonames_request() {
    struct RejectingTransport(Cell<usize>);

    impl GeonamesTransport for RejectingTransport {
        fn cache_namespace(&self) -> String {
            // A request-local artificial negative never has a cached response.
            format!("rust_api:rejected_geonames_warning:{}", std::process::id())
        }

        fn search_city(
            &self,
            _: &CitySearchQuery,
        ) -> std::result::Result<serde_json::Value, TransportError> {
            panic!("complete coordinates use only the timezone service")
        }

        fn timezone_for(
            &self,
            query: &TimezoneQuery,
        ) -> std::result::Result<serde_json::Value, TransportError> {
            assert_eq!(query.username, DEFAULT_GEONAMES_USERNAME);
            self.0.set(self.0.get() + 1);
            Err(TransportError::new("synthetic timezone transport refused"))
        }
    }

    let fixture = HostIsoPaths::new();
    let transport = RejectingTransport(Cell::new(0));
    let warnings = RefCell::new(Vec::new());
    for suppressed in [false, true] {
        let data = CurrentData {
            birth: BirthData {
                tz_str: None,
                online: true,
                geonames_username: Some(DEFAULT_GEONAMES_USERNAME.into()),
                suppress_geonames_warning: suppressed,
                ..input()
            },
            now_utc: Some("2023-10-29T01:30:17Z".parse().unwrap()),
        };
        let error = prepare_complete_current_host_with_transport_and_warning(
            &data,
            &transport,
            &fixture.paths,
            &|message| {
                warnings.borrow_mut().push(message.to_owned());
                Ok(())
            },
        )
        .unwrap_err();
        assert!(matches!(
            error,
            HostSubjectError::Subject(KerykeionError::NetworkError(_))
        ));
    }
    assert_eq!(*warnings.borrow(), [GEONAMES_DEFAULT_USERNAME_WARNING]);
    assert_eq!(transport.0.get(), 2);
}
