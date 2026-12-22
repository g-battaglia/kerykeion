//! Annual profections: one activated house per year of life.
//!
//! Source at the pinned source: `kerykeion.profections.factory`
//! (`ProfectionsFactory`, `_anniversary`, `HOUSE_CUSP_FIELDS`) together with
//! the models `ProfectionYearModel` and `ProfectionsModel` in
//! `kerykeion.schemas.models`. The Lord of the Year comes from the shared
//! domicile table via [`crate::analysis::dignities::get_domicile_ruler`]; the birthday
//! arithmetic uses [`crate::foundation::time::civil_leap_year`],
//! [`crate::foundation::time::format_astronomical_iso_date`] and
//! [`crate::foundation::time::parse_astronomical_iso_moment`].
//!
//! The profected house for a completed age is `(age % 12) + 1`; the sign is
//! the one on that house's cusp in the subject's own house system
//! (whole-sign charts profect through whole signs by construction), and the
//! Lord of the Year is the sign's traditional (domicile) ruler.
//!
//! Two source details are preserved exactly:
//!
//! - a February 29 birthday rolls to March 1 in common years — the civil
//!   convention, with the leap rule of the engine's calendar convention
//!   (Julian below 1 CE, Gregorian from 1 CE). Pure integer arithmetic, so
//!   BCE years work (platform calendars stop at year 1; astronomical
//!   numbering does not);
//! - the age counts by civil anniversary, so a BCE birth with a CE target
//!   yields a large age rather than an error.
//!
//! The source raises when a house cusp is missing from the subject. The Rust
//! [`Subject`] always carries all twelve cusps. Captured [`ProfectionsInput`]
//! retains absence explicitly and rejects it before civil-date resolution.
//!
//! Reference (cited by the source module):
//! `https://www.kerykeion.net/python-library/docs/v6/profections_factory`
//!
//! JSON field names match the Python models exactly.

mod stored;
pub use stored::StoredProfectionsDocument;

use serde::{Deserialize, Serialize};

use crate::foundation::enums::Sign;
use crate::foundation::error::{KerykeionError, Result};
use crate::foundation::models::Subject;
use chrono::Datelike;

/// Public subject cusp field names, in first-through-twelfth house order.
pub const HOUSE_CUSP_FIELDS: [&str; 12] = crate::analysis::dominants::HOUSE_CUSP_FIELDS;

/// One year of annual profections.
///
/// Mirrors `ProfectionYearModel`: `age` is the completed age the year
/// begins at (0 = birth); `house` is the profected house for that year,
/// counted from the Ascendant; `sign` is the sign on that house's cusp;
/// `lord` is the traditional (domicile) ruler of that sign; `year_start`
/// and `year_end` are the bounding birthday anniversaries as ISO dates
/// (astronomical numbering for BCE).
///
/// Stored scalar input uses the shared checked model integer grammar. Reading
/// a record neither calculates a profection nor parses its date/lord strings;
/// its required fields and existing literal checks keep their own failures.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfectionYear {
    /// Completed age the profection year begins at (0 = birth).
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub age: i64,
    /// Recorded house number. Calculated profections use 1–12; stored signed
    /// metadata is retained without imposing that separate calculation range.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub house: i64,
    /// Sign on the cusp of the profected house.
    pub sign: Sign,
    /// Traditional (domicile) ruler of that sign — the Lord of the Year.
    /// JSON admission requires an exact classical label from
    /// [`crate::analysis::dignities::DIGNITY_PLANETS`], without case or whitespace changes.
    #[serde(deserialize_with = "crate::analysis::dignities::deserialize_classical_planet")]
    pub lord: String,
    /// ISO date the profection year begins (the birthday anniversary).
    pub year_start: String,
    /// ISO date the profection year ends (the next anniversary).
    pub year_end: String,
}

/// Annual profections for a subject.
///
/// Mirrors `ProfectionsModel`: `current` is the profection year containing
/// the target date; `years` is the window of `years_before` past and
/// `years_after` future years, current included.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Profections {
    /// The profection year containing the target date.
    pub current: ProfectionYear,
    /// Profection years around the current one, oldest first.
    ///
    /// The pin gives this ring a `default_factory=list`, so an omitted key
    /// reads empty.
    #[serde(default)]
    pub years: Vec<ProfectionYear>,
}

/// The birthday anniversary `(month, day)` in `year`.
///
/// A February 29 birthday rolls to March 1 in common years — the civil
/// convention, with the leap rule of the engine's calendar convention
/// (Julian below 1 CE, Gregorian from 1 CE). Pure integer arithmetic, so
/// BCE years work.
///
/// Mirrors `_anniversary` in `kerykeion.profections.factory`.
///
/// # Example
///
/// ```rust
/// use kerykeion_core::techniques::profections::anniversary;
///
/// assert_eq!(anniversary(2025, 2, 29), (3, 1));
/// assert_eq!(anniversary(2024, 2, 29), (2, 29));
/// ```
pub fn anniversary(year: i32, birth_month: u8, birth_day: u8) -> (u8, u8) {
    if birth_month == 2 && birth_day == 29 && !crate::foundation::time::civil_leap_year(year) {
        (3, 1)
    } else {
        (birth_month, birth_day)
    }
}

/// Captured civil birth fields and twelve house-cusp signs for annual profections.
///
/// Cusp order is first through twelfth house. A missing cusp is rejected before
/// birth or target resolution; full chart positions are not needed. The timezone
/// is consulted only for an omitted target date.
#[derive(Debug, Clone)]
pub struct ProfectionsInput {
    /// Local civil anchor, including the shared astronomical-year ISO fallback.
    pub birth: crate::foundation::time::CivilBirthMoment,
    /// Captured timezone key; absent or empty means UTC for a current target.
    pub timezone: Option<String>,
    /// Twelve ordered cusp signs; None retains the public missing-cusp error.
    pub cusp_signs: [Option<Sign>; 12],
}

impl From<&Subject> for ProfectionsInput {
    fn from(subject: &Subject) -> Self {
        Self {
            birth: crate::foundation::time::CivilBirthMoment::from(subject),
            timezone: Some(subject.tz_str.clone()),
            cusp_signs: std::array::from_fn(|index| {
                crate::analysis::dominants::subject_point(subject, HOUSE_CUSP_FIELDS[index])
                    .map(|point| point.sign)
            }),
        }
    }
}

/// Existing native integer capacity for a profection window.
fn window_capacity() -> KerykeionError {
    KerykeionError::InvalidConfiguration("profection integer exceeds i64".into())
}

/// Format an anniversary through the shared typed calendar convention.
fn year_boundary(year: i64, month: u8, day: u8) -> Result<String> {
    let year = i32::try_from(year).map_err(|_| {
        KerykeionError::InvalidDateTime(format!(
            "profection anniversary year {year} is out of range"
        ))
    })?;
    let (month, day) = anniversary(year, month, day);
    Ok(crate::foundation::time::format_astronomical_iso_date(
        year, month, day,
    ))
}

/// Compute annual profections from a subject's houses.
///
/// The profected house for a completed age is `(age % 12) + 1`; the sign is
/// the one on that house's cusp in the subject's own house system, and the
/// Lord of the Year is the sign's traditional ruler.
///
/// # Arguments
///
/// - `subject`: the natal chart (all twelve house cusps are always present
///   on [`Subject`]);
/// - `target_date`: ISO date (`YYYY-MM-DD`) the "current" year is resolved
///   against; astronomical year numbering is accepted (e.g.
///   `'-0550-10-07'`). When `None`, today in the subject's own timezone is
///   used;
/// - `years_before` / `years_after`: past/future years in the table;
///   negative values clamp to 0, mirroring the source `max(0, ...)`.
///   The source spells these as keyword arguments defaulting to 3 and 4;
///   Rust takes them positionally, so callers reproducing the Python
///   default pass `3` and `4` explicitly.
///
/// # Errors
///
/// Returns [`crate::foundation::error::KerykeionError::InvalidDateTime`] when the target date is
/// unparseable or precedes the birth date, with the source's message text
/// preserved.
///
/// # Example
///
/// ```rust
/// use kerykeion_core::foundation::models::Subject;
/// use kerykeion_core::techniques::profections::ProfectionsFactory;
/// # fn load() -> Subject { serde_json::from_str(include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/validation/references/reference-subject-backend-comparison/natal-rome.json"))).unwrap() }
///
/// let subject = load();
/// let profections = ProfectionsFactory::from_subject(&subject, Some("2026-06-04"), 3, 4).unwrap();
/// assert_eq!(profections.current.age, 36);
/// assert!((1..=12).contains(&profections.current.house));
/// ```
pub struct ProfectionsFactory;

impl ProfectionsFactory {
    /// Build the profection window using the shared ordered cusp/civil/model stages.
    ///
    /// Inputs are a borrowed computed subject, local civil target date and counts
    /// of whole years. Cusp reads precede local moment/target resolution; current
    /// selection follows anniversary age and nonnegative window clamps.
    ///
    /// # Errors
    ///
    /// Civil parsing/pre-birth failures propagate with their existing messages.
    /// Integer/calendar representation overflow fails explicitly. No partial
    /// timeline is returned.
    pub fn from_subject(
        subject: &Subject,
        target_date: Option<&str>,
        years_before: i64,
        years_after: i64,
    ) -> Result<Profections> {
        Self::from_subject_with_clock(
            subject,
            target_date,
            years_before,
            years_after,
            chrono::Utc::now,
        )
    }

    /// Build the same annual window with an explicit lazy UTC clock service.
    /// Only an absent target uses it, at the existing subject-local-now stage
    /// after cusp and birth-moment reads. Calendar, age and window policy remain
    /// in the same shared owner; explicit targets never sample the callback.
    ///
    /// # Errors
    ///
    /// The same checked civil/window and timezone failures as [`Self::from_subject`].
    pub fn from_subject_with_clock(
        subject: &Subject,
        target_date: Option<&str>,
        years_before: i64,
        years_after: i64,
        clock: impl Fn() -> chrono::DateTime<chrono::Utc>,
    ) -> Result<Profections> {
        Self::from_input(
            &ProfectionsInput::from(subject),
            target_date,
            years_before,
            years_after,
            |timezone| {
                crate::foundation::time::clock::native_local_now_for_timezone_with_clock(
                    timezone,
                    &crate::foundation::host_timezone::HostTimezonePaths::from_environment(),
                    clock,
                )
            },
        )
    }

    /// Build the annual window from captured civil fields and cusp signs.
    ///
    /// Cusp completeness precedes birth and target parsing. Only an absent target
    /// invokes `local_now`; the civil anniversary, age, window and traditional
    /// ruler selection are the same for library and binding callers. Negative
    /// before/after counts clamp to zero, and current matches its window entry.
    ///
    /// # Errors
    ///
    /// Missing cusps, invalid/missing birth or target dates, a pre-birth target,
    /// failed clock services and native integer/calendar capacity propagate.
    pub fn from_input(
        subject: &ProfectionsInput,
        target_date: Option<&str>,
        years_before: i64,
        years_after: i64,
        local_now: impl FnOnce(&str) -> Result<chrono::NaiveDateTime>,
    ) -> Result<Profections> {
        for (index, sign) in subject.cusp_signs.iter().enumerate() {
            if sign.is_none() {
                return Err(KerykeionError::InvalidConfiguration(format!(
                    "Annual profections require the twelve house cusps; '{}' is missing on the subject.",
                    HOUSE_CUSP_FIELDS[index]
                )));
            }
        }
        let (birth_year, birth_month, birth_day, _) = subject.birth.resolve()?;
        let (target_year, target_month, target_day) = match target_date {
            Some(text) => {
                let (year, month, day, _) =
                    crate::foundation::time::parse_astronomical_iso_moment(text)?;
                (year, month, day)
            }
            None => {
                let now = local_now(subject.timezone.as_deref().unwrap_or(""))?;
                (now.year(), now.month() as u8, now.day() as u8)
            }
        };
        let mut age = i64::from(target_year) - i64::from(birth_year);
        if (target_month, target_day) < anniversary(target_year, birth_month, birth_day) {
            age -= 1;
        }
        if age < 0 {
            return Err(KerykeionError::InvalidDateTime(format!(
                "target_date {} precedes the birth date {} — no profection year exists yet.",
                crate::foundation::time::format_astronomical_iso_date(
                    target_year,
                    target_month,
                    target_day
                ),
                crate::foundation::time::format_astronomical_iso_date(
                    birth_year,
                    birth_month,
                    birth_day
                ),
            )));
        }
        let first_age = age
            .checked_sub(years_before.max(0))
            .ok_or_else(window_capacity)?
            .max(0);
        let end_age = age
            .checked_add(years_after.max(0))
            .and_then(|last| last.checked_add(1))
            .ok_or_else(window_capacity)?;
        let count = usize::try_from(end_age - first_age).map_err(|_| window_capacity())?;
        let mut years = Vec::new();
        years
            .try_reserve_exact(count)
            .map_err(|_| window_capacity())?;
        let mut current = None;
        for entry_age in first_age..end_age {
            let house = entry_age.rem_euclid(12) + 1;
            let sign = subject.cusp_signs[(house - 1) as usize].ok_or_else(|| {
                KerykeionError::InvalidConfiguration("profection cusp sign is missing".into())
            })?;
            let lord =
                crate::analysis::dignities::get_domicile_ruler(sign.code()).ok_or_else(|| {
                    KerykeionError::InvalidConfiguration(
                        "profection sign has no domicile ruler".into(),
                    )
                })?;
            let year = i64::from(birth_year)
                .checked_add(entry_age)
                .ok_or_else(window_capacity)?;
            let entry = ProfectionYear {
                age: entry_age,
                house,
                sign,
                lord: lord.into(),
                year_start: year_boundary(year, birth_month, birth_day)?,
                year_end: year_boundary(
                    year.checked_add(1).ok_or_else(window_capacity)?,
                    birth_month,
                    birth_day,
                )?,
            };
            if entry_age == age {
                current = Some(entry.clone());
            }
            years.push(entry);
        }
        let current = current.ok_or_else(|| {
            KerykeionError::InvalidConfiguration("profection window omits current age".into())
        })?;
        Ok(Profections { current, years })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn anniversary_cases() -> Subject {
        serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/validation/references/reference-subject-backend-comparison/natal-rome.json"
        )))
        .expect("back06 natal subject deserializes")
    }

    #[test]
    fn captured_input_reuses_the_same_window_and_lazy_clock() {
        let subject = anniversary_cases();
        let input = ProfectionsInput::from(&subject);
        let expected =
            ProfectionsFactory::from_subject(&subject, Some("2026-06-04"), 3, 4).unwrap();
        let actual = ProfectionsFactory::from_input(&input, Some("2026-06-04"), 3, 4, |_| {
            panic!("explicit profection targets never sample a clock")
        })
        .unwrap();
        assert_eq!(actual, expected);
        let calls = std::cell::Cell::new(0);
        let actual = ProfectionsFactory::from_input(&input, None, 3, 4, |timezone| {
            assert_eq!(timezone, subject.tz_str);
            calls.set(calls.get() + 1);
            Ok(chrono::NaiveDate::from_ymd_opt(2026, 6, 4)
                .unwrap()
                .and_hms_opt(12, 0, 0)
                .unwrap())
        })
        .unwrap();
        assert_eq!(calls.get(), 1);
        assert_eq!(actual, expected);
    }

    #[test]
    fn missing_cusps_precede_civil_and_target_errors() {
        let mut input = ProfectionsInput::from(&anniversary_cases());
        input.cusp_signs[0] = None;
        input.birth = crate::foundation::time::CivilBirthMoment::default();
        let error = ProfectionsFactory::from_input(&input, Some("bad"), 3, 4, |_| {
            panic!("missing cusps precede the clock")
        })
        .unwrap_err();
        assert_eq!(
            error.to_string(),
            "Annual profections require the twelve house cusps; 'first_house' is missing on the subject."
        );
    }

    #[test]
    fn native_window_capacity_errors_are_checked() {
        let subject = anniversary_cases();
        let error = ProfectionsFactory::from_subject(&subject, Some("2030-01-01"), 0, i64::MAX)
            .unwrap_err();
        assert_eq!(error.to_string(), "profection integer exceeds i64");
        assert_eq!(
            ProfectionsFactory::from_subject(&subject, Some("2030-01-01"), 0, 0)
                .unwrap()
                .years
                .len(),
            1
        );
    }

    #[test]
    fn feb29_rolls_to_march_first_in_common_years() {
        assert_eq!(anniversary(2025, 2, 29), (3, 1));
        assert_eq!(anniversary(2024, 2, 29), (2, 29));
        // Julian rule below 1 CE: century years are leap.
        assert_eq!(anniversary(0, 2, 29), (2, 29));
        assert_eq!(anniversary(100, 2, 29), (3, 1));
    }

    #[test]
    fn house_cycles_every_twelve_years() {
        let subject = anniversary_cases();
        let table = ProfectionsFactory::from_subject(&subject, Some("2030-01-01"), 0, 24).unwrap();
        for window in table.years.windows(13) {
            assert_eq!(window[0].house, window[12].house);
            assert_eq!(window[0].sign, window[12].sign);
        }
    }

    #[test]
    fn window_clamps_and_current_is_inside() {
        let subject = anniversary_cases();
        let table = ProfectionsFactory::from_subject(&subject, Some("2030-01-01"), -5, 0).unwrap();
        assert_eq!(table.years.len(), 1);
        assert_eq!(table.current, table.years[0]);
    }

    #[test]
    fn pre_birth_target_is_an_error() {
        let subject = anniversary_cases();
        let err = ProfectionsFactory::from_subject(&subject, Some("1800-01-01"), 3, 4).unwrap_err();
        assert!(matches!(err, KerykeionError::InvalidDateTime(_)));
        assert!(err.to_string().contains("precedes the birth date"));
    }

    #[test]
    fn unparseable_target_is_an_error() {
        let subject = anniversary_cases();
        assert!(ProfectionsFactory::from_subject(&subject, Some("not-a-date"), 3, 4).is_err());
    }

    #[test]
    fn bce_birth_counts_age_by_anniversary() {
        // No Python oracle exists for BCE subjects (the reference
        // ephemeris range starts in 1549), so this pins the BCE-safe
        // integer arithmetic directly: -500-03-21 to -0490-03-21 is ten
        // anniversaries, and the boundary strings keep astronomical
        // numbering. The civil JD core underneath was checked bit-exact
        // against the engine julday/revjul on CE/BCE probes.
        let mut subject = anniversary_cases();
        subject.year = -500;
        subject.month = 3;
        subject.day = 21;
        let table = ProfectionsFactory::from_subject(&subject, Some("-0490-03-21"), 0, 0).unwrap();
        assert_eq!(table.current.age, 10);
        assert_eq!(table.current.year_start, "-0490-03-21");
        assert_eq!(table.current.year_end, "-0489-03-21");
    }

    #[test]
    fn years_ring_defaults_like_pin() {
        // `ProfectionsModel` gives `years` a `default_factory=list` (probed
        // live at the pin). A document carrying only `current` validates.
        let table: Profections = serde_json::from_value(serde_json::json!({
            "current": {"age": 0, "house": 1, "sign": "Ari", "lord": "Mars",
                        "year_start": "2000-01-01", "year_end": "2001-01-01"},
        }))
        .unwrap();
        assert_eq!(table.current.age, 0);
        assert!(table.years.is_empty());
    }
}
