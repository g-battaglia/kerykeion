//! Public calendar transport against the same configured native Runtime Session.

use kerykeion_backend_libephemeris::{LibEphemerisBackend, RawUtcError};
use kerykeion_core::backend::session::RawCivilLabel;
use libephemeris_core::config::{ConfigurationSources, Runtime};
use libephemeris_core::errors::Error;
use libephemeris_core::native::Session;
use libephemeris_core::time::{Calendar, UtcFields};

type Civil = (i32, i32, i32, i32, i32, f64);

fn owners() -> (LibEphemerisBackend, Session) {
    let home = std::env::temp_dir().join("kerykeion-calendar-no-home");
    let mut environment = std::env::vars()
        .filter(|(name, _)| name.starts_with("LIBEPHEMERIS_"))
        .collect::<std::collections::BTreeMap<_, _>>();
    environment.insert("LIBEPHEMERIS_NETWORK_POLICY".into(), "sealed".into());
    let sources = ConfigurationSources::load(
        environment,
        std::env::current_dir().ok().as_deref(),
        Some(home.clone()),
    );
    let runtime = Runtime::with_sources(sources);
    runtime.set_calc_mode(Some("leb")).unwrap();
    let backend = LibEphemerisBackend::with_default_leb_file_in(None, Some("leb"), home).unwrap();
    // The public SDK wrapper acquires Runtime::session even for numeric
    // calendars. Admit the same actual resources and configured models here.
    let native = runtime.session().unwrap();
    (backend, native)
}

fn same_fields(actual: Civil, expected: UtcFields) {
    assert!(
        (actual.0, actual.1, actual.2, actual.3, actual.4)
            == (
                expected.year,
                expected.month,
                expected.day,
                expected.hour,
                expected.minute,
            )
            && actual.5.to_bits() == expected.second.to_bits(),
        "native UTC fields must be transported without reconstruction"
    );
}

#[test]
fn public_calendar_fields_and_leap_labels_match_the_configured_native_session() {
    let (backend, native) = owners();
    // These are the existing public differential inputs, not expected vectors.
    for (year, month, day, hour, minute, second, flag) in [
        (2000, 1, 1, 12, 0, 0.0, 1),
        (2000, 1, 1, 0, 0, 0.125, 0),
        (2016, 12, 31, 23, 59, 59.0, 1),
        (2016, 12, 31, 23, 59, 60.5, 1),
        (2017, 1, 1, 0, 0, 0.0, 1),
        (2016, 12, 18, 23, 59, 60.5, 0),
        (1582, 10, 4, 23, 59, 59.5, 0),
        (1, 1, 1, 12, 0, 0.0, 1),
        (0, 1, 1, 12, 0, 0.0, 0),
        (-44, 3, 15, 12, 34, 17.25, 0),
    ] {
        let calendar = Calendar::from_flag(flag).unwrap();
        let expected = native
            .utc_to_jd_numeric(year, month, day, hour, minute, second, calendar)
            .unwrap();
        let actual = backend
            .facade_utc_to_jd(
                RawCivilLabel {
                    year,
                    month,
                    day,
                    hour,
                    minute,
                    second,
                },
                flag,
            )
            .unwrap();
        assert!(
            actual.0.to_bits() == expected.0.to_bits()
                && actual.1.to_bits() == expected.1.to_bits(),
            "native TT and UT1 words must be transported unchanged"
        );
        same_fields(
            backend.facade_jdet_to_utc(actual.0, flag).unwrap(),
            native.jdet_to_utc_numeric(expected.0, calendar).unwrap(),
        );
        same_fields(
            backend.facade_jdut1_to_utc(actual.1, flag).unwrap(),
            native.jdut1_to_utc_numeric(expected.1, calendar).unwrap(),
        );
    }
    for (year, month, day, hour, minute, second, offset) in [
        (2000, 1, 1, 0, 0, 0.125, 5.5),
        (2000, 2, 29, 23, 59, 59.5, -5.5),
        (2016, 12, 31, 23, 59, 60.5, 3.0),
        (0, 1, 1, 0, 0, 0.0, 1.0),
        (-44, 3, 15, 23, 59, 59.5, -1.0),
    ] {
        same_fields(
            LibEphemerisBackend::facade_utc_time_zone(
                RawCivilLabel {
                    year,
                    month,
                    day,
                    hour,
                    minute,
                    second,
                },
                offset,
            )
            .unwrap(),
            libephemeris_core::time::utc_time_zone(year, month, day, hour, minute, second, offset)
                .unwrap(),
        );
    }
}

#[test]
fn public_calendar_failures_keep_native_admission_and_display() {
    let (backend, native) = owners();
    for (year, month, day, hour, minute, second) in [
        (2000, 13, 1, 12, 0, 0.0),
        (2000, 1, 1, 24, 0, 0.0),
        (2017, 1, 1, 23, 59, 60.0),
    ] {
        let expected = native
            .utc_to_jd_numeric(year, month, day, hour, minute, second, Calendar::Gregorian)
            .unwrap_err();
        assert!(matches!(
            expected,
            Error::InvalidDate { .. } | Error::InvalidTime { .. }
        ));
        let Err(RawUtcError::Public(message)) = backend.facade_utc_to_jd(
            RawCivilLabel {
                year,
                month,
                day,
                hour,
                minute,
                second,
            },
            1,
        ) else {
            panic!("native invalid civil fields must retain the public error carrier");
        };
        assert!(
            message == expected.to_string(),
            "native civil-field diagnostics must not receive an adapter prefix"
        );
    }
    let expected = Calendar::from_flag(9).unwrap_err();
    for actual in [
        backend
            .facade_utc_to_jd(
                RawCivilLabel {
                    year: 2000,
                    month: 1,
                    day: 1,
                    hour: 12,
                    minute: 0,
                    second: 0.0,
                },
                9,
            )
            .unwrap_err(),
        backend.facade_jdut1_to_utc(2_451_545.0, 9).unwrap_err(),
    ] {
        let RawUtcError::Value(message) = actual else {
            panic!("native calendar flag refusal must remain a value error");
        };
        assert!(
            message == expected.to_string(),
            "native calendar flag diagnostics must retain their original Display text"
        );
    }
}

#[test]
fn pure_calendar_round_trips_match_the_native_binary_words() {
    for flag in [0, 1] {
        let calendar = libephemeris_core::api::Calendar::from_flag(flag).unwrap();
        for (year, month, day, hours) in [
            (-44, 3, 15, 12.25),
            (0, 1, 1, -0.0),
            (1582, 10, 4, 23.75),
            (2000, 13, 0, 24.0),
        ] {
            let native = libephemeris_core::api::julday(year, month, day, hours, calendar)
                .unwrap()
                .value;
            let actual = LibEphemerisBackend::julday_raw(year, month, day, hours, flag).unwrap();
            assert_eq!(actual.to_bits(), native.to_bits());
        }
        let midnight = libephemeris_core::api::julday(2000, 1, 1, 0.0, calendar)
            .unwrap()
            .value;
        for jd in [
            1_705_183.250_358_796_2,
            f64::from_bits(midnight.to_bits() - 1),
            midnight,
            f64::from_bits(midnight.to_bits() + 1),
        ] {
            let expected = libephemeris_core::api::revjul(jd, calendar).unwrap();
            let actual = LibEphemerisBackend::revjul_raw(jd, flag).unwrap();
            assert_eq!(
                (actual.0, actual.1, actual.2, actual.3.to_bits()),
                (
                    expected.year,
                    expected.month,
                    expected.day,
                    expected.hour.to_bits()
                ),
            );
        }
        assert!(libephemeris_core::api::revjul(f64::NAN, calendar).is_err());
        assert!(LibEphemerisBackend::revjul_raw(f64::NAN, flag).is_err());
    }
}

#[test]
fn pure_clock_flag_validation_retains_native_precedence() {
    for flag in [0, 1] {
        assert!(libephemeris_core::api::Calendar::from_flag(flag).is_ok());
        assert!(LibEphemerisBackend::validate_utc_calendar(flag).is_ok());
    }
    let expected = libephemeris_core::api::Calendar::from_flag(9).unwrap_err();
    for refusal in [
        LibEphemerisBackend::validate_utc_calendar(9).unwrap_err(),
        LibEphemerisBackend::julday_raw(2000, 1, 1, f64::NAN, 9).unwrap_err(),
        LibEphemerisBackend::revjul_raw(f64::NAN, 9).unwrap_err(),
    ] {
        let RawUtcError::Value(message) = refusal else {
            panic!("an invalid calendar precedes nonfinite clock operands");
        };
        assert_eq!(message, expected.to_string());
    }
}
