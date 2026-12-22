//! Typed ingress sampling, bounded subdivision and bracket refinement.
//!
//! Julian days are UT and longitudes chart-zodiac degrees. Sampling and recursion
//! limits define which excursions can be observed; they are not a completeness
//! guarantee for arbitrary providers or an astronomical accuracy certificate.
use super::{
    BISECTION_ITERS, Ingress, IngressBody, IngressBoundary, IngressEphemeris, IngressSample,
    MAX_SUBDIVISION_DEPTH, MIN_SEGMENT_DAYS, Result, SIGN_COUNT, ang_diff, read_longitude,
    read_sign, round_half_even, season_marker_for, sign_for, step_days_for,
};

#[cfg(test)]
mod termination_contracts;

/// Bisect an admitted angular bracket for at most `BISECTION_ITERS` halvings.
/// Inputs/output are UT Julian days; `boundary` is a wrapped degree longitude.
/// An exactly zero midpoint residual returns immediately. Otherwise return the
/// final time midpoint without a final residual read or convergence flag.
/// The caller owns the bracket assumption; no endpoint-sign proof is added.
/// Provider failures propagate at their original read.
pub(super) fn bisect<E: IngressEphemeris + ?Sized>(
    ephemeris: &E,
    body: IngressBody,
    mut left: f64,
    mut right: f64,
    boundary: f64,
) -> Result<f64> {
    let mut fa = ang_diff(read_longitude(ephemeris, body, left)?, boundary);
    for _ in 0..BISECTION_ITERS {
        let mid = (left + right) / 2.0;
        let fm = ang_diff(read_longitude(ephemeris, body, mid)?, boundary);
        if fm == 0.0 {
            return Ok(mid);
        }
        if (fa < 0.0) != (fm < 0.0) {
            right = mid;
        } else {
            left = mid;
            fa = fm;
        }
    }
    Ok((left + right) / 2.0)
}

/// Build an [`Ingress`] for a boundary crossing at its refinement instant.
/// The provider owns the observable calendar read; its failures propagate.
///
/// Only the Sun's cardinal crossings mark seasons, and ONLY in the tropical
/// frame — a sidereal cardinal boundary is not the equinox/solstice, so
/// `season_marker` stays `None` for every sidereal ingress. In a tropical
/// scan the boundary IS the tropical longitude.
pub fn build_ingress<E: IngressEphemeris + ?Sized>(
    ephemeris: &E,
    geometry: IngressBoundary<'_>,
) -> Result<Ingress> {
    let IngressBoundary {
        name,
        julian_day: day,
        from_sign_num: from,
        to_sign_num: to,
        retrograde: retro,
        longitude: boundary,
        tropical,
    } = geometry;
    let iso_utc = ephemeris.iso_utc(day)?;
    let entered = sign_for(to).code().to_owned();
    let entered_num = to.rem_euclid(SIGN_COUNT);
    let previous = sign_for(from).code().to_owned();
    let previous_num = from.rem_euclid(SIGN_COUNT);
    let longitude = round_half_even(boundary, 6);
    let season = if name == "Sun" && tropical {
        season_marker_for(boundary.rem_euclid(360.0))
    } else {
        None
    };
    Ok(Ingress {
        planet: name.to_owned(),
        julian_day: day,
        iso_utc,
        sign: entered,
        sign_num: i64::from(entered_num),
        from_sign: previous,
        from_sign_num: i64::from(previous_num),
        retrograde: retro,
        ecliptic_longitude: longitude,
        season_marker: season,
    })
}

/// Probe/subdivide sign intervals, then refine the selected boundary.
/// Equal endpoint signs receive one midpoint probe unless depth/time limits
/// already stop the branch. If that midpoint has the same sign too, no deeper
/// probes occur: an off-midpoint excursion can remain invisible. Multiple-sign
/// endpoint differences recurse only within the same fixed limits. This is the
/// inherited bounded sampling policy, not exhaustive root isolation.
/// Emit ingresses between the sampled endpoints, subdividing to catch crossings the
/// endpoints hide (a forward + retrograde re-crossing inside one interval).
///
/// Mirrors `_emit_segment`: equal endpoints can still hide a there-and-back
/// excursion across a boundary near a station (probe the midpoint; if it
/// sits in another sign, two crossings are hidden here — recurse into both
/// halves); more than one boundary between the endpoints (a fast body, or a
/// multi-crossing interval) splits so each half resolves one boundary.
/// Otherwise the adjacent signs locate a single boundary: `diff == 1` is
/// forward (top of `sign_a`), `diff == 11` is retrograde (bottom of
/// `sign_a`).
pub fn emit_segment<E: IngressEphemeris + ?Sized>(
    ephemeris: &E,
    body: IngressBody,
    left: IngressSample,
    right: IngressSample,
    found: &mut Vec<Ingress>,
    depth: u8,
    tropical: bool,
) -> Result<()> {
    let IngressSample {
        julian_day: a,
        sign_number: sign_a,
    } = left;
    let IngressSample {
        julian_day: b,
        sign_number: sign_b,
    } = right;
    if sign_a == sign_b {
        if depth >= MAX_SUBDIVISION_DEPTH || b - a <= MIN_SEGMENT_DAYS {
            return Ok(());
        }
        let mid = (a + b) / 2.0;
        let midpoint = IngressSample {
            julian_day: mid,
            sign_number: read_sign(ephemeris, body, mid)?,
        };
        if midpoint.sign_number != sign_a {
            emit_segment(ephemeris, body, left, midpoint, found, depth + 1, tropical)?;
            emit_segment(ephemeris, body, midpoint, right, found, depth + 1, tropical)?;
        }
        return Ok(());
    }
    let difference = (sign_b - sign_a).rem_euclid(SIGN_COUNT);
    if difference != 1
        && difference != 11
        && depth < MAX_SUBDIVISION_DEPTH
        && b - a > MIN_SEGMENT_DAYS
    {
        let mid = (a + b) / 2.0;
        let midpoint = IngressSample {
            julian_day: mid,
            sign_number: read_sign(ephemeris, body, mid)?,
        };
        emit_segment(ephemeris, body, left, midpoint, found, depth + 1, tropical)?;
        emit_segment(ephemeris, body, midpoint, right, found, depth + 1, tropical)?;
        return Ok(());
    }
    let retro = difference == 11;
    let index = if retro { sign_a } else { sign_a + 1 };
    let boundary = f64::from(index * 30).rem_euclid(360.0);
    let day = bisect(ephemeris, body, a, b, boundary)?;
    found.push(build_ingress(
        ephemeris,
        IngressBoundary {
            name: body.name,
            julian_day: day,
            from_sign_num: sign_a,
            to_sign_num: sign_b,
            retrograde: retro,
            longitude: boundary,
            tropical,
        },
    )?);
    Ok(())
}

/// Sample a body at its established day step, retaining event/callback order.
/// The final step is clamped to `end`. Midpoint subdivision cannot guarantee
/// every arbitrarily short excursion; callers retain range/capacity admission
/// and the existing endpoint/deduplication policy outside this helper.
pub(super) fn scan<E: IngressEphemeris + ?Sized>(
    ephemeris: &E,
    body: IngressBody,
    start: f64,
    end: f64,
    tropical: bool,
) -> Result<Vec<Ingress>> {
    let mut found = Vec::new();
    let step = step_days_for(body.name);
    let mut day = start;
    let mut previous = read_sign(ephemeris, body, day)?;
    while day < end {
        let candidate = day + step;
        let next = if end < candidate { end } else { candidate };
        let current = read_sign(ephemeris, body, next)?;
        emit_segment(
            ephemeris,
            body,
            IngressSample {
                julian_day: day,
                sign_number: previous,
            },
            IngressSample {
                julian_day: next,
                sign_number: current,
            },
            &mut found,
            0,
            tropical,
        )?;
        previous = current;
        day = next;
    }
    Ok(found)
}
