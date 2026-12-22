//! Source real-clock split agrees with the existing integer native converter.
use kerykeion_backend_libephemeris::LibEphemerisBackend;

#[test]
fn native_clock_calendar_split_preserves_integer_native_results() {
    for (year, month, day, hour, minute, second, offset) in [
        (2000, 1, 1, 12, 0, 0.125, 3.0),
        (2000, 1, 1, 0, 0, 0.125, 5.5),
        (0, 1, 1, 0, 0, 0.0, 1.0),
        (2016, 12, 31, 23, 59, 60.5, 3.0),
        (2000, 1, 1, 12, 0, 0.125, 1.0 / 120.0),
        (2000, 1, 1, 12, 0, 0.125, -1.0 / 120.0),
    ] {
        let clock = LibEphemerisBackend::utc_time_zone_clock_raw(
            hour as f64,
            minute as f64,
            second,
            offset,
        )
        .unwrap();
        let date = if clock.0 == 0.0 {
            (year, month, day)
        } else {
            LibEphemerisBackend::utc_time_zone_date_raw(
                year as f64,
                month as f64,
                day as f64,
                clock.0,
            )
            .unwrap()
        };
        let native =
            libephemeris_core::time::utc_time_zone(year, month, day, hour, minute, second, offset)
                .unwrap();
        assert!(date == (native.year, native.month, native.day));
        assert!(clock.1 == native.hour && clock.2 == native.minute && clock.3 == native.second);
    }
}

#[test]
fn real_clocks_and_subminute_residue_preserve_source_component_rules() {
    let half_hour = LibEphemerisBackend::utc_time_zone_clock_raw(12.5, 0.0, 0.125, 3.0).unwrap();
    assert!(half_hour == (0.0, 9, 30, 0.125));
    let half_minute = LibEphemerisBackend::utc_time_zone_clock_raw(12.0, 0.5, 0.125, 3.0).unwrap();
    assert!(half_minute == (0.0, 9, 0, 0.125));
    let carry = LibEphemerisBackend::utc_time_zone_clock_raw(0.0, 0.0, 0.125, 1.0 / 120.0).unwrap();
    assert!(carry == (-1.0, 23, 59, 30.125));
}

#[test]
fn clock_and_calendar_domains_refuse_without_substituted_fields() {
    assert!(LibEphemerisBackend::utc_time_zone_clock_raw(f64::NAN, 0.0, 0.0, 3.0).is_err());
    assert!(LibEphemerisBackend::utc_time_zone_clock_raw(0.0, 0.0, 0.0, f64::MAX).is_err());
    assert!(LibEphemerisBackend::utc_time_zone_date_raw(f64::NAN, 1.0, 1.0, 1.0).is_err());
    assert!(LibEphemerisBackend::utc_time_zone_date_raw(2000.0, 1.0, 1.0, f64::INFINITY).is_err());
}
