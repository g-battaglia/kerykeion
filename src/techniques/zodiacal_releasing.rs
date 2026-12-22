//! Zodiacal releasing: L1–L4 aphesis periods from Fortune or Spirit.
//!
//! Source at the pinned source: `kerykeion.zodiacal_releasing.factory`
//! (`ZodiacalReleasingFactory`, `_lot_degree`, `_lob_sequence`,
//! `_build_level`, `GENERAL_YEARS`, `TRADITIONAL_RULERS`,
//! `TROPICAL_YEAR_DAYS`, `DEFAULT_LIFE_CAP_YEARS`) together with the models
//! `ZRPeriodModel` and `ZodiacalReleasingModel` in
//! `kerykeion.schemas.models`. The Part of Fortune reuses
//! [`crate::analysis::dominants::part_of_fortune_degree`]; the domicile rulers come
//! from [`crate::analysis::dignities::get_domicile_ruler`].
//!
//! Periods unfold from the lot's sign in zodiacal order, each sign ruling
//! for its general years (Vettius Valens), subdividing into months, days
//! and finer levels, with the "loosing of the bond" jump applied as the
//! sequence circles back: when the sequence would return to the sign that
//! began the current revolution, it instead jumps to the opposite sign.
//! General years per sign drive every level: L1 counts them as years, L2
//! as months (years / 12), L3 a further twelfth, and so on, using the
//! tropical year of 365.2422 days (the Hellenistic convention used by
//! modern implementations — deliberately not the Julian year firdaria
//! uses).
//!
//! Peak (angular) periods are always counted 1st/4th/7th/10th from the
//! natal Lot of **Fortune**, whichever lot is being released (Valens;
//! Brennan, *Hellenistic Astrology*).
//!
//! Two source details are preserved exactly:
//!
//! - L1 fills exactly the life cap (the last period is truncated to fit),
//!   and the horizon extends to cover a far-future target date plus a
//!   ten-year margin;
//! - L1 and L2 are built in full; deeper levels only along the period that
//!   contains the target date, keeping the tree bounded. Without a target
//!   date no current path is reported and only full levels (≤ 2) exist.
//!
//! The birth anchor is the subject's naive local datetime (seconds
//! dropped, exactly like the source). BCE subjects have no platform
//! datetime and are refused, and — unlike profections/firdaria — target
//! dates go through `datetime.fromisoformat` semantics: astronomical BCE
//! years are rejected, as are timezone-aware values.
//!
//! Reference (cited by the source module):
//! `https://www.kerykeion.net/python-library/docs/v6/zodiacal_releasing_factory`
//!
//! JSON field names match the Python models exactly, including the source
//! spelling `is_loosing_the_bond`.

mod periods;

use serde::{Deserialize, Serialize};

use crate::analysis::dignities::get_domicile_ruler;
use crate::foundation::enums::Sign;
use crate::foundation::error::{KerykeionError, Result};
use crate::foundation::models::Subject;

/// General years per sign (Vettius Valens), in zodiacal order.
///
/// These drive every level: L1 counts them as years, L2 as months (years /
/// 12), L3 a further twelfth, and so on. Mirrors `GENERAL_YEARS`.
pub const GENERAL_YEARS: [u8; 12] = [15, 8, 20, 25, 19, 20, 8, 15, 12, 27, 30, 12];

/// Length of a year in days.
///
/// The tropical year matches the Hellenistic convention used by modern
/// zodiacal-releasing implementations. Mirrors `TROPICAL_YEAR_DAYS`.
pub const TROPICAL_YEAR_DAYS: f64 = 365.2422;

/// Default cap on how far the L1 timeline is built, in years of life.
///
/// Mirrors `DEFAULT_LIFE_CAP_YEARS`.
pub const DEFAULT_LIFE_CAP_YEARS: i64 = 100;

/// The lot zodiacal releasing is measured from.
///
/// Mirrors the `LotName` literal (`"fortune"` / `"spirit"`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lot {
    /// Part of Fortune.
    Fortune,
    /// Part of Spirit (mirror of Fortune around the Ascendant).
    Spirit,
}

impl Lot {
    /// Parse the source spelling, mirroring the factory's `lot` check.
    pub fn parse(value: &str) -> Result<Lot> {
        match value {
            "fortune" => Ok(Lot::Fortune),
            "spirit" => Ok(Lot::Spirit),
            _ => Err(KerykeionError::InvalidConfiguration(format!(
                "Unknown lot: {} (expected 'fortune' or 'spirit').",
                crate::foundation::utilities::python_repr_str(value)
            ))),
        }
    }

    /// Source spelling.
    pub fn as_str(self) -> &'static str {
        match self {
            Lot::Fortune => "fortune",
            Lot::Spirit => "spirit",
        }
    }
}

mod stored;
pub use stored::StoredZodiacalReleasingDocument;

/// One zodiacal-releasing period at a given level of subdivision.
///
/// Mirrors `ZRPeriodModel`: periods nest (L1 years contain L2 months, each
/// of which may contain L3 sub-periods, and so on), with deeper levels
/// populated only along the target-date path.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ZodiacalPeriod {
    /// Three-letter sign code ruling the period.
    pub sign: Sign,
    /// Traditional (domicile) ruler of the sign. Stored results retain
    /// unrestricted optional text rather than a closed planet vocabulary.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ruler: Option<String>,
    /// Recorded subdivision level (calculated 1 = years, 2 = months,
    /// 3 = days, …). Stored signed metadata is independent of the factory's
    /// level selection; model input uses checked i64 admission without clamping.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub level: i64,
    /// Start date (ISO `YYYY-MM-DD`).
    pub start: String,
    /// End date (ISO `YYYY-MM-DD`).
    pub end: String,
    /// Nominal length in years at this level (the sign's general years
    /// divided by `12 ** (level - 1)`). Stored numeric text uses the shared
    /// model-field reader; deserialization does not recalculate a duration.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub years: f64,
    /// `True` when the sign is angular from the natal Lot of Fortune
    /// (1st/4th/7th/10th from Fortune) — the peak periods.
    ///
    /// The pin defaults this arm to `False`, so an omitted key reads `false`.
    #[serde(
        default,
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub is_angular: bool,
    /// `True` when this period begins after a "loosing of the bond" jump
    /// to the opposite sign.
    ///
    /// The pin defaults this arm to `False`, so an omitted key reads `false`.
    #[serde(
        default,
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub is_loosing_the_bond: bool,
    /// Nested sub-periods one level deeper (possibly empty).
    ///
    /// The pin gives this ring a `default_factory=list`, so an omitted key
    /// reads empty.
    #[serde(default)]
    pub subperiods: Vec<ZodiacalPeriod>,
}

/// Zodiacal-releasing (aphesis) periods from a lot.
///
/// Mirrors `ZodiacalReleasingModel`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ZodiacalReleasing {
    /// Recorded lot name. Calculations select `fortune` or `spirit`; stored
    /// results retain their unrestricted string without reselecting a lot.
    pub lot: String,
    /// Sign of the lot — the first L1 period starts here.
    pub lot_sign: Sign,
    /// Absolute longitude of the lot in the subject's zodiac, in degrees.
    /// The shared model-field reader admits stored numeric input without
    /// normalizing the longitude or invoking the lot calculation.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub lot_degree: f64,
    /// The top-level (L1) periods, each with nested sub-periods.
    ///
    /// The pin gives this ring a `default_factory=list`, so an omitted key
    /// reads empty.
    #[serde(default)]
    pub periods: Vec<ZodiacalPeriod>,
    /// The chain of periods containing the target date, from L1 down to
    /// the deepest computed level (empty when no target date given).
    ///
    /// The pin gives this ring a `default_factory=list`, so an omitted key
    /// reads empty.
    #[serde(default)]
    pub current_path: Vec<ZodiacalPeriod>,
}

/// Absolute longitude of the chosen lot.
///
/// The Part of Fortune reuses the sect-sensitive helper (preferring the
/// subject's own value when present). The Part of Spirit is its mirror:
/// `Asc + Sun − Moon` by day, `Asc + Moon − Sun` by night. Returns `None`
/// when the Ascendant, Sun or Moon is unavailable (unknown birth time).
/// Mirrors `_lot_degree`.
pub fn lot_degree(subject: &Subject, lot: Lot) -> Option<f64> {
    periods::lot(subject, lot)
}

/// Traditional (domicile) ruler of a sign, for display alongside each period.
///
/// Resolved from the shared dignity tables (single source of truth),
/// mirroring `TRADITIONAL_RULERS`.
pub fn traditional_ruler(sign: Sign) -> String {
    get_domicile_ruler(sign.code())
        .expect("typed Sign always has a domicile ruler")
        .to_owned()
}

/// Captured public releasing tables. All durations are in days or nominal years;
/// sign order determines the sequence and ruler values are display metadata.
#[derive(Debug, Clone)]
pub struct ZodiacalReleasingSettings {
    /// Twelve public sign codes in sequence order.
    pub signs: Vec<Sign>,
    /// General nominal years assigned to each sign.
    pub general_years: std::collections::HashMap<Sign, f64>,
    /// Current public display rulers, including an explicit absent ruler.
    pub rulers: std::collections::HashMap<Sign, Option<String>>,
    /// Days per nominal tropical year.
    pub tropical_year_days: f64,
}
impl Default for ZodiacalReleasingSettings {
    fn default() -> Self {
        Self {
            signs: Sign::ORDERED.to_vec(),
            general_years: Sign::ORDERED
                .into_iter()
                .zip(GENERAL_YEARS.map(f64::from))
                .collect(),
            rulers: Sign::ORDERED
                .into_iter()
                .map(|sign| (sign, Some(traditional_ruler(sign))))
                .collect(),
            tropical_year_days: TROPICAL_YEAR_DAYS,
        }
    }
}
/// One calculated tree plus its exact selected positions. The position chain
/// lets language bindings retain current-path object aliases without selecting
/// periods again from day-truncated labels.
#[derive(Debug, Clone)]
pub struct ZodiacalReleasingTimeline {
    /// Ordinary serializable result, shared with the standalone Core API.
    pub model: ZodiacalReleasing,
    /// Selected child indices from L1 down to the deepest calculated level.
    pub current_indices: Vec<usize>,
}

/// Compute zodiacal releasing (aphesis) from a lot.
///
/// Periods unfold from the lot's sign in zodiacal order, each sign ruling
/// for its general years, subdividing into months, days, and finer levels,
/// with the "loosing of the bond" jump applied as the sequence circles
/// back.
///
/// # Arguments
///
/// - `subject`: the natal chart. Requires a known birth time (Ascendant,
///   Sun and Moon, or a stored Part of Fortune);
/// - `lot`: `"fortune"` or `"spirit"` (the source default is `"fortune"`);
/// - `levels`: how many subdivision levels to compute (1–4, clamped);
///   L1 and L2 are built in full, deeper levels only along the
///   target-date path (the source default is `2`);
/// - `target_date`: ISO date (`YYYY-MM-DD`) used to mark the current
///   period chain. When `None`, no current path is reported;
/// - `life_cap_years`: how far the L1 timeline extends, in years of life
///   (extended automatically to cover a far-future target plus margin;
///   the source default is `DEFAULT_LIFE_CAP_YEARS` = 100).
///   The source spells the trailing arguments as keywords with the defaults
///   above; Rust takes them positionally, so callers reproducing the Python
///   default pass them explicitly.
///
/// # Errors
///
/// [`KerykeionError::InvalidConfiguration`] for an unknown lot;
/// [`KerykeionError::InvalidDateTime`] for an unresolvable lot (missing
/// birth time), an unparseable or timezone-aware target date, or a BCE
/// subject with no platform datetime — each with the source's message
/// text preserved.
///
/// # Example
///
/// ```rust
/// use kerykeion_core::foundation::models::Subject;
/// use kerykeion_core::techniques::zodiacal_releasing::ZodiacalReleasingFactory;
/// # fn load() -> Subject { serde_json::from_str(include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/validation/references/reference-subject-backend-comparison/natal-rome.json"))).unwrap() }
///
/// let subject = load();
/// let release = ZodiacalReleasingFactory::from_subject(&subject, "fortune", 2, Some("2026-06-04"), 100).unwrap();
/// assert!(!release.periods.is_empty());
/// assert_eq!(release.current_path.len(), 2);
/// ```
pub struct ZodiacalReleasingFactory;

impl ZodiacalReleasingFactory {
    /// Build from one captured common subject and its actual civil metadata.
    ///
    /// Lot and Fortune are resolved before the shared naive birth anchor, then
    /// the explicit target is parsed through the existing ISO owner. Settings
    /// are immutable during the call. No ephemeris or timezone is acquired.
    /// Invalid lots, missing geometry/anchors and date capacity return checked
    /// errors; target awareness is refused before period construction.
    pub fn from_input(
        subject: crate::foundation::models::SubjectRef<'_>,
        birth: &crate::foundation::time::CivilBirthMoment,
        lot: &str,
        levels: i64,
        target_date: Option<&str>,
        life_cap_years: i64,
        settings: &ZodiacalReleasingSettings,
    ) -> Result<ZodiacalReleasingTimeline> {
        periods::compute_with_input(
            subject,
            birth,
            lot,
            levels,
            target_date,
            life_cap_years,
            settings,
        )
    }

    /// Build the zodiacal-releasing periods for a subject.
    pub fn from_subject(
        subject: &Subject,
        lot: &str,
        levels: i64,
        target_date: Option<&str>,
        life_cap_years: i64,
    ) -> Result<ZodiacalReleasing> {
        periods::compute(subject, lot, levels, target_date, life_cap_years)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn natal() -> Subject {
        serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/validation/references/reference-subject-backend-comparison/natal-rome.json"
        )))
        .expect("back06 natal subject deserializes")
    }

    #[test]
    fn general_years_sum_to_211() {
        assert_eq!(
            GENERAL_YEARS
                .iter()
                .map(|years| u32::from(*years))
                .sum::<u32>(),
            211
        );
    }

    #[test]
    fn unknown_lot_is_refused() {
        let err =
            ZodiacalReleasingFactory::from_subject(&natal(), "node", 2, None, 100).unwrap_err();
        assert!(err.to_string().contains("Unknown lot"));
    }

    #[test]
    fn levels_clamp_and_full_l1_l2_without_target() {
        let release =
            ZodiacalReleasingFactory::from_subject(&natal(), "fortune", 99, None, 100).unwrap();
        assert!(release.current_path.is_empty());
        assert!(!release.periods.is_empty());
        assert!(release.periods.iter().all(|period| period.level == 1));
        assert!(
            release
                .periods
                .iter()
                .all(|period| !period.subperiods.is_empty())
        );
        assert!(
            release
                .periods
                .iter()
                .flat_map(|period| &period.subperiods)
                .all(|child| child.subperiods.is_empty() && child.level == 2)
        );
    }

    #[test]
    fn target_marks_a_path_down_to_the_deepest_level() {
        let release =
            ZodiacalReleasingFactory::from_subject(&natal(), "fortune", 4, Some("2026-06-04"), 100)
                .unwrap();
        assert_eq!(release.current_path.len(), 4);
        assert_eq!(release.current_path[0].level, 1);
    }

    #[test]
    fn timezone_aware_and_bce_targets_are_refused() {
        assert!(
            ZodiacalReleasingFactory::from_subject(
                &natal(),
                "fortune",
                2,
                Some("2026-06-04T12:00:00+02:00"),
                100
            )
            .unwrap_err()
            .to_string()
            .contains("timezone-naive")
        );
        assert!(
            ZodiacalReleasingFactory::from_subject(
                &natal(),
                "fortune",
                2,
                Some("-0550-10-07"),
                100
            )
            .is_err()
        );
    }

    #[test]
    fn bce_subjects_are_refused_like_the_source() {
        // `resolve_subject_birth_datetime` builds a platform datetime, so
        // BCE subjects fail in the source; mirror the refusal. (No Python
        // oracle exists — the reference ephemeris cannot cast BCE charts.)
        let mut subject = natal();
        subject.year = -500;
        let err =
            ZodiacalReleasingFactory::from_subject(&subject, "fortune", 2, Some("2026-06-04"), 100)
                .unwrap_err();
        assert!(err.to_string().contains("birth date"));
    }

    #[test]
    fn captured_tables_and_exact_current_indices_share_the_native_tree() {
        let subject = natal();
        let mut settings = ZodiacalReleasingSettings::default();
        for years in settings.general_years.values_mut() {
            *years = 1.0;
        }
        for ruler in settings.rulers.values_mut() {
            *ruler = Some("Owned ruler".into());
        }
        settings.tropical_year_days = 360.0;
        let result = ZodiacalReleasingFactory::from_input(
            (&subject).into(),
            &crate::foundation::time::CivilBirthMoment::from(&subject),
            "fortune",
            4,
            Some("1995-06-04"),
            10,
            &settings,
        )
        .unwrap();
        assert!(result.model.periods.iter().all(|period| period.years == 1.0 && period.ruler.as_deref() == Some("Owned ruler")));
        assert!(!result.current_indices.is_empty());
        let mut periods = result.model.periods.as_slice();
        assert_eq!(
            result.current_indices.len(),
            result.model.current_path.len()
        );
        for (index, selected) in result
            .current_indices
            .iter()
            .zip(&result.model.current_path)
        {
            assert_eq!(&periods[*index], selected);
            periods = &selected.subperiods;
        }
    }

    #[test]
    fn period_and_collection_rings_default_like_pin() {
        // `ZRPeriodModel` defaults `is_angular`/`is_loosing_the_bond` to
        // `False` and `subperiods` to `[]`; `ZodiacalReleasingModel` defaults
        // `periods`/`current_path` to `[]` (all probed live at the pin).
        let period: ZodiacalPeriod = serde_json::from_value(serde_json::json!({
            "sign": "Ari", "level": 1,
            "start": "2024-01-01", "end": "2025-01-01", "years": 25.0,
        }))
        .unwrap();
        assert!(!period.is_angular && !period.is_loosing_the_bond && period.subperiods.is_empty());
        let release: ZodiacalReleasing = serde_json::from_value(serde_json::json!({
            "lot": "fortune", "lot_sign": "Leo", "lot_degree": 120.0,
        }))
        .unwrap();
        assert!(release.periods.is_empty() && release.current_path.is_empty());
    }
}
