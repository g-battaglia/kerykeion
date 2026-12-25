//! Typed lunar-phase bracketing, phase selection and factory orchestration.
//!
//! The shared scalar search retains its original operation order and whole-second
//! stopping rule. Providers own only typed positions; there are no host objects,
//! callable tokens, interpreted namespaces or intermediate model documents.
use super::{
    Lunation, LunationEphemeris, LunationPhase, LunationRange, LunationsCollection, SiderealMode,
    ZodiacConfig, ZodiacType, validate_zodiac,
};
use crate::configuration::settings::BodyId;
use crate::sky::smooth_motion::{SmoothReads, motion_bounds};
use crate::techniques::progressions::{NativeProgressionCalendar, ProgressionCalendar};
use crate::{KerykeionError, Result};
use chrono::{Datelike, Timelike};
use std::cell::RefCell;

pub(super) type Configure<'a> = dyn Fn(ZodiacConfig) -> Result<()> + 'a;

/// Find the crossing with real reads only where the side of the target is in doubt.
///
/// The solver uses the sign of the wrapped elongation and nothing else of its
/// value, so a proved sign keeps the same days, midpoints and result. A physical
/// search that fails or finds nothing is repeated with all of its reads, which
/// keeps the original error or absence.
pub(super) fn search<E: LunationEphemeris + ?Sized>(
    provider: &E,
    start: f64,
    target: f64,
    forward: bool,
) -> Result<Option<f64>> {
    let target = target.rem_euclid(360.0);
    let elongation = |(sun, moon): (f64, f64)| (moon - sun).rem_euclid(360.0);
    let from_target = |angle: f64| crate::foundation::utilities::wrap_180(angle - target);
    let reach = super::SOLVER_SEARCH_RANGE_DAYS + 1.0;
    let searched = [start - reach, start + reach];
    if provider.follows_physical_motion()
        && let (Some(moon), Some(sun)) = (
            motion_bounds(BodyId(1), searched),
            motion_bounds(BodyId(0), searched),
        )
    {
        let reads = RefCell::new(SmoothReads::separations(moon, sun));
        let read = |jd| -> Result<f64> {
            let known = reads.borrow().known(jd);
            let angle = match known {
                Some(angle) => angle,
                None => {
                    let angle = elongation(provider.sun_moon_attempt(jd)?);
                    reads.borrow_mut().record(jd, angle);
                    angle
                }
            };
            Ok(from_target(angle))
        };
        let difference = |jd| -> Result<f64> {
            if let Some(estimate) = reads.borrow().estimate(jd) {
                let distance = from_target(estimate.value);
                // The sign also changes at the opposite side of the circle.
                if distance.abs().min(180.0 - distance.abs()) > estimate.error {
                    return Ok(distance);
                }
            }
            read(jd)
        };
        // Reading both ends of the bracket proves that every day before it is
        // served, as the complete search requires.
        match solve(&difference, &read, start, forward) {
            Ok(Some(hit)) => return Ok(Some(hit)),
            Err(error) if error.is_interruption() => return Err(error),
            Ok(None) | Err(_) => {}
        }
    }
    let difference =
        |jd| -> Result<f64> { Ok(from_target(elongation(provider.sun_moon_tropical(jd)?))) };
    solve(&difference, &|_| Ok(0.0), start, forward)
}

/// Bracket the first rising crossing on daily samples, then halve the bracket.
/// `confirm` receives both ends of the bracket before the first halving.
fn solve(
    difference: &dyn Fn(f64) -> Result<f64>,
    confirm: &dyn Fn(f64) -> Result<f64>,
    start: f64,
    forward: bool,
) -> Result<Option<f64>> {
    let step = if forward { 1.0 } else { -1.0 };
    let mut previous = start;
    let mut previous_difference = difference(previous)?;
    let mut bracket = None;
    for day in 1..(super::SOLVER_SEARCH_RANGE_DAYS as i64 + 2) {
        let current = start + step * day as f64;
        let current_difference = difference(current)?;
        let (earlier, later) = if forward {
            (previous_difference, current_difference)
        } else {
            (current_difference, previous_difference)
        };
        if earlier < 0.0 && 0.0 <= later {
            bracket = Some((previous.min(current), previous.max(current)));
            break;
        }
        previous = current;
        previous_difference = current_difference;
    }
    let Some((mut left, mut right)) = bracket else {
        return Ok(None);
    };
    confirm(left)?;
    confirm(right)?;
    for _ in 0..super::SOLVER_MAX_ITERATIONS {
        let middle = (left + right) / 2.0;
        if difference(middle)? < 0.0 {
            left = middle;
        } else {
            right = middle;
        }
        if (right - left).abs() < super::SOLVER_TOLERANCE_DAYS {
            return Ok(Some(middle));
        }
    }
    Ok(Some((left + right) / 2.0))
}

pub(super) fn targets(phases: Option<&[&str]>) -> Result<Vec<LunationPhase>> {
    let Some(phases) = phases else {
        return Ok(LunationPhase::ORDERED.to_vec());
    };
    let mut unknown = std::collections::BTreeSet::new();
    let mut selected = Vec::new();
    for name in phases {
        match LunationPhase::parse(name) {
            Some(phase) => {
                if !selected.contains(&phase) {
                    selected.push(phase);
                }
            }
            None => {
                unknown.insert(*name);
            }
        }
    }
    if !unknown.is_empty() {
        return Err(KerykeionError::value_error(format!(
            "Unknown phase names: {}",
            unknown.into_iter().collect::<Vec<_>>().join(", ")
        )));
    }
    Ok(selected)
}

pub(super) fn iso_bounds(start: &str, end: &str) -> Result<(f64, f64)> {
    let parse = |text| -> crate::foundation::time::CivilIsoResult<chrono::NaiveDateTime> {
        let moment = crate::foundation::time::parse_iso_display_fields_with_civil_error(
            text,
            crate::foundation::time::IsoDisplayProfile::Python314,
        )?;
        if moment.offset_microseconds.is_some() {
            moment.naive_utc().map_err(|error| (error, None))
        } else {
            Ok(moment.civil)
        }
    };
    let parsed =
        (|| -> crate::foundation::time::CivilIsoResult<_> { Ok((parse(start)?, parse(end)?)) })();
    let (start_dt, mut end_dt) = parsed.map_err(|(error, _)| {
        let prefix = format!(
            "Invalid ISO date/datetime for lunation range (start_date={}, end_date={}): ",
            crate::foundation::utilities::python_repr_str(start),
            crate::foundation::utilities::python_repr_str(end),
        );
        KerykeionError::ApplicationWithCause {
            message: format!("{prefix}{error}"),
            cause: Box::new(error),
        }
    })?;
    if crate::techniques::predictive::is_iso_date_only(end) {
        end_dt = end_dt
            .with_hour(23)
            .and_then(|v| v.with_minute(59))
            .and_then(|v| v.with_second(59))
            .and_then(|v| v.with_nanosecond(999_999_000))
            .expect("admitted end-of-day clock");
    }
    let jd = |v: chrono::NaiveDateTime| {
        crate::foundation::angles::julian_day_from_utc(
            v.year(),
            v.month() as u8,
            v.day() as u8,
            v.hour() as u8,
            v.minute() as u8,
            v.second() as u8,
            v.nanosecond(),
        )
    };
    Ok((jd(start_dt), jd(end_dt)))
}

pub(super) fn from_iso_range<E: LunationEphemeris + ?Sized>(
    provider: &E,
    start: &str,
    end: &str,
    phases: Option<&[&str]>,
    zodiac: ZodiacType,
    mode: Option<SiderealMode>,
    configure: Option<&Configure<'_>>,
) -> Result<LunationsCollection> {
    let (start, end) = iso_bounds(start, end)?;
    from_julian_day(provider, start, end, phases, zodiac, mode, configure)
}

pub(super) fn from_julian_day<E: LunationEphemeris + ?Sized>(
    provider: &E,
    start: f64,
    end: f64,
    phases: Option<&[&str]>,
    zodiac: ZodiacType,
    mode: Option<SiderealMode>,
    configure: Option<&Configure<'_>>,
) -> Result<LunationsCollection> {
    from_julian_day_with_calendar(
        provider,
        (start, end),
        phases,
        zodiac,
        mode,
        configure,
        &NativeProgressionCalendar,
    )
}

pub(super) fn from_julian_day_with_calendar<E: LunationEphemeris + ?Sized>(
    provider: &E,
    bounds: (f64, f64),
    phases: Option<&[&str]>,
    zodiac: ZodiacType,
    mode: Option<SiderealMode>,
    configure: Option<&Configure<'_>>,
    calendar: &dyn ProgressionCalendar,
) -> Result<LunationsCollection> {
    LunationRange::from_julian_days(bounds, phases)?
        .scan_with_calendar(provider, zodiac, mode, calendar, configure)
}

pub(super) fn scan_with_calendar<E: LunationEphemeris + ?Sized>(
    provider: &E,
    range: LunationRange,
    zodiac: ZodiacType,
    mode: Option<SiderealMode>,
    configure: Option<&Configure<'_>>,
    calendar: &dyn ProgressionCalendar,
) -> Result<LunationsCollection> {
    let LunationRange { start, end, phases } = range;
    let config = validate_zodiac(zodiac, mode)?;
    let mut lunations = Vec::new();
    if !phases.is_empty() && end > start {
        if (end - start) / super::SEARCH_ADVANCE_DAYS > super::MAX_ITERATIONS as f64 {
            return Err(KerykeionError::value_error(format!(
                "Date range too large to scan at the current resolution (> {} search steps per phase). Narrow the date range.",
                super::MAX_ITERATIONS
            )));
        }
        if let Some(configure) = configure {
            configure(config)?;
        }
        for phase in phases {
            let mut jd = start;
            for _ in 0..super::MAX_ITERATIONS {
                let hit = match provider.phase_search(jd, phase.angle(), true) {
                    Ok(Some(hit)) => hit,
                    Ok(None) => {
                        return Err(KerykeionError::ApplicationError(search_message(
                            phase, jd, None,
                        )));
                    }
                    Err(error) if error.is_interruption() => {
                        return Err(error);
                    }
                    Err(error) => {
                        return Err(KerykeionError::ApplicationWithCause {
                            message: search_message(phase, jd, Some(&error)),
                            cause: Box::new(error),
                        });
                    }
                };
                if hit > end {
                    break;
                }
                let (sun, moon) = provider.sun_moon_tropical(hit)?;
                let difference = (moon.rem_euclid(360.0) - sun.rem_euclid(360.0) - phase.angle())
                    .rem_euclid(360.0);
                if difference.min(360.0 - difference) <= super::PHASE_ANGLE_TOL {
                    let (sun, moon) = provider.sun_moon_chart(hit)?;
                    let (y, m, d, h, minute, s) =
                        crate::techniques::predictive::calendar_components_with(
                            calendar, hit, true,
                        )?;
                    let year = if y < 0 {
                        format!("-{:04}", i64::from(y).abs())
                    } else {
                        format!("{y:04}")
                    };
                    lunations.push(Lunation {
                        phase: phase.name().into(),
                        julian_day: hit,
                        iso_utc: format!("{year}-{m:02}-{d:02}T{h:02}:{minute:02}:{s:02}Z"),
                        sun: crate::foundation::angles::point_from_degree(
                            sun.rem_euclid(360.0),
                            "Sun",
                            crate::foundation::points::PointType::AstrologicalPoint,
                        )?,
                        moon: crate::foundation::angles::point_from_degree(
                            moon.rem_euclid(360.0),
                            "Moon",
                            crate::foundation::points::PointType::AstrologicalPoint,
                        )?,
                    });
                }
                jd = hit + super::SEARCH_ADVANCE_DAYS;
            }
        }
        lunations.sort_by(|a, b| {
            a.julian_day
                .partial_cmp(&b.julian_day)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
    }
    Ok(LunationsCollection {
        start_jd: start,
        end_jd: end,
        lunations,
    })
}

fn search_message(phase: LunationPhase, jd: f64, error: Option<&KerykeionError>) -> String {
    let detail = error
        .map(ToString::to_string)
        .unwrap_or_else(|| "the ephemeris backend could not compute Sun/Moon positions".into());
    format!(
        "Lunar phase search ('{}') failed at JD {jd:.5}: {detail}. This usually means the date falls outside the available ephemeris range; narrow the date range.",
        phase.name()
    )
}

#[cfg(test)]
mod iso_tests {
    use super::*;
    use std::error::Error;

    #[test]
    fn range_iso_failures_retain_the_shared_value_error_cause() {
        for (input, detail) in [
            ("not-a-date", "Invalid isoformat string: 'not-a-date'"),
            (
                "2002-02-30",
                "day 30 must be in range 1..28 for month 2 in year 2002",
            ),
        ] {
            let error = iso_bounds(input, "2002-03-01").unwrap_err();
            assert_eq!(
                error.to_string(),
                format!(
                    "Invalid ISO date/datetime for lunation range (start_date={}, end_date='2002-03-01'): {detail}",
                    crate::foundation::utilities::python_repr_str(input),
                ),
            );
            let cause = error
                .source()
                .unwrap()
                .downcast_ref::<KerykeionError>()
                .unwrap();
            assert_eq!(
                cause.kind(),
                crate::foundation::error::ErrorKind::InvalidValue
            );
            assert_eq!(cause.to_string(), detail);
        }
    }
}
