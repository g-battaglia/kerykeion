//! Typed station bisection, zero-crossing scan and chronological period fold.
use super::{
    BISECTION_ITERS, EDGE_TOL_DAYS, KerykeionError, MAX_SAMPLES, Result, RetrogradePeriod,
    SAMPLE_STEP_DAYS, STATION_PLANETS, Station, StationBody, StationEphemeris, StationKind,
    station_body,
};
use crate::sky::smooth_motion::{SmoothReads, motion_bounds};
use std::cmp::Ordering;

pub(super) fn resolve(planets: Option<&[&str]>) -> Result<Vec<StationBody>> {
    let Some(planets) = planets else {
        return Ok(STATION_PLANETS.to_vec());
    };
    let mut names = Vec::new();
    for name in planets {
        if !names.contains(name) {
            names.push(*name);
        }
    }
    let mut invalid = names
        .iter()
        .copied()
        .filter(|name| station_body(name).is_none())
        .collect::<Vec<_>>();
    invalid.sort_unstable();
    if !invalid.is_empty() {
        return Err(KerykeionError::InvalidConfiguration(format!(
            "Unknown or non-stationing planets: {}. Valid: Mercury, Venus, Mars, Jupiter, Saturn, Uranus, Neptune, Pluto, Chiron",
            invalid.join(", ")
        )));
    }
    Ok(names
        .into_iter()
        .map(|name| station_body(name).expect("admitted station name"))
        .collect())
}
pub(super) fn ensure(start: f64, end: f64) -> Result<()> {
    if (end - start) / SAMPLE_STEP_DAYS > MAX_SAMPLES as f64 {
        return Err(KerykeionError::InvalidConfiguration(format!(
            "Date range too large to scan at the current resolution (> {MAX_SAMPLES} samples). Narrow the date range."
        )));
    }
    Ok(())
}
pub(super) fn speed<E: StationEphemeris + ?Sized>(
    ephemeris: &E,
    body: StationBody,
    jd: f64,
) -> Result<f64> {
    ephemeris
        .speed_tropical(jd, body)
        .map_err(|error| ephemeris.calculation_failure(jd, error))
}
pub(super) fn bisect<E: StationEphemeris + ?Sized>(
    ephemeris: &E,
    body: StationBody,
    mut a: f64,
    mut b: f64,
) -> Result<f64> {
    if let Some(day) = bisect_estimated(ephemeris, body, a, b)? {
        return Ok(day);
    }
    let mut sa = speed(ephemeris, body, a)?;
    for _ in 0..BISECTION_ITERS {
        let mid = (a + b) / 2.0;
        let sm = speed(ephemeris, body, mid)?;
        if sm == 0.0 {
            return Ok(mid);
        }
        if (sa < 0.0) != (sm < 0.0) {
            b = mid;
        } else {
            a = mid;
            sa = sm;
        }
    }
    Ok((a + b) / 2.0)
}
/// The same bisection, reading only the speeds whose sign is in doubt.
///
/// `None` asks for the complete one: the provider, body or epoch has no motion
/// bounds, the bracket is not a station, or a read failed and must be reported.
fn bisect_estimated<E: StationEphemeris + ?Sized>(
    ephemeris: &E,
    body: StationBody,
    mut a: f64,
    mut b: f64,
) -> Result<Option<f64>> {
    if !ephemeris.follows_physical_motion() {
        return Ok(None);
    }
    let Some(bounds) = motion_bounds(body.id, [a, b]) else {
        return Ok(None);
    };
    let mut search = || -> Result<Option<f64>> {
        let ends = [
            (a, ephemeris.speed_tropical(a, body)?),
            (b, ephemeris.speed_tropical(b, body)?),
        ];
        let Some(mut reads) = SmoothReads::around_station(bounds, ends) else {
            return Ok(None);
        };
        let starts_retrograde = ends[0].1 < 0.0;
        for _ in 0..BISECTION_ITERS {
            let middle = (a + b) / 2.0;
            let speed = match reads.estimate(middle) {
                Some(estimate) if estimate.value.abs() > estimate.error => estimate.value,
                _ => {
                    let speed = ephemeris.speed_tropical(middle, body)?;
                    reads.record(middle, speed);
                    speed
                }
            };
            if speed == 0.0 {
                return Ok(Some(middle));
            }
            if starts_retrograde != (speed < 0.0) {
                b = middle;
            } else {
                a = middle;
            }
        }
        Ok(Some((a + b) / 2.0))
    };
    match search() {
        Err(error) if !error.is_interruption() => Ok(None),
        outcome => outcome,
    }
}
/// Speeds on the weekly grid, read only where their sign is in doubt.
///
/// The scan uses the sign of each sample and nothing else of its value. Samples
/// between two served reads are interpolated; the largest error over such a gap
/// decides whether the sign is proved.
struct GridSpeeds<'a, E: ?Sized> {
    ephemeris: &'a E,
    body: StationBody,
    end: f64,
    /// Weekly steps between two reads ahead; absent when every sample is read.
    steps: Option<usize>,
    /// Two served reads around the next samples.
    window: Option<[(f64, f64); 2]>,
}

impl<'a, E: StationEphemeris + ?Sized> GridSpeeds<'a, E> {
    fn new(ephemeris: &'a E, body: StationBody, [start, end]: [f64; 2]) -> Self {
        let steps = ephemeris
            .follows_physical_motion()
            .then(|| motion_bounds(body.id, [start, end]))
            .flatten()
            .map(|bounds| (bounds.days_between_speeds() / SAMPLE_STEP_DAYS) as usize)
            .filter(|steps| *steps > 1);
        Self {
            ephemeris,
            body,
            end,
            steps,
            window: None,
        }
    }

    /// Speed at `next`, or a value certain to have its sign. `previous` is the
    /// sample before it.
    fn sample(&mut self, previous: f64, next: f64) -> Result<f64> {
        if let Some(steps) = self.steps {
            if self.window.is_none_or(|[_, (last, _)]| next > last) {
                self.window = self.read_ahead(previous, steps)?;
            }
            if let Some(ends) = self.window {
                if ends[1].0 == next {
                    return Ok(ends[1].1);
                }
                if let Some(speed) = motion_bounds(self.body.id, [ends[0].0, ends[1].0])
                    .and_then(|bounds| bounds.certain_direction(ends, next))
                {
                    return Ok(speed);
                }
            }
        }
        speed(self.ephemeris, self.body, next)
    }

    /// Read the grid instant some steps after `from`. Nothing is read ahead any
    /// more once that fails, so the scan reports the first sample not served.
    fn read_ahead(&mut self, from: f64, steps: usize) -> Result<Option<[(f64, f64); 2]>> {
        let last = (0..steps).fold(from, |day, _| (day + SAMPLE_STEP_DAYS).min(self.end));
        let first = match self.window {
            Some([_, read]) if read.0 == from => Ok(read.1),
            _ => self.ephemeris.speed_tropical(from, self.body),
        };
        let read = first.and_then(|first| {
            let second = self.ephemeris.speed_tropical(last, self.body)?;
            Ok([(from, first), (last, second)])
        });
        match read {
            Ok(window) => Ok(Some(window)),
            Err(error) if error.is_interruption() => Err(error),
            Err(_) => {
                self.steps = None;
                Ok(None)
            }
        }
    }
}

fn build<E: StationEphemeris + ?Sized>(
    ephemeris: &E,
    body: StationBody,
    kind: StationKind,
    jd: f64,
) -> Result<Station> {
    let lon = ephemeris
        .longitude_chart(jd, body)
        .map_err(|error| ephemeris.calculation_failure(jd, error))?
        .rem_euclid(360.0);
    let point = crate::foundation::angles::point_from_degree(
        lon,
        body.name,
        crate::foundation::points::PointType::AstrologicalPoint,
    )?;
    Ok(Station {
        planet: body.name.to_owned(),
        station_type: kind.name().into(),
        julian_day: jd,
        iso_utc: ephemeris.iso_utc(jd)?,
        sign: point.sign.code().into(),
        sign_num: i64::from(point.sign_num),
        degree: crate::foundation::numbers::round_half_even(point.position, 6),
        ecliptic_longitude: crate::foundation::numbers::round_half_even(lon, 6),
    })
}
pub(super) fn scan<E: StationEphemeris + ?Sized>(
    ephemeris: &E,
    body: StationBody,
    start: f64,
    end: f64,
) -> Result<Vec<Station>> {
    let mut found = Vec::new();
    let mut jd = start;
    let mut previous = speed(ephemeris, body, jd)?;
    if previous == 0.0 && start < end {
        let first = speed(ephemeris, body, (start + SAMPLE_STEP_DAYS).min(end))?;
        if first != 0.0 {
            found.push(build(
                ephemeris,
                body,
                if first < 0.0 {
                    StationKind::Sr
                } else {
                    StationKind::Sd
                },
                start,
            )?);
        }
    }
    let mut grid = GridSpeeds::new(ephemeris, body, [start, end]);
    while jd < end {
        let next = (jd + SAMPLE_STEP_DAYS).min(end);
        let current = grid.sample(jd, next)?;
        let crossed = previous * current < 0.0;
        let endpoint = current == 0.0 && previous != 0.0;
        if crossed || endpoint {
            let day = if endpoint {
                next
            } else {
                bisect(ephemeris, body, jd, next)?
            };
            let kind = if previous > 0.0 {
                StationKind::Sr
            } else {
                StationKind::Sd
            };
            found.push(build(ephemeris, body, kind, day)?);
        }
        previous = current;
        jd = next;
    }
    Ok(found)
}
pub(super) fn edges<E: StationEphemeris + ?Sized>(
    ephemeris: &E,
    body: StationBody,
    start: f64,
    end: f64,
    known: &[Station],
) -> Result<Vec<Station>> {
    let mut out = Vec::new();
    let before = start - EDGE_TOL_DAYS;
    let after = end + EDGE_TOL_DAYS;
    for (a, b, probe) in [(before, start, before), (end, after, after)] {
        if let Err(error) = speed(ephemeris, body, probe) {
            if ephemeris.edge_error_recoverable() {
                continue;
            }
            return Err(error);
        }
        for station in scan(ephemeris, body, a, b)? {
            if known
                .iter()
                .all(|item| (station.julian_day - item.julian_day).abs() > EDGE_TOL_DAYS)
            {
                out.push(station);
            }
        }
    }
    Ok(out)
}
fn period<E: StationEphemeris + ?Sized>(
    ephemeris: &E,
    name: &str,
    a: f64,
    b: f64,
    clipped: (bool, bool),
) -> Result<RetrogradePeriod> {
    Ok(RetrogradePeriod {
        planet: name.to_owned(),
        start_jd: a,
        end_jd: b,
        start: ephemeris.iso_utc(a)?,
        end: ephemeris.iso_utc(b)?,
        start_clipped: clipped.0,
        end_clipped: clipped.1,
    })
}
pub(super) fn fold<E: StationEphemeris + ?Sized>(
    ephemeris: &E,
    name: &str,
    mut retro: bool,
    stations: &[Station],
    start: f64,
    end: f64,
) -> Result<Vec<RetrogradePeriod>> {
    let mut ordered = stations
        .iter()
        .map(|station| (station, station.julian_day))
        .collect::<Vec<_>>();
    ordered.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(Ordering::Equal));
    let mut on_start = 0;
    if !ordered.is_empty() && (ordered[0].1 - start).abs() <= EDGE_TOL_DAYS {
        let near_end = ordered.len() == 1 && (ordered[0].1 - end).abs() <= EDGE_TOL_DAYS;
        if !(near_end && ordered[0].0.station_type == "SD") {
            retro = ordered[0].0.station_type == "SD";
            ordered[0].1 = start;
            on_start = 1;
        }
    }
    if ordered.len() > on_start
        && (ordered.last().expect("nonempty ordered stations").1 - end).abs() <= EDGE_TOL_DAYS
    {
        ordered.last_mut().expect("nonempty ordered stations").1 = end;
    }
    let mut out = Vec::new();
    let mut open = retro.then_some(start);
    let mut clipped = retro;
    for (station, jd) in ordered {
        if station.station_type == "SR" {
            if open.is_some() {
                return Err(KerykeionError::InvalidConfiguration(format!(
                    "{name}: retrograde station at JD {jd:.5} while already retrograde."
                )));
            }
            open = Some(jd);
            clipped = false;
        } else {
            let Some(first) = open else {
                return Err(KerykeionError::InvalidConfiguration(format!(
                    "{name}: direct station at JD {jd:.5} while not retrograde."
                )));
            };
            if jd > first {
                out.push(period(ephemeris, name, first, jd, (clipped, false))?);
            }
            open = None;
        }
    }
    if let Some(first) = open
        && end > first
    {
        out.push(period(ephemeris, name, first, end, (clipped, true))?);
    }
    Ok(out)
}

pub(super) fn moment_jd(
    moment: crate::foundation::time::IsoDisplayMoment,
    end_of_day: bool,
) -> Result<f64> {
    use chrono::{Datelike, Timelike};
    let mut civil = moment.naive_utc()?;
    if end_of_day {
        civil = civil
            .date()
            .and_hms_micro_opt(23, 59, 59, 999999)
            .expect("valid end of day");
    }
    Ok(crate::foundation::angles::julian_day_from_utc(
        civil.year(),
        civil.month() as u8,
        civil.day() as u8,
        civil.hour() as u8,
        civil.minute() as u8,
        civil.second() as u8,
        civil.nanosecond(),
    ))
}
