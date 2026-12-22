//! Bounded orchestration evidence for resolved inputs and degraded outcomes.
//! Synthetic backend answers prove order/error semantics, never astronomy.

use super::{
    BirthData, CalculationEffect, ChartConfiguration, PreparedSubject, create_subject, pipeline,
    request, resolve,
};
use crate::backend::diagnostics::{CoverageService, TraceScope, TraceService};
use crate::backend::*;
use crate::configuration::settings::BodyId;
use crate::foundation::enums::HouseName;
use crate::foundation::error::{KerykeionError, Result};
use crate::foundation::points::AstrologicalPoint;
use crate::subjects::location::LocationData;
use std::cell::{Cell, RefCell};

fn input() -> BirthData {
    BirthData {
        year: Some(2023),
        month: Some(6),
        day: Some(15),
        hour: Some(14),
        minute: Some(30),
        lng: Some(12.5),
        lat: Some(41.9),
        tz_str: Some("Europe/Rome".into()),
        active_points: Some(vec![AstrologicalPoint::Sun, AstrologicalPoint::Moon]),
        ..BirthData::default()
    }
}

fn prepared(
    data: &BirthData,
    now: impl FnOnce() -> chrono::DateTime<chrono::Utc>,
) -> Result<request::ResolvedSubjectRequest> {
    let config = ChartConfiguration {
        zodiac_type: data.zodiac_type,
        sidereal_mode: data.sidereal_mode,
        ..ChartConfiguration::default()
    }
    .validate_with_nakshatra_flag(data.calculate_nakshatra)?;
    let location = LocationData {
        city: "Rome".into(),
        nation: "IT".into(),
        lng: 12.5,
        lat: 41.9,
        tz_str: data.tz_str.clone().unwrap(),
        altitude: None,
        city_data: None,
    };
    resolve::resolve_request(data, &config, &location, data.lmt_offset_seconds, now)
}

fn clock() -> chrono::DateTime<chrono::Utc> {
    "2023-10-29T00:30:45Z".parse().unwrap()
}

#[test]
fn resolved_partial_components_use_one_subject_zone_clock_capture() {
    let calls = Cell::new(0);
    let mut data = input();
    data.month = None;
    data.day = None;
    data.hour = None;
    data.minute = None;
    data.seconds = 17;
    data.is_dst = Some(true);
    let req = prepared(&data, || {
        calls.set(calls.get() + 1);
        clock()
    })
    .unwrap();
    assert_eq!(calls.get(), 1);
    assert_eq!(
        (
            req.civil.year,
            req.civil.month,
            req.civil.day,
            req.civil.hour,
            req.civil.minute
        ),
        (2023, 10, 29, 2, 30)
    );
    assert_eq!(req.moment.local_iso, "2023-10-29T02:30:17+02:00");
}

#[test]
fn legacy_point_refusal_precedes_clock_and_timezone() {
    let mut data = input();
    data.active_points = Some(vec![]);
    data.tz_str = Some("Not/AZone".into());
    let error = prepared(&data, || panic!("point refusal must precede clock")).unwrap_err();
    assert!(matches!(error, KerykeionError::EmptyActivePoints(_)));
}

#[test]
fn resolved_bce_ignores_offset_hook_and_keeps_julian_lmt() {
    let mut data = input();
    data.year = Some(0);
    let first = prepared(&data, clock).unwrap();
    data.lmt_offset_seconds = Some(3600);
    let second = prepared(&data, clock).unwrap();
    assert_eq!(first.moment, second.moment);
    assert_eq!(first.civil.year, 0);
}

#[test]
fn resolved_offset_preserves_fold_without_relocalization() {
    let mut data = input();
    data.month = Some(10);
    data.day = Some(29);
    data.hour = Some(2);
    assert!(matches!(
        prepared(&data, clock),
        Err(KerykeionError::AmbiguousWallTime(_))
    ));
    data.lmt_offset_seconds = Some(7200);
    let req = prepared(&data, clock).unwrap();
    assert_eq!(req.moment.utc_iso, "2023-10-29T00:30:00+00:00");
}

#[test]
fn resolved_invalid_zone_precedes_invalid_calendar_component() {
    let mut data = input();
    data.month = Some(13);
    data.tz_str = Some("Not/AZone".into());
    assert!(matches!(
        prepared(&data, clock),
        Err(KerykeionError::UnknownTimezone(_))
    ));
}

#[test]
fn native_omission_diagnostic_precedes_public_record_and_propagates_sink_failure() {
    use super::preparation::{SubjectProducer, SubjectProducerEvent};
    struct Producer {
        stages: Vec<&'static str>,
        fail: bool,
    }
    impl SubjectProducer for Producer {
        fn omission_diagnostic(&mut self, point: &str, error: &KerykeionError) -> Result<()> {
            assert_eq!(point, "Chiron");
            assert_eq!(
                error,
                &KerykeionError::BackendFailure("injected position failure".into())
            );
            self.stages.push("omission log");
            if self.fail {
                Err(KerykeionError::InternalError("owned omission sink".into()))
            } else {
                Ok(())
            }
        }
        fn event(&mut self, event: &SubjectProducerEvent) -> Result<()> {
            if let SubjectProducerEvent::Warning(warning) = event {
                assert_eq!(warning.point_name, "Chiron");
                self.stages.push("public warning");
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
    for fail in [false, true] {
        let backend = Backend {
            optional_failure: true,
            ..Default::default()
        };
        let mut data = input();
        data.active_points
            .as_mut()
            .unwrap()
            .push(AstrologicalPoint::Chiron);
        let prepared = PreparedSubject::from_civil_offset(&data, 0).unwrap();
        let mut producer = Producer {
            stages: Vec::new(),
            fail,
        };
        let outcome = prepared.calculate_with_execution(
            &backend,
            crate::subjects::subject::SubjectExecution::new(
                &mut |_| Ok(()),
                &mut |_, magnitude| Ok(magnitude),
            )
            .with_producers(Some(&mut producer)),
        );
        if fail {
            assert_eq!(
                outcome.result.unwrap_err(),
                KerykeionError::InternalError("owned omission sink".into())
            );
            assert_eq!(producer.stages, ["omission log"]);
        } else {
            let result = outcome.result.unwrap();
            assert!(result.chiron.is_none());
            assert_eq!(result.ephemeris_warnings.len(), 1);
            assert_eq!(producer.stages, ["omission log", "public warning"]);
        }
        assert_eq!(
            backend
                .events
                .borrow()
                .iter()
                .filter(|stage| **stage == "position")
                .count(),
            3,
            "diagnostic delivery must not repeat an acquisition"
        );
    }
}

#[test]
fn supplied_omission_coverage_preserves_absence_errors_and_stage_order() {
    use super::preparation::{SubjectProducer, SubjectProducerEvent};
    use crate::backend::diagnostics::BodyCoverage;

    struct Producer {
        coverage: Result<Option<BodyCoverage>>,
        stages: Vec<&'static str>,
    }
    impl SubjectProducer for Producer {
        fn omission_diagnostic(&mut self, _: &str, _: &KerykeionError) -> Result<()> {
            self.stages.push("diagnostic");
            Ok(())
        }
        fn omission_coverage(&mut self, body: i32, _: f64) -> Option<Result<Option<BodyCoverage>>> {
            assert_eq!(body, 15);
            self.stages.push("coverage");
            Some(self.coverage.clone())
        }
        fn event(&mut self, event: &SubjectProducerEvent) -> Result<()> {
            if matches!(event, SubjectProducerEvent::Warning(_)) {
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
    let window = |jd_start, jd_end| BodyCoverage {
        jd_start,
        jd_end,
        precision_class: "supplied".into(),
        reviewed: false,
    };
    let failure = KerykeionError::InternalError("supplied coverage failure".into());
    let cases = [
        Ok(None),
        Ok(Some(window(-1e10, 1e10))),
        Ok(Some(window(10.0, 20.0))),
        Err(failure.clone()),
    ];
    for (index, coverage) in cases.into_iter().enumerate() {
        let backend = Backend {
            optional_failure: true,
            ..Default::default()
        };
        let mut data = input();
        data.active_points
            .as_mut()
            .unwrap()
            .push(AstrologicalPoint::Chiron);
        let prepared = PreparedSubject::from_civil_offset(&data, 0).unwrap();
        let mut producer = Producer {
            coverage,
            stages: Vec::new(),
        };
        let outcome = prepared.calculate_with_execution(
            &backend,
            crate::subjects::subject::SubjectExecution::new(
                &mut |_| Ok(()),
                &mut |_, magnitude| Ok(magnitude),
            )
            .with_producers(Some(&mut producer)),
        );
        if index == 3 {
            assert_eq!(outcome.result.unwrap_err(), failure);
            assert_eq!(producer.stages, ["diagnostic", "coverage"]);
        } else {
            let result = outcome.result.unwrap();
            assert!(result.chiron.is_none());
            assert_eq!(result.ephemeris_warnings.len(), 1);
            let warning = &result.ephemeris_warnings[0];
            assert_eq!(
                warning.code,
                if index == 2 {
                    "date_outside_ephemeris_coverage"
                } else {
                    "ephemeris_calculation_failed"
                }
            );
            assert_eq!(
                warning.coverage_start_jd,
                match index {
                    1 => Some(-1e10),
                    2 => Some(10.0),
                    _ => None,
                }
            );
            assert_eq!(producer.stages, ["diagnostic", "coverage", "warning"]);
        }
        assert_eq!(
            backend.coverage_calls.get(),
            0,
            "supplied coverage, absence and errors must not fall back to native metadata"
        );
    }
}

#[test]
fn supplied_optional_position_cancellation_aborts_without_diagnostics_or_coverage() {
    use super::preparation::{SubjectPositionSample, SubjectProducer};
    struct Producer;
    impl SubjectProducer for Producer {
        fn typed_position(
            &mut self,
            request: &PositionRequest,
        ) -> Option<Result<SubjectPositionSample>> {
            (request.point == AstrologicalPoint::Chiron).then(|| {
                Err(KerykeionError::from_callback(
                    crate::foundation::error::CallbackKind::Interrupted,
                    "supplied cancellation".into(),
                    std::io::Error::other("supplied cancellation"),
                ))
            })
        }
        fn event(&mut self, event: &super::preparation::SubjectProducerEvent) -> Result<()> {
            assert!(
                !matches!(event, super::preparation::SubjectProducerEvent::Warning(_)),
                "cancellation must not construct an omission warning"
            );
            Ok(())
        }
        fn optional_position_error(&mut self, _: &str, _: &KerykeionError) -> Result<()> {
            panic!("cancellation must not enter optional-data error handling")
        }
        fn omission_diagnostic(&mut self, _: &str, _: &KerykeionError) -> Result<()> {
            panic!("cancellation must not emit an omission diagnostic")
        }
        fn gauquelin_requested(&mut self) -> Result<bool> {
            Ok(false)
        }
        fn nutation_requested(&mut self) -> Result<bool> {
            Ok(false)
        }
    }
    let backend = Backend::default();
    let mut data = input();
    data.active_points
        .as_mut()
        .unwrap()
        .push(AstrologicalPoint::Chiron);
    let prepared = PreparedSubject::from_civil_offset(&data, 0).unwrap();
    let outcome = prepared.calculate_with_execution(
        &backend,
        crate::subjects::subject::SubjectExecution::new(&mut |_| Ok(()), &mut |_, magnitude| {
            Ok(magnitude)
        })
        .with_producers(Some(&mut Producer)),
    );
    assert!(outcome.result.is_err_and(|error| error.is_interruption()));
    assert_eq!(backend.coverage_calls.get(), 0);
    assert_eq!(
        backend
            .events
            .borrow()
            .iter()
            .filter(|stage| **stage == "position")
            .count(),
        2,
        "a supplied cancellation must never retry its position natively"
    );
}

#[derive(Default)]
struct Backend {
    house_failure: bool,
    polar_house_fallback: bool,
    ayanamsa_failure: bool,
    sect_failure: bool,
    required_failure: bool,
    optional_failure: bool,
    optional_body_failure: Option<AstrologicalPoint>,
    distinct_luminary_positions: bool,
    events: RefCell<Vec<&'static str>>,
    scope_active: Cell<bool>,
    scope_entries: Cell<usize>,
    coverage_calls: Cell<usize>,
    trace: Option<std::collections::BTreeMap<i32, String>>,
}

impl PositionService for Backend {
    fn engine(&self) -> EngineId {
        EngineId::LibEphemeris
    }
    fn position(&self, request: &PositionRequest) -> Result<EclipticPosition> {
        self.events.borrow_mut().push("position");
        if self.required_failure
            || self.optional_body_failure == Some(request.point)
            || (self.optional_failure && request.point == AstrologicalPoint::Chiron)
        {
            return Err(KerykeionError::BackendFailure(
                "injected position failure".into(),
            ));
        }
        let (longitude, latitude, longitude_speed, declination) =
            match (self.distinct_luminary_positions, request.point) {
                (true, AstrologicalPoint::Sun) => (100.0, -0.0, 1.125, 5.25),
                (true, AstrologicalPoint::Moon) => (101.0, -1.5, 12.75, -8.125),
                _ => (100.0 + request.body.raw() as f64, 1.0, 1.0, 5.0),
            };
        Ok(EclipticPosition {
            longitude,
            latitude,
            distance: 1.0,
            longitude_speed,
            latitude_speed: 0.0,
            distance_speed: 0.0,
            declination,
            source: EphemerisSource::Analytical,
            precision_class: PrecisionClass::Analytical,
            source_is_requested: true,
        })
    }
}
impl HouseService for Backend {
    fn engine(&self) -> EngineId {
        EngineId::LibEphemeris
    }
    fn houses(&self, request: &HouseRequest) -> Result<HouseRing> {
        self.events.borrow_mut().push("houses");
        if self.house_failure {
            return Err(KerykeionError::BackendFailure(
                "injected house failure".into(),
            ));
        }
        Ok(HouseRing {
            cusps: std::array::from_fn(|i| 10.0 + i as f64 * 30.0),
            cusp_speeds: [0.0; 12],
            ascendant: 10.0,
            medium_coeli: 280.0,
            ascendant_speed: 0.0,
            medium_coeli_speed: 0.0,
            vertex: 190.0,
            angle_houses: vec![
                ("ascendant".into(), HouseName::FirstHouse),
                ("medium_coeli".into(), HouseName::TenthHouse),
            ],
            coincident_cusps: vec![],
            polar_fallback: self.polar_house_fallback.then(|| {
                crate::foundation::models::PolarHouseFallback {
                    strategy: "clamp_latitude".into(),
                    requested_house_system_identifier: "P".into(),
                    requested_house_system_name: Some("Placidus".into()),
                    used_house_system_identifier: "P".into(),
                    used_house_system_name: Some("Placidus".into()),
                    latitude: 87.5,
                    used_latitude: 65.0,
                    threshold: None,
                    obliquity: None,
                    affects: vec!["house_cusps".into()],
                    message: "synthetic polar fallback".into(),
                }
            }),
            effective_system: request.system,
            effective_system_name: "Placidus".into(),
            source: EphemerisSource::Analytical,
            source_is_requested: true,
        })
    }
}
impl StarService for Backend {
    fn engine(&self) -> EngineId {
        EngineId::LibEphemeris
    }
    fn star(&self, _: &str, _: &PositionRequest) -> Result<StarPosition> {
        unreachable!()
    }
}
impl ObserverService for Backend {
    fn engine(&self) -> EngineId {
        EngineId::LibEphemeris
    }
    fn sun_altitude(&self, _: f64, _: f64, _: f64, _: f64) -> Result<SunAltitude> {
        self.events.borrow_mut().push("sect");
        if self.sect_failure {
            Err(KerykeionError::BackendFailure(
                "injected sect failure".into(),
            ))
        } else {
            Ok(SunAltitude { altitude: -10.0 })
        }
    }
    fn horizontal(&self, _: &HorizontalRequest) -> Result<HorizontalPosition> {
        unreachable!()
    }
    fn gauquelin_sector(&self, _: &GauquelinSectorRequest) -> Result<f64> {
        unreachable!()
    }
    fn gauquelin_ring(&self, _: &GauquelinRingRequest) -> Result<GauquelinRing> {
        unreachable!()
    }
}
impl SiderealService for Backend {
    fn engine(&self) -> EngineId {
        EngineId::LibEphemeris
    }
    fn ayanamsa(&self, _: f64, _: SiderealModeWithParams) -> Result<f64> {
        self.events.borrow_mut().push("ayanamsa");
        if self.ayanamsa_failure {
            return Err(KerykeionError::BackendFailure("ayanamsa failed".into()));
        }
        Ok(24.0)
    }
}
impl EquatorialService for Backend {
    fn engine(&self) -> EngineId {
        EngineId::LibEphemeris
    }
    fn equatorial(&self, _: &EquatorialRequest) -> Result<EquatorialPosition> {
        unreachable!()
    }
}
impl TimeAngleService for Backend {
    fn engine(&self) -> EngineId {
        EngineId::LibEphemeris
    }
    fn true_obliquity(&self, _: f64) -> Result<f64> {
        Ok(23.44)
    }
    fn greenwich_sidereal_time_hours(&self, _: f64) -> Result<f64> {
        Ok(6.0)
    }
}
impl ReturnCrossingService for Backend {
    fn engine(&self) -> EngineId {
        EngineId::LibEphemeris
    }
    fn solar_crossing(&self, _: &ReturnCrossingRequest) -> Result<f64> {
        unreachable!()
    }
    fn lunar_crossing(&self, _: &ReturnCrossingRequest) -> Result<f64> {
        unreachable!()
    }
    fn lunar_node_crossing(&self, _: &ReturnCrossingRequest) -> Result<LunarNodeCrossing> {
        unreachable!()
    }
    fn heliocentric_crossing(&self, _: &ReturnCrossingRequest, _: BodyId) -> Result<f64> {
        unreachable!()
    }
}
impl DataIdentityService for Backend {
    fn engine(&self) -> EngineId {
        EngineId::LibEphemeris
    }
    fn data_identity(&self) -> DataIdentity {
        DataIdentity {
            engine: EngineId::LibEphemeris,
            source: EphemerisSource::Analytical,
            data_path: None,
            source_is_requested: true,
            requested_source: EphemerisSource::Analytical,
            requested_data_path: None,
        }
    }
}
impl CoverageService for Backend {
    fn engine(&self) -> EngineId {
        EngineId::LibEphemeris
    }
    fn body_coverage(&self, _: i32, _: f64) -> Option<crate::backend::diagnostics::BodyCoverage> {
        self.coverage_calls.set(self.coverage_calls.get() + 1);
        None
    }
}
struct Scope<'a>(&'a Cell<bool>);
impl TraceScope for Scope<'_> {}
impl Drop for Scope<'_> {
    fn drop(&mut self) {
        self.0.set(false);
    }
}
impl TraceService for Backend {
    fn engine(&self) -> EngineId {
        EngineId::LibEphemeris
    }
    fn trace_results(&self) -> Option<std::collections::BTreeMap<i32, String>> {
        self.trace.clone()
    }
    fn begin_trace_scope(&self) -> Option<Box<dyn TraceScope + '_>> {
        assert!(!self.scope_active.replace(true));
        self.scope_entries.set(self.scope_entries.get() + 1);
        Some(Box::new(Scope(&self.scope_active)))
    }
}

#[test]
fn explicit_bridge_does_not_require_the_rust_timezone_database() {
    let mut data = input();
    data.tz_str = Some("Caller/OwnedTimezone".into());
    let request = PreparedSubject::from_civil_offset(&data, 7200).unwrap();
    let backend = Backend::default();
    let first = request.calculate(&backend).result.unwrap();
    data.year = Some(2000);
    let second = request.calculate(&backend).result.unwrap();
    assert_eq!(first, second);
    assert_eq!(first.tz_str, "Caller/OwnedTimezone");
    assert!(!backend.scope_active.get());
}

#[test]
fn calculation_entries_without_optional_hooks_share_results_order_and_one_trace_scope() {
    // Each public entry configures its own call. With optional hooks absent,
    // all entries must retain the default executor's backend order and effects.
    let entries: [fn(&PreparedSubject, &Backend) -> super::CalculationOutcome; 11] = [
        |request, backend| request.calculate(backend),
        |request, backend| request.calculate_observing(backend, |_| Ok(())),
        |request, backend| {
            request.calculate_with_star_magnitudes(backend, |_| Ok(()), |_, native| Ok(native))
        },
        |request, backend| {
            request.calculate_with_star_readers(backend, |_| Ok(()), |_, native| Ok(native), None)
        },
        |request, backend| {
            request.calculate_with_late_star_selection(
                backend,
                |_| Ok(()),
                |_, native| Ok(native),
                None,
                None,
            )
        },
        |request, backend| {
            request.calculate_with_star_hooks(
                backend,
                |_| Ok(()),
                |_, native| Ok(native),
                None,
                None,
                None,
            )
        },
        |request, backend| {
            request.calculate_with_projection(
                backend,
                |_| Ok(()),
                |_, native| Ok(native),
                None,
                Default::default(),
            )
        },
        |request, backend| {
            request.calculate_with_luminaries(
                backend,
                |_| Ok(()),
                |_, native| Ok(native),
                None,
                Default::default(),
                None,
            )
        },
        |request, backend| {
            request.calculate_with_lunar(
                backend,
                |_| Ok(()),
                |_, native| Ok(native),
                None,
                Default::default(),
                Default::default(),
            )
        },
        |request, backend| {
            request.calculate_with_execution(
                backend,
                crate::subjects::subject::SubjectExecution::new(
                    &mut |_| Ok(()),
                    &mut |_, native| Ok(native),
                ),
            )
        },
        |request, backend| {
            request.calculate_with_execution(
                backend,
                crate::subjects::subject::SubjectExecution::new(
                    &mut |_| Ok(()),
                    &mut |_, native| Ok(native),
                ),
            )
        },
    ];
    let resolved = prepared(&input(), clock).unwrap();
    let request = PreparedSubject::from_complete_request(resolved.clone());
    for (sect_failure, required_failure) in [(false, false), (true, false), (true, true)] {
        let backend = Backend {
            sect_failure,
            required_failure,
            ..Backend::default()
        };
        let expected = pipeline::execute(&backend, resolved.clone());
        let expected_events = backend.events.replace(Vec::new());
        for entry in entries {
            let scopes_before = backend.scope_entries.get();
            let outcome = entry(&request, &backend);
            assert_eq!(outcome.result, expected.result);
            assert_eq!(outcome.effects, expected.effects);
            assert_eq!(*backend.events.borrow(), expected_events);
            assert_eq!(backend.scope_entries.get(), scopes_before + 1);
            assert!(!backend.scope_active.get());
            backend.events.borrow_mut().clear();
        }
    }
}

#[test]
fn explicit_bridge_refuses_incomplete_or_nonfinite_inputs() {
    let mut data = input();
    data.minute = None;
    assert!(PreparedSubject::from_civil_offset(&data, 0).is_err());
    data.minute = Some(30);
    data.lng = Some(f64::NAN);
    assert!(PreparedSubject::from_civil_offset(&data, 0).is_err());
}

#[test]
fn observer_runs_before_required_positions_and_can_abort_with_evidence() {
    let backend = Backend {
        sect_failure: true,
        ..Backend::default()
    };
    let request = PreparedSubject::from_civil_offset(&input(), 7200).unwrap();
    let mut calls = 0;
    let outcome = request.calculate_observing(&backend, |effect| {
        calls += 1;
        assert!(matches!(effect, CalculationEffect::AssumedDiurnal(_)));
        assert_eq!(&*backend.events.borrow(), &["houses", "sect"]);
        Err(KerykeionError::InternalError("observer refused".into()))
    });
    assert_eq!(calls, 1);
    assert_eq!(
        outcome.result.unwrap_err(),
        KerykeionError::InternalError("observer refused".into())
    );
    assert_eq!(outcome.effects.len(), 1);
    assert!(!backend.scope_active.get());
    assert_eq!(&*backend.events.borrow(), &["houses", "sect"]);
}

#[test]
fn late_star_selection_follows_geometry_and_precedes_planets() {
    let backend = Backend::default();
    let prepared = PreparedSubject::from_civil_offset(&input(), 7200).unwrap();
    let outcome = prepared.calculate_with_late_star_selection(
        &backend,
        |_| Ok(()),
        |_, native| Ok(native),
        None,
        Some(&mut || {
            assert_eq!(&*backend.events.borrow(), &["houses", "sect"]);
            backend.events.borrow_mut().push("selection");
            Ok(Vec::new())
        }),
    );
    assert!(outcome.result.is_ok());
    assert_eq!(
        &backend.events.borrow()[..4],
        &["houses", "sect", "selection", "position"]
    );
    assert!(!backend.scope_active.get());
}

#[test]
fn late_star_selection_abort_preserves_effects_and_restores_trace() {
    let backend = Backend {
        sect_failure: true,
        ..Backend::default()
    };
    let prepared = PreparedSubject::from_civil_offset(&input(), 7200).unwrap();
    let outcome = prepared.calculate_with_late_star_selection(
        &backend,
        |_| {
            backend.events.borrow_mut().push("observer");
            Ok(())
        },
        |_, native| Ok(native),
        None,
        Some(&mut || {
            backend.events.borrow_mut().push("selection");
            Err(KerykeionError::InternalError("selection refused".into()))
        }),
    );
    assert_eq!(
        outcome.result.unwrap_err(),
        KerykeionError::InternalError("selection refused".into())
    );
    assert_eq!(outcome.effects.len(), 1);
    assert_eq!(
        &*backend.events.borrow(),
        &["houses", "sect", "observer", "selection"]
    );
    assert!(!backend.scope_active.get());
}

#[test]
fn late_star_selection_is_not_called_after_house_or_observer_refusal() {
    for house_failure in [true, false] {
        let backend = Backend {
            house_failure,
            sect_failure: true,
            ..Backend::default()
        };
        let prepared = PreparedSubject::from_civil_offset(&input(), 7200).unwrap();
        let outcome = prepared.calculate_with_late_star_selection(
            &backend,
            |_| Err(KerykeionError::InternalError("observer refused".into())),
            |_, native| Ok(native),
            None,
            Some(&mut || panic!("selector must not run after prior stage refusal")),
        );
        assert!(outcome.result.is_err());
        assert!(!backend.scope_active.get());
        assert_eq!(
            &*backend.events.borrow(),
            if house_failure {
                &["houses"][..]
            } else {
                &["houses", "sect"][..]
            }
        );
    }
}

#[test]
fn late_star_selection_shares_reader_query_policy_and_does_not_mutate_request() {
    let prepared = PreparedSubject::from_civil_offset(&input(), 7200).unwrap();
    let backend = Backend::default();
    let mut names = Vec::new();
    let outcome = prepared.calculate_with_late_star_selection(
        &backend,
        |_| Ok(()),
        |_, native| Ok(native),
        Some(&mut |name, query, _| {
            names.push((name.to_owned(), query.to_owned()));
            Ok(None)
        }),
        Some(&mut || {
            Ok(vec![
                " Regulus ".into(),
                "regulus".into(),
                "Alpha_Centauri".into(),
            ])
        }),
    );
    assert!(outcome.result.unwrap().fixed_stars.is_empty());
    assert_eq!(
        names,
        [
            ("Regulus".into(), "Regulus".into()),
            ("Alpha_Centauri".into(), "Alpha Centauri".into())
        ]
    );
    assert!(matches!(
        outcome.effects.as_slice(),
        [CalculationEffect::FixedStarsIncomplete {
            attempted: 2,
            calculated: 0
        }]
    ));
    assert!(
        prepared
            .calculate(&Backend::default())
            .result
            .unwrap()
            .fixed_stars
            .is_empty()
    );
}

#[test]
fn entered_trace_can_suppress_a_group_observer_error_without_losing_its_effect() {
    use super::preparation::{CalculationHooks, SubjectProducer, SubjectProducerEvent};
    struct TraceDecision {
        entered: bool,
        finishes: usize,
        error: Option<KerykeionError>,
        effect_count: usize,
    }
    impl SubjectProducer for TraceDecision {
        fn event(&mut self, _: &SubjectProducerEvent) -> Result<()> {
            Ok(())
        }
        fn gauquelin_requested(&mut self) -> Result<bool> {
            Ok(false)
        }
        fn nutation_requested(&mut self) -> Result<bool> {
            Ok(false)
        }
        fn trace_begin(&mut self) -> Result<bool> {
            Ok(self.entered)
        }
        fn trace_finish(
            &mut self,
            error: Option<KerykeionError>,
            effects: &[CalculationEffect],
        ) -> Result<()> {
            self.finishes += 1;
            self.error = error;
            self.effect_count = effects.len();
            Ok(()) // Explicitly suppress only a group error offered to this hook.
        }
    }
    let prepared = PreparedSubject::from_civil_offset(&input(), 7200).unwrap();
    for entered in [false, true] {
        let backend = Backend::default();
        let mut producer = TraceDecision {
            entered,
            finishes: 0,
            error: None,
            effect_count: 0,
        };
        let completions = Cell::new(0);
        let refusal = KerykeionError::InternalError("group observer refused".into());
        let outcome = prepared.calculate_with_execution(
            &backend,
            crate::subjects::subject::SubjectExecution::new(
                &mut |_| Err(refusal.clone()),
                &mut |_, value| Ok(value),
            )
            .with_star_reader(Some(&mut |_, _, _| Ok(None)))
            .with_hooks(CalculationHooks {
                star_selector: Some(&mut || Ok(vec!["Regulus".into()])),
                star_completion: Some(&mut || {
                    completions.set(completions.get() + 1);
                    Ok(())
                }),
                ..Default::default()
            })
            .with_producers(Some(&mut producer)),
        );
        assert!(matches!(
            outcome.effects.as_slice(),
            [CalculationEffect::FixedStarsIncomplete {
                attempted: 1,
                calculated: 0
            }]
        ));
        assert_eq!(producer.finishes, usize::from(entered));
        assert_eq!(completions.get(), usize::from(entered));
        if entered {
            assert!(outcome.result.is_ok());
            assert_eq!(producer.error, Some(refusal));
            assert_eq!(producer.effect_count, 1);
        } else {
            assert_eq!(outcome.result.unwrap_err(), refusal);
            assert!(producer.error.is_none());
        }
        assert!(!backend.scope_active.get());
    }
}

#[test]
fn star_completion_follows_incomplete_observer_and_precedes_sidereal_work() {
    let mut data = input();
    data.zodiac_type = crate::foundation::enums::ZodiacType::Sidereal;
    data.sidereal_mode = Some(crate::foundation::systems::SiderealMode::Lahiri);
    let prepared = PreparedSubject::from_civil_offset(&data, 7200).unwrap();
    let backend = Backend::default();
    let outcome = prepared.calculate_with_star_hooks(
        &backend,
        |effect| {
            assert!(matches!(
                effect,
                CalculationEffect::FixedStarsIncomplete { .. }
            ));
            backend.events.borrow_mut().push("warning");
            Ok(())
        },
        |_, native| Ok(native),
        Some(&mut |_, _, _| {
            backend.events.borrow_mut().push("star");
            Ok(None)
        }),
        Some(&mut || Ok(vec!["Regulus".into()])),
        Some(&mut || {
            backend.events.borrow_mut().push("cleanup");
            Ok(())
        }),
    );
    assert!(outcome.result.is_ok());
    let events = backend.events.borrow();
    let star = events.iter().position(|e| *e == "star").unwrap();
    assert_eq!(
        &events[star..star + 4],
        &["star", "warning", "cleanup", "ayanamsa"]
    );
    assert!(!backend.scope_active.get());
}

#[test]
fn star_completion_failure_aborts_enrichment_and_preserves_warning() {
    let prepared = PreparedSubject::from_civil_offset(&input(), 7200).unwrap();
    let backend = Backend::default();
    let outcome = prepared.calculate_with_star_hooks(
        &backend,
        |_| Ok(()),
        |_, native| Ok(native),
        Some(&mut |_, _, _| Ok(None)),
        Some(&mut || Ok(vec!["Regulus".into()])),
        Some(&mut || Err(KerykeionError::InternalError("cleanup failed".into()))),
    );
    assert_eq!(
        outcome.result.unwrap_err(),
        KerykeionError::InternalError("cleanup failed".into())
    );
    assert!(matches!(
        outcome.effects.as_slice(),
        [CalculationEffect::FixedStarsIncomplete { .. }]
    ));
    assert!(!backend.scope_active.get());
}

#[test]
fn star_completion_is_skipped_after_reader_or_warning_refusal() {
    let prepared = PreparedSubject::from_civil_offset(&input(), 7200).unwrap();
    for reader_fails in [true, false] {
        let backend = Backend::default();
        let outcome = prepared.calculate_with_star_hooks(
            &backend,
            |_| Err(KerykeionError::InternalError("warning refused".into())),
            |_, native| Ok(native),
            Some(&mut |_, _, _| {
                if reader_fails {
                    Err(KerykeionError::InternalError("reader refused".into()))
                } else {
                    Ok(None)
                }
            }),
            Some(&mut || Ok(vec!["Regulus".into()])),
            Some(&mut || panic!("cleanup must not run after a prior refusal")),
        );
        assert!(outcome.result.is_err());
        assert!(!backend.scope_active.get());
    }
}

#[test]
fn live_ayanamsa_projection_follows_cleanup_and_replaces_only_native_metadata() {
    let mut data = input();
    data.zodiac_type = crate::foundation::enums::ZodiacType::Sidereal;
    data.sidereal_mode = Some(crate::foundation::systems::SiderealMode::Lahiri);
    let prepared = PreparedSubject::from_civil_offset(&data, 7200).unwrap();
    let backend = Backend::default();
    let mut cleanup = || {
        backend.events.borrow_mut().push("cleanup");
        Ok(())
    };
    let mut project = || {
        assert_eq!(backend.events.borrow().last(), Some(&"cleanup"));
        backend.events.borrow_mut().push("projection");
        Ok(())
    };
    let outcome = prepared.calculate_with_projection(
        &backend,
        |_| Ok(()),
        |_, native| Ok(native),
        None,
        super::preparation::CalculationHooks {
            star_selector: None,
            star_completion: Some(&mut cleanup),
            ayanamsa: Some(&mut project),
        },
    );
    assert!(outcome.result.unwrap().ayanamsa_value.is_none());
    assert!(!backend.events.borrow().contains(&"ayanamsa"));
    assert!(!backend.scope_active.get());
}

#[test]
fn native_ayanamsa_fallback_reuses_shared_handler_and_retains_effect_before_abort() {
    let mut data = input();
    data.zodiac_type = crate::foundation::enums::ZodiacType::Sidereal;
    data.sidereal_mode = Some(crate::foundation::systems::SiderealMode::Lahiri);
    let prepared = PreparedSubject::from_civil_offset(&data, 7200).unwrap();
    let backend = Backend {
        ayanamsa_failure: true,
        ..Backend::default()
    };
    let outcome = prepared.calculate_observing(&backend, |effect| {
        assert!(matches!(effect, CalculationEffect::AyanamsaUnavailable(_)));
        Err(KerykeionError::InternalError("observer stopped".into()))
    });
    assert!(matches!(
        outcome.effects.as_slice(),
        [CalculationEffect::AyanamsaUnavailable(_)]
    ));
    assert_eq!(
        outcome.result.unwrap_err(),
        KerykeionError::InternalError("observer stopped".into())
    );
    assert!(!backend.scope_active.get());
}

#[test]
fn live_ayanamsa_projection_error_aborts_with_prior_effects_and_trace_restored() {
    let prepared = PreparedSubject::from_civil_offset(&input(), 7200).unwrap();
    let backend = Backend {
        sect_failure: true,
        ..Backend::default()
    };
    let mut project = || Err(KerykeionError::InternalError("projection stopped".into()));
    let outcome = prepared.calculate_with_projection(
        &backend,
        |_| Ok(()),
        |_, native| Ok(native),
        None,
        super::preparation::CalculationHooks {
            ayanamsa: Some(&mut project),
            ..Default::default()
        },
    );
    assert!(matches!(
        outcome.effects.as_slice(),
        [CalculationEffect::AssumedDiurnal(_)]
    ));
    assert_eq!(
        outcome.result.unwrap_err(),
        KerykeionError::InternalError("projection stopped".into())
    );
    assert!(!backend.scope_active.get());
}

#[test]
fn resolved_executor_replays_without_ambient_resolution() {
    let req = prepared(&input(), clock).unwrap();
    let backend = Backend::default();
    let one = pipeline::execute(&backend, req.clone());
    let two = pipeline::execute(&backend, req);
    assert_eq!(one.result.unwrap(), two.result.unwrap());
    assert!(one.effects.is_empty());
    assert_eq!(
        &backend.events.borrow()[..3],
        &["houses", "sect", "position"]
    );
}

#[test]
fn sect_assumption_is_distinct_from_a_measured_nocturnal_result() {
    let req = prepared(&input(), clock).unwrap();
    let measured = pipeline::execute(&Backend::default(), req.clone());
    assert_eq!(measured.result.unwrap().is_diurnal, Some(false));
    assert!(measured.effects.is_empty());
    let assumed = pipeline::execute(
        &Backend {
            sect_failure: true,
            ..Backend::default()
        },
        req,
    );
    assert_eq!(assumed.result.unwrap().is_diurnal, Some(true));
    assert_eq!(
        assumed.effects,
        vec![CalculationEffect::AssumedDiurnal(
            KerykeionError::BackendFailure("injected sect failure".into())
        )]
    );
}

#[test]
fn sect_evidence_survives_a_later_required_failure() {
    let backend = Backend {
        sect_failure: true,
        required_failure: true,
        ..Backend::default()
    };
    let outcome = pipeline::execute(&backend, prepared(&input(), clock).unwrap());
    assert!(outcome.result.is_err());
    assert!(matches!(
        outcome.effects.as_slice(),
        [CalculationEffect::AssumedDiurnal(_)]
    ));
    assert_eq!(
        &backend.events.borrow()[..3],
        &["houses", "sect", "position"]
    );
}

#[test]
fn optional_failure_still_warns_and_omits_instead_of_aborting() {
    let mut data = input();
    data.active_points
        .as_mut()
        .unwrap()
        .push(AstrologicalPoint::Chiron);
    let outcome = pipeline::execute(
        &Backend {
            optional_failure: true,
            ..Backend::default()
        },
        prepared(&data, clock).unwrap(),
    );
    let subject = outcome.result.unwrap();
    assert!(!subject.active_points.contains(&AstrologicalPoint::Chiron));
    assert_eq!(subject.ephemeris_warnings.len(), 1);
}

/// All four Lots keep their prerequisites available without selecting extra points.
#[test]
fn lot_prerequisites_are_stored_without_expanding_the_selection() {
    use AstrologicalPoint::{Ascendant, Jupiter, Moon, Saturn, Sun, Venus};

    for (lot, first, second) in [
        (AstrologicalPoint::ParsFortunae, Moon, Sun),
        (AstrologicalPoint::ParsSpiritus, Sun, Moon),
        (AstrologicalPoint::ParsAmoris, Venus, Sun),
        (AstrologicalPoint::ParsFidei, Jupiter, Saturn),
    ] {
        let mut data = input();
        data.active_points = Some(vec![lot]);
        let subject = pipeline::execute(&Backend::default(), prepared(&data, clock).unwrap())
            .result
            .unwrap();
        for point in [lot, Ascendant, first, second] {
            assert!(subject.point(point).is_some(), "{lot} needs {point}");
        }
        assert_eq!(subject.active_points, [lot]);
    }
}

/// Requested axes follow the calculated bodies and Lots exactly once in house order.
#[test]
fn lot_selection_preserves_the_explicit_axes_and_their_order() {
    use AstrologicalPoint::{Ascendant, MediumCoeli, Moon, ParsFortunae, Sun};

    for (axes, expected) in [
        (vec![MediumCoeli], vec![MediumCoeli]),
        (vec![MediumCoeli, Ascendant], vec![Ascendant, MediumCoeli]),
        (vec![Ascendant], vec![Ascendant]),
        (vec![], vec![]),
    ] {
        let mut data = input();
        let mut points = vec![Sun, Moon, ParsFortunae];
        data.active_points = Some(axes.into_iter().chain(points.iter().copied()).collect());
        let subject = pipeline::execute(&Backend::default(), prepared(&data, clock).unwrap())
            .result
            .unwrap();
        points.extend(expected);
        assert_eq!(subject.active_points, points);
    }
}

#[test]
fn lot_only_required_prerequisite_failure_is_fatal() {
    let mut data = input();
    data.active_points = Some(vec![AstrologicalPoint::ParsFortunae]);
    let outcome = pipeline::execute(
        &Backend {
            required_failure: true,
            ..Backend::default()
        },
        prepared(&data, clock).unwrap(),
    );
    assert!(matches!(
        outcome.result,
        Err(KerykeionError::RequiredCalculationFailed { .. })
    ));
}

#[test]
fn lot_only_optional_prerequisite_failure_still_warns_and_omits() {
    let mut data = input();
    data.active_points = Some(vec![AstrologicalPoint::ParsAmoris]);
    let outcome = pipeline::execute(
        &Backend {
            optional_body_failure: Some(AstrologicalPoint::Venus),
            ..Backend::default()
        },
        prepared(&data, clock).unwrap(),
    );
    let subject = outcome.result.unwrap();
    assert!(subject.pars_amoris.is_none());
    assert!(
        !subject
            .active_points
            .contains(&AstrologicalPoint::ParsAmoris)
    );
    assert_eq!(subject.ephemeris_warnings.len(), 1);
}

#[test]
fn legacy_trace_scope_restores_after_resolution_and_calculation_errors() {
    let backend = Backend {
        required_failure: true,
        ..Backend::default()
    };
    let mut data = input();
    data.tz_str = Some("Not/AZone".into());
    assert!(create_subject(&backend, &data).is_err());
    assert!(!backend.scope_active.get());
    assert!(backend.events.borrow().is_empty());
    data.tz_str = Some("Europe/Rome".into());
    assert!(create_subject(&backend, &data).is_err());
    assert!(!backend.scope_active.get());
}

#[test]
fn luminary_events_follow_actual_house_and_point_production() {
    use super::preparation::LuminaryEvent;
    let prepared = PreparedSubject::from_civil_offset(&input(), 7200).unwrap();
    let backend = Backend {
        distinct_luminary_positions: true,
        ..Backend::default()
    };
    let mut samples = Vec::new();
    let mut projector = |event: &LuminaryEvent| {
        match event {
            LuminaryEvent::Houses(_) => {
                assert_eq!(backend.events.borrow().last(), Some(&"houses"));
                backend.events.borrow_mut().push("raw_houses");
            }
            LuminaryEvent::Begin => {
                assert_eq!(backend.events.borrow().last(), Some(&"sect"));
                backend.events.borrow_mut().push("raw_begin");
            }
            LuminaryEvent::Model(_)
            | LuminaryEvent::Sect(_)
            | LuminaryEvent::StarsBegin
            | LuminaryEvent::Star(_)
            | LuminaryEvent::StarsComplete => {
                panic!("old entry must not emit ordinary models")
            }
            LuminaryEvent::Point(sample) => {
                assert_eq!(backend.events.borrow().last(), Some(&"position"));
                samples.push(sample.clone());
                backend.events.borrow_mut().push("raw_point");
            }
        }
        Ok(())
    };
    let outcome = prepared.calculate_with_luminaries(
        &backend,
        |_| Ok(()),
        |_, value| Ok(value),
        None,
        Default::default(),
        Some(&mut projector),
    );
    assert!(outcome.result.is_ok());
    let expected = [
        ("Sun", [100.0_f64, -0.0, 1.125, 5.25]),
        ("Moon", [101.0, -1.5, 12.75, -8.125]),
    ];
    assert_eq!(samples.len(), expected.len());
    for (sample, (name, words)) in samples.iter().zip(expected) {
        assert_eq!(sample.name, name);
        assert_eq!(sample.julian_day.to_bits(), prepared.julian_day().to_bits());
        assert_eq!(
            [
                sample.longitude,
                sample.latitude,
                sample.speed,
                sample.declination
            ]
            .map(f64::to_bits),
            words.map(f64::to_bits)
        );
    }
    assert!(!backend.scope_active.get());
}

#[test]
fn luminary_projection_failure_aborts_before_later_metadata_and_restores_trace() {
    use super::preparation::LuminaryEvent;
    let prepared = PreparedSubject::from_civil_offset(&input(), 7200).unwrap();
    let backend = Backend::default();
    let mut projector = |event: &LuminaryEvent| {
        if matches!(event, LuminaryEvent::Point(_)) {
            Err(KerykeionError::InternalError("raw model failed".into()))
        } else {
            Ok(())
        }
    };
    let mut metadata = || panic!("metadata must not run after production failure");
    let outcome = prepared.calculate_with_luminaries(
        &backend,
        |_| Ok(()),
        |_, value| Ok(value),
        None,
        super::preparation::CalculationHooks {
            ayanamsa: Some(&mut metadata),
            ..Default::default()
        },
        Some(&mut projector),
    );
    assert_eq!(
        outcome.result.unwrap_err(),
        KerykeionError::InternalError("raw model failed".into())
    );
    assert!(!backend.scope_active.get());
}

#[test]
fn live_lunar_and_copy_share_pipeline_with_ordered_actual_deltas() {
    use super::preparation::{CalculationHooks, LiveSubjectHooks, LuminaryUpdates};
    let mut data = input();
    data.calculate_lunar_phase = true;
    data.calculate_dignities = true;
    let prepared = PreparedSubject::from_civil_offset(&data, 7200).unwrap();
    let backend = Backend::default();
    let stages = RefCell::new(Vec::new());
    let mut metadata = || {
        stages.borrow_mut().push("metadata");
        Ok(())
    };
    let mut lunar = || {
        assert_eq!(stages.borrow().last(), Some(&"metadata"));
        stages.borrow_mut().push("lunar");
        Ok(())
    };
    let mut copy = |updates: &LuminaryUpdates| {
        assert_eq!(stages.borrow().last(), Some(&"lunar"));
        assert_eq!(
            updates
                .iter()
                .map(|(key, _)| key.as_str())
                .collect::<Vec<_>>(),
            ["sun", "moon"]
        );
        for (_, fields) in updates {
            assert_eq!(fields.first().unwrap().0, "decan_number");
            assert_eq!(fields.last().unwrap().0, "motion_state");
        }
        stages.borrow_mut().push("copy");
        Ok(())
    };
    let outcome = prepared.calculate_with_lunar(
        &backend,
        |_| Ok(()),
        |_, value| Ok(value),
        None,
        CalculationHooks {
            ayanamsa: Some(&mut metadata),
            ..Default::default()
        },
        LiveSubjectHooks {
            ordinary_models: false,
            nakshatras: false,
            lunar: Some(&mut lunar),
            model_copy: Some(&mut copy),
            ..Default::default()
        },
    );
    assert!(outcome.result.unwrap().lunar_phase.is_none());
    assert_eq!(*stages.borrow(), ["metadata", "lunar", "copy"]);
    assert!(!backend.scope_active.get());
    assert!(
        prepared
            .calculate(&backend)
            .result
            .unwrap()
            .lunar_phase
            .is_some()
    );
}

#[test]
fn luminary_deltas_preserve_production_and_field_replacement_order() {
    use super::preparation::{record_luminary_update, register_luminary};
    let mut updates = Vec::new();
    register_luminary(&mut updates, "Moon");
    register_luminary(&mut updates, "Sun");
    record_luminary_update(&mut updates, "Moon", "first", serde_json::json!(1));
    record_luminary_update(&mut updates, "Mercury", "ignored", serde_json::json!(2));
    record_luminary_update(&mut updates, "Moon", "second", serde_json::json!(3));
    record_luminary_update(&mut updates, "Moon", "first", serde_json::json!(4));
    assert_eq!(
        updates,
        vec![
            (
                "moon".into(),
                vec![
                    ("first".into(), serde_json::json!(4)),
                    ("second".into(), serde_json::json!(3))
                ]
            ),
            ("sun".into(), Vec::new()),
        ]
    );
}

#[test]
fn live_lunar_failure_prevents_model_copy_and_restores_trace() {
    use super::preparation::LiveSubjectHooks;
    let prepared = PreparedSubject::from_civil_offset(&input(), 7200).unwrap();
    let backend = Backend::default();
    let marker = KerykeionError::InternalError("lunar aborted".into());
    let mut lunar = || Err(marker.clone());
    let mut copy = |_: &super::preparation::LuminaryUpdates| panic!("must not copy");
    let outcome = prepared.calculate_with_lunar(
        &backend,
        |_| Ok(()),
        |_, value| Ok(value),
        None,
        Default::default(),
        LiveSubjectHooks {
            ordinary_models: false,
            nakshatras: false,
            lunar: Some(&mut lunar),
            model_copy: Some(&mut copy),
            ..Default::default()
        },
    );
    assert_eq!(outcome.result.unwrap_err(), marker);
    assert!(!backend.scope_active.get());
}

#[test]
fn ordinary_producers_are_live_before_weekday_and_keep_optional_omissions() {
    use super::preparation::{CalculationHooks, LiveSubjectHooks, LuminaryEvent};
    let mut data = input();
    data.active_points = Some(vec![
        AstrologicalPoint::Sun,
        AstrologicalPoint::Moon,
        AstrologicalPoint::Mercury,
        AstrologicalPoint::Chiron,
    ]);
    let prepared = PreparedSubject::from_civil_offset(&data, 7200).unwrap();
    let backend = Backend {
        optional_body_failure: Some(AstrologicalPoint::Chiron),
        ..Backend::default()
    };
    let names = RefCell::new(Vec::new());
    let mut producer = |event: &LuminaryEvent| {
        match event {
            LuminaryEvent::Model(point) => names.borrow_mut().push(point.name.clone()),
            LuminaryEvent::Point(point) => names.borrow_mut().push(point.name.clone()),
            LuminaryEvent::Houses(_)
            | LuminaryEvent::Begin
            | LuminaryEvent::Sect(_)
            | LuminaryEvent::StarsBegin
            | LuminaryEvent::Star(_)
            | LuminaryEvent::StarsComplete => (),
        }
        Ok(())
    };
    let mut weekday = || {
        let names = names.borrow();
        assert!(names.contains(&"First_House".to_owned()));
        assert!(names.contains(&"Ascendant".to_owned()));
        assert!(names.contains(&"Sun".to_owned()));
        assert!(names.contains(&"Moon".to_owned()));
        assert!(names.contains(&"Mercury".to_owned()));
        assert!(!names.contains(&"Chiron".to_owned()));
        Ok(())
    };
    let outcome = prepared.calculate_with_lunar(
        &backend,
        |_| Ok(()),
        |_, value| Ok(value),
        None,
        CalculationHooks {
            ayanamsa: Some(&mut weekday),
            ..Default::default()
        },
        LiveSubjectHooks {
            luminaries: Some(&mut producer),
            ordinary_models: true,
            nakshatras: false,
            ..Default::default()
        },
    );
    let subject = outcome.result.unwrap();
    assert!(subject.mercury.is_some());
    assert!(subject.chiron.is_none());
    assert!(
        subject
            .ephemeris_warnings
            .iter()
            .any(|w| w.point_name == "Chiron")
    );
}

#[test]
fn source_mapping_stores_precede_constructors_cleanup_and_weekday() {
    use super::preparation::{
        CalculationHooks, LiveSubjectHooks, LuminaryEvent, SubjectMappingEvent,
    };
    let prepared = PreparedSubject::from_civil_offset(&input(), 7200).unwrap();
    let backend = Backend::default();
    let stages = RefCell::new(Vec::new());
    let selected = RefCell::new(Vec::new());
    let mut mapping = |event: &SubjectMappingEvent| {
        match event {
            SubjectMappingEvent::HouseRing(_) => stages.borrow_mut().push("ring"),
            SubjectMappingEvent::HouseNames => stages.borrow_mut().push("names"),
            SubjectMappingEvent::Selection(names) => {
                stages.borrow_mut().push("selection");
                *selected.borrow_mut() = names.clone();
            }
        }
        Ok(())
    };
    let mut points = |event: &LuminaryEvent| {
        if let LuminaryEvent::Model(point) = event {
            match point.name.as_str() {
                "First_House" => stages.borrow_mut().push("first"),
                "Twelfth_House" => stages.borrow_mut().push("twelfth"),
                "Ascendant" => stages.borrow_mut().push("ascendant"),
                _ => (),
            }
        }
        Ok(())
    };
    let mut complete = || {
        stages.borrow_mut().push("cleanup");
        Ok(())
    };
    let mut weekday = || {
        stages.borrow_mut().push("weekday");
        Ok(())
    };
    let outcome = prepared.calculate_with_execution(
        &backend,
        crate::subjects::subject::SubjectExecution::new(&mut |_| Ok(()), &mut |_, value| Ok(value))
            .with_hooks(CalculationHooks {
                star_completion: Some(&mut complete),
                ayanamsa: Some(&mut weekday),
                ..Default::default()
            })
            .with_live(LiveSubjectHooks {
                luminaries: Some(&mut points),
                ordinary_models: true,
                ..Default::default()
            })
            .with_mapping(Some(&mut mapping)),
    );
    let subject = outcome.result.unwrap();
    assert_eq!(
        *stages.borrow(),
        [
            "ring",
            "first",
            "twelfth",
            "names",
            "ascendant",
            "selection",
            "cleanup",
            "weekday"
        ]
    );
    assert_eq!(*selected.borrow(), subject.active_points);
    assert!(!backend.scope_active.get());
    // The prior event-only constructor never acquires the additive callback.
    let previous = prepared.calculate(&backend).result.unwrap();
    assert_eq!(previous.active_points, subject.active_points);
}

#[test]
fn source_mapping_failure_aborts_before_later_producer_or_cleanup() {
    use super::preparation::{CalculationHooks, SubjectMappingEvent};
    let prepared = PreparedSubject::from_civil_offset(&input(), 7200).unwrap();
    for fail in ["ring", "names", "selection"] {
        let backend = Backend::default();
        let marker = KerykeionError::InternalError(fail.into());
        let called = RefCell::new(Vec::new());
        let mut mapping = |event: &SubjectMappingEvent| {
            let stage = match event {
                SubjectMappingEvent::HouseRing(_) => "ring",
                SubjectMappingEvent::HouseNames => "names",
                SubjectMappingEvent::Selection(_) => "selection",
            };
            called.borrow_mut().push(stage);
            if stage == fail {
                Err(marker.clone())
            } else {
                Ok(())
            }
        };
        let mut complete = || panic!("failed raw store must prevent cleanup");
        let outcome = prepared.calculate_with_execution(
            &backend,
            crate::subjects::subject::SubjectExecution::new(&mut |_| Ok(()), &mut |_, value| {
                Ok(value)
            })
            .with_hooks(CalculationHooks {
                star_completion: Some(&mut complete),
                ..Default::default()
            })
            .with_mapping(Some(&mut mapping)),
        );
        assert_eq!(outcome.result.unwrap_err(), marker);
        assert_eq!(called.borrow().last(), Some(&fail));
        assert!(!backend.scope_active.get());
    }
}

#[test]
fn live_star_models_follow_actual_reads_and_warning_before_metadata() {
    use super::preparation::{CalculationHooks, LiveSubjectHooks, LuminaryEvent};
    let prepared = PreparedSubject::from_civil_offset(&input(), 7200).unwrap();
    let backend = Backend::default();
    let mut producer = |event: &LuminaryEvent| {
        match event {
            LuminaryEvent::StarsBegin => backend.events.borrow_mut().push("star-list"),
            LuminaryEvent::Star(point) => {
                assert_eq!(point.name, "Regulus");
                assert_eq!(point.abs_pos, 46.0);
                backend.events.borrow_mut().push("star-model");
            }
            LuminaryEvent::StarsComplete => backend.events.borrow_mut().push("star-store"),
            _ => (),
        }
        Ok(())
    };
    let mut selector = || Ok(vec!["Regulus".into(), "Missing".into()]);
    let mut reader = |name: &str, _: &str, _: &PositionRequest| {
        backend.events.borrow_mut().push("star-read");
        Ok((name == "Regulus").then_some(super::SubjectStarSample {
            longitude: 46.0,
            latitude: Some(5.0),
            speed: 0.0,
            declination: Some(12.0),
            magnitude: Some(1.2),
            source: None,
            precision_class: None,
        }))
    };
    let mut metadata = || {
        backend.events.borrow_mut().push("live-enrichment");
        Ok(())
    };
    let outcome = prepared.calculate_with_lunar(
        &backend,
        |_| {
            backend.events.borrow_mut().push("warning");
            Ok(())
        },
        |_, value| Ok(value),
        Some(&mut reader),
        CalculationHooks {
            star_selector: Some(&mut selector),
            star_completion: None,
            ayanamsa: None,
        },
        LiveSubjectHooks {
            ordinary_models: true,
            nakshatras: true,
            raw_motion: false,
            luminaries: Some(&mut producer),
            lunar: Some(&mut metadata),
            model_copy: None,
        },
    );
    let subject = outcome.result.unwrap();
    assert_eq!(subject.fixed_stars.len(), 1);
    let events = backend.events.borrow();
    let start = events.iter().position(|e| *e == "star-list").unwrap();
    assert_eq!(
        &events[start..start + 7],
        &[
            "star-list",
            "star-read",
            "star-model",
            "star-read",
            "warning",
            "star-store",
            "live-enrichment"
        ]
    );
    assert!(!backend.scope_active.get());
}

#[test]
fn raw_producer_stages_preserve_scalar_only_obliquity_and_trace_cleanup() {
    use super::preparation::{SubjectProducer, SubjectProducerEvent};
    struct Producer {
        stages: Vec<&'static str>,
        fail: bool,
    }
    impl SubjectProducer for Producer {
        fn event(&mut self, event: &SubjectProducerEvent) -> Result<()> {
            match event {
                SubjectProducerEvent::WarningsBegin => {
                    self.stages.push("warnings");
                    if self.fail {
                        return Err(KerykeionError::InternalError("warning store".into()));
                    }
                }
                SubjectProducerEvent::NutationBegin => self.stages.push("import"),
                SubjectProducerEvent::NutationFailed(_) => self.stages.push("unsupported"),
                _ => (),
            }
            Ok(())
        }
        fn gauquelin_requested(&mut self) -> Result<bool> {
            self.stages.push("gauquelin_gate");
            Ok(false)
        }
        fn nutation_requested(&mut self) -> Result<bool> {
            self.stages.push("nutation_gate");
            Ok(true)
        }
    }
    let prepared = PreparedSubject::from_civil_offset(&input(), 7200).unwrap();
    for fail in [false, true] {
        let backend = Backend::default();
        assert_eq!(
            backend.obliquity_with_nutation_cache(2451545.0).unwrap(),
            (23.44, None)
        );
        let mut producer = Producer {
            stages: Vec::new(),
            fail,
        };
        let outcome = prepared.calculate_with_execution(
            &backend,
            crate::subjects::subject::SubjectExecution::new(&mut |_| Ok(()), &mut |_, value| {
                Ok(value)
            })
            .with_producers(Some(&mut producer)),
        );
        assert!(!backend.scope_active.get());
        if fail {
            assert_eq!(
                outcome.result.unwrap_err(),
                KerykeionError::InternalError("warning store".into())
            );
            assert_eq!(producer.stages, ["warnings"]);
        } else {
            assert!(outcome.result.unwrap().nutation.is_none());
            assert_eq!(
                producer.stages,
                [
                    "warnings",
                    "gauquelin_gate",
                    "nutation_gate",
                    "import",
                    "unsupported"
                ]
            );
        }
    }
}

#[test]
fn raw_metadata_completion_precedes_cleanup_and_preserves_legacy_consumers() {
    use super::preparation::{
        CalculationHooks, LiveSubjectHooks, PointMetadata, SubjectProducer, SubjectProducerEvent,
    };
    struct Producer<'a> {
        stages: &'a RefCell<Vec<&'static str>>,
        fail: bool,
    }
    impl SubjectProducer for Producer<'_> {
        fn event(&mut self, _: &SubjectProducerEvent) -> Result<()> {
            Ok(())
        }
        fn gauquelin_requested(&mut self) -> Result<bool> {
            Ok(false)
        }
        fn nutation_requested(&mut self) -> Result<bool> {
            Ok(false)
        }
        fn metadata_complete(&mut self, records: &[PointMetadata]) -> Result<()> {
            self.stages.borrow_mut().push("metadata");
            assert_eq!(
                records
                    .iter()
                    .map(|record| record.key.as_str())
                    .collect::<Vec<_>>(),
                ["sun", "moon", "descendant", "imum_coeli"]
            );
            for record in records {
                if matches!(record.key.as_str(), "sun" | "moon") {
                    assert_eq!(record.source, "LibEphemeris");
                    assert_eq!(record.precision_class.as_deref(), Some("analytical"));
                } else {
                    assert_eq!(record.source, "Derived");
                    assert!(record.precision_class.is_none());
                }
                assert!(record.ephemeris_coverage_start_jd.is_none());
                assert!(record.ephemeris_coverage_end_jd.is_none());
                assert!(record.source_reviewed.is_none());
            }
            if self.fail {
                Err(KerykeionError::InternalError(
                    "actual metadata callback".into(),
                ))
            } else {
                Ok(())
            }
        }
    }
    let prepared = PreparedSubject::from_civil_offset(&input(), 7200).unwrap();
    for (ordinary, fail) in [(true, false), (true, true), (false, false)] {
        let backend = Backend::default();
        let stages = RefCell::new(Vec::new());
        let mut producer = Producer {
            stages: &stages,
            fail,
        };
        let mut mapping = |_: &super::preparation::SubjectMappingEvent| {
            stages.borrow_mut().push("selection");
            Ok(())
        };
        let mut cleanup = || {
            stages.borrow_mut().push("cleanup");
            Ok(())
        };
        let mut weekday = || {
            stages.borrow_mut().push("weekday");
            Ok(())
        };
        let outcome = prepared.calculate_with_execution(
            &backend,
            crate::subjects::subject::SubjectExecution::new(&mut |_| Ok(()), &mut |_, value| {
                Ok(value)
            })
            .with_hooks(CalculationHooks {
                star_completion: Some(&mut cleanup),
                ayanamsa: Some(&mut weekday),
                ..Default::default()
            })
            .with_live(LiveSubjectHooks {
                ordinary_models: ordinary,
                ..Default::default()
            })
            .with_mapping(Some(&mut mapping))
            .with_producers(Some(&mut producer)),
        );
        assert!(!backend.scope_active.get());
        let suffix = if fail {
            assert_eq!(
                outcome.result.unwrap_err(),
                KerykeionError::InternalError("actual metadata callback".into())
            );
            vec!["selection", "metadata"]
        } else {
            outcome.result.unwrap();
            if ordinary {
                vec!["selection", "metadata", "cleanup", "weekday"]
            } else {
                vec!["selection", "cleanup", "weekday"]
            }
        };
        assert!(stages.borrow().ends_with(&suffix));
    }
}

#[test]
fn live_position_reader_reuses_pipeline_and_does_not_duplicate_model_events() {
    use super::preparation::{
        LiveSubjectHooks, LuminaryEvent, SubjectPositionSample, SubjectProducer,
        SubjectProducerEvent, planet_reader::Acquisition,
    };
    struct Reader {
        calls: Vec<AstrologicalPoint>,
        fail: bool,
    }
    impl SubjectProducer for Reader {
        fn position(
            &mut self,
            request: &PositionRequest,
        ) -> Result<Acquisition<SubjectPositionSample>> {
            self.calls.push(request.point);
            if self.fail {
                return Err(KerykeionError::InternalError("actual reader".into()));
            }
            Ok(Acquisition::Sample(SubjectPositionSample {
                longitude: 123.0 + f64::from(request.body.raw()),
                latitude: 2.0,
                speed: -0.5,
                declination: -17.0,
                source: None,
                precision_class: None,
                requested_source: None,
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
    for fail in [false, true] {
        let backend = Backend::default();
        let prepared = PreparedSubject::from_civil_offset(&input(), 7200).unwrap();
        let mut reader = Reader {
            calls: Vec::new(),
            fail,
        };
        let mut model_events = 0;
        let mut models = |event: &LuminaryEvent| {
            if matches!(event, LuminaryEvent::Point(_)) {
                model_events += 1;
            }
            Ok(())
        };
        let outcome = prepared.calculate_with_execution(
            &backend,
            crate::subjects::subject::SubjectExecution::new(&mut |_| Ok(()), &mut |_, value| {
                Ok(value)
            })
            .with_live(LiveSubjectHooks {
                luminaries: Some(&mut models),
                ..Default::default()
            })
            .with_producers(Some(&mut reader)),
        );
        assert!(!backend.scope_active.get());
        assert!(!backend.events.borrow().contains(&"position"));
        assert_eq!(model_events, 0);
        if fail {
            assert_eq!(reader.calls, [AstrologicalPoint::Sun]);
            assert_eq!(
                outcome.result.unwrap_err(),
                KerykeionError::InternalError("actual reader".into())
            );
        } else {
            assert_eq!(
                reader.calls,
                [AstrologicalPoint::Sun, AstrologicalPoint::Moon]
            );
            let subject = outcome.result.unwrap();
            assert_eq!(subject.sun.unwrap().abs_pos, 123.0);
            assert_eq!(subject.moon.unwrap().abs_pos, 124.0);
        }
    }
}

#[test]
fn raw_warning_failure_on_derived_prerequisite_prevents_late_effects() {
    use super::preparation::{SubjectProducer, SubjectProducerEvent};
    struct FailWarning;
    impl SubjectProducer for FailWarning {
        fn event(&mut self, event: &SubjectProducerEvent) -> Result<()> {
            if matches!(event, SubjectProducerEvent::Warning(_)) {
                Err(KerykeionError::InternalError("raw warning callback".into()))
            } else {
                Ok(())
            }
        }
        fn gauquelin_requested(&mut self) -> Result<bool> {
            panic!("late gate after failed warning")
        }
        fn nutation_requested(&mut self) -> Result<bool> {
            panic!("late gate after failed warning")
        }
    }
    let mut data = input();
    data.active_points = Some(vec![AstrologicalPoint::MeanSouthLunarNode]);
    let prepared = PreparedSubject::from_civil_offset(&data, 7200).unwrap();
    let backend = Backend {
        optional_body_failure: Some(AstrologicalPoint::MeanNorthLunarNode),
        ..Backend::default()
    };
    let outcome = prepared.calculate_with_execution(
        &backend,
        crate::subjects::subject::SubjectExecution::new(&mut |_| Ok(()), &mut |_, value| Ok(value))
            .with_producers(Some(&mut FailWarning)),
    );
    assert_eq!(
        outcome.result.unwrap_err(),
        KerykeionError::InternalError("raw warning callback".into())
    );
    assert!(!backend.scope_active.get());
    // Prior checked/event entries retain their ordinary optional omission.
    assert!(prepared.calculate(&backend).result.is_ok());
}

#[test]
fn lazy_native_clock_is_not_sampled_before_location_failure() {
    struct FailingLocation<'a>(&'a RefCell<Vec<&'static str>>);
    impl crate::subjects::location::GeonamesTransport for FailingLocation<'_> {
        fn search_city(
            &self,
            _: &crate::subjects::location::CitySearchQuery,
        ) -> std::result::Result<serde_json::Value, crate::subjects::location::TransportError>
        {
            self.0.borrow_mut().push("location");
            Err(crate::subjects::location::TransportError::new(
                "owned location failure",
            ))
        }
        fn timezone_for(
            &self,
            _: &crate::subjects::location::TimezoneQuery,
        ) -> std::result::Result<serde_json::Value, crate::subjects::location::TransportError>
        {
            panic!("failed city lookup must not request timezone")
        }
    }
    let events = RefCell::new(Vec::new());
    let backend = Backend::default();
    let birth = BirthData {
        city: Some("Owned".into()),
        nation: Some("ZZ".into()),
        lng: None,
        lat: None,
        tz_str: None,
        online: true,
        geonames_username: Some("owned".into()),
        suppress_geonames_warning: true,
        ..BirthData::default()
    };
    let error = super::create_subject_with_transport_and_clock(
        &backend,
        &birth,
        &FailingLocation(&events),
        || {
            events.borrow_mut().push("clock");
            "2001-02-03T04:05:06Z".parse().unwrap()
        },
    )
    .unwrap_err();
    assert!(matches!(error, KerykeionError::NetworkError(_)), "{error}");
    assert_eq!(&*events.borrow(), &["location"]);
    assert!(backend.events.borrow().is_empty());
}

/// Own host TZif copies under keys absent from the embedded timezone database.
struct BirthHostInputs(std::path::PathBuf);

impl BirthHostInputs {
    /// Copy fixed and transitioning zones without changing process environment.
    fn new() -> Self {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let unique = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "kerykeion-birth-host-{}-{}-{unique}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(root.join("Scope")).unwrap();
        for (target, source) in [("Fixed", "Etc/GMT-2"), ("Rome", "Europe/Rome")] {
            std::fs::copy(
                std::path::Path::new("/usr/share/zoneinfo").join(source),
                root.join("Scope").join(target),
            )
            .unwrap();
        }
        Self(root)
    }

    /// Return this invocation's exact standalone path override.
    fn path_value(&self) -> String {
        self.0.to_str().unwrap().to_owned()
    }
}

impl Drop for BirthHostInputs {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
fn default_birth_host_paths_complete_and_partial_clock_order() {
    let files = BirthHostInputs::new();
    for complete in [false, true] {
        let backend = Backend::default();
        let stages = RefCell::new(Vec::new());
        let mut birth = input();
        birth.tz_str = Some("Scope/Fixed".into());
        birth.seconds = 17;
        if !complete {
            birth.year = None;
            birth.month = None;
            birth.day = None;
            birth.hour = None;
            birth.minute = None;
        }
        let subject = super::create_subject_with_transport_and_services(
            &backend,
            &birth,
            &crate::subjects::location::SealedTransport,
            || {
                stages.borrow_mut().push("clock");
                "2024-01-01T23:30:45Z".parse().unwrap()
            },
            &|name| {
                assert_eq!(name, "PYTHONTZPATH");
                stages.borrow_mut().push("paths");
                Some(files.path_value())
            },
        )
        .unwrap();
        assert_eq!(&*stages.borrow(), &["clock", "paths"]);
        assert_eq!(subject.tz_str, "Scope/Fixed");
        assert_eq!(
            subject.iso_formatted_local_datetime,
            if complete {
                "2023-06-15T14:30:17+02:00"
            } else {
                "2024-01-02T01:30:17+02:00"
            }
        );
        assert_eq!(
            (
                subject.year,
                subject.month,
                subject.day,
                subject.hour,
                subject.minute
            ),
            if complete {
                (2023, 6, 15, 14, 30)
            } else {
                (2024, 1, 2, 1, 30)
            }
        );
        assert!(!backend.events.borrow().is_empty());
        assert!(!backend.scope_active.get());
    }
}

#[test]
fn legacy_partial_producer_retains_clock_paths_and_stops_at_polar_sink_failure() {
    use super::preparation::{SubjectProducer, SubjectProducerEvent};

    struct Producer<'a> {
        backend: &'a Backend,
        data: &'a BirthData,
        refuse: bool,
        polar_events: usize,
    }
    impl SubjectProducer for Producer<'_> {
        fn event(&mut self, event: &SubjectProducerEvent) -> Result<()> {
            if let SubjectProducerEvent::Polar(fallback) = event {
                assert_eq!(fallback.message, "synthetic polar fallback");
                assert!(!self.backend.events.borrow().contains(&"position"));
                self.backend.events.borrow_mut().push("polar");
                self.polar_events += 1;
                if self.refuse {
                    return Err(KerykeionError::BackendFailure(
                        "owned diagnostic refusal".into(),
                    ));
                }
            }
            Ok(())
        }
        fn gauquelin_requested(&mut self) -> Result<bool> {
            Ok(self.data.calculate_gauquelin)
        }
        fn nutation_requested(&mut self) -> Result<bool> {
            Ok(self.data.calculate_nutation)
        }
    }

    let files = BirthHostInputs::new();
    for refuse in [false, true] {
        let backend = Backend {
            polar_house_fallback: true,
            ..Default::default()
        };
        let stages = RefCell::new(Vec::new());
        let mut birth = input();
        birth.lat = Some(87.5);
        birth.tz_str = Some("Scope/Fixed".into());
        birth.month = None;
        let mut producer = Producer {
            backend: &backend,
            data: &birth,
            refuse,
            polar_events: 0,
        };
        let result = super::create_subject_with_transport_and_services_and_producer(
            &backend,
            &birth,
            &crate::subjects::location::SealedTransport,
            || {
                stages.borrow_mut().push("clock");
                "2024-01-01T23:30:45Z".parse().unwrap()
            },
            Some(&|name| {
                assert_eq!(name, "PYTHONTZPATH");
                stages.borrow_mut().push("paths");
                Some(files.path_value())
            }),
            &mut producer,
        );
        assert_eq!(&*stages.borrow(), &["clock", "paths"]);
        assert_eq!(
            producer.polar_events, 1,
            "one synchronous event, never replayed"
        );
        assert!(
            !backend.scope_active.get(),
            "trace scope must be restored on every exit"
        );
        assert_eq!(backend.scope_entries.get(), 1);
        if refuse {
            assert_eq!(
                result.unwrap_err(),
                KerykeionError::BackendFailure("owned diagnostic refusal".into())
            );
            assert!(!backend.events.borrow().contains(&"position"));
        } else {
            let subject = result.unwrap();
            let original_backend = Backend {
                polar_house_fallback: true,
                ..Default::default()
            };
            let original = super::create_subject_with_transport_and_services(
                &original_backend,
                &birth,
                &crate::subjects::location::SealedTransport,
                || "2024-01-01T23:30:45Z".parse().unwrap(),
                &|_| Some(files.path_value()),
            )
            .unwrap();
            // Synthetic backend values remain transient. The observer must not
            // change any public result or repeat a native acquisition.
            assert_eq!(
                serde_json::to_value(subject).unwrap(),
                serde_json::to_value(original).unwrap()
            );
            let observed: Vec<_> = backend
                .events
                .borrow()
                .iter()
                .copied()
                .filter(|event| *event != "polar")
                .collect();
            assert_eq!(observed, *original_backend.events.borrow());
        }
    }
}

#[test]
fn legacy_producer_invalid_seconds_precede_services_and_backend() {
    use super::preparation::{SubjectProducer, SubjectProducerEvent};
    struct UnreachableProducer;
    impl SubjectProducer for UnreachableProducer {
        fn event(&mut self, _: &SubjectProducerEvent) -> Result<()> {
            panic!("invalid prefix must not enter a production stage")
        }
        fn gauquelin_requested(&mut self) -> Result<bool> {
            panic!("invalid prefix must not reach enrichment selection")
        }
        fn nutation_requested(&mut self) -> Result<bool> {
            panic!("invalid prefix must not reach enrichment selection")
        }
    }
    let backend = Backend::default();
    let mut birth = input();
    birth.seconds = 60;
    let error = super::create_subject_with_transport_and_services_and_producer(
        &backend,
        &birth,
        &crate::subjects::location::SealedTransport,
        || panic!("invalid seconds must not read the clock"),
        Some(&|_| panic!("invalid seconds must not read configuration")),
        &mut UnreachableProducer,
    )
    .unwrap_err();
    assert_eq!(
        error,
        KerykeionError::InvalidDateTime("seconds=60 out of range 0-59".into())
    );
    assert!(backend.events.borrow().is_empty());
    assert_eq!(backend.scope_entries.get(), 0);
}

#[test]
fn default_birth_host_empty_paths_keep_prefix_and_zone_error_order() {
    for (year, offset) in [(2023, None), (0, None), (2023, Some(7200))] {
        let backend = Backend::default();
        let stages = RefCell::new(Vec::new());
        let mut birth = input();
        birth.year = Some(year);
        birth.month = Some(13);
        birth.lmt_offset_seconds = offset;
        let error = super::create_subject_with_transport_and_services(
            &backend,
            &birth,
            &crate::subjects::location::SealedTransport,
            || {
                stages.borrow_mut().push("clock");
                clock()
            },
            &|name| {
                assert_eq!(name, "PYTHONTZPATH");
                stages.borrow_mut().push("paths");
                Some(String::new())
            },
        )
        .unwrap_err();
        assert_eq!(error, KerykeionError::UnknownTimezone("Europe/Rome".into()));
        assert_eq!(&*stages.borrow(), &["clock", "paths"]);
        assert!(backend.events.borrow().is_empty());
        assert!(!backend.scope_active.get());
    }
    let corrupt = BirthHostInputs::new();
    let fallback = BirthHostInputs::new();
    std::fs::write(corrupt.0.join("Scope/Rome"), b"not a TZif file").unwrap();
    let paths = std::env::join_paths([&corrupt.0, &fallback.0])
        .unwrap()
        .into_string()
        .unwrap();
    let backend = Backend::default();
    let stages = RefCell::new(Vec::new());
    let mut birth = input();
    birth.tz_str = Some("Scope/Rome".into());
    birth.month = Some(13);
    let error = super::create_subject_with_transport_and_services(
        &backend,
        &birth,
        &crate::subjects::location::SealedTransport,
        || {
            stages.borrow_mut().push("clock");
            clock()
        },
        &|name| {
            assert_eq!(name, "PYTHONTZPATH");
            stages.borrow_mut().push("paths");
            Some(paths.clone())
        },
    )
    .unwrap_err();
    let expected = crate::foundation::host_timezone::HostTimezonePaths::from_python_tzpath(Some(
        std::ffi::OsStr::new(&paths),
    ))
    .resolve("Scope/Rome")
    .unwrap_err()
    .to_string();
    assert_eq!(error, KerykeionError::InvalidConfiguration(expected));
    assert_eq!(&*stages.borrow(), &["clock", "paths"]);
    assert!(backend.events.borrow().is_empty());
    assert!(!backend.scope_active.get());
    for invalid_seconds in [false, true] {
        let backend = Backend::default();
        let mut birth = input();
        if invalid_seconds {
            birth.seconds = 60;
        } else {
            birth.active_points = Some(vec![]);
        }
        let error = super::create_subject_with_transport_and_services(
            &backend,
            &birth,
            &crate::subjects::location::SealedTransport,
            || panic!("earlier refusal must not sample clock"),
            &|_| panic!("earlier refusal must not read timezone paths"),
        )
        .unwrap_err();
        if invalid_seconds {
            assert!(matches!(error, KerykeionError::InvalidDateTime(_)));
        } else {
            assert!(matches!(error, KerykeionError::EmptyActivePoints(_)));
        }
        assert!(backend.events.borrow().is_empty());
        assert!(!backend.scope_active.get());
    }
}

#[test]
fn default_birth_host_keeps_fold_gap_lmt_bce_and_offset_policies() {
    let files = BirthHostInputs::new();
    let run = |birth: &BirthData| {
        let backend = Backend::default();
        let calls = Cell::new(0);
        let result = super::create_subject_with_transport_and_services(
            &backend,
            birth,
            &crate::subjects::location::SealedTransport,
            || {
                calls.set(calls.get() + 1);
                clock()
            },
            &|name| {
                assert_eq!(name, "PYTHONTZPATH");
                Some(files.path_value())
            },
        );
        assert_eq!(calls.get(), 1);
        assert!(!backend.scope_active.get());
        result
    };
    let mut birth = input();
    birth.tz_str = Some("Scope/Rome".into());
    birth.month = Some(10);
    birth.day = Some(29);
    birth.hour = Some(2);
    assert!(matches!(
        run(&birth),
        Err(KerykeionError::AmbiguousWallTime(_))
    ));
    for (flag, utc) in [
        (true, "2023-10-29T00:30:00+00:00"),
        (false, "2023-10-29T01:30:00+00:00"),
    ] {
        birth.is_dst = Some(flag);
        assert_eq!(run(&birth).unwrap().iso_formatted_utc_datetime, utc);
    }
    birth.month = Some(3);
    birth.day = Some(26);
    birth.is_dst = None;
    assert!(matches!(
        run(&birth),
        Err(KerykeionError::NonexistentWallTime(_))
    ));
    birth.lmt_offset_seconds = Some(7200);
    assert_eq!(
        run(&birth).unwrap().iso_formatted_utc_datetime,
        "2023-03-26T00:30:00+00:00"
    );
    birth.lmt_offset_seconds = None;
    birth.year = Some(1800);
    birth.month = Some(1);
    birth.day = Some(1);
    birth.hour = Some(12);
    birth.minute = Some(0);
    assert_eq!(
        run(&birth).unwrap().iso_formatted_local_datetime,
        "1800-01-01T12:00:00+00:50"
    );
    birth.year = Some(0);
    let first = run(&birth).unwrap();
    birth.lmt_offset_seconds = Some(3600);
    let second = run(&birth).unwrap();
    assert_eq!(
        first.iso_formatted_local_datetime,
        second.iso_formatted_local_datetime
    );
    assert_eq!(
        first.iso_formatted_utc_datetime,
        second.iso_formatted_utc_datetime
    );
    assert_eq!(first.year, 0);
    birth.year = Some(10_000);
    birth.tz_str = Some("Scope/Fixed".into());
    birth.lmt_offset_seconds = None;
    assert_eq!(run(&birth).unwrap().year, 10_000);
}

#[test]
fn default_iso_host_wrapper_keeps_birth_clock_and_retained_zone() {
    for (raw, local) in [
        ("2023-10-29T00:30:17Z", "2023-10-29T02:30:17+02:00"),
        ("2023-10-29T01:30:17Z", "2023-10-29T02:30:17+01:00"),
        ("1800-01-01T12:00:00Z", "1800-01-01T12:50:00+00:50"),
    ] {
        let files = BirthHostInputs::new();
        let backend = Backend::default();
        let stages = RefCell::new(Vec::new());
        let mut birth = input();
        birth.tz_str = Some("Scope/Rome".into());
        birth.year = Some(-5000);
        birth.month = Some(13);
        birth.seconds = 60;
        birth.is_dst = Some(false);
        let data = super::IsoUtcData {
            birth,
            iso_utc_time: raw.into(),
        };
        let original = data.clone();
        let subject = super::creation::create_iso_default_using(
            &backend,
            &data,
            &crate::subjects::location::SealedTransport,
            || {
                stages.borrow_mut().push("paths");
                crate::foundation::host_timezone::HostTimezonePaths {
                    directories: vec![files.0.clone()],
                    package_fallback: None,
                    ignored_relative: vec![],
                }
            },
            || {
                stages.borrow_mut().push("birth_clock");
                std::fs::remove_file(files.0.join("Scope/Rome")).unwrap();
                clock()
            },
        )
        .unwrap();
        assert_eq!(&*stages.borrow(), &["paths", "birth_clock"]);
        assert_eq!(subject.iso_formatted_local_datetime, local);
        assert_eq!(
            subject.iso_formatted_utc_datetime,
            raw.replace('Z', "+00:00")
        );
        assert_eq!(subject.tz_str, "Scope/Rome");
        assert_eq!(data, original);
        assert!(!backend.events.borrow().is_empty());
        assert!(!backend.scope_active.get());
    }
}

#[test]
fn default_current_host_wrapper_keeps_both_clock_stages_and_plain_lmt() {
    for (raw, injected, key, local, year) in [
        (
            "2024-01-01T23:30:17.999999999Z",
            false,
            "Scope/Fixed",
            "2024-01-02T01:30:17+02:00",
            2024,
        ),
        (
            "2024-01-01T23:30:17.999999999Z",
            true,
            "Scope/Fixed",
            "2024-01-02T01:30:17+02:00",
            2024,
        ),
        (
            "1800-01-01T12:00:00Z",
            true,
            "Scope/Rome",
            "1800-01-01T12:49:56+00:49:56",
            1800,
        ),
        (
            "9999-12-31T23:30:00Z",
            true,
            "Scope/Fixed",
            "+10000-01-01T01:30:00+02:00",
            10_000,
        ),
    ] {
        let files = BirthHostInputs::new();
        let backend = Backend::default();
        let stages = RefCell::new(Vec::new());
        let instant: chrono::DateTime<chrono::Utc> = raw.parse().unwrap();
        let mut birth = input();
        birth.tz_str = Some(key.into());
        birth.year = Some(-5000);
        birth.month = Some(13);
        birth.seconds = 60;
        birth.is_dst = Some(false);
        let data = super::CurrentData {
            birth,
            now_utc: injected.then_some(instant),
        };
        let original = data.clone();
        let subject = super::creation::create_current_default_using(
            &backend,
            &data,
            &crate::subjects::location::SealedTransport,
            || {
                stages.borrow_mut().push("paths");
                crate::foundation::host_timezone::HostTimezonePaths {
                    directories: vec![files.0.clone()],
                    package_fallback: None,
                    ignored_relative: vec![],
                }
            },
            || {
                assert!(
                    !injected,
                    "injected current instant must bypass selected clock"
                );
                stages.borrow_mut().push("selected_clock");
                instant
            },
            || {
                stages.borrow_mut().push("birth_clock");
                std::fs::remove_file(files.0.join(key)).unwrap();
                clock()
            },
        )
        .unwrap();
        assert_eq!(
            &*stages.borrow(),
            if injected {
                &["paths", "birth_clock"][..]
            } else {
                &["selected_clock", "paths", "birth_clock"][..]
            }
        );
        assert_eq!(subject.iso_formatted_local_datetime, local);
        assert_eq!(subject.year, year);
        assert_eq!(subject.tz_str, key);
        assert_eq!(data, original);
        assert!(!backend.events.borrow().is_empty());
        assert!(!backend.scope_active.get());
    }
}

#[test]
fn default_iso_current_host_wrapper_refusals_preserve_early_stages() {
    let backend = Backend::default();
    let invalid = super::IsoUtcData {
        birth: input(),
        iso_utc_time: "invalid".into(),
    };
    assert!(matches!(
        super::creation::create_iso_default_using(
            &backend,
            &invalid,
            &crate::subjects::location::SealedTransport,
            || panic!("ISO parse error must precede paths"),
            || panic!("ISO parse error must precede birth clock"),
        ),
        Err(KerykeionError::ApplicationWithCause { .. })
    ));
    let mut invalid_location = invalid.clone();
    invalid_location.iso_utc_time = "2023-10-29T00:30:00Z".into();
    invalid_location.birth.lat = Some(95.0);
    assert!(matches!(
        super::creation::create_iso_default_using(
            &backend,
            &invalid_location,
            &crate::subjects::location::SealedTransport,
            || panic!("ISO location error must precede paths"),
            || panic!("ISO location error must precede birth clock"),
        ),
        Err(KerykeionError::InvalidCoordinates(_))
    ));
    for corrupt in [false, true] {
        let first = BirthHostInputs::new();
        let fallback = BirthHostInputs::new();
        if corrupt {
            std::fs::write(first.0.join("Scope/Rome"), b"not a TZif file").unwrap();
        }
        for current in [false, true] {
            let stages = RefCell::new(Vec::new());
            let mut birth = input();
            birth.tz_str = Some(if corrupt { "Scope/Rome" } else { "Europe/Rome" }.into());
            birth.sidereal_mode = Some(crate::foundation::systems::SiderealMode::Lahiri);
            let paths = || {
                stages.borrow_mut().push("paths");
                crate::foundation::host_timezone::HostTimezonePaths {
                    directories: if corrupt {
                        vec![first.0.clone(), fallback.0.clone()]
                    } else {
                        vec![]
                    },
                    package_fallback: None,
                    ignored_relative: vec![],
                }
            };
            let error = if current {
                super::creation::create_current_default_using(
                    &backend,
                    &super::CurrentData {
                        birth,
                        now_utc: None,
                    },
                    &crate::subjects::location::SealedTransport,
                    paths,
                    || {
                        stages.borrow_mut().push("selected_clock");
                        clock()
                    },
                    || panic!("selected zone failure must precede birth clock"),
                )
            } else {
                super::creation::create_iso_default_using(
                    &backend,
                    &super::IsoUtcData {
                        birth,
                        iso_utc_time: "2023-10-29T00:30:00Z".into(),
                    },
                    &crate::subjects::location::SealedTransport,
                    paths,
                    || panic!("selected zone failure must precede birth clock"),
                )
            }
            .unwrap_err();
            if corrupt {
                let expected =
                    crate::foundation::host_timezone::HostTimezonePaths::from_python_tzpath(Some(
                        first.0.as_os_str(),
                    ))
                    .resolve("Scope/Rome")
                    .unwrap_err()
                    .to_string();
                assert_eq!(error, KerykeionError::InvalidConfiguration(expected));
            } else {
                assert_eq!(error, KerykeionError::UnknownTimezone("Europe/Rome".into()));
            }
            assert_eq!(
                &*stages.borrow(),
                if current {
                    &["selected_clock", "paths"][..]
                } else {
                    &["paths"][..]
                }
            );
        }
    }
    assert!(backend.events.borrow().is_empty());
    assert!(!backend.scope_active.get());
}

/// Exercise both existing ISO factory wrappers over the same owned TZif fixture.
/// The parser case is retained from the local ISO grammar; the offset case
/// preserves UTC projection, whole-second birth fields and local conversion.
fn check_typed_iso_scalar_separator(explicit_host: bool) {
    let files = BirthHostInputs::new();
    let paths = crate::foundation::host_timezone::HostTimezonePaths {
        directories: vec![files.0.clone()],
        package_fallback: None,
        ignored_relative: vec![],
    };
    for (raw, utc, local) in [
        (
            "2023-06-15🌓14:30:12",
            "2023-06-15T14:30:12+00:00",
            "2023-06-15T16:30:12+02:00",
        ),
        (
            "2023-06-15 00:30:12.123456+01:30",
            "2023-06-14T23:00:12+00:00",
            "2023-06-15T01:00:12+02:00",
        ),
    ] {
        let backend = Backend::default();
        let calls = Cell::new(0);
        let mut birth = input();
        birth.tz_str = Some("Scope/Fixed".into());
        let data = super::IsoUtcData {
            birth,
            iso_utc_time: raw.into(),
        };
        let original = data.clone();
        let subject = if explicit_host {
            super::create_subject_from_iso_utc_host_with_transport(
                &backend,
                &data,
                &crate::subjects::location::SealedTransport,
                &paths,
            )
            .unwrap()
        } else {
            super::creation::create_iso_default_using(
                &backend,
                &data,
                &crate::subjects::location::SealedTransport,
                || paths.clone(),
                || {
                    calls.set(calls.get() + 1);
                    clock()
                },
            )
            .unwrap()
        };
        assert_eq!(calls.get(), usize::from(!explicit_host));
        assert_eq!(subject.iso_formatted_utc_datetime, utc);
        assert_eq!(subject.iso_formatted_local_datetime, local);
        assert_eq!(subject.tz_str, "Scope/Fixed");
        assert_eq!(data, original);
        assert!(!backend.events.borrow().is_empty());
        assert!(!backend.scope_active.get());
    }
}

#[test]
fn default_iso_host_wrapper_accepts_retained_single_scalar_separator() {
    check_typed_iso_scalar_separator(false);
}

#[test]
fn explicit_iso_host_wrapper_accepts_retained_single_scalar_separator() {
    check_typed_iso_scalar_separator(true);
}

/// Exercise the existing standalone offset profile through both ISO factories.
/// Fractions project to UTC before the unchanged whole-second birth fields and
/// fixed-zone conversion; the synthetic backend checks lifecycle only.
fn check_typed_iso_fractional_offset(explicit_host: bool) {
    let files = BirthHostInputs::new();
    let paths = crate::foundation::host_timezone::HostTimezonePaths {
        directories: vec![files.0.clone()],
        package_fallback: None,
        ignored_relative: vec![],
    };
    for (raw, utc, local) in [
        (
            "2023-06-15🌓14:30:12.123456+01:30:15.5",
            "2023-06-15T12:59:56+00:00",
            "2023-06-15T14:59:56+02:00",
        ),
        (
            "2023-06-15T14:30:12-00:00:15.000001",
            "2023-06-15T14:30:27+00:00",
            "2023-06-15T16:30:27+02:00",
        ),
        (
            "2023-06-15T14:30:12+00:00:00.5",
            "2023-06-15T14:30:12+00:00",
            "2023-06-15T16:30:12+02:00",
        ),
        (
            "2023-06-15T14:30:12+01.5",
            "2023-06-15T13:30:11+00:00",
            "2023-06-15T15:30:11+02:00",
        ),
    ] {
        let backend = Backend::default();
        let calls = Cell::new(0);
        let mut birth = input();
        birth.tz_str = Some("Scope/Fixed".into());
        let data = super::IsoUtcData {
            birth,
            iso_utc_time: raw.into(),
        };
        let original = data.clone();
        let subject = if explicit_host {
            super::create_subject_from_iso_utc_host_with_transport(
                &backend,
                &data,
                &crate::subjects::location::SealedTransport,
                &paths,
            )
            .unwrap()
        } else {
            super::creation::create_iso_default_using(
                &backend,
                &data,
                &crate::subjects::location::SealedTransport,
                || paths.clone(),
                || {
                    calls.set(calls.get() + 1);
                    clock()
                },
            )
            .unwrap()
        };
        assert_eq!(calls.get(), usize::from(!explicit_host));
        assert_eq!(subject.iso_formatted_utc_datetime, utc);
        assert_eq!(subject.iso_formatted_local_datetime, local);
        assert_eq!(subject.tz_str, "Scope/Fixed");
        assert_eq!(data, original);
        assert!(!backend.events.borrow().is_empty());
        assert!(!backend.scope_active.get());
    }
}

#[test]
fn default_iso_host_wrapper_accepts_retained_fractional_offset() {
    check_typed_iso_fractional_offset(false);
}

#[test]
fn explicit_iso_host_wrapper_accepts_retained_fractional_offset() {
    check_typed_iso_fractional_offset(true);
}

/// Run either actual typed ISO factory with invocation-owned timezone data.
/// Failure paths must stop before birth-clock sampling or backend calculation.
fn iso_capacity_stage_result<T: crate::subjects::location::GeonamesTransport>(
    backend: &Backend,
    data: &super::IsoUtcData,
    transport: &T,
    files: &BirthHostInputs,
    explicit: bool,
    stages: &RefCell<Vec<&'static str>>,
) -> std::result::Result<crate::foundation::models::Subject, super::HostIsoSubjectError> {
    let paths = crate::foundation::host_timezone::HostTimezonePaths {
        directories: vec![files.0.clone()],
        package_fallback: None,
        ignored_relative: vec![],
    };
    if explicit {
        super::create_subject_from_iso_utc_host_with_transport(backend, data, transport, &paths)
    } else {
        super::creation::create_iso_default_using(
            backend,
            data,
            transport,
            || {
                stages.borrow_mut().push("paths");
                paths
            },
            || panic!("ISO preparation failure must precede birth clock"),
        )
        .map_err(super::HostIsoSubjectError::Subject)
    }
}

#[test]
fn typed_iso_capacity_waits_for_location_failure() {
    struct FailingLocation<'a>(&'a RefCell<Vec<&'static str>>);
    impl crate::subjects::location::GeonamesTransport for FailingLocation<'_> {
        fn search_city(
            &self,
            _: &crate::subjects::location::CitySearchQuery,
        ) -> std::result::Result<serde_json::Value, crate::subjects::location::TransportError>
        {
            self.0.borrow_mut().push("location");
            Err(crate::subjects::location::TransportError::new(
                "owned location failure",
            ))
        }
        fn timezone_for(
            &self,
            _: &crate::subjects::location::TimezoneQuery,
        ) -> std::result::Result<serde_json::Value, crate::subjects::location::TransportError>
        {
            panic!("failed city lookup must not request timezone")
        }
    }
    let files = BirthHostInputs::new();
    let mut outcomes = Vec::new();
    for explicit in [false, true] {
        for raw in ["0001-01-01T00:00:00+01:00", "9999-12-31T23:59:59-01:00"] {
            let backend = Backend::default();
            let stages = RefCell::new(Vec::new());
            let mut birth = input();
            birth.lng = None;
            birth.lat = None;
            birth.online = true;
            birth.geonames_username = Some("owned".into());
            birth.suppress_geonames_warning = true;
            birth.tz_str = Some("Scope/Missing".into());
            let data = super::IsoUtcData {
                birth,
                iso_utc_time: raw.into(),
            };
            let original = data.clone();
            let error = iso_capacity_stage_result(
                &backend,
                &data,
                &FailingLocation(&stages),
                &files,
                explicit,
                &stages,
            )
            .unwrap_err();
            let correct = matches!(
                &error,
                super::HostIsoSubjectError::Subject(KerykeionError::NetworkError(message))
                    if message == "GeoNames request failed: owned location failure"
            ) && *stages.borrow() == ["location"];
            assert_eq!(data, original);
            assert!(backend.events.borrow().is_empty());
            outcomes.push((explicit, raw, correct, error));
        }
    }
    assert!(
        outcomes.iter().all(|(_, _, correct, _)| *correct),
        "{outcomes:?}"
    );
}

#[test]
fn typed_iso_capacity_waits_for_timezone_failure() {
    let files = BirthHostInputs::new();
    let mut outcomes = Vec::new();
    for explicit in [false, true] {
        for raw in ["0001-01-01T00:00:00+01:00", "9999-12-31T23:59:59-01:00"] {
            let backend = Backend::default();
            let stages = RefCell::new(Vec::new());
            let mut birth = input();
            birth.tz_str = Some("Scope/Missing".into());
            let data = super::IsoUtcData {
                birth,
                iso_utc_time: raw.into(),
            };
            let original = data.clone();
            let error = iso_capacity_stage_result(
                &backend,
                &data,
                &crate::subjects::location::SealedTransport,
                &files,
                explicit,
                &stages,
            )
            .unwrap_err();
            let correct = if explicit {
                matches!(
                    &error,
                    super::HostIsoSubjectError::Timezone(
                        crate::foundation::time::iso_local::HostPreparationError::Lookup { key, cause }
                    ) if key == "Scope/Missing" && matches!(
                        cause, crate::foundation::host_timezone::HostTimezoneError::NotFound(_)
                    )
                ) && stages.borrow().is_empty()
            } else {
                matches!(
                    &error,
                    super::HostIsoSubjectError::Subject(KerykeionError::UnknownTimezone(key))
                        if key == "Scope/Missing"
                ) && *stages.borrow() == ["paths"]
            };
            assert_eq!(data, original);
            assert!(backend.events.borrow().is_empty());
            outcomes.push((explicit, raw, correct, error));
        }
    }
    assert!(
        outcomes.iter().all(|(_, _, correct, _)| *correct),
        "{outcomes:?}"
    );
}

#[test]
fn typed_iso_capacity_uses_conversion_range_handler() {
    let files = BirthHostInputs::new();
    let mut outcomes = Vec::new();
    for explicit in [false, true] {
        for raw in ["0001-01-01T00:00:00+01:00", "9999-12-31T23:59:59-01:00"] {
            // The public UTC primitive still rejects its unrepresentable UTC
            // result. Only factory projection moves to the conversion stage.
            assert!(matches!(
                crate::foundation::time::parse_iso_utc_moment(raw),
                Err(KerykeionError::InvalidConfiguration(_))
            ));
            let backend = Backend::default();
            let stages = RefCell::new(Vec::new());
            let mut birth = input();
            birth.tz_str = Some("Scope/Fixed".into());
            let data = super::IsoUtcData {
                birth,
                iso_utc_time: raw.into(),
            };
            let original = data.clone();
            let error = iso_capacity_stage_result(
                &backend,
                &data,
                &crate::subjects::location::SealedTransport,
                &files,
                explicit,
                &stages,
            )
            .unwrap_err();
            let expected = format!(
                "ISO UTC timestamp '{raw}' is outside the representable date range once \
                 converted to 'Scope/Fixed': date value out of range."
            );
            let correct = if explicit {
                matches!(
                    &error,
                    super::HostIsoSubjectError::Timezone(
                        crate::foundation::time::iso_local::HostPreparationError::Application { error, cause }
                    ) if error == &KerykeionError::InvalidConfiguration(expected.clone())
                        && matches!(
                            cause.as_ref(),
                            crate::foundation::time::iso_local::HostPreparationError::Conversion(
                                KerykeionError::UnrepresentableInstant(message)
                            ) if message == "date value out of range"
                        )
                ) && stages.borrow().is_empty()
            } else {
                matches!(
                    &error,
                    super::HostIsoSubjectError::Subject(
                        KerykeionError::InvalidConfiguration(message)
                    ) if message == &expected
                ) && *stages.borrow() == ["paths"]
            };
            assert_eq!(data, original);
            assert!(backend.events.borrow().is_empty());
            outcomes.push((explicit, raw, correct, error));
        }
    }
    assert!(
        outcomes.iter().all(|(_, _, correct, _)| *correct),
        "{outcomes:?}"
    );
}

#[test]
fn typed_iso_capacity_wraps_local_year_overflow_with_converter_detail() {
    let files = BirthHostInputs::new();
    let raw = "9999-12-31T23:59:59Z";
    assert!(crate::foundation::time::parse_iso_utc_moment(raw).is_ok());
    let mut outcomes = Vec::new();
    for explicit in [false, true] {
        let backend = Backend::default();
        let stages = RefCell::new(Vec::new());
        let mut birth = input();
        birth.tz_str = Some("Scope/Fixed".into());
        let data = super::IsoUtcData {
            birth,
            iso_utc_time: raw.into(),
        };
        let original = data.clone();
        let error = iso_capacity_stage_result(
            &backend,
            &data,
            &crate::subjects::location::SealedTransport,
            &files,
            explicit,
            &stages,
        )
        .unwrap_err();
        let expected = format!(
            "ISO UTC timestamp '{raw}' is outside the representable date range once \
             converted to 'Scope/Fixed': date value out of range."
        );
        let correct = if explicit {
            matches!(
                &error,
                super::HostIsoSubjectError::Timezone(
                    crate::foundation::time::iso_local::HostPreparationError::Application { error, cause }
                ) if error == &KerykeionError::InvalidConfiguration(expected.clone())
                    && matches!(
                        cause.as_ref(),
                        crate::foundation::time::iso_local::HostPreparationError::Conversion(
                            KerykeionError::UnrepresentableInstant(message)
                        ) if message == "date value out of range"
                    )
            ) && stages.borrow().is_empty()
        } else {
            matches!(
                &error,
                super::HostIsoSubjectError::Subject(
                    KerykeionError::InvalidConfiguration(message)
                ) if message == &expected
            ) && *stages.borrow() == ["paths"]
        };
        assert_eq!(data, original);
        assert!(backend.events.borrow().is_empty());
        outcomes.push((explicit, correct, error));
    }
    assert!(
        outcomes.iter().all(|(_, correct, _)| *correct),
        "{outcomes:?}"
    );
}

#[test]
fn supplied_house_producer_reuses_projection_and_preserves_native_default() {
    use super::preparation::{SubjectProducer, SubjectProducerEvent};
    struct Producer {
        mode: u8,
        calls: usize,
    }
    impl SubjectProducer for Producer {
        fn houses(&mut self, request: &HouseRequest) -> Result<Option<HouseRing>> {
            self.calls += 1;
            if self.mode == 2 {
                return Err(KerykeionError::InternalError(
                    "supplied house failure".into(),
                ));
            }
            if self.mode == 0 {
                return Ok(None);
            }
            let mut ring = Backend::default().houses(request)?;
            for cusp in &mut ring.cusps {
                *cusp = (*cusp + 20.0) % 360.0;
            }
            ring.ascendant += 20.0;
            ring.medium_coeli += 20.0;
            ring.source = EphemerisSource::Other;
            ring.source_is_requested = false;
            Ok(Some(ring))
        }
        fn is_diurnal(&mut self, _: [f64; 4]) -> Result<Option<bool>> {
            Ok((self.mode == 1).then_some(true))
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
    for mode in 0..=2 {
        let backend = Backend {
            house_failure: mode != 0,
            ..Default::default()
        };
        let prepared = PreparedSubject::from_civil_offset(&input(), 7200).unwrap();
        let mut producer = Producer { mode, calls: 0 };
        let outcome = prepared.calculate_with_execution(
            &backend,
            crate::subjects::subject::SubjectExecution::new(&mut |_| Ok(()), &mut |_, value| {
                Ok(value)
            })
            .with_producers(Some(&mut producer)),
        );
        assert_eq!(producer.calls, 1);
        assert_eq!(
            backend
                .events
                .borrow()
                .iter()
                .filter(|event| **event == "houses")
                .count(),
            usize::from(mode == 0)
        );
        if mode == 2 {
            assert_eq!(
                outcome.result.unwrap_err(),
                KerykeionError::InternalError("supplied house failure".into())
            );
        } else {
            let subject = outcome.result.unwrap();
            assert_eq!(subject.is_diurnal, Some(mode == 1));
            assert_eq!(
                subject.first_house.abs_pos,
                if mode == 0 { 10.0 } else { 30.0 }
            );
            assert!(
                subject
                    .ephemeris_warnings
                    .iter()
                    .all(|warning| warning.point_name != "houses")
            );
        }
    }
}

#[test]
fn supplied_horizontal_producer_owns_optional_local_space_without_native_retry() {
    use super::preparation::{SubjectProducer, SubjectProducerEvent};
    struct Producer {
        fail: bool,
        calls: usize,
    }
    impl SubjectProducer for Producer {
        fn horizontal(
            &mut self,
            request: &HorizontalRequest,
        ) -> Result<Option<HorizontalPosition>> {
            self.calls += 1;
            assert_eq!(request.observer, (12.5, 41.9, 0.0));
            assert!(request.tropical_longitude.is_finite());
            if self.fail {
                Err(KerykeionError::BackendFailure(
                    "supplied horizon unavailable".into(),
                ))
            } else {
                Ok(Some(HorizontalPosition {
                    azimuth: 12.34567,
                    altitude: -4.56789,
                }))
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
    for fail in [false, true] {
        let backend = Backend::default();
        let mut data = input();
        data.calculate_local_space = true;
        let prepared = PreparedSubject::from_civil_offset(&data, 7200).unwrap();
        let mut producer = Producer { fail, calls: 0 };
        let subject = prepared
            .calculate_with_execution(
                &backend,
                crate::subjects::subject::SubjectExecution::new(
                    &mut |_| Ok(()),
                    &mut |_, value| Ok(value),
                )
                .with_producers(Some(&mut producer)),
            )
            .result
            .unwrap();
        assert!(producer.calls >= 2);
        let sun = subject.sun.unwrap();
        assert_eq!(sun.azimuth, (!fail).then_some(12.3457));
        assert_eq!(sun.altitude_above_horizon, (!fail).then_some(-4.5679));
    }
}

// Direct point-path controls need the private calculation workspace. All input
// preparation reuses the existing fixture; no production constructor is exposed.
fn provenance_calculation(
    perspective: crate::foundation::systems::Perspective,
) -> super::workspace::Calculation {
    let mut request = prepared(&input(), clock).unwrap();
    request.config.perspective = perspective;
    let location = request.location;
    let civil = request.civil;
    let moment = request.moment;
    let config = request.config;
    // Selection retains duplicates; cap the storage hint at the finite
    // catalog. Omissions and prerequisites still follow the same pipeline.
    let point_capacity = request
        .active_points
        .len()
        .min(crate::foundation::points::AstrologicalPoint::ALL_NAMES.len());
    super::workspace::Calculation {
        name: request.name,
        city: location.city,
        nation: location.nation,
        lng: location.lng,
        lat: location.lat,
        altitude: location.altitude,
        tz_str: location.tz_str,
        year: civil.year,
        month: civil.month,
        day: civil.day,
        hour: civil.hour,
        minute: civil.minute,
        local_iso: moment.local_iso,
        utc_iso: moment.utc_iso,
        julian_day: moment.julian_day,
        day_of_week: civil.day_of_week,
        perspective: config.perspective,
        zodiac: config.zodiac_type,
        houses_system: config.houses_system,
        config,
        active_points: request.active_points,
        fixed_stars: request.fixed_stars,
        cusps: [0.0; 12],
        house_inputs: Default::default(),
        angle_houses: Vec::new(),
        vertex_longitude: 0.0,
        points: std::collections::HashMap::with_capacity(point_capacity),
        calculated: Vec::with_capacity(point_capacity),
        fixed_star_results: Vec::new(),
        warnings: Vec::new(),
        fallbacks: Vec::new(),
        is_diurnal: true,
        ayanamsa_value: None,
        gauquelin_sector_cusps: None,
        lunar_phase: None,
        ordinary_models: false,
        luminary_updates: Vec::new(),
        nutation: None,
        nakshatra_ayanamsa: None,
        nakshatra_ayanamsa_value: None,
    }
}

fn acquire_provenance_point(
    backend: &Backend,
    ensure: bool,
    calc: &mut super::workspace::Calculation,
) {
    let mut projector = None;
    let mut producers = None;
    if ensure {
        super::points::ensure_point(
            backend,
            calc,
            AstrologicalPoint::Sun,
            &mut projector,
            &mut producers,
        )
        .unwrap();
    } else {
        let center = super::points::planetocentric_center_id(calc.perspective);
        let degenerate = super::points::degenerate_center_id(calc.perspective);
        super::points::calculate_single(
            backend,
            calc,
            AstrologicalPoint::Sun,
            BodyId(0),
            super::points::PointCenters {
                planetocentric: center,
                degenerate,
            },
            &mut projector,
            &mut producers,
        )
        .unwrap();
    }
}

#[test]
fn planetocentric_provenance_waits_for_native_trace_in_both_point_paths() {
    for ensure in [false, true] {
        let backend = Backend::default();
        let mut calc =
            provenance_calculation(crate::foundation::systems::Perspective::Selenocentric);
        acquire_provenance_point(&backend, ensure, &mut calc);
        let sun = calc.get("sun").unwrap();
        assert!(sun.source.is_none() && sun.precision_class.is_none());
        super::points::apply_trace_provenance(&backend, &mut calc, &mut None).unwrap();
        let sun = calc.get("sun").unwrap();
        assert!(sun.source.is_none() && sun.precision_class.is_none());
        assert_eq!(&*backend.events.borrow(), &["position"]);
    }
}

#[test]
fn planetocentric_provenance_enriches_only_an_actual_target_trace() {
    for ensure in [false, true] {
        let backend = Backend {
            trace: Some([(0, "LEB".to_owned()), (1, "Analytical".to_owned())].into()),
            ..Backend::default()
        };
        let mut calc =
            provenance_calculation(crate::foundation::systems::Perspective::Selenocentric);
        acquire_provenance_point(&backend, ensure, &mut calc);
        let sun = calc.get("sun").unwrap();
        let geometry = (
            sun.abs_pos,
            sun.speed,
            sun.declination,
            sun.ecliptic_latitude,
        );
        assert!(sun.source.is_none() && sun.precision_class.is_none());
        super::points::apply_trace_provenance(&backend, &mut calc, &mut None).unwrap();
        let sun = calc.get("sun").unwrap();
        assert_eq!(sun.source.as_deref(), Some("LEB"));
        assert_eq!(sun.precision_class.as_deref(), Some("ephemeris"));
        assert!(sun.ephemeris_coverage_start_jd.is_none());
        assert!(sun.ephemeris_coverage_end_jd.is_none());
        assert!(sun.source_reviewed.is_none());
        assert!(calc.get("moon").is_none());
        assert!(
            geometry
                == (
                    sun.abs_pos,
                    sun.speed,
                    sun.declination,
                    sun.ecliptic_latitude
                ),
            "trace metadata changed point geometry"
        );
        assert_eq!(&*backend.events.borrow(), &["position"]);
    }
}

#[test]
fn served_trace_can_supply_absent_coverage_or_propagate_a_failure() {
    use super::preparation::{SubjectProducer, SubjectProducerEvent};

    struct Producer {
        fail: bool,
        calls: Vec<(i32, u64)>,
    }

    impl SubjectProducer for Producer {
        fn event(&mut self, _: &SubjectProducerEvent) -> Result<()> {
            panic!("trace provenance must not dispatch producer events")
        }

        fn gauquelin_requested(&mut self) -> Result<bool> {
            panic!("trace provenance must not select Gauquelin enrichment")
        }

        fn nutation_requested(&mut self) -> Result<bool> {
            panic!("trace provenance must not select nutation enrichment")
        }

        fn trace_sources(&mut self) -> Option<Result<Vec<(i32, String)>>> {
            Some(Ok(vec![(1, "LEB".into()), (0, "LEB".into())]))
        }

        fn trace_coverage(
            &mut self,
            body: i32,
            day: f64,
        ) -> Option<Result<Option<crate::backend::diagnostics::BodyCoverage>>> {
            self.calls.push((body, day.to_bits()));
            Some(if self.fail {
                Err(KerykeionError::InternalError(
                    "coverage callback failed".into(),
                ))
            } else {
                Ok(None)
            })
        }
    }

    for fail in [false, true] {
        let backend = Backend {
            trace: Some([(0, "different native trace".to_owned())].into()),
            ..Backend::default()
        };
        let mut calc =
            provenance_calculation(crate::foundation::systems::Perspective::Selenocentric);
        acquire_provenance_point(&backend, true, &mut calc);
        let mut producer = Producer {
            fail,
            calls: Vec::new(),
        };
        let result =
            super::points::apply_trace_provenance(&backend, &mut calc, &mut Some(&mut producer));
        assert_eq!(backend.coverage_calls.get(), 0);
        assert_eq!(producer.calls, [(0, calc.julian_day.to_bits())]);
        if fail {
            assert!(matches!(result, Err(KerykeionError::InternalError(message))
                if message == "coverage callback failed"));
        } else {
            assert_eq!(result.unwrap().unwrap()[&0], "LEB");
            let sun = calc.get("sun").unwrap();
            assert_eq!(sun.source.as_deref(), Some("LEB"));
            assert!(sun.ephemeris_coverage_start_jd.is_none());
            assert!(sun.source_reviewed.is_none());
        }
    }
}

#[test]
fn planetocentric_provenance_keeps_ordinary_noncenter_defaults() {
    for ensure in [false, true] {
        let backend = Backend::default();
        let mut calc =
            provenance_calculation(crate::foundation::systems::Perspective::ApparentGeocentric);
        acquire_provenance_point(&backend, ensure, &mut calc);
        super::points::apply_trace_provenance(&backend, &mut calc, &mut None).unwrap();
        let sun = calc.get("sun").unwrap();
        assert_eq!(sun.source.as_deref(), Some("LibEphemeris"));
        assert_eq!(
            sun.precision_class.as_deref(),
            Some(PrecisionClass::Analytical.as_str())
        );
        assert_eq!(&*backend.events.borrow(), &["position"]);
    }
}
