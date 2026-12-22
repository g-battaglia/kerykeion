//! Typed wall-time selection and native UTC/LMT services.

use super::{WallTimeChoice, choose_wall_fold, longitude_mean_seconds, wall_time_error};
use crate::foundation::error::{KerykeionError, Result as CoreResult};
use chrono::{DateTime, Datelike, Duration, NaiveDateTime, Timelike, Utc};

/// One timezone reading at a wall time, in signed microseconds east of UTC.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OffsetReading {
    /// None cannot identify an aware instant and is refused during UTC projection.
    pub microseconds: Option<i64>,
    /// The native designation, including an optional synthetic LMT record.
    pub name: Option<String>,
}

/// Both fold interpretations of the same local civil fields.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WallReadings {
    /// Fold zero, before a transition.
    pub first: OffsetReading,
    /// Fold one, after a transition.
    pub second: OffsetReading,
}

/// Native projection of an instant or localized wall.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalReading {
    /// Proleptic Gregorian local fields, retaining microseconds.
    pub wall: NaiveDateTime,
    /// PEP495 fold, zero or one.
    pub fold: u8,
    /// The selected timezone offset and designation.
    pub offset: OffsetReading,
    /// Some only when the LMT rule requests a newly constructed fixed zone.
    pub fixed_seconds: Option<i64>,
    /// Kerykeion informational records produced by localization.
    pub information: Vec<String>,
}

/// Native timezone reader boundary over civil/UTC data and typed readings.
/// Implementations use host TZif or already captured fixed offsets. No Python
/// object, caller protocol or generic object interpreter enters Core.
pub trait TimezoneService {
    /// Read both fold offsets for one wall time.
    fn readings(&self, wall: NaiveDateTime) -> CoreResult<WallReadings>;
    /// Render one unambiguous UTC instant with its fold and designation.
    fn at_utc(&self, instant: DateTime<Utc>) -> CoreResult<LocalReading>;
    /// Readable public key or timezone label, for Kerykeion diagnostics.
    fn label(&self) -> &str;
}

/// Convert normalized timedelta components to signed microseconds.
/// Values outside the native duration range fail explicitly.
pub fn offset_microseconds(days: i64, seconds: i64, micros: i64) -> CoreResult<i64> {
    days.checked_mul(86_400)
        .and_then(|value| value.checked_add(seconds))
        .and_then(|value| value.checked_mul(1_000_000))
        .and_then(|value| value.checked_add(micros))
        .ok_or_else(|| {
            KerykeionError::NumericalOverflow("timezone offset exceeds native range".into())
        })
}

/// Interpret local fields with a captured UTC offset, without timezone lookup.
/// Missing offsets cannot identify an aware instant; arithmetic overflow is an
/// explicit native error rather than another timezone or a UTC substitution.
pub fn wall_to_utc(wall: NaiveDateTime, offset: Option<i64>) -> CoreResult<DateTime<Utc>> {
    let offset = offset
        .ok_or_else(|| KerykeionError::InvalidType("datetime must be timezone-aware".into()))?;
    wall.checked_sub_signed(Duration::microseconds(offset))
        .map(|value| value.and_utc())
        .ok_or_else(|| KerykeionError::NumericalOverflow("date value out of range".into()))
}

/// Project an instant through an already captured fixed-offset reading.
/// The offset is signed microseconds east of UTC; subseconds and the absolute
/// instant are unchanged. Missing offsets and calendar overflow fail explicitly.
pub fn fixed_reading(instant: DateTime<Utc>, offset: OffsetReading) -> CoreResult<LocalReading> {
    let micros = offset
        .microseconds
        .ok_or_else(|| KerykeionError::InvalidType("timezone must provide a UTC offset".into()))?;
    let wall = instant
        .naive_utc()
        .checked_add_signed(Duration::microseconds(micros))
        .ok_or_else(|| KerykeionError::NumericalOverflow("date value out of range".into()))?;
    Ok(LocalReading {
        wall,
        fold: 0,
        offset,
        fixed_seconds: None,
        information: Vec::new(),
    })
}

/// Resolve an aware wall reading to UTC through one captured timezone service.
/// Fold selects one of the two typed offsets; missing offsets/range errors are
/// retained from [`wall_to_utc`]. No additional timezone lookup is performed.
pub fn moment_to_utc(
    zone: &dyn TimezoneService,
    wall: NaiveDateTime,
    fold: u8,
) -> CoreResult<DateTime<Utc>> {
    let offsets = zone.readings(wall)?;
    wall_to_utc(
        wall,
        if fold == 0 {
            offsets.first.microseconds
        } else {
            offsets.second.microseconds
        },
    )
}

fn nonexistent_from_readings(
    zone: &dyn TimezoneService,
    wall: NaiveDateTime,
    offsets: &WallReadings,
) -> CoreResult<bool> {
    if offsets.first.microseconds == offsets.second.microseconds {
        return Ok(false);
    }
    let instant = wall_to_utc(wall, offsets.first.microseconds)?;
    Ok(zone.at_utc(instant)?.wall != wall)
}

/// Classify a forward-clock gap using the same fold-zero UTC round trip.
/// Unique readings need no conversion; native timezone failures propagate.
pub fn is_nonexistent(zone: &dyn TimezoneService, wall: NaiveDateTime) -> CoreResult<bool> {
    let offsets = zone.readings(wall)?;
    nonexistent_from_readings(zone, wall, &offsets)
}

/// Classify a repeated wall time, excluding forward-clock gaps first.
pub fn is_ambiguous(zone: &dyn TimezoneService, wall: NaiveDateTime) -> CoreResult<bool> {
    let offsets = zone.readings(wall)?;
    Ok(offsets.first.microseconds != offsets.second.microseconds
        && !nonexistent_from_readings(zone, wall, &offsets)?)
}

pub(crate) fn wall_iso(wall: NaiveDateTime) -> String {
    if wall.nanosecond() == 0 {
        wall.format("%Y-%m-%dT%H:%M:%S").to_string()
    } else {
        wall.format("%Y-%m-%dT%H:%M:%S%.6f").to_string()
    }
}

fn offset_label(offset: Option<i64>) -> String {
    let Some(offset) = offset else {
        return "None".into();
    };
    let days = offset.div_euclid(86_400_000_000);
    let seconds = offset.rem_euclid(86_400_000_000);
    let hours = seconds / 3_600_000_000;
    let minutes = seconds / 60_000_000 % 60;
    let whole = seconds / 1_000_000 % 60;
    let micros = seconds % 1_000_000;
    let mut result = if days == 0 {
        String::new()
    } else {
        format!(
            "{days} day{}, ",
            if days == 1 || days == -1 { "" } else { "s" }
        )
    };
    result.push_str(&format!("{hours}:{minutes:02}:{whole:02}"));
    if micros != 0 {
        result.push_str(&format!(".{micros:06}"));
    }
    result
}

pub(crate) fn pre_daylight_saving_notice(
    wall: NaiveDateTime,
    zone: &str,
    earlier_offset: Option<i64>,
) -> String {
    format!(
        "{} falls on a pre-1902 change of civil time in {zone}; resolved to the offset in force before it ({}).",
        wall_iso(wall),
        offset_label(earlier_offset)
    )
}

/// Localize declared civil fields, preserving fold outside transitions.
///
/// The existing offset-choice owner selects explicit DST readings. Before
/// 1902, an unspecified nonunique reading selects fold zero and produces the
/// public information message. Modern gaps/folds without a choice retain the
/// existing Kerykeion exception and diagnostic. No clock is read.
pub fn localize(
    zone: &dyn TimezoneService,
    wall: NaiveDateTime,
    fold: u8,
    is_dst: Option<bool>,
) -> CoreResult<LocalReading> {
    let offsets = zone.readings(wall)?;
    let (fold, information) = match choose_wall_fold(
        offsets.first.microseconds,
        offsets.second.microseconds,
        wall.year() < 1902,
        is_dst,
    ) {
        WallTimeChoice::Unchanged => (fold, Vec::new()),
        WallTimeChoice::Fold(fold) => (fold, Vec::new()),
        WallTimeChoice::BeforeDaylightSaving => (
            0,
            vec![pre_daylight_saving_notice(
                wall,
                zone.label(),
                offsets.first.microseconds,
            )],
        ),
        WallTimeChoice::RejectNonunique => {
            return Err(wall_time_error(
                &wall_iso(wall),
                zone.label(),
                nonexistent_from_readings(zone, wall, &offsets)?,
            ));
        }
    };
    let offset = if fold == 0 {
        offsets.first
    } else {
        offsets.second
    };
    Ok(LocalReading {
        wall,
        fold,
        offset,
        fixed_seconds: None,
        information,
    })
}

fn longitude_override(reading: &mut LocalReading, longitude: f64) -> CoreResult<()> {
    if reading.offset.name.as_deref() == Some("LMT") {
        let seconds = longitude_mean_seconds(longitude)?;
        reading.offset.microseconds = seconds.checked_mul(1_000_000);
        reading.fixed_seconds = Some(seconds);
    }
    Ok(())
}

/// Apply observer longitude only to the localized synthetic LMT designation.
/// Longitude is degrees east; the existing half-even whole-second owner is
/// reused. Named historical offsets and ordinary transition handling survive.
pub fn localize_with_lmt(
    zone: &dyn TimezoneService,
    wall: NaiveDateTime,
    fold: u8,
    longitude: f64,
    is_dst: Option<bool>,
) -> CoreResult<LocalReading> {
    let mut reading = localize(zone, wall, fold, is_dst)?;
    longitude_override(&mut reading, longitude)?;
    if reading.fixed_seconds.is_some() {
        reading.fold = fold;
    }
    Ok(reading)
}

/// Render an aware instant, using observer longitude only for synthetic LMT.
/// Microseconds are unchanged; fixed-offset projection never wraps dates or
/// changes precision. TZif/callback and native range failures propagate.
pub fn utc_with_lmt(
    zone: &dyn TimezoneService,
    instant: DateTime<Utc>,
    longitude: f64,
) -> CoreResult<LocalReading> {
    let mut reading = zone.at_utc(instant)?;
    longitude_override(&mut reading, longitude)?;
    if let Some(seconds) = reading.fixed_seconds {
        reading.wall = instant
            .naive_utc()
            .checked_add_signed(Duration::seconds(seconds))
            .ok_or_else(|| KerykeionError::NumericalOverflow("date value out of range".into()))?;
        reading.fold = 0;
    }
    Ok(reading)
}

/// Native typed UTC/LMT primitive services retained by ISO preparation.
pub trait UtcObjects {
    /// Datetime, zone, number, comparison or text in the host's private domain.
    type Item: Clone;
    /// Unchanged primitive failure.
    type Failure;
    /// Convert the original aware instant using one supplied zone.
    fn utc_convert(
        &self,
        instant: &Self::Item,
        zone: &Self::Item,
    ) -> Result<Self::Item, Self::Failure>;
    /// Read the resulting timezone designation before the comparison.
    fn utc_name(&self, local: &Self::Item) -> Result<Self::Item, Self::Failure>;
    /// Construct a comparison text primitive.
    fn utc_text(&self, text: &str) -> Self::Item;
    /// Preserve the raw distinct inequality result.
    fn utc_ne(&self, first: &Self::Item, second: &Self::Item) -> Result<Self::Item, Self::Failure>;
    /// Truth-test that raw result exactly once.
    fn utc_truth(&self, value: &Self::Item) -> Result<bool, Self::Failure>;
    /// Divide an east-positive longitude through the host primitive.
    fn utc_divide(&self, value: &Self::Item, divisor: i32) -> Result<Self::Item, Self::Failure>;
    /// Multiply the intermediate hours through the host primitive.
    fn utc_multiply(&self, value: &Self::Item, factor: i32) -> Result<Self::Item, Self::Failure>;
    /// Round signed seconds to a whole host integer using half-even ties.
    fn utc_round(&self, value: &Self::Item) -> Result<Self::Item, Self::Failure>;
    /// Construct a checked fixed-offset zone from those seconds.
    fn utc_fixed(&self, seconds: &Self::Item) -> Result<Self::Item, Self::Failure>;
}

/// Form the existing longitude-LMT offset through native typed primitives.
pub fn longitude_zone_objects<P: UtcObjects>(
    p: &P,
    longitude: &P::Item,
) -> Result<P::Item, P::Failure> {
    let hours = p.utc_divide(longitude, 15)?;
    let seconds = p.utc_multiply(&hours, 3600)?;
    p.utc_fixed(&p.utc_round(&seconds)?)
}

/// Typed localization/attachment services shared by native ISO preparation.
pub trait WallLmtObjects: UtcObjects {
    /// Localize the original naive wall through the current selected service.
    fn wall_localize(
        &self,
        wall: &Self::Item,
        zone: &Self::Item,
        flag: &Self::Item,
    ) -> Result<Self::Item, Self::Failure>;
    /// Attach a checked fixed zone without converting/re-localizing the wall.
    fn wall_attach(
        &self,
        wall: &Self::Item,
        zone: &Self::Item,
    ) -> Result<Self::Item, Self::Failure>;
}

/// Localize and replace only a synthetic LMT reading through the typed service.
pub fn localize_with_lmt_objects<P: WallLmtObjects>(
    p: &P,
    wall: &P::Item,
    zone: &P::Item,
    longitude: &P::Item,
    flag: &P::Item,
) -> Result<P::Item, P::Failure> {
    let localized = p.wall_localize(wall, zone, flag)?;
    if p.utc_truth(&p.utc_ne(&p.utc_name(&localized)?, &p.utc_text("LMT"))?)? {
        return Ok(localized);
    }
    p.wall_attach(wall, &longitude_zone_objects(p, longitude)?)
}

/// Render UTC and replace only a synthetic LMT reading through the typed service.
pub fn utc_with_lmt_objects<P: UtcObjects>(
    p: &P,
    instant: &P::Item,
    zone: &P::Item,
    longitude: &P::Item,
) -> Result<P::Item, P::Failure> {
    let local = p.utc_convert(instant, zone)?;
    if p.utc_truth(&p.utc_ne(&p.utc_name(&local)?, &p.utc_text("LMT"))?)? {
        return Ok(local);
    }
    p.utc_convert(instant, &longitude_zone_objects(p, longitude)?)
}

#[cfg(test)]
mod typed_tests {
    use super::*;
    use chrono::NaiveDate;

    struct Zone {
        first: i64,
        second: i64,
        name: &'static str,
        back: NaiveDateTime,
    }

    impl TimezoneService for Zone {
        fn readings(&self, _: NaiveDateTime) -> CoreResult<WallReadings> {
            let read = |value| OffsetReading {
                microseconds: Some(value),
                name: Some(self.name.into()),
            };
            Ok(WallReadings {
                first: read(self.first),
                second: read(self.second),
            })
        }
        fn at_utc(&self, _: DateTime<Utc>) -> CoreResult<LocalReading> {
            Ok(LocalReading {
                wall: self.back,
                fold: 1,
                offset: OffsetReading {
                    microseconds: Some(self.second),
                    name: Some(self.name.into()),
                },
                fixed_seconds: None,
                information: Vec::new(),
            })
        }
        fn label(&self) -> &str {
            "Scope/Zone"
        }
    }

    fn wall(year: i32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(year, 10, 25)
            .unwrap()
            .and_hms_micro_opt(2, 30, 0, 123456)
            .unwrap()
    }

    #[test]
    fn explicit_readings_and_unchanged_fold_keep_microsecond_fields() {
        let wall = wall(2026);
        let mut zone = Zone {
            first: 7_200_000_000,
            second: 3_600_000_000,
            name: "CEST",
            back: wall,
        };
        assert_eq!(localize(&zone, wall, 1, Some(true)).unwrap().fold, 0);
        assert_eq!(localize(&zone, wall, 0, Some(false)).unwrap().fold, 1);
        zone.second = zone.first;
        let result = localize(&zone, wall, 1, None).unwrap();
        assert_eq!((result.wall, result.fold), (wall, 1));
        assert!(result.information.is_empty());
    }

    #[test]
    fn modern_gap_and_fold_keep_kerykeion_errors() {
        let wall = wall(2026);
        let mut zone = Zone {
            first: 7_200_000_000,
            second: 3_600_000_000,
            name: "CET",
            back: wall,
        };
        assert!(is_ambiguous(&zone, wall).unwrap());
        assert!(!is_nonexistent(&zone, wall).unwrap());
        assert!(matches!(
            localize(&zone, wall, 0, None),
            Err(KerykeionError::AmbiguousWallTime(_))
        ));
        zone.back = wall + Duration::hours(1);
        assert!(is_nonexistent(&zone, wall).unwrap());
        assert!(!is_ambiguous(&zone, wall).unwrap());
        assert!(matches!(
            localize(&zone, wall, 0, None),
            Err(KerykeionError::NonexistentWallTime(_))
        ));
    }

    #[test]
    fn historical_message_names_the_selected_offset_and_wall() {
        let wall = wall(1890);
        let zone = Zone {
            first: -1_000_000,
            second: 0,
            name: "LMT",
            back: wall,
        };
        let result = localize(&zone, wall, 1, None).unwrap();
        assert_eq!(result.fold, 0);
        assert_eq!(
            result.information,
            [
                "1890-10-25T02:30:00.123456 falls on a pre-1902 change of civil time in Scope/Zone; resolved to the offset in force before it (-1 day, 23:59:59)."
            ]
        );
    }

    #[test]
    fn longitude_changes_only_synthetic_lmt_and_keeps_initial_wall_fold() {
        let wall = wall(1800);
        let mut zone = Zone {
            first: 100_000_000,
            second: 100_000_000,
            name: "RMT",
            back: wall,
        };
        let named = localize_with_lmt(&zone, wall, 1, 12.5, None).unwrap();
        assert_eq!(named.fixed_seconds, None);
        zone.name = "LMT";
        let lmt = localize_with_lmt(&zone, wall, 1, 12.5, None).unwrap();
        assert_eq!(lmt.fixed_seconds, Some(3000));
        assert_eq!((lmt.wall, lmt.fold), (wall, 1));
    }
}
