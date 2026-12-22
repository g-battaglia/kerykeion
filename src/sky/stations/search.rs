//! Typed station bisection, zero-crossing scan and chronological period fold.
use super::{
    BISECTION_ITERS, EDGE_TOL_DAYS, KerykeionError, MAX_SAMPLES, Result, RetrogradePeriod,
    SAMPLE_STEP_DAYS, STATION_PLANETS, Station, StationBody, StationEphemeris, StationKind,
    station_body,
};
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
    while jd < end {
        let next = (jd + SAMPLE_STEP_DAYS).min(end);
        let current = speed(ephemeris, body, next)?;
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
