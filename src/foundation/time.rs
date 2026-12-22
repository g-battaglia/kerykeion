//! Civil-time resolution: timezones, DST policy, Julian Days, BCE.
//!
//! Sources at the pinned source: `AstrologicalSubjectFactory`
//! (`_calculate_time_conversions`, `_calculate_time_conversions_bce`,
//! `_pre_1ce_utc_exception`, `_calculate_day_of_week`) and the shared
//! helpers of `kerykeion.utilities.core` (`safe_timezone`, `localize_naive`,
//! `localize_naive_with_longitude_lmt`, `format_ancient_iso`).
//!
//! Legacy helpers returning `chrono_tz::Tz` use its bundled IANA database.
//! Default birth constructors, pure `resolve_moment` and sample grids retain
//! host TZif through the shared host-timezone services, honoring `PYTHONTZPATH`
//! without an embedded fallback. Other legacy typed consumers remain separate.
//! The DST contract is the UTC offset, not the season: `is_dst = true`
//! selects the LARGER offset, `false` the SMALLER, `None` raises rather than
//! guessing — except below 1902-01-01, where daylight saving did not exist
//! and the wall time resolves to the offset in force before the change.
//!
//! Calendar asymmetry (preserved from the source): years >= 1 use the
//! proleptic Gregorian calendar; years < 1 (astronomical numbering, 0 = 1
//! BCE) use the Julian calendar with the input read as Local Mean Time
//! (longitude-derived offset, whole-second resolution).

/// Plain stored datetime values and the shared scalar parser boundary.
mod model_datetime;
pub use model_datetime::ModelDateTime;
pub(crate) use model_datetime::deserialize_aware as deserialize_aware_model_datetime;
pub(crate) use model_datetime::{
    admit_aware_json as admit_aware_model_datetime_json, temporal_parse_detail,
};

use chrono::{
    DateTime, FixedOffset, LocalResult, NaiveDate, NaiveDateTime, NaiveTime, Offset, TimeZone, Utc,
};
use chrono_tz::Tz;

use crate::foundation::angles::{WEEKDAY_NAMES, julian_day_from_utc, julian_day_julian_calendar};
use crate::foundation::error::{KerykeionError, Result};

/// Shared birth-helper branch, conversion and provider policy.
pub mod birth_conversion;

/// Shared bounded ISO parse/naive-UTC policy for typed and live callers.
pub mod iso_preparation;

/// Shared bounded local conversion and offset preparation policy.
pub mod iso_local;

/// Shared timezone-constructor error policy over existing resolver primitives.
pub mod timezone_admission;

/// Instant below which a non-unique wall time is resolved, never rejected.
///
/// Daylight saving did not exist before this horizon; earlier transitions
/// are 19th-century adoptions of mean/standard time, which no `is_dst`
/// question can meaningfully select between.
const PRE_DAYLIGHT_SAVING_HORIZON: NaiveDateTime = NaiveDateTime::new(
    NaiveDate::from_ymd_opt(1902, 1, 1).unwrap(),
    NaiveTime::from_hms_opt(0, 0, 0).unwrap(),
);

/// Resolve an IANA timezone key, raising [`KerykeionError::UnknownTimezone`]
/// for unknown, empty or unreadable keys.
pub fn resolve_timezone(tz_str: &str) -> Result<Tz> {
    timezone_admission::native(tz_str)
}

/// A resolved civil moment: ISO strings and Julian Day (UT).
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedMoment {
    /// Local datetime in ISO 8601 format (with offset).
    pub local_iso: String,
    /// UTC datetime in ISO 8601 format.
    pub utc_iso: String,
    /// Julian Day (UT).
    pub julian_day: f64,
}

/// Validate civil date/time components in `datetime(...)` order, returning
/// the interpreter-style detail (`None` when valid).
///
/// Uses the existing native timing constructors' CPython 3.14 message profile.
/// No interpreter version is inferred and no alternate calendar is parsed.
/// Tails reproduce the probed CPython constructor texts (`year must be in
/// 1..9999, not 0`, `day 30 must be in range 1..28 for month 2 in year
/// 2026`, ...), verified against the reference interpreter.
pub fn source_civil_component_error(
    year: i32,
    month: i32,
    day: i32,
    hour: i32,
    minute: i32,
    second: i32,
) -> Option<String> {
    source_civil_component_failure(year, month, day, hour, minute, second)
        .map(|detail| detail.to_string())
}

/// Retain the first civil validation failure before diagnostic formatting.
/// Validation order and the Gregorian leap rule match the existing constructor
/// helper; month bounds are computed once and travel with an invalid day.
pub(crate) fn source_civil_component_failure(
    year: i32,
    month: i32,
    day: i32,
    hour: i32,
    minute: i32,
    second: i32,
) -> Option<crate::foundation::error::CivilComponentError> {
    use crate::foundation::error::CivilComponentError;
    if !(1..=9999).contains(&year) {
        return Some(CivilComponentError::Year { value: year });
    }
    if !(1..=12).contains(&month) {
        return Some(CivilComponentError::Month { value: month });
    }
    let leap = civil_leap_year(year);
    let dim = match month as u8 {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        _ => 28,
    };
    debug_assert_eq!(dim, civil_days_in_month(year, month as u8));
    if day < 1 || day > dim as i32 {
        return Some(CivilComponentError::Day {
            year,
            month,
            value: day,
            maximum: dim,
        });
    }
    if !(0..=23).contains(&hour) {
        return Some(CivilComponentError::Hour { value: hour });
    }
    if !(0..=59).contains(&minute) {
        return Some(CivilComponentError::Minute { value: minute });
    }
    if !(0..=59).contains(&second) {
        return Some(CivilComponentError::Second { value: second });
    }
    None
}

/// Validate civil date/time components for years >= 1.
///
/// Mirrors the source `datetime(...)` construction wrapped as
/// `KerykeionException`: out-of-range components (month 13, February 30,
/// hour 25, ...) and non-representable values fail here with the library
/// error, never a raw calendar panic.
pub fn validate_civil_components(
    year: i32,
    month: u8,
    day: u8,
    hour: u8,
    minute: u8,
    second: u8,
) -> Result<NaiveDateTime> {
    if year < 1 {
        return Err(KerykeionError::InvalidDateTime(format!(
            "year {year} is below 1; BCE dates use astronomical numbering through the BCE path"
        )));
    }
    let date = NaiveDate::from_ymd_opt(year, month as u32, day as u32);
    let time = NaiveTime::from_hms_opt(hour as u32, minute as u32, second as u32);
    match (date, time) {
        (Some(d), Some(t)) => Ok(NaiveDateTime::new(d, t)),
        _ => Err(KerykeionError::InvalidDateTime(format!(
            "month={month}, day={day}, hour={hour}, minute={minute}, seconds={second}. Check year/month/day/hour/minute/seconds are within valid ranges."
        ))),
    }
}

/// Resolve a naive wall time in `tz` to a UTC instant under the DST policy.
///
/// * Offsets agree → the unique reading.
/// * `is_dst = None` below 1902-01-01 → the offset in force before the change.
/// * `is_dst = None` otherwise → [`KerykeionError::AmbiguousWallTime`] for a
///   repeated wall time, [`KerykeionError::NonexistentWallTime`] for a gap.
/// * `is_dst = Some(_)` → the larger (`true`) or smaller (`false`) offset,
///   resolving both folds and gaps.
///
/// A synthetic opening `LMT` record is replaced by local mean time at the
/// observer's own `longitude` (15°/hour, whole-second resolution); named
/// historical records (RMT, BMT, ...) stay authoritative.
///
/// No LMT substitution applies on the spring-forward gap path: gap edges only
/// exist next to a transition, and transitions postdate the synthetic LMT
/// span (which contains none), so the combination is unreachable.
pub fn localize_wall_time(
    naive: NaiveDateTime,
    tz: Tz,
    longitude: f64,
    is_dst: Option<bool>,
) -> Result<DateTime<FixedOffset>> {
    match tz.from_local_datetime(&naive) {
        LocalResult::Single(dt) => Ok(apply_longitude_lmt(naive, dt, longitude)),
        LocalResult::Ambiguous(first, second) => {
            resolve_ambiguous(naive, tz, first, second, longitude, is_dst)
        }
        LocalResult::None => resolve_gap(naive, tz, longitude, is_dst),
    }
}

fn offset_seconds(dt: &DateTime<Tz>) -> i32 {
    dt.offset().fix().local_minus_utc()
}

/// Replace only the synthetic opening LMT record with longitude mean time.
///
/// Longitude is east-positive degrees; 15 degrees correspond to one hour.
/// Round `longitude / 15 * 3600` to whole seconds, with exact half ties
/// choosing the even integer. Named historical offsets remain authoritative.
fn apply_longitude_lmt(
    naive: NaiveDateTime,
    dt: DateTime<Tz>,
    longitude: f64,
) -> DateTime<FixedOffset> {
    if dt.format("%Z").to_string() == "LMT" {
        let seconds = (longitude / 15.0 * 3600.0).round_ties_even() as i32;
        let offset = FixedOffset::east_opt(seconds).unwrap_or(Utc.fix());
        naive
            .and_local_timezone(offset)
            .single()
            .unwrap_or(DateTime::from_naive_utc_and_offset(naive, offset))
    } else {
        dt.fixed_offset()
    }
}

fn resolve_ambiguous(
    naive: NaiveDateTime,
    tz: Tz,
    first: DateTime<Tz>,
    second: DateTime<Tz>,
    longitude: f64,
    is_dst: Option<bool>,
) -> Result<DateTime<FixedOffset>> {
    let off_first = offset_seconds(&first);
    let off_second = offset_seconds(&second);
    if off_first == off_second {
        return Ok(apply_longitude_lmt(naive, first, longitude));
    }
    match is_dst {
        None if naive < PRE_DAYLIGHT_SAVING_HORIZON => {
            Ok(apply_longitude_lmt(naive, first, longitude))
        }
        None => Err(KerykeionError::AmbiguousWallTime(format!(
            "The wall time {} occurred twice in {}: the zone's clocks moved back across it, either for daylight saving or for a change of standard time. Please specify is_dst=True for the earlier reading (the larger UTC offset) or is_dst=False for the later one (the smaller).",
            naive.format("%Y-%m-%dT%H:%M:%S"),
            tz.name(),
        ))),
        Some(want_larger) => {
            let pick_first = if want_larger {
                off_first >= off_second
            } else {
                off_first < off_second
            };
            Ok(apply_longitude_lmt(
                naive,
                if pick_first { first } else { second },
                longitude,
            ))
        }
    }
}

/// Offsets just outside a spring-forward gap, by probing both directions.
///
/// Returns `(pre_transition_offset_s, post_transition_offset_s)`.
fn gap_edge_offsets(naive: NaiveDateTime, tz: Tz) -> (i32, i32) {
    fn probe(naive: NaiveDateTime, tz: Tz, forward: bool) -> Option<i32> {
        let step = chrono::Duration::minutes(30);
        let mut cursor = naive;
        for _ in 0..96 {
            cursor = if forward {
                cursor + step
            } else {
                cursor - step
            };
            match tz.from_local_datetime(&cursor) {
                LocalResult::Single(dt) => return Some(offset_seconds(&dt)),
                LocalResult::Ambiguous(first, _) => return Some(offset_seconds(&first)),
                LocalResult::None => continue,
            }
        }
        None
    }
    // Fall back to the zone's current offset rather than failing: the probe
    // only misses for pathologically long gaps.
    let fallback = tz
        .from_utc_datetime(&Utc::now().naive_utc())
        .offset()
        .fix()
        .local_minus_utc();
    let pre = probe(naive, tz, false).unwrap_or(fallback);
    let post = probe(naive, tz, true).unwrap_or(pre);
    (pre, post)
}

fn fixed_at(naive: NaiveDateTime, offset_s: i32) -> DateTime<FixedOffset> {
    let offset = FixedOffset::east_opt(offset_s).unwrap_or(Utc.fix());
    naive
        .and_local_timezone(offset)
        .single()
        .unwrap_or(DateTime::from_naive_utc_and_offset(naive, offset))
}

fn resolve_gap(
    naive: NaiveDateTime,
    tz: Tz,
    _longitude: f64,
    is_dst: Option<bool>,
) -> Result<DateTime<FixedOffset>> {
    let (pre, post) = gap_edge_offsets(naive, tz);
    match is_dst {
        None if naive < PRE_DAYLIGHT_SAVING_HORIZON => Ok(fixed_at(naive, pre)),
        None => Err(KerykeionError::NonexistentWallTime(format!(
            "The wall time {} never occurred in {}: the zone's clocks jumped forward across it, either for daylight saving or for a change of standard time. Please specify a valid time, or pass is_dst to choose a reading.",
            naive.format("%Y-%m-%dT%H:%M:%S"),
            tz.name(),
        ))),
        Some(want_larger) => Ok(fixed_at(
            naive,
            if want_larger {
                pre.max(post)
            } else {
                pre.min(post)
            },
        )),
    }
}

/// Format whole-second civil fields and an exact fixed offset as ISO 8601.
///
/// A minute-aligned offset uses `+HH:MM`; otherwise append its seconds as
/// `+HH:MM:SS` (east positive, west negative). UTC uses `+00:00`. Do not
/// round the offset: historical records and longitude-derived mean time
/// must describe the same instant as the resolved UTC datetime.
fn format_local_iso(local: &DateTime<FixedOffset>) -> String {
    let seconds = local.offset().local_minus_utc();
    let sign = if seconds < 0 { '-' } else { '+' };
    let magnitude = seconds.unsigned_abs();
    let hours = magnitude / 3600;
    let minutes = (magnitude % 3600) / 60;
    let remainder = magnitude % 60;
    let mut iso = format!(
        "{}{sign}{hours:02}:{minutes:02}",
        local.format("%Y-%m-%dT%H:%M:%S"),
    );
    if remainder != 0 {
        use std::fmt::Write;
        write!(&mut iso, ":{remainder:02}").expect("writing to a String cannot fail");
    }
    iso
}

/// Resolve a modern (year >= 1) birth moment to ISO strings and Julian Day.
///
/// `components` are `(year, month, day, hour, minute, second)` in local wall
/// time; `longitude` is east-positive degrees. The local ISO suffix keeps
/// the exact whole-second UTC offset (`+HH:MM` or `+HH:MM:SS`), including
/// historical named records and longitude-derived mean time. UTC uses
/// `+00:00`; its Julian Day is UT under the proleptic Gregorian calendar.
/// Civil components are validated before reading standalone host paths; one
/// selected TZif is retained through localization. PYTHONTZPATH/default host
/// order applies without a second lookup, embedded fallback, clock or backend.
///
/// # Errors
///
/// Invalid civil components fail before timezone effects. Missing/invalid keys
/// retain UnknownTimezone; selected IO/TZif failures use the existing lossy
/// compatibility error projection. Non-unique wall times follow the shared
/// explicit `is_dst` birth policy. A UTC instant below year 1 is rejected;
/// the legacy upper chrono domain is unchanged. Use [`resolve_moment_bce`] for BCE.
/// This low-level helper does not add the timing factories' application wrapper.
///
/// ```rust
/// use kerykeion_core::foundation::time::resolve_moment;
/// let moment = resolve_moment((1800, 1, 1, 12, 0, 0), "Europe/Rome", 12.5, None)?;
/// assert_eq!(moment.local_iso, "1800-01-01T12:00:00+00:50");
/// assert_eq!(moment.utc_iso, "1800-01-01T11:10:00+00:00");
/// # Ok::<(), kerykeion_core::foundation::error::KerykeionError>(())
/// ```
pub fn resolve_moment(
    components: (i32, u8, u8, u8, u8, u8),
    tz_str: &str,
    longitude: f64,
    is_dst: Option<bool>,
) -> Result<ResolvedMoment> {
    resolve_moment_using(components, tz_str, longitude, is_dst, |key| {
        moment_host_zone(
            &crate::foundation::host_timezone::HostTimezonePaths::from_environment(),
            key,
        )
    })
    .map_err(moment_host_error)
}

/// Resolve a low-level typed key while retaining the original checked cause.
/// Paths are selected lazily after civil validation; selected failures never
/// select a later database and no factory application wrapper is added.
fn moment_host_zone(
    paths: &crate::foundation::host_timezone::HostTimezonePaths,
    key: &str,
) -> std::result::Result<
    std::sync::Arc<crate::foundation::host_timezone::HostTimezone>,
    iso_local::HostPreparationError,
> {
    paths
        .resolve(key)
        .map(std::sync::Arc::new)
        .map_err(|cause| iso_local::HostPreparationError::Lookup {
            key: key.to_owned(),
            cause,
        })
}

/// Consume the checked failure only at the existing public Result boundary.
/// Missing/invalid keys retain the legacy UnknownTimezone variant; other
/// selected data/IO failures use the existing lossy compatibility projection.
/// No exception class is inferred from text or changed into a factory wrapper.
fn moment_host_error(error: iso_local::HostPreparationError) -> KerykeionError {
    match error {
        iso_local::HostPreparationError::Lookup {
            key,
            cause:
                crate::foundation::host_timezone::HostTimezoneError::NotFound(_)
                | crate::foundation::host_timezone::HostTimezoneError::InvalidKey(_),
        } => KerykeionError::UnknownTimezone(key),
        error => error.into_kerykeion_error(),
    }
}

/// Resolve a CE moment with one lazy retained host timezone.
/// Components are validated before the resolver runs. Shared host wall/LMT
/// localization owns offsets, explicit DST choice and nonunique errors; the
/// existing CE finisher preserves exact seconds, ISO strings and UT Julian Day
/// with its legacy lower-bound-only UTC guard. No clock, duplicate localization,
/// file reopen or application wrapper is introduced. Checked key/IO/data causes
/// stay owned until the public compatibility projection consumes the result.
fn resolve_moment_using(
    components: (i32, u8, u8, u8, u8, u8),
    tz_str: &str,
    longitude: f64,
    is_dst: Option<bool>,
    resolve: impl FnOnce(
        &str,
    ) -> std::result::Result<
        std::sync::Arc<crate::foundation::host_timezone::HostTimezone>,
        iso_local::HostPreparationError,
    >,
) -> std::result::Result<ResolvedMoment, iso_local::HostPreparationError> {
    let (year, month, day, hour, minute, second) = components;
    let naive = validate_civil_components(year, month, day, hour, minute, second)
        .map_err(iso_local::HostPreparationError::Conversion)?;
    let zone = resolve(tz_str)?;
    let local = iso_local::host_wall_resolved(naive, zone, longitude, is_dst)?;
    birth_conversion::native_ce(local.datetime, false)
        .map_err(iso_local::HostPreparationError::Conversion)
}

use chrono::{Datelike, Timelike};

/// Parse an ISO-8601 UTC timestamp the way `from_iso_utc_time` does.
///
/// Mirrors `datetime.fromisoformat(iso_utc_time.replace("Z", "+00:00"))`:
/// the `Z` replacement applies blindly (like `str.replace`), lowercase `z`
/// is refused, and offset-less shapes read as UTC with a date-only value
/// meaning midnight. Extended/basic civil and ISO-week dates (an omitted
/// weekday means Monday), basic times, comma fractions, basic numeric offsets
/// (`+HHMM`, `+HH`) and exactly one Unicode scalar separator use the existing
/// display parser and its standalone [`IsoDisplayProfile::Python312`] baseline.
/// Historical offset seconds and fractions use that same profile: partial-unit
/// fractions are accepted and an all-zero whole offset ignores its fraction.
/// The signed microsecond offset is subtracted with checked UTC projection;
/// subsecond precision truncates to six digits without rounding.
///
/// Civil and resulting UTC years must be in 1..=9999; leap seconds are refused.
/// The separate ancient display policy is not used for UTC construction.
/// This is bounded grammar coverage, not complete `fromisoformat` equivalence:
/// ordinal dates, non-scalar Unicode and broader unproved parser shapes remain
/// unproved and retain their parity obligations. Live bindings retain their
/// current-runtime primitive.
///
/// # Errors
///
/// [`KerykeionError::InvalidConfiguration`] carrying the pin's
/// `Invalid ISO UTC timestamp {value!r}: ... Expected an ISO 8601 datetime
/// such as '2023-06-15T14:30:00Z'.` shape. The value renders with Python
/// `repr` quoting and retains the original spelling. Lexical, offset and
/// ordinary constructor details use Python 3.12 texts and
/// priority. UTC projection capacity retains this entry's existing wrapper;
/// callers needing the original conversion stage use [`parse_iso_utc_fields`].
///
/// ```rust
/// use kerykeion_core::foundation::time::parse_iso_utc_moment;
/// let utc = parse_iso_utc_moment("2023-06-15T14:30:00Z")?;
/// assert_eq!(utc.to_string(), "2023-06-15 14:30:00 UTC");
/// let naive = parse_iso_utc_moment("2023-06-15T14:30:00")?;
/// assert_eq!(naive, utc);
/// assert_eq!(parse_iso_utc_moment("2023W244T143000,000000Z")?, utc);
/// let fractional = parse_iso_utc_moment("2023-06-15T14:30:12+01:30:15.125")?;
/// assert_eq!(fractional.to_string(), "2023-06-15 12:59:56.875 UTC");
/// assert!(parse_iso_utc_moment("2023-06-15T14:30:00z").is_err());
/// assert!(parse_iso_utc_moment("not-a-date").is_err());
/// # Ok::<(), kerykeion_core::foundation::error::KerykeionError>(())
/// ```
pub fn parse_iso_utc_moment(value: &str) -> Result<DateTime<Utc>> {
    iso_preparation::native(value)
}

/// Parse and assume UTC without projecting an aware timestamp to a UTC civil date.
///
/// Uses the same standalone Python 3.12 parser, blind `Z` replacement and
/// original-input error wrapper as [`parse_iso_utc_moment`]. Naive input gains
/// an explicit zero offset. Aware input retains its local Gregorian civil fields
/// and east-positive microsecond offset, so callers can resolve location and
/// timezone before checked UTC/local conversion. No timezone or backend is read.
///
/// # Errors
/// Invalid lexical, timezone, date or clock fields return
/// [`KerykeionError::ApplicationWithCause`] with the shared Source-style timestamp
/// message and an explicit ValueError cause retaining the primitive detail.
/// Capacity of a later UTC/local conversion belongs to that conversion stage,
/// not to this parser.
pub fn parse_iso_utc_fields(value: &str) -> Result<IsoDisplayMoment> {
    iso_preparation::native_fields(value)
}

/// Reuse the established standalone datetime profile before UTC preparation.
///
/// The display parser owns civil validation, lexical normalization and offset
/// fractions under the existing Python 3.12 standalone baseline. Aware values
/// use its checked microsecond UTC projection; naive values retain their marker
/// until the shared preparation policy attaches UTC. Invalid parsing/projection
/// returns to the unchanged original-input application error wrapper.
fn parse_iso_native(value: &str) -> IsoParseResult<iso_preparation::NativeMoment> {
    use iso_preparation::NativeMoment;
    let parsed = parse_iso_display_diagnostic(value, IsoDisplayProfile::Python312)?;
    match parsed.offset_microseconds {
        Some(_) => Ok(NativeMoment::Aware(iso_microseconds(
            parsed
                .naive_utc()
                .map_err(|error| (error, IsoParseDiagnostic::Unclassified))?
                .and_utc(),
        ))),
        None => Ok(NativeMoment::Naive(iso_microseconds(parsed.civil))),
    }
}

/// Primitive parser failures produced in lexical/timezone/date/clock order.
/// Component values come from the one field extraction; no failed string is
/// rescanned and no current-runtime message profile is inferred.
#[derive(Clone, Copy, Debug)]
enum IsoParseDiagnostic {
    Syntax,
    Year(i32),
    Month,
    Day,
    Hour,
    Minute,
    Second,
    Offset(i64),
    Civil(crate::foundation::error::CivilComponentError),
    Unclassified,
    /// An ISO end-of-day hour has nonzero minute, second or microsecond.
    EndOfDay,
}

/// Retain both the existing parser failure and its bounded diagnostic category.
type IsoParseResult<T> = std::result::Result<T, (KerykeionError, IsoParseDiagnostic)>;

// ISO lexical primitive adapted from CPython 3.12.13, Modules/_datetimemodule.c
// SHA256 cd11d1f38e9e637c7404c98ff45e355053b7f7e8251015d58a4c1f17e6d5f8a8.
// Original complete grants: assets/licenses/CPython-3.12.13-LICENSE.txt.

/// Raw ASCII clock fields, before datetime or timezone range checks.
/// Field count/fraction presence retain the established offset profiles.
#[derive(Clone, Copy, Default)]
struct IsoClockFields {
    fields: [u32; 3],
    microsecond: u32,
    count: usize,
    fraction: bool,
}

/// One lexical result shared by UTC construction, display and strict helpers.
/// Calendar fields are deliberately unvalidated until timezone construction;
/// week-date conversion itself remains part of ISO lexical admission.
struct RawIsoFields {
    date: (i32, u32, u32),
    clock: IsoClockFields,
    offset: Option<(i64, IsoClockFields)>,
}

/// Read exactly `count` ASCII digits at the current lexical cursor.
/// Missing/non-digit fields fail syntax; no component range is checked here.
fn iso_digits(
    bytes: &[u8],
    at: &mut usize,
    count: usize,
) -> std::result::Result<u32, IsoParseDiagnostic> {
    let digits = bytes
        .get(*at..*at + count)
        .ok_or(IsoParseDiagnostic::Syntax)?;
    if !digits.iter().all(u8::is_ascii_digit) {
        return Err(IsoParseDiagnostic::Syntax);
    }
    *at += count;
    Ok(digits
        .iter()
        .fold(0, |value, byte| value * 10 + u32::from(byte - b'0')))
}

/// Locate the Source date/time boundary, including ambiguous basic week forms.
/// The date prefix is ASCII; the eventual separator is one Unicode scalar.
fn iso_separator(bytes: &[u8]) -> std::result::Result<usize, IsoParseDiagnostic> {
    let len = bytes.len();
    if len < 7 {
        return Err(IsoParseDiagnostic::Syntax);
    }
    if len == 7 {
        return Ok(7);
    }
    if bytes[4] == b'-' {
        if bytes[5] != b'W' {
            return Ok(10);
        }
        if len < 8 {
            return Err(IsoParseDiagnostic::Syntax);
        }
        if len > 8 && bytes[8] == b'-' {
            if len == 9 {
                return Err(IsoParseDiagnostic::Syntax);
            }
            return Ok(if len > 10 && bytes[10].is_ascii_digit() {
                8
            } else {
                10
            });
        }
        return Ok(8);
    }
    if bytes[4] == b'W' {
        let mut at = 7;
        while at < len && bytes[at].is_ascii_digit() {
            at += 1;
        }
        return Ok(if at < 9 {
            at
        } else if at % 2 == 0 {
            7
        } else {
            8
        });
    }
    Ok(8)
}

/// Decode the single date prefix without calendar validation for plain dates.
/// ISO week ranges/conversion use chrono's existing checked primitive; invalid
/// week syntax precedes any later timezone/component error.
fn iso_date_fields(
    text: &str,
) -> std::result::Result<((i32, u32, u32), usize), IsoParseDiagnostic> {
    let end = iso_separator(text.as_bytes())?;
    let bytes = text
        .get(..end)
        .ok_or(IsoParseDiagnostic::Syntax)?
        .as_bytes();
    let mut at = 0;
    let year = iso_digits(bytes, &mut at, 4)? as i32;
    let separated = bytes.get(at) == Some(&b'-');
    at += usize::from(separated);
    if bytes.get(at) == Some(&b'W') {
        at += 1;
        let week = iso_digits(bytes, &mut at, 2)?;
        let day = if at < end {
            if separated {
                if bytes.get(at) != Some(&b'-') {
                    return Err(IsoParseDiagnostic::Syntax);
                }
                at += 1;
            }
            iso_digits(bytes, &mut at, 1)?
        } else {
            1
        };
        if !(1..=9999).contains(&year) || !(1..=7).contains(&day) {
            return Err(IsoParseDiagnostic::Syntax);
        }
        let weekday = [
            chrono::Weekday::Mon,
            chrono::Weekday::Tue,
            chrono::Weekday::Wed,
            chrono::Weekday::Thu,
            chrono::Weekday::Fri,
            chrono::Weekday::Sat,
            chrono::Weekday::Sun,
        ][day as usize - 1];
        let date =
            NaiveDate::from_isoywd_opt(year, week, weekday).ok_or(IsoParseDiagnostic::Syntax)?;
        return Ok(((date.year(), date.month(), date.day()), end));
    }
    let month = iso_digits(bytes, &mut at, 2)?;
    if separated {
        if bytes.get(at) != Some(&b'-') {
            return Err(IsoParseDiagnostic::Syntax);
        }
        at += 1;
    }
    let day = iso_digits(bytes, &mut at, 2)?;
    Ok(((year, month, day), end))
}

/// Decode `HH[:MM[:SS]][fraction]` once, stopping at the given timezone boundary.
/// The returned trailing flag matches the primitive's consumed delimiter: a
/// timezone may follow it, whereas a timezone-less spelling must be complete.
fn iso_clock_fields(
    bytes: &[u8],
    start: usize,
    end: usize,
) -> std::result::Result<(IsoClockFields, bool), IsoParseDiagnostic> {
    let mut result = IsoClockFields::default();
    let mut at = start;
    let mut separated = true;
    for index in 0..3 {
        result.fields[index] = iso_digits(bytes, &mut at, 2)?;
        result.count = index + 1;
        let delimiter = bytes.get(at).copied().unwrap_or(0);
        at += 1;
        if index == 0 {
            separated = delimiter == b':';
        }
        if at >= end {
            return Ok((result, delimiter != 0));
        }
        if separated && delimiter == b':' {
            continue;
        }
        if matches!(delimiter, b'.' | b',') {
            result.fraction = true;
            break;
        }
        if !separated {
            at -= 1;
        } else {
            return Err(IsoParseDiagnostic::Syntax);
        }
    }
    let count = (end - at).min(6);
    result.microsecond = iso_digits(bytes, &mut at, count)? * 10_u32.pow(6 - count as u32);
    while bytes.get(at).is_some_and(u8::is_ascii_digit) {
        at += 1;
    }
    Ok((result, bytes.get(at).copied().unwrap_or(0) != 0))
}

/// Extract all date/time/offset fields in the one existing parser owner.
/// `local=false` retains the private strict T/space separator domain. No date,
/// clock or offset range is checked before the complete lexical input succeeds.
fn iso_source_shape(
    text: &str,
    local: bool,
) -> std::result::Result<RawIsoFields, IsoParseDiagnostic> {
    let (date, end) = iso_date_fields(text)?;
    let mut raw = RawIsoFields {
        date,
        clock: IsoClockFields::default(),
        offset: None,
    };
    if text.len() == end {
        return Ok(raw);
    }
    let rest = text.get(end..).ok_or(IsoParseDiagnostic::Syntax)?;
    let separator = rest.chars().next().ok_or(IsoParseDiagnostic::Syntax)?;
    if !local && !matches!(separator, 'T' | ' ') {
        return Err(IsoParseDiagnostic::Syntax);
    }
    let clock = &rest[separator.len_utf8()..];
    let bytes = clock.as_bytes();
    let zone_at = bytes
        .iter()
        .position(|byte| matches!(*byte, b'Z' | b'+' | b'-'))
        .unwrap_or(bytes.len());
    let (fields, trailing) = iso_clock_fields(bytes, 0, zone_at)?;
    raw.clock = fields;
    if zone_at == bytes.len() {
        if trailing {
            return Err(IsoParseDiagnostic::Syntax);
        }
        return Ok(raw);
    }
    if bytes[zone_at] == b'Z' {
        if zone_at + 1 != bytes.len() {
            return Err(IsoParseDiagnostic::Syntax);
        }
        raw.offset = Some((1, IsoClockFields::default()));
    } else {
        let (offset, trailing) = iso_clock_fields(bytes, zone_at + 1, bytes.len())?;
        if trailing {
            return Err(IsoParseDiagnostic::Syntax);
        }
        raw.offset = Some((if bytes[zone_at] == b'-' { -1 } else { 1 }, offset));
    }
    Ok(raw)
}

/// Check date constructor arguments in the existing standalone datetime domain.
/// Calendar validity uses chrono; only the primitive's diagnostic order is owned
/// here. No alternate leap-year or calendar implementation is introduced.
fn iso_checked_date(
    (year, month, day): (i32, u32, u32),
) -> std::result::Result<NaiveDate, IsoParseDiagnostic> {
    if !(1..=9999).contains(&year) {
        return Err(IsoParseDiagnostic::Year(year));
    }
    if chrono::Month::try_from(month as u8).is_err() {
        return Err(IsoParseDiagnostic::Month);
    }
    NaiveDate::from_ymd_opt(year, month, day).ok_or(IsoParseDiagnostic::Day)
}

impl RawIsoFields {
    /// Construct timezone before date and clock, exactly once after lexical
    /// completion. Offset MM/SS may exceed 59; their total alone is bounded.
    fn checked(
        self,
        profile: IsoDisplayProfile,
    ) -> std::result::Result<IsoDisplayMoment, IsoParseDiagnostic> {
        let offset_microseconds = if let Some((sign, offset)) = self.offset {
            if profile == IsoDisplayProfile::Python314 && offset.fraction && offset.count != 3 {
                return Err(IsoParseDiagnostic::Syntax);
            }
            let [hour, minute, second] = offset.fields;
            let seconds = i64::from(hour) * 3600 + i64::from(minute) * 60 + i64::from(second);
            let microseconds = if seconds == 0 && profile == IsoDisplayProfile::Python312 {
                0
            } else {
                i64::from(offset.microsecond)
            };
            let value = sign * (seconds * 1_000_000 + microseconds);
            if value <= -86_400_000_000 || value >= 86_400_000_000 {
                return Err(IsoParseDiagnostic::Offset(value));
            }
            Some(value)
        } else {
            None
        };
        let [mut hour, minute, second] = self.clock.fields;
        let mut date_fields = self.date;
        if profile == IsoDisplayProfile::Python314 && hour == 24 {
            if minute != 0 || second != 0 || self.clock.microsecond != 0 {
                return Err(IsoParseDiagnostic::EndOfDay);
            }
            hour = 0;
            // Normalize a valid end-of-day label before constructor range
            // validation; malformed month/day retain their original refusal.
            if let Some(next) = NaiveDate::from_ymd_opt(self.date.0, self.date.1, self.date.2)
                .and_then(|date| date.succ_opt())
            {
                date_fields = (next.year(), next.month(), next.day());
            }
        }
        let civil_fields = [
            date_fields.0,
            date_fields.1 as i32,
            date_fields.2 as i32,
            hour as i32,
            minute as i32,
            second as i32,
        ];
        if profile == IsoDisplayProfile::Python314
            && let Some(detail) = source_civil_component_failure(
                civil_fields[0],
                civil_fields[1],
                civil_fields[2],
                civil_fields[3],
                civil_fields[4],
                civil_fields[5],
            )
        {
            return Err(IsoParseDiagnostic::Civil(detail));
        }
        let date = iso_checked_date(date_fields)?;
        if hour > 23 {
            return Err(IsoParseDiagnostic::Hour);
        }
        if minute > 59 {
            return Err(IsoParseDiagnostic::Minute);
        }
        if second > 59 {
            return Err(IsoParseDiagnostic::Second);
        }
        let civil = date
            .and_hms_micro_opt(hour, minute, second, self.clock.microsecond)
            .ok_or(IsoParseDiagnostic::Unclassified)?;
        Ok(IsoDisplayMoment {
            civil,
            offset_microseconds,
        })
    }
}

/// Parse and check the shared civil primitive under one explicit runtime profile.
fn parse_iso_fields(
    text: &str,
    local: bool,
    profile: IsoDisplayProfile,
) -> std::result::Result<IsoDisplayMoment, IsoParseDiagnostic> {
    iso_source_shape(text, local)?.checked(profile)
}

/// Truncate a chrono civil/aware reading to the source's microsecond precision.
///
/// Chrono supplies nanoseconds; CPython datetime discards digits after six
/// without rounding. This changes neither whole seconds nor timezone awareness.
fn iso_microseconds<T: Timelike>(moment: T) -> T {
    let nanos = moment.nanosecond() / 1_000 * 1_000;
    moment
        .with_nanosecond(nanos)
        .expect("truncated nanoseconds remain valid")
}

/// Whether the same ISO date parser consumes a complete valid civil date.
/// There is no timezone/clock parse and invalid constructor fields return false.
pub fn is_iso_date_primitive(value: &str) -> bool {
    iso_date_prefix(value, true).is_some_and(|(_, consumed)| consumed == value.len())
}

/// Reuse the lexical date owner for callers requiring an already checked date.
/// The local flag is retained for the private strict separator contract.
fn iso_date_prefix(text: &str, local: bool) -> Option<(NaiveDate, usize)> {
    let (fields, consumed) = iso_date_fields(text).ok()?;
    if !local
        && text
            .get(consumed..)
            .is_some_and(|rest| !rest.is_empty() && !rest.starts_with(['T', ' ']))
    {
        return None;
    }
    Some((iso_checked_date(fields).ok()?, consumed))
}

/// Render a normalized signed microsecond duration with the stdlib repr shape.
/// Days use Euclidean division; omitted zero fields and comma spaces follow the
/// runtime primitive. This does not select or validate a timezone offset.
fn iso_timedelta_repr(value: i64) -> String {
    let days = value.div_euclid(86_400_000_000);
    let within = value.rem_euclid(86_400_000_000);
    let seconds = within / 1_000_000;
    let micros = within % 1_000_000;
    let mut args = Vec::new();
    if days != 0 {
        args.push(format!("days={days}"));
    }
    if seconds != 0 {
        args.push(format!("seconds={seconds}"));
    }
    if micros != 0 {
        args.push(format!("microseconds={micros}"));
    }
    if args.is_empty() {
        args.push("0".to_owned());
    }
    format!("datetime.timedelta({})", args.join(", "))
}

/// Datetime primitive version for documented ISO offset semantics.
/// The application display policy is identical; only stdlib primitive acceptance
/// of partial-unit fractions and zero-whole fractional offsets differs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IsoDisplayProfile {
    /// Python 3.12: partial fractions accepted; zero-whole fraction ignored.
    Python312,
    /// Python 3.13: partial fractions accepted; zero-whole fraction retained.
    Python313,
    /// Python 3.14: seconds fractions, retained zero offsets and end-of-day labels.
    Python314,
}

impl IsoDisplayProfile {
    /// Identify only the demonstrated CPython 3.12/3.13/3.14 primitive versions.
    /// Unknown/future versions return None; there is no inferred profile fallback.
    pub fn for_python(major: u8, minor: u8) -> Option<Self> {
        match (major, minor) {
            (3, 12) => Some(Self::Python312),
            (3, 13) => Some(Self::Python313),
            (3, 14) => Some(Self::Python314),
            _ => None,
        }
    }
}

/// A local ISO datetime primitive, before any UTC projection.
/// Fixed offsets use integer microseconds, retaining seconds/fractions and the
/// distinction between naive input and an explicitly supplied zero offset.
#[derive(Clone, Copy, Debug)]
pub struct IsoDisplayMoment {
    /// Checked local civil Gregorian fields, with microsecond display precision.
    pub civil: NaiveDateTime,
    /// Signed east-positive fixed offset, in microseconds; None means naive.
    pub offset_microseconds: Option<i64>,
}

impl IsoDisplayMoment {
    /// Convert an aware local civil value to naive UTC; naive fields stay unchanged.
    /// The existing factory primitive subtracts the east-positive microsecond
    /// offset before any Julian conversion, preserving fractional offsets and
    /// civil precision without reading the host timezone or an ephemeris.
    ///
    /// # Errors
    /// Returns InvalidDateTime with the existing capacity detail if subtraction
    /// overflows chrono or the UTC civil year is outside datetime's 1..=9999.
    pub fn naive_utc(self) -> Result<NaiveDateTime> {
        let civil = match self.offset_microseconds {
            Some(offset) => self
                .civil
                .checked_sub_signed(chrono::TimeDelta::microseconds(offset))
                .ok_or_else(|| KerykeionError::InvalidDateTime("date value out of range".into()))?,
            None => self.civil,
        };
        if !(1..=9999).contains(&civil.year()) {
            return Err(KerykeionError::InvalidDateTime(
                "date value out of range".into(),
            ));
        }
        Ok(civil)
    }
}

/// Reuse the existing ISO grammar for the modern local display primitive.
/// Lowercase z, leap seconds and civil years outside 1..=9999 are rejected as
/// datetime primitives do. The offset-only extension retains valid historical
/// seconds/fractions without another date/time parser or a UTC reinterpretation.
/// UTC preparation reuses this primitive with the standalone Python 3.12
/// profile, then applies the existing checked UTC projection. Equivalence for
/// broader inherited shapes and parser-owned diagnostics remains unproved.
///
/// The supplied primitive profile selects only established runtime-dependent
/// offset-fraction behavior. The returned civil value is local Gregorian time;
/// an east-positive microsecond offset retains awareness without UTC conversion.
///
/// # Errors
/// Returns InvalidDateTime for invalid syntax, impossible civil fields, leap
/// seconds or dates outside years 1..=9999. Broader parser diagnostics remain
/// the caller's responsibility; this primitive does not apply app wrapping.
pub fn parse_iso_display_moment(
    value: &str,
    profile: IsoDisplayProfile,
) -> Result<IsoDisplayMoment> {
    parse_iso_display_diagnostic(value, profile).map_err(|(error, _)| error)
}

/// Reuse the display parser while retaining its primitive error as a cause.
/// The parser records component failures once; formatting uses the existing
/// civil diagnostic owner rather than parsing failed input again.
pub(crate) fn parse_iso_display_fields(
    value: &str,
    profile: IsoDisplayProfile,
) -> Result<IsoDisplayMoment> {
    iso_preparation::display_fields(value, profile)
}

/// One ISO parse result with its optional already checked civil failure.
pub(crate) type CivilIsoResult<T> = std::result::Result<
    T,
    (
        KerykeionError,
        Option<crate::foundation::error::CivilComponentError>,
    ),
>;

/// Reuse the same ISO parse while retaining a checked civil diagnostic.
/// Other failures retain their existing error unchanged; no input is reparsed
/// and the selected ISO acceptance profile is independent of presentation.
pub(crate) fn parse_iso_display_fields_with_civil_error(
    value: &str,
    profile: IsoDisplayProfile,
) -> CivilIsoResult<IsoDisplayMoment> {
    iso_preparation::display_fields_with_civil_error(value, profile)
}

/// Run the same display parser while retaining bounded failure metadata.
/// Public display errors remain unchanged; UTC preparation alone consumes the
/// primitive failure metadata. No failed input is parsed again for its message.
fn parse_iso_display_diagnostic(
    value: &str,
    profile: IsoDisplayProfile,
) -> IsoParseResult<IsoDisplayMoment> {
    parse_iso_fields(value, true, profile).map_err(|diagnostic| {
        (
            KerykeionError::InvalidDateTime(format!(
                "Invalid ISO datetime: {}",
                crate::foundation::utilities::python_repr_str(value)
            )),
            diagnostic,
        )
    })
}

/// Render an aware UTC instant in `tz` with the synthetic-LMT policy.
///
/// Port of `utc_to_local_with_longitude_lmt`: the input instant is
/// unambiguous, so it converts through the IANA zone first; only a landing
/// on the synthetic opening `LMT` record re-renders the same instant
/// through local mean time at the observer's own `longitude` (15°/hour at
/// whole-second resolution, exact half ties to even — the source
/// `round()`).
pub fn utc_to_local_with_longitude_lmt(
    instant: DateTime<Utc>,
    tz: Tz,
    longitude: f64,
) -> DateTime<FixedOffset> {
    let local = instant.with_timezone(&tz);
    if local.format("%Z").to_string() != "LMT" {
        return local.fixed_offset();
    }
    // Re-render the SAME instant through longitude mean time: attaching the
    // offset to the record-offset wall reading instead would shift the
    // instant by the record/longitude difference.
    let seconds = (longitude / 15.0 * 3600.0).round_ties_even() as i32;
    let offset =
        FixedOffset::east_opt(seconds).unwrap_or(FixedOffset::east_opt(0).expect("zero is valid"));
    instant.with_timezone(&offset)
}

/// Resolve civil components against a pre-resolved whole-second UTC offset.
///
/// Port of the `lmt_offset_seconds` arm of `_calculate_time_conversions`
/// (fed by `from_iso_utc_time`/`from_current_time`, which already resolved
/// the zone period from the unambiguous instant): the offset attaches
/// directly and the zone lookup is bypassed, so a wall time sitting past an
/// IANA LMT→standard transition cannot be re-localized to the wrong period.
/// `is_dst` is not consulted on this path, like the source.
///
/// Below year 1 the source takes its Julian-calendar BCE branch before this
/// arm; here year < 1 fails through [`validate_civil_components`], and a UTC
/// instant outside 1 CE–9999 CE fails with the shared
/// unrepresentable-instant error.
///
/// ```rust
/// use kerykeion_core::foundation::time::resolve_moment_with_offset;
/// let moment = resolve_moment_with_offset((2023, 10, 29, 2, 30, 0), 7200)?;
/// assert_eq!(moment.local_iso, "2023-10-29T02:30:00+02:00");
/// assert_eq!(moment.utc_iso, "2023-10-29T00:30:00+00:00");
/// # Ok::<(), kerykeion_core::foundation::error::KerykeionError>(())
/// ```
pub fn resolve_moment_with_offset(
    components: (i32, u8, u8, u8, u8, u8),
    offset_seconds: i32,
) -> Result<ResolvedMoment> {
    let (year, month, day, hour, minute, second) = components;
    let naive = validate_civil_components(year, month, day, hour, minute, second)?;
    let offset = FixedOffset::east_opt(offset_seconds).ok_or_else(|| {
        KerykeionError::InvalidConfiguration(format!(
            "UTC offset {offset_seconds}s is outside the representable range"
        ))
    })?;
    let local = offset.from_local_datetime(&naive).single().ok_or_else(|| {
        KerykeionError::InternalError("a fixed UTC offset resolves every wall time".to_owned())
    })?;
    resolve_fixed_local(local)
}

/// Project one already resolved fixed-offset local reading to UTC, ISO and UT JD.
///
/// Calendar validation/localization belongs to the caller. Whole seconds and
/// unchanged subseconds use the existing source-order UTC calendar arithmetic;
/// local offset seconds retain their exact ISO suffix. No clock, zone/database
/// lookup, calendar parser or backend operation occurs.
///
/// # Errors
///
/// UTC outside years1 through9999 returns the existing boundary exception;
/// no date/offset normalization or replacement instant is attempted.
pub fn resolve_fixed_local(local: DateTime<FixedOffset>) -> Result<ResolvedMoment> {
    birth_conversion::native_ce(local, true)
}

/// Verify an ISO/current subject kept its source instant.
///
/// Port of the `from_iso_utc_time` round-trip guard: a boolean `is_dst`
/// cannot disambiguate historical double-DST folds (both occurrences
/// observe DST), so the re-localization could land a whole hour off; the
/// source instant is exact, so a subject surviving more than two seconds
/// away from it fails loudly instead of charting the wrong hour. With the
/// fixed-offset seam above the guard passes by construction (both Julian
/// Days derive from the same truncated instant); it stays as the
/// pin's structural check.
///
/// # Errors
///
/// [`KerykeionError::InvalidConfiguration`] with the source's
/// double-summer-time text when `subject_julian_day` disagrees with the
/// source UTC instant (truncated to seconds, like the source) by more than
/// `2.0 / 86400.0` days.
pub fn check_iso_round_trip(
    subject_julian_day: f64,
    source_utc: &DateTime<Utc>,
    iso_utc_time: &str,
    tz_str: &str,
) -> Result<()> {
    let truncated = source_utc.with_nanosecond(0).unwrap_or(*source_utc);
    let expected = julian_day_from_utc(
        truncated.date_naive().year(),
        truncated.date_naive().month() as u8,
        truncated.date_naive().day() as u8,
        truncated.hour() as u8,
        truncated.minute() as u8,
        truncated.second() as u8,
        0,
    );
    if (subject_julian_day - expected).abs() > ISO_ROUND_TRIP_LIMIT {
        return Err(KerykeionError::InvalidConfiguration(format!(
            "Cannot represent {iso_utc_time} in {tz_str}: {ISO_ROUND_TRIP_DETAIL}"
        )));
    }
    Ok(())
}

/// Original ISO round-trip tolerance, in Julian days (two seconds).
pub const ISO_ROUND_TRIP_LIMIT: f64 = 2.0 / 86_400.0;

/// Original dynamic-message suffix shared by typed and live round-trip guards.
pub const ISO_ROUND_TRIP_DETAIL: &str = "the local wall time falls in a fold where both occurrences observe DST (double summer time), which the boolean is_dst flag cannot disambiguate. Build the subject with from_birth_data using an unambiguous local wall time instead.";

/// Resolve a civil midnight to the instant the day actually opens.
///
/// Port of `moon_phase_details/factory.py::_resolve_civil_midnight`: the two
/// boundaries of a civil-day window must be resolved by the same rule or the
/// day they enclose is not a day. A zone that falls back at 00:00 opens the
/// day at the first of the two midnights (the repeated hour belongs to the
/// new civil day, so the larger-offset reading is the boundary); a zone that
/// springs forward at 00:00 opens it past the gap (the smaller-offset
/// reading). The gap is tested before the fold: a nonexistent wall time also
/// reports two different fold offsets, so testing the fold first would
/// misclassify every gap. No LMT substitution applies here — the source
/// midnight resolver reads the plain zone answer, unlike the birth-moment
/// path.
///
/// # Errors
///
/// Returns [`KerykeionError`] only when `naive` is unresolvable even with an
/// explicit choice, which the source never hits for a midnight; callers map
/// calendar overflow (e.g. the day after 9999-12-31) to an absent window
/// before calling.
pub fn resolve_civil_midnight(naive: NaiveDateTime, tz: Tz) -> Result<DateTime<FixedOffset>> {
    match tz.from_local_datetime(&naive) {
        LocalResult::Single(dt) => Ok(dt.fixed_offset()),
        LocalResult::Ambiguous(first, second) => {
            // Fall-back fold only (a gap never reaches this arm: chrono
            // reports gaps as `None`): the FIRST occurrence, i.e. the larger
            // UTC offset, opens the day.
            let larger = offset_seconds(&first).max(offset_seconds(&second));
            Ok(fixed_at(naive, larger))
        }
        LocalResult::None => {
            // Spring-forward gap: the smaller-offset reading lands past the
            // gap, on the first instant of the civil day that exists.
            let (pre, post) = gap_edge_offsets(naive, tz);
            Ok(fixed_at(naive, pre.min(post)))
        }
    }
}

/// Source diagnostic for a local time outside datetime's UTC boundaries.
///
/// Shared by native time validation and the live factory's exception constructor;
/// it names both year-1 and year-9999 boundaries, without selecting an error type.
pub fn birth_boundary_message() -> &'static str {
    "The birth instant converts to a UTC time outside the representable datetime range (before 1 CE or after 9999 CE). Births within a few hours of those calendar boundaries are unsupported (and outside the ephemeris range regardless)."
}

/// Uniform native error for a local time whose UTC instant is unrepresentable.
fn pre_1ce_exception() -> KerykeionError {
    KerykeionError::UnrepresentableInstant(birth_boundary_message().to_owned())
}

/// Resolve a BCE (year < 1, astronomical numbering) birth moment.
///
/// The input is read as Local Mean Time under the proleptic Julian
/// calendar: the JD comes from the Julian-calendar formula, the LMT offset
/// is longitude-derived at whole-second resolution (exact half ties choose
/// the even integer), and both ISO strings use extended-year notation.
pub fn resolve_moment_bce(
    components: (i32, u8, u8, u8, u8, u8),
    longitude: f64,
) -> Result<ResolvedMoment> {
    let (year, month, day, hour, minute, second) = components;
    if year >= 1 {
        return Err(KerykeionError::InvalidDateTime(format!(
            "year {year} is not BCE; use resolve_moment"
        )));
    }
    birth_conversion::native_bce((year, month, day, hour, minute, second), longitude)
}

/// Inverse of [`julian_day_julian_calendar`]: civil fields (proleptic
/// Julian calendar, astronomical numbering) for a Julian Day.
///
/// The standard Fliegel–Van Flandern
/// form with the Julian-calendar branch (no century correction).
pub fn julian_to_civil_julian(jd: f64) -> (i32, u8, u8, f64) {
    let jd_plus = jd + 0.5;
    let z = jd_plus.floor() as i64;
    let f = jd_plus - z as f64;
    // Julian branch: no Gregorian century correction.
    let a = z;
    let b = a + 1524;
    let c = ((b as f64 - 122.1) / 365.25).floor() as i64;
    let d = (365.25 * c as f64).floor() as i64;
    let e = ((b - d) as f64 / 30.6001).floor() as i64;
    let day_float = b as f64 - d as f64 - (30.6001 * e as f64).floor() + f;
    let day_int = day_float.floor() as i64;
    let day_frac = day_float - day_int as f64;
    let month = if e < 14 { e - 1 } else { e - 13 };
    let year = if month > 2 { c - 4716 } else { c - 4715 };
    let decimal_hour = day_frac * 24.0;
    (year as i32, month as u8, day_int as u8, decimal_hour)
}

/// English weekday for a UTC Julian Day, Monday = 0.
///
/// `floor(jd + 0.5) % 7` with Euclidean modulo (Python floor-modulo
/// semantics, including negative Julian days). The existing standalone f64-to-
/// i64 saturating cast is retained; live adapters preserve Python int errors.
pub fn weekday_from_julian_day(jd: f64) -> &'static str {
    let index = julian_weekday_index(&NativeWeekday, jd).unwrap();
    WEEKDAY_NAMES[index as usize]
}

/// Scalar primitives for the Julian weekday's ordered rounding and modulo.
/// Numbers are Julian days; the resulting index is Monday-zero modulo seven.
/// Live adapters retain floor/int callbacks and Python numeric dispatch; typed
/// adapters retain their checked f64/i64 domain. Primitive errors propagate.
pub trait JulianWeekday {
    /// Julian-day scalar, including an opaque live numeric object.
    type Number;
    /// Integral weekday index, including an opaque live numeric object.
    type Index;
    /// Captured floor and integer conversion operations.
    type Floor;
    /// Original primitive failure.
    type Error;
    /// Capture integer conversion before floor, before the half-day addition.
    fn prepare_floor(&self) -> std::result::Result<Self::Floor, Self::Error>;
    /// Add exactly half a day through the current numeric protocol.
    fn add_half(&self, value: Self::Number) -> std::result::Result<Self::Number, Self::Error>;
    /// Apply the captured floor then integer conversion to the sum.
    fn floor_int(
        &self,
        operations: Self::Floor,
        value: Self::Number,
    ) -> std::result::Result<Self::Index, Self::Error>;
    /// Apply Python's floor remainder with the positive divisor seven.
    fn modulo_seven(&self, index: Self::Index) -> std::result::Result<Self::Index, Self::Error>;
}

/// Compute a Monday-zero weekday index with the shared source operation order.
/// Capture precedes addition; errors stop before the next primitive. No civil
/// parser, timezone, backend lookup or narrowing of live numeric objects occurs.
pub fn julian_weekday_index<P: JulianWeekday>(
    host: &P,
    jd: P::Number,
) -> std::result::Result<P::Index, P::Error> {
    let operations = host.prepare_floor()?;
    let shifted = host.add_half(jd)?;
    let integral = host.floor_int(operations, shifted)?;
    host.modulo_seven(integral)
}

/// Existing standalone f64 rounding/i64 modulo projection of the shared policy.
struct NativeWeekday;
impl JulianWeekday for NativeWeekday {
    type Number = f64;
    type Index = i64;
    type Floor = ();
    type Error = std::convert::Infallible;
    fn prepare_floor(&self) -> std::result::Result<(), Self::Error> {
        Ok(())
    }
    fn add_half(&self, value: f64) -> std::result::Result<f64, Self::Error> {
        Ok(value + 0.5)
    }
    fn floor_int(&self, (): (), value: f64) -> std::result::Result<i64, Self::Error> {
        Ok(value.floor() as i64)
    }
    fn modulo_seven(&self, value: i64) -> std::result::Result<i64, Self::Error> {
        Ok(value.rem_euclid(7))
    }
}

/// English weekday for a local ISO-8601 datetime string (CE dates).
///
/// Parses the wall fields without any timezone conversion: the weekday is a
/// property of the local civil date. BCE extended-year strings are rejected
/// (use [`weekday_from_julian_day`] with the LMT shift there).
pub fn weekday_from_local_iso(local_iso: &str) -> Result<&'static str> {
    let date_part = local_iso.split('T').next().unwrap_or("");
    let mut parts = date_part.split('-');
    let (year, month, day) = match (parts.next(), parts.next(), parts.next()) {
        (Some(y), Some(m), Some(d)) => (y, m, d),
        _ => {
            return Err(KerykeionError::InvalidDateTime(format!(
                "cannot read civil date from {local_iso:?}"
            )));
        }
    };
    let (year, month, day): (i32, u8, u8) = match (year.parse(), month.parse(), day.parse()) {
        (Ok(y), Ok(m), Ok(d)) => (y, m, d),
        _ => {
            return Err(KerykeionError::InvalidDateTime(format!(
                "cannot read civil date from {local_iso:?}"
            )));
        }
    };
    if year < 1 {
        return Err(KerykeionError::InvalidDateTime(format!(
            "BCE date {local_iso:?} has no platform weekday; use weekday_from_julian_day"
        )));
    }
    let date = NaiveDate::from_ymd_opt(year, month as u32, day as u32).ok_or_else(|| {
        KerykeionError::InvalidDateTime(format!("cannot read civil date from {local_iso:?}"))
    })?;
    Ok(WEEKDAY_NAMES[date.weekday().num_days_from_monday() as usize])
}

// ---------------------------------------------------------------------------
// BCE-safe civil helpers for the traditional time-lord techniques
// ---------------------------------------------------------------------------
//
// Ports of the proleptic-Gregorian civil-date helpers in
// `kerykeion.utilities.core` (`civil_leap_year`,
// `format_astronomical_iso_date`, `civil_jd`, `jd_to_iso_date`,
// `jd_to_iso_datetime`, `parse_astronomical_iso_moment`,
// `resolve_subject_local_moment`, `resolve_subject_local_now`). The engine's
// calendar convention is asymmetric: years below 1 (astronomical numbering,
// 0 = 1 BCE) are Julian-calendar dates, years from 1 CE are proleptic
// Gregorian — the same asymmetry the subject factory applies to its inputs,
// so a technique timeline and the chart's own dates share one convention.

/// Julian Day of 0001-01-01 00:00 proleptic Gregorian.
///
/// The seam of the engine's calendar convention (verified against
/// `ephe.julday(1, 1, 1, 0.0, GREG_CAL)` in the source): instants at or
/// above it format as Gregorian dates, instants below it as Julian dates.
pub const GREGORIAN_CE_EPOCH_JD: f64 = 1_721_425.5;

/// Leap rule in the engine's calendar convention for `year`.
///
/// Mirrors `civil_leap_year`: years below 1 CE are Julian-calendar (leap
/// every fourth astronomical year, century years included), years from 1 CE
/// are proleptic Gregorian.
///
/// # Example
///
/// ```rust
/// use kerykeion_core::foundation::time::civil_leap_year;
///
/// assert!(civil_leap_year(2000));
/// assert!(!civil_leap_year(1900));
/// assert!(civil_leap_year(0)); // 1 BCE, Julian rule
/// ```
pub fn civil_leap_year(year: i32) -> bool {
    calendar_leap_rule(
        &year,
        year >= 1,
        |year, divisor, nonzero| {
            let remainder = if *year < 1 {
                year.rem_euclid(divisor)
            } else {
                year % divisor
            };
            Ok::<_, std::convert::Infallible>(if nonzero {
                remainder != 0
            } else {
                remainder == 0
            })
        },
        |value| Ok(*value),
    )
    .unwrap_or_else(|never| match never {})
}

/// Apply the shared Julian or Gregorian leap rule through original operands.
///
/// Test divisibility by four first. Gregorian years then test the original
/// nonzero century remainder before the four-century remainder, with ordinary
/// short-circuiting. The callback receives the year, positive divisor and a
/// flag selecting remainder != zero rather than == zero. Typed civil callers
/// use i32 arithmetic; live callers retain raw modulo/equality protocols.
/// Preserve the raw final comparison value, testing intermediate truth only
/// where the original and/or branches require it. Years use astronomical
/// numbering. No narrowing, date validation or calendar
/// selection occurs here; callback errors propagate at their original stage.
pub fn calendar_leap_rule<V, B, E>(
    year: &V,
    gregorian: bool,
    mut comparison: impl FnMut(&V, i32, bool) -> std::result::Result<B, E>,
    mut truth: impl FnMut(&B) -> std::result::Result<bool, E>,
) -> std::result::Result<B, E> {
    let fourth = comparison(year, 4, false)?;
    if !gregorian || !truth(&fourth)? {
        return Ok(fourth);
    }
    drop(fourth);
    let century = comparison(year, 100, true)?;
    if truth(&century)? {
        return Ok(century);
    }
    drop(century);
    comparison(year, 400, false)
}

/// Days in a civil month under the engine's calendar convention.
///
/// February has 29 days in a [`civil_leap_year`]; other months are fixed.
/// Returns 0 for an out-of-range month.
pub fn civil_days_in_month(year: i32, month: u8) -> u8 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if civil_leap_year(year) => 29,
        2 => 28,
        _ => 0,
    }
}

/// `YYYY-MM-DD` with astronomical year numbering (0 = 1 BCE, -1 = 2 BCE).
///
/// Mirrors `format_astronomical_iso_date`. Negative years render with a
/// leading `-` and a four-digit magnitude; year 0 renders as `"0000"`.
///
/// # Example
///
/// ```rust
/// use kerykeion_core::foundation::time::format_astronomical_iso_date;
///
/// assert_eq!(format_astronomical_iso_date(2026, 6, 4), "2026-06-04");
/// assert_eq!(format_astronomical_iso_date(-550, 10, 7), "-0550-10-07");
/// ```
pub fn format_astronomical_iso_date(year: i32, month: u8, day: u8) -> String {
    if year < 0 {
        format!("-{:04}-{month:02}-{day:02}", year.abs())
    } else {
        format!("{year:04}-{month:02}-{day:02}")
    }
}

/// Julian Day of a civil moment in the proleptic Gregorian calendar.
///
/// The standard Fliegel–Van Flandern
/// Gregorian branch — the same arithmetic the backend evaluates — taking
/// `hour` as a decimal-hour fraction. Out-of-range days roll over linearly
/// (February 29 of a common year reads as March 1), matching the backend
/// normalization the time-lord techniques rely on; callers validate the
/// month upstream.
///
/// # Example
///
/// ```rust
/// use kerykeion_core::foundation::time::julian_day_gregorian_calendar;
///
/// // J2000: noon TT on 2000-01-01.
/// assert!((julian_day_gregorian_calendar(2000, 1, 1, 12.0) - 2_451_545.0).abs() < 1e-9);
/// ```
pub fn julian_day_gregorian_calendar(year: i32, month: u8, day: u8, hour: f64) -> f64 {
    let (mut y, mut m) = (year, month as i32);
    if m <= 2 {
        y -= 1;
        m += 12;
    }
    let a = y.div_euclid(100);
    let b = 2 - a + a.div_euclid(4);
    // Same truncated terms as [`julian_day_from_utc`]: every term is
    // non-negative here (y + 4716 > 0 across the supported domain), so
    // truncation matches the engine's floor.
    let jd = (365.25 * f64::from(y + 4716)) as i64
        + (30.6001 * f64::from(m + 1)) as i64
        + i64::from(day)
        + i64::from(b)
        - 1524;
    jd as f64 - 0.5 + hour / 24.0
}

/// Julian Day from real civil components in a proleptic calendar.
///
/// Retain fractional astronomical years (zero is 1 BCE), months and days;
/// `hour` is decimal hours and the result is Julian days. Shift January and
/// February into the previous year, then apply the two floor terms and the
/// optional Gregorian century correction. Add day and hour before the
/// correction and epoch subtraction, preserving floating evaluation order.
/// `gregorian = false` selects the Julian calendar. Days and hours normalize
/// arithmetically; no ephemeris, timezone, UT/TT conversion or clock is used.
///
/// All inputs and the result must be finite, otherwise return
/// [`KerykeionError::InvalidConfiguration`]. This pure arithmetic operation
/// does not validate civil-date existence or certify extreme floating-point
/// domains; callers own source-specific scalar and calendar admission.
///
/// ```rust
/// use kerykeion_core::foundation::time::julian_day_calendar_real;
/// let noon = julian_day_calendar_real(2000.0, 1.0, 1.0, 12.0, true).unwrap();
/// let fractional = julian_day_calendar_real(2000.0, 1.0, 1.5, 12.0, true).unwrap();
/// assert_eq!(fractional - noon, 0.5);
/// ```
pub fn julian_day_calendar_real(
    year: f64,
    month: f64,
    day: f64,
    hour: f64,
    gregorian: bool,
) -> Result<f64> {
    if ![year, month, day, hour]
        .iter()
        .all(|value| value.is_finite())
    {
        return Err(KerykeionError::InvalidConfiguration(
            "julday real components must be finite numbers".into(),
        ));
    }
    let (year, month) = if month <= 2.0 {
        (year - 1.0, month + 12.0)
    } else {
        (year, month)
    };
    let century = (year / 100.0).floor();
    let correction = if gregorian {
        2.0 - century + (century / 4.0).floor()
    } else {
        0.0
    };
    let result = (365.25 * (year + 4716.0)).floor()
        + (30.6001 * (month + 1.0)).floor()
        + day
        + hour / 24.0
        + correction
        - 1524.5;
    if !result.is_finite() {
        return Err(KerykeionError::InvalidConfiguration(
            "julday real result must be a finite number".into(),
        ));
    }
    Ok(result)
}

/// Julian Day of a civil moment in the engine's calendar convention.
///
/// Mirrors `civil_jd`: components with `year < 1` are Julian-calendar dates,
/// `year >= 1` is proleptic Gregorian, matching the subject factory's own
/// asymmetric convention. `hour` is a decimal-hour fraction.
///
/// # Example
///
/// ```rust
/// use kerykeion_core::foundation::time::civil_julian_day;
///
/// // Noon on the Gregorian epoch seam.
/// assert!((civil_julian_day(1, 1, 1, 12.0) - 1_721_426.0).abs() < 1e-9);
/// ```
pub fn civil_julian_day(year: i32, month: u8, day: u8, hour: f64) -> f64 {
    if year < 1 {
        return julian_day_julian_calendar(year, month, day, hour);
    }
    julian_day_gregorian_calendar(year, month, day, hour)
}

/// Inverse of [`civil_julian_day`]: civil fields in the engine's calendar
/// convention for a Julian Day.
///
/// Instants at or above [`GREGORIAN_CE_EPOCH_JD`] decompose as proleptic
/// Gregorian dates, earlier instants as Julian dates — the same asymmetry
/// `revjul` applies in the source. Returns
/// `(year, month, day, decimal_hour)` with the hour in `[0, 24)`.
pub fn julian_day_to_civil(year_jd: f64) -> (i32, u8, u8, f64) {
    if year_jd < GREGORIAN_CE_EPOCH_JD {
        julian_to_civil_julian(year_jd)
    } else {
        julian_to_civil_gregorian(year_jd)
    }
}

/// Inverse of the Gregorian Julian-Day formula: civil fields (proleptic
/// Gregorian calendar) for a Julian Day.
///
/// The standard Fliegel–Van Flandern Gregorian branch returns
/// `(year, month, day, decimal_hour)` with the hour in `[0, 24)`.
pub fn julian_to_civil_gregorian(jd: f64) -> (i32, u8, u8, f64) {
    let (year, month, day, fraction) = gregorian_civil_day_fraction(jd);
    (year, month, day, fraction * 24.0)
}

/// Gregorian civil fields and the original fractional day, before scaling to
/// decimal hours. Calendar datetime construction keeps its microsecond rounding
/// order by consuming this same decomposition directly.
pub(crate) fn gregorian_civil_day_fraction(jd: f64) -> (i32, u8, u8, f64) {
    gregorian_day_fraction(jd, false)
}

/// Gregorian decomposition for the public datetime conversion's integer terms.
/// Truncation differs from the calendar inverse only below its CE datetime
/// domain; the resulting year still owns the public BCE refusal diagnostic.
pub(crate) fn gregorian_datetime_day_fraction(jd: f64) -> (i32, u8, u8, f64) {
    gregorian_day_fraction(jd, true)
}

fn gregorian_day_fraction(jd: f64, datetime: bool) -> (i32, u8, u8, f64) {
    let whole = |value: f64| {
        if datetime {
            value.trunc()
        } else {
            value.floor()
        }
    };
    let jd_plus = jd + 0.5;
    let z = whole(jd_plus) as i64;
    let f = jd_plus - z as f64;
    let alpha = ((z as f64 - 1_867_216.25) / 36_524.25).floor() as i64;
    let a = z + 1 + alpha - alpha.div_euclid(4);
    let b = a + 1524;
    let c = whole((b as f64 - 122.1) / 365.25) as i64;
    let d = whole(365.25 * c as f64) as i64;
    let e = whole((b - d) as f64 / 30.6001) as i64;
    let day_float = b as f64 - d as f64 - whole(30.6001 * e as f64) + f;
    let day_int = whole(day_float) as i64;
    let day_frac = day_float - day_int as f64;
    let month = if e < 14 { e - 1 } else { e - 13 };
    let year = if month > 2 { c - 4716 } else { c - 4715 };
    (year as i32, month as u8, day_int as u8, day_frac)
}

/// ISO datetime (second resolution) of a Julian Day, BCE-safe.
///
/// Mirrors `jd_to_iso_datetime`: the instant is rounded half-up to the whole
/// second (a half-second nudge before the floor), so boundaries computed as
/// fractional Julian Days serialize to the very instant the second-grid
/// selection compares against. See [`julian_day_second_grid`].
///
/// # Example
///
/// ```rust
/// use kerykeion_core::foundation::time::{civil_julian_day, julian_day_to_iso_datetime};
///
/// let jd = civil_julian_day(1990, 6, 15, 12.0);
/// assert_eq!(julian_day_to_iso_datetime(jd), "1990-06-15T12:00:00");
/// ```
pub fn julian_day_to_iso_datetime(jd: f64) -> String {
    match julian_day_to_iso_datetime_with_calendar(jd, |moment, gregorian| {
        Ok::<_, std::convert::Infallible>(if gregorian {
            julian_to_civil_gregorian(moment)
        } else {
            julian_to_civil_julian(moment)
        })
    }) {
        Ok(text) => text,
        Err(never) => match never {},
    }
}

/// Format a local Julian Day through a typed reverse-calendar service.
///
/// Apply the same half-second nudge, BCE/CE calendar choice and integer ISO
/// formatting as [`julian_day_to_iso_datetime`]. The service receives the
/// nudged day and whether to use the Gregorian calendar; it returns
/// astronomical year, month, day and decimal hour. Its errors propagate without
/// substitute labels. This permits a documented ephemeris provider to supply
/// calendar values while keeping the formatting algorithm in Core.
pub fn julian_day_to_iso_datetime_with_calendar<E>(
    jd: f64,
    reverse: impl FnOnce(f64, bool) -> std::result::Result<(i32, u8, u8, f64), E>,
) -> std::result::Result<String, E> {
    let nudged = jd + 0.5 / 86_400.0;
    let (year, month, day, decimal_hour) = reverse(nudged, nudged >= GREGORIAN_CE_EPOCH_JD)?;
    let total_seconds = (decimal_hour * 3600.0).trunc() as i64;
    let hour = total_seconds.div_euclid(3600);
    let minute = total_seconds.rem_euclid(3600) / 60;
    let second = total_seconds.rem_euclid(60);
    let date_part = format_astronomical_iso_date(year, month, day);
    Ok(format!("{date_part}T{hour:02}:{minute:02}:{second:02}"))
}

/// Whole-second grid shared by serialization and current-period selection.
///
/// Mirrors the source `firdaria._jd_second_grid`: boundaries are fractional
/// Julian Days while the public `start`/`end` timestamps round them to the
/// second, so the "which period contains the target" comparison must happen
/// on the same grid — otherwise feeding a serialized boundary back as `target_date`
/// could disagree with it by a sub-second residue.
///
/// Multiply by 86,400 seconds/day, then round to the nearest integer;
/// exact half ties choose the even second, including for negative values.
/// Inputs must be finite Julian Days whose second counts fit in `i64`.
/// This is integer rounding of the product, not decimal-place rounding of
/// the Julian Day itself.
///
/// ```rust
/// use kerykeion_core::foundation::time::julian_day_second_grid;
/// assert_eq!(julian_day_second_grid(0.5 / 86400.0), 0);
/// assert_eq!(julian_day_second_grid(1.5 / 86400.0), 2);
/// assert_eq!(julian_day_second_grid(-2.5 / 86400.0), -2);
/// ```
pub fn julian_day_second_grid(jd: f64) -> i64 {
    rounded_whole_seconds(jd * 86_400.0) as i64
}

/// Round a floating second count to whole seconds, choosing even values at ties.
///
/// Retain the floating representation so object bindings can construct arbitrary
/// Python integers without an i64 saturation boundary. Nonfinite values remain
/// nonfinite; the binding's integer protocol then raises its canonical error.
/// No calendar/backend/clock is read and no scientific precision is implied.
pub fn rounded_whole_seconds(seconds: f64) -> f64 {
    seconds.round_ties_even()
}

/// Parse a timezone-naive ISO date/datetime, astronomical years included.
///
/// Mirrors `parse_astronomical_iso_moment`: `datetime.fromisoformat`
/// rejects the astronomical year numbering (`-0550-10-07`) the engine
/// itself emits for BCE moments, so target dates for the time-lord
/// techniques go through this parser instead. Returns
/// `(year, month, day, hour_float)` with seconds folded into the hour
/// fraction. Timezone-aware values are rejected: the techniques compare in
/// the subject's local civil frame, and an explicit offset would silently
/// name a different instant.
///
/// # Errors
///
/// Returns [`KerykeionError::InvalidDateTime`] on unparseable input,
/// out-of-range components, or a timezone-aware value, with the source's
/// message text preserved.
pub fn parse_astronomical_iso_moment(value: &str) -> Result<(i32, u8, u8, f64)> {
    parse_astronomical_iso_moment_with_label(
        value,
        &crate::foundation::utilities::python_repr_str(value),
    )
}

/// Parse a local astronomical ISO moment with a caller-supplied diagnostic label.
///
/// The input string has the same grammar/calendar/range rules as
/// parse_astronomical_iso_moment; the label is used only in errors. A binding
/// can supply the original object's repr (including quoting/non-string values)
/// without changing domain parsing or executing a Python date algorithm.
/// Returns year/month/day/decimal local hour; typed date failures propagate.
pub fn parse_astronomical_iso_moment_with_label(
    value: &str,
    label: &str,
) -> Result<(i32, u8, u8, f64)> {
    let text = value.trim();
    let invalid = || {
        KerykeionError::InvalidDateTime(format!(
            "Invalid target_date {label} (expected ISO YYYY-MM-DD; astronomical year numbering accepted, e.g. '-0550-10-07')."
        ))
    };
    let prefix =
        crate::foundation::calendar_utilities::parse_local_iso_prefix(text).ok_or_else(invalid)?;
    let rest = &text[prefix.end..];
    if !rest.is_empty() {
        return Err(if rest.starts_with(['+', '-', 'Z', 'z']) {
            KerykeionError::InvalidDateTime(format!(
                "target_date {label} must be timezone-naive (pass a bare ISO date, e.g. '2026-06-04')."
            ))
        } else {
            invalid()
        });
    }
    let year = prefix.year as i32;
    let month = prefix.month as u8;
    let day = prefix.day as u8;
    if !(1..=12).contains(&month)
        || prefix.hour > 23
        || prefix.minute > 59
        || prefix.second >= 60.0
        || day == 0
        || day > civil_days_in_month(year, month)
    {
        return Err(KerykeionError::InvalidDateTime(format!(
            "Invalid target_date {label}: date/time component out of range."
        )));
    }
    Ok((year, month, day, prefix.decimal_hour()))
}

/// Captured civil birth fields, independent of positions and chart algorithms.
///
/// Split fields take precedence when `year` is present. Otherwise local ISO,
/// then UTC ISO, supplies an astronomical calendar label without offset
/// conversion. Numeric components are checked against the native calendar's
/// integer capacity; nonfinite hours and absent/unparseable anchors are errors.
#[derive(Debug, Clone, Default)]
pub struct CivilBirthMoment {
    /// Astronomical year, or None for an ISO-only birth label.
    pub year: Option<i64>,
    /// Split month component.
    pub month: Option<i64>,
    /// Split day component.
    pub day: Option<i64>,
    /// Local decimal-hour component before adding minutes and seconds.
    pub hour: Option<f64>,
    /// Local minute component.
    pub minute: Option<f64>,
    /// Optional seconds; otherwise recovered from the local ISO label.
    pub seconds: Option<f64>,
    /// Local ISO birth label, including astronomical years.
    pub local_iso: Option<String>,
    /// ISO-only fallback when no local label exists.
    pub utc_iso: Option<String>,
}

impl From<&crate::foundation::models::Subject> for CivilBirthMoment {
    fn from(subject: &crate::foundation::models::Subject) -> Self {
        Self {
            year: Some(subject.year),
            month: Some(subject.month),
            day: Some(subject.day),
            hour: Some(subject.hour as f64),
            minute: Some(subject.minute as f64),
            seconds: None,
            local_iso: Some(subject.iso_formatted_local_datetime.clone()),
            utc_iso: Some(subject.iso_formatted_utc_datetime.clone()),
        }
    }
}

/// Existing local-anchor grammar projected to typed civil and second fields.
fn civil_anchor_prefix(text: &str) -> Option<(i64, i64, i64, f64, f64)> {
    crate::foundation::calendar_utilities::parse_local_iso_prefix(text)
        .map(|v| (v.year, v.month, v.day, v.decimal_hour(), v.second))
}

impl CivilBirthMoment {
    /// Resolve the captured local birth fields through the existing ISO grammar.
    pub fn resolve(&self) -> Result<(i32, u8, u8, f64)> {
        let components = if let Some(year) = self.year {
            let missing = |name| {
                KerykeionError::InvalidDateTime(format!(
                    "Subject birth-date component {name} is missing."
                ))
            };
            let second = self.seconds.unwrap_or_else(|| {
                self.local_iso
                    .as_deref()
                    .and_then(civil_anchor_prefix)
                    .map_or(0.0, |v| v.4)
            });
            (
                year,
                self.month.ok_or_else(|| missing("month"))?,
                self.day.ok_or_else(|| missing("day"))?,
                self.hour.ok_or_else(|| missing("hour"))?
                    + self.minute.ok_or_else(|| missing("minute"))? / 60.0
                    + second / 3600.0,
            )
        } else {
            let iso = self.local_iso.as_deref().filter(|text| !text.is_empty())
                .or(self.utc_iso.as_deref()).ok_or_else(|| KerykeionError::InvalidDateTime(
                    "Subject carries neither birth-date components nor an ISO timestamp — cannot anchor a time-lord timeline (midpoint composites have no single moment in time).".into()))?;
            let (year, month, day, hour, _) = civil_anchor_prefix(iso).ok_or_else(|| {
                KerykeionError::InvalidDateTime(format!(
                    "Cannot parse the subject's ISO timestamp {}.",
                    crate::foundation::utilities::python_repr_str(iso)
                ))
            })?;
            (year, month, day, hour)
        };
        let capacity = |field| {
            KerykeionError::InvalidDateTime(format!(
                "subject {field} is outside native calendar integer capacity"
            ))
        };
        if !components.3.is_finite() {
            return Err(KerykeionError::InvalidDateTime(
                "subject civil hour must be finite".into(),
            ));
        }
        let year = i32::try_from(components.0).map_err(|_| capacity("year"))?;
        let month = u8::try_from(components.1).map_err(|_| capacity("month"))?;
        let day = u8::try_from(components.2).map_err(|_| capacity("day"))?;
        for (name, value) in [("hour", self.hour), ("minute", self.minute)] {
            if value.is_some_and(|value| !(0.0..=255.0).contains(&value)) {
                return Err(capacity(name));
            }
        }
        Ok((year, month, day, components.3))
    }
}

/// Local (wall-clock) birth/anchor components of a subject.
///
/// Mirrors `resolve_subject_local_moment`: returns
/// `(year, month, day, hour_float)` without ever building a `datetime`, so
/// BCE subjects work. Seconds are retained in the hour fraction: the
/// subject model carries no split seconds field, so they are recovered
/// from the local ISO timestamp (which preserves them).
///
/// The source ISO-only and midpoint-composite arms have no counterpart by
/// construction: `Subject` always carries split components, and return /
/// Davison subjects recast through `create_subject`, so there is no ISO-only
/// subject type to refuse.
///
/// # Errors
///
/// Split model integers are checked in year/month/day/hour/minute order against
/// this calendar service's i32 year and u8 component capacity. An out-of-capacity
/// field returns [`KerykeionError::InvalidDateTime`] without changing the model.
/// This boundary does not normalize or impose additional civil-date ranges;
/// downstream calculations retain their own existing calendar validation.
pub fn subject_local_moment(
    subject: &crate::foundation::models::Subject,
) -> Result<(i32, u8, u8, f64)> {
    CivilBirthMoment::from(subject).resolve()
}

/// Current wall-clock time in the subject's own timezone, as a naive datetime.
///
/// Mirrors `resolve_subject_local_now`: time-lord timelines are built from
/// the subject's *local* birth moment, so "which period contains today"
/// must compare against today in that same local frame. Falls back to UTC
/// when the subject carries no usable timezone. Current standalone host paths
/// supply timezone data; unreadable/corrupt selected data propagates explicitly.
/// No embedded database is used for this current-moment service.
pub fn subject_local_now(
    subject: &crate::foundation::models::Subject,
) -> Result<chrono::NaiveDateTime> {
    clock::native_local_now(
        subject,
        &crate::foundation::host_timezone::HostTimezonePaths::from_environment(),
    )
}

/// Read subject-local now through the existing host owner and a lazy UTC service.
/// The current selected path/key lookup and fallback order is unchanged; no
/// clock sample is taken here before the shared policy selects its now stage.
///
/// # Errors
///
/// The same checked timezone IO/data failures as [`subject_local_now`].
pub fn subject_local_now_with_clock(
    subject: &crate::foundation::models::Subject,
    clock: impl Fn() -> chrono::DateTime<chrono::Utc>,
) -> Result<chrono::NaiveDateTime> {
    clock::native_local_now_with_clock(
        subject,
        &crate::foundation::host_timezone::HostTimezonePaths::from_environment(),
        clock,
    )
}

/// Shared clock application policy and native host/default primitives.
pub mod clock;

#[cfg(test)]
mod tests {

    #[test]
    fn civil_failure_retains_first_invalid_field_and_calendar_bound() {
        use crate::foundation::error::CivilComponentError;
        assert_eq!(
            super::source_civil_component_failure(0, 13, 40, 25, 60, 60),
            Some(CivilComponentError::Year { value: 0 })
        );
        assert_eq!(
            super::source_civil_component_failure(2000, 13, 40, 25, 60, 60),
            Some(CivilComponentError::Month { value: 13 })
        );
        assert_eq!(
            super::source_civil_component_failure(2000, 2, 30, 25, 60, 60),
            Some(CivilComponentError::Day {
                year: 2000,
                month: 2,
                value: 30,
                maximum: 29
            })
        );
        assert_eq!(
            super::source_civil_component_failure(2000, 2, 29, 25, 60, 60),
            Some(CivilComponentError::Hour { value: 25 })
        );
        assert!(super::source_civil_component_failure(2000, 2, 29, 23, 59, 59).is_none());
    }
    #[test]
    fn iso_end_of_day_uses_checked_next_date_only_in_the_new_profile() {
        let midnight =
            parse_iso_display_moment("2023-12-31T24:00:00+01:00", IsoDisplayProfile::Python314)
                .unwrap();
        assert_eq!(
            midnight.civil,
            NaiveDate::from_ymd_opt(2024, 1, 1)
                .unwrap()
                .and_hms_opt(0, 0, 0)
                .unwrap()
        );
        assert_eq!(midnight.offset_microseconds, Some(3_600_000_000));
        for profile in [IsoDisplayProfile::Python312, IsoDisplayProfile::Python313] {
            assert!(parse_iso_display_moment("2023-01-01T24:00:00", profile).is_err());
        }
        assert!(matches!(
            parse_iso_fields("2023-01-01T24:01:00", true, IsoDisplayProfile::Python314),
            Err(IsoParseDiagnostic::EndOfDay)
        ));
    }

    #[test]
    fn calendar_leap_shared_typed_boundaries() {
        for year in [
            i32::MIN,
            -400,
            -100,
            -4,
            -1,
            0,
            1,
            4,
            100,
            400,
            1900,
            2000,
            i32::MAX,
        ] {
            let expected = if year < 1 {
                year.rem_euclid(4) == 0
            } else {
                year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
            };
            assert_eq!(super::civil_leap_year(year), expected);
        }
    }

    #[test]
    fn calendar_leap_shared_short_circuit_and_errors() {
        let mut calls = Vec::new();
        let leap = super::calendar_leap_rule(
            &2000,
            true,
            |year, divisor, nonzero| {
                calls.push((divisor, nonzero));
                Ok::<_, &str>(if nonzero {
                    year % divisor != 0
                } else {
                    year % divisor == 0
                })
            },
            |value| Ok(*value),
        );
        assert_eq!(leap, Ok(true));
        assert_eq!(calls, [(4, false), (100, true), (400, false)]);
        let mut calls = Vec::new();
        let failed = super::calendar_leap_rule(
            &2000,
            true,
            |_, divisor, nonzero| {
                calls.push((divisor, nonzero));
                if divisor == 100 {
                    Err("original century error")
                } else {
                    Ok(true)
                }
            },
            |value| Ok(*value),
        );
        assert_eq!(failed, Err("original century error"));
        assert_eq!(calls, [(4, false), (100, true)]);
        let mut calls = Vec::new();
        assert_eq!(
            super::calendar_leap_rule(
                &0,
                false,
                |_, divisor, nonzero| {
                    calls.push((divisor, nonzero));
                    Ok::<_, &str>(true)
                },
                |value| Ok(*value)
            ),
            Ok(true)
        );
        assert_eq!(calls, [(4, false)]);
    }

    use super::*;
    use chrono::Timelike;

    #[test]
    fn julian_weekday_shared_policy_orders_capture_and_failures() {
        struct Host(std::cell::RefCell<Vec<&'static str>>, &'static str);
        impl JulianWeekday for Host {
            type Number = f64;
            type Index = i64;
            type Floor = ();
            type Error = &'static str;
            fn prepare_floor(&self) -> std::result::Result<(), Self::Error> {
                self.0.borrow_mut().push("capture");
                if self.1 == "capture" {
                    Err("stop")
                } else {
                    Ok(())
                }
            }
            fn add_half(&self, value: f64) -> std::result::Result<f64, Self::Error> {
                self.0.borrow_mut().push("add");
                Ok(value + 0.5)
            }
            fn floor_int(&self, (): (), value: f64) -> std::result::Result<i64, Self::Error> {
                self.0.borrow_mut().push("floor-int");
                if self.1 == "floor-int" {
                    Err("stop")
                } else {
                    Ok(value.floor() as i64)
                }
            }
            fn modulo_seven(&self, value: i64) -> std::result::Result<i64, Self::Error> {
                self.0.borrow_mut().push("modulo");
                Ok(value.rem_euclid(7))
            }
        }
        for (failure, expected) in [
            ("capture", vec!["capture"]),
            ("floor-int", vec!["capture", "add", "floor-int"]),
            ("", vec!["capture", "add", "floor-int", "modulo"]),
        ] {
            let host = Host(Default::default(), failure);
            let result = julian_weekday_index(&host, -2.5);
            assert_eq!(
                result,
                if failure.is_empty() {
                    Ok(5)
                } else {
                    Err("stop")
                }
            );
            assert_eq!(*host.0.borrow(), expected);
        }
    }

    #[test]
    fn julian_and_civil_weekday_native_boundaries_keep_domains() {
        for (jd, name) in [
            (-1.5, "Sunday"),
            (-0.50001, "Sunday"),
            (-0.5, "Monday"),
            (0.49999, "Monday"),
            (0.5, "Tuesday"),
            (2451545.0, "Saturday"),
        ] {
            assert_eq!(weekday_from_julian_day(jd), name);
        }
        assert_eq!(
            weekday_from_local_iso("0001-01-01T00:00:00").unwrap(),
            "Monday"
        );
        assert_eq!(
            weekday_from_local_iso("9999-12-31T23:59:59").unwrap(),
            "Friday"
        );
    }

    fn utc(year: i32, month: u32, day: u32, hour: u32, minute: u32, second: u32) -> DateTime<Utc> {
        chrono::NaiveDate::from_ymd_opt(year, month, day)
            .unwrap()
            .and_hms_opt(hour, minute, second)
            .unwrap()
            .and_utc()
    }

    #[test]
    fn compact_week_and_unicode_local_shapes_reuse_the_existing_grammar() {
        for (value, expected) in [
            ("20230615", "2023-06-15 00:00:00"),
            ("2023-W24-4", "2023-06-15 00:00:00"),
            ("2020-W53-7", "2021-01-03 00:00:00"),
            ("2023-06-15🌓14:30:12", "2023-06-15 14:30:12"),
        ] {
            let parsed = parse_iso_display_moment(value, IsoDisplayProfile::Python312).unwrap();
            assert_eq!(parsed.civil.to_string(), expected);
            assert_eq!(parsed.offset_microseconds, None);
        }
        for value in [
            "20230229",
            "2021-W53-1",
            "2023-W24-0",
            "2023-06-15🌓🌓14:30:12",
        ] {
            assert!(parse_iso_display_moment(value, IsoDisplayProfile::Python312).is_err());
        }
        // The existing strict helper mode keeps its compact/week date grammar.
        // Public UTC preparation uses the same permissive normalizer as display;
        // these direct false-mode checks retain their separate strict contract.
        for value in ["20230615", "2023-W24-4"] {
            let prepared = iso_source_shape(value, false).unwrap();
            let parsed = parse_iso_fields(value, false, IsoDisplayProfile::Python312).unwrap();
            assert_eq!(
                parsed.civil,
                prepared
                    .checked(IsoDisplayProfile::Python312)
                    .unwrap()
                    .civil
            );
            assert_eq!(parsed.civil.to_string(), "2023-06-15 00:00:00");
            assert_eq!(parsed.offset_microseconds, None);
        }
        assert!(iso_source_shape("2023-06-15🌓14:30:12", false).is_err());
        assert!(
            parse_iso_fields("2023-06-15🌓14:30:12", false, IsoDisplayProfile::Python312).is_err()
        );
    }

    #[test]
    fn local_iso_display_preserves_civil_offset_and_explicit_primitive_profiles() {
        let local = parse_iso_display_moment(
            "2023-06-15 00:30:12.123456+01:30",
            IsoDisplayProfile::Python312,
        )
        .unwrap();
        assert_eq!(local.civil.to_string(), "2023-06-15 00:30:12.123456");
        assert_eq!(local.offset_microseconds, Some(5_400_000_000));
        assert_eq!(
            parse_iso_utc_moment("2023-06-15 00:30:12.123456+01:30")
                .unwrap()
                .to_string(),
            "2023-06-14 23:00:12.123456 UTC"
        );
        assert_eq!(
            parse_iso_display_moment("2023-06-15", IsoDisplayProfile::Python312)
                .unwrap()
                .offset_microseconds,
            None
        );
        for (profile, zero, partial) in [
            (IsoDisplayProfile::Python312, 0, true),
            (IsoDisplayProfile::Python313, 500_000, true),
            (IsoDisplayProfile::Python314, 500_000, false),
        ] {
            assert_eq!(
                parse_iso_display_moment("2023-06-15T00:00:00+00:00:00.5", profile)
                    .unwrap()
                    .offset_microseconds,
                Some(zero)
            );
            assert_eq!(
                parse_iso_display_moment("2023-06-15T00:00:00+01.5", profile).is_ok(),
                partial
            );
        }
        for value in [
            "2023-02-30T00:00:00",
            "2023-01-01T00:00:60",
            "2023-01-01T00:00:00+é01",
        ] {
            assert!(parse_iso_display_moment(value, IsoDisplayProfile::Python312).is_err());
        }
        assert!(IsoDisplayProfile::for_python(3, 15).is_none());
    }

    #[test]
    fn native_iso_display_parser_retains_source_datetime_boundaries_and_awareness() {
        let naive =
            parse_iso_display_moment("2023W244🌓143000,1234567", IsoDisplayProfile::Python314)
                .unwrap();
        assert_eq!(naive.civil.nanosecond(), 123456000);
        assert_eq!(naive.offset_microseconds, None);
        let aware = parse_iso_display_moment(
            "2023W244T143000,1234567+01:00",
            IsoDisplayProfile::Python314,
        )
        .unwrap();
        assert_eq!(aware.civil.nanosecond(), 123456000);
        assert_eq!(aware.offset_microseconds, Some(3_600_000_000));
        for invalid in [
            "bad",
            "0000-01-01",
            "-0550-10-07",
            "2023-06-15T14:30:60",
            "2023-06-15T14:30:00z",
        ] {
            assert!(parse_iso_display_moment(invalid, IsoDisplayProfile::Python314).is_err());
        }
    }

    #[test]
    fn parse_iso_utc_moment_accepts_pin_shapes() {
        // Retained extended forms accepted by the source conversion.
        let expected = utc(2023, 6, 15, 14, 30, 0);
        for raw in [
            "2023-06-15T14:30:00Z",
            "2023-06-15T14:30:00+00:00",
            "2023-06-15T14:30:00",
            "2023-06-15 14:30:00",
            "2023-06-15T16:30:00+02:00",
            "2023-06-15 14:30:00+00:00",
        ] {
            assert_eq!(parse_iso_utc_moment(raw).unwrap(), expected, "{raw}");
        }
        // Milliseconds parse (truncated downstream, like the pin).
        assert_eq!(
            parse_iso_utc_moment("2023-06-15T14:30:00.987Z").unwrap(),
            utc(2023, 6, 15, 14, 30, 0) + chrono::Duration::milliseconds(987),
        );
        // Date-only means midnight UTC.
        assert_eq!(
            parse_iso_utc_moment("2023-06-15").unwrap(),
            utc(2023, 6, 15, 0, 0, 0)
        );
    }

    #[test]
    fn parse_iso_utc_moment_refuses_with_pin_text() {
        // The contract is the pin's prefix + trailing sentence; the parse
        // detail is parser-owned.
        for raw in [
            "not-a-date",
            "",
            "2023-13-45T99:99:99Z",
            "2023-06-15T14:30:00z",
        ] {
            let error = parse_iso_utc_moment(raw).unwrap_err().to_string();
            assert!(
                error.starts_with(&format!("Invalid ISO UTC timestamp '{raw}':")),
                "{raw}: {error}"
            );
            assert!(
                error.ends_with("Expected an ISO 8601 datetime such as '2023-06-15T14:30:00Z'."),
                "{raw}: {error}"
            );
        }
    }

    #[test]
    fn utc_to_local_applies_longitude_lmt_only_on_lmt_records() {
        let rome: Tz = "Europe/Rome".parse().unwrap();
        // Pre-1902: the IANA LMT record gives way to longitude mean time.
        let wall = utc_to_local_with_longitude_lmt(utc(1800, 1, 1, 12, 0, 0), rome, 12.5);
        assert_eq!(wall.hour(), 12);
        assert_eq!(wall.minute(), 50);
        assert_eq!(wall.offset().local_minus_utc(), 3000);
        // Modern zones convert plainly.
        let wall = utc_to_local_with_longitude_lmt(utc(2023, 10, 29, 0, 30, 0), rome, 12.5);
        assert_eq!((wall.hour(), wall.minute()), (2, 30));
        assert_eq!(wall.offset().local_minus_utc(), 7200);
        let kathmandu: Tz = "Asia/Kathmandu".parse().unwrap();
        let wall = utc_to_local_with_longitude_lmt(utc(2023, 1, 15, 12, 0, 0), kathmandu, 85.3);
        assert_eq!((wall.hour(), wall.minute()), (17, 45));
        assert_eq!(wall.offset().local_minus_utc(), 5 * 3600 + 45 * 60);
    }

    #[test]
    fn resolve_moment_with_offset_attaches_directly() {
        // Fall-back fold wall time: no re-localization, the offset wins.
        let moment = resolve_moment_with_offset((2023, 10, 29, 2, 30, 0), 7200).unwrap();
        assert_eq!(moment.local_iso, "2023-10-29T02:30:00+02:00");
        assert_eq!(moment.utc_iso, "2023-10-29T00:30:00+00:00");
        assert_eq!(moment.julian_day, 2460246.5208333335);
        // A wall time inside the spring-forward gap resolves too (it names a
        // real instant once the offset is given, which the wall path refuses).
        let moment = resolve_moment_with_offset((2023, 3, 26, 2, 30, 0), 7200).unwrap();
        assert_eq!(moment.local_iso, "2023-03-26T02:30:00+02:00");
        assert_eq!(moment.utc_iso, "2023-03-26T00:30:00+00:00");
        // Longitude-LMT wall time from the UTC conversion path.
        let moment = resolve_moment_with_offset((1800, 1, 1, 12, 50, 0), 3000).unwrap();
        assert_eq!(moment.local_iso, "1800-01-01T12:50:00+00:50");
        assert_eq!(moment.utc_iso, "1800-01-01T12:00:00+00:00");
        assert_eq!(moment.julian_day, 2378497.0);
        // Unrepresentable UTC instants fail with the shared boundary error
        // (UTC = wall − offset, so a positive offset pushes year-1 walls
        // below 1 CE and a negative one pushes year-9999 walls past it).
        assert!(resolve_moment_with_offset((1, 1, 1, 0, 30, 0), 5 * 3600).is_err());
        assert!(resolve_moment_with_offset((9999, 12, 31, 23, 0, 0), -5 * 3600).is_err());
    }

    #[test]
    fn check_iso_round_trip_guards_double_dst_drift() {
        let source = utc(1941, 7, 6, 0, 30, 0);
        assert!(
            check_iso_round_trip(
                2430181.5208333335,
                &source,
                "1941-07-06T00:30:00Z",
                "Europe/London"
            )
            .is_ok()
        );
        let error = check_iso_round_trip(
            2430181.5208333335 + 3700.0 / 86_400.0,
            &source,
            "1941-07-06T00:30:00Z",
            "Europe/London",
        )
        .unwrap_err()
        .to_string();
        assert!(error.contains("double summer time"), "{error}");
        assert!(
            error.contains("1941-07-06T00:30:00Z in Europe/London"),
            "{error}"
        );
    }
    /// Own a real selected TZif under an existing key outside the checkout.
    struct MomentHostZone {
        directory: std::path::PathBuf,
        file: std::path::PathBuf,
    }
    impl MomentHostZone {
        /// Copy only the specified data; unavailable inputs fail fixture setup.
        fn new(source: &str, key: &str) -> Self {
            use std::sync::atomic::{AtomicUsize, Ordering};
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let directory = std::env::temp_dir().join(format!(
                "kerykeion-resolve-moment-{}-{stamp}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            let file = directory.join(key);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::copy(
                std::path::Path::new("/usr/share/zoneinfo").join(source),
                &file,
            )
            .unwrap();
            Self { directory, file }
        }
        /// Select just the owned directory, with no ambient/package fallback.
        fn paths(&self) -> crate::foundation::host_timezone::HostTimezonePaths {
            crate::foundation::host_timezone::HostTimezonePaths::from_python_tzpath(Some(
                self.directory.as_os_str(),
            ))
        }
    }
    impl Drop for MomentHostZone {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.directory);
        }
    }

    /// Components fail before path/key effects; checked selected data/IO causes
    /// survive until the low-level helper's existing public DTO projection.
    #[test]
    fn resolve_moment_host_validation_and_selected_errors_keep_order() {
        use crate::foundation::host_timezone::{HostTimezoneError, HostTimezonePaths};
        use iso_local::HostPreparationError;
        use std::error::Error;
        for components in [(2024, 13, 1, 12, 0, 0), (0, 1, 1, 12, 0, 0)] {
            let error = resolve_moment_using(components, "Missing/Zone", 12.5, None, |_| {
                panic!("component validation must precede path selection")
            })
            .unwrap_err();
            assert!(matches!(
                error,
                HostPreparationError::Conversion(KerykeionError::InvalidDateTime(_))
            ));
        }
        for key in ["Etc/UTC", "../UTC"] {
            let empty = HostTimezonePaths::from_python_tzpath(Some(std::ffi::OsStr::new("")));
            let calls = std::cell::Cell::new(0);
            let error = resolve_moment_using((2024, 1, 1, 12, 0, 0), key, 12.5, None, |key| {
                calls.set(calls.get() + 1);
                moment_host_zone(&empty, key)
            })
            .unwrap_err();
            assert!(
                matches!(&error, HostPreparationError::Lookup { key: original, .. } if original == key)
            );
            assert_eq!(
                moment_host_error(error),
                KerykeionError::UnknownTimezone(key.into())
            );
            assert_eq!(calls.get(), 1);
        }
        let selected = MomentHostZone::new("Etc/UTC", "Etc/UTC");
        let fallback = MomentHostZone::new("Etc/UTC", "Etc/UTC");
        std::fs::write(&selected.file, b"owned invalid TZif bytes").unwrap();
        let mut paths = selected.paths();
        paths.directories.push(fallback.directory.clone());
        let error = resolve_moment_using((2024, 1, 1, 12, 0, 0), "Etc/UTC", 12.5, None, |key| {
            moment_host_zone(&paths, key)
        })
        .unwrap_err();
        let HostPreparationError::Lookup {
            key,
            cause: HostTimezoneError::InvalidTzif { message, bytes },
        } = &error
        else {
            panic!("selected corrupt TZif must not fall through");
        };
        assert_eq!(key, "Etc/UTC");
        assert_eq!(bytes, b"owned invalid TZif bytes");
        let message = message.clone();
        assert_eq!(
            moment_host_error(error),
            KerykeionError::InvalidConfiguration(message)
        );
        let io = std::io::Error::from_raw_os_error(13);
        let detail = io.to_string();
        let error = resolve_moment_using((2024, 1, 1, 12, 0, 0), "Etc/UTC", 12.5, None, |key| {
            Err(HostPreparationError::Lookup {
                key: key.into(),
                cause: HostTimezoneError::Io {
                    error: io,
                    path: selected.file.clone(),
                },
            })
        })
        .unwrap_err();
        assert_eq!(
            error
                .source()
                .unwrap()
                .source()
                .unwrap()
                .downcast_ref::<std::io::Error>()
                .unwrap()
                .raw_os_error(),
            Some(13)
        );
        assert_eq!(
            moment_host_error(error),
            KerykeionError::from_io(
                selected.file.to_string_lossy(),
                detail,
                std::io::Error::from_raw_os_error(13)
            )
        );
    }

    /// Actual moment continuation keeps the selected file after it is removed,
    /// and its exact ISO/JD result comes from that offset rather than key tables.
    #[test]
    fn resolve_moment_host_retains_owned_reader_for_exact_iso_and_jd() {
        let zone = MomentHostZone::new("Etc/GMT-2", "Etc/UTC");
        let calls = std::cell::Cell::new(0);
        let result = resolve_moment_using((2024, 1, 1, 12, 34, 56), "Etc/UTC", 12.5, None, |key| {
            calls.set(calls.get() + 1);
            let selected = moment_host_zone(&zone.paths(), key)?;
            std::fs::remove_file(&zone.file).unwrap();
            Ok(selected)
        })
        .unwrap();
        assert_eq!(calls.get(), 1);
        assert!(!zone.file.exists());
        assert_eq!(result.local_iso, "2024-01-01T12:34:56+02:00");
        assert_eq!(result.utc_iso, "2024-01-01T10:34:56+00:00");
        assert_eq!(
            result.julian_day,
            julian_day_from_utc(2024, 1, 1, 10, 34, 56, 0)
        );
    }

    /// Host localization reuses birth fold/gap/LMT and CE finishing policy,
    /// including the low-level helper's legacy absence of an upper-year guard.
    #[test]
    fn resolve_moment_host_reuses_birth_choices_lmt_and_legacy_ce_domain() {
        let rome = MomentHostZone::new("Europe/Rome", "Europe/Rome");
        for (components, expected_error) in [
            ((2023, 10, 29, 2, 30, 0), "fold"),
            ((2023, 3, 26, 2, 30, 0), "gap"),
        ] {
            let error = resolve_moment_using(components, "Europe/Rome", 12.5, None, |key| {
                moment_host_zone(&rome.paths(), key)
            })
            .unwrap_err();
            assert!(matches!(
                (expected_error, moment_host_error(error)),
                ("fold", KerykeionError::AmbiguousWallTime(_))
                    | ("gap", KerykeionError::NonexistentWallTime(_))
            ));
            for (choice, offset) in [(true, 7200), (false, 3600)] {
                let actual =
                    resolve_moment_using(components, "Europe/Rome", 12.5, Some(choice), |key| {
                        moment_host_zone(&rome.paths(), key)
                    })
                    .unwrap();
                assert_eq!(
                    actual,
                    resolve_moment_with_offset(components, offset).unwrap()
                );
            }
        }
        for (source, components, longitude, offset) in [
            ("America/New_York", (1850, 1, 1, 12, 0, 0), 12.5, 3000),
            ("Europe/Rome", (1880, 1, 1, 12, 0, 0), 30.0, 2996),
        ] {
            let zone = MomentHostZone::new(source, "Europe/Rome");
            let actual = resolve_moment_using(components, "Europe/Rome", longitude, None, |key| {
                moment_host_zone(&zone.paths(), key)
            })
            .unwrap();
            assert_eq!(
                actual,
                resolve_moment_with_offset(components, offset).unwrap()
            );
        }
        let zone = MomentHostZone::new("Etc/UTC", "Etc/UTC");
        let components = (10000, 1, 1, 12, 0, 0);
        let actual = resolve_moment_using(components, "Etc/UTC", 0.0, None, |key| {
            moment_host_zone(&zone.paths(), key)
        })
        .unwrap();
        let naive = validate_civil_components(10000, 1, 1, 12, 0, 0).unwrap();
        let local = FixedOffset::east_opt(0)
            .unwrap()
            .from_local_datetime(&naive)
            .single()
            .unwrap();
        assert_eq!(actual, birth_conversion::native_ce(local, false).unwrap());
        let east = MomentHostZone::new("Etc/GMT-2", "Etc/UTC");
        let error = resolve_moment_using((1, 1, 1, 0, 30, 0), "Etc/UTC", 0.0, None, |key| {
            moment_host_zone(&east.paths(), key)
        })
        .unwrap_err();
        assert!(matches!(
            moment_host_error(error),
            KerykeionError::UnrepresentableInstant(_)
        ));
    }

    #[test]
    fn utc_iso_uses_retained_single_scalar_separator_grammar() {
        let raw = "2023-06-15🌓14:30:12";
        let expected = utc(2023, 6, 15, 14, 30, 12);
        assert_eq!(parse_iso_utc_moment(raw).unwrap(), expected);
        let local = parse_iso_display_moment(raw, IsoDisplayProfile::Python312).unwrap();
        assert_eq!(local.civil, expected.naive_utc());
        assert_eq!(local.offset_microseconds, None);
        assert!(parse_iso_utc_moment("2023-06-15🌓🌓14:30:12").is_err());
    }

    #[test]
    fn utc_iso_reuses_retained_fractional_offset_profile() {
        // These inputs already exercise the Source 3.12 standalone primitive.
        for (raw, expected, micros) in [
            (
                "2023-06-15🌓14:30:12.123456+01:30:15.5",
                utc(2023, 6, 15, 12, 59, 56),
                623_456,
            ),
            (
                "2023-06-15T14:30:12.123456789+01:30:15",
                utc(2023, 6, 15, 12, 59, 57),
                123_456,
            ),
            (
                "2023-06-15T14:30:12+01:30:15.125",
                utc(2023, 6, 15, 12, 59, 56),
                875_000,
            ),
            (
                "2023-06-15T14:30:12-00:00:15.000001",
                utc(2023, 6, 15, 14, 30, 27),
                1,
            ),
            (
                "2023-06-15T14:30:12+00:00:00.5",
                utc(2023, 6, 15, 14, 30, 12),
                0,
            ),
            (
                "2023-06-15T14:30:12+01.5",
                utc(2023, 6, 15, 13, 30, 11),
                500_000,
            ),
            (
                "2023-06-15T14:30:12+0130.5",
                utc(2023, 6, 15, 13, 0, 11),
                500_000,
            ),
            (
                "2023-06-15T14:30:12+01:30.5",
                utc(2023, 6, 15, 13, 0, 11),
                500_000,
            ),
        ] {
            assert_eq!(
                parse_iso_utc_moment(raw).unwrap(),
                expected + chrono::Duration::microseconds(micros),
                "{raw}"
            );
        }
        assert!(matches!(
            parse_iso_native("2023-06-15T14:30:12").unwrap(),
            iso_preparation::NativeMoment::Naive(_)
        ));
        assert!(matches!(
            parse_iso_native("2023-06-15T14:30:12+00:00:00.5").unwrap(),
            iso_preparation::NativeMoment::Aware(_)
        ));
        // The same existing primitive rejects datetime-invalid civil values;
        // UTC preparation retains its original application error wrapper.
        for raw in [
            "0000-01-01",
            "2023-06-15T14:30:60",
            "2023-01-01T00:00:00z",
            "2023-01-01T00:00:00+99:00",
            "2023-01-01T00:00:00+é01",
            "2023-01-01T00:00:00+0100rogue",
        ] {
            let detail = match raw {
                "0000-01-01" => "year 0 is out of range".to_owned(),
                "2023-06-15T14:30:60" => "second must be in 0..59".to_owned(),
                "2023-01-01T00:00:00+99:00" => {
                    "offset must be a timedelta strictly between -timedelta(hours=24) \
                     and timedelta(hours=24), not datetime.timedelta(days=4, seconds=10800)."
                        .to_owned()
                }
                _ => format!("Invalid isoformat string: '{raw}'"),
            };
            assert_eq!(
                parse_iso_utc_moment(raw).unwrap_err(),
                KerykeionError::InvalidConfiguration(format!(
                    "Invalid ISO UTC timestamp '{raw}': {detail}. \
                     Expected an ISO 8601 datetime such as '2023-06-15T14:30:00Z'."
                )),
                "{raw}"
            );
        }
    }

    #[test]
    fn utc_iso_parser_diagnostics_match_retained_312_errors() {
        let manifest: serde_json::Value = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/validation/manifests/rust-core/iso-grammar-cases.json"
        )))
        .unwrap();
        let cases = manifest["runtime_errors"]["3.12"].as_object().unwrap();
        assert_eq!(cases.len(), 11);
        for (raw, case) in cases {
            let expected = case["error"].as_str().unwrap();
            assert_eq!(
                parse_iso_utc_moment(raw).unwrap_err(),
                KerykeionError::InvalidConfiguration(expected.to_owned()),
                "{raw:?}"
            );
        }
    }

    #[test]
    fn utc_iso_parser_diagnostics_keep_unclassified_detail() {
        // Keep these existing component operands under the now-established
        // stdlib detail contract; the original wrapper and assertions remain.
        for raw in [
            "0000-01-01",
            "2023-02-30T00:00:00",
            "2023-01-01T24:00:00",
            "2023-06-15T14:30:60",
            "2023-01-01T00:00:00+99:00",
        ] {
            let detail = match raw {
                "0000-01-01" => "year 0 is out of range",
                "2023-02-30T00:00:00" => "day is out of range for month",
                "2023-01-01T24:00:00" => "hour must be in 0..23",
                "2023-06-15T14:30:60" => "second must be in 0..59",
                _ => {
                    "offset must be a timedelta strictly between -timedelta(hours=24) \
                      and timedelta(hours=24), not datetime.timedelta(days=4, seconds=10800)."
                }
            };
            assert_eq!(
                parse_iso_utc_moment(raw).unwrap_err(),
                KerykeionError::InvalidConfiguration(format!(
                    "Invalid ISO UTC timestamp '{raw}': {detail}. \
                     Expected an ISO 8601 datetime such as '2023-06-15T14:30:00Z'."
                )),
                "{raw}"
            );
        }
    }

    #[test]
    fn display_iso_parser_diagnostics_remain_unchanged() {
        for raw in ["", "bad", "2023-13-01", "2023-06-15T14:30:60"] {
            assert_eq!(
                parse_iso_display_moment(raw, IsoDisplayProfile::Python312).unwrap_err(),
                KerykeionError::InvalidDateTime(format!(
                    "Invalid ISO datetime: {}",
                    crate::foundation::utilities::python_repr_str(raw)
                )),
                "{raw:?}"
            );
        }
    }

    #[test]
    fn utc_iso_normal_errors_follow_312_component_priority() {
        // CPython 3.12 checks complete lexical input, timezone bounds, date,
        // then clock. These are primitive contracts, not oracle execution.
        let offset = |repr: &str| {
            format!(
                "offset must be a timedelta strictly between -timedelta(hours=24) \
                 and timedelta(hours=24), not {repr}."
            )
        };
        for (raw, detail) in [
            ("0000-01-01", "year 0 is out of range".to_owned()),
            ("2023-00-01", "month must be in 1..12".to_owned()),
            ("2023-13-01", "month must be in 1..12".to_owned()),
            ("2023-01-00", "day is out of range for month".to_owned()),
            ("2023-02-29", "day is out of range for month".to_owned()),
            ("2023-01-01T24:00:00", "hour must be in 0..23".to_owned()),
            ("2023-01-01T00:60:00", "minute must be in 0..59".to_owned()),
            ("2023-01-01T00:00:60", "second must be in 0..59".to_owned()),
            ("0000-13-32", "year 0 is out of range".to_owned()),
            ("2023-13-32", "month must be in 1..12".to_owned()),
            ("2023-01-01T24:60:60", "hour must be in 0..23".to_owned()),
            ("2023-01-01T00:60:60", "minute must be in 0..59".to_owned()),
            ("2023-13-01T24:00:00", "month must be in 1..12".to_owned()),
            (
                "2023-13-01Tbad",
                "Invalid isoformat string: '2023-13-01Tbad'".to_owned(),
            ),
            (
                "2023-01-01T24:00:00z",
                "Invalid isoformat string: '2023-01-01T24:00:00z'".to_owned(),
            ),
            (
                "2023-01-01T24:00:00+01:AA",
                "Invalid isoformat string: '2023-01-01T24:00:00+01:AA'".to_owned(),
            ),
            (
                "2023-01-01T00:00:00+24:00",
                offset("datetime.timedelta(days=1)"),
            ),
            (
                "2023-01-01T00:00:00-24:00",
                offset("datetime.timedelta(days=-1)"),
            ),
            (
                "2023-01-01T00:00:00+24:00:00.000001",
                offset("datetime.timedelta(days=1, microseconds=1)"),
            ),
            (
                "2023-13-01T24:60:60+24:00",
                offset("datetime.timedelta(days=1)"),
            ),
            (
                "2023-01-01T00:00:00+99:00",
                offset("datetime.timedelta(days=4, seconds=10800)"),
            ),
        ] {
            assert_eq!(
                parse_iso_utc_moment(raw).unwrap_err(),
                KerykeionError::InvalidConfiguration(format!(
                    "Invalid ISO UTC timestamp '{raw}': {detail}. \
                     Expected an ISO 8601 datetime such as '2023-06-15T14:30:00Z'."
                )),
                "{raw}"
            );
        }
    }

    #[test]
    fn utc_iso_normal_offsets_retain_normalization_and_profiles() {
        for (raw, expected, offset) in [
            (
                "2023-01-01T00:00:00+00:60",
                utc(2022, 12, 31, 23, 0, 0),
                3_600_000_000,
            ),
            (
                "2023-01-01T00:00:00+00:00:60",
                utc(2022, 12, 31, 23, 59, 0),
                60_000_000,
            ),
            (
                "2023-01-01T00:00:00+23:59:59.999999",
                utc(2022, 12, 31, 0, 0, 0) + chrono::Duration::microseconds(1),
                86_399_999_999,
            ),
        ] {
            assert_eq!(parse_iso_utc_moment(raw).unwrap(), expected, "{raw}");
            assert_eq!(
                parse_iso_display_moment(raw, IsoDisplayProfile::Python312)
                    .unwrap()
                    .offset_microseconds,
                Some(offset),
                "{raw}"
            );
        }
        for (profile, offset) in [
            (IsoDisplayProfile::Python312, 0),
            (IsoDisplayProfile::Python313, 500_000),
            (IsoDisplayProfile::Python314, 500_000),
        ] {
            assert_eq!(
                parse_iso_display_moment("2023-01-01T00:00:00+00:00:00.5", profile)
                    .unwrap()
                    .offset_microseconds,
                Some(offset)
            );
        }
    }
}
