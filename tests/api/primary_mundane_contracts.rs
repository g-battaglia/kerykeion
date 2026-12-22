use super::{input, support::SyntheticBackend};
use kerykeion_core::backend::{
    EclipticPosition, EngineId, EquatorialPosition, EquatorialRequest, EquatorialService,
    PositionRequest, PositionService, TimeAngleService,
};
use kerykeion_core::configuration::settings::BodyId;
use kerykeion_core::foundation::enums::{Sign, ZodiacType};
use kerykeion_core::foundation::points::AstrologicalPoint;
use kerykeion_core::foundation::systems::{Perspective, SiderealMode};
use kerykeion_core::sky::mundane_aspects::{
    MundaneAspectEvent, MundaneAspectFactory, MundaneBody, MundaneEphemeris, MundaneSearchOptions,
    ZodiacConfig, scan_mundane_aspects_raw, validate_zodiac,
};
use kerykeion_core::subjects::subject::create_subject;
use kerykeion_core::techniques::primary_directions::{
    PrimaryDirectionAspect, PrimaryDirectionDiagnostic, PrimaryDirectionSettings,
    ascensional_difference, compute_speculum_with_settings, compute_with_settings,
};
use kerykeion_core::techniques::progressions::ProgressionCalendar;
use kerykeion_core::{KerykeionError, Result};
use std::cell::RefCell;
use std::collections::HashMap;

#[test]
fn primary_direction_selection_preserves_raw_invalid_values_and_first_valid_name() {
    use PrimaryDirectionAspect::{Invalid, Name};

    let settings = PrimaryDirectionSettings {
        aspect_angles: vec![("opposition".into(), 180.0), ("caller angle".into(), 60.0)],
        ..PrimaryDirectionSettings::default()
    };
    assert_eq!(
        settings.resolve_arguments(None).unwrap(),
        ["opposition", "caller angle"]
    );
    assert!(settings.resolve_arguments(Some(&[])).unwrap().is_empty());
    let names = [
        Name("caller angle".into()),
        Name("opposition".into()),
        Name("caller angle".into()),
    ];
    assert_eq!(
        settings.resolve_arguments(Some(&names)).unwrap(),
        ["caller angle", "opposition"]
    );

    let values = [
        Invalid("False".into()),
        Name("caller angle".into()),
        Name("can't match".into()),
        Invalid("False".into()),
        Name("Caller angle".into()),
    ];
    let expected = KerykeionError::InvalidConfiguration(
        "Unknown primary-direction aspects: [False, \"can't match\", False, 'Caller angle']. Valid values: opposition, caller angle.".into(),
    );
    assert_eq!(
        settings.resolve_arguments(Some(&values)).unwrap_err(),
        expected
    );
    assert_eq!(
        settings.invalid_aspects(&[
            "False".into(),
            "\"can't match\"".into(),
            "False".into(),
            "'Caller angle'".into()
        ]),
        expected,
    );
}

struct DirectionProbe {
    requests: RefCell<Vec<EquatorialRequest>>,
    obliquity: f64,
}

impl EquatorialService for DirectionProbe {
    fn engine(&self) -> EngineId {
        EngineId::Swiss
    }

    fn equatorial(&self, request: &EquatorialRequest) -> Result<EquatorialPosition> {
        self.requests.borrow_mut().push(request.clone());
        Ok(EquatorialPosition {
            right_ascension: if request.point == AstrologicalPoint::Sun {
                60.0
            } else {
                120.0
            },
            declination: 0.0,
        })
    }
}

impl TimeAngleService for DirectionProbe {
    fn engine(&self) -> EngineId {
        EngineId::Swiss
    }

    fn true_obliquity(&self, _: f64) -> Result<f64> {
        Ok(self.obliquity)
    }

    fn greenwich_sidereal_time_hours(&self, _: f64) -> Result<f64> {
        Ok(4.0)
    }
}

#[test]
fn primary_direction_tables_control_provider_ids_and_geometry_diagnostics() {
    let mut subject = create_subject(&SyntheticBackend::default(), &input()).unwrap();
    subject.sun.as_mut().unwrap().abs_pos = 40.0;
    subject.moon.as_mut().unwrap().abs_pos = 350.0;
    let provider = DirectionProbe {
        requests: RefCell::new(Vec::new()),
        obliquity: f64::INFINITY,
    };
    let settings = PrimaryDirectionSettings {
        direction_points: vec!["Moon".into(), "Sun".into()],
        aspect_angles: vec![("caller angle".into(), 60.0)],
        planets: HashMap::from([("Moon".into(), BodyId(71)), ("Sun".into(), BodyId(82))]),
    };
    let rows = compute_speculum_with_settings(&provider, (&subject).into(), &settings).unwrap();
    assert_eq!(
        rows.iter()
            .map(|row| (row.name.as_str(), row.right_ascension.to_bits()))
            .collect::<Vec<_>>(),
        [("Moon", 120.0_f64.to_bits()), ("Sun", 60.0_f64.to_bits())],
    );
    let read = provider.requests.take();
    assert_eq!(
        read.iter()
            .map(|request| (request.point, request.body, request.julian_day.to_bits()))
            .collect::<Vec<_>>(),
        [
            (
                AstrologicalPoint::Moon,
                BodyId(71),
                subject.julian_day.to_bits()
            ),
            (
                AstrologicalPoint::Sun,
                BodyId(82),
                subject.julian_day.to_bits()
            )
        ],
    );

    let calls = RefCell::new(Vec::new());
    let collect = |diagnostic: PrimaryDirectionDiagnostic<'_>| {
        calls.borrow_mut().push((
            diagnostic.longitude.to_bits(),
            diagnostic.significator.to_owned(),
            diagnostic.error.clone(),
        ));
        Ok(())
    };
    let directions = compute_with_settings(
        &provider,
        (&subject).into(),
        120.0,
        "ptolemy",
        None,
        &settings,
        Some(&collect),
    )
    .unwrap();
    assert!(directions.is_empty());
    let math = KerykeionError::InvalidConfiguration("math domain error".into());
    assert_eq!(
        calls.into_inner(),
        [
            (100.0_f64.to_bits(), "Moon".to_owned(), math.clone()),
            (340.0_f64.to_bits(), "Moon".to_owned(), math.clone()),
            (50.0_f64.to_bits(), "Sun".to_owned(), math.clone()),
            (290.0_f64.to_bits(), "Sun".to_owned(), math),
        ],
    );
    assert_eq!(provider.requests.take(), read);

    let count = RefCell::new(0);
    let refusal = KerykeionError::BackendFailure("direction diagnostic refused".into());
    let reject = |diagnostic: PrimaryDirectionDiagnostic<'_>| {
        assert_eq!(diagnostic.significator, "Moon");
        assert_eq!(diagnostic.longitude.to_bits(), 100.0_f64.to_bits());
        *count.borrow_mut() += 1;
        Err(refusal.clone())
    };
    assert_eq!(
        compute_with_settings(
            &provider,
            (&subject).into(),
            120.0,
            "ptolemy",
            None,
            &settings,
            Some(&reject),
        )
        .unwrap_err(),
        refusal,
    );
    assert_eq!(count.into_inner(), 1);

    let forecast = DirectionProbe {
        requests: RefCell::new(Vec::new()),
        obliquity: 0.0,
    };
    let without_sun = PrimaryDirectionSettings {
        planets: HashMap::from([("Moon".into(), BodyId(71))]),
        ..settings
    };
    let rows = compute_speculum_with_settings(&forecast, (&subject).into(), &without_sun).unwrap();
    assert_eq!(rows[1].name, "Sun");
    assert_eq!(rows[1].right_ascension.to_bits(), 40.0_f64.to_bits());
    let requests = forecast.requests.into_inner();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].body, BodyId(71));
}

#[test]
fn ascensional_difference_preserves_finite_clamps_and_inherited_special_values() {
    assert!((ascensional_difference(30.0, 45.0) - 35.264_389_682_754_65).abs() < 1e-12);
    for (declination, pole, expected) in [
        (80.0, 80.0, 90.0_f64),
        (-80.0, 80.0, -90.0),
        (-0.0, 10.0, -0.0),
        (f64::NAN, 20.0, 90.0),
        (20.0, f64::NAN, 90.0),
        (f64::INFINITY, 20.0, 0.0),
        (20.0, f64::NEG_INFINITY, 0.0),
    ] {
        assert_eq!(
            ascensional_difference(declination, pole).to_bits(),
            expected.to_bits()
        );
    }
}

#[test]
fn mundane_zodiac_config_distinguishes_a_scan_frame_from_its_sidereal_mode() {
    let sidereal = validate_zodiac(ZodiacType::Sidereal, Some(SiderealMode::Lahiri)).unwrap();
    assert_eq!(
        sidereal,
        ZodiacConfig {
            zodiac: ZodiacType::Sidereal,
            sidereal: Some(SiderealMode::Lahiri)
        }
    );
    let tropical = validate_zodiac(ZodiacType::Tropical, Some(SiderealMode::User)).unwrap();
    assert_eq!(
        tropical,
        ZodiacConfig {
            zodiac: ZodiacType::Tropical,
            sidereal: None
        }
    );
    assert_eq!(
        validate_zodiac(ZodiacType::Sidereal, None).unwrap_err(),
        KerykeionError::ApplicationError(
            "sidereal_mode is required when zodiac_type='Sidereal'.".into()
        ),
    );
}

const START: f64 = 2_451_545.0;
const END: f64 = START + 0.125;
const POINTS: &[&str] = &["Mercury", "Moon"];
const CONJUNCTION: &[&str] = &["conjunction"];

#[derive(Debug, PartialEq, Eq)]
enum MundaneCall {
    Position(i32, u64),
    Calendar(u64, bool),
    Configure(String, Option<String>),
}

struct ScanProbe<'a> {
    calls: &'a RefCell<Vec<MundaneCall>>,
    fail_geometry: bool,
}

impl MundaneEphemeris for ScanProbe<'_> {
    fn lon_speed(&self, _: f64, _: MundaneBody) -> Result<(f64, f64)> {
        panic!("these scans use captured scalar IDs")
    }

    fn lon_speed_id(&self, day: f64, id: i32) -> Result<(f64, f64)> {
        self.calls
            .borrow_mut()
            .push(MundaneCall::Position(id, day.to_bits()));
        Ok((45.1234567, -0.2))
    }

    fn difference(&self, one: f64, two: f64) -> Result<f64> {
        if self.fail_geometry {
            return Err(KerykeionError::BackendFailure(
                "caller difference refused".into(),
            ));
        }
        Ok(kerykeion_core::analysis::aspects::difdeg2n(one, two))
    }
}

#[test]
fn raw_mundane_scan_preserves_arbitrary_names_ids_aspects_and_original_error() {
    let calls = RefCell::new(Vec::new());
    let provider = ScanProbe {
        calls: &calls,
        fail_geometry: false,
    };
    let bodies = [("caller one".into(), i32::MIN), ("caller two".into(), 71)];
    let settings = [("caller aspect".into(), 0.0)];
    let events = scan_mundane_aspects_raw(&provider, START, END, &bodies, &settings).unwrap();
    assert_eq!(
        events,
        [MundaneAspectEvent {
            point_a: "caller one".into(),
            point_b: "caller two".into(),
            aspect: "caller aspect".into(),
            degrees: 0.0,
            julian_day: START,
        }]
    );
    assert_eq!(
        calls.take(),
        [
            MundaneCall::Position(i32::MIN, START.to_bits()),
            MundaneCall::Position(i32::MIN, END.to_bits()),
            MundaneCall::Position(71, START.to_bits()),
            MundaneCall::Position(71, END.to_bits()),
        ]
    );
    assert!(
        scan_mundane_aspects_raw(&provider, END, START, &bodies, &settings)
            .unwrap()
            .is_empty()
    );
    assert!(calls.borrow().is_empty());

    let failing = ScanProbe {
        fail_geometry: true,
        ..provider
    };
    assert_eq!(
        scan_mundane_aspects_raw(&failing, START, END, &bodies, &settings).unwrap_err(),
        KerykeionError::BackendFailure("caller difference refused".into()),
    );
}

struct ScanCalendar<'a> {
    calls: &'a RefCell<Vec<MundaneCall>>,
}

impl ProgressionCalendar for ScanCalendar<'_> {
    fn julday(&self, _: i32, _: u8, _: u8, _: f64, _: bool) -> Result<f64> {
        panic!("field projection requires only the reverse calendar lookup")
    }

    fn revjul(&self, day: f64, gregorian: bool) -> Result<(i32, u8, u8, f64)> {
        self.calls
            .borrow_mut()
            .push(MundaneCall::Calendar(day.to_bits(), gregorian));
        Ok((-12, 7, 8, 6.5))
    }
}

#[test]
fn mundane_calendar_entry_defers_configuration_and_projects_exact_event_order() {
    let calls = RefCell::new(Vec::new());
    let provider = ScanProbe {
        calls: &calls,
        fail_geometry: false,
    };
    let calendar = ScanCalendar { calls: &calls };
    let configure = |config: ZodiacConfig| {
        calls.borrow_mut().push(MundaneCall::Configure(
            config.zodiac.to_string(),
            config.sidereal.map(|mode| mode.to_string()),
        ));
        Ok(())
    };
    let scan = |start, end, points, aspects| {
        MundaneAspectFactory::from_julian_day_with_calendar(
            &provider,
            start,
            end,
            MundaneSearchOptions {
                points: Some(points),
                aspects: Some(aspects),
                zodiac: ZodiacType::Sidereal,
                sidereal: Some(SiderealMode::Lahiri),
            },
            &calendar,
            Some(&configure),
        )
    };
    assert!(
        scan(END, START, POINTS, CONJUNCTION)
            .unwrap()
            .aspects
            .is_empty()
    );
    assert!(
        scan(START, END, &[], CONJUNCTION)
            .unwrap()
            .aspects
            .is_empty()
    );
    assert!(scan(START, END, POINTS, &[]).unwrap().aspects.is_empty());
    assert!(calls.borrow().is_empty());

    let collection = scan(START, END, POINTS, CONJUNCTION).unwrap();
    let [event] = collection.aspects.as_slice() else {
        panic!("expected a single exact aspect");
    };
    assert_eq!(
        (
            event.point_a.as_str(),
            event.point_b.as_str(),
            event.aspect.as_str()
        ),
        ("Moon", "Mercury", "conjunction")
    );
    assert_eq!(event.iso_utc, "-0012-07-08T06:30:00Z");
    assert_eq!(event.point_a_longitude.to_bits(), 45.123457_f64.to_bits());
    assert_eq!(event.point_a_sign, Sign::Tau);
    assert!(event.point_a_retrograde && event.point_b_retrograde);
    assert_eq!(
        calls.take(),
        [
            MundaneCall::Configure("Sidereal".into(), Some("LAHIRI".into())),
            MundaneCall::Position(1, START.to_bits()),
            MundaneCall::Position(1, END.to_bits()),
            MundaneCall::Position(2, START.to_bits()),
            MundaneCall::Position(2, END.to_bits()),
            MundaneCall::Position(1, START.to_bits()),
            MundaneCall::Position(2, START.to_bits()),
            MundaneCall::Calendar(START.to_bits(), true),
        ]
    );

    let refusal = KerykeionError::BackendFailure("sidereal configuration refused".into());
    assert_eq!(
        MundaneAspectFactory::from_julian_day_with_calendar(
            &provider,
            START,
            END,
            MundaneSearchOptions {
                points: Some(POINTS),
                aspects: Some(CONJUNCTION),
                zodiac: ZodiacType::Sidereal,
                sidereal: Some(SiderealMode::Lahiri),
            },
            &calendar,
            Some(&|_| Err(refusal.clone())),
        )
        .unwrap_err(),
        refusal,
    );
    assert!(calls.borrow().is_empty());
}

struct PairProbe(RefCell<Vec<PositionRequest>>);

impl PositionService for PairProbe {
    fn engine(&self) -> EngineId {
        EngineId::Swiss
    }

    fn position(&self, _: &PositionRequest) -> Result<EclipticPosition> {
        panic!("mundane scanning needs only ecliptic longitude and speed")
    }

    fn ecliptic_longitude_speed(&self, request: &PositionRequest) -> Result<(f64, f64)> {
        self.0.borrow_mut().push(request.clone());
        Ok((45.1234567, -0.2))
    }
}

#[test]
fn mundane_backend_entries_preserve_iso_conversion_and_exact_point_requests() {
    let backend = PairProbe(RefCell::new(Vec::new()));
    let direct = MundaneAspectFactory::from_julian_day_backend(
        &backend,
        START,
        END,
        MundaneSearchOptions {
            points: Some(POINTS),
            aspects: Some(CONJUNCTION),
            zodiac: ZodiacType::Sidereal,
            sidereal: Some(SiderealMode::Lahiri),
        },
    )
    .unwrap();
    let direct_reads = backend.0.take();
    let iso = MundaneAspectFactory::from_iso_range_backend(
        &backend,
        "2000-01-01T13:00:00+01:00",
        "2000-01-01T16:00:00+01:00",
        MundaneSearchOptions {
            points: Some(POINTS),
            aspects: Some(CONJUNCTION),
            zodiac: ZodiacType::Sidereal,
            sidereal: Some(SiderealMode::Lahiri),
        },
    )
    .unwrap();
    assert_eq!(iso, direct);
    assert_eq!(iso.start_jd.to_bits(), START.to_bits());
    assert_eq!(iso.end_jd.to_bits(), END.to_bits());
    let [aspect] = iso.aspects.as_slice() else {
        panic!("expected one exact mundane aspect");
    };
    assert_eq!(aspect.iso_utc, "2000-01-01T12:00:00Z");
    assert_eq!(backend.0.take(), direct_reads);
    assert_eq!(
        direct_reads
            .iter()
            .map(|request| (request.point, request.body, request.julian_day.to_bits()))
            .collect::<Vec<_>>(),
        [
            (AstrologicalPoint::Moon, BodyId(1), START.to_bits()),
            (AstrologicalPoint::Moon, BodyId(1), END.to_bits()),
            (AstrologicalPoint::Mercury, BodyId(2), START.to_bits()),
            (AstrologicalPoint::Mercury, BodyId(2), END.to_bits()),
            (AstrologicalPoint::Moon, BodyId(1), START.to_bits()),
            (AstrologicalPoint::Mercury, BodyId(2), START.to_bits()),
        ],
    );
    for request in &direct_reads {
        assert_eq!(request.zodiac, ZodiacType::Sidereal);
        assert_eq!(request.sidereal, Some(SiderealMode::Lahiri));
        assert_eq!(request.perspective, Perspective::ApparentGeocentric);
        assert_eq!(request.observer, None);
        assert_eq!(request.planetocentric_center, None);
    }
    let error = MundaneAspectFactory::from_iso_range_backend(
        &backend,
        "invalid",
        "2000-01-01",
        MundaneSearchOptions {
            points: Some(POINTS),
            aspects: Some(CONJUNCTION),
            zodiac: ZodiacType::Sidereal,
            sidereal: None,
        },
    )
    .unwrap_err();
    assert_eq!(
        error,
        KerykeionError::ApplicationError(
            "sidereal_mode is required when zodiac_type='Sidereal'.".into()
        )
    );
    let error = MundaneAspectFactory::from_iso_range_backend(
        &backend,
        "invalid",
        "2000-01-01",
        MundaneSearchOptions {
            points: Some(POINTS),
            aspects: Some(CONJUNCTION),
            ..Default::default()
        },
    )
    .unwrap_err();
    assert!(
        matches!(error, KerykeionError::ApplicationWithCause { ref message, .. } if message.starts_with("Invalid ISO date/datetime for mundane aspect range (start_date='invalid', end_date='2000-01-01'):"))
    );
    assert!(backend.0.borrow().is_empty());
}
