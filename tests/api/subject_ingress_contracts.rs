//! Checked subject ingress and captured service contracts over synthetic inputs.

use super::{HostIsoPaths, NoLookup, SyntheticBackend, input};
use chrono::{DateTime, Utc};
use kerykeion_core::KerykeionError;
use kerykeion_core::foundation::enums::ZodiacType;
use kerykeion_core::foundation::error::Result;
use kerykeion_core::foundation::points::AstrologicalPoint;
use kerykeion_core::foundation::systems::{HouseSystem, Perspective, SiderealMode};
use kerykeion_core::foundation::time::iso_local::HostPreparationError;
use kerykeion_core::subjects::location::{
    CitySearchQuery, DEFAULT_GEONAMES_USERNAME, GEONAMES_CACHE_ENV_VAR,
    GEONAMES_DEFAULT_USERNAME_WARNING, GEONAMES_USERNAME_ENV_VAR, GeonamesTransport, TimezoneQuery,
    TransportError,
};
use kerykeion_core::subjects::subject::{
    self, BirthData, BirthPointSelection, ChartConfigurationInput, CompleteIsoBirth, CurrentData,
    HostSubjectError, IsoUtcData,
};
use std::cell::{Cell, RefCell};

fn selected_zone() -> BirthData {
    BirthData {
        tz_str: Some("Scope/Zone".to_owned()),
        ..input()
    }
}

fn fixed_instant() -> DateTime<Utc> {
    "2023-10-29T01:30:17.123456Z".parse().unwrap()
}

fn unexpected_warning(_: &str) -> Result<()> {
    panic!("the request requires no warning")
}

#[test]
fn subject_geometry_notice_keeps_defaults_and_precedes_rejection() {
    let mut geometry = ChartConfigurationInput {
        zodiac_type: "sidereal",
        sidereal_mode: Some(""),
        houses_system_identifier: "W",
        perspective_type: "bad perspective",
        custom_ayanamsa_t0: None,
        custom_ayanamsa_ayan_t0: None,
        calculate_nakshatra: false,
        nakshatra_ayanamsa: None,
    };
    let expected_error = subject::birth_name_error("PerspectiveType", "bad perspective");
    let KerykeionError::InvalidConfiguration(message) = &expected_error else {
        panic!("a public geometry refusal must retain its configuration category");
    };
    assert!(message.starts_with(
        "'bad perspective' is not a valid chart perspective! Available perspectives are: ("
    ));
    assert!(message.contains("'Apparent Geocentric'"));
    assert!(message.contains("'Heliocentric'"));

    let mut notices = Vec::new();
    let error = geometry
        .validate_with_notice(&mut |notice| {
            notices.push(notice.to_owned());
            Ok(())
        })
        .unwrap_err();
    assert_eq!(
        notices,
        ["No sidereal mode set, using default FAGAN_BRADLEY"]
    );
    assert_eq!(geometry.zodiac_type, "Sidereal");
    assert_eq!(geometry.sidereal_mode, Some("FAGAN_BRADLEY"));
    assert_eq!(error, expected_error);

    geometry.perspective_type = "Heliocentric";
    let configuration = geometry
        .validate_with_notice(&mut unexpected_warning)
        .unwrap();
    assert_eq!(configuration.zodiac_type, ZodiacType::Sidereal);
    assert_eq!(
        configuration.sidereal_mode,
        Some(SiderealMode::FaganBradley)
    );
    assert_eq!(configuration.houses_system, HouseSystem::WholeSign);
    assert_eq!(configuration.perspective, Perspective::Heliocentric);

    geometry.sidereal_mode = None;
    let refused = KerykeionError::InternalError("notice sink refused".into());
    assert_eq!(
        geometry.validate_with_notice(&mut |_| Err(refused.clone())),
        Err(refused)
    );
    assert_eq!(geometry.sidereal_mode, Some("FAGAN_BRADLEY"));
}

#[test]
fn subject_selected_points_are_consumed_without_repeating_selection() {
    fn names(values: &[&str]) -> Vec<String> {
        values.iter().copied().map(str::to_owned).collect()
    }

    assert_eq!(
        subject::birth_active_points(names(&["Moon", "Sun", "Moon"])).unwrap(),
        [
            AstrologicalPoint::Moon,
            AstrologicalPoint::Sun,
            AstrologicalPoint::Moon
        ]
    );
    assert_eq!(
        subject::birth_active_points(names(&["second", "first"])).unwrap_err(),
        KerykeionError::InvalidConfiguration(
            "Unknown active_points ['second', 'first']: not valid astrological points (and not fixed star names, which are redirected to active_fixed_stars). Check the AstrologicalPoint literal in kerykeion.schemas.literals for valid names.".into()
        )
    );

    let stars = BirthPointSelection::from_names(
        Some(names(&["Moon"])),
        "Apparent Geocentric",
        Some(names(&["Regulus"])),
        |_| panic!("explicit stars require no catalog redirection"),
        &mut unexpected_warning,
    )
    .unwrap();
    assert!(stars.has_fixed_stars());
    assert_eq!(stars.perspective(), Some(Perspective::ApparentGeocentric));
    let unrecognized = BirthPointSelection::from_names(
        Some(names(&["Mars"])),
        "invalid perspective",
        None,
        |_| false,
        &mut unexpected_warning,
    )
    .unwrap();
    assert!(!unrecognized.has_fixed_stars());
    assert_eq!(unrecognized.perspective(), None);

    let fixture = HostIsoPaths::new();
    let transport = NoLookup(Cell::new(0));
    let birth = BirthData {
        seconds: 37,
        active_points: Some(vec![]),
        calculate_lunar_phase: false,
        ..selected_zone()
    };
    let selection = BirthPointSelection::from_names(
        Some(names(&["Moon"])),
        "Apparent Geocentric",
        None,
        |_| false,
        &mut unexpected_warning,
    )
    .unwrap();
    let selected = subject::prepare_subject_birth_with_selection_and_warning(
        &birth,
        &transport,
        &fixture.paths,
        selection,
        false,
        &unexpected_warning,
    )
    .unwrap();
    assert_eq!(selected.civil_second(), 37);
    let calculated = selected
        .calculate(&SyntheticBackend::default())
        .result
        .unwrap();
    assert!(calculated.moon.is_some());
    assert!(calculated.sun.is_none());

    assert_eq!(
        subject::prepare_subject_birth_with_selection_and_warning(
            &birth,
            &transport,
            &fixture.paths,
            unrecognized,
            false,
            &unexpected_warning,
        )
        .unwrap_err()
        .to_string(),
        "birth point selection requires the same perspective as the birth data"
    );
    assert_eq!(transport.0.get(), 0);
}

#[test]
fn complete_source_subject_retains_owned_civil_failure_before_zone_lookup() {
    let fixture = HostIsoPaths::new();
    let transport = NoLookup(Cell::new(0));
    let backend = SyntheticBackend::default();
    let birth = BirthData {
        month: Some(13),
        tz_str: Some("Missing/Zone".into()),
        ..input()
    };
    let error = subject::create_subject_from_complete_civil_source_with_transport(
        &backend,
        &birth,
        &transport,
        &fixture.paths,
    )
    .unwrap_err();
    let HostSubjectError::Timezone(HostPreparationError::Application { error, cause }) = error
    else {
        panic!("expected the typed Source application and original civil cause");
    };
    assert_eq!(
        error.to_string(),
        "Invalid birth date/time component: month must be in 1..12, not 13. Check year/month/day/hour/minute/seconds are within valid ranges."
    );
    assert!(matches!(
        *cause,
        HostPreparationError::Conversion(KerykeionError::InvalidDateTime(ref cause))
            if cause == "month must be in 1..12, not 13"
    ));

    let birth = BirthData {
        seconds: 37,
        ..selected_zone()
    };
    let captured: subject::PreparedSubject =
        subject::prepare_subject_birth(&birth, &transport, &fixture.paths, &mut unexpected_warning)
            .unwrap();
    assert_eq!(captured.civil_second(), 37);
    assert_eq!(backend.calls.get(), 0);
    let direct = captured.calculate(&backend).result.unwrap();
    let with_environment =
        subject::create_subject_from_complete_civil_source_with_transport_and_environment(
            &backend,
            &birth,
            &transport,
            &fixture.paths,
            &|key| panic!("complete birth input must not read {key}"),
        )
        .unwrap();
    assert_eq!(direct, with_environment);
    assert_eq!(
        direct.iso_formatted_local_datetime,
        "1990-06-15T12:30:37+02:00"
    );
    assert_eq!(transport.0.get(), 0);
}

struct LocationTrace<'a> {
    calls: &'a RefCell<Vec<&'static str>>,
    username: &'a str,
}

impl GeonamesTransport for LocationTrace<'_> {
    fn search_city(
        &self,
        query: &CitySearchQuery,
    ) -> std::result::Result<serde_json::Value, TransportError> {
        assert_eq!(
            (
                query.city.as_str(),
                query.nation.as_str(),
                query.username.as_str()
            ),
            ("Trace City", "IT", self.username)
        );
        self.calls.borrow_mut().push("city");
        Ok(
            serde_json::json!({"geonames": [{"name": "Selected city", "countryCode": "US", "lat": "41.9", "lng": "12.5"}]}),
        )
    }

    fn timezone_for(
        &self,
        query: &TimezoneQuery,
    ) -> std::result::Result<serde_json::Value, TransportError> {
        assert_eq!(
            (
                query.lat.as_str(),
                query.lng.as_str(),
                query.username.as_str()
            ),
            ("41.9", "12.5", self.username)
        );
        self.calls.borrow_mut().push("timezone");
        Ok(serde_json::json!({"timezoneId": "Scope/Zone"}))
    }
}

#[test]
fn birth_host_location_retains_explicit_values_and_zero_cache_ttl() {
    let fixture = HostIsoPaths::new();
    let calls = RefCell::new(Vec::new());
    let transport = LocationTrace {
        calls: &calls,
        username: "selected-username",
    };
    let birth = BirthData {
        city: Some("Trace City".into()),
        nation: Some("IT".into()),
        lng: None,
        lat: None,
        tz_str: None,
        online: true,
        geonames_username: Some(transport.username.into()),
        cache_expire_after_days: Some(0),
        ..input()
    };
    let cache = fixture.root.join("birth-cache");
    let getenv = |key: &str| match key {
        GEONAMES_CACHE_ENV_VAR => {
            calls.borrow_mut().push("cache");
            Some(cache.to_str().unwrap().to_owned())
        }
        _ => panic!("explicit credential and cache must not read {key}"),
    };
    for _ in 0..2 {
        let prepared = subject::prepare_subject_birth_with_environment(
            &birth,
            &transport,
            &fixture.paths,
            Some(&getenv),
            &mut unexpected_warning,
        )
        .unwrap();
        let model = prepared
            .calculate(&SyntheticBackend::default())
            .result
            .unwrap();
        assert_eq!(model.nation, "IT");
        assert_eq!(model.tz_str, "Scope/Zone");
        assert_eq!(
            (model.lat.to_bits(), model.lng.to_bits()),
            (41.9_f64.to_bits(), 12.5_f64.to_bits())
        );
    }
    assert_eq!(
        *calls.borrow(),
        ["cache", "city", "timezone", "cache", "city", "timezone"]
    );
    assert!(std::fs::read_dir(&fixture.root).unwrap().all(|entry| {
        let name = entry.unwrap().file_name();
        name == "first" || name == "second"
    }));
}

#[test]
fn iso_host_preparation_preserves_fold_seconds_and_the_full_guard_instant() {
    let fixture = HostIsoPaths::new();
    let transport = NoLookup(Cell::new(0));
    let request = IsoUtcData {
        birth: BirthData {
            year: Some(1800),
            seconds: 60,
            is_dst: Some(true),
            ..selected_zone()
        },
        iso_utc_time: "2023-10-29T01:30:17.123456Z".into(),
    };
    let no_env =
        |key: &str| -> Option<String> { panic!("complete ISO location must not read {key}") };
    let ordinary: CompleteIsoBirth =
        subject::prepare_complete_iso_host_with_transport(&request, &transport, &fixture.paths)
            .unwrap();
    let with_warning = subject::prepare_complete_iso_host_with_transport_and_warning(
        &request,
        &transport,
        &fixture.paths,
        &unexpected_warning,
    )
    .unwrap();
    let with_environment = subject::prepare_complete_iso_host_with_transport_and_environment(
        &request,
        &transport,
        &fixture.paths,
        &no_env,
    )
    .unwrap();
    for prepared in [ordinary, with_warning, with_environment] {
        assert_eq!(prepared.timezone, "Scope/Zone");
        assert_eq!(prepared.expected_utc, fixed_instant());
        assert_eq!(prepared.offset_seconds, 3600);
        assert_eq!(prepared.birth.year, Some(2023));
        assert_eq!(prepared.birth.month, Some(10));
        assert_eq!(prepared.birth.day, Some(29));
        assert_eq!(prepared.birth.hour, Some(2));
        assert_eq!(prepared.birth.minute, Some(30));
        assert_eq!(prepared.birth.seconds, 17);
        assert_eq!(prepared.birth.lmt_offset_seconds, Some(3600));
    }
    let model = subject::create_subject_from_iso_utc_host_with_transport_and_environment(
        &SyntheticBackend::default(),
        &request,
        &transport,
        &fixture.paths,
        &no_env,
    )
    .unwrap();
    assert_eq!(
        model.iso_formatted_local_datetime,
        "2023-10-29T02:30:17+01:00"
    );
    assert_eq!(
        model.iso_formatted_utc_datetime,
        "2023-10-29T01:30:17+00:00"
    );
    assert_eq!(request.birth.year, Some(1800));
    assert_eq!(transport.0.get(), 0);
}

#[test]
fn current_host_clock_runs_once_unless_injected_in_the_request() {
    let fixture = HostIsoPaths::new();
    let transport = NoLookup(Cell::new(0));
    let backend = SyntheticBackend::default();
    let requests = Cell::new(0);
    let clock = || {
        requests.set(requests.get() + 1);
        fixed_instant()
    };
    let mut data = CurrentData {
        birth: BirthData {
            year: Some(1500),
            seconds: 60,
            ..selected_zone()
        },
        now_utc: None,
    };
    let prepared = subject::prepare_complete_current_host_with_transport_and_clock(
        &data,
        &transport,
        &fixture.paths,
        clock,
    )
    .unwrap();
    assert_eq!(requests.get(), 1);
    assert_eq!(backend.calls.get(), 0);
    assert_eq!(prepared.year, Some(2023));
    assert_eq!(prepared.seconds, 17);
    assert_eq!(prepared.lmt_offset_seconds, Some(3600));

    let model = subject::create_subject_from_current_time_host_with_transport_and_clock(
        &backend,
        &data,
        &transport,
        &fixture.paths,
        clock,
    )
    .unwrap();
    assert_eq!(requests.get(), 2);
    assert_eq!(
        model.iso_formatted_local_datetime,
        "2023-10-29T02:30:17+01:00"
    );
    data.now_utc = Some(fixed_instant());
    let injected = subject::create_subject_from_current_time_host_with_transport_and_clock(
        &backend,
        &data,
        &transport,
        &fixture.paths,
        || panic!("request already supplies the instant"),
    )
    .unwrap();
    assert_eq!(model, injected);
    assert_eq!(transport.0.get(), 0);
}

#[test]
fn current_host_services_capture_location_before_each_clock_and_calculate_once() {
    let fixture = HostIsoPaths::new();
    let calls = RefCell::new(Vec::new());
    let transport = LocationTrace {
        calls: &calls,
        username: "injected-username",
    };
    let data = CurrentData {
        birth: BirthData {
            lng: Some(12.5),
            lat: Some(41.9),
            online: true,
            tz_str: None,
            geonames_username: None,
            ..input()
        },
        now_utc: None,
    };
    let clock = || {
        calls.borrow_mut().push("clock");
        fixed_instant()
    };
    let events = &calls;
    let username = transport.username;
    let isolated_cache = |basename: &str| {
        let cache = fixture.root.join(basename);
        move |key: &str| match key {
            GEONAMES_USERNAME_ENV_VAR => {
                events.borrow_mut().push("username");
                Some(username.to_owned())
            }
            GEONAMES_CACHE_ENV_VAR => {
                events.borrow_mut().push("cache");
                Some(cache.to_str().unwrap().to_owned())
            }
            _ => panic!("unexpected environment lookup for {key}"),
        }
    };
    let backend = SyntheticBackend::default();
    let birth = subject::prepare_complete_current_host_with_transport_and_services(
        &data,
        &transport,
        &fixture.paths,
        clock,
        &isolated_cache("prepare"),
    )
    .unwrap();
    assert_eq!(*calls.borrow(), ["username", "cache", "timezone", "clock"]);
    assert_eq!(
        birth.geonames_username.as_deref(),
        Some("injected-username")
    );
    assert_eq!(birth.tz_str.as_deref(), Some("Scope/Zone"));
    assert_eq!(birth.lmt_offset_seconds, Some(3600));
    assert_eq!(birth.seconds, 17);
    assert_eq!(backend.calls.get(), 0);

    calls.borrow_mut().clear();
    let model = subject::create_subject_from_current_time_host_with_transport_and_services(
        &backend,
        &data,
        &transport,
        &fixture.paths,
        clock,
        &isolated_cache("calculate"),
    )
    .unwrap();
    assert_eq!(*calls.borrow(), ["username", "cache", "timezone", "clock"]);
    let reference_backend = SyntheticBackend::default();
    let expected = subject::PreparedSubject::from_civil_offset(&birth, 3600)
        .unwrap()
        .calculate(&reference_backend)
        .result
        .unwrap();
    assert_eq!(model, expected);
    assert!(reference_backend.calls.get() > 0);
    assert_eq!(backend.calls.get(), reference_backend.calls.get());
}

#[test]
fn current_host_warning_failure_precedes_lookup_and_zone_resolution() {
    let fixture = HostIsoPaths::new();
    let transport = NoLookup(Cell::new(0));
    let data = CurrentData {
        birth: BirthData {
            online: true,
            tz_str: None,
            geonames_username: Some(DEFAULT_GEONAMES_USERNAME.into()),
            suppress_geonames_warning: false,
            ..input()
        },
        now_utc: Some(fixed_instant()),
    };
    let warnings = Cell::new(0);
    let refused = KerykeionError::InternalError("warning sink refused".into());
    let error = subject::prepare_complete_current_host_with_transport_and_warning(
        &data,
        &transport,
        &fixture.paths,
        &|message| {
            assert_eq!(message, GEONAMES_DEFAULT_USERNAME_WARNING);
            warnings.set(warnings.get() + 1);
            Err(refused.clone())
        },
    )
    .unwrap_err();
    assert!(matches!(error, HostSubjectError::Subject(error) if error == refused));
    assert_eq!(warnings.get(), 1);
    assert_eq!(transport.0.get(), 0);
}

#[test]
fn civil_suffix_projects_whole_fields_and_leaves_other_birth_inputs_unchanged() {
    use subject::preparation::civil_components::{apply_civil, civil_suffix};
    let local: DateTime<chrono::FixedOffset> = "2023-10-29T02:30:17.123456+01:00".parse().unwrap();
    let fields = civil_suffix(&local);
    assert_eq!(fields, [2023, 10, 29, 2, 30, 17]);
    let original = selected_zone();
    let mut birth = original.clone();
    apply_civil(&mut birth, fields);
    assert_eq!(
        birth,
        BirthData {
            year: Some(2023),
            month: Some(10),
            day: Some(29),
            hour: Some(2),
            minute: Some(30),
            seconds: 17,
            ..original
        }
    );
}

#[test]
fn prepared_bce_calendar_replaces_only_the_moment_and_retains_callback_errors() {
    use kerykeion_core::foundation::time::{ResolvedMoment, birth_conversion::BceCalendar};

    struct CapturedCalendar {
        forward: Cell<usize>,
        reverse: Cell<usize>,
        failure: Option<KerykeionError>,
    }

    impl BceCalendar for CapturedCalendar {
        fn julian_day(&self, year: i32, month: u8, day: u8, hour: f64) -> Result<f64> {
            self.forward.set(self.forward.get() + 1);
            assert_eq!((year, month, day), (-1, 6, 15));
            assert_eq!(
                hour.to_bits(),
                (12.0_f64 + 30.0 / 60.0 + 42.0 / 3600.0).to_bits()
            );
            match &self.failure {
                Some(error) => Err(error.clone()),
                None => Ok(1234.5),
            }
        }

        fn reverse_julian(&self, day: f64) -> Result<(i32, u8, u8, f64)> {
            self.reverse.set(self.reverse.get() + 1);
            assert_eq!(day.to_bits(), 1234.5_f64.to_bits());
            Ok((-1, 6, 15, 12.5))
        }
    }

    let date = BirthData {
        year: Some(-1),
        lng: Some(0.0),
        seconds: 7,
        ..input()
    };
    let prepared = subject::PreparedSubject::from_resolved_moment(
        &date,
        ResolvedMoment {
            julian_day: 123.25,
            local_iso: "opaque BCE helper local result".into(),
            utc_iso: "opaque BCE helper UTC result".into(),
        },
    )
    .unwrap();
    let mut calendar = CapturedCalendar {
        forward: Cell::new(0),
        reverse: Cell::new(0),
        failure: None,
    };
    let ce = subject::PreparedSubject::from_civil_offset(&input(), 0).unwrap();
    let untouched = ce.with_bce_calendar(255, &calendar).unwrap();
    assert_eq!(untouched.julian_day().to_bits(), ce.julian_day().to_bits());
    assert_eq!(untouched.civil_second(), ce.civil_second());
    assert_eq!((calendar.forward.get(), calendar.reverse.get()), (0, 0));

    let amended = prepared.with_bce_calendar(42, &calendar).unwrap();
    assert_eq!((calendar.forward.get(), calendar.reverse.get()), (1, 1));
    assert_eq!(amended.julian_day().to_bits(), 1234.5_f64.to_bits());
    assert_eq!(amended.civil_second(), 42);
    assert_eq!(prepared.julian_day().to_bits(), 123.25_f64.to_bits());
    assert_eq!(prepared.civil_second(), 7);

    let error = KerykeionError::InternalError("captured calendar refused".into());
    calendar.failure = Some(error.clone());
    assert_eq!(
        prepared.with_bce_calendar(42, &calendar).unwrap_err(),
        error
    );
    assert_eq!((calendar.forward.get(), calendar.reverse.get()), (2, 1));
    assert_eq!(prepared.julian_day().to_bits(), 123.25_f64.to_bits());
}
