//! Bounded Newton refinement and sign-by-sign void-of-course orchestration.
//!
//! Provider Julian days are UT; longitudes are chart-zodiac degrees and rates
//! degrees/day. Crossing and aspect refinement deliberately have different
//! exhaustion policies. Neither changes the provider's numerical work or treats
//! an unevaluated iterate as a measured accuracy guarantee.

use super::{
    ANGLE_EPSILON, BackendLongitudes, DateTime, KerykeionError, LongitudeProvider, MAX_ITERATIONS,
    MEAN_LUNAR_SPEED, PositionService, RawAspect, RawMoment, RawVoidWindow, Result, SiderealMode,
    Sign, Utc, VocAspectEvent, VocBody, VocPlanet, VoidOfCourseLocalMoment,
    VoidOfCourseMoonFactory, VoidOfCourseSettings, VoidOfCourseState, VoidWindow, VoidWindows,
    ZodiacType, format_utc_iso, julian_day_from_utc, validate_zodiac,
};
use crate::sky::smooth_motion::motion_bounds;
use std::collections::HashSet;

#[cfg(test)]
mod termination_contracts;

/// Relative longitude-speed floor, in degrees/day, checked before aspect error.
const MIN_RELATIVE_SPEED_DEG_PER_DAY: f64 = 1e-10;
/// First sign's inclusive lower-edge allowance, in Julian days.
const INITIAL_ENTRY_ALLOWANCE_DAYS: f64 = 1e-3;
/// Later lower edges and exclusive upper-edge offsets, in Julian days.
const SIGN_EDGE_ALLOWANCE_DAYS: f64 = 1e-6;
/// Farthest relative angle, in degrees, at which a real aspect can still fall
/// inside the searched sign. The Moon covers at most 30 degrees there and the
/// fastest retrograde body adds under 4, so about 34 would already suffice.
const REACHABLE_SEPARATION_DEG: f64 = 45.0;
/// Days read on both sides before skipping. Discarded candidates start up to
/// about 53 days away, and a coverage failure there must still be reported.
const SKIPPED_SEED_REACH_DAYS: f64 = 60.0;

fn body(planet: VocPlanet) -> VocBody {
    match planet {
        VocPlanet::Sun => VocBody::Sun,
        VocPlanet::Mercury => VocBody::Mercury,
        VocPlanet::Venus => VocBody::Venus,
        VocPlanet::Mars => VocBody::Mars,
        VocPlanet::Jupiter => VocBody::Jupiter,
        VocPlanet::Saturn => VocBody::Saturn,
    }
}

/// Advance the Moon crossing estimate from `jd + guess` in UT Julian days.
/// `target` is chart-zodiac longitude in degrees. A zero speed or angular error
/// strictly below `ANGLE_EPSILON` returns the current iterate before updating.
/// Exhaustion returns the iterate after the last Newton update, without another
/// provider read or residual check; it can therefore be unconverged. Provider
/// position/difference failures propagate rather than becoming absence.
pub(super) fn crossing(p: &dyn LongitudeProvider, jd: f64, target: f64, guess: f64) -> Result<f64> {
    let mut jd = jd + guess;
    for _ in 0..MAX_ITERATIONS {
        let (longitude, speed) = p.lon_speed(jd, VocBody::Moon)?;
        let error = p.difference(longitude, target)?;
        if speed == 0.0 || error.abs() < ANGLE_EPSILON {
            break;
        }
        jd -= error / speed;
    }
    Ok(jd)
}

/// Refine Moon-minus-body separation to a signed degree target in UT days.
/// Both positions are read on every iteration. A near-zero relative speed
/// returns `None` before checking angular error, even at an exact target.
/// Only an evaluated iterate strictly inside the angular threshold returns
/// `Some`; exhaustion returns `None`, unlike [`crossing`]. Provider failures
/// remain errors, not nonconvergence or an invented event.
pub(super) fn perfection(
    p: &dyn LongitudeProvider,
    jd: f64,
    body: VocBody,
    target: f64,
) -> Result<Option<f64>> {
    let mut jd = jd;
    for _ in 0..MAX_ITERATIONS {
        let (moon_lon, moon_speed) = p.lon_speed(jd, VocBody::Moon)?;
        let (body_lon, body_speed) = p.lon_speed(jd, body)?;
        let separation = p.difference(moon_lon, body_lon)?;
        let error = p.difference(separation, target)?;
        let relative = moon_speed - body_speed;
        if relative.abs() < MIN_RELATIVE_SPEED_DEG_PER_DAY {
            return Ok(None);
        }
        if error.abs() < ANGLE_EPSILON {
            return Ok(Some(jd));
        }
        jd -= error / relative;
    }
    Ok(None)
}

/// Whether every seed that a distance skip would drop is served by `p`.
///
/// Near a coverage end the original search fails on such seeds, so the caller
/// keeps the complete sequence there and reports the same error. The distance
/// is proved only for the measured motions, dates and Ptolemaic angles.
fn distant_seeds_are_served(
    p: &dyn LongitudeProvider,
    jd: f64,
    settings: &VoidOfCourseSettings,
) -> bool {
    let reach = [jd - SKIPPED_SEED_REACH_DAYS, jd + SKIPPED_SEED_REACH_DAYS];
    let measured = |body: VocBody| motion_bounds(body.body_id(), reach).is_some();
    p.follows_physical_motion()
        && measured(VocBody::Moon)
        && settings.bodies.iter().all(|planet| measured(body(*planet)))
        && settings
            .aspects
            .iter()
            .all(|(_, degrees)| (0.0..=180.0).contains(degrees))
        && [-SKIPPED_SEED_REACH_DAYS, SKIPPED_SEED_REACH_DAYS]
            .into_iter()
            .all(|offset| {
                std::iter::once(VocBody::Moon)
                    .chain(settings.bodies.iter().map(|planet| body(*planet)))
                    .all(|body| p.lon_speed(jd + offset, body).is_ok())
            })
}

/// Collect first accepted planet/aspect candidates, then sort by UTC instant.
/// Guesses include three angular wraps. Accept refinement in the half-open
/// interval `[start - start_tol, end - end_tol)`; tolerances are days, not
/// angular precision. A nonpositive coarse Moon speed uses the inherited mean
/// only for estimates; every refinement still reads the original provider.
/// Candidates beyond `REACHABLE_SEPARATION_DEG` cannot be accepted for a
/// physical sky and are not refined when their seeds are known to be served.
pub(super) fn aspects_raw(
    p: &dyn LongitudeProvider,
    jd: f64,
    start: f64,
    end: f64,
    start_tol: f64,
    end_tol: f64,
    settings: &VoidOfCourseSettings,
) -> Result<Vec<RawAspect>> {
    let (moon_lon, mut moon_speed) = p.lon_speed(jd, VocBody::Moon)?;
    if moon_speed <= 0.0 {
        moon_speed = MEAN_LUNAR_SPEED;
    }
    let skip_unreachable = distant_seeds_are_served(p, jd, settings);
    let mut events = Vec::new();
    for planet in &settings.bodies {
        let body = body(*planet);
        let (longitude, speed) = p.lon_speed(jd, body)?;
        let relative = moon_speed - speed;
        if relative <= 0.0 {
            continue;
        }
        let separation = p.difference(moon_lon, longitude)?;
        for (aspect, degrees) in &settings.aspects {
            let targets = [*degrees, -*degrees];
            let count = if *degrees == 0.0 || *degrees == 180.0 {
                1
            } else {
                2
            };
            for target in &targets[..count] {
                let delta = *target - separation;
                for wrap in [-1.0, 0.0, 1.0] {
                    let distance = delta + 360.0 * wrap;
                    if skip_unreachable && distance.abs() > REACHABLE_SEPARATION_DEG {
                        continue;
                    }
                    let guess = jd + distance / relative;
                    if let Some(refined) = perfection(p, guess, body, *target)?
                        && start - start_tol <= refined
                        && refined < end - end_tol
                    {
                        events.push(RawAspect {
                            planet: *planet,
                            aspect: *aspect,
                            degrees: *degrees,
                            exact_time: julian_utc(refined)?,
                        });
                    }
                }
            }
        }
    }
    let mut unique = HashSet::new();
    events.retain(|event| unique.insert((event.planet, event.aspect)));
    events.sort_by_key(|event| event.exact_time);
    Ok(events)
}

pub(super) fn moment_raw(
    p: &dyn LongitudeProvider,
    moment: DateTime<Utc>,
    jd: f64,
    settings: &VoidOfCourseSettings,
) -> Result<RawMoment> {
    let (moon_lon, mut moon_speed) = p.lon_speed(jd, VocBody::Moon)?;
    if moon_speed <= 0.0 {
        moon_speed = MEAN_LUNAR_SPEED;
    }
    let sign = (moon_lon.div_euclid(30.0) as i32).rem_euclid(12) as usize;
    let floor = sign as f64 * 30.0;
    let ceiling = floor + 30.0;
    let ingress_jd = crossing(
        p,
        jd,
        ceiling.rem_euclid(360.0),
        (ceiling - moon_lon) / moon_speed,
    )?;
    let entry_jd = crossing(p, jd, floor, (floor - moon_lon) / moon_speed)?;
    let current = aspects_raw(
        p,
        jd,
        entry_jd,
        ingress_jd,
        INITIAL_ENTRY_ALLOWANCE_DAYS,
        SIGN_EDGE_ALLOWANCE_DAYS,
        settings,
    )?;
    let ingress = julian_utc(ingress_jd)?;
    let last_aspect = current.last().cloned();
    let void_start = match &last_aspect {
        Some(event) => event.exact_time,
        None => julian_utc(entry_jd)?,
    };
    let is_void = void_start <= moment;
    let next_ingress = crossing(
        p,
        ingress_jd,
        (ceiling + 30.0).rem_euclid(360.0),
        30.0 / moon_speed,
    )?;
    let following = aspects_raw(
        p,
        (ingress_jd + next_ingress) / 2.0,
        ingress_jd,
        next_ingress,
        SIGN_EDGE_ALLOWANCE_DAYS,
        SIGN_EDGE_ALLOWANCE_DAYS,
        settings,
    )?;
    Ok(RawMoment {
        sign_index: sign,
        next_sign_index: (sign + 1) % 12,
        is_void,
        ingress,
        void_start,
        last_aspect,
        next_aspect: following.into_iter().next(),
    })
}

/// Enumerate bounded sign spans and retain windows overlapping the UT range.
/// An inverted/empty range returns before provider/calendar work. The span
/// budget is the inherited `trunc((end - start) / 2) + 4`, not an exhaustive
/// guarantee for arbitrary accelerated synthetic providers. Each span retains
/// the crossing/refinement policies above; output durations are minutes rounded
/// half-even to two decimals, not a claim about astronomical event accuracy.
pub(super) fn windows_raw(
    p: &dyn LongitudeProvider,
    start: f64,
    end: f64,
    settings: &VoidOfCourseSettings,
) -> Result<Vec<RawVoidWindow>> {
    if end <= start {
        return Ok(Vec::new());
    }
    let range_start = julian_utc(start)?;
    let range_end = julian_utc(end)?;
    let (moon_lon, mut moon_speed) = p.lon_speed(start, VocBody::Moon)?;
    if moon_speed <= 0.0 {
        moon_speed = MEAN_LUNAR_SPEED;
    }
    let mut sign = (moon_lon.div_euclid(30.0) as i32).rem_euclid(12) as usize;
    let mut floor = sign as f64 * 30.0;
    let mut entry = crossing(
        p,
        start,
        floor.rem_euclid(360.0),
        (floor - moon_lon) / moon_speed,
    )?;
    let spans = ((end - start) / 2.0).trunc() + 4.0;
    if !spans.is_finite() || spans > usize::MAX as f64 {
        return Err(KerykeionError::value_error(
            "void-of-course range exceeds native scan capacity",
        ));
    }
    let mut windows = Vec::new();
    for span in 0..spans as usize {
        if entry > end {
            break;
        }
        let ceiling = floor + 30.0;
        let (_, mut speed) = p.lon_speed(entry, VocBody::Moon)?;
        if speed <= 0.0 {
            speed = MEAN_LUNAR_SPEED;
        }
        let ingress_jd = crossing(p, entry, ceiling.rem_euclid(360.0), 30.0 / speed)?;
        let events = aspects_raw(
            p,
            (entry + ingress_jd) / 2.0,
            entry,
            ingress_jd,
            if span == 0 {
                INITIAL_ENTRY_ALLOWANCE_DAYS
            } else {
                SIGN_EDGE_ALLOWANCE_DAYS
            },
            SIGN_EDGE_ALLOWANCE_DAYS,
            settings,
        )?;
        let ingress = julian_utc(ingress_jd)?;
        let last_aspect = events.last().cloned();
        let void_start = match &last_aspect {
            Some(event) => event.exact_time,
            None => julian_utc(entry)?,
        };
        if ingress >= range_start && void_start <= range_end {
            let micros = (ingress - void_start).num_microseconds().ok_or_else(|| {
                KerykeionError::NumericalOverflow("void window exceeds microsecond capacity".into())
            })?;
            windows.push(RawVoidWindow {
                sign_index: sign,
                next_sign_index: (sign + 1) % 12,
                duration_minutes: crate::foundation::numbers::round_half_even(
                    micros as f64 / 1e6 / 60.0,
                    2,
                ),
                void_start,
                void_end: ingress,
                last_aspect,
            });
        }
        entry = ingress_jd;
        sign = (sign + 1) % 12;
        floor = (floor + 30.0).rem_euclid(360.0);
    }
    Ok(windows)
}

pub(super) fn julian_utc(jd: f64) -> Result<DateTime<Utc>> {
    crate::sky::sun_times::julian_day_to_utc(jd)
}

fn public_event(event: RawAspect) -> Result<VocAspectEvent> {
    VocAspectEvent::new(event.planet, event.aspect, event.degrees, event.exact_time)
}

#[cfg(test)]
pub(super) fn aspects(
    p: &dyn LongitudeProvider,
    jd: f64,
    start: f64,
    end: f64,
    start_tol: f64,
    end_tol: f64,
) -> Result<Vec<VocAspectEvent>> {
    aspects_raw(
        p,
        jd,
        start,
        end,
        start_tol,
        end_tol,
        &VoidOfCourseSettings::default(),
    )?
    .into_iter()
    .map(public_event)
    .collect()
}

#[cfg(test)]
use super::{MomentOutcome, RawWindow};

#[cfg(test)]
pub(super) fn moment(
    p: &dyn LongitudeProvider,
    moment: DateTime<Utc>,
    jd: f64,
) -> Result<MomentOutcome> {
    let value = moment_raw(p, moment, jd, &VoidOfCourseSettings::default())?;
    Ok(MomentOutcome {
        sign_index: value.sign_index,
        is_void: value.is_void,
        ingress: value.ingress,
        void_start: value.void_start,
        last_aspect: value.last_aspect.map(public_event).transpose()?,
        next_aspect: value.next_aspect.map(public_event).transpose()?,
    })
}

#[cfg(test)]
pub(super) fn windows(p: &dyn LongitudeProvider, start: f64, end: f64) -> Result<Vec<RawWindow>> {
    windows_raw(p, start, end, &VoidOfCourseSettings::default())?
        .into_iter()
        .map(|value| {
            Ok(RawWindow {
                sign_index: value.sign_index,
                void_start: value.void_start,
                void_end: value.void_end,
                last_aspect: value.last_aspect.map(public_event).transpose()?,
            })
        })
        .collect()
}

pub(super) fn local_moment_with_paths(
    moment: VoidOfCourseLocalMoment<'_>,
    paths: &crate::foundation::host_timezone::HostTimezonePaths,
) -> Result<DateTime<Utc>> {
    let VoidOfCourseLocalMoment {
        year,
        month,
        day,
        hour,
        minute,
        zone,
    } = moment;
    let zone = crate::sky::sun_times::TimezoneReader::from_factory_host(zone, paths)
        .map_err(crate::foundation::time::iso_local::HostPreparationError::into_kerykeion_error)?;
    crate::sky::sun_times::localize_factory_moment_with_reader(
        year, month, day, hour, minute, &zone,
    )
}

#[cfg(test)]
pub(super) fn local_moment(
    year: i32,
    month: i32,
    day: i32,
    hour: i32,
    minute: i32,
    zone: &str,
) -> Result<DateTime<Utc>> {
    local_moment_with_paths(
        VoidOfCourseLocalMoment {
            year,
            month,
            day,
            hour,
            minute,
            zone,
        },
        &crate::foundation::host_timezone::HostTimezonePaths::from_environment(),
    )
}

pub(super) fn from_datetime<B: PositionService>(
    backend: &B,
    moment: VoidOfCourseLocalMoment<'_>,
    zodiac: ZodiacType,
    mode: Option<SiderealMode>,
) -> Result<VoidOfCourseState> {
    use chrono::{Datelike, Timelike};
    let moment = local_moment_with_paths(
        moment,
        &crate::foundation::host_timezone::HostTimezonePaths::from_environment(),
    )?;
    let config = validate_zodiac(zodiac, mode)?;
    let p = BackendLongitudes::new(backend, config.zodiac, config.sidereal);
    let jd = julian_day_from_utc(
        moment.year(),
        moment.month() as u8,
        moment.day() as u8,
        moment.hour() as u8,
        moment.minute() as u8,
        moment.second() as u8,
        moment.nanosecond(),
    );
    let value = moment_raw(&p, moment, jd, &VoidOfCourseSettings::default()).map_err(|cause| {
        match cause {
            cause @ KerykeionError::BackendFailure(_) => KerykeionError::ApplicationWithCause {
                message: format!("Void-of-course computation failed at {}: {cause}. This usually means the date falls outside the available ephemeris range; narrow the date range.", format_utc_iso(&moment)),
                cause: Box::new(cause),
            },
            cause => cause,
        }
    })?;
    Ok(VoidOfCourseState {
        is_void_of_course: value.is_void,
        moon_sign: Sign::ORDERED[value.sign_index],
        next_sign: Sign::ORDERED[(value.sign_index + 1) % 12],
        ingress: value.ingress.into(),
        void_start: value.void_start.into(),
        void_end: value.ingress.into(),
        last_aspect: value.last_aspect.map(public_event).transpose()?,
        next_aspect: value.next_aspect.map(public_event).transpose()?,
    })
}

pub(super) fn from_iso_range<B: PositionService>(
    backend: &B,
    start: &str,
    end: &str,
    zodiac: ZodiacType,
    mode: Option<SiderealMode>,
) -> Result<VoidWindows> {
    let (start_jd, end_jd) = VoidOfCourseMoonFactory::iso_range_bounds(start, end)?;
    let config = validate_zodiac(zodiac, mode)?;
    let p = BackendLongitudes::new(backend, config.zodiac, config.sidereal);
    let windows = windows_raw(&p, start_jd, end_jd, &VoidOfCourseSettings::default()).map_err(|cause| {
        let expected = matches!(&cause,
            KerykeionError::BackendFailure(_) | KerykeionError::NumericalOverflow(_) | KerykeionError::InvalidValue(_))
            || matches!(cause.callback_kind(), Some(crate::foundation::error::CallbackKind::InvalidValue | crate::foundation::error::CallbackKind::OutOfRange));
        if expected {
            KerykeionError::ApplicationWithCause {
                message: format!("Void-of-course window scan failed for [{}, {}]: {cause}. This usually means the date falls outside the available ephemeris range; narrow the date range.", crate::foundation::utilities::python_repr_str(start), crate::foundation::utilities::python_repr_str(end)),
                cause: Box::new(cause),
            }
        } else { cause }
    })?;
    Ok(VoidWindows {
        start_jd,
        end_jd,
        windows: windows
            .into_iter()
            .map(|value| {
                Ok(VoidWindow {
                    moon_sign: Sign::ORDERED[value.sign_index],
                    next_sign: Sign::ORDERED[(value.sign_index + 1) % 12],
                    void_start: value.void_start.into(),
                    void_end: value.void_end.into(),
                    duration_minutes: value.duration_minutes,
                    last_aspect: value.last_aspect.map(public_event).transpose()?,
                })
            })
            .collect::<Result<_>>()?,
    })
}
