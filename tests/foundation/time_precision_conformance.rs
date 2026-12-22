//! Pure pinned time/ISO/integer-rounding regressions, not engine certification.
//! Source/data identities: validation/references/reference-time-precision/provenance.json.

use kerykeion_core::foundation::angles::{format_ancient_iso, julian_day_julian_calendar};
use kerykeion_core::foundation::time::{
    julian_day_calendar_real, julian_day_gregorian_calendar, julian_day_second_grid,
    resolve_moment, resolve_moment_bce,
};
use serde::Deserialize;

#[derive(Deserialize)]
struct Cases {
    moments: Vec<Moment>,
    ancient: Vec<Ancient>,
    bce: Vec<Bce>,
    grids: Vec<Grid>,
}

#[derive(Deserialize)]
struct Moment {
    name: String,
    components: (i32, u8, u8, u8, u8, u8),
    zone: String,
    longitude: f64,
    is_dst: Option<bool>,
    local_iso: String,
    utc_iso: String,
    julian_day: f64,
}

#[derive(Deserialize)]
struct Ancient {
    components: (i32, u8, u8),
    hours: f64,
    offset_hours: f64,
    expected: String,
}

#[derive(Deserialize)]
struct Bce {
    longitude: f64,
    offset_hours: f64,
    local_iso: String,
}

#[derive(Deserialize)]
struct Grid {
    jd: f64,
    expected: i64,
}

fn cases() -> Cases {
    serde_json::from_str(include_str!(
        "../../validation/references/reference-time-precision/cases.json"
    ))
    .unwrap()
}

#[test]
fn historical_iso_offsets_keep_exact_seconds_and_instant() {
    let moments = cases().moments;
    assert_eq!(moments.len(), 23);
    for case in moments {
        let actual = resolve_moment(case.components, &case.zone, case.longitude, case.is_dst)
            .unwrap_or_else(|error| panic!("{}: {error}", case.name));
        assert_eq!(actual.local_iso, case.local_iso, "{}: local", case.name);
        assert_eq!(actual.utc_iso, case.utc_iso, "{}: UTC", case.name);
        assert_eq!(actual.julian_day, case.julian_day, "{}: JD", case.name);
    }
}

#[test]
fn ancient_second_rounding_offsets_and_day_carries_match_pin() {
    let ancient = cases().ancient;
    assert_eq!(ancient.len(), 86);
    for case in ancient {
        let (year, month, day) = case.components;
        assert_eq!(
            format_ancient_iso(year, month, day, case.hours, case.offset_hours),
            case.expected,
            "{year}-{month}-{day}, hour {}, offset {}",
            case.hours,
            case.offset_hours,
        );
    }
}

#[test]
fn bce_lmt_quantization_keeps_display_and_jd_on_same_offset() {
    let bce = cases().bce;
    assert_eq!(bce.len(), 15);
    for case in bce {
        let actual = resolve_moment_bce((-1, 12, 31, 12, 0, 0), case.longitude).unwrap();
        assert_eq!(
            actual.local_iso, case.local_iso,
            "longitude {}",
            case.longitude
        );
        assert_eq!(
            actual.julian_day,
            julian_day_julian_calendar(-1, 12, 31, 12.0) - case.offset_hours / 24.0,
            "longitude {}",
            case.longitude,
        );
    }
}

#[test]
fn second_grid_matches_pin_at_positive_negative_ties_and_neighbors() {
    let grids = cases().grids;
    assert_eq!(grids.len(), 30);
    for case in grids {
        assert_eq!(
            julian_day_second_grid(case.jd),
            case.expected,
            "JD {}",
            case.jd
        );
    }
}

#[test]
fn real_calendar_fractional_day_matches_decimal_hour_without_truncation() {
    for gregorian in [true, false] {
        let fractional = julian_day_calendar_real(2000.0, 1.0, 1.5, 0.0, gregorian).unwrap();
        let noon = julian_day_calendar_real(2000.0, 1.0, 1.0, 12.0, gregorian).unwrap();
        assert_eq!(fractional, noon);
        assert!(julian_day_calendar_real(2000.5, 1.0, 1.0, 12.0, gregorian).unwrap() > noon);
        assert!(julian_day_calendar_real(2000.0, 1.5, 1.0, 12.0, gregorian).unwrap() > noon);
    }
}

#[test]
fn real_calendar_whole_components_retain_existing_gregorian_results() {
    for year in [-550, 0, 1, 2000, 2023] {
        assert_eq!(
            julian_day_calendar_real(f64::from(year), 10.0, 7.0, 12.0, true).unwrap(),
            julian_day_gregorian_calendar(year, 10, 7, 12.0)
        );
    }
}

#[test]
fn real_calendar_nonfinite_input_and_overflow_remain_errors() {
    assert!(julian_day_calendar_real(f64::NAN, 1.0, 1.0, 12.0, true).is_err());
    assert!(julian_day_calendar_real(2000.0, f64::INFINITY, 1.0, 12.0, true).is_err());
    assert!(julian_day_calendar_real(f64::MAX, 1.0, 1.0, 12.0, true).is_err());
}
