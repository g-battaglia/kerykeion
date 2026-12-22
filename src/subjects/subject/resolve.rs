//! Resolve civil input before entering the numerical executor.
//!
//! Resolution preserves legacy order: point selection, clock capture,
//! timezone resolution, component bounds, then calendar/DST/LMT conversion.
//! A clock is injectable internally without changing public constructor
//! signatures. Backend tracing is owned by the calling facade.

use super::request::{CivilLabels, EnrichmentOptions, ResolvedSubjectRequest};
use super::selection::{BirthPointSelection, resolve_active_points};
use super::{BirthData, ChartConfiguration, preparation};
use crate::foundation::error::{KerykeionError, Result};
use crate::foundation::time::{
    ResolvedMoment, resolve_moment_bce, resolve_moment_with_offset, weekday_from_julian_day,
    weekday_from_local_iso,
};
use crate::subjects::location::LocationData;
use chrono::{DateTime, Datelike, Timelike, Utc};

/// Earliest astronomical birth year. The selected data still has to cover the instant.
const MIN_BIRTH_YEAR: i32 = -13_200;

/// A request-local warning callback, borrowed only during input resolution.
type WarningSink<'a> = Option<&'a mut dyn FnMut(&str) -> Result<()>>;

pub(super) enum BirthPoints<'a> {
    Pending(WarningSink<'a>),
    Selected(BirthPointSelection),
}

impl BirthPoints<'_> {
    fn resolve(
        self,
        data: &BirthData,
    ) -> Result<(
        Vec<crate::foundation::points::AstrologicalPoint>,
        Vec<String>,
    )> {
        match self {
            Self::Selected(points) => Ok((points.active_points, points.fixed_stars)),
            Self::Pending(warning) => {
                let mut fixed_stars = data.active_fixed_stars.clone().unwrap_or_default();
                let active_points = select_points(
                    data.active_points.clone(),
                    data.perspective_type,
                    &mut fixed_stars,
                    warning,
                )?;
                Ok((active_points, fixed_stars))
            }
        }
    }
}

/// Select one owned point list through the existing policy and warning sink.
fn select_points(
    requested: Option<Vec<crate::foundation::points::AstrologicalPoint>>,
    perspective: crate::foundation::systems::Perspective,
    fixed_stars: &mut Vec<String>,
    warning: WarningSink<'_>,
) -> Result<Vec<crate::foundation::points::AstrologicalPoint>> {
    match warning {
        Some(warning) => super::selection::resolve_active_points_observing(
            requested,
            perspective,
            fixed_stars,
            warning,
        ),
        None => resolve_active_points(requested, perspective, fixed_stars),
    }
}

/// Complete a legacy request with one clock capture and no ephemeris calls.
///
/// `now` returns a UTC instant. The legacy Rust route captures it even for
/// complete input, before reading standalone host timezone paths and resolving
/// the location key. Missing components use that instant in the selected TZif.
/// Bounds and calendar/DST errors preserve the existing error categories/texts.
/// Years below 1 use the Julian-calendar, longitude-LMT branch and ignore the
/// pre-resolved offset hook, as before. The returned request can be replayed
/// without resolving a clock, environment, timezone or transport again.
pub(super) fn resolve_request(
    data: &BirthData,
    config: &ChartConfiguration,
    location: &LocationData,
    lmt_offset_seconds: Option<i32>,
    now: impl FnOnce() -> DateTime<Utc>,
) -> Result<ResolvedSubjectRequest> {
    resolve_request_with_paths(
        data,
        config,
        location,
        lmt_offset_seconds,
        now,
        crate::foundation::host_timezone::HostTimezonePaths::from_environment,
    )
}

/// Resolve the same birth request with an invocation-owned lazy path service.
///
/// Point selection precedes the single clock sample, which precedes `paths` and
/// the one TZif lookup even for complete, BCE or explicit-offset input. Supplied
/// environment absence/empty paths remain distinct. The selected reader supplies
/// missing civil fields and CE wall localization without reopening its file.
/// Existing component/BCE/offset policy and error roles are retained. Missing or
/// invalid keys remain UnknownTimezone; selected IO/TZif and conversion failures
/// retain their concrete data diagnostic without trying a later path/database.
pub(super) fn resolve_request_with_paths(
    data: &BirthData,
    config: &ChartConfiguration,
    location: &LocationData,
    lmt_offset_seconds: Option<i32>,
    now: impl FnOnce() -> DateTime<Utc>,
    paths: impl FnOnce() -> crate::foundation::host_timezone::HostTimezonePaths,
) -> Result<ResolvedSubjectRequest> {
    resolve_request_using_zone(
        data,
        config,
        location,
        now,
        || {
            paths()
                .resolve_civil(&location.tz_str)
                .map(std::sync::Arc::new)
                .map_err(|cause| {
                    default_host_error(
                        crate::foundation::time::iso_local::HostPreparationError::Lookup {
                            key: location.tz_str.clone(),
                            cause,
                        },
                    )
                })
        },
        BirthPoints::Pending(None),
        CivilResolutionOptions {
            lmt_offset_seconds,
            seconds_from_clock: false,
        },
    )
}

/// Resolve the same request using the facade's point selection stage.
pub(super) fn resolve_request_with_facade_points(
    data: &BirthData,
    config: &ChartConfiguration,
    location: &LocationData,
    paths: &crate::foundation::host_timezone::HostTimezonePaths,
    points: BirthPoints<'_>,
    seconds_from_clock: bool,
) -> Result<ResolvedSubjectRequest> {
    resolve_request_using_zone(
        data,
        config,
        location,
        Utc::now,
        || {
            paths
                .resolve_civil(&location.tz_str)
                .map(std::sync::Arc::new)
                .map_err(|cause| {
                    default_host_error(
                        crate::foundation::time::iso_local::HostPreparationError::Lookup {
                            key: location.tz_str.clone(),
                            cause,
                        },
                    )
                })
        },
        points,
        CivilResolutionOptions {
            lmt_offset_seconds: data.lmt_offset_seconds,
            seconds_from_clock,
        },
    )
}

/// Preserve the birth prefix and clock using an already selected host reader.
///
/// The wrapper's prior conversion owns lookup and retains this exact TZif. The
/// existing point selection and birth clock still run before local component
/// completion and civil/offset validation. No environment/file is reread and no
/// default clock, calendar/backend policy or error stage is bypassed.
pub(super) fn resolve_request_with_retained_zone(
    data: &BirthData,
    config: &ChartConfiguration,
    location: &LocationData,
    lmt_offset_seconds: Option<i32>,
    now: impl FnOnce() -> DateTime<Utc>,
    zone: std::sync::Arc<crate::foundation::host_timezone::HostTimezone>,
) -> Result<ResolvedSubjectRequest> {
    resolve_request_using_zone(
        data,
        config,
        location,
        now,
        || Ok(zone),
        BirthPoints::Pending(None),
        CivilResolutionOptions {
            lmt_offset_seconds,
            seconds_from_clock: false,
        },
    )
}

/// Project a host failure to the existing default native constructor roles.
///
/// Missing/invalid keys retain UnknownTimezone; selected IO/TZif/data retain
/// their concrete diagnostic through the existing data-error projection. Other
/// conversion/application errors preserve their category/message. This boundary
/// does not retry a file/database or change the checked host API's error type.
pub(super) fn default_host_error(
    error: crate::foundation::time::iso_local::HostPreparationError,
) -> KerykeionError {
    match error {
        crate::foundation::time::iso_local::HostPreparationError::Lookup { key, cause } => {
            match cause {
                crate::foundation::host_timezone::HostTimezoneError::NotFound(_)
                | crate::foundation::host_timezone::HostTimezoneError::InvalidKey(_) => {
                    KerykeionError::UnknownTimezone(key)
                }
                cause => {
                    crate::foundation::time::iso_local::HostPreparationError::Data { key, cause }
                        .into_kerykeion_error()
                }
            }
        }
        error => error.into_kerykeion_error(),
    }
}

#[derive(Clone, Copy)]
struct CivilResolutionOptions {
    lmt_offset_seconds: Option<i32>,
    seconds_from_clock: bool,
}

/// Complete one request after lazy point/clock/zone stages, then enter no backend.
///
/// The zone primitive either resolves current paths or returns a retained reader;
/// it runs after the single birth clock sample even for complete civil input.
/// Bounds, BCE longitude-LMT, explicit offsets, weekday and request assembly use
/// their existing owners and errors, with no alternate database or calculation.
fn resolve_request_using_zone(
    data: &BirthData,
    config: &ChartConfiguration,
    location: &LocationData,
    now: impl FnOnce() -> DateTime<Utc>,
    zone: impl FnOnce() -> Result<std::sync::Arc<crate::foundation::host_timezone::HostTimezone>>,
    points: BirthPoints<'_>,
    civil: CivilResolutionOptions,
) -> Result<ResolvedSubjectRequest> {
    let CivilResolutionOptions {
        lmt_offset_seconds,
        seconds_from_clock,
    } = civil;
    let (active_points, fixed_stars) = points.resolve(data)?;
    let now_utc = now();
    let zone = zone()?;
    let now_local = zone
        .civil_at(now_utc)
        .map_err(|cause| {
            crate::foundation::time::iso_local::HostPreparationError::Data {
                key: location.tz_str.clone(),
                cause,
            }
            .into_kerykeion_error()
        })?
        .datetime;
    let year = data.year.unwrap_or(now_local.year());
    let month = data.month.unwrap_or(now_local.month() as i32);
    let day = data.day.unwrap_or(now_local.day() as i32);
    let hour = data.hour.unwrap_or(now_local.hour() as i32);
    let minute = data.minute.unwrap_or(now_local.minute() as i32);
    let seconds = if seconds_from_clock {
        now_local.second() as u8
    } else {
        data.seconds
    };

    for (label, value, lo, hi) in [
        ("year", year, MIN_BIRTH_YEAR, 10_000),
        ("month", month, 1, 12),
        ("day", day, 1, 31),
        ("hour", hour, 0, 23),
        ("minute", minute, 0, 59),
    ] {
        if value < lo || value > hi {
            return Err(KerykeionError::InvalidDateTime(format!(
                "Invalid birth date/time component: {label}={value}. Check year/month/day/hour/minute/seconds are within valid ranges."
            )));
        }
    }
    let components = (
        year,
        month as u8,
        day as u8,
        hour as u8,
        minute as u8,
        seconds,
    );
    let mut civil_data = data.clone();
    civil_data.year = Some(year);
    civil_data.month = Some(month);
    civil_data.day = Some(day);
    civil_data.hour = Some(hour);
    civil_data.minute = Some(minute);
    civil_data.seconds = seconds;
    let assembled = preparation::assemble_typed(&civil_data, location);
    let branch = preparation::validate_typed(
        components.0,
        components.1,
        components.2,
        components.3,
        components.4,
        components.5,
    )?;
    let (moment, day_of_week) = match branch {
        preparation::Validated::Bce => {
            let moment = resolve_moment_bce(components, location.lng)?;
            let weekday = weekday_from_julian_day(moment.julian_day + location.lng / 15.0 / 24.0);
            (moment, weekday.to_owned())
        }
        preparation::Validated::Ce(naive) => {
            let moment = match lmt_offset_seconds {
                Some(offset) => resolve_moment_with_offset(components, offset)?,
                None => {
                    let local = crate::foundation::time::iso_local::host_wall_resolved(
                        naive,
                        zone,
                        location.lng,
                        assembled.is_dst,
                    )
                    .map_err(crate::foundation::time::iso_local::HostPreparationError::into_kerykeion_error)?;
                    crate::foundation::time::birth_conversion::native_ce(local.datetime, false)?
                }
            };
            let weekday = weekday_from_local_iso(&moment.local_iso)?.to_owned();
            (moment, weekday)
        }
    };
    Ok(ResolvedSubjectRequest {
        name: assembled.name,
        location: LocationData {
            city: assembled.city.expect("resolved assembly retains city"),
            nation: assembled.nation.expect("resolved assembly retains nation"),
            lat: assembled.lat.expect("resolved assembly retains latitude"),
            lng: assembled.lng.expect("resolved assembly retains longitude"),
            tz_str: assembled
                .tz_str
                .expect("resolved assembly retains timezone"),
            altitude: assembled.altitude,
            city_data: location.city_data.clone(),
        },
        config: config.clone(),
        civil: CivilLabels {
            year,
            month: month as u8,
            day: day as u8,
            hour: hour as u8,
            minute: minute as u8,
            seconds,
            day_of_week,
        },
        moment: ResolvedMoment {
            local_iso: moment.local_iso,
            utc_iso: moment.utc_iso,
            julian_day: moment.julian_day,
        },
        active_points,
        fixed_stars,
        enrichments: EnrichmentOptions::from(data),
    })
}

/// Prepare a fully explicit request with a caller-resolved UTC offset.
///
/// The timezone label is retained, not looked up in chrono-tz. This permits
/// another runtime to own IANA resolution without secretly using two databases.
/// Missing civil fields/coordinates, non-finite coordinates/altitude, invalid
/// configuration and calendar errors are refused. No clock/environment/IO is
/// read. BCE uses the existing Julian/longitude-LMT branch, ignoring the offset.
/// This is an explicit-input API, not Python's permissive argument resolver.
pub(super) fn resolve_explicit_offset(
    data: &BirthData,
    offset_seconds: i32,
) -> Result<ResolvedSubjectRequest> {
    resolve_explicit(data, offset_seconds, None, None)
}

/// Keep explicit validation order while delivering selection warnings locally.
pub(super) fn resolve_explicit_offset_observing(
    data: &BirthData,
    offset_seconds: i32,
    warning: &mut dyn FnMut(&str) -> Result<()>,
) -> Result<ResolvedSubjectRequest> {
    resolve_explicit(data, offset_seconds, None, Some(warning))
}

/// Reuse checked explicit-input policy with a caller-resolved moment, without re-resolution.
///
/// JD is finite UT days; strings retain the caller's conversion result. JD
/// admission precedes the existing civil/configuration/location checks. CE
/// weekday parsing uses local ISO, BCE uses Julian/longitude LMT. Their errors
/// propagate; no clock, timezone lookup or triple-consistency validation runs.
pub(super) fn resolve_supplied_moment(
    data: &BirthData,
    moment: ResolvedMoment,
) -> Result<ResolvedSubjectRequest> {
    if !moment.julian_day.is_finite() {
        return Err(KerykeionError::InvalidDateTime(
            "resolved Julian day must be finite".into(),
        ));
    }
    resolve_explicit(data, 0, Some(moment), None)
}

/// Shared explicit-input validation and native request assembly.
///
/// Checks civil labels, configuration, prepared coordinates and point selection
/// before sharing ordered assembly/civil validation. A supplied moment bypasses
/// conversion; otherwise the existing BCE or whole-second offset owner resolves
/// it. Coordinates are degrees/meters, JD is UT days. Existing errors propagate
/// without ambient IO/clock reads or a fallback for malformed supplied labels.
fn resolve_explicit(
    data: &BirthData,
    offset_seconds: i32,
    supplied: Option<ResolvedMoment>,
    warning: WarningSink<'_>,
) -> Result<ResolvedSubjectRequest> {
    let (year, month, day, hour, minute) = checked_civil_fields(data, false)?;
    let missing = |field| {
        KerykeionError::InvalidConfiguration(format!(
            "explicit subject input requires {field}; resolve defaults before calculation"
        ))
    };
    let config = crate::subjects::subject_configuration::from_birth_data(data)?;
    let mut location = LocationData {
        city: data
            .city
            .as_deref()
            .filter(|s| !s.is_empty())
            .unwrap_or("Greenwich")
            .to_owned(),
        nation: data
            .nation
            .as_deref()
            .filter(|s| !s.is_empty())
            .unwrap_or("GB")
            .to_owned(),
        lng: data.lng.ok_or_else(|| missing("lng"))?,
        lat: data.lat.ok_or_else(|| missing("lat"))?,
        tz_str: data
            .tz_str
            .as_deref()
            .filter(|s| !s.is_empty())
            .ok_or_else(|| missing("tz_str"))?
            .to_owned(),
        altitude: data.altitude,
        city_data: None,
    };
    if !location.lng.is_finite()
        || !location.lat.is_finite()
        || location.altitude.is_some_and(|value| !value.is_finite())
    {
        return Err(KerykeionError::InvalidCoordinates(
            "explicit subject coordinates and altitude must be finite".to_owned(),
        ));
    }
    location.prepare_for_calculation()?;
    let mut fixed_stars = data.active_fixed_stars.clone().unwrap_or_default();
    let active_points = match warning {
        Some(warning) => super::selection::resolve_active_points_observing(
            data.active_points.clone(),
            data.perspective_type,
            &mut fixed_stars,
            warning,
        ),
        None => resolve_active_points(
            data.active_points.clone(),
            data.perspective_type,
            &mut fixed_stars,
        ),
    }?;
    let components = (
        year,
        month as u8,
        day as u8,
        hour as u8,
        minute as u8,
        data.seconds,
    );
    let assembled = preparation::assemble_typed(data, &location);
    let branch = preparation::validate_typed(
        components.0,
        components.1,
        components.2,
        components.3,
        components.4,
        components.5,
    )?;
    let moment = if let Some(moment) = supplied {
        moment
    } else if matches!(branch, preparation::Validated::Bce) {
        resolve_moment_bce(components, location.lng)?
    } else {
        resolve_moment_with_offset(components, offset_seconds)?
    };
    request_from_parts(
        data,
        assembled,
        config,
        location,
        components,
        moment,
        (active_points, fixed_stars),
    )
}

/// Read complete civil scalar fields in their existing declared order.
///
/// Presence reads retain year/month/day/hour/minute order.
/// Missing fields retain the selected explicit/host diagnostic; no bounds,
/// conversion, clock, timezone or backend operation is performed here.
fn complete_civil_fields(
    data: &BirthData,
    source_domain: bool,
) -> Result<(i32, i32, i32, i32, i32)> {
    let missing = |field| {
        KerykeionError::InvalidConfiguration(if source_domain {
            format!(
                "complete host civil input requires {field}; resolve defaults before calculation"
            )
        } else {
            format!("explicit subject input requires {field}; resolve defaults before calculation")
        })
    };
    let (year, month, day, hour, minute) = (
        data.year.ok_or_else(|| missing("year"))?,
        data.month.ok_or_else(|| missing("month"))?,
        data.day.ok_or_else(|| missing("day"))?,
        data.hour.ok_or_else(|| missing("hour"))?,
        data.minute.ok_or_else(|| missing("minute"))?,
    );
    Ok((year, month, day, hour, minute))
}

/// Read complete scalar civil fields and apply the existing typed bounds gate.
///
/// Host CE fields stop at 9999; the explicit typed API admits 10000. Both
/// accept astronomical years back to −13200. No calendar, clock, coordinates,
/// timezone or backend operation occurs here.
fn checked_civil_fields(
    data: &BirthData,
    source_domain: bool,
) -> Result<(i32, i32, i32, i32, i32)> {
    let (year, month, day, hour, minute) = complete_civil_fields(data, source_domain)?;
    for (label, value, lo, hi) in [
        (
            "year",
            year,
            MIN_BIRTH_YEAR,
            if source_domain { 9999 } else { 10_000 },
        ),
        ("month", month, 1, 12),
        ("day", day, 1, 31),
        ("hour", hour, 0, 23),
        ("minute", minute, 0, 59),
        ("seconds", i32::from(data.seconds), 0, 59),
    ] {
        if !(lo..=hi).contains(&value) {
            return Err(KerykeionError::InvalidDateTime(format!(
                "{label}={value} out of range {lo}-{hi}"
            )));
        }
    }
    Ok((year, month, day, hour, minute))
}

/// Check both year boundaries before any time zone or ephemeris lookup.
#[cfg(test)]
#[test]
fn civil_admission_distinguishes_the_birth_range_from_engine_coverage() {
    for (host, upper) in [(true, 9999), (false, 10_000)] {
        let mut birth = BirthData {
            month: Some(12),
            day: Some(1),
            hour: Some(12),
            minute: Some(0),
            ..BirthData::default()
        };
        for year in [-13_200, -13_199, 0, upper] {
            birth.year = Some(year);
            assert_eq!(checked_civil_fields(&birth, host).unwrap().0, year);
        }
        for year in [-13_201, upper + 1] {
            birth.year = Some(year);
            assert!(matches!(checked_civil_fields(&birth, host),
                Err(KerykeionError::InvalidDateTime(message)) if message.contains(&format!("year={year}"))));
        }
    }
}

/// Assemble an already validated native request, sharing explicit/host suffixes.
///
/// Coordinates are degrees/meters and moment UT days with exact local/UTC ISO.
/// BCE weekday uses the existing Julian/longitude rule; CE uses local ISO.
/// Existing weekday errors propagate; no calendar conversion, clock or lookup runs.
fn request_from_parts(
    data: &BirthData,
    assembled: BirthData,
    config: ChartConfiguration,
    location: LocationData,
    components: (i32, u8, u8, u8, u8, u8),
    moment: ResolvedMoment,
    selected: (
        Vec<crate::foundation::points::AstrologicalPoint>,
        Vec<String>,
    ),
) -> Result<ResolvedSubjectRequest> {
    let (year, month, day, hour, minute, seconds) = components;
    let (active_points, fixed_stars) = selected;
    let day_of_week = if year < 1 {
        weekday_from_julian_day(moment.julian_day + location.lng / 15.0 / 24.0).to_owned()
    } else {
        weekday_from_local_iso(&moment.local_iso)?.to_owned()
    };
    Ok(ResolvedSubjectRequest {
        name: assembled.name,
        location: LocationData {
            city: assembled.city.expect("resolved assembly retains city"),
            nation: assembled.nation.expect("resolved assembly retains nation"),
            lat: assembled.lat.expect("resolved assembly retains latitude"),
            lng: assembled.lng.expect("resolved assembly retains longitude"),
            tz_str: assembled
                .tz_str
                .expect("resolved assembly retains timezone"),
            altitude: assembled.altitude,
            city_data: location.city_data,
        },
        config,
        civil: CivilLabels {
            year,
            month,
            day,
            hour,
            minute,
            seconds,
            day_of_week,
        },
        moment,
        active_points,
        fixed_stars,
        enrichments: EnrichmentOptions::from(data),
    })
}

/// Prepare complete civil input after the existing configuration/location prefix.
///
/// Point selection precedes civil validation and zone IO; supplied fields need
/// no current clock. BCE and explicit offsets bypass the zone reader. CE wall
/// resolution uses the configured existing host/LMT owner, then the same fixed
/// local→UTC/JD projection and request assembly. Errors retain native causes.
pub(super) fn resolve_complete_host(
    data: &BirthData,
    config: ChartConfiguration,
    location: LocationData,
    paths: &crate::foundation::host_timezone::HostTimezonePaths,
) -> std::result::Result<ResolvedSubjectRequest, super::HostIsoSubjectError> {
    resolve_complete_host_using(
        data,
        config,
        location,
        paths,
        false,
        BirthPoints::Pending(None),
    )
}

/// Prepare complete civil input with the public factory's calendar diagnostics.
/// Configuration/location have already succeeded; points precede constructor
/// errors, which precede zone lookup. Typed BCE and explicit API limits remain.
pub(super) fn resolve_complete_source_host(
    data: &BirthData,
    config: ChartConfiguration,
    location: LocationData,
    paths: &crate::foundation::host_timezone::HostTimezonePaths,
) -> std::result::Result<ResolvedSubjectRequest, super::HostIsoSubjectError> {
    resolve_complete_host_using(
        data,
        config,
        location,
        paths,
        true,
        BirthPoints::Pending(None),
    )
}

/// Select Source civil admission using the facade's point selection stage.
pub(super) fn resolve_complete_source_host_with_points(
    data: &BirthData,
    config: ChartConfiguration,
    location: LocationData,
    paths: &crate::foundation::host_timezone::HostTimezonePaths,
    points: BirthPoints<'_>,
) -> std::result::Result<ResolvedSubjectRequest, super::HostIsoSubjectError> {
    resolve_complete_host_using(data, config, location, paths, true, points)
}

/// Run one complete request with the selected civil-constructor primitive.
/// The public factory validates original signed fields before narrowing. Typed
/// requests keep their own scalar bounds and the same wall-time resolution.
fn resolve_complete_host_using(
    data: &BirthData,
    config: ChartConfiguration,
    location: LocationData,
    paths: &crate::foundation::host_timezone::HostTimezonePaths,
    source_datetime: bool,
    points: BirthPoints<'_>,
) -> std::result::Result<ResolvedSubjectRequest, super::HostIsoSubjectError> {
    let (active_points, fixed_stars) = points.resolve(data)?;
    // Keep the lower year bound at ingress; Julian month lengths alone do
    // not constrain the year. The Gregorian constructor owns its upper limit.
    let (year, month, day, hour, minute) =
        if source_datetime && data.year.is_some_and(|year| year >= MIN_BIRTH_YEAR) {
            complete_civil_fields(data, true)?
        } else {
            checked_civil_fields(data, true)?
        };
    let branch = if source_datetime {
        let fields = [year, month, day, hour, minute, i32::from(data.seconds)];
        if year < 1 {
            preparation::validate_julian_civil(fields)?;
            preparation::Validated::Bce
        } else {
            preparation::validate_source_ce_typed(fields)?
        }
    } else {
        preparation::validate_typed(
            year,
            month as u8,
            day as u8,
            hour as u8,
            minute as u8,
            data.seconds,
        )?
    };
    let components = (
        year,
        month as u8,
        day as u8,
        hour as u8,
        minute as u8,
        data.seconds,
    );
    let assembled = preparation::assemble_typed(data, &location);
    let moment = match branch {
        preparation::Validated::Bce => resolve_moment_bce(components, location.lng)?,
        preparation::Validated::Ce(naive) => {
            let local = if let Some(offset) = data.lmt_offset_seconds {
                let offset = chrono::FixedOffset::east_opt(offset).ok_or_else(|| {
                    KerykeionError::InvalidConfiguration(format!(
                        "UTC offset {offset}s is outside the representable range"
                    ))
                })?;
                naive.and_local_timezone(offset).single().ok_or_else(|| {
                    KerykeionError::InternalError(
                        "a fixed UTC offset resolves every wall time".into(),
                    )
                })?
            } else {
                crate::foundation::time::iso_local::host_wall_native(
                    naive,
                    &location.tz_str,
                    location.lng,
                    data.is_dst,
                    paths,
                )?
                .datetime
            };
            crate::foundation::time::resolve_fixed_local(local)?
        }
    };
    Ok(request_from_parts(
        data,
        assembled,
        config,
        location,
        components,
        moment,
        (active_points, fixed_stars),
    )?)
}
