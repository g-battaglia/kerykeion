//! Public clock protocols over a deterministic clock and request-local TZif data.

mod iso_local_contracts;

use chrono::{DateTime, NaiveDateTime, Utc};
use kerykeion_core::KerykeionError;
use kerykeion_core::foundation::host_timezone::{HostTimezoneError, HostTimezonePaths};
use kerykeion_core::foundation::time::clock::{
    CivilFields, CivilFieldsError, ClockObjects, LocalNowObjects, fields_in_zone, fixed_fields,
    host_fields, local_now, native_local_now, native_local_now_details_for_timezone,
    native_local_now_for_timezone, native_local_now_for_timezone_with_clock,
    native_local_now_with_clock,
};
use kerykeion_core::foundation::time::{
    birth_boundary_message, iso_local, julian_day_to_civil, localize_wall_time,
    resolve_civil_midnight, resolve_moment_with_offset, subject_local_now,
    subject_local_now_with_clock, timezone_admission,
};
use std::cell::{Cell, RefCell};
use std::error::Error;

#[test]
fn public_civil_field_projections_retain_fold_offset_and_checked_errors() {
    let fixture = super::HostIsoPaths::new();
    let zone = fixture.paths.resolve("Scope/Zone").unwrap();
    for (hour, fold, offset_seconds) in [(0, 0, 7200), (1, 1, 3600)] {
        let utc = CivilFields {
            year: 2023,
            month: 10,
            day: 29,
            hour,
            minute: 30,
            second: 2,
            microsecond: 123_456,
            fold: 0,
            offset_seconds: 0,
        };
        let expected = CivilFields {
            hour: 2,
            fold,
            offset_seconds,
            ..utc
        };
        for fields in [
            host_fields(&fixture.paths, "Scope/Zone", Some(utc)).unwrap(),
            fields_in_zone(&zone, Some(utc)).unwrap(),
        ] {
            assert_eq!(fields, expected);
        }
        assert_eq!(
            fixed_fields(offset_seconds, Some(utc)).unwrap(),
            CivilFields {
                fold: 0,
                ..expected
            }
        );
    }

    let lower_boundary = CivilFields {
        year: 1,
        month: 1,
        day: 1,
        hour: 0,
        minute: 0,
        second: 0,
        microsecond: 0,
        fold: 0,
        offset_seconds: 0,
    };
    let error = fixed_fields(-1, Some(lower_boundary)).unwrap_err();
    assert!(matches!(error, CivilFieldsError::OutOfRange));
    assert_eq!(error.to_string(), "date value out of range");
    assert!(error.source().is_none());

    let missing = host_fields(&fixture.paths, "Scope/Missing", None).unwrap_err();
    let CivilFieldsError::Timezone(HostTimezoneError::NotFound(key)) = &missing else {
        panic!("expected the original host lookup error, got {missing:?}");
    };
    assert_eq!(key, "Scope/Missing");
    assert!(missing.source().unwrap().is::<HostTimezoneError>());
}

#[test]
fn native_local_clock_wrappers_project_the_selected_instant_and_warning_once() {
    let backend = super::SyntheticBackend::default();
    let mut subject = super::subject::create_subject(&backend, &super::input()).unwrap();
    let fixture = super::HostIsoPaths::new();
    subject.tz_str = "Scope/Zone".into();
    let instant = "2023-10-29T01:30:00Z".parse::<DateTime<Utc>>().unwrap();
    let expected = "2023-10-29T02:30:00".parse::<NaiveDateTime>().unwrap();
    let calls = Cell::new(0);
    let clock = || {
        calls.set(calls.get() + 1);
        instant
    };
    assert_eq!(
        native_local_now_with_clock(&subject, &fixture.paths, clock).unwrap(),
        expected
    );
    assert_eq!(calls.get(), 1);
    assert_eq!(
        native_local_now_for_timezone_with_clock("Scope/Zone", &fixture.paths, clock).unwrap(),
        expected
    );
    assert_eq!(calls.get(), 2);

    let paths = HostTimezonePaths::from_python_tzpath(Some(std::ffi::OsStr::new("")));
    subject.tz_str = "Scope/Missing".into();
    let before = Utc::now().naive_utc();
    let actual_subject = native_local_now(&subject, &paths).unwrap();
    let (actual_key, warnings) = native_local_now_for_timezone(&subject.tz_str, &paths).unwrap();
    let (actual_details, fold, detailed_warnings) =
        native_local_now_details_for_timezone(&subject.tz_str, &paths).unwrap();
    let after = Utc::now().naive_utc();
    for actual in [actual_subject, actual_key, actual_details] {
        assert!((before..=after).contains(&actual));
    }
    assert_eq!(fold, 0);
    assert_eq!(
        warnings,
        ["Unknown timezone 'Scope/Missing' on subject; using UTC for the current moment."]
    );
    assert_eq!(detailed_warnings, warnings);

    subject.tz_str.clear();
    let before = Utc::now().naive_utc();
    let actual = subject_local_now(&subject).unwrap();
    assert!((before..=Utc::now().naive_utc()).contains(&actual));
    assert_eq!(
        subject_local_now_with_clock(&subject, clock).unwrap(),
        instant.naive_utc()
    );
    assert_eq!(calls.get(), 3);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Failure {
    MissingZone,
    Warning,
    WarningWithMissingZone,
}

struct Trace {
    events: RefCell<Vec<&'static str>>,
    fail_warning: bool,
}

impl Trace {
    fn record(&self, event: &'static str) {
        self.events.borrow_mut().push(event);
    }
}

struct Handler<'a>(&'a RefCell<Vec<&'static str>>);

impl Drop for Handler<'_> {
    fn drop(&mut self) {
        self.0.borrow_mut().push("leave handler");
    }
}

impl ClockObjects for &Trace {
    type Value = &'static str;
    type Error = Failure;

    fn clock(&self) -> Result<Self::Value, Self::Error> {
        self.record("clock");
        Ok("captured clock")
    }

    fn utc(&self) -> Result<Self::Value, Self::Error> {
        self.record("utc");
        Ok("utc")
    }

    fn now(
        &self,
        clock: Self::Value,
        zone: Option<Self::Value>,
    ) -> Result<Self::Value, Self::Error> {
        assert_eq!((clock, zone), ("captured clock", Some("utc")));
        self.record("now");
        Ok("aware moment")
    }

    fn truth(&self, value: &Self::Value) -> Result<bool, Self::Error> {
        assert_eq!(*value, "Scope/Missing");
        self.record("truth");
        Ok(true)
    }

    fn is_none(&self, value: &Self::Value) -> bool {
        value.is_empty()
    }

    fn none(&self) -> Self::Value {
        ""
    }
}

impl<'a> LocalNowObjects for &'a Trace {
    type Handler = Handler<'a>;

    fn key(&self, subject: &Self::Value) -> Result<Self::Value, Self::Error> {
        assert_eq!(*subject, "subject");
        self.record("key");
        Ok("Scope/Missing")
    }

    fn zone(&self, key: &Self::Value) -> Result<Self::Value, Self::Error> {
        assert_eq!(*key, "Scope/Missing");
        self.record("zone");
        Err(Failure::MissingZone)
    }

    fn naive(&self, moment: Self::Value) -> Result<Self::Value, Self::Error> {
        assert_eq!(moment, "aware moment");
        self.record("naive");
        Ok("naive moment")
    }

    fn handling(&self, error: &Self::Error) -> Self::Handler {
        assert_eq!(*error, Failure::MissingZone);
        self.record("enter handler");
        Handler(&self.events)
    }

    fn recoverable(&self, error: &Self::Error) -> Result<bool, Self::Error> {
        assert_eq!(*error, Failure::MissingZone);
        self.record("recoverable");
        Ok(true)
    }

    fn warning(&self) -> Result<Self::Value, Self::Error> {
        self.record("warning");
        Ok("captured warning")
    }

    fn message(
        &self,
        key: &Self::Value,
        prefix: &str,
        suffix: &str,
    ) -> Result<Self::Value, Self::Error> {
        assert_eq!(
            (*key, prefix, suffix),
            (
                "Scope/Missing",
                "Unknown timezone ",
                " on subject; using UTC for the current moment.",
            )
        );
        self.record("message");
        Ok("formatted warning")
    }

    fn warn(&self, warning: Self::Value, message: Self::Value) -> Result<(), Self::Error> {
        assert_eq!(
            (warning, message),
            ("captured warning", "formatted warning")
        );
        self.record("warn");
        if self.fail_warning {
            return Err(Failure::Warning);
        }
        Ok(())
    }

    fn caught(&self, error: Self::Error, context: &Self::Error) -> Self::Error {
        assert_eq!((error, *context), (Failure::Warning, Failure::MissingZone));
        self.record("caught");
        Failure::WarningWithMissingZone
    }
}

#[test]
fn local_now_releases_warning_handler_before_utc_and_retains_callback_context() {
    let trace = Trace {
        events: RefCell::new(Vec::new()),
        fail_warning: false,
    };
    assert_eq!(local_now(&&trace, &"subject"), Ok("naive moment"));
    let common = [
        "key",
        "truth",
        "clock",
        "zone",
        "enter handler",
        "recoverable",
        "warning",
        "message",
        "warn",
    ];
    let events = trace.events.into_inner();
    let (attempt, fallback) = events.split_at(common.len());
    assert_eq!(attempt, common);
    assert_eq!(fallback, ["leave handler", "clock", "utc", "now", "naive"]);

    let trace = Trace {
        events: RefCell::new(Vec::new()),
        fail_warning: true,
    };
    assert_eq!(
        local_now(&&trace, &"subject"),
        Err(Failure::WarningWithMissingZone)
    );
    let events = trace.events.into_inner();
    let (attempt, error) = events.split_at(common.len());
    assert_eq!(attempt, common);
    assert_eq!(error, ["caught", "leave handler"]);
}

#[derive(Debug, PartialEq, Eq)]
enum ResolutionFailure {
    Missing,
    Unhandled,
    Match,
    MatchWithMissingContext,
    Invalid(String, Box<ResolutionFailure>),
}

struct ResolutionTrace {
    events: RefCell<Vec<&'static str>>,
    key: &'static str,
}

impl<'a> timezone_admission::Protocol for &'a ResolutionTrace {
    type Input = str;
    type Zone = &'static str;
    type Error = ResolutionFailure;
    type Handler = Handler<'a>;
    type Class = &'static str;
    type Message = String;

    fn construct(&self, key: &str) -> Result<Self::Zone, Self::Error> {
        assert_eq!(key, self.key);
        self.events.borrow_mut().push("construct");
        match key {
            "UTC" => Ok("constructed UTC"),
            "unsupported" => Err(ResolutionFailure::Unhandled),
            _ => Err(ResolutionFailure::Missing),
        }
    }

    fn handling(&self, error: &Self::Error) -> Self::Handler {
        assert!(matches!(
            error,
            ResolutionFailure::Missing | ResolutionFailure::Unhandled
        ));
        self.events.borrow_mut().push("enter handler");
        Handler(&self.events)
    }

    fn matches(&self, error: &Self::Error, classes: &[&str]) -> Result<bool, Self::Error> {
        assert_eq!(
            classes,
            [
                "ZoneInfoNotFoundError",
                "ValueError",
                "TypeError",
                "OSError"
            ]
        );
        self.events.borrow_mut().push("matches");
        if self.key == "failing handler" {
            return Err(ResolutionFailure::Match);
        }
        Ok(*error == ResolutionFailure::Missing)
    }

    fn class(&self, name: &str) -> Result<Self::Class, Self::Error> {
        assert_eq!(name, "KerykeionException");
        self.events.borrow_mut().push("class");
        Ok("captured class")
    }

    fn message(&self, key: &str, prefix: &str, suffix: &str) -> Result<Self::Message, Self::Error> {
        assert_eq!(key, self.key);
        self.events.borrow_mut().push("message");
        Ok(format!("{prefix}'{key}'{suffix}"))
    }

    fn invalid(
        &self,
        class: Self::Class,
        message: Self::Message,
        cause: Self::Error,
    ) -> Self::Error {
        assert_eq!(class, "captured class");
        self.events.borrow_mut().push("invalid");
        ResolutionFailure::Invalid(message, Box::new(cause))
    }

    fn caught(&self, error: Self::Error, context: &Self::Error) -> Self::Error {
        assert_eq!(
            (error, context),
            (ResolutionFailure::Match, &ResolutionFailure::Missing)
        );
        self.events.borrow_mut().push("caught");
        ResolutionFailure::MatchWithMissingContext
    }
}

#[test]
fn timezone_protocol_wraps_only_matched_errors_and_keeps_handler_context() {
    let common = ["construct", "enter handler", "matches"];
    for (key, outcome, finishing_events) in [
        ("UTC", Ok("constructed UTC"), &[][..]),
        (
            "unknown zone",
            Err(ResolutionFailure::Invalid(
                timezone_admission::diagnostic("'unknown zone'"),
                Box::new(ResolutionFailure::Missing),
            )),
            &["class", "message", "invalid", "leave handler"][..],
        ),
        (
            "unsupported",
            Err(ResolutionFailure::Unhandled),
            &["leave handler"][..],
        ),
        (
            "failing handler",
            Err(ResolutionFailure::MatchWithMissingContext),
            &["caught", "leave handler"][..],
        ),
    ] {
        let trace = ResolutionTrace {
            events: RefCell::new(Vec::new()),
            key,
        };
        assert_eq!(timezone_admission::resolve(&&trace, key), outcome);
        let events = trace.events.into_inner();
        if key == "UTC" {
            assert_eq!(events, ["construct"]);
        } else {
            let (attempt, finish) = events.split_at(common.len());
            assert_eq!(attempt, common);
            assert_eq!(finish, finishing_events);
        }
    }
}

#[test]
fn iso_converter_prefers_live_public_alias_and_preserves_selected_lookup_failure() {
    let lookups = Cell::new(0);
    let private = || {
        lookups.set(lookups.get() + 1);
        Ok::<_, &str>("legacy")
    };
    assert_eq!(
        iso_local::source_alias("public", false, private),
        Ok(("public", true))
    );
    assert_eq!(lookups.get(), 0);
    assert_eq!(
        iso_local::source_alias("imported", true, private),
        Ok(("legacy", false))
    );
    assert_eq!(lookups.get(), 1);
    assert_eq!(
        iso_local::source_alias("imported", true, || Err("lookup failure")),
        Err("lookup failure")
    );
}

#[test]
fn civil_calendar_anchors_use_the_selected_midnight_and_epoch_rules() {
    let havana = chrono_tz::America::Havana;
    let gap = "2024-03-10T00:00:00".parse::<NaiveDateTime>().unwrap();
    let fold = "2024-11-03T00:00:00".parse::<NaiveDateTime>().unwrap();
    assert!(matches!(
        localize_wall_time(gap, havana, 0.0, None),
        Err(KerykeionError::NonexistentWallTime(_))
    ));
    assert!(matches!(
        localize_wall_time(fold, havana, 0.0, None),
        Err(KerykeionError::AmbiguousWallTime(_))
    ));
    for wall in [gap, fold] {
        for (selector, offset) in [(true, -14_400), (false, -18_000)] {
            let localized = localize_wall_time(wall, havana, 0.0, Some(selector)).unwrap();
            assert_eq!(localized.naive_local(), wall);
            assert_eq!(localized.offset().local_minus_utc(), offset);
        }
    }
    assert_eq!(
        resolve_civil_midnight(gap, havana).unwrap().naive_utc(),
        "2024-03-10T05:00:00".parse::<NaiveDateTime>().unwrap()
    );
    assert_eq!(
        resolve_civil_midnight(fold, havana).unwrap().naive_utc(),
        "2024-11-03T04:00:00".parse::<NaiveDateTime>().unwrap()
    );
    assert_eq!(julian_day_to_civil(0.0), (-4712, 1, 1, 12.0));
    assert_eq!(julian_day_to_civil(1_721_425.5), (1, 1, 1, 0.0));
    assert_eq!(julian_day_to_civil(2_451_545.0), (2000, 1, 1, 12.0));
    assert_eq!(
        birth_boundary_message(),
        "The birth instant converts to a UTC time outside the representable datetime range (before 1 CE or after 9999 CE). Births within a few hours of those calendar boundaries are unsupported (and outside the ephemeris range regardless)."
    );
    assert_eq!(
        resolve_moment_with_offset((1, 1, 1, 0, 0, 0), 3600).unwrap_err(),
        KerykeionError::UnrepresentableInstant(birth_boundary_message().into())
    );
}
