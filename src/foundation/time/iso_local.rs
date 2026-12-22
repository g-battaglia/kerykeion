//! Bounded ISO local conversion and fold-offset preparation over existing services.
//!
//! Native callers use either bundled rules or an explicitly resolved host file.
//! `prepare` remains available for callers supplying their own conversion callbacks.

use chrono::{DateTime, Datelike, FixedOffset, NaiveDateTime, Utc};
use chrono_tz::Tz;

use crate::foundation::error::{KerykeionError, Result};
use crate::foundation::host_timezone::{HostCivilTime, HostTimezone, HostTimezonePaths};
use std::sync::Arc;

/// Source diagnostic pieces around ISO representation, key and converter detail.
pub const RANGE_PARTS: [&str; 4] = [
    "ISO UTC timestamp ",
    " is outside the representable date range once converted to ",
    ": ",
    ".",
];

/// Raw local result, offset metadata and retained resolved timezone.
pub struct Prepared<M, D, O, Z, R> {
    /// Canonical local datetime/native wall reading.
    pub moment: M,
    /// Host DST metadata; typed exact-offset projection retains None.
    pub daylight: D,
    /// Raw source-rounded offset, or absent when utcoffset is None.
    pub offset: O,
    /// Original resolved timezone, retained through the unchanged caller suffix.
    pub zone: Z,
    /// Original offset object, retained through the unchanged caller suffix.
    pub raw_offset: R,
}

/// Prepared fields in one protocol host's unchanged object/type domain.
pub type PreparedFor<P> = Prepared<
    <P as Protocol>::Moment,
    <P as Protocol>::Daylight,
    <P as Protocol>::Offset,
    <P as Protocol>::Zone,
    <P as Protocol>::RawOffset,
>;

/// Both native timezone sources provide exact whole-second offsets.
type LocalReading<Z> = Prepared<DateTime<FixedOffset>, Option<bool>, Option<i32>, Z, Option<i32>>;

/// Local datetime and offset with the selected bundled timezone.
pub type NativePrepared = LocalReading<Tz>;

/// Select the live public factory alias before its private compatibility hook.
///
/// An explicitly replaced public callable, including a changed function body,
/// keeps Source precedence. Only an unchanged imported declaration permits the
/// existing private hook. The boolean marks the public call shape, retaining
/// the converter's two positional operands and longitude keyword; private
/// converters retain their existing three positional operands. Values are raw
/// callable references, with no timezone, coordinate or datetime conversion.
///
/// # Errors
///
/// A private lookup failure propagates only when that hook is selected. This
/// policy does not inspect, call or repair the supplied public value; normal
/// call errors remain with the consuming host operation.
pub fn source_alias<V, E>(
    public: V,
    unchanged: bool,
    private: impl FnOnce() -> std::result::Result<V, E>,
) -> std::result::Result<(V, bool), E> {
    if unchanged {
        private().map(|value| (value, false))
    } else {
        Ok((public, true))
    }
}

/// Host primitives for resolver, conversion and DST/offset preparation.
///
/// No second lookup, timezone engine or current-clock operation is added. The
/// live host supplies current callbacks; native uses existing Rust services.
pub trait Protocol {
    /// Original ISO timestamp representation domain.
    type Input: ?Sized;
    /// Raw timezone key domain.
    type Key: ?Sized;
    /// Source instant/native parsed UTC reading.
    type Instant;
    /// Raw longitude/native degrees.
    type Longitude;
    /// Resolved canonical/native timezone.
    type Zone;
    /// Converted local object/native wall reading.
    type Moment;
    /// DST metadata projection.
    type Daylight;
    /// Raw/native whole-second UTC offset metadata.
    type Offset;
    /// Captured bool primitive/token.
    type Boolean;
    /// Raw DST duration/native projection token.
    type Duration;
    /// Raw utcoffset before the source None branch.
    type RawOffset;
    /// Captured round primitive/token.
    type Round;
    /// Raw total_seconds result/native whole seconds.
    type Seconds;
    /// Original conversion/callback error.
    type Error;
    /// Active handled-exception guard.
    type Handler;
    /// Captured application error class.
    type Class;
    /// Opaque/native diagnostic.
    type Message;
    /// Resolve the timezone outside the conversion-error handler.
    fn resolve(&self, key: &Self::Key) -> std::result::Result<Self::Zone, Self::Error>;
    /// Capture/invoke the current converter after resolution.
    fn convert(
        &self,
        instant: &Self::Instant,
        zone: &Self::Zone,
        longitude: &Self::Longitude,
    ) -> std::result::Result<Self::Moment, Self::Error>;
    /// Preserve active source error state during projection.
    fn handling(&self, error: &Self::Error) -> Self::Handler;
    /// Match only live OverflowError/OSError declarations.
    fn matches(
        &self,
        error: &Self::Error,
        classes: &[&str],
    ) -> std::result::Result<bool, Self::Error>;
    /// Capture application class before diagnostic callbacks.
    fn class(&self, name: &str) -> std::result::Result<Self::Class, Self::Error>;
    /// Format source ISO/key representations and the converter-owned detail.
    fn message(
        &self,
        input: &Self::Input,
        key: &Self::Key,
        error: &Self::Error,
    ) -> std::result::Result<Self::Message, Self::Error>;
    /// Construct application error with explicit conversion cause.
    fn invalid(
        &self,
        class: Self::Class,
        message: Self::Message,
        error: Self::Error,
    ) -> Self::Error;
    /// Attach the source handler to failed projection calls.
    fn caught(&self, error: Self::Error, context: &Self::Error) -> Self::Error;
    /// Capture the current bool primitive before the dst callback.
    fn boolean(&self) -> std::result::Result<Self::Boolean, Self::Error>;
    /// Invoke the current object's dst method.
    fn dst(&self, moment: &Self::Moment) -> std::result::Result<Self::Duration, Self::Error>;
    /// Apply the already captured bool primitive.
    fn daylight(
        &self,
        boolean: Self::Boolean,
        duration: Self::Duration,
    ) -> std::result::Result<Self::Daylight, Self::Error>;
    /// Read the raw utcoffset without rounding or truth coercion.
    fn offset(&self, moment: &Self::Moment) -> std::result::Result<Self::RawOffset, Self::Error>;
    /// Test raw utcoffset is None without its truth protocol.
    fn is_none(&self, offset: &Self::RawOffset) -> bool;
    /// Construct an absent offset in the host's canonical representation.
    fn absent(&self) -> Self::Offset;
    /// Capture the current round primitive before total_seconds.
    fn round(&self) -> std::result::Result<Self::Round, Self::Error>;
    /// Invoke total_seconds without converting the raw result.
    fn seconds(&self, offset: &Self::RawOffset) -> std::result::Result<Self::Seconds, Self::Error>;
    /// Apply the captured round primitive to raw seconds.
    fn rounded(
        &self,
        round: Self::Round,
        seconds: Self::Seconds,
    ) -> std::result::Result<Self::Offset, Self::Error>;
}

/// Resolve then convert, wrapping only conversion range errors, then read metadata.
///
/// Resolver failures propagate outside the conversion handler. DST/offset
/// failures also stay raw. Source offsets are seconds east of UTC; raw live
/// values retain primitive protocols, and the original zone remains retained.
///
/// # Errors
///
/// Conversion OverflowError/OSError become application errors with explicit
/// cause; all other failures/cancellation preserve the original host error.
pub fn prepare<P: Protocol>(
    host: &P,
    input: &P::Input,
    key: &P::Key,
    instant: &P::Instant,
    longitude: &P::Longitude,
) -> std::result::Result<PreparedFor<P>, P::Error> {
    let zone = host.resolve(key)?;
    let moment = match host.convert(instant, &zone, longitude) {
        Ok(moment) => moment,
        Err(error) => {
            let _handler = host.handling(&error);
            let projection = (|| {
                if !host.matches(&error, &["OverflowError", "OSError"])? {
                    return Ok(None);
                }
                let class = host.class("KerykeionException")?;
                let message = host.message(input, key, &error)?;
                Ok(Some((class, message)))
            })()
            .map_err(|failed| host.caught(failed, &error))?;
            return Err(match projection {
                Some((class, message)) => host.invalid(class, message, error),
                None => error,
            });
        }
    };
    let boolean = host.boolean()?;
    let duration = host.dst(&moment)?;
    let daylight = host.daylight(boolean, duration)?;
    let raw_offset = host.offset(&moment)?;
    let offset = if host.is_none(&raw_offset) {
        host.absent()
    } else {
        let round = host.round()?;
        let seconds = host.seconds(&raw_offset)?;
        host.rounded(round, seconds)?
    };
    Ok(Prepared {
        moment,
        daylight,
        offset,
        zone,
        raw_offset,
    })
}

/// Retain the selected zone and exact east-positive offset in whole seconds.
/// The offset distinguishes the two sides of a fold without guessing DST.
fn prepared<Z>(moment: DateTime<FixedOffset>, zone: Z) -> LocalReading<Z> {
    let offset = Some(moment.offset().local_minus_utc());
    Prepared {
        moment,
        daylight: None,
        offset,
        zone,
        raw_offset: offset,
    }
}

/// Identify a projection outside the civil year range of the public ISO API.
fn date_out_of_range() -> KerykeionError {
    KerykeionError::UnrepresentableInstant("date value out of range".into())
}

/// Include the original timestamp and timezone key in the conversion diagnostic.
fn range_error(input: &str, key: &str, error: &KerykeionError) -> KerykeionError {
    let [prefix, between, separator, suffix] = RANGE_PARTS;
    KerykeionError::InvalidConfiguration(format!(
        "{prefix}{}{between}{}{separator}{error}{suffix}",
        crate::foundation::utilities::python_repr_str(input),
        crate::foundation::utilities::python_repr_str(key),
    ))
}

/// Convert a UTC instant using bundled timezone rules and longitude in degrees east.
/// The exact offset in seconds distinguishes folds; `daylight` remains `None`.
///
/// # Errors
///
/// An unknown key returns `UnknownTimezone`. Local years outside 1 through 9999
/// return `InvalidConfiguration`, without trying another timezone source.
pub fn native(
    input: &str,
    key: &str,
    instant: &DateTime<Utc>,
    longitude: f64,
) -> Result<NativePrepared> {
    let zone = super::resolve_timezone(key)?;
    let moment = super::utc_to_local_with_longitude_lmt(*instant, zone, longitude);
    if !(1..=9999).contains(&moment.year()) {
        return Err(range_error(input, key, &date_out_of_range()));
    }
    Ok(prepared(moment, zone))
}

/// Checked host-timezone preparation failure with its original native cause.
///
/// Lookup retains key, selected path and IO/TZif detail. Conversion and the
/// shared range wrapper retain their error/category/cause without changing the
/// legacy Tz API or selecting a replacement database.
#[derive(Debug)]
pub enum HostPreparationError {
    /// Host lookup failed before conversion or range handling.
    Lookup {
        /// Original timezone key, without normalized/coerced replacement.
        key: String,
        /// Native reader failure, including selected filename/OS cause.
        cause: crate::foundation::host_timezone::HostTimezoneError,
    },
    /// Selected native data could not convert the requested instant.
    Data {
        /// Original retained timezone key.
        key: String,
        /// Conversion data/rule failure, without lookup fallback or relabeling.
        cause: crate::foundation::host_timezone::HostTimezoneError,
    },
    /// A conversion or numeric primitive failed.
    Conversion(KerykeionError),
    /// The shared source range policy wrapped its conversion failure.
    Application {
        /// Source application diagnostic in the existing core category.
        error: KerykeionError,
        /// Original conversion failure, retained for checked callers.
        cause: Box<HostPreparationError>,
    },
}

impl std::fmt::Display for HostPreparationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Lookup { key, .. } => f.write_str(&super::timezone_admission::diagnostic(
                &crate::foundation::utilities::python_repr_str(key),
            )),
            Self::Data { cause, .. } => cause.fmt(f),
            Self::Conversion(error) | Self::Application { error, .. } => error.fmt(f),
        }
    }
}

impl std::error::Error for HostPreparationError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Lookup { cause, .. } | Self::Data { cause, .. } => Some(cause),
            Self::Conversion(error) => Some(error),
            Self::Application { cause, .. } => Some(cause),
        }
    }
}

impl HostPreparationError {
    /// Consume this failure into the existing compatibility error categories.
    ///
    /// Missing keys retain the existing lookup diagnostic. Invalid key/TZif/
    /// offset data retains its native detail as InvalidConfiguration; selected
    /// filesystem failures use IoError with the actual path and IO diagnostic.
    /// No timezone input is relabeled as an astronomical backend failure.
    /// Conversion/application categories survive unchanged.
    ///
    /// This compatibility DTO is deliberately lossy: it cannot retain the key,
    /// raw selected bytes, errno or original IO cause. Inspect this checked error
    /// before consuming it when those fields or canonical boundary classes are
    /// required. The path uses the DTO's existing lossy string representation.
    pub fn into_kerykeion_error(self) -> KerykeionError {
        use crate::foundation::host_timezone::HostTimezoneError;
        match self {
            Self::Lookup { key, cause } | Self::Data { key, cause } => match cause {
                HostTimezoneError::NotFound(_) => {
                    KerykeionError::InvalidConfiguration(super::timezone_admission::diagnostic(
                        &crate::foundation::utilities::python_repr_str(&key),
                    ))
                }
                HostTimezoneError::InvalidKey(message)
                | HostTimezoneError::InvalidData(message)
                | HostTimezoneError::InvalidTzif { message, .. } => {
                    KerykeionError::InvalidConfiguration(message)
                }
                HostTimezoneError::Io { error, path } => {
                    KerykeionError::from_io(path.to_string_lossy(), error.to_string(), error)
                }
            },
            Self::Conversion(error) | Self::Application { error, .. } => error,
        }
    }
}

/// Local datetime and offset with the selected host timezone reader retained.
pub type HostPrepared = LocalReading<Arc<HostTimezone>>;

/// Caller sink for the public clock-change informational record.
type WallInformation<'a> = Option<&'a dyn Fn(&str) -> Result<()>>;

/// Convert degrees east to a whole-second LMT offset strictly inside ±24 hours.
fn mean_time_offset(longitude: f64) -> std::result::Result<FixedOffset, HostPreparationError> {
    let seconds = crate::foundation::host_timezone::longitude_mean_seconds(longitude)
        .map_err(HostPreparationError::Conversion)?;
    i32::try_from(seconds)
        .ok()
        .and_then(FixedOffset::east_opt)
        .ok_or_else(|| {
            HostPreparationError::Conversion(KerykeionError::InvalidConfiguration(
                "longitude mean time offset must be strictly between -24h and +24h".into(),
            ))
        })
}

/// Report an offset that would move the local or UTC calendar out of range.
fn calendar_overflow() -> HostPreparationError {
    HostPreparationError::Conversion(KerykeionError::UnrepresentableInstant(
        "local calendar overflow".into(),
    ))
}

/// Attach the selected offset without moving the supplied local wall time.
fn attach_wall(
    wall: NaiveDateTime,
    offset: FixedOffset,
    abbreviation: String,
) -> std::result::Result<HostCivilTime, HostPreparationError> {
    let datetime = wall
        .and_local_timezone(offset)
        .single()
        .ok_or_else(calendar_overflow)?;
    Ok(HostCivilTime {
        datetime,
        abbreviation,
    })
}

/// Choose the actual `TZif` reading before considering a longitude-based override.
fn localize_wall(
    wall: NaiveDateTime,
    zone: &HostTimezone,
    is_dst: Option<bool>,
    information: WallInformation<'_>,
) -> std::result::Result<HostCivilTime, HostPreparationError> {
    let readings = zone
        .wall_offsets(wall)
        .map_err(|cause| HostPreparationError::Data {
            key: zone.key.clone(),
            cause,
        })?;
    let choice = crate::foundation::host_timezone::choose_wall_fold(
        Some(i64::from(readings.first.seconds)),
        Some(i64::from(readings.second.seconds)),
        wall.year() < 1902,
        is_dst,
    );
    let selected = match choice {
        crate::foundation::host_timezone::WallTimeChoice::Unchanged
        | crate::foundation::host_timezone::WallTimeChoice::Fold(0) => readings.first,
        crate::foundation::host_timezone::WallTimeChoice::BeforeDaylightSaving => {
            if let Some(information) = information {
                information(
                    &crate::foundation::host_timezone::helpers::pre_daylight_saving_notice(
                        wall,
                        &zone.key,
                        Some(i64::from(readings.first.seconds) * 1_000_000),
                    ),
                )
                .map_err(HostPreparationError::Conversion)?;
            }
            readings.first
        }
        crate::foundation::host_timezone::WallTimeChoice::Fold(1) => readings.second,
        crate::foundation::host_timezone::WallTimeChoice::RejectNonunique => {
            return Err(HostPreparationError::Conversion(
                crate::foundation::host_timezone::wall_time_error(
                    &crate::foundation::host_timezone::helpers::wall_iso(wall),
                    &zone.key,
                    readings.nonexistent,
                ),
            ));
        }
        crate::foundation::host_timezone::WallTimeChoice::Fold(fold) => {
            return Err(HostPreparationError::Conversion(
                KerykeionError::InternalError(format!("unexpected wall time fold {fold}")),
            ));
        }
    };
    let offset =
        FixedOffset::east_opt(selected.seconds).ok_or_else(|| HostPreparationError::Data {
            key: zone.key.clone(),
            cause: crate::foundation::host_timezone::HostTimezoneError::InvalidData(
                "TZif offset is outside the fixed-offset range".into(),
            ),
        })?;
    attach_wall(wall, offset, selected.abbreviation)
}

/// Localize one already validated CE wall with configured host TZif and shared LMT.
///
/// Wall components are local proleptic Gregorian; longitude is degrees east,
/// offset whole seconds local-minus-UTC. Selected file/errors retain native
/// causes. No clock/calendar validation, embedded fallback or second lookup runs.
/// Native pre-1902 choice keeps fold0; live logger effects remain in the existing
/// caller helper, while this standalone primitive performs no terminal writes.
///
/// # Errors
///
/// Lookup/data/civil-construction errors retain checked causes; nonunique modern
/// None flags use the existing canonical fold/gap error. Fixed-offset range and
/// longitude primitive errors propagate with no UTC/default substitution.
pub fn host_wall_native(
    wall: chrono::NaiveDateTime,
    key: &str,
    longitude: f64,
    is_dst: Option<bool>,
    paths: &crate::foundation::host_timezone::HostTimezonePaths,
) -> std::result::Result<crate::foundation::host_timezone::HostCivilTime, HostPreparationError> {
    let zone = paths
        .resolve(key)
        .map(std::sync::Arc::new)
        .map_err(|cause| HostPreparationError::Lookup {
            key: key.into(),
            cause,
        })?;
    host_wall_resolved(wall, zone, longitude, is_dst)
}

/// Localize one CE wall using a retained host TZif and the shared LMT policy.
///
/// Components are local proleptic Gregorian; longitude is degrees east and
/// offsets are whole seconds local-minus-UTC. The caller owns key lookup and
/// calendar validation. The retained reader is never reopened, and no clock,
/// environment, extra range guard or embedded fallback is used. Existing native
/// data, ambiguous/nonexistent wall and longitude conversion errors propagate.
pub(crate) fn host_wall_resolved(
    wall: chrono::NaiveDateTime,
    zone: std::sync::Arc<crate::foundation::host_timezone::HostTimezone>,
    longitude: f64,
    is_dst: Option<bool>,
) -> std::result::Result<crate::foundation::host_timezone::HostCivilTime, HostPreparationError> {
    host_wall_resolved_with_information(wall, zone, longitude, is_dst, None)
}

/// Localize with the original informational record before applying LMT.
pub(crate) fn host_wall_resolved_with_information(
    wall: chrono::NaiveDateTime,
    zone: std::sync::Arc<crate::foundation::host_timezone::HostTimezone>,
    longitude: f64,
    is_dst: Option<bool>,
    information: WallInformation<'_>,
) -> std::result::Result<crate::foundation::host_timezone::HostCivilTime, HostPreparationError> {
    let local = localize_wall(wall, &zone, is_dst, information)?;
    if local.abbreviation != "LMT" {
        return Ok(local);
    }
    let offset = mean_time_offset(longitude)?;
    attach_wall(wall, offset, format!("UTC{offset}"))
}

/// Convert a UTC instant with a retained host TZif and the shared LMT policy.
///
/// Subseconds are unchanged; longitude is degrees east, used only when the
/// selected designation is LMT. Conversion retains the chrono instant domain,
/// with no additional years1-through9999 guard. No lookup, file reopen, clock or
/// environment read occurs. Existing TZif/offset/calendar and numeric failures
/// propagate without replacing the instant, zone or database.
pub(crate) fn host_utc_resolved(
    instant: DateTime<Utc>,
    zone: std::sync::Arc<crate::foundation::host_timezone::HostTimezone>,
    longitude: f64,
) -> std::result::Result<crate::foundation::host_timezone::HostCivilTime, HostPreparationError> {
    let local = zone
        .civil_at(instant)
        .map_err(|cause| HostPreparationError::Data {
            key: zone.key.clone(),
            cause,
        })?;
    if local.abbreviation != "LMT" {
        return Ok(local);
    }
    // Unlike wall localization, converting UTC must preserve the instant.
    let offset = mean_time_offset(longitude)?;
    instant
        .naive_utc()
        .checked_add_signed(chrono::Duration::seconds(i64::from(
            offset.local_minus_utc(),
        )))
        .ok_or_else(calendar_overflow)?;
    Ok(HostCivilTime {
        datetime: instant.with_timezone(&offset),
        abbreviation: format!("UTC{offset}"),
    })
}

/// Original UTC instant or parser-owned fields awaiting checked UTC projection.
/// The parsed form preserves a valid civil datetime and offset until conversion;
/// no timezone lookup, calendar parsing or projection occurs in this carrier.
#[derive(Clone, Copy)]
enum HostInstant {
    /// Existing public native input, retaining its original chrono domain.
    Utc(DateTime<Utc>),
    /// Source-admitted fields before the converter's UTC capacity check.
    Parsed(super::IsoDisplayMoment),
}

/// Project the admitted instant only after the caller has resolved its timezone.
fn local_moment(
    instant: HostInstant,
    zone: Arc<HostTimezone>,
    longitude: f64,
) -> std::result::Result<DateTime<FixedOffset>, HostPreparationError> {
    let utc = match instant {
        HostInstant::Utc(instant) => instant,
        HostInstant::Parsed(fields) => fields
            .naive_utc()
            .map_err(|_| HostPreparationError::Conversion(date_out_of_range()))?
            .and_utc(),
    };
    let local = host_utc_resolved(utc, zone, longitude)?;
    if !(1..=9999).contains(&local.datetime.year()) {
        return Err(HostPreparationError::Conversion(date_out_of_range()));
    }
    Ok(local.datetime)
}

/// Resolve once and retain the selected zone. Only conversion range errors
/// acquire the original timestamp and key; data and lookup errors stay distinct.
fn prepare_host(
    input: &str,
    key: &str,
    instant: HostInstant,
    longitude: f64,
    paths: &HostTimezonePaths,
) -> std::result::Result<HostPrepared, HostPreparationError> {
    let zone = paths
        .resolve(key)
        .map(Arc::new)
        .map_err(|cause| HostPreparationError::Lookup {
            key: key.into(),
            cause,
        })?;
    let moment =
        local_moment(instant, Arc::clone(&zone), longitude).map_err(|cause| match &cause {
            HostPreparationError::Conversion(error @ KerykeionError::UnrepresentableInstant(_)) => {
                HostPreparationError::Application {
                    error: range_error(input, key, error),
                    cause: Box::new(cause),
                }
            }
            _ => cause,
        })?;
    Ok(prepared(moment, zone))
}

/// Convert a UTC instant using the supplied host timezone paths in order.
///
/// The result retains the selected reader without caching or embedded fallback.
/// Longitude is degrees east; as in [`native`], the exact offset distinguishes
/// folds and `daylight` remains `None`.
///
/// # Errors
///
/// Host lookup errors retain their original key, path and I/O cause. Conversion
/// range failures include the original timestamp, timezone and cause.
pub fn host_native(
    input: &str,
    key: &str,
    instant: &DateTime<Utc>,
    longitude: f64,
    paths: &crate::foundation::host_timezone::HostTimezonePaths,
) -> std::result::Result<HostPrepared, HostPreparationError> {
    prepare_host(input, key, HostInstant::Utc(*instant), longitude, paths)
}

/// Convert already-admitted ISO fields after resolving the selected host zone.
///
/// The existing preparation policy resolves the key before its converter checks
/// UTC capacity, then uses the same host UTC/LMT service and offset metadata.
/// Input spelling and civil/fractional-offset fields come from
/// [`super::parse_iso_utc_fields`]; no parser, lookup fallback, timezone inference
/// or calendar normalization is added. Successful output retains the selected
/// reader and the same local-year domain as [`host_native`].
///
/// # Errors
///
/// Lookup errors precede UTC projection. A civil/offset combination whose UTC
/// result leaves years 1 through 9999 enters the existing conversion-range
/// handler with the original input/key and `date value out of range` detail.
/// Other conversion/data errors retain the existing categories and diagnostics.
pub fn host_parsed(
    input: &str,
    key: &str,
    fields: &super::IsoDisplayMoment,
    longitude: f64,
    paths: &crate::foundation::host_timezone::HostTimezonePaths,
) -> std::result::Result<HostPrepared, HostPreparationError> {
    prepare_host(input, key, HostInstant::Parsed(*fields), longitude, paths)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_fold_offset_projection_remains_authoritative() {
        let instant = "2023-10-29T00:30:00Z".parse::<DateTime<Utc>>().unwrap();
        let result = native("2023-10-29T00:30:00Z", "Europe/Rome", &instant, 12.5).unwrap();
        assert_eq!(result.moment.to_rfc3339(), "2023-10-29T02:30:00+02:00");
        assert_eq!(result.daylight, None);
        assert_eq!(result.offset, Some(7200));
        assert_eq!(result.raw_offset, result.offset);
        assert_eq!(result.zone, chrono_tz::Europe::Rome);
    }

    #[test]
    fn typed_year_boundary_uses_existing_range_diagnostic() {
        let instant = "9999-12-31T23:59:59Z".parse::<DateTime<Utc>>().unwrap();
        let error = native("9999-12-31T23:59:59Z", "Etc/GMT-12", &instant, 0.0)
            .err()
            .unwrap();
        assert_eq!(
            error.to_string(),
            "ISO UTC timestamp '9999-12-31T23:59:59Z' is outside the representable date range once converted to 'Etc/GMT-12': date value out of range."
        );
        assert!(matches!(error, KerykeionError::InvalidConfiguration(_)));
    }

    /// Own temporary TZif inputs outside the checkout; remove them on every exit.
    struct HostInputs(std::path::PathBuf);

    impl HostInputs {
        /// Copy real host inputs under one synthetic key, retaining data identity.
        fn new() -> Self {
            let nonce = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let unique = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let base = std::env::temp_dir().join(format!(
                "kerykeion-host-iso-{}-{nonce}-{unique}",
                std::process::id()
            ));
            for (name, source) in [("first", "Europe/Rome"), ("second", "UTC")] {
                let directory = base.join(name);
                std::fs::create_dir_all(directory.join("Scope")).unwrap();
                std::fs::copy(
                    std::path::Path::new("/usr/share/zoneinfo").join(source),
                    directory.join("Scope/Zone"),
                )
                .unwrap();
                if let Ok(version) = std::fs::read_to_string("/usr/share/zoneinfo/+VERSION") {
                    std::fs::write(directory.join("+VERSION"), version).unwrap();
                }
            }
            Self(base)
        }
        /// Supply explicit path order, with no environment or global cache mutation.
        fn paths(
            &self,
            first: &str,
            second: &str,
        ) -> crate::foundation::host_timezone::HostTimezonePaths {
            crate::foundation::host_timezone::HostTimezonePaths {
                directories: vec![self.0.join(first), self.0.join(second)],
                package_fallback: None,
                ignored_relative: vec![],
            }
        }
    }
    impl Drop for HostInputs {
        fn drop(&mut self) {
            std::fs::remove_dir_all(&self.0).unwrap();
        }
    }

    #[test]
    fn host_iso_reads_ordered_data_and_preserves_fold_instants() {
        let input = HostInputs::new();
        for (raw, expected, offset) in [
            ("2023-10-29T00:30:00Z", "2023-10-29T02:30:00+02:00", 7200),
            ("2023-10-29T01:30:00Z", "2023-10-29T02:30:00+01:00", 3600),
            ("2023-03-26T00:30:00Z", "2023-03-26T01:30:00+01:00", 3600),
            ("2023-03-26T01:30:00Z", "2023-03-26T03:30:00+02:00", 7200),
        ] {
            let instant = raw.parse::<DateTime<Utc>>().unwrap();
            let paths = input.paths("first", "second");
            let prepared = host_native(raw, "Scope/Zone", &instant, 12.5, &paths).unwrap();
            assert_eq!(prepared.moment.to_rfc3339(), expected);
            assert_eq!(prepared.offset, Some(offset));
            assert_eq!(prepared.daylight, None);
            assert_eq!(prepared.raw_offset, prepared.offset);
            assert_eq!(prepared.zone.path, input.0.join("first/Scope/Zone"));
            let utc = host_native(
                raw,
                "Scope/Zone",
                &instant,
                12.5,
                &input.paths("second", "first"),
            )
            .unwrap();
            assert_eq!(utc.offset, Some(0));
            assert_eq!(utc.moment.with_timezone(&Utc), instant);
            assert_eq!(utc.zone.path, input.0.join("second/Scope/Zone"));
        }
        let zone = input
            .paths("first", "second")
            .resolve("Scope/Zone")
            .unwrap();
        for (wall, gap) in [
            ("2023-10-29T02:30:00", false),
            ("2023-03-26T02:30:00", true),
        ] {
            let wall = wall.parse::<chrono::NaiveDateTime>().unwrap();
            let offsets = zone.wall_offsets(wall).unwrap();
            assert_eq!(offsets.nonexistent, gap);
            for choice in [true, false] {
                let selected = crate::foundation::host_timezone::choose_wall_fold(
                    Some(i64::from(offsets.first.seconds) * 1_000_000),
                    Some(i64::from(offsets.second.seconds) * 1_000_000),
                    false,
                    Some(choice),
                );
                assert_eq!(
                    selected,
                    crate::foundation::host_timezone::WallTimeChoice::Fold(u8::from(choice == gap))
                );
            }
        }
    }

    #[test]
    fn host_iso_retains_checked_key_io_and_range_causes_without_fallback() {
        use crate::foundation::host_timezone::{HostTimezoneError, HostTimezonePaths};
        use std::error::Error;
        let input = HostInputs::new();
        let instant = "2023-10-29T00:30:00Z".parse::<DateTime<Utc>>().unwrap();
        let paths = input.paths("first", "second");
        for key in ["Missing/Zone", "../UTC", "a//b"] {
            let error = host_native("iso", key, &instant, 0.0, &paths)
                .err()
                .unwrap();
            assert_eq!(
                error.to_string(),
                super::super::timezone_admission::diagnostic(
                    &crate::foundation::utilities::python_repr_str(key)
                )
            );
            assert!(matches!(error, HostPreparationError::Lookup { .. }));
            assert!(error.source().is_some());
        }
        let empty = HostTimezonePaths::from_python_tzpath(Some(std::ffi::OsStr::new("")));
        assert!(matches!(
            host_native("iso", "UTC", &instant, 0.0, &empty),
            Err(HostPreparationError::Lookup {
                cause: HostTimezoneError::NotFound(_),
                ..
            })
        ));
        std::fs::write(input.0.join("first/Scope/Zone"), b"invalid selected TZif").unwrap();
        assert!(matches!(
            host_native("iso", "Scope/Zone", &instant, 0.0, &paths),
            Err(HostPreparationError::Lookup {
                cause: HostTimezoneError::InvalidTzif { .. },
                ..
            })
        ));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let selected = input.0.join("first/Scope/Zone");
            std::fs::set_permissions(&selected, std::fs::Permissions::from_mode(0o0)).unwrap();
            let failed = host_native("iso", "Scope/Zone", &instant, 0.0, &paths)
                .err()
                .unwrap();
            std::fs::set_permissions(&selected, std::fs::Permissions::from_mode(0o600)).unwrap();
            let HostPreparationError::Lookup {
                key,
                cause: HostTimezoneError::Io { error, path },
            } = &failed
            else {
                panic!("selected unreadable TZif must retain its IO failure");
            };
            assert_eq!(key, "Scope/Zone");
            assert_eq!(path, &selected);
            assert_eq!(error.raw_os_error(), Some(13));
            assert_eq!(
                failed
                    .source()
                    .unwrap()
                    .source()
                    .unwrap()
                    .downcast_ref::<std::io::Error>()
                    .unwrap()
                    .raw_os_error(),
                Some(13)
            );
        }
        let last = "9999-12-31T23:59:59Z".parse::<DateTime<Utc>>().unwrap();
        let defaults = HostTimezonePaths::from_environment();
        let error = host_native("9999-12-31T23:59:59Z", "Etc/GMT-12", &last, 0.0, &defaults)
            .err()
            .unwrap();
        assert!(matches!(error, HostPreparationError::Application { .. }));
        assert!(error.source().is_some());
        assert!(
            error
                .to_string()
                .contains("outside the representable date range")
        );
    }

    #[test]
    fn host_iso_uses_shared_lmt_policy_and_keeps_named_historical_records() {
        let paths = crate::foundation::host_timezone::HostTimezonePaths::from_environment();
        for (raw, expected) in [
            ("1800-01-01T12:00:00Z", 3000),
            ("1880-01-01T12:00:00Z", 2996),
        ] {
            let instant = raw.parse::<DateTime<Utc>>().unwrap();
            let prepared = host_native(raw, "Europe/Rome", &instant, 12.5, &paths).unwrap();
            assert_eq!(prepared.offset, Some(expected));
            assert_eq!(prepared.moment.with_timezone(&Utc), instant);
        }
        let instant = "1800-01-01T12:00:00Z".parse::<DateTime<Utc>>().unwrap();
        assert!(matches!(
            host_native("iso", "Europe/Rome", &instant, f64::NAN, &paths),
            Err(HostPreparationError::Conversion(
                KerykeionError::InvalidConfiguration(_)
            ))
        ));
    }
    /// The compatibility DTO retains input/IO roles and native diagnostics;
    /// the checked error still owns key, exact selected bytes and OS cause.
    #[test]
    fn host_compatibility_projection_preserves_timezone_data_and_io_roles() {
        use crate::foundation::host_timezone::HostTimezoneError;
        use std::error::Error;

        let input = HostInputs::new();
        let selected = input.0.join("first/Scope/Zone");
        std::fs::write(&selected, b"invalid selected TZif").unwrap();
        let instant = "2023-10-29T00:30:00Z".parse::<DateTime<Utc>>().unwrap();
        let checked = host_native(
            "iso",
            "Scope/Zone",
            &instant,
            0.0,
            &input.paths("first", "second"),
        )
        .err()
        .unwrap();
        let HostPreparationError::Lookup {
            key,
            cause: HostTimezoneError::InvalidTzif { message, bytes },
        } = &checked
        else {
            panic!("the selected malformed file must retain its actual parse error");
        };
        assert_eq!(key, "Scope/Zone");
        assert_eq!(bytes, b"invalid selected TZif");
        let message = message.clone();
        assert_eq!(checked.source().unwrap().to_string(), message);
        assert_eq!(
            checked.into_kerykeion_error(),
            KerykeionError::InvalidConfiguration(message)
        );

        for lookup in [false, true] {
            let cause = HostTimezoneError::InvalidData("owned invalid offset".into());
            let checked = if lookup {
                HostPreparationError::Lookup {
                    key: "Scope/Zone".into(),
                    cause,
                }
            } else {
                HostPreparationError::Data {
                    key: "Scope/Zone".into(),
                    cause,
                }
            };
            assert_eq!(
                checked.into_kerykeion_error(),
                KerykeionError::InvalidConfiguration("owned invalid offset".into())
            );
            let error = std::io::Error::from_raw_os_error(13);
            let message = error.to_string();
            let cause = HostTimezoneError::Io {
                error,
                path: selected.clone(),
            };
            let checked = if lookup {
                HostPreparationError::Lookup {
                    key: "Scope/Zone".into(),
                    cause,
                }
            } else {
                HostPreparationError::Data {
                    key: "Scope/Zone".into(),
                    cause,
                }
            };
            let original = checked
                .source()
                .unwrap()
                .source()
                .unwrap()
                .downcast_ref::<std::io::Error>()
                .unwrap();
            assert_eq!(original.raw_os_error(), Some(13));
            assert_eq!(
                checked.into_kerykeion_error(),
                KerykeionError::from_io(
                    selected.to_string_lossy(),
                    message,
                    std::io::Error::from_raw_os_error(13)
                )
            );
        }
        assert_eq!(
            HostPreparationError::Lookup {
                key: "Missing/Zone".into(),
                cause: HostTimezoneError::NotFound("Missing/Zone".into()),
            }.into_kerykeion_error(),
            KerykeionError::InvalidConfiguration(
                "Unknown timezone: 'Missing/Zone'. Use a valid IANA timezone name (e.g. 'Europe/Rome', 'America/New_York').".into()
            )
        );
        assert_eq!(
            HostPreparationError::Lookup {
                key: "../UTC".into(),
                cause: HostTimezoneError::InvalidKey("owned malformed key".into()),
            }
            .into_kerykeion_error(),
            KerykeionError::InvalidConfiguration("owned malformed key".into())
        );
        let original = KerykeionError::InvalidType("owned conversion".into());
        assert_eq!(
            HostPreparationError::Conversion(original.clone()).into_kerykeion_error(),
            original
        );
        let original = KerykeionError::ApplicationError("owned range refusal".into());
        assert_eq!(
            HostPreparationError::Application {
                error: original.clone(),
                cause: Box::new(HostPreparationError::Conversion(
                    KerykeionError::UnrepresentableInstant("owned date bound".into())
                )),
            }
            .into_kerykeion_error(),
            original
        );
    }
}
