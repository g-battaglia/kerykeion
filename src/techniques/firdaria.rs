//! Firdaria: Persian time-lord periods from the chart's sect.
//!
//! Source at the pinned source: `kerykeion.firdaria.factory`
//! (`FirdariaFactory`, `DIURNAL_SEQUENCE`, `NOCTURNAL_SEQUENCE`,
//! `JULIAN_YEAR_DAYS`, `DEFAULT_LIFE_CAP_YEARS`) together with the models
//! `FirdariaModel`, `FirdariaPeriodModel` and `FirdariaSubPeriodModel` in
//! `kerykeion.schemas.models`. Date arithmetic uses
//! [`crate::foundation::time::civil_julian_day`],
//! [`crate::foundation::time::julian_day_to_iso_datetime`] and
//! [`crate::foundation::time::julian_day_second_grid`].
//!
//! A firdaria "year" is the Julian year of 365.25 days — the convention
//! shared by the common two-level implementations this factory mirrors.
//! (Zodiacal releasing uses the tropical year; the two techniques carry
//! their own historical conventions and are deliberately not unified.)
//! Day charts open with the Sun, night charts with the Moon; the two lunar
//! nodes close the 75-year cycle. The nodes rule no sub-periods and are
//! excluded from the sub-lord ring.
//!
//! All date arithmetic runs on Julian Days over the subject's *local*
//! wall-clock anchor, so deep-BCE births build a timeline too. Boundaries
//! are fractional Julian Days; the public `start`/`end` timestamps round
//! them to the second, so the "which period contains the target"
//! comparison happens on the same whole-second grid — otherwise feeding a
//! serialized boundary back as `target_date` could disagree with it by a
//! sub-second residue.
//!
//! The source rejects a subject whose sect is not a boolean (a midpoint
//! composite has no horizon and must never be guessed). An unknown sect
//! on [`Subject`] is refused before birth/target-date parsing; no default
//! day/night branch or recalculated horizon is used.
//!
//! JSON field names match the Python models exactly.

mod stored;
pub use stored::StoredFirdariaDocument;

use chrono::{Datelike, Timelike};
use serde::{Deserialize, Serialize};

use crate::foundation::error::{KerykeionError, Result};
use crate::foundation::models::Subject;
use crate::foundation::time::{
    civil_julian_day, julian_day_second_grid, julian_day_to_iso_datetime,
    parse_astronomical_iso_moment,
};

/// Exact fractional-JD bounds of one major period: its index, start/end,
/// and per-sub-period (index, start, end) bounds for the second-grid
/// current selection.
type PeriodBounds = (usize, f64, f64, Vec<(usize, f64, f64)>);

/// A firdaria "year" is the Julian year of 365.25 days.
///
/// Mirrors `JULIAN_YEAR_DAYS` in `kerykeion.firdaria.factory`.
pub const JULIAN_YEAR_DAYS: f64 = 365.25;

/// How far the timeline is unrolled, in years of life.
///
/// The 75-year cycle repeats, so the cap only bounds the output length.
/// Mirrors `DEFAULT_LIFE_CAP_YEARS`.
pub const DEFAULT_LIFE_CAP_YEARS: i64 = 120;

/// Major-period sequence (lord, years) for day charts, opening with the Sun.
///
/// Mirrors `DIURNAL_SEQUENCE`.
pub const DIURNAL_SEQUENCE: [(&str, i64); 9] = [
    ("Sun", 10),
    ("Venus", 8),
    ("Mercury", 13),
    ("Moon", 9),
    ("Saturn", 11),
    ("Jupiter", 12),
    ("Mars", 7),
    ("North_Node", 3),
    ("South_Node", 2),
];

/// Major-period sequence (lord, years) for night charts, opening with the Moon.
///
/// Mirrors `NOCTURNAL_SEQUENCE`.
pub const NOCTURNAL_SEQUENCE: [(&str, i64); 9] = [
    ("Moon", 9),
    ("Saturn", 11),
    ("Jupiter", 12),
    ("Mars", 7),
    ("Sun", 10),
    ("Venus", 8),
    ("Mercury", 13),
    ("North_Node", 3),
    ("South_Node", 2),
];

/// Lords with no sub-periods, excluded from the sub-lord ring.
///
/// Mirrors `NODES` in `kerykeion.firdaria.factory`.
pub const NODES: [&str; 2] = ["North_Node", "South_Node"];

/// One sub-period (sub-lord) inside a firdaria major period.
///
/// Mirrors `FirdariaSubPeriodModel`: `start`/`end` are local ISO datetimes
/// (`YYYY-MM-DDTHH:MM:SS`, second resolution); boundaries fall at the birth
/// time of day, not at midnight.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FirdariaSubPeriod {
    /// Planet ruling the sub-period. Stored input requires an exact classical
    /// label through the existing dignity-holder reader. The major period's
    /// separate lord field remains unrestricted text, including lunar nodes.
    #[serde(deserialize_with = "crate::analysis::dignities::deserialize_classical_planet")]
    pub lord: String,
    /// Local ISO datetime the sub-period begins.
    pub start: String,
    /// Local ISO datetime the sub-period ends.
    pub end: String,
}

/// One firdaria major period.
///
/// Mirrors `FirdariaPeriodModel`: the seven sub-lord periods start from the
/// period's own lord (the Chaldean order rotated to its lord, per the site
/// docs); node periods carry no subdivisions per the common
/// convention.
///
/// Stored integer fields use the shared checked model grammar; deserialization
/// does not recalculate a period. Lord/date strings stay unrestricted text,
/// while required/null fields and default sub-periods keep their schema rules.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FirdariaPeriod {
    /// Recorded period ruler. Calculations select a classical planet or lunar
    /// node (`North_Node` / `South_Node`); stored text is not a closed vocabulary.
    pub lord: String,
    /// Length of the period in firdaria years.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub years: i64,
    /// Age at which the period begins.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub age_start: i64,
    /// Age at which the period ends.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub age_end: i64,
    /// Local ISO datetime the period begins.
    pub start: String,
    /// Local ISO datetime the period ends.
    pub end: String,
    /// The seven sub-lord periods (empty for node periods).
    ///
    /// The pin gives this ring a `default_factory=list`, so an omitted key
    /// reads empty.
    #[serde(default)]
    pub sub_periods: Vec<FirdariaSubPeriod>,
}

/// Firdaria (Persian time-lord) periods for a subject.
///
/// Mirrors `FirdariaModel`.
///
/// Stored sect values use the shared non-strict model boolean grammar without
/// selecting a timeline. Sect remains required; period lists and optional current
/// references retain their existing defaults and null handling.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Firdaria {
    /// Sect the sequence was chosen from.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub is_diurnal: bool,
    /// The major periods from birth up to the life cap, in order.
    ///
    /// The pin gives this ring a `default_factory=list`, so an omitted key
    /// reads empty.
    #[serde(default)]
    pub periods: Vec<FirdariaPeriod>,
    /// The major period containing the target date, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current: Option<FirdariaPeriod>,
    /// The sub-period containing the target date, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current_sub: Option<FirdariaSubPeriod>,
}

/// Parse the source anchor regex prefix without its target-date range checks.
/// Accept one-to-six digit signed astronomical years, date-only and optional
/// minute/second time labels; trailing suffixes remain ignored for ISO anchors.
/// No timezone conversion occurs. A mismatched prefix returns None.
pub fn parse_local_anchor_prefix(text: &str) -> Option<(i64, i64, i64, f64, f64)> {
    crate::foundation::calendar_utilities::parse_local_iso_prefix(text).map(|prefix| {
        (
            prefix.year,
            prefix.month,
            prefix.day,
            prefix.decimal_hour(),
            prefix.second,
        )
    })
}

/// Civil timestamp projection used by a native Firdaria timeline.
///
/// The core owns period arithmetic and selection. Implementations format local
/// fractional Julian Days to second-resolution ISO labels; a typed backend
/// adapter supplies the documented calendar service without owning loops.
/// No astronomical positions are requested. Formatting failures propagate.
pub trait FirdariaCalendar {
    /// Convert astronomical local civil fields to a Julian Day.
    ///
    /// Years below 1 use the Julian calendar; later years use the proleptic
    /// Gregorian calendar. The default is the existing native civil kernel.
    fn julian_day(&self, year: i32, month: u8, day: u8, hour: f64) -> Result<f64> {
        Ok(civil_julian_day(year, month, day, hour))
    }

    /// Format a local Julian Day with the BCE/CE calendar convention.
    ///
    /// Return an ISO local datetime rounded half-up to whole seconds. Errors
    /// from the calendar/provider remain failures, never substituted labels.
    fn iso_datetime(&self, julian_day: f64) -> Result<String>;
}

/// Native civil-calendar formatter requiring no Python or ephemeris runtime.
#[derive(Debug, Clone, Copy, Default)]
pub struct NativeFirdariaCalendar;

impl FirdariaCalendar for NativeFirdariaCalendar {
    fn iso_datetime(&self, julian_day: f64) -> Result<String> {
        Ok(julian_day_to_iso_datetime(julian_day))
    }
}

/// Civil fields consumed by Firdaria, captured independently of chart positions.
///
/// Split components take precedence over ISO labels. An ISO-only subject uses
/// its local label, or its UTC label when the local one is absent. The timezone
/// key is used only for an omitted target. No astronomical fields are needed.
#[derive(Debug, Clone, Default)]
pub struct FirdariaInput {
    /// A real chart's sect; an unknown sect is rejected before date resolution.
    pub is_diurnal: Option<bool>,
    /// Captured split or ISO civil birth fields, resolved by the shared time owner.
    pub birth: crate::foundation::time::CivilBirthMoment,
    /// Subject timezone for resolving a current target; empty means UTC.
    pub timezone: Option<String>,
}

impl From<&Subject> for FirdariaInput {
    fn from(subject: &Subject) -> Self {
        Self {
            is_diurnal: subject.is_diurnal,
            birth: crate::foundation::time::CivilBirthMoment::from(subject),
            timezone: Some(subject.tz_str.clone()),
        }
    }
}

/// Compute the firdaria periods of a chart.
///
/// # Arguments
///
/// - `subject`: the natal chart. The sequence follows its sect (day charts
///   open with the Sun, night charts with the Moon);
/// - `target_date`: ISO date or datetime the current period is resolved
///   against; astronomical year numbering is accepted (e.g.
///   `'-0550-10-07'`). When `None`, now in the subject's timezone;
/// - `life_cap_years`: how far the timeline is unrolled; values below 1
///   clamp to 1, mirroring the source `max(1, ...)`. The source default is
///   `DEFAULT_LIFE_CAP_YEARS` (120); Rust takes the value positionally, so
///   callers reproducing the Python default pass `120` explicitly.
///   Periods are emitted whole, so the last one can end past the cap —
///   the site docs note a diurnal timeline with the default cap ends at
///   age 126.
///
/// All date arithmetic runs on Julian Days over the subject's local
/// wall-clock anchor (never platform datetimes), so deep-BCE births build
/// a timeline too.
///
/// # Errors
///
/// Returns [`KerykeionError::InvalidDateTime`] when the birth moment cannot
/// be anchored or the target date is unparseable, with the source's message
/// text preserved. Returns [`KerykeionError::InvalidConfiguration`] before
/// date parsing when the subject has no known boolean sect.
///
/// [`KerykeionError::InvalidDateTime`]: crate::foundation::error::KerykeionError::InvalidDateTime
///
/// # Example
///
/// ```rust
/// use kerykeion_core::techniques::firdaria::FirdariaFactory;
/// use kerykeion_core::foundation::models::Subject;
/// # fn load() -> Subject { serde_json::from_str(include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/validation/references/reference-subject-backend-comparison/natal-rome.json"))).unwrap() }
///
/// let subject = load();
/// let firdaria = FirdariaFactory::from_subject(&subject, Some("2026-06-04"), 120).unwrap();
/// assert!(firdaria.periods[0].lord == "Sun" || firdaria.periods[0].lord == "Moon");
/// ```
pub struct FirdariaFactory;

impl FirdariaFactory {
    /// Build major/sub-period timelines from a known chart sect and local anchor.
    ///
    /// Reject unknown sect first, then resolve the local birth and target clocks
    /// as Julian Days (BCE-safe). Major years are 365.25 days; sub-periods divide
    /// each major interval equally over the seven classical planets. Output
    /// timestamps and current-period tests use the same whole-second grid.
    /// `life_cap_years` bounds the repeated cycle; no astronomy is recalculated.
    /// Unknown sect raises `InvalidConfiguration`; absent/invalid anchors or
    /// targets raise `InvalidDateTime`. A midpoint composite is not a real clock.
    pub fn from_subject(
        subject: &Subject,
        target_date: Option<&str>,
        life_cap_years: i64,
    ) -> Result<Firdaria> {
        Self::from_subject_with_clock(subject, target_date, life_cap_years, chrono::Utc::now)
    }

    /// Build the same timeline with an explicit lazy UTC clock primitive.
    /// An absent target selects it only after sect and local birth validation;
    /// explicit targets never sample it. The existing host local-now owner and
    /// shared timeline/calendar policy retain their original order and values.
    ///
    /// # Errors
    ///
    /// The same sect, civil/target, timezone and capacity failures as
    /// [`Self::from_subject`].
    pub fn from_subject_with_clock(
        subject: &Subject,
        target_date: Option<&str>,
        life_cap_years: i64,
        clock: impl Fn() -> chrono::DateTime<chrono::Utc>,
    ) -> Result<Firdaria> {
        Self::from_input(
            &FirdariaInput::from(subject),
            target_date,
            life_cap_years,
            &NativeFirdariaCalendar,
            |timezone| {
                let paths = crate::foundation::host_timezone::HostTimezonePaths::from_environment();
                crate::foundation::time::clock::native_local_now_for_timezone_with_clock(
                    timezone, &paths, clock,
                )
            },
        )
    }

    /// Build a timeline from captured civil fields and a typed calendar service.
    ///
    /// Validate sect, birth and explicit target in that order. For an omitted
    /// target only, sample `local_now` with the captured subject timezone. Both
    /// anchors use the supplied calendar; all timeline arithmetic and selection
    /// is shared with [`Self::from_local_julian_days`]. Invalid civil fields,
    /// targets, provider failures and native capacity failures propagate.
    pub fn from_input(
        subject: &FirdariaInput,
        target_date: Option<&str>,
        life_cap_years: i64,
        calendar: &impl FirdariaCalendar,
        local_now: impl FnOnce(&str) -> Result<chrono::NaiveDateTime>,
    ) -> Result<Firdaria> {
        let is_diurnal = subject.is_diurnal.ok_or_else(|| KerykeionError::InvalidConfiguration(
            "Firdaria requires the chart's sect, and this subject carries no boolean is_diurnal (a midpoint composite has no horizon; an averaged one must never be derived). Refusing to guess.".into()))?;
        let (year, month, day, hour) = subject.birth.resolve()?;
        let birth_jd = calendar.julian_day(year, month, day, hour)?;
        let (year, month, day, hour) = match target_date {
            Some(text) => parse_astronomical_iso_moment(text)?,
            None => {
                let now = local_now(subject.timezone.as_deref().unwrap_or(""))?;
                (
                    now.year(),
                    now.month() as u8,
                    now.day() as u8,
                    f64::from(now.hour())
                        + f64::from(now.minute()) / 60.0
                        + f64::from(now.second()) / 3600.0
                        + f64::from(now.nanosecond() / 1_000) / 3_600_000_000.0,
                )
            }
        };
        let target_jd = calendar.julian_day(year, month, day, hour)?;
        Self::from_local_julian_days(is_diurnal, birth_jd, target_jd, life_cap_years, calendar)
    }

    /// Build a timeline from an already resolved local birth and target epoch.
    ///
    /// Inputs are local civil Julian Days, not UTC instants; no astronomy or
    /// timezone lookup occurs. Major years are 365.25 days. Emit whole periods
    /// until the life cap is reached, then select current periods on the
    /// ties-even whole-second grid. The calendar is a typed backend service;
    /// ordinary Rust callers use NativeFirdariaCalendar.
    /// Julian-Day second counts must fit i64, as for the existing Subject API.
    /// Service errors propagate and no partial timeline is returned.
    pub fn from_local_julian_days(
        is_diurnal: bool,
        birth_jd: f64,
        target_jd: f64,
        life_cap: i64,
        calendar: &impl FirdariaCalendar,
    ) -> Result<Firdaria> {
        let life_cap = life_cap.max(1);
        if !birth_jd.is_finite() || !target_jd.is_finite() {
            return Err(KerykeionError::InvalidDateTime(
                "Firdaria Julian Days must be finite".into(),
            ));
        }
        let sequence = if is_diurnal {
            DIURNAL_SEQUENCE
        } else {
            NOCTURNAL_SEQUENCE
        };
        // The ring excludes the nodes by construction, so its members are
        // the seven classical planets.
        let sub_ring: Vec<&str> = sequence
            .iter()
            .map(|(lord, _)| *lord)
            .filter(|lord| !NODES.contains(lord))
            .collect();

        let mut periods = Vec::new();
        // Exact fractional-JD bounds alongside each period, for the
        // second-grid current selection below.
        let mut bounds: Vec<PeriodBounds> = Vec::new();
        let mut cursor_jd = birth_jd;
        let mut age_cursor: i64 = 0;

        while age_cursor < life_cap {
            let mut cycle_done = false;
            for (lord, years) in sequence {
                let period_start_jd = cursor_jd;
                let period_end_jd = period_start_jd + years as f64 * JULIAN_YEAR_DAYS;

                let mut sub_periods = Vec::new();
                let mut sub_bounds = Vec::new();
                if !NODES.contains(&lord) {
                    let start_idx = sub_ring
                        .iter()
                        .position(|candidate| *candidate == lord)
                        .expect("non-node lord is always in the sub-lord ring");
                    let ring: Vec<&str> = sub_ring[start_idx..]
                        .iter()
                        .chain(sub_ring[..start_idx].iter())
                        .copied()
                        .collect();
                    let sub_days = years as f64 * JULIAN_YEAR_DAYS / ring.len() as f64;
                    let mut sub_cursor_jd = period_start_jd;
                    for sub_lord in ring {
                        let sub_end_jd = sub_cursor_jd + sub_days;
                        sub_bounds.push((sub_periods.len(), sub_cursor_jd, sub_end_jd));
                        sub_periods.push(FirdariaSubPeriod {
                            lord: sub_lord.to_owned(),
                            start: calendar.iso_datetime(sub_cursor_jd)?,
                            end: calendar.iso_datetime(sub_end_jd)?,
                        });
                        sub_cursor_jd = sub_end_jd;
                    }
                }

                bounds.push((periods.len(), period_start_jd, period_end_jd, sub_bounds));
                periods.push(FirdariaPeriod {
                    lord: lord.to_owned(),
                    years,
                    age_start: age_cursor,
                    age_end: age_cursor + years,
                    start: calendar.iso_datetime(period_start_jd)?,
                    end: calendar.iso_datetime(period_end_jd)?,
                    sub_periods,
                });

                cursor_jd = period_end_jd;
                age_cursor += years;
                if age_cursor >= life_cap {
                    cycle_done = true;
                    break;
                }
            }
            if cycle_done {
                break;
            }
        }

        let mut current: Option<FirdariaPeriod> = None;
        let mut current_sub: Option<FirdariaSubPeriod> = None;
        let target_s = julian_day_second_grid(target_jd);
        for (index, start_jd, end_jd, sub_bounds) in &bounds {
            if julian_day_second_grid(*start_jd) <= target_s
                && target_s < julian_day_second_grid(*end_jd)
            {
                current = Some(periods[*index].clone());
                for (sub_index, sub_start_jd, sub_end_jd) in sub_bounds {
                    if julian_day_second_grid(*sub_start_jd) <= target_s
                        && target_s < julian_day_second_grid(*sub_end_jd)
                    {
                        current_sub = Some(periods[*index].sub_periods[*sub_index].clone());
                        break;
                    }
                }
                break;
            }
        }

        Ok(Firdaria {
            is_diurnal,
            periods,
            current,
            current_sub,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::foundation::time::{
        civil_julian_day, julian_day_second_grid, julian_day_to_iso_datetime,
        parse_astronomical_iso_moment,
    };

    #[test]
    fn captured_civil_input_uses_the_same_timeline_and_lazy_clock() {
        let subject = natal();
        let fields = FirdariaInput::from(&subject);
        let expected = FirdariaFactory::from_subject(&subject, Some("2026-06-04"), 120).unwrap();
        let actual = FirdariaFactory::from_input(
            &fields,
            Some("2026-06-04"),
            120,
            &NativeFirdariaCalendar,
            |_| panic!("an explicit target never reads the clock"),
        )
        .unwrap();
        assert_eq!(actual, expected);
        let calls = std::cell::Cell::new(0);
        let current =
            FirdariaFactory::from_input(&fields, None, 120, &NativeFirdariaCalendar, |timezone| {
                assert_eq!(timezone, subject.tz_str);
                calls.set(calls.get() + 1);
                Ok(chrono::NaiveDate::from_ymd_opt(2026, 6, 4)
                    .unwrap()
                    .and_hms_opt(0, 0, 0)
                    .unwrap())
            })
            .unwrap();
        assert_eq!(calls.get(), 1);
        assert_eq!(current, expected);
    }

    #[test]
    fn current_target_converts_clock_microseconds_to_hours() {
        struct Calendar(std::cell::Cell<usize>);
        impl FirdariaCalendar for Calendar {
            fn julian_day(&self, year: i32, month: u8, day: u8, hour: f64) -> Result<f64> {
                if self.0.get() == 1 {
                    let expected = 4.0 + 5.0 / 60.0 + 6.0 / 3600.0 + 250_000.0 / 3_600_000_000.0;
                    assert_eq!(hour, expected);
                }
                self.0.set(self.0.get() + 1);
                Ok(civil_julian_day(year, month, day, hour))
            }

            fn iso_datetime(&self, day: f64) -> Result<String> {
                NativeFirdariaCalendar.iso_datetime(day)
            }
        }
        let calendar = Calendar(std::cell::Cell::new(0));
        FirdariaFactory::from_input(&FirdariaInput::from(&natal()), None, 120, &calendar, |_| {
            Ok(chrono::NaiveDate::from_ymd_opt(2026, 6, 4)
                .unwrap()
                .and_hms_nano_opt(4, 5, 6, 250_000_999)
                .unwrap())
        })
        .unwrap();
        assert_eq!(calendar.0.get(), 2);
    }

    #[test]
    fn captured_iso_anchor_preserves_bce_seconds_and_real_sect_errors() {
        let fields = FirdariaInput {
            is_diurnal: Some(false),
            birth: crate::foundation::time::CivilBirthMoment {
                local_iso: Some("-0550-10-07T12:34:17.25".into()),
                ..crate::foundation::time::CivilBirthMoment::default()
            },
            ..FirdariaInput::default()
        };
        let timeline = FirdariaFactory::from_input(
            &fields,
            Some("-0500-01-01"),
            120,
            &NativeFirdariaCalendar,
            |_| panic!("an explicit target never reads the clock"),
        )
        .unwrap();
        assert_eq!(timeline.periods[0].lord, "Moon");
        assert_eq!(timeline.periods[0].start, "-0550-10-07T12:34:17");
        let error = FirdariaFactory::from_input(
            &FirdariaInput::default(),
            Some("bad"),
            120,
            &NativeFirdariaCalendar,
            |_| panic!("invalid sect precedes the clock"),
        )
        .unwrap_err();
        assert!(
            matches!(error, KerykeionError::InvalidConfiguration(message) if message.contains("no boolean is_diurnal"))
        );
    }

    #[test]
    fn resolved_anchor_api_needs_no_computed_subject() {
        let result = FirdariaFactory::from_local_julian_days(
            true,
            civil_julian_day(1990, 6, 15, 14.5),
            civil_julian_day(2026, 6, 4, 0.0),
            120,
            &NativeFirdariaCalendar,
        )
        .unwrap();
        assert_eq!(result.periods[0].start, "1990-06-15T14:30:00");
        assert_eq!(result.current.as_ref().unwrap().lord, "Moon");
    }

    fn natal() -> Subject {
        serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/validation/references/reference-subject-backend-comparison/natal-rome.json"
        )))
        .expect("back06 natal subject deserializes")
    }

    #[test]
    fn unknown_sect_refuses_before_invalid_birth_and_target_dates() {
        let mut subject = natal();
        subject.is_diurnal = None;
        subject.month = 0;
        let error = FirdariaFactory::from_subject(&subject, Some("not a date"), 120).unwrap_err();
        assert!(matches!(error, KerykeionError::InvalidConfiguration(_)));
        assert_eq!(
            error.to_string(),
            "Firdaria requires the chart's sect, and this subject carries no boolean is_diurnal \
             (a midpoint composite has no horizon; an averaged one must never be derived). Refusing to guess."
        );
        assert_eq!(subject.is_diurnal, None);
    }

    #[test]
    fn sequences_cover_the_75_year_cycle() {
        for sequence in [DIURNAL_SEQUENCE, NOCTURNAL_SEQUENCE] {
            assert_eq!(sequence.iter().map(|(_, years)| years).sum::<i64>(), 75);
            assert_eq!(sequence.len(), 9);
        }
        assert!(DIURNAL_SEQUENCE.starts_with(&[("Sun", 10)]));
        assert!(NOCTURNAL_SEQUENCE.starts_with(&[("Moon", 9)]));
    }

    #[test]
    fn node_periods_carry_no_subdivisions() {
        let timeline = FirdariaFactory::from_subject(&natal(), Some("2026-06-04"), 120).unwrap();
        for period in &timeline.periods {
            if NODES.contains(&period.lord.as_str()) {
                assert!(period.sub_periods.is_empty(), "{}", period.lord);
            } else {
                assert_eq!(period.sub_periods.len(), 7, "{}", period.lord);
                assert_eq!(period.sub_periods[0].lord, period.lord);
            }
        }
    }

    #[test]
    fn boundaries_round_trip_through_the_second_grid() {
        // Feeding a serialized boundary back as target_date must select the
        // period it opens (the source's whole-second-grid contract).
        let timeline = FirdariaFactory::from_subject(&natal(), Some("2026-06-04"), 120).unwrap();
        let third = timeline.periods[2].clone();
        let reopened = FirdariaFactory::from_subject(&natal(), Some(&third.start), 120).unwrap();
        assert_eq!(reopened.current.as_ref().unwrap().lord, third.lord);
    }

    #[test]
    fn distant_past_target_selects_no_current_period() {
        let timeline = FirdariaFactory::from_subject(&natal(), Some("1800-01-01"), 120).unwrap();
        assert!(timeline.current.is_none());
        assert!(timeline.current_sub.is_none());
        assert!(!timeline.periods.is_empty());
    }

    #[test]
    fn bce_timeline_builds_on_the_julian_branch() {
        // No Python oracle exists for BCE subjects (the reference
        // ephemeris range starts in 1549): pin the Julian-branch timeline
        // directly. Boundaries keep astronomical numbering and the target
        // inside the second major period selects it with its sub-lord.
        let mut subject = natal();
        subject.year = -500;
        subject.month = 3;
        subject.day = 21;
        let timeline =
            FirdariaFactory::from_subject(&subject, Some("-0488-03-21T12:00:00"), 120).unwrap();
        assert!(timeline.periods[0].start.starts_with("-0500-03-21T"));
        let current = timeline.current.as_ref().unwrap();
        assert_eq!(current.lord, timeline.periods[1].lord);
        assert!(timeline.current_sub.is_some());
    }

    #[test]
    fn civil_day_round_trip_is_calendar_exact() {
        let jd = civil_julian_day(1990, 6, 15, 12.0);
        assert_eq!(julian_day_to_iso_datetime(jd), "1990-06-15T12:00:00");
        assert_eq!(julian_day_second_grid(jd), (jd * 86_400.0).round() as i64);
        // BCE round trip through the Julian branch.
        let bce = civil_julian_day(-500, 3, 21, 12.0);
        assert_eq!(julian_day_to_iso_datetime(bce), "-0500-03-21T12:00:00");
        // Astronomical years parse, timezone-aware values are refused.
        assert!(parse_astronomical_iso_moment("-0550-10-07").is_ok());
        assert!(parse_astronomical_iso_moment("2026-06-04+02:00").is_err());
        assert!(parse_astronomical_iso_moment("2026-02-30").is_err());
    }

    #[test]
    fn period_rings_default_like_pin() {
        // `FirdariaPeriodModel.sub_periods` and `FirdariaModel.periods` carry
        // `default_factory=list` arms (probed live at the pin).
        let period: FirdariaPeriod = serde_json::from_value(serde_json::json!({
            "lord": "Sun", "years": 10, "age_start": 0, "age_end": 10,
            "start": "2000-01-01T00:00:00", "end": "2010-01-01T00:00:00",
        }))
        .unwrap();
        assert!(period.sub_periods.is_empty());
        let timeline: Firdaria =
            serde_json::from_value(serde_json::json!({"is_diurnal": true})).unwrap();
        assert!(timeline.is_diurnal && timeline.periods.is_empty());
        assert!(timeline.current.is_none() && timeline.current_sub.is_none());
    }
}
