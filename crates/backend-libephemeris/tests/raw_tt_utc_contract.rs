//! Complete native TT/UTC clock, calendar-date remap and explicit domain errors.
use kerykeion_backend_libephemeris::LibEphemerisBackend;

#[test]
fn insertion_clock_survives_tt_and_julian_date_remapping() {
    let (tt, _) =
        LibEphemerisBackend::utc_to_jd_raw(2016.0, 12.0, 31.0, 23.0, 59.0, 60.5, 1).unwrap();
    let greg = LibEphemerisBackend::jdet_to_utc_raw(tt, 1).unwrap();
    let jul = LibEphemerisBackend::jdet_to_utc_raw(tt, 0).unwrap();
    assert!(greg.0 == 2016 && greg.1 == 12 && greg.2 == 31);
    assert!(greg.3 == 23 && greg.4 == 59 && (60.0..61.0).contains(&greg.5));
    assert!(greg.3 == jul.3 && greg.4 == jul.4 && greg.5 == jul.5);
    let date_jd = libephemeris_core::time::julday(
        jul.0,
        jul.1,
        jul.2,
        12.0,
        libephemeris_core::time::Calendar::Julian,
    )
    .unwrap();
    let actual =
        libephemeris_core::time::revjul(date_jd, libephemeris_core::time::Calendar::Gregorian)
            .unwrap();
    assert!((actual.year, actual.month, actual.day) == (greg.0, greg.1, greg.2));
}

#[test]
fn literal_era_retains_actual_native_model_calendar_result() {
    let context = libephemeris_core::context::EphemerisContext::new();
    let config = context.delta_t_config(libephemeris_core::time::DeltaTModel::Smh2016, false);
    for tt in [1721059.5, 2433282.5, 2465000.0] {
        let native = libephemeris_core::time::jdet_to_utc_with_config(
            tt,
            libephemeris_core::time::Calendar::Gregorian,
            &libephemeris_core::time::hardcoded_leap_seconds(),
            &config,
        )
        .unwrap();
        let result = LibEphemerisBackend::jdet_to_utc_raw(tt, 1).unwrap();
        assert!(
            result
                == (
                    native.year,
                    native.month,
                    native.day,
                    native.hour,
                    native.minute,
                    native.second
                )
        );
    }
}

#[test]
fn native_day_and_calendar_domains_remain_errors() {
    assert!(LibEphemerisBackend::jdet_to_utc_raw(f64::NAN, 1).is_err());
    assert!(LibEphemerisBackend::jdet_to_utc_raw(f64::INFINITY, 1).is_err());
    assert!(LibEphemerisBackend::jdet_to_utc_raw(2451545.0, 99).is_err());
}
