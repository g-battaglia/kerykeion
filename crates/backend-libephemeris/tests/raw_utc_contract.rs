//! UTC projection preserves the continuous leap clock and both era branches.
use kerykeion_backend_libephemeris::{LibEphemerisBackend, RawUtcError};

#[test]
fn leap_labels_preserve_continuous_tt_and_physical_calendar() {
    let before =
        LibEphemerisBackend::utc_to_jd_raw(2016.0, 12.0, 31.0, 23.0, 59.0, 59.0, 1).unwrap();
    let leap = LibEphemerisBackend::utc_to_jd_raw(2016.0, 12.0, 31.0, 23.0, 59.0, 60.0, 1).unwrap();
    let fraction =
        LibEphemerisBackend::utc_to_jd_raw(2016.0, 12.0, 31.0, 23.0, 59.0, 60.5, 1).unwrap();
    let after = LibEphemerisBackend::utc_to_jd_raw(2017.0, 1.0, 1.0, 0.0, 0.0, 0.0, 1).unwrap();
    for (first, second, seconds) in [
        (before, leap, 1.0),
        (leap, fraction, 0.5),
        (leap, after, 1.0),
    ] {
        assert!((second.0 - first.0 - seconds / 86400.0).abs() < 1e-9);
        assert!(second.1 > first.1);
    }
    let julian =
        LibEphemerisBackend::utc_to_jd_raw(2016.0, 12.0, 18.0, 23.0, 59.0, 60.0, 0).unwrap();
    assert_eq!(julian, leap);
}

#[test]
fn model_eras_keep_literal_ut1_and_native_delta_t() {
    for year in [0.0, 1960.0, 2035.0, 2036.0] {
        let pair = LibEphemerisBackend::utc_to_jd_raw(year, 1.0, 1.0, 0.0, 0.0, 0.0, 1).unwrap();
        let literal =
            kerykeion_core::foundation::time::julian_day_calendar_real(year, 1.0, 1.0, 0.0, true)
                .unwrap();
        assert_eq!(pair.1, literal);
        assert_eq!(
            pair.0,
            pair.1
                + libephemeris_core::native::Session::from_context(
                    libephemeris_core::context::EphemerisContext::new()
                )
                .deltat(pair.1)
                .unwrap()
        );
    }
    let julian = LibEphemerisBackend::utc_to_jd_raw(1971.0, 12.0, 19.0, 0.0, 0.0, 0.0, 0).unwrap();
    let gregorian = LibEphemerisBackend::utc_to_jd_raw(1972.0, 1.0, 1.0, 0.0, 0.0, 0.0, 1).unwrap();
    assert_eq!(julian, gregorian);
}

#[test]
fn native_leap_verdicts_and_domains_remain_errors() {
    assert!(matches!(
        LibEphemerisBackend::utc_to_jd_raw(2017.0, 1.0, 1.0, 23.0, 59.0, 60.0, 1),
        Err(RawUtcError::NoLeapSecond)
    ));
    assert!(matches!(
        LibEphemerisBackend::utc_to_jd_raw(1960.0, 1.0, 1.0, 23.0, 59.0, 60.0, 1),
        Err(RawUtcError::InvalidTime)
    ));
    assert!(matches!(
        LibEphemerisBackend::utc_to_jd_raw(2016.0, 12.0, 31.0, 23.0, 59.0, 61.0, 1),
        Err(RawUtcError::InvalidTime)
    ));
    assert!(LibEphemerisBackend::utc_to_jd_raw(f64::NAN, 1.0, 1.0, 0.0, 0.0, 0.0, 1).is_err());
    assert!(LibEphemerisBackend::utc_to_jd_raw(2000.0, 1.0, 1.0, 0.0, 0.0, 0.0, 2).is_err());
}

#[test]
fn calendar_inverse_preserves_the_pinned_sdk_overflow_cause() {
    use std::error::Error;

    use kerykeion_core::KerykeionError;
    use libephemeris_core::{api, errors::Error as LebError};

    let jd = 1.0e14;
    let expected = api::revjul(jd, api::Calendar::Gregorian).unwrap_err();
    let cause = expected
        .source()
        .and_then(|source| source.downcast_ref::<LebError>())
        .expect("the primary SDK error carries its integer conversion cause");
    assert!(matches!(cause, LebError::IntegerOverflow));
    let observed = LibEphemerisBackend::revjul_raw(jd, 1).unwrap_err();
    let RawUtcError::Calculation(error) = observed else {
        panic!("calendar inverse lost the SDK overflow: {observed:?}");
    };
    assert_eq!(error, KerykeionError::NumericalOverflow(cause.to_string()));
}
