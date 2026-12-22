//! UT1 inverse preserves literal eras, actual leap clock and requested calendar.
use kerykeion_backend_libephemeris::LibEphemerisBackend;

#[test]
fn literal_era_matches_complete_native_decomposition() {
    let context = libephemeris_core::context::EphemerisContext::new();
    let config = context.delta_t_config(libephemeris_core::time::DeltaTModel::Smh2016, false);
    for (ut1, cal, native_cal) in [
        (1721059.5, 0, libephemeris_core::time::Calendar::Julian),
        (2433282.5, 1, libephemeris_core::time::Calendar::Gregorian),
        (2465000.0, 1, libephemeris_core::time::Calendar::Gregorian),
    ] {
        let native = libephemeris_core::time::jdut1_to_utc_with_config(
            ut1,
            native_cal,
            &libephemeris_core::time::hardcoded_leap_seconds(),
            &config,
        )
        .unwrap();
        let value = LibEphemerisBackend::jdut1_to_utc_raw(ut1, cal).unwrap();
        assert!(
            value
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
fn actual_utc_pair_retains_insertion_and_date_only_remap() {
    let (_, ut1) =
        LibEphemerisBackend::utc_to_jd_raw(2016.0, 12.0, 31.0, 23.0, 59.0, 60.5, 1).unwrap();
    let greg = LibEphemerisBackend::jdut1_to_utc_raw(ut1, 1).unwrap();
    let jul = LibEphemerisBackend::jdut1_to_utc_raw(ut1, 0).unwrap();
    assert!(greg.0 == 2016 && greg.1 == 12 && greg.2 == 31);
    assert!(greg.3 == 23 && greg.4 == 59 && (60.0..61.0).contains(&greg.5));
    assert!(greg.3 == jul.3 && greg.4 == jul.4 && greg.5 == jul.5);
    let noon = libephemeris_core::time::julday(
        jul.0,
        jul.1,
        jul.2,
        12.0,
        libephemeris_core::time::Calendar::Julian,
    )
    .unwrap();
    let native =
        libephemeris_core::time::revjul(noon, libephemeris_core::time::Calendar::Gregorian)
            .unwrap();
    assert!((native.year, native.month, native.day) == (greg.0, greg.1, greg.2));
}

#[test]
fn invalid_days_and_calendar_remain_explicit_failures() {
    assert!(LibEphemerisBackend::jdut1_to_utc_raw(f64::NAN, 1).is_err());
    assert!(LibEphemerisBackend::jdut1_to_utc_raw(f64::INFINITY, 1).is_err());
    assert!(LibEphemerisBackend::jdut1_to_utc_raw(2451545.0, 2).is_err());
}
