use chrono::{DateTime, Utc};
use kerykeion_core::backend::{
    EclipseSearchService, EclipticPosition, EngineId, GlobalLunarEclipse, GlobalSolarEclipse,
    LunarEclipseKind, PositionRequest, PositionService, RiseSetEvents, RiseSetService,
};
use kerykeion_core::configuration::settings::BodyId;
use kerykeion_core::foundation::enums::{Sign, ZodiacType};
use kerykeion_core::foundation::host_timezone::HostTimezonePaths;
use kerykeion_core::foundation::points::{AstrologicalPoint, LunarPhaseEmoji, LunarPhaseName};
use kerykeion_core::foundation::systems::{SiderealMode, parse_search_zodiac};
use kerykeion_core::sky::lunations::{
    BackendSunMoon, LunationEphemeris, LunationFinderFactory, LunationPhase, ZodiacConfig,
    validate_zodiac,
};
use kerykeion_core::sky::moon_phase::{
    MoonPhaseDetailsFactory, MoonPhaseInput, MoonPhaseLunarEclipse, MoonPhaseLunarInput,
    MoonPhasePointInput, MoonPhaseServices, MoonPhaseSessions, MoonPhaseSunPosition,
    MoonPhaseVisibility, parse_iso_datetime_components, sun_position_from_equatorial_with_unit,
};
use kerykeion_core::sky::void_of_course::{
    BackendLongitudes, LongitudeProvider, VocBody, VoidOfCourseLocalMoment,
    VoidOfCourseMoonFactory, VoidOfCourseSettings, compute_void_of_course,
};
use kerykeion_core::techniques::progressions::ProgressionCalendar;
use kerykeion_core::{KerykeionError, Result};
use serde_json::json;
use std::cell::{Cell, RefCell};
use std::ffi::OsStr;

const START: f64 = 2_451_545.0;

#[test]
fn moon_phase_iso_components_use_utc_and_keep_microseconds_and_error_origin() {
    let aware = "2024-01-01T00:15:27.123456789+01:00";
    let naive = "2023-12-31T23:15:27.123456";
    for value in [aware, naive, "2023-12-31T23:15:27.123456Z"] {
        assert_eq!(
            parse_iso_datetime_components(Some(value)).unwrap(),
            (2023, 12, 31, 23, 15, 27, 123_456),
        );
    }
    for missing in [None, Some("")] {
        assert_eq!(
            parse_iso_datetime_components(missing).unwrap_err(),
            KerykeionError::InvalidConfiguration(
                "Cannot parse ISO datetime: value is empty or None.".into()
            ),
        );
    }
    let invalid = parse_iso_datetime_components(Some("not a date")).unwrap_err();
    let KerykeionError::ApplicationWithCause { message, cause } = invalid else {
        panic!("expected the original ISO parser cause");
    };
    assert!(message.starts_with("Cannot parse ISO datetime 'not a date':"));
    assert!(message.ends_with(&cause.to_string()));
}

#[test]
fn solar_position_uses_supplied_au_conversion_and_preserves_geometry_error() {
    let (altitude, azimuth, distance) =
        sun_position_from_equatorial_with_unit(280.46061837, 20.0, 1.5, START, 45.0, 0.0, 64.0)
            .unwrap();
    assert!((altitude - 65.0).abs() < 1e-9);
    assert!((azimuth - 180.0).abs() < 1e-9);
    assert_eq!(distance.to_bits(), 96.0_f64.to_bits());
    let failure = sun_position_from_equatorial_with_unit(15.0, 20.0, 1.5, 1e110, 45.0, 12.5, 64.0)
        .unwrap_err();
    assert_eq!(
        failure.kind(),
        kerykeion_core::foundation::error::ErrorKind::OutOfRange
    );
    assert!(matches!(failure, KerykeionError::NumericalOverflow(_)));
}

#[derive(Debug, PartialEq)]
enum Lookup {
    Configure(String, Option<String>),
    CivilToJulian(i32, u8, u8, f64, bool),
    JulianToCivil(f64, bool),
    Search(f64, f64),
    Tropical(f64),
    Chart(f64),
    LunarEclipse(f64),
    SolarEclipse(f64),
    ApparentSun(f64, f64, f64),
    SessionStart,
    SessionFinish,
    PhaseSearch(f64, f64, bool),
}

struct CalendarProbe<'a> {
    seen: &'a RefCell<Vec<Lookup>>,
    civil: (i32, u8, u8, f64),
}

impl ProgressionCalendar for CalendarProbe<'_> {
    fn julday(&self, year: i32, month: u8, day: u8, hours: f64, gregorian: bool) -> Result<f64> {
        self.seen
            .borrow_mut()
            .push(Lookup::CivilToJulian(year, month, day, hours, gregorian));
        Ok(START)
    }

    fn revjul(&self, jd: f64, gregorian: bool) -> Result<(i32, u8, u8, f64)> {
        self.seen
            .borrow_mut()
            .push(Lookup::JulianToCivil(jd, gregorian));
        Ok(self.civil)
    }
}

struct MissingPhase;

impl LunationEphemeris for MissingPhase {
    fn sun_moon_tropical(&self, _: f64) -> Result<(f64, f64)> {
        Err(KerykeionError::BackendFailure(
            "no surrounding phase".into(),
        ))
    }

    fn sun_moon_chart(&self, _: f64) -> Result<(f64, f64)> {
        panic!("no solved phase reaches the chart-position service")
    }
}

struct OverviewProbe<'a>(&'a RefCell<Vec<Lookup>>);

struct OverviewSessions<'a>(&'a RefCell<Vec<Lookup>>);

impl MoonPhaseSessions for OverviewSessions<'_> {
    fn run<T>(&self, operation: impl FnOnce() -> Result<T>) -> Result<T> {
        self.0.borrow_mut().push(Lookup::SessionStart);
        let result = operation();
        self.0.borrow_mut().push(Lookup::SessionFinish);
        result
    }

    fn phase_search(
        &self,
        ephemeris: &dyn LunationEphemeris,
        jd: f64,
        angle: f64,
        forward: bool,
    ) -> Result<Option<f64>> {
        self.0
            .borrow_mut()
            .push(Lookup::PhaseSearch(jd, angle, forward));
        ephemeris.phase_search(jd, angle, forward)
    }
}

impl RiseSetService for OverviewProbe<'_> {
    fn engine(&self) -> EngineId {
        EngineId::Swiss
    }

    fn rise_set(&self, _: f64, _: BodyId, _: f64, _: f64) -> Result<RiseSetEvents> {
        panic!("an unavailable timezone cannot open a horizon window")
    }

    fn meridian_transit(&self, _: f64, _: BodyId, _: f64, _: f64) -> Result<Option<f64>> {
        panic!("an unavailable timezone cannot open a horizon window")
    }
}

impl EclipseSearchService for OverviewProbe<'_> {
    fn engine(&self) -> EngineId {
        EngineId::Swiss
    }

    fn next_lunar_eclipse(&self, jd: f64) -> Result<Option<GlobalLunarEclipse>> {
        self.0.borrow_mut().push(Lookup::LunarEclipse(jd));
        Ok(Some(GlobalLunarEclipse {
            time_maximum_jd: START + 0.25,
            kind: LunarEclipseKind::Partial,
        }))
    }

    fn next_solar_eclipse(&self, jd: f64) -> Result<Option<GlobalSolarEclipse>> {
        self.0.borrow_mut().push(Lookup::SolarEclipse(jd));
        Ok(None)
    }
}

#[test]
fn moon_overview_keeps_captured_location_emoji_calendar_and_fallback_month() {
    let seen = RefCell::new(Vec::new());
    let backend = OverviewProbe(&seen);
    let calendar = CalendarProbe {
        seen: &seen,
        civil: (2001, 2, 3, 5.5),
    };
    let paths = HostTimezonePaths::from_python_tzpath(Some(OsStr::new("")));
    let solar = |jd, lat, lng| {
        seen.borrow_mut().push(Lookup::ApparentSun(jd, lat, lng));
        Ok(Some(MoonPhaseSunPosition {
            altitude: Some(10.0),
            azimuth: None,
            distance: None,
        }))
    };
    let services = MoonPhaseServices {
        calendar: &calendar,
        paths: &paths,
        synodic_month_days: 40.0,
        phases: Some(&MissingPhase),
        solar_position: Some(&solar),
    };
    let mut input = MoonPhaseInput {
        iso_formatted_utc_datetime: Some("2000-01-01T12:30:00Z".into()),
        iso_formatted_local_datetime: Some("ignored".into()),
        lat: Some(0.0),
        lng: Some(-43.5),
        tz_str: Some("Scope/Absent".into()),
        lunar_phase: Some(MoonPhaseLunarInput {
            degrees_between_s_m: 90.0,
            moon_phase_name: LunarPhaseName::FirstQuarter,
            moon_emoji: LunarPhaseEmoji::Full,
        }),
        sun: Some(MoonPhasePointInput { sign: Sign::Ari }),
        moon: Some(MoonPhasePointInput { sign: Sign::Can }),
    };
    let result =
        MoonPhaseDetailsFactory::from_input(&backend, &input, false, 2, &services).unwrap();
    let direct_json = serde_json::to_value(&result).unwrap();
    assert_eq!(result.moon.emoji, Some(LunarPhaseEmoji::Full));
    assert_eq!(
        result.moon.age_days_precise.map(f64::to_bits),
        Some(10.0_f64.to_bits())
    );
    assert_eq!(result.moon.age_days, Some(10));
    let eclipse = result.moon.next_lunar_eclipse.unwrap();
    assert_eq!(
        eclipse.eclipse_type.as_deref(),
        Some("Partial Lunar Eclipse")
    );
    assert_eq!(
        eclipse.datestamp.as_deref(),
        Some("Sat, 03 Feb 2001 05:30:00 +0000")
    );
    assert_eq!(eclipse.visibility_regions, None);
    assert!(
        serde_json::to_value(eclipse)
            .unwrap()
            .get("visibility_regions")
            .is_none()
    );
    assert_eq!(result.location.unwrap().longitude.as_deref(), Some("-43.5"));
    assert_eq!(result.sun.unwrap().position.unwrap().altitude, Some(10.0));
    assert_eq!(
        seen.take(),
        [
            Lookup::CivilToJulian(2000, 1, 1, 12.5, true),
            Lookup::LunarEclipse(START),
            Lookup::JulianToCivil(START + 0.25, true),
            Lookup::SolarEclipse(START),
            Lookup::ApparentSun(START, 0.0, -43.5),
        ],
    );

    let sessions = OverviewSessions(&seen);
    let scoped = MoonPhaseDetailsFactory::from_input_with_sessions(
        &backend, &input, false, 2, &services, &sessions,
    )
    .unwrap();
    assert_eq!(serde_json::to_value(scoped).unwrap(), direct_json);
    let mut expected = vec![Lookup::CivilToJulian(2000, 1, 1, 12.5, true)];
    for angle in [0.0, 90.0, 180.0, 270.0] {
        expected.extend([
            Lookup::SessionStart,
            Lookup::PhaseSearch(START, angle, true),
            Lookup::PhaseSearch(START, angle, false),
            Lookup::SessionFinish,
        ]);
    }
    expected.extend([
        Lookup::SessionStart,
        Lookup::LunarEclipse(START),
        Lookup::SessionFinish,
        Lookup::JulianToCivil(START + 0.25, true),
        Lookup::SessionStart,
        Lookup::SolarEclipse(START),
        Lookup::SessionFinish,
        Lookup::SessionStart,
        Lookup::ApparentSun(START, 0.0, -43.5),
        Lookup::SessionFinish,
    ]);
    assert_eq!(seen.take(), expected);

    let absent = sessions
        .moon_horizon(|| Err(KerykeionError::BackendFailure("polar horizon".into())))
        .unwrap();
    assert!(absent.is_none());
    let unexpected = KerykeionError::value_error("scope cleanup failed");
    assert_eq!(
        sessions
            .moon_horizon(|| Err(unexpected.clone()))
            .unwrap_err(),
        unexpected,
    );
    assert_eq!(
        seen.take(),
        [
            Lookup::SessionStart,
            Lookup::SessionFinish,
            Lookup::SessionStart,
            Lookup::SessionFinish,
        ]
    );
    let civil = MoonPhaseServices::civil_calendar();
    assert_eq!(
        civil.julday(2000, 1, 1, 12.0, true).unwrap().to_bits(),
        START.to_bits()
    );
    assert_eq!(civil.revjul(START, true).unwrap(), (2000, 1, 1, 12.0));

    input.lng = None;
    let result =
        MoonPhaseDetailsFactory::from_input(&backend, &input, false, 2, &services).unwrap();
    let location = result.location.unwrap();
    assert_eq!((location.latitude, location.longitude), (None, None));
    assert!(result.sun.unwrap().position.is_none());
    assert!(
        !seen
            .borrow()
            .iter()
            .any(|entry| matches!(entry, Lookup::ApparentSun(..)))
    );
}

#[test]
fn stored_lunar_visibility_fields_keep_supplied_text_and_omit_null() {
    let eclipse: MoonPhaseLunarEclipse =
        serde_json::from_value(json!({"visibility_regions": "caller regions"})).unwrap();
    assert_eq!(
        eclipse.visibility_regions.as_deref(),
        Some("caller regions")
    );
    assert_eq!(
        serde_json::to_value(eclipse).unwrap(),
        json!({"visibility_regions": "caller regions"})
    );
    let visibility: MoonPhaseVisibility =
        serde_json::from_value(json!({"visibility_rating": "caller rating"})).unwrap();
    assert_eq!(
        visibility.visibility_rating.as_deref(),
        Some("caller rating")
    );
    assert_eq!(
        serde_json::to_value(visibility).unwrap(),
        json!({"visibility_rating": "caller rating"})
    );
    let visibility: MoonPhaseVisibility =
        serde_json::from_value(json!({"visibility_rating": null})).unwrap();
    assert_eq!(visibility.visibility_rating, None);
    assert_eq!(serde_json::to_value(visibility).unwrap(), json!({}));
}

struct PhaseScan<'a> {
    seen: &'a RefCell<Vec<Lookup>>,
    target: Cell<f64>,
}

impl LunationEphemeris for PhaseScan<'_> {
    fn phase_search(&self, jd: f64, target: f64, forward: bool) -> Result<Option<f64>> {
        assert!(forward);
        self.seen.borrow_mut().push(Lookup::Search(jd, target));
        self.target.set(target);
        Ok(Some(if jd == START {
            START + target / 360.0
        } else {
            jd
        }))
    }

    fn sun_moon_tropical(&self, jd: f64) -> Result<(f64, f64)> {
        self.seen.borrow_mut().push(Lookup::Tropical(jd));
        Ok((0.0, self.target.get()))
    }

    fn sun_moon_chart(&self, jd: f64) -> Result<(f64, f64)> {
        self.seen.borrow_mut().push(Lookup::Chart(jd));
        Ok((45.0, 75.0))
    }
}

#[test]
fn lunation_calendar_entry_runs_selected_phases_in_default_order_and_projects_clock() {
    let seen = RefCell::new(Vec::new());
    let calendar = CalendarProbe {
        seen: &seen,
        civil: (-7, 1, 2, 3.25),
    };
    let provider = PhaseScan {
        seen: &seen,
        target: Cell::new(0.0),
    };
    let configure = |config: kerykeion_core::sky::lunations::ZodiacConfig| {
        seen.borrow_mut().push(Lookup::Configure(
            config.zodiac.as_str().into(),
            config.sidereal.map(|mode| mode.as_str().into()),
        ));
        Ok(())
    };
    let scan = |start, end, phases| {
        LunationFinderFactory::from_julian_day_with_calendar(
            &provider,
            (start, end),
            phases,
            ZodiacType::Sidereal,
            Some(SiderealMode::Lahiri),
            &calendar,
            Some(&configure),
        )
    };
    assert!(scan(START, START, None).unwrap().lunations.is_empty());
    assert!(
        scan(START, START + 1.0, Some(&[]))
            .unwrap()
            .lunations
            .is_empty()
    );
    assert!(seen.borrow().is_empty());

    let data = scan(START, START + 1.0, None).unwrap();
    let ordered = [
        ("new", 0.0),
        ("first_quarter", 90.0),
        ("full", 180.0),
        ("last_quarter", 270.0),
    ];
    assert_eq!(
        LunationPhase::ORDERED.map(|phase| (phase.name(), phase.angle())),
        ordered
    );
    assert_eq!(data.lunations.len(), ordered.len());
    let mut expected = vec![Lookup::Configure("Sidereal".into(), Some("LAHIRI".into()))];
    for (event, (phase, angle)) in data.lunations.iter().zip(ordered) {
        let hit = START + angle / 360.0;
        assert_eq!(event.phase, phase);
        assert_eq!(event.julian_day.to_bits(), hit.to_bits());
        assert_eq!(event.iso_utc, "-0007-01-02T03:15:00Z");
        assert_eq!((event.sun.sign, event.moon.sign), (Sign::Tau, Sign::Gem));
        expected.extend([
            Lookup::Search(START, angle),
            Lookup::Tropical(hit),
            Lookup::Chart(hit),
            Lookup::JulianToCivil(hit, true),
            Lookup::Search(hit + 15.0, angle),
        ]);
    }
    assert_eq!(seen.take(), expected);

    let error = KerykeionError::BackendFailure("lunation configuration refused".into());
    assert_eq!(
        LunationFinderFactory::from_julian_day_with_calendar(
            &provider,
            (START, START + 1.0),
            None,
            ZodiacType::Sidereal,
            Some(SiderealMode::Lahiri),
            &calendar,
            Some(&|_| Err(error.clone())),
        )
        .unwrap_err(),
        error,
    );
    assert!(seen.borrow().is_empty());
}

struct PairModes(RefCell<Vec<(bool, PositionRequest)>>);

impl PositionService for PairModes {
    fn engine(&self) -> EngineId {
        EngineId::Swiss
    }

    fn position(&self, _: &PositionRequest) -> Result<EclipticPosition> {
        panic!("the lunation pair uses scalar projections")
    }

    fn ecliptic_longitude(&self, request: &PositionRequest) -> Result<f64> {
        self.0.borrow_mut().push((false, request.clone()));
        Ok(20.0 + f64::from(request.body.raw()))
    }

    fn ecliptic_longitude_speed(&self, request: &PositionRequest) -> Result<(f64, f64)> {
        self.0.borrow_mut().push((true, request.clone()));
        Ok((30.0 + f64::from(request.body.raw()), 1.0))
    }
}

#[test]
fn lunation_zodiac_and_adapter_use_sidereal_mode_only_for_chart_pair() {
    let configuration = validate_zodiac(ZodiacType::Sidereal, Some(SiderealMode::Lahiri)).unwrap();
    assert_eq!(
        configuration,
        ZodiacConfig {
            zodiac: ZodiacType::Sidereal,
            sidereal: Some(SiderealMode::Lahiri)
        }
    );
    assert_eq!(
        validate_zodiac(ZodiacType::Tropical, Some(SiderealMode::User)).unwrap(),
        ZodiacConfig {
            zodiac: ZodiacType::Tropical,
            sidereal: None
        }
    );
    for (zodiac, mode, message) in [
        (
            "sidereal",
            None,
            "Unknown zodiac_type: 'sidereal' (expected 'Tropical' or 'Sidereal').",
        ),
        (
            "Sidereal",
            None,
            "sidereal_mode is required when zodiac_type='Sidereal'.",
        ),
        (
            "Sidereal",
            Some("USER"),
            "sidereal_mode='USER' requires custom ayanamsha parameters, which LunationFinderFactory does not accept.",
        ),
        ("Sidereal", Some("bad"), "Unknown sidereal_mode: 'bad'."),
    ] {
        assert_eq!(
            parse_search_zodiac(zodiac, mode)
                .map_err(|error| KerykeionError::ApplicationError(error.to_string()))
                .and_then(|(zodiac, mode)| validate_zodiac(zodiac, mode))
                .unwrap_err(),
            KerykeionError::ApplicationError(message.into())
        );
    }

    let backend = PairModes(RefCell::new(Vec::new()));
    let mut provider = BackendSunMoon::new(&backend, configuration.zodiac, configuration.sidereal);
    assert_eq!(provider.sidereal, Some(SiderealMode::Lahiri));
    assert_eq!(provider.sun_moon_tropical(START).unwrap(), (20.0, 21.0));
    provider.sidereal = Some(SiderealMode::FaganBradley);
    assert_eq!(provider.sun_moon_chart(START).unwrap(), (30.0, 31.0));
    let seen = backend.0.into_inner();
    assert_eq!(
        seen.iter()
            .map(|(speed, request)| (*speed, request.point, request.zodiac, request.sidereal))
            .collect::<Vec<_>>(),
        [
            (false, AstrologicalPoint::Sun, ZodiacType::Tropical, None),
            (false, AstrologicalPoint::Moon, ZodiacType::Tropical, None),
            (
                true,
                AstrologicalPoint::Sun,
                ZodiacType::Sidereal,
                Some(SiderealMode::FaganBradley)
            ),
            (
                true,
                AstrologicalPoint::Moon,
                ZodiacType::Sidereal,
                Some(SiderealMode::FaganBradley)
            ),
        ],
    );
    assert!(
        seen.iter()
            .all(|(_, request)| request.julian_day.to_bits() == START.to_bits())
    );
}

#[derive(Debug, PartialEq)]
enum VocRead {
    Longitude(f64, VocBody),
    Difference(f64, f64),
}

struct VoidProbe(RefCell<Vec<VocRead>>);

impl LongitudeProvider for VoidProbe {
    fn lon_speed(&self, jd: f64, body: VocBody) -> Result<(f64, f64)> {
        self.0.borrow_mut().push(VocRead::Longitude(jd, body));
        Ok((15.0, 10.0))
    }

    fn difference(&self, first: f64, second: f64) -> Result<f64> {
        self.0.borrow_mut().push(VocRead::Difference(first, second));
        Err(KerykeionError::BackendFailure(
            "void angular service refused".into(),
        ))
    }
}

#[test]
fn void_longitude_provider_preserves_signed_geometry_and_first_service_error() {
    let synthetic = super::SyntheticBackend::default();
    let default_geometry = BackendLongitudes::new(&synthetic, ZodiacType::Tropical, None);
    assert_eq!(
        default_geometry.difference(350.0, 10.0).unwrap().to_bits(),
        (-20.0_f64).to_bits()
    );
    assert_eq!(
        default_geometry.difference(10.0, 350.0).unwrap().to_bits(),
        20.0_f64.to_bits()
    );
    let probe = VoidProbe(RefCell::new(Vec::new()));
    let provider: &dyn LongitudeProvider = &probe;
    let moment = "2000-01-01T12:00:00Z".parse::<DateTime<Utc>>().unwrap();
    assert_eq!(
        compute_void_of_course(provider, moment, START, &VoidOfCourseSettings::default())
            .unwrap_err(),
        KerykeionError::BackendFailure("void angular service refused".into()),
    );
    assert_eq!(
        probe.0.into_inner(),
        [
            VocRead::Longitude(START, VocBody::Moon),
            VocRead::Longitude(START + 1.5, VocBody::Moon),
            VocRead::Difference(15.0, 30.0),
        ],
    );
}

#[test]
fn void_window_setup_and_local_clock_keep_original_dispatch_and_zone_order() {
    let calls = Cell::new(0);
    let error = KerykeionError::BackendFailure("void setup refused".into());
    let setup = || {
        calls.set(calls.get() + 1);
        Err(error.clone())
    };
    for (start, end) in [(1.0, 1.0), (2.0, 1.0)] {
        VoidOfCourseMoonFactory::configure_window_range(start, end, &setup).unwrap();
    }
    assert_eq!(calls.get(), 0);
    assert_eq!(
        VoidOfCourseMoonFactory::configure_window_range(1.0, 2.0, &setup).unwrap_err(),
        error
    );
    assert_eq!(calls.get(), 1);

    let fixture = super::HostIsoPaths::new();
    let local = |y, m, d, h, min, zone| {
        VoidOfCourseMoonFactory::local_moment_with_paths(
            VoidOfCourseLocalMoment {
                year: y,
                month: m,
                day: d,
                hour: h,
                minute: min,
                zone,
            },
            &fixture.paths,
        )
    };
    assert_eq!(
        local(2023, 10, 29, 2, 30, "Scope/Zone").unwrap(),
        "2023-10-29T01:30:00Z".parse::<DateTime<Utc>>().unwrap(),
    );
    assert_eq!(
        local(2023, 3, 26, 2, 30, "Scope/Zone").unwrap_err(),
        KerykeionError::InvalidConfiguration(
            "Non-existent local time 2023-03-26 02:30:00 in timezone 'Scope/Zone': it falls inside a DST spring-forward gap, so that wall-clock reading never occurs.".into(),
        ),
    );
    let missing = local(2023, 10, 29, 2, 30, "Scope/Missing").unwrap_err();
    assert!(missing.to_string().contains("Scope/Missing"));
    assert_eq!(
        local(2023, 2, 30, 2, 30, "Scope/Missing").unwrap_err(),
        missing
    );
    let civil = local(2023, 2, 30, 2, 30, "Scope/Zone").unwrap_err();
    assert!(
        civil
            .to_string()
            .starts_with("Invalid or unsupported date/time (2023-02-30 02:30):")
    );
}
