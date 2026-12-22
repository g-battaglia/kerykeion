//! Shared helpers for the predictive technique factories.
//!
//! Canonical home of `kerykeion.predictive.utils`: Julian-day validation,
//! ISO range-end widening detection, the predictive timestamp renderer, the
//! active-point gatherer and the uniform-orb aspect-settings builder, plus
//! the re-exported `PTOLEMAIC_ASPECTS` vocabulary. The per-family private
//! copies of `validate_julian_day`, `validate_julian_bounds` and
//! `jd_to_iso_utc` now delegate here so the range contract cannot drift
//! between the lunation, station, ingress, mundane-aspect, eclipse,
//! occultation and heliacal scans.
//!
//! # Scope and explicit gaps
//!
//! Shared calculations include `PTOLEMAIC_ASPECTS`, `is_iso_date_only`,
//! `validate_julian_day`, `validate_julian_bounds`, `jd_to_ymd_hms` (as
//! [`jd_to_ymd_hms`], second resolution), `jd_to_iso_utc`,
//! `gather_active_points`, `build_aspect_settings`.
//!
//! The source `jd_to_ymd_hms` calls `ephe.revjul` through the backend; the
//! typed provider uses existing native civil primitives. Shared current-provider
//! stages now own calendar selection, rounding and carry for live and typed
//! callers. Calendar-component and timestamp consumers propagate checked
//! nonfinite and native-capacity failures.

/// Existing native calendar/scalar primitives for those shared stages.
pub(crate) mod calendar;

use crate::analysis::aspects::AspectSetting;
use crate::foundation::enums::ZodiacType;
use crate::foundation::error::{KerykeionError, Result};
use crate::foundation::models::Subject;
use crate::foundation::systems::SiderealMode;

/// Validate the supported mode for a predictive service with no custom epoch.
pub(crate) fn search_sidereal_mode(
    zodiac: ZodiacType,
    mode: Option<SiderealMode>,
    factory: &str,
) -> Result<Option<SiderealMode>> {
    match (zodiac, mode) {
        (ZodiacType::Tropical, _) => Ok(None),
        (ZodiacType::Sidereal, None) => Err(KerykeionError::InvalidConfiguration(
            "sidereal_mode is required when zodiac_type='Sidereal'.".into(),
        )),
        (ZodiacType::Sidereal, Some(SiderealMode::User)) => {
            Err(KerykeionError::InvalidConfiguration(format!(
                "sidereal_mode='USER' requires custom ayanamsha parameters, which {factory} does not accept."
            )))
        }
        (ZodiacType::Sidereal, mode) => Ok(mode),
    }
}

/// The five Ptolemaic (major) aspects, in source order.
///
/// Re-exported at the top level of the source package; the midpoint factory
/// folds its default whitelist to this set while the generic builder below
/// keeps all eleven.
pub const PTOLEMAIC_ASPECTS: [&str; 5] =
    ["conjunction", "opposition", "trine", "sextile", "square"];

/// Whether a complete string is a valid ISO civil date without time or offset.
/// Reuses the existing calendar/basic/week-date grammar and civil years1..=9999;
/// malformed, trailing-clock and offset-bearing strings return false. Python
/// invokes the current date.fromisoformat callback and its original handlers.
pub fn is_iso_date_only(value: &str) -> bool {
    calendar::date_only(value)
}

/// Reject a non-finite Julian Day before calculation or empty fast paths.
///
/// Port of `validate_julian_day`: `NaN` would make ordering comparisons
/// false and turn an invalid request into a plausible empty collection;
/// infinities would escape later as backend or conversion errors. Only
/// finiteness is checked — ordering is not, so an inverted range stays a
/// valid request that scans nothing. The source additionally catches
/// `TypeError`/`OverflowError` for non-float inputs; with the typed `f64`
/// signature that arm is type-level here.
pub fn validate_julian_day(julian_day: f64, name: &str) -> Result<()> {
    if julian_day.is_finite() {
        Ok(())
    } else {
        Err(KerykeionError::InvalidConfiguration(finite_day_message(
            name,
        )))
    }
}

fn finite_day_message(name: &str) -> String {
    format!("{name} must be a finite number")
}

/// Admit a numeric boundary value with the public finite-day error category.
/// Missing numeric input and nonfinite values receive the same diagnostic.
///
/// # Errors
/// Returns the public value error before a calculation or empty fast path.
pub fn admit_julian_day(value: Option<f64>, name: &str) -> Result<f64> {
    let value = value.ok_or_else(|| KerykeionError::value_error(finite_day_message(name)))?;
    validate_julian_day(value, name)
        .map_err(|_| KerykeionError::value_error(finite_day_message(name)))?;
    Ok(value)
}

/// Whether an admitted string has the date-only ISO form. Non-string input
/// has no date syntax and returns false without invoking a host protocol.
pub fn is_iso_date_candidate(value: Option<&str>) -> bool {
    value.is_some_and(is_iso_date_only)
}

/// Reject non-finite Julian Day range bounds.
///
/// Port of `validate_julian_bounds`: both ends checked with the
/// `start_jd`/`end_jd` names the source reports.
pub fn validate_julian_bounds(start_jd: f64, end_jd: f64) -> Result<()> {
    calendar::bounds(start_jd, end_jd)
}

/// Split UT Julian days into Gregorian `(year, month, day, hour, minute, second)`.
///
/// Uses the shared native civil decomposition, nearest-second rounding and
/// midnight carry. Years use astronomical numbering, including zero and BCE;
/// hours, minutes and seconds are integers. No ephemeris data is required.
///
/// # Errors
///
/// Returns a configuration error for a nonfinite Julian Day, a civil year
/// outside the native i32 domain or an intermediate integer outside i64.
pub fn jd_to_ymd_hms(jd: f64) -> Result<(i32, u8, u8, i64, i64, i64)> {
    try_jd_to_ymd_hms(jd, true)
}

/// Split UT Julian days into integer civil fields in the requested calendar.
///
/// A true `gregorian` selects the proleptic Gregorian calendar; false selects
/// the proleptic Julian calendar. The shared native decomposition, nearest-second
/// rounding, midnight carry and divmod stages produce year/month/day/hour/minute/
/// second with astronomical year numbering. No ephemeris data is required.
///
/// # Errors
///
/// Returns a configuration error for a nonfinite Julian Day, a civil year
/// outside the native i32 domain or an intermediate integer outside i64.
pub fn try_jd_to_ymd_hms(jd: f64, gregorian: bool) -> Result<(i32, u8, u8, i64, i64, i64)> {
    calendar::components(jd, gregorian)
}

/// Split a UT Julian Day using one captured typed calendar service.
/// Predictive timestamps use half-up second rounding and ask the same calendar
/// about the shifted JD on midnight carry. Original calendar errors and checked
/// integer-capacity failures propagate without retries or alternate providers.
pub fn calendar_components_with(
    calendar: &dyn crate::techniques::progressions::ProgressionCalendar,
    jd: f64,
    gregorian: bool,
) -> Result<(i32, u8, u8, i64, i64, i64)> {
    calendar::components_with_calendar(calendar, jd, gregorian)
}

/// Checked second-resolution ISO UTC timestamp from the shared calendar/format owner.
/// Input is UT Julian days; output uses proleptic Gregorian fields, extended BCE
/// years and a Z suffix. Nonfinite dates, calendar i32 capacity and integer/format
/// errors propagate instead of saturating or manufacturing civil fields.
pub fn jd_to_iso_utc(jd: f64) -> Result<String> {
    calendar::timestamp(jd)
}

/// Format a UT Julian Day through one captured Gregorian calendar service.
/// Rounding, midnight carry and BCE spelling are identical to jd_to_iso_utc.
/// Original calendar errors and the existing native capacity errors propagate.
pub fn jd_to_iso_utc_with_calendar(
    calendar: &dyn crate::techniques::progressions::ProgressionCalendar,
    jd: f64,
) -> Result<String> {
    calendar::timestamp_with_calendar(calendar, jd)
}

/// Collect `(name, abs_pos)` for the requested active points of a subject.
///
/// Port of `gather_active_points`: `None` selects
/// [`crate::techniques::progressions::DEFAULT_PREDICTIVE_POINTS`]; points missing from the subject (built
/// with a reduced `active_points` list) are skipped; repeats dedupe by
/// lowercase name with first-wins order. The typed slice cannot represent a bare
/// string or non-string entries. The Python boundary retains those errors.
/// Lookup uses the lowercase attribute and preserves each point's actual name.
pub fn gather_active_points(
    subject: &Subject,
    active_points: Option<&[String]>,
) -> Vec<(String, f64)> {
    gather_active_points_with_settings(
        subject,
        active_points,
        &crate::techniques::progressions::DEFAULT_PREDICTIVE_POINTS.map(str::to_owned),
    )
}

/// Materialize aspect settings with a uniform orb override.
///
/// Port of `build_aspect_settings`: walks `DEFAULT_CHART_ASPECTS_SETTINGS`
/// order, keeps the whitelisted names (`None` keeps all eleven — *not* just
/// the Ptolemaic five), and stamps every entry with `orb`. A non-finite or
/// negative orb fails with the source text. The midpoint caller retains all
/// eleven defaults; progression callers supply their Ptolemaic boundary default.
///
/// # Errors
///
/// Nonfinite or negative orbs fail with the canonical configuration message.
pub fn build_aspect_settings(
    orb: f64,
    aspect_filter: Option<&[String]>,
) -> Result<Vec<AspectSetting>> {
    build_aspect_settings_with_settings(
        orb,
        aspect_filter,
        &crate::techniques::progressions::ProgressionSettings::default().aspect_settings,
    )
}

/// Collect common subject points with captured public default names.
/// Attributes are selected case-insensitively, first occurrence wins, and the
/// returned names are the actual stored point names. Missing points are skipped.
pub fn gather_active_points_with_settings<M>(
    subject: &crate::foundation::models::Subject<M>,
    names: Option<&[String]>,
    defaults: &[String],
) -> Vec<(String, f64)> {
    let settings = crate::techniques::progressions::ProgressionSettings {
        predictive_points: defaults.to_vec(),
        ..Default::default()
    };
    crate::techniques::progressions::gather_with_settings(subject, names, &settings)
}

/// Apply the predictive uniform orb and optional filter to captured settings.
/// A missing filter retains the complete ordered table. Nonfinite or negative
/// orbs return the ordinary configuration error, using the progression builder.
pub fn build_aspect_settings_with_settings(
    orb: f64,
    filter: Option<&[String]>,
    table: &[AspectSetting],
) -> Result<Vec<AspectSetting>> {
    let settings = crate::techniques::progressions::ProgressionSettings {
        ptolemaic_aspects: table.iter().map(|row| row.name.clone()).collect(),
        aspect_settings: table.to_vec(),
        ..Default::default()
    };
    crate::techniques::progressions::aspect_settings_with_settings(orb, filter, &settings)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn date_only_uses_existing_calendar_basic_and_week_grammar() {
        for value in [
            "2000-01-02",
            "20000102",
            "2020-W01",
            "2020W011",
            "2020-W01-7",
        ] {
            assert!(is_iso_date_only(value), "{value}");
        }
        for value in [
            "2000-01-02T00:00:00",
            "2000-01-02Z",
            "2000-02-30",
            "0000-01-01",
            "-0010-01-01",
            "",
        ] {
            assert!(!is_iso_date_only(value), "{value}");
        }
    }

    #[test]
    fn checked_timestamp_uses_shared_nominal_format_and_rejects_invalid_dates() {
        for (jd, expected) in [
            (2451545.0, "2000-01-01T12:00:00Z"),
            (1_720_694.5, "-0001-01-01T00:00:00Z"),
        ] {
            assert_eq!(jd_to_iso_utc(jd).unwrap(), expected);
        }
        for jd in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, f64::MAX] {
            assert!(jd_to_iso_utc(jd).is_err(), "{jd}");
        }
    }

    #[test]
    fn checked_components_share_nominal_gregorian_projection_and_reject_invalid_jd() {
        for jd in [2451545.0, 2451544.49999999, 1721424.0, -100000.0] {
            assert_eq!(
                try_jd_to_ymd_hms(jd, true).unwrap(),
                jd_to_ymd_hms(jd).unwrap()
            );
        }
        for jd in [f64::NAN, f64::INFINITY, -f64::INFINITY, 1e100] {
            assert!(try_jd_to_ymd_hms(jd, false).is_err());
        }
    }

    #[test]
    fn date_only_detection() {
        assert!(is_iso_date_only("2026-03-21"));
        assert!(!is_iso_date_only("2026-03-21T12:00:00Z"));
        assert!(!is_iso_date_only("2026-03-21 12:00"));
        assert!(!is_iso_date_only("2026-02-30"));
        assert!(!is_iso_date_only("not-a-date"));
        assert!(!is_iso_date_only(""));
    }

    #[test]
    fn julian_bounds_reject_non_finite_named() {
        assert!(validate_julian_day(2460000.5, "julian_day").is_ok());
        let err = validate_julian_day(f64::NAN, "julian_day").unwrap_err();
        assert_eq!(err.to_string(), "julian_day must be a finite number");
        let err = validate_julian_bounds(f64::INFINITY, 2460000.5).unwrap_err();
        assert_eq!(err.to_string(), "start_jd must be a finite number");
        let err = validate_julian_bounds(2460000.5, f64::NEG_INFINITY).unwrap_err();
        assert_eq!(err.to_string(), "end_jd must be a finite number");
        // Inverted but finite stays valid: a request that scans nothing.
        assert!(validate_julian_bounds(2460001.5, 2460000.5).is_ok());
    }

    #[test]
    fn iso_utc_shapes() {
        // JD 2451545.0 = 2000-01-01 12:00 UTC.
        assert_eq!(jd_to_iso_utc(2451545.0).unwrap(), "2000-01-01T12:00:00Z");
        let (year, month, day, hour, minute, second) = jd_to_ymd_hms(2451545.0).unwrap();
        assert_eq!(
            (year, month, day, hour, minute, second),
            (2000, 1, 1, 12, 0, 0)
        );
        // BCE renders the extended-year sign.
        assert!(jd_to_iso_utc(1051893.5).unwrap().starts_with('-'));
    }

    #[test]
    fn aspect_settings_uniform_orb_and_filter() {
        let all = build_aspect_settings(3.0, None).unwrap();
        assert_eq!(all.len(), 11);
        assert!(all.iter().all(|setting| setting.orb == 3.0));
        assert_eq!(all[0].name, "conjunction");
        let filter = ["conjunction".to_owned(), "square".to_owned()];
        let subset = build_aspect_settings(1.5, Some(&filter)).unwrap();
        assert_eq!(subset.len(), 2);
        assert!(build_aspect_settings(f64::NAN, None).is_err());
        assert!(build_aspect_settings(-1.0, None).is_err());
    }

    #[test]
    fn ptolemaic_vocabulary() {
        assert_eq!(
            PTOLEMAIC_ASPECTS,
            ["conjunction", "opposition", "trine", "sextile", "square"]
        );
    }
}

#[cfg(test)]
mod gregorian_component_capacity_tests {
    use super::*;

    #[test]
    fn gregorian_components_preserve_checked_finite_capacity_refusal() {
        let julian_day = 1_000_000_000_000.0;
        let checked = try_jd_to_ymd_hms(julian_day, true);
        assert!(matches!(
            &checked,
            Err(crate::foundation::error::KerykeionError::InvalidConfiguration(message))
                if message == "Julian Day exceeds native calendar capacity"
        ));
        let gregorian = jd_to_ymd_hms(julian_day);
        assert!(
            format!("{gregorian:?}") == format!("{checked:?}"),
            "the Gregorian helper must preserve the checked calendar refusal"
        );
    }
}
