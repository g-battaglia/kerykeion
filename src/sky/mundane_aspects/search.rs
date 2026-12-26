//! Direct scalar grid, bisection, segment emission and factory selection.

use super::{
    ASPECT_DEGREES, BISECTION_ITERS, CANONICAL_ORDER, DEFAULT_ASPECTS, DEFAULT_POINTS,
    KerykeionError, MAX_SAMPLES, MAX_SPLIT_DEPTH, MundaneAspect, MundaneAspectEvent,
    MundaneAspectsCollection, MundaneBody, MundaneEphemeris, MundaneSearchOptions, Result,
    STEP_DAYS, Sign, ZodiacConfig, aspect_degrees, mundane_body, round_half_even, validate_zodiac,
};
use crate::sky::smooth_motion::{Estimate, MotionBounds, SmoothReads};
use crate::techniques::progressions::{NativeProgressionCalendar, ProgressionCalendar};
use std::collections::{BTreeSet, HashMap, HashSet};

type Configure<'a> = dyn Fn(ZodiacConfig) -> Result<()> + 'a;

fn residual<E: MundaneEphemeris + ?Sized>(
    ephemeris: &E,
    jd: f64,
    a: i32,
    b: i32,
    target: f64,
) -> Result<f64> {
    let (a, _) = ephemeris.lon_speed_id(jd, a)?;
    let (b, _) = ephemeris.lon_speed_id(jd, b)?;
    ephemeris.difference(ephemeris.difference(a, b)?, target)
}

/// Residual at `day`, or an estimate certain to lie on the same side of zero.
///
/// A bisection uses only that side, so both answers lead to the same midpoints.
/// `reads` collects the real values; `None` always reads.
pub(super) fn residual_side<E: MundaneEphemeris + ?Sized>(
    ephemeris: &E,
    day: f64,
    [a, b]: [i32; 2],
    target: f64,
    reads: Option<&mut SmoothReads>,
    interpolated: Option<Estimate>,
) -> Result<f64> {
    let Some(reads) = reads else {
        return residual(ephemeris, day, a, b, target);
    };
    for estimate in [interpolated, reads.estimate(day)].into_iter().flatten() {
        let side = crate::foundation::utilities::wrap_180(estimate.value);
        if side.abs().min(180.0 - side.abs()) > estimate.error {
            return Ok(side);
        }
    }
    let value = residual(ephemeris, day, a, b, target)?;
    reads.record(day, value);
    Ok(value)
}

fn bisect_ids<E: MundaneEphemeris + ?Sized>(
    ephemeris: &E,
    a: i32,
    b: i32,
    mut left: f64,
    mut right: f64,
    target: f64,
    smooth: Option<[MotionBounds; 2]>,
) -> Result<f64> {
    let mut reads = smooth.map(|[a, b]| SmoothReads::separations(a, b));
    let mut fa = residual(ephemeris, left, a, b, target)?;
    if let Some(reads) = &mut reads {
        reads.record(left, fa);
    }
    for _ in 0..BISECTION_ITERS {
        let middle = (left + right) / 2.0;
        let fm = residual_side(ephemeris, middle, [a, b], target, reads.as_mut(), None)?;
        if fm == 0.0 {
            return Ok(middle);
        }
        if (fa < 0.0) != (fm < 0.0) {
            right = middle;
        } else {
            left = middle;
            fa = fm;
        }
    }
    Ok((left + right) / 2.0)
}

#[derive(Clone, Copy)]
pub(super) struct AspectSample {
    pub(super) day: f64,
    pub(super) separation: f64,
    pub(super) relative_speed: f64,
}

#[derive(Clone, Copy)]
pub(super) struct AspectPair<'a> {
    pub(super) names: [&'a str; 2],
    pub(super) ids: [i32; 2],
    /// Bounds of both motions, unless every sample must be read.
    pub(super) smooth: Option<[MotionBounds; 2]>,
}

pub(super) fn segment<E: MundaneEphemeris + ?Sized>(
    ephemeris: &E,
    pair: AspectPair<'_>,
    left: AspectSample,
    right: AspectSample,
    aspects: &[(String, f64)],
    out: &mut Vec<MundaneAspectEvent>,
    depth: u8,
) -> Result<()> {
    let [a, b] = pair.ids;
    let [na, nb] = pair.names;
    let AspectSample {
        day: t0,
        separation: s0,
        relative_speed: r0,
    } = left;
    let AspectSample {
        day: t1,
        separation: s1,
        relative_speed: r1,
    } = right;
    if (r0 < 0.0) != (r1 < 0.0) && depth < MAX_SPLIT_DEPTH {
        let middle = (t0 + t1) / 2.0;
        let (la, ra) = ephemeris.lon_speed_id(middle, a)?;
        let (lb, rb) = ephemeris.lon_speed_id(middle, b)?;
        let separation = ephemeris.difference(la, lb)?;
        let midpoint = AspectSample {
            day: middle,
            separation,
            relative_speed: ra - rb,
        };
        segment(ephemeris, pair, left, midpoint, aspects, out, depth + 1)?;
        segment(ephemeris, pair, midpoint, right, aspects, out, depth + 1)?;
        return Ok(());
    }
    for (name, degree) in aspects {
        let targets = [*degree, -*degree];
        let count = if *degree == 0.0 || *degree == 180.0 {
            1
        } else {
            2
        };
        for target in &targets[..count] {
            let h0 = ephemeris.difference(s0, *target)?;
            let h1 = ephemeris.difference(s1, *target)?;
            let hit = if h0 == 0.0 {
                Some(t0)
            } else if h1 == 0.0 {
                Some(t1)
            } else if (h0 < 0.0) != (h1 < 0.0) && h0.abs() + h1.abs() < 180.0 {
                Some(bisect_ids(ephemeris, a, b, t0, t1, *target, pair.smooth)?)
            } else {
                None
            };
            if let Some(julian_day) = hit {
                out.push(MundaneAspectEvent {
                    point_a: na.into(),
                    point_b: nb.into(),
                    aspect: name.clone(),
                    degrees: *degree,
                    julian_day,
                });
            }
        }
    }
    Ok(())
}

pub(super) fn scan_raw<E: MundaneEphemeris + ?Sized>(
    ephemeris: &E,
    start: f64,
    end: f64,
    bodies: &[(String, i32)],
    aspects: &[(String, f64)],
) -> Result<Vec<MundaneAspectEvent>> {
    if end <= start || bodies.len() < 2 || aspects.is_empty() {
        return Ok(Vec::new());
    }
    let count = ((end - start) / STEP_DAYS).trunc() + 1.0;
    if !count.is_finite() || count > MAX_SAMPLES as f64 {
        return Err(KerykeionError::value_error(format!(
            "Date range too large to scan at the current resolution (> {MAX_SAMPLES} samples). Narrow the date range.",
        )));
    }
    let mut grid = (0..count as usize)
        .map(|i| start + i as f64 * STEP_DAYS)
        .collect::<Vec<_>>();
    if grid.last().is_some_and(|last| *last < end) {
        grid.push(end);
    }
    let mut events = match super::estimated::scan(ephemeris, &grid, bodies, aspects) {
        Some(Ok(events)) => events,
        Some(Err(error)) if error.is_interruption() => return Err(error),
        // A failed read repeats the scan below, which reports its own error.
        Some(Err(_)) | None => scan_grid(ephemeris, &grid, bodies, aspects)?,
    };
    let mut keys = HashSet::new();
    events.retain(|event| {
        keys.insert((
            event.point_a.clone(),
            event.point_b.clone(),
            event.aspect.clone(),
            (event.julian_day * 86400.0).round_ties_even() as i128,
        ))
    });
    events.sort_by(|a, b| a.julian_day.total_cmp(&b.julian_day));
    Ok(events)
}

/// Read every body over the complete grid, then test every pair in every cell.
fn scan_grid<E: MundaneEphemeris + ?Sized>(
    ephemeris: &E,
    grid: &[f64],
    bodies: &[(String, i32)],
    aspects: &[(String, f64)],
) -> Result<Vec<MundaneAspectEvent>> {
    // The public utility accepts caller names, including duplicate keys. As in
    // the source dictionaries, their final sample array supplies every pair.
    let mut samples = HashMap::new();
    for (name, id) in bodies {
        let values = grid
            .iter()
            .map(|jd| ephemeris.lon_speed_id(*jd, *id))
            .collect::<Result<Vec<_>>>()?;
        samples.insert(name.as_str(), values);
    }
    let mut events = Vec::new();
    for (i, (na, a)) in bodies.iter().enumerate().take(bodies.len() - 1) {
        for (nb, b) in &bodies[i + 1..] {
            let aa = &samples[na.as_str()];
            let bb = &samples[nb.as_str()];
            let pair = AspectPair {
                names: [na, nb],
                ids: [*a, *b],
                smooth: None,
            };
            for k in 0..grid.len().saturating_sub(1) {
                let left_separation = ephemeris.difference(aa[k].0, bb[k].0)?;
                let right_separation = ephemeris.difference(aa[k + 1].0, bb[k + 1].0)?;
                segment(
                    ephemeris,
                    pair,
                    AspectSample {
                        day: grid[k],
                        separation: left_separation,
                        relative_speed: aa[k].1 - bb[k].1,
                    },
                    AspectSample {
                        day: grid[k + 1],
                        separation: right_separation,
                        relative_speed: aa[k + 1].1 - bb[k + 1].1,
                    },
                    aspects,
                    &mut events,
                    0,
                )?;
            }
        }
    }
    Ok(events)
}

pub(super) fn scan<E: MundaneEphemeris + ?Sized>(
    ephemeris: &E,
    start: f64,
    end: f64,
    bodies: &[(String, MundaneBody)],
    aspects: &[(String, f64)],
) -> Result<Vec<MundaneAspectEvent>> {
    scan_raw(
        ephemeris,
        start,
        end,
        &bodies
            .iter()
            .map(|(name, body)| (name.clone(), body.id.0))
            .collect::<Vec<_>>(),
        aspects,
    )
}

pub(super) fn build_with_calendar<E: MundaneEphemeris + ?Sized>(
    ephemeris: &E,
    event: &MundaneAspectEvent,
    calendar: &dyn ProgressionCalendar,
) -> Result<MundaneAspect> {
    let a = mundane_body(&event.point_a).ok_or_else(|| {
        KerykeionError::InvalidConfiguration("unknown admitted mundane point".into())
    })?;
    let b = mundane_body(&event.point_b).ok_or_else(|| {
        KerykeionError::InvalidConfiguration("unknown admitted mundane point".into())
    })?;
    let (la, ra) = ephemeris.lon_speed_id(event.julian_day, a.id.0)?;
    let (lb, rb) = ephemeris.lon_speed_id(event.julian_day, b.id.0)?;
    let (y, m, d, h, minute, s) =
        crate::techniques::predictive::calendar_components_with(calendar, event.julian_day, true)?;
    let year = if y < 0 {
        format!("-{:04}", i64::from(y).abs())
    } else {
        format!("{y:04}")
    };
    let sign = |longitude: f64| {
        Sign::ORDERED[((longitude.div_euclid(30.0) as i32).rem_euclid(12)) as usize]
    };
    Ok(MundaneAspect {
        point_a: event.point_a.clone(),
        point_b: event.point_b.clone(),
        aspect: event.aspect.clone(),
        aspect_degrees: event.degrees,
        julian_day: event.julian_day,
        iso_utc: format!("{year}-{m:02}-{d:02}T{h:02}:{minute:02}:{s:02}Z"),
        point_a_longitude: round_half_even(la, 6),
        point_b_longitude: round_half_even(lb, 6),
        point_a_sign: sign(la),
        point_b_sign: sign(lb),
        point_a_retrograde: ra < 0.0,
        point_b_retrograde: rb < 0.0,
    })
}

#[cfg(test)]
pub(super) fn build<E: MundaneEphemeris + ?Sized>(
    ephemeris: &E,
    event: &MundaneAspectEvent,
) -> Result<MundaneAspect> {
    build_with_calendar(ephemeris, event, &NativeProgressionCalendar)
}

pub(super) fn from_jd_with_calendar<E: MundaneEphemeris + ?Sized>(
    ephemeris: &E,
    start: f64,
    end: f64,
    options: MundaneSearchOptions<'_>,
    calendar: &dyn ProgressionCalendar,
    configure: Option<&Configure<'_>>,
) -> Result<MundaneAspectsCollection> {
    crate::techniques::predictive::validate_julian_bounds(start, end).map_err(
        |error| match error {
            KerykeionError::InvalidConfiguration(message) => KerykeionError::value_error(message),
            error => error,
        },
    )?;
    let requested = options.points.unwrap_or(&DEFAULT_POINTS);
    let unknown = requested
        .iter()
        .filter(|name| mundane_body(name).is_none())
        .copied()
        .collect::<BTreeSet<_>>();
    if !unknown.is_empty() {
        return Err(KerykeionError::value_error(format!(
            "Unknown points: {}. Valid: {}",
            unknown.into_iter().collect::<Vec<_>>().join(", "),
            CANONICAL_ORDER
                .iter()
                .map(|body| body.name)
                .collect::<Vec<_>>()
                .join(", ")
        )));
    }
    let bodies = CANONICAL_ORDER
        .iter()
        .filter(|body| requested.contains(&body.name))
        .map(|body| (body.name.to_owned(), *body))
        .collect::<Vec<_>>();
    let requested = options.aspects.unwrap_or(&DEFAULT_ASPECTS);
    let unknown = requested
        .iter()
        .filter(|name| aspect_degrees(name).is_none())
        .copied()
        .collect::<BTreeSet<_>>();
    if !unknown.is_empty() {
        return Err(KerykeionError::value_error(format!(
            "Unknown aspects: {}. Valid: {}",
            unknown.into_iter().collect::<Vec<_>>().join(", "),
            ASPECT_DEGREES
                .iter()
                .map(|(name, _)| *name)
                .collect::<Vec<_>>()
                .join(", ")
        )));
    }
    let mut selected: Vec<(String, f64)> = Vec::new();
    for name in requested {
        if !selected
            .iter()
            .any(|(previous, _)| previous.as_str() == *name)
        {
            selected.push((
                (*name).to_owned(),
                aspect_degrees(name).ok_or_else(|| {
                    KerykeionError::InvalidConfiguration("unknown admitted mundane aspect".into())
                })?,
            ));
        }
    }
    let config = validate_zodiac(options.zodiac, options.sidereal)?;
    let mut models = Vec::new();
    if end > start && bodies.len() >= 2 && !selected.is_empty() {
        if let Some(configure) = configure {
            configure(config)?;
        }
        for event in scan(ephemeris, start, end, &bodies, &selected)? {
            models.push(build_with_calendar(ephemeris, &event, calendar)?);
        }
    }
    Ok(MundaneAspectsCollection {
        start_jd: start,
        end_jd: end,
        aspects: models,
    })
}

pub(super) fn from_jd<E: MundaneEphemeris + ?Sized>(
    ephemeris: &E,
    start: f64,
    end: f64,
    options: MundaneSearchOptions<'_>,
) -> Result<MundaneAspectsCollection> {
    from_jd_with_calendar(
        ephemeris,
        start,
        end,
        options,
        &NativeProgressionCalendar,
        None,
    )
}

#[cfg(test)]
pub(super) fn bisect<E: MundaneEphemeris + ?Sized>(
    ephemeris: &E,
    a: MundaneBody,
    b: MundaneBody,
    left: f64,
    right: f64,
    target: f64,
) -> Result<f64> {
    bisect_ids(ephemeris, a.id.0, b.id.0, left, right, target, None)
}
