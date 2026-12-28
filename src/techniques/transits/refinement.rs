//! Transit snapshots, run grouping and exact-moment refinement on typed data.
use super::{
    Aspect, AspectOptions, Subject, TransitEvent, TransitEventsRange, TransitMoment,
    TransitRuntime, TransitsFactory, TransitsRange,
};
use crate::{
    KerykeionError, Result,
    analysis::aspects::{AspectMovement, AspectRuntimeSettings},
    backend::{PositionRequest, PositionService},
    sky::smooth_motion::{Estimate, SmoothReads, SolarRegion, motion_bounds},
};
use chrono::{Datelike, Duration, Timelike};
#[cfg(test)]
use std::cell::RefCell;

fn capacity() -> KerykeionError {
    KerykeionError::UnrepresentableInstant("transit datetime exceeds native capacity".into())
}
fn divide_delta(value: i64, divisor: i64) -> Result<i64> {
    if divisor == 0 {
        return Err(KerykeionError::InvalidConfiguration(
            "integer division or modulo by zero".into(),
        ));
    }
    crate::foundation::calendar_utilities::nearest_i64_ratio(i128::from(value), i128::from(divisor))
        .ok_or_else(capacity)
}
fn emit(runtime: &TransitRuntime<'_>, level: super::TransitLogLevel, message: &str) -> Result<()> {
    if let Some(sink) = runtime.log {
        return sink(level, message);
    }
    match level {
        super::TransitLogLevel::Warning => log::warn!("{message}"),
        super::TransitLogLevel::Info => log::info!("{message}"),
    };
    Ok(())
}
/// Warn once when the largest positive gap exceeds the shortest half window.
pub(super) fn undersampled<'a>(
    factory: &TransitsFactory,
    labels: impl ExactSizeIterator<Item = &'a str>,
    runtime: &TransitRuntime<'_>,
) -> Result<()> {
    let gaps = super::labels::sampling_gaps(labels)?;
    let Some(step) = gaps.into_iter().max_by(f64::total_cmp) else {
        return Ok(());
    };
    let mut fastest: Option<(&String, f64)> = None;
    for point in &factory.active_points {
        if let Some((_, speed)) = super::TYPICAL_DAILY_MOTION_DEGREES
            .iter()
            .find(|(name, _)| name.as_str() == point)
            && fastest.is_none_or(|(_, old)| *speed > old)
        {
            fastest = Some((point, *speed));
        }
    }
    let Some((point, speed)) = fastest else {
        return Ok(());
    };
    let orb = factory
        .active_aspects
        .iter()
        .map(|a| a.orb)
        .filter(|orb| *orb > 0.0)
        .min_by(f64::total_cmp)
        .unwrap_or(0.0);
    if orb <= 0.0 {
        return Ok(());
    }
    let half = orb / speed;
    if step > half {
        emit(
            runtime,
            super::TransitLogLevel::Warning,
            &format!(
                "Transit sampling step ({step:.2} days) exceeds half the in-orb window ({half:.2} days) of the fastest active point ({point}, ~{speed:.1}°/day at the tightest {orb:.1}° orb). Fast aspects may be missed or merged; use a finer ephemeris step (e.g. hours instead of days)."
            ),
        )?;
    }
    Ok(())
}
/// Analyze one moving subject against the fixed natal chart. Geometry,
/// diagnostics and point ordering are shared by both sampling strategies.
pub(super) fn sample_aspects(
    factory: &TransitsFactory,
    sample: &Subject,
    options: &AspectOptions,
    settings: &AspectRuntimeSettings,
    runtime: &TransitRuntime<'_>,
) -> Result<Vec<Aspect>> {
    let result = crate::analysis::aspects::dual_chart_aspects_with_settings(
        sample.into(),
        (&factory.natal).into(),
        options,
        crate::analysis::aspects::FixedAspectSubjects {
            first: false,
            second: true,
        },
        settings,
        runtime.geometry,
        runtime.diagnostics,
    )?;
    Ok(result.aspects)
}

/// Collect snapshots from subjects already owned by the factory.
pub(super) fn moments_using(
    factory: &TransitsFactory,
    include: bool,
    runtime: &TransitRuntime<'_>,
) -> Result<TransitsRange> {
    undersampled(factory, factory.sample_labels(), runtime)?;
    let defaults;
    let settings = match runtime.settings {
        Some(settings) => settings,
        None => {
            defaults = crate::analysis::aspects::AspectRuntimeSettings::default();
            &defaults
        }
    };
    let mut moments = Vec::with_capacity(factory.ephemeris.len());
    let options = factory.aspect_options();
    for sample in &factory.ephemeris {
        moments.push(TransitMoment {
            date: sample.iso_formatted_utc_datetime.clone(),
            aspects: sample_aspects(factory, sample, &options, settings, runtime)?,
            subject: include.then(|| Box::new(sample.clone())),
        });
    }
    Ok(TransitsRange {
        dates: Some(
            factory
                .ephemeris
                .iter()
                .map(|subject| subject.iso_formatted_utc_datetime.clone())
                .collect(),
        ),
        subject: Some(Box::new(factory.natal.clone())),
        transits: moments,
    })
}
pub(super) fn moments(factory: &TransitsFactory, include: bool) -> Result<TransitsRange> {
    moments_using(factory, include, &TransitRuntime::default())
}

type Row = (String, f64, AspectMovement);
fn minima(orbs: &[f64]) -> Vec<usize> {
    if orbs.len() == 1 {
        return vec![0];
    }
    let mut result: Vec<usize> = Vec::new();
    for (index, &current) in orbs.iter().enumerate() {
        let minimum = match (index.checked_sub(1).map(|i| orbs[i]), orbs.get(index + 1)) {
            (None, Some(right)) => current < *right,
            (Some(left), None) => current < left,
            (Some(left), Some(right)) => {
                current <= left && current <= *right && (current < left || current < *right)
            }
            _ => false,
        };
        if minimum {
            if result.last().is_some_and(|&previous| {
                orbs[previous] == current && orbs[previous + 1..index].iter().all(|v| *v == current)
            }) {
                continue;
            }
            result.push(index);
        }
    }
    if result.is_empty() && !orbs.is_empty() {
        let mut best = 0;
        for index in 1..orbs.len() {
            if orbs[index] < orbs[best] {
                best = index
            }
        }
        result.push(best);
    }
    result
}
#[cfg(test)]
pub(super) fn minima_indices(run: &[(usize, f64, AspectMovement)]) -> Result<Vec<usize>> {
    Ok(minima(&run.iter().map(|row| row.1).collect::<Vec<_>>()))
}
pub(super) fn split_rows(track: &[Row], step: Option<f64>) -> Result<Vec<Vec<Row>>> {
    if track.is_empty() {
        return Ok(vec![]);
    }
    let Some(step) = step.filter(|step| *step > 0.0) else {
        return Ok(vec![track.to_vec()]);
    };
    let threshold = 1.5 * step * 86400.0;
    let mut result = vec![];
    let mut current = vec![track[0].clone()];
    for pair in track.windows(2) {
        let gap = (super::labels::day_number(&pair[1].0)? - super::labels::day_number(&pair[0].0)?)
            * 86400.0;
        if gap > threshold {
            result.push(current);
            current = vec![pair[1].clone()]
        } else {
            current.push(pair[1].clone())
        }
    }
    result.push(current);
    Ok(result)
}
fn shifted(value: &str, days: f64) -> Option<String> {
    let mut date = crate::foundation::time::parse_iso_display_moment(
        value,
        crate::foundation::time::IsoDisplayProfile::Python314,
    )
    .ok()?;
    let micros = crate::foundation::numbers::round_half_even(days * 86400.0 * 1e6, 0);
    if !micros.is_finite() || micros < i64::MIN as f64 || micros >= -(i64::MIN as f64) {
        return None;
    }
    date.civil = date
        .civil
        .checked_add_signed(Duration::microseconds(micros as i64))?;
    if !(1..=9999).contains(&date.civil.year()) {
        return None;
    }
    Some(super::assembly::display_date(date))
}
/// Typed refinement service receives only names, bracket labels and iteration count.
pub type Refiner<'a> = dyn FnMut([&str; 3], [&str; 2], usize) -> Result<Option<(String, f64)>> + 'a;
/// Preserve the public runtime's diagnostic and geometry callbacks for stored charts.
pub(super) fn events_using(
    factory: &TransitsFactory,
    runtime: &TransitRuntime<'_>,
    refiner: Option<&mut Refiner<'_>>,
    iterations: usize,
) -> Result<TransitEventsRange> {
    let data = moments_using(factory, false, runtime)?;
    events_from_moments(
        factory,
        data.transits.into_iter().map(Ok),
        runtime,
        refiner,
        iterations,
    )
}

/// Accumulate in-orb readings in first-seen order. Keep every time label for
/// cadence and truncation checks, including samples without any aspects.
/// A failed sample stops the scan before any refinement probes are made.
pub(super) fn events_from_moments(
    factory: &TransitsFactory,
    moments: impl Iterator<Item = Result<TransitMoment>>,
    runtime: &TransitRuntime<'_>,
    mut refiner: Option<&mut Refiner<'_>>,
    iterations: usize,
) -> Result<TransitEventsRange> {
    let mut dates = Vec::new();
    let mut tracks: Vec<((String, String, String), Vec<Row>)> = Vec::new();
    let mut track_indices = std::collections::HashMap::new();
    for moment in moments {
        let moment = moment?;
        for aspect in moment.aspects {
            let key = (aspect.p1_name, aspect.p2_name, aspect.aspect);
            let index = *track_indices.entry(key.clone()).or_insert_with(|| {
                tracks.push((key, vec![]));
                tracks.len() - 1
            });
            tracks[index]
                .1
                .push((moment.date.clone(), aspect.orbit, aspect.aspect_movement));
        }
        dates.push(moment.date);
    }
    let first = dates.first().map(String::as_str);
    let last = dates.last().map(String::as_str);
    let step = super::labels::representative_step(dates.iter().map(String::as_str))?;
    let supports = matches!(
        factory.natal.perspective_type,
        crate::foundation::systems::Perspective::ApparentGeocentric
            | crate::foundation::systems::Perspective::TrueGeocentric
    );
    if refiner.is_some() && !supports {
        emit(
            runtime,
            super::TransitLogLevel::Info,
            &format!(
                "Exact-moment refinement skipped for perspective_type={} (only Apparent/True Geocentric supported); keeping coarse sample values.",
                crate::foundation::utilities::python_repr_str(
                    factory.natal.perspective_type.as_str()
                )
            ),
        )?;
    }
    let mut events = Vec::new();
    for ((one, two, aspect), track) in tracks {
        for run in split_rows(&track, step)? {
            let minima = minima(&run.iter().map(|row| row.1).collect::<Vec<_>>());
            for (pass, &index) in minima.iter().enumerate() {
                let mut exact = run[index].0.clone();
                let mut orb = run[index].1;
                let rate = if let Some(after) = run.get(index + 1) {
                    let days =
                        super::labels::day_number(&after.0)? - super::labels::day_number(&exact)?;
                    (days > 0.0).then(|| {
                        crate::foundation::numbers::round_half_even((after.1 - orb) / days, 6)
                    })
                } else {
                    None
                };
                if let (Some(refiner), Some(step)) = (
                    refiner.as_deref_mut().filter(|_| supports),
                    step.filter(|step| *step != 0.0),
                ) {
                    let left = if index > 0 {
                        Some(run[index - 1].0.clone())
                    } else if Some(run[0].0.as_str()) == first {
                        Some(run[0].0.clone())
                    } else {
                        shifted(&run[0].0, -step)
                    };
                    let end = run.len() - 1;
                    let right = if index < end {
                        Some(run[index + 1].0.clone())
                    } else if Some(run[end].0.as_str()) == last {
                        Some(run[end].0.clone())
                    } else {
                        shifted(&run[end].0, step)
                    };
                    if let (Some(left), Some(right)) = (left, right)
                        && let Some((date, value)) =
                            refiner([&one, &two, &aspect], [&left, &right], iterations)?
                        && value < orb
                    {
                        exact = date;
                        orb = value;
                    }
                }
                let head = &run[0];
                let tail = &run[run.len() - 1];
                events.push(TransitEvent {
                    p1_name: one.clone(),
                    p2_name: two.clone(),
                    aspect: aspect.clone(),
                    applying_start: (pass == 0
                        && Some(head.0.as_str()) != first
                        && head.2 != AspectMovement::Separating)
                        .then(|| head.0.clone()),
                    exact_moment: exact,
                    separating_end: (pass + 1 == minima.len()
                        && Some(tail.0.as_str()) != last
                        && tail.2 != AspectMovement::Applying)
                        .then(|| tail.0.clone()),
                    min_orb: crate::foundation::numbers::round_half_even(orb, 6),
                    orb_rate: rate,
                });
            }
        }
    }
    let mut keyed = events
        .into_iter()
        .map(|event| super::labels::chronological_key(&event.exact_moment).map(|key| (key, event)))
        .collect::<Result<Vec<_>>>()?;
    keyed.sort_by_key(|row| row.0);
    Ok(TransitEventsRange {
        events: keyed.into_iter().map(|(_, event)| event).collect(),
        subject: Some(factory.natal.clone()),
    })
}
pub(super) fn events(
    factory: &TransitsFactory,
    backend: Option<&dyn PositionService>,
    iterations: usize,
) -> Result<TransitEventsRange> {
    events_with_log(factory, backend, iterations, None)
}

/// Keep native refinement/settings while substituting only diagnostic delivery.
pub(super) fn events_with_log(
    factory: &TransitsFactory,
    backend: Option<&dyn PositionService>,
    iterations: usize,
    log: Option<&super::TransitLog<'_>>,
) -> Result<TransitEventsRange> {
    let mut callback = |names: [&str; 3], dates: [&str; 2], count: usize| {
        refine(
            factory,
            backend.expect("selected refinement provider"),
            names,
            dates,
            count,
        )
    };
    events_using(
        factory,
        &TransitRuntime {
            log,
            ..TransitRuntime::default()
        },
        backend.map(|_| &mut callback as &mut Refiner<'_>),
        iterations,
    )
}
/// Orbs at refinement probes, read only when an estimate is not enough.
///
/// An orb changes by at most the change in longitude, so it inherits the error of
/// the estimated longitude. `None` always means that a position was not served.
struct EstimatedProbes<'a> {
    reads: SmoothReads,
    longitude: &'a mut dyn FnMut(f64) -> Result<Option<f64>>,
    orb_of: &'a dyn Fn(f64) -> Result<Option<f64>>,
}

impl EstimatedProbes<'_> {
    fn read(&mut self, julian_day: f64) -> Result<Option<f64>> {
        let longitude = match self.reads.known(julian_day) {
            Some(longitude) => longitude,
            None => {
                let Some(longitude) = (self.longitude)(julian_day)? else {
                    return Ok(None);
                };
                self.reads.record(julian_day, longitude);
                longitude
            }
        };
        (self.orb_of)(longitude)
    }

    /// The orb estimated from earlier reads. An instant without an estimate, as
    /// for Mercury and Venus next to the Sun, is read.
    fn estimate(&mut self, julian_day: f64) -> Result<Option<Estimate>> {
        let Some(longitude) = self.reads.estimate(julian_day) else {
            let orb = self.read(julian_day)?;
            return Ok(orb.map(|value| Estimate { value, error: 0.0 }));
        };
        Ok((self.orb_of)(longitude.value)?.map(|value| Estimate {
            value,
            error: longitude.error,
        }))
    }

    /// Two orbs whose order is certain, or both read.
    fn comparable(&mut self, days: [f64; 2]) -> Result<Option<[Estimate; 2]>> {
        for day_to_read in [Some(days[0]), Some(days[1]), None] {
            let (Some(one), Some(two)) = (self.estimate(days[0])?, self.estimate(days[1])?) else {
                return Ok(None);
            };
            if (one.value - two.value).abs() > one.error + two.error {
                return Ok(Some([one, two]));
            }
            if let Some(day) = day_to_read {
                self.read(day)?;
            }
        }
        let (Some(one), Some(two)) = (self.read(days[0])?, self.read(days[1])?) else {
            return Ok(None);
        };
        Ok(Some([one, two].map(|value| Estimate { value, error: 0.0 })))
    }
}

/// Source of a [`ContinuousMotion`](crate::backend::ContinuousMotion) over a range,
/// for a search with about that many complete reads.
pub type MotionProof<'a> = dyn Fn([f64; 2], usize) -> Option<crate::backend::ContinuousMotion> + 'a;

/// What one probe reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Probe {
    /// The complete position, any part of which may fail.
    Position,
    /// Only the longitude: the proof covers every read left out.
    Longitude,
}

/// Refine one bracket with the same calendar arithmetic and three probes per step.
/// A missing probe keeps the coarse event; extension exceptions can propagate.
///
/// `motion` proves the motion of `position` over a range; it may do so only while
/// `geometry` is the ordinary signed difference. Probes that cannot decide a
/// comparison or be the best one are then estimated from earlier reads.
#[allow(clippy::too_many_arguments)]
pub fn refine_using(
    factory: &TransitsFactory,
    names: [&str; 3],
    dates: [&str; 2],
    iterations: usize,
    motion: &MotionProof<'_>,
    settings: &crate::analysis::aspects::AspectRuntimeSettings,
    geometry: &dyn Fn(f64, f64) -> Result<Option<f64>>,
    position: &mut dyn FnMut(
        f64,
        crate::foundation::points::AstrologicalPoint,
        crate::configuration::settings::BodyId,
        Probe,
    ) -> Result<Option<f64>>,
) -> Result<Option<(String, f64)>> {
    if !matches!(
        factory.natal.perspective_type,
        crate::foundation::systems::Perspective::ApparentGeocentric
            | crate::foundation::systems::Perspective::TrueGeocentric
    ) {
        return Ok(None);
    }
    let point = crate::foundation::points::AstrologicalPoint::ALL_NAMES
        .iter()
        .find(|name| name.eq_ignore_ascii_case(names[1]))
        .and_then(|name| name.parse().ok())
        .and_then(|point| factory.natal.point(point));
    let Some(natal) = point else { return Ok(None) };
    let body = crate::configuration::settings::standard_body_ids()
        .into_iter()
        .find(|(name, _)| name.as_str() == names[0])
        .or_else(|| {
            crate::configuration::settings::TNO_PLANETS_ORDERED
                .iter()
                .find(|(name, _)| name.as_str() == names[0])
                .map(|(name, number)| {
                    (
                        *name,
                        crate::configuration::settings::BodyId(10000 + number),
                    )
                })
        });
    let Some((point, body)) = body else {
        return Ok(None);
    };
    let Some(setting) = settings
        .aspects
        .iter()
        .find(|setting| setting.name == names[2])
    else {
        return Ok(None);
    };
    let mut left = match crate::foundation::time::parse_iso_display_moment(
        dates[0],
        crate::foundation::time::IsoDisplayProfile::Python314,
    ) {
        Ok(value) => value,
        Err(_) => return Ok(None),
    };
    let mut right = match crate::foundation::time::parse_iso_display_moment(
        dates[1],
        crate::foundation::time::IsoDisplayProfile::Python314,
    ) {
        Ok(value) => value,
        Err(_) => return Ok(None),
    };
    if left.offset_microseconds.is_some() != right.offset_microseconds.is_some() {
        return Err(KerykeionError::InvalidType(
            "can't subtract offset-naive and offset-aware datetimes".into(),
        ));
    }
    let add = |mut date: crate::foundation::time::IsoDisplayMoment,
               delta: i64|
     -> Result<crate::foundation::time::IsoDisplayMoment> {
        date.civil = date
            .civil
            .checked_add_signed(Duration::microseconds(delta))
            .filter(|date| (1..=9999).contains(&date.year()))
            .ok_or_else(capacity)?;
        Ok(date)
    };
    let delta = |one: crate::foundation::time::IsoDisplayMoment,
                 two: crate::foundation::time::IsoDisplayMoment|
     -> Result<i64> {
        (two.naive_utc()? - one.naive_utc()?)
            .num_microseconds()
            .ok_or_else(capacity)
    };
    let julian_day = |date: crate::foundation::time::IsoDisplayMoment| -> Result<f64> {
        let civil = date.naive_utc()?;
        Ok(crate::foundation::angles::julian_day_from_utc(
            civil.year(),
            civil.month() as u8,
            civil.day() as u8,
            civil.hour() as u8,
            civil.minute() as u8,
            civil.second() as u8,
            civil.nanosecond(),
        ))
    };
    let orb_of = |longitude: f64| -> Result<Option<f64>> {
        Ok(geometry(longitude, natal.abs_pos)?
            .map(|angle| (angle.abs() - f64::from(setting.degree)).abs()))
    };
    let bracket = [julian_day(left)?, julian_day(right)?];
    // The proof covers apparent positions only; true ones keep every read.
    let proof = (factory.natal.perspective_type
        == crate::foundation::systems::Perspective::ApparentGeocentric)
        .then(|| motion(bracket, iterations.saturating_mul(2).saturating_add(1)))
        .flatten()
        .and_then(|motion| motion_bounds(body, motion));
    if let Some(bounds) = proof {
        let (mut left, mut right) = (left, right);
        let mut search = || -> Result<Option<(_, f64)>> {
            let solar = if bounds.bent_by_sun {
                let sun = crate::configuration::settings::BodyId(0);
                let Some(longitude) = position(
                    bracket[0],
                    crate::foundation::points::AstrologicalPoint::Sun,
                    sun,
                    Probe::Longitude,
                )?
                else {
                    return Ok(None);
                };
                Some(SolarRegion::from_sun(bracket[0], longitude))
            } else {
                None
            };
            let mut probes = EstimatedProbes {
                reads: SmoothReads::longitudes(bounds, solar),
                longitude: &mut |jd| position(jd, point, body, Probe::Longitude),
                orb_of: &orb_of,
            };
            // Both ends are the basis of the first estimates.
            for end in bracket {
                if probes.read(end)?.is_none() {
                    return Ok(None);
                }
            }
            let mut tried = Vec::with_capacity(2 * iterations.min(64) + 1);
            for _ in 0..iterations {
                let third = divide_delta(delta(left, right)?, 3)?;
                let one = add(left, third)?;
                let two = add(right, third.checked_neg().ok_or_else(capacity)?)?;
                let days = [julian_day(one)?, julian_day(two)?];
                let Some(orbs) = probes.comparable(days)? else {
                    return Ok(None);
                };
                tried.push((one, days[0], orbs[0]));
                tried.push((two, days[1], orbs[1]));
                if orbs[0].value < orbs[1].value {
                    right = two
                } else {
                    left = one
                }
                // The interval no longer shrinks: more rounds repeat these dates.
                if third == 0 {
                    break;
                }
            }
            let middle = add(left, divide_delta(delta(left, right)?, 2)?)?;
            let day = julian_day(middle)?;
            let Some(orb) = probes.estimate(day)? else {
                return Ok(None);
            };
            tried.push((middle, day, orb));
            // Read each probe that may be the smallest, in the original order.
            let limit = tried
                .iter()
                .map(|(_, _, orb)| orb.value + orb.error)
                .fold(f64::INFINITY, f64::min);
            let mut best: Option<(_, f64)> = None;
            for (date, day, _) in tried
                .iter()
                .filter(|(_, _, orb)| orb.value - orb.error <= limit)
            {
                let Some(orb) = probes.read(*day)? else {
                    return Ok(None);
                };
                if best.is_none_or(|(_, smallest)| orb < smallest) {
                    best = Some((*date, orb));
                }
            }
            Ok(best)
        };
        return Ok(search()?.map(|(best, orb)| {
            (
                super::assembly::display_date(best),
                crate::foundation::numbers::round_half_even(orb, 6),
            )
        }));
    }
    let mut orb_at = |date: crate::foundation::time::IsoDisplayMoment| -> Result<Option<f64>> {
        let Some(longitude) = position(julian_day(date)?, point, body, Probe::Position)? else {
            return Ok(None);
        };
        orb_of(longitude)
    };
    let mut best = left;
    let mut orb = 999.0;
    for _ in 0..iterations {
        let third = divide_delta(delta(left, right)?, 3)?;
        let one = add(left, third)?;
        let two = add(right, third.checked_neg().ok_or_else(capacity)?)?;
        let Some(one_orb) = orb_at(one)? else {
            return Ok(None);
        };
        let Some(two_orb) = orb_at(two)? else {
            return Ok(None);
        };
        if one_orb < orb {
            orb = one_orb;
            best = one;
        }
        if two_orb < orb {
            orb = two_orb;
            best = two;
        }
        if one_orb < two_orb {
            right = two
        } else {
            left = one
        }
    }
    let middle = add(left, divide_delta(delta(left, right)?, 2)?)?;
    let Some(value) = orb_at(middle)? else {
        return Ok(None);
    };
    if value < orb {
        orb = value;
        best = middle;
    }
    Ok(Some((
        super::assembly::display_date(best),
        crate::foundation::numbers::round_half_even(orb, 6),
    )))
}
pub(super) fn refine(
    factory: &TransitsFactory,
    backend: &dyn PositionService,
    names: [&str; 3],
    dates: [&str; 2],
    iterations: usize,
) -> Result<Option<(String, f64)>> {
    refine_using(
        factory,
        names,
        dates,
        iterations,
        &|range, complete_reads| backend.continuous_motion(range, complete_reads),
        &crate::analysis::aspects::AspectRuntimeSettings::default(),
        &|one, two| Ok(Some(crate::analysis::aspects::difdeg2n(one, two))),
        &mut |jd, point, body, probe| {
            let request = PositionRequest {
                julian_day: jd,
                point,
                body,
                zodiac: factory.natal.zodiac_type,
                sidereal: factory.natal.sidereal_mode,
                custom_ayanamsa_t0: factory.natal.custom_ayanamsa_t0,
                custom_ayanamsa_ayan_t0: factory.natal.custom_ayanamsa_ayan_t0,
                perspective: factory.natal.perspective_type,
                observer: None,
                planetocentric_center: None,
            };
            let longitude = match probe {
                Probe::Position => backend.position(&request).map(|place| place.longitude),
                Probe::Longitude => backend.ecliptic_longitude(&request),
            };
            Ok(longitude.ok())
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn timedelta_integer_quotients_preserve_exact_source_rounding() {
        for (value, divisor, expected) in [
            (1, 2, 0),
            (3, 2, 2),
            (-3, 2, -2),
            (3, -2, -2),
            (5, 2, 2),
            (315537897599999999, 3, 105179299200000000),
            (i64::MIN, 1, i64::MIN),
        ] {
            assert_eq!(divide_delta(value, divisor).unwrap(), expected);
        }
        assert!(divide_delta(i64::MIN, -1).is_err());
        assert!(divide_delta(1, 0).is_err());
    }
    #[test]
    fn typed_refinement_uses_source_three_probes_and_naive_microsecond_dates() {
        struct Curve(RefCell<Vec<crate::backend::PositionRequest>>, bool);
        impl PositionService for Curve {
            fn continuous_motion(
                &self,
                range: [f64; 2],
                _: usize,
            ) -> Option<crate::backend::ContinuousMotion> {
                self.1
                    .then(|| crate::backend::ContinuousMotion::over(range))
            }
            fn engine(&self) -> crate::backend::EngineId {
                crate::backend::EngineId::Swiss
            }
            fn position(
                &self,
                request: &PositionRequest,
            ) -> Result<crate::backend::EclipticPosition> {
                self.0.borrow_mut().push(request.clone());
                Ok(crate::backend::EclipticPosition {
                    longitude: (request.julian_day - 2451545.5) * if self.1 { 1.0 } else { 10.0 },
                    latitude: 0.0,
                    distance: 1.0,
                    longitude_speed: 10.0,
                    latitude_speed: 0.0,
                    distance_speed: 0.0,
                    declination: 0.0,
                    source: crate::backend::EphemerisSource::Other,
                    precision_class: crate::backend::PrecisionClass::NumericalModel,
                    source_is_requested: true,
                })
            }
        }
        let mut natal: crate::foundation::models::Subject =
            serde_json::from_str(include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/validation/references/reference-ephemeris-series-transits/natal.json"
            )))
            .unwrap();
        natal.sun.as_mut().unwrap().abs_pos = 0.0;
        let factory = TransitsFactory::new(natal, vec![], Default::default()).unwrap();
        let curve = Curve(RefCell::new(vec![]), false);
        let result = refine(
            &factory,
            &curve,
            ["Sun", "Sun", "conjunction"],
            ["2000-01-01", "2000-01-03"],
            1,
        )
        .unwrap();
        assert_eq!(result, Some(("2000-01-01T16:00:00".into(), 3.333333)));
        let calls = curve.0.borrow();
        assert_eq!(calls.len(), 3);
        assert!(calls.iter().all(|v| v.body.0 == 0
            && v.perspective == crate::foundation::systems::Perspective::ApparentGeocentric));

        // Estimates choose the same probe and return its real orb.
        let physical = Curve(RefCell::new(vec![]), true);
        for (first, last) in [
            ("2000-01-01", "2000-01-03"),
            ("1999-12-30", "2000-01-02T07:11:13"),
        ] {
            for iterations in [0, 1, 7, 21, 40] {
                let mut complete = |jd: f64, _, _| Ok(Some(jd - 2451545.5));
                let expected = factory
                    .refine_with(
                        ["Sun", "Sun", "conjunction"],
                        [first, last],
                        iterations,
                        &Default::default(),
                        &|one, two| Ok(Some(crate::analysis::aspects::difdeg2n(one, two))),
                        &mut complete,
                    )
                    .unwrap();
                physical.0.borrow_mut().clear();
                let names = ["Sun", "Sun", "conjunction"];
                let actual = refine(&factory, &physical, names, [first, last], iterations).unwrap();
                assert_eq!(actual, expected);
                let reads = physical.0.borrow().len();
                assert!(reads <= (2 * iterations + 3).min(24), "{reads}");
            }
        }
    }
    /// A service whose complete position fails must not be asked for less.
    #[test]
    fn a_probe_without_a_proof_reads_the_complete_position() {
        #[derive(Default)]
        struct Service {
            proves: bool,
            complete: std::cell::Cell<usize>,
            narrow: std::cell::Cell<usize>,
        }
        impl PositionService for Service {
            fn engine(&self) -> crate::backend::EngineId {
                crate::backend::EngineId::Swiss
            }
            fn continuous_motion(
                &self,
                range: [f64; 2],
                _: usize,
            ) -> Option<crate::backend::ContinuousMotion> {
                self.proves
                    .then(|| crate::backend::ContinuousMotion::over(range))
            }
            fn position(&self, _: &PositionRequest) -> Result<crate::backend::EclipticPosition> {
                self.complete.set(self.complete.get() + 1);
                Err(KerykeionError::BackendFailure("no declination".into()))
            }
            fn ecliptic_longitude(&self, _: &PositionRequest) -> Result<f64> {
                self.narrow.set(self.narrow.get() + 1);
                Ok(100.0)
            }
        }
        let mut natal: crate::foundation::models::Subject =
            serde_json::from_str(include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/validation/references/reference-ephemeris-series-transits/natal.json"
            )))
            .unwrap();
        natal.perspective_type = crate::foundation::systems::Perspective::ApparentGeocentric;
        natal.sun.as_mut().unwrap().abs_pos = 100.0;
        let factory = TransitsFactory::new(natal, vec![], Default::default()).unwrap();
        for proves in [false, true] {
            let service = Service {
                proves,
                ..Default::default()
            };
            let names = ["Sun", "Sun", "conjunction"];
            let refined = refine(&factory, &service, names, ["2000-01-01", "2000-01-03"], 1);
            assert_eq!(refined.unwrap().is_some(), proves);
            assert_eq!(service.narrow.get() > 0, proves);
            assert_eq!(service.complete.get(), usize::from(!proves));
        }

        // The estimated work is only a hint, so it never overflows.
        let mut calls = 0;
        let refined = factory.refine_with(
            ["Sun", "Sun", "conjunction"],
            ["2000-01-01", "2000-01-03"],
            usize::MAX,
            &Default::default(),
            &|one, two| Ok(Some(crate::analysis::aspects::difdeg2n(one, two))),
            &mut |_, _, _| {
                calls += 1;
                Ok(None)
            },
        );
        assert_eq!((refined.unwrap(), calls), (None, 1));
    }
    /// A recorded refinement performs the operations of complete positions.
    #[cfg(feature = "libephemeris")]
    #[test]
    fn a_recorded_refinement_reads_complete_positions() {
        use libephemeris_core::trace::capture_events;
        let backend = crate::backend::libephemeris::LibEphemerisBackend::with_default_leb_file_in(
            None,
            Some("leb"),
            "/synthetic-only/bundled-data".into(),
        )
        .unwrap();
        let natal: crate::foundation::models::Subject =
            serde_json::from_str(include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/validation/references/reference-ephemeris-series-transits/natal.json"
            )))
            .unwrap();
        let factory = TransitsFactory::new(natal, vec![], Default::default()).unwrap();
        let (names, dates) = (["Mars", "Sun", "conjunction"], ["2020-01-01", "2020-01-06"]);
        let natal = factory.natal();
        // Both start from the same retained resources.
        refine(&factory, &backend, names, dates, 3).unwrap();
        let (refined, events) = capture_events(|| refine(&factory, &backend, names, dates, 3));
        let (expected, complete_events) = capture_events(|| {
            factory.refine_with(
                names,
                dates,
                3,
                &Default::default(),
                &|one, two| Ok(Some(crate::analysis::aspects::difdeg2n(one, two))),
                &mut |julian_day, point, body| {
                    let request = PositionRequest {
                        julian_day,
                        point,
                        body,
                        zodiac: natal.zodiac_type,
                        sidereal: natal.sidereal_mode,
                        custom_ayanamsa_t0: None,
                        custom_ayanamsa_ayan_t0: None,
                        perspective: natal.perspective_type,
                        observer: None,
                        planetocentric_center: None,
                    };
                    backend
                        .position(&request)
                        .map(|place| Some(place.longitude))
                },
            )
        });
        assert_eq!(refined.unwrap(), expected.unwrap());
        assert!(!events.is_empty());
        assert_eq!(events, complete_events);
    }
    /// Every planet over two years, so that Mercury and Venus also pass behind
    /// and in front of the Sun, where no estimate exists.
    #[cfg(feature = "libephemeris")]
    #[test]
    fn proved_refinement_of_the_native_sky_equals_the_complete_one() {
        let backend = crate::backend::libephemeris::LibEphemerisBackend::with_default_leb_file_in(
            None,
            Some("leb"),
            "/synthetic-only/bundled-data".into(),
        )
        .unwrap();
        let mut natal: crate::foundation::models::Subject =
            serde_json::from_str(include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/validation/references/reference-ephemeris-series-transits/natal.json"
            )))
            .unwrap();
        natal.zodiac_type = crate::foundation::enums::ZodiacType::Tropical;
        let first = chrono::NaiveDate::from_ymd_opt(2020, 1, 1).unwrap();
        let day = |offset| (first + Duration::days(offset)).to_string();
        let (mut complete_reads, mut proved_reads) = (0, 0);
        for (body, name) in [
            "Sun", "Moon", "Mercury", "Venus", "Mars", "Jupiter", "Saturn", "Uranus", "Neptune",
            "Pluto",
        ]
        .into_iter()
        .enumerate()
        {
            for start in (0..730).step_by(5) {
                let request = PositionRequest {
                    julian_day: 2_458_850.5 + start as f64,
                    point: crate::foundation::points::AstrologicalPoint::Sun,
                    body: crate::configuration::settings::BodyId(body as i32),
                    zodiac: natal.zodiac_type,
                    sidereal: None,
                    custom_ayanamsa_t0: None,
                    custom_ayanamsa_ayan_t0: None,
                    perspective: crate::foundation::systems::Perspective::ApparentGeocentric,
                    observer: None,
                    planetocentric_center: None,
                };
                // The exact moment falls inside the bracket.
                natal.sun.as_mut().unwrap().abs_pos = backend.ecliptic_longitude(&request).unwrap();
                let factory =
                    TransitsFactory::new(natal.clone(), vec![], Default::default()).unwrap();
                let dates = [day(start - 1), day(start + 1)];
                let search = |motion: &MotionProof<'_>, reads: &mut usize| {
                    refine_using(
                        &factory,
                        [name, "Sun", "conjunction"],
                        [&dates[0], &dates[1]],
                        21,
                        motion,
                        &Default::default(),
                        &|one, two| Ok(Some(crate::analysis::aspects::difdeg2n(one, two))),
                        &mut |julian_day, point, body, _| {
                            *reads += 1;
                            let request = PositionRequest {
                                julian_day,
                                point,
                                body,
                                ..request.clone()
                            };
                            backend.ecliptic_longitude(&request).map(Some)
                        },
                    )
                    .unwrap()
                };
                let complete = search(&|_, _| None, &mut complete_reads);
                let proved = search(
                    &|range, reads| backend.continuous_motion(range, reads),
                    &mut proved_reads,
                );
                assert!(complete.is_some());
                assert_eq!(proved, complete, "{name} {}", dates[0]);
            }
        }
        assert!(
            proved_reads * 3 < complete_reads,
            "{proved_reads} {complete_reads}"
        );
        // The proof is about apparent positions, so true ones never request it.
        natal.perspective_type = crate::foundation::systems::Perspective::TrueGeocentric;
        let factory = TransitsFactory::new(natal, vec![], Default::default()).unwrap();
        let refined = refine_using(
            &factory,
            ["Mars", "Sun", "conjunction"],
            ["2020-01-01", "2020-01-06"],
            21,
            &|_, _| panic!("a true position has no proof"),
            &Default::default(),
            &|one, two| Ok(Some(crate::analysis::aspects::difdeg2n(one, two))),
            &mut |_, _, _, _| Ok(Some(0.0)),
        );
        assert!(refined.unwrap().is_some());
    }
}
