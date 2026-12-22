//! Signed metadata labels and positive sampling gaps over typed subjects.
use crate::{KerykeionError, Result};

fn capacity() -> KerykeionError {
    KerykeionError::UnrepresentableInstant("transit label exceeds native integer capacity".into())
}
fn malformed() -> KerykeionError {
    KerykeionError::InvalidDateTime("invalid transit ISO label".into())
}
fn integer(value: &str) -> Result<i64> {
    value
        .trim()
        .parse()
        .map_err(|error: std::num::ParseIntError| match error.kind() {
            std::num::IntErrorKind::PosOverflow | std::num::IntErrorKind::NegOverflow => capacity(),
            _ => malformed(),
        })
}
fn real(value: &str) -> Result<f64> {
    value.trim().parse().map_err(|_| malformed())
}
fn integral(value: &str) -> Result<i64> {
    let value = real(value)?;
    if value.is_nan() {
        return Err(malformed());
    }
    if !value.is_finite() || value < i64::MIN as f64 || value >= -(i64::MIN as f64) {
        return Err(capacity());
    }
    Ok(value as i64)
}
/// Decompose the source metadata grammar, without imposing civil-date validity.
fn signed_fields(iso: &str) -> Result<([i64; 5], f64)> {
    let negative = iso.starts_with('-');
    let body = iso.strip_prefix('-').unwrap_or(iso);
    let (date, time) = body.split_once('T').unwrap_or((body, ""));
    let mut date = date.split('-');
    let year = integer(date.next().unwrap_or(""))?;
    let year = if negative {
        year.checked_neg().ok_or_else(capacity)?
    } else {
        year
    };
    let month = integer(date.next().unwrap_or("1"))?;
    let day = integer(date.next().unwrap_or("1"))?;
    let time = time
        .split('+')
        .next()
        .unwrap_or("")
        .split('Z')
        .next()
        .unwrap_or("");
    let mut time = time.split(':');
    let hour = integral(time.next().unwrap_or("0"))?;
    let minute = integral(time.next().unwrap_or("0"))?;
    let second = real(time.next().unwrap_or("0"))?;
    Ok(([year, month, day, hour, minute], second))
}
pub(super) fn chronological_key(iso: &str) -> Result<[i64; 6]> {
    let ([year, month, day, hour, minute], second) = signed_fields(iso)?;
    if !second.is_finite() || second < i64::MIN as f64 || second >= -(i64::MIN as f64) {
        return Err(capacity());
    }
    Ok([year, month, day, hour, minute, second as i64])
}
/// Signed proleptic-Gregorian metadata day algebra, preserving operation order.
pub(super) fn day_number(iso: &str) -> Result<f64> {
    let ([year, month, day, hour, minute], second) = signed_fields(iso)?;
    let y = year
        .checked_sub(i64::from(month <= 2))
        .ok_or_else(capacity)?;
    let era = y.div_euclid(400);
    let yoe = i128::from(y) - i128::from(era) * 400;
    let month = i128::from(month) + if month <= 2 { 9 } else { -3 };
    let doy = (153 * month + 2).div_euclid(5) + i128::from(day) - 1;
    let doe = yoe * 365 + yoe.div_euclid(4) - yoe.div_euclid(100) + doy;
    let days = i128::from(era) * 146097 + doe - 719468;
    let days = i64::try_from(days).map_err(|_| capacity())?;
    Ok(days as f64 + (hour as f64 * 3600.0 + minute as f64 * 60.0 + second) / 86400.0)
}
/// Positive gaps in days from the actual subject labels. Malformed labels
/// disable cadence estimates, while numeric capacity errors propagate.
pub(super) fn sampling_gaps<'a>(
    labels: impl ExactSizeIterator<Item = &'a str>,
) -> Result<Vec<f64>> {
    if labels.len() < 2 {
        return Ok(vec![]);
    }
    let days = labels.map(day_number).collect::<Result<Vec<_>>>();
    let days = match days {
        Ok(days) => days,
        Err(KerykeionError::InvalidDateTime(_)) => return Ok(vec![]),
        Err(error) => return Err(error),
    };
    Ok(days
        .windows(2)
        .filter_map(|pair| (pair[1] > pair[0]).then_some(pair[1] - pair[0]))
        .collect())
}
/// Median positive gap in days for splitting event runs and refining their edges.
pub(super) fn representative_step<'a>(
    labels: impl ExactSizeIterator<Item = &'a str>,
) -> Result<Option<f64>> {
    let mut gaps = sampling_gaps(labels)?;
    if gaps.is_empty() {
        return Ok(None);
    }
    gaps.sort_by(f64::total_cmp);
    let middle = gaps.len() / 2;
    Ok(Some(if gaps.len() % 2 == 1 {
        gaps[middle]
    } else {
        (gaps[middle - 1] + gaps[middle]) / 2.0
    }))
}

#[cfg(test)]
mod tests {
    use super::super::TransitsFactory;
    use super::*;
    /// Existing Source subject fixture supplies only already-computed model fields.
    fn sample(label: &str) -> crate::foundation::models::Subject {
        let mut subject: crate::foundation::models::Subject =
            serde_json::from_str(include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/validation/references/reference-ephemeris-series-transits/natal.json"
            )))
            .unwrap();
        subject.iso_formatted_utc_datetime = label.into();
        // Deliberately unrelated JD proves cadence reads actual ISO metadata.
        subject.julian_day = 2451545.0;
        subject
    }
    #[test]
    fn typed_sampling_and_median_read_iso_labels_not_julian_days() {
        let factory = TransitsFactory::new(
            sample("2000-01-01"),
            vec![
                sample("2000-01-01T00:00:00"),
                sample("2000-01-02T00:00:00"),
                sample("2000-01-04T00:00:00"),
            ],
            super::super::TransitsRequest::default(),
        )
        .unwrap();
        assert_eq!(factory.sampling_gaps_days().unwrap(), vec![1.0, 2.0]);
        assert_eq!(factory.representative_step_days().unwrap(), Some(1.5));
        // Actual moment orchestration propagates the shared cadence result.
        assert_eq!(factory.transit_moments(false).unwrap().transits.len(), 3);
    }
    #[test]
    fn typed_sampling_parse_handler_keeps_capacity_failure_visible() {
        let factory = |label| {
            TransitsFactory::new(
                sample("2000-01-01"),
                vec![sample("2000-01-01T00:00:00"), sample(label)],
                super::super::TransitsRequest::default(),
            )
            .unwrap()
        };
        assert_eq!(
            factory("not-a-date").sampling_gaps_days().unwrap(),
            Vec::<f64>::new()
        );
        assert!(matches!(
            factory("9223372036854775808-01-01T00:00:00").transit_moments(false),
            Err(KerykeionError::UnrepresentableInstant(_))
        ));
        assert!(matches!(
            factory("9223372036854775808-01-01T00:00:00").transit_events(),
            Err(KerykeionError::UnrepresentableInstant(_))
        ));
        assert!(matches!(
            factory("2000-01-01Tinf:00:00").transit_moments(false),
            Err(KerykeionError::UnrepresentableInstant(_))
        ));
        assert_eq!(
            factory("2000-01-01Tnan:00:00")
                .sampling_gaps_days()
                .unwrap(),
            Vec::<f64>::new()
        );
        assert_eq!(
            factory("-0400-01-01T00:00:00")
                .sampling_gaps_days()
                .unwrap(),
            Vec::<f64>::new()
        );
    }
    #[test]
    fn typed_event_order_uses_source_signed_label_key() {
        let natal = sample("2000-01-01");
        let first = sample("-0400-01-01T00:00:00");
        let mut second = sample("-0500-01-01T00:00:00");
        second.sun.as_mut().unwrap().abs_pos =
            (natal.sun.as_ref().unwrap().abs_pos + 180.0) % 360.0;
        let factory = TransitsFactory::new(
            natal,
            vec![first, second],
            super::super::TransitsRequest {
                active_points: Some(vec![crate::foundation::points::AstrologicalPoint::Sun]),
                active_aspects: Some(vec![
                    crate::analysis::aspects::ActiveAspectConfig {
                        name: "conjunction".into(),
                        orb: 3.0,
                    },
                    crate::analysis::aspects::ActiveAspectConfig {
                        name: "opposition".into(),
                        orb: 3.0,
                    },
                ]),
                axis_orb_limit: None,
            },
        )
        .unwrap();
        let events = factory.transit_events().unwrap().events;
        assert_eq!(
            events
                .iter()
                .map(|v| v.exact_moment.as_str())
                .collect::<Vec<_>>(),
            vec!["-0500-01-01T00:00:00", "-0400-01-01T00:00:00"]
        );
    }
    #[test]
    fn signed_metadata_keeps_bce_centuries_fraction_and_raw_month() {
        assert_eq!(
            chronological_key("-0400-02-29T23:59:12.75").unwrap(),
            [-400, 2, 29, 23, 59, 12]
        );
        assert_eq!(day_number("1970-01-01T00:00:00").unwrap(), 0.0);
        assert_eq!(
            day_number("2000-01-01T12:00:00.5").unwrap(),
            10957.0 + 43200.5 / 86400.0
        );
        assert_eq!(day_number("2000-99-01T00:00:00").unwrap(), 13955.0);
        assert_eq!(day_number("-0001-01-01T00:00:00").unwrap(), -719893.0);
        assert!(matches!(
            day_number("9223372036854775808-01-01"),
            Err(KerykeionError::UnrepresentableInstant(_))
        ));
        assert!(matches!(
            day_number("bad"),
            Err(KerykeionError::InvalidDateTime(_))
        ));
    }
}
