//! Typed stable chronological sign-period fold with the captured calendar.
use super::{EDGE_TOL_DAYS, Ingress, IngressEphemeris, Result, SIGN_COUNT, SignPeriod, sign_for};
use std::cmp::Ordering;

fn period<E: IngressEphemeris + ?Sized>(
    ephemeris: &E,
    name: &str,
    ordinal: i64,
    start: f64,
    end: f64,
    clipped: (bool, bool),
) -> Result<SignPeriod> {
    let sign = sign_for(ordinal.rem_euclid(i64::from(SIGN_COUNT)) as i32)
        .code()
        .to_owned();
    let sign_num = ordinal.rem_euclid(i64::from(SIGN_COUNT));
    let first = ephemeris.iso_utc(start)?;
    let last = ephemeris.iso_utc(end)?;
    Ok(SignPeriod {
        planet: name.to_owned(),
        sign,
        sign_num,
        start_jd: start,
        end_jd: end,
        start: first,
        end: last,
        start_clipped: clipped.0,
        end_clipped: clipped.1,
    })
}

pub(super) fn fold<E: IngressEphemeris + ?Sized>(
    ephemeris: &E,
    name: &str,
    sign0: i64,
    input: &[Ingress],
    start: f64,
    end: f64,
) -> Result<Vec<SignPeriod>> {
    let mut output = Vec::new();
    let (mut sign, mut current_start, mut clipped) = (sign0, start, true);
    let mut ordered = input.iter().collect::<Vec<_>>();
    ordered.sort_by(|left, right| {
        left.julian_day
            .partial_cmp(&right.julian_day)
            .unwrap_or(Ordering::Equal)
    });
    for record in ordered {
        if output.is_empty() && current_start == start && record.julian_day <= start + EDGE_TOL_DAYS
        {
            sign = record.sign_num;
            clipped = false;
            continue;
        }
        if record.julian_day >= end - EDGE_TOL_DAYS {
            output.push(period(
                ephemeris,
                name,
                sign,
                current_start,
                end,
                (clipped, false),
            )?);
            return Ok(output);
        }
        output.push(period(
            ephemeris,
            name,
            sign,
            current_start,
            record.julian_day,
            (clipped, false),
        )?);
        sign = record.sign_num;
        current_start = record.julian_day;
        clipped = false;
    }
    output.push(period(
        ephemeris,
        name,
        sign,
        current_start,
        end,
        (clipped, true),
    )?);
    Ok(output)
}
