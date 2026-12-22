//! Typed outside-bound probes and edge ingress deduplication.
use super::{
    EDGE_TOL_DAYS, Ingress, IngressBody, IngressEphemeris, Result, read_longitude, scan_planet,
};

pub(super) fn scan<E: IngressEphemeris + ?Sized>(
    ephemeris: &E,
    body: IngressBody,
    tropical: bool,
    start: f64,
    end: f64,
    known: &[Ingress],
) -> Result<Vec<Ingress>> {
    let mut output = Vec::new();
    let before = start - EDGE_TOL_DAYS;
    let after = end + EDGE_TOL_DAYS;
    for (left, right, probe) in [(before, start, before), (end, after, after)] {
        if let Err(error) = read_longitude(ephemeris, body, probe) {
            if ephemeris.edge_error_recoverable() {
                continue;
            }
            return Err(error);
        }
        for record in scan_planet(ephemeris, body, left, right, tropical)? {
            if known
                .iter()
                .all(|item| (record.julian_day - item.julian_day).abs() > EDGE_TOL_DAYS)
            {
                output.push(record);
            }
        }
    }
    Ok(output)
}
