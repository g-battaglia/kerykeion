//! Direct ordered zodiacal-releasing periods and current-path selection.
use super::{
    KerykeionError, Lot, Result, Subject, ZodiacalPeriod, ZodiacalReleasing,
    ZodiacalReleasingSettings, ZodiacalReleasingTimeline,
};
use crate::foundation::models::SubjectRef;
use chrono::{Datelike, Duration, NaiveDateTime};

fn invalid(message: impl Into<String>) -> KerykeionError {
    KerykeionError::InvalidConfiguration(message.into())
}
fn value_error(message: &str) -> KerykeionError {
    invalid(message)
}
fn capacity() -> KerykeionError {
    invalid("zodiacal-releasing integer exceeds i64")
}
fn timedelta(days: f64) -> Result<Duration> {
    if days.is_nan() {
        return Err(value_error("cannot convert float NaN to integer"));
    }
    if !days.is_finite() {
        return Err(value_error("cannot convert float infinity to integer"));
    }
    if days.abs() > 999_999_999.0 {
        return Err(value_error("timedelta days out of range"));
    }
    let integral = days.trunc();
    let seconds = (days - integral) * 86400.0;
    let whole = seconds.trunc();
    let micros =
        crate::foundation::numbers::round_half_even((seconds - whole) * 1_000_000.0, 0) as i64;
    let base = integral as i64;
    let total = base
        .checked_mul(86_400_000_000)
        .and_then(|v| v.checked_add((whole as i64) * 1_000_000))
        .and_then(|v| v.checked_add(micros))
        .ok_or_else(capacity)?;
    Ok(Duration::microseconds(total))
}

pub(super) fn lot<M>(subject: &Subject<M>, lot: Lot) -> Option<f64> {
    if lot == Lot::Fortune {
        return crate::analysis::dominants::part_of_fortune_degree(subject);
    }
    let asc = subject.ascendant.as_ref()?;
    let sun = subject.sun.as_ref()?;
    let moon = subject.moon.as_ref()?;
    let (second, third) =
        if crate::foundation::utilities::resolve_sect_is_diurnal(subject.is_diurnal) {
            (sun, moon)
        } else {
            (moon, sun)
        };
    Some(crate::foundation::angles::normalize_degree(
        asc.abs_pos + second.abs_pos - third.abs_pos,
    ))
}
fn lot_ref(subject: SubjectRef<'_>, lot_name: Lot) -> Option<f64> {
    match subject {
        SubjectRef::Dated(value) => lot(value, lot_name),
        SubjectRef::Base(value) => lot(value, lot_name),
    }
}
fn sign_index(degree: f64) -> Result<usize> {
    let degree = crate::foundation::angles::normalize_degree(degree);
    if !degree.is_finite() {
        return Err(invalid("cannot convert float NaN to integer"));
    }
    Ok((degree / 30.0).floor() as usize % 12)
}
/// One sequence state is owned by one parent span; no generator objects exist.
struct Sequence {
    current: usize,
    revolution: usize,
    first: bool,
}
impl Sequence {
    fn new(start: usize) -> Self {
        Self {
            current: start,
            revolution: start,
            first: true,
        }
    }
    fn next(&mut self) -> (usize, bool) {
        if self.first {
            self.first = false;
            return (self.current, false);
        }
        let mut next = (self.current + 1) % 12;
        let bond = next == self.revolution;
        if bond {
            next = (self.revolution + 6) % 12;
            self.revolution = next;
        }
        self.current = next;
        (next, bond)
    }
}
struct Timeline<'a> {
    levels: i64,
    target: Option<NaiveDateTime>,
    fortune: usize,
    settings: &'a ZodiacalReleasingSettings,
}
impl Timeline<'_> {
    fn build(
        &self,
        start: usize,
        date: NaiveDateTime,
        span: f64,
        level: i64,
    ) -> Result<(Vec<ZodiacalPeriod>, Vec<usize>)> {
        let unit = self.settings.tropical_year_days / 12.0_f64.powi((level - 1) as i32);
        let mut cursor = date;
        let mut produced = 0.0;
        let mut sequence = Sequence::new(start);
        let mut periods = Vec::new();
        let mut path = Vec::new();
        loop {
            let (sign_num, bond) = sequence.next();
            let sign =
                *self.settings.signs.get(sign_num).ok_or_else(|| {
                    invalid("zodiacal-releasing sign table requires twelve entries")
                })?;
            let years = *self
                .settings
                .general_years
                .get(&sign)
                .ok_or_else(|| invalid(format!("missing general years for {}", sign.code())))?;
            let duration = (years * unit).min(span - produced);
            if duration <= 1e-9 {
                break;
            }
            let end = cursor
                .checked_add_signed(timedelta(duration)?)
                .filter(|moment| (1..=9999).contains(&moment.year()))
                .ok_or_else(|| {
                    KerykeionError::NumericalOverflow("date value out of range".into())
                })?;
            let contains = self
                .target
                .is_some_and(|target| cursor <= target && target < end);
            let (children, child_path) = if level < self.levels && (level < 2 || contains) {
                self.build(sign_num, cursor, duration, level + 1)?
            } else {
                (Vec::new(), Vec::new())
            };
            let ruler = self
                .settings
                .rulers
                .get(&sign)
                .ok_or_else(|| invalid(format!("missing traditional ruler for {}", sign.code())))?
                .clone();
            let period = ZodiacalPeriod {
                sign,
                ruler,
                level,
                start: cursor.date().to_string(),
                end: end.date().to_string(),
                years: years / 12.0_f64.powi((level - 1) as i32),
                is_angular: matches!((sign_num + 12 - self.fortune) % 12, 0 | 3 | 6 | 9),
                is_loosing_the_bond: bond,
                subperiods: children,
            };
            if contains {
                path = vec![periods.len()];
                path.extend(child_path);
            }
            periods.push(period);
            cursor = end;
            produced += duration;
            if produced >= span - 1e-6 {
                break;
            }
        }
        Ok((periods, path))
    }
}
fn model_path(periods: &[ZodiacalPeriod], indices: &[usize]) -> Result<Vec<ZodiacalPeriod>> {
    let mut rows = periods;
    let mut path = Vec::with_capacity(indices.len());
    for index in indices {
        let period = rows
            .get(*index)
            .ok_or_else(|| invalid("selected zodiacal-releasing period is absent"))?;
        path.push(period.clone());
        rows = &period.subperiods;
    }
    Ok(path)
}
pub(super) fn compute_with_input(
    subject: SubjectRef<'_>,
    birth: &crate::foundation::time::CivilBirthMoment,
    lot_name: &str,
    levels: i64,
    target: Option<&str>,
    cap: i64,
    settings: &ZodiacalReleasingSettings,
) -> Result<ZodiacalReleasingTimeline> {
    let lot = Lot::parse(lot_name)?;
    let levels = levels.clamp(1, 4);
    let degree=lot_ref(subject,lot).ok_or_else(|| invalid("Cannot compute the lot: the Ascendant, Sun or Moon is unavailable (zodiacal releasing requires a known birth time)."))?;
    let lot_sign = sign_index(degree)?;
    let fortune = if lot == Lot::Fortune {
        degree
    } else {
        lot_ref(subject,Lot::Fortune).ok_or_else(|| invalid("Cannot compute the Lot of Fortune (the angularity reference for peak periods): the Ascendant, Sun or Moon is unavailable."))?
    };
    let fortune = sign_index(fortune)?;
    let birth = crate::foundation::calendar_utilities::subject_birth_datetime(birth)?;
    let target=target.map(|value| {
        let parsed=crate::foundation::time::parse_iso_display_fields(value,crate::foundation::time::IsoDisplayProfile::Python314).map_err(|cause| KerykeionError::ApplicationWithCause { message:format!("Invalid target_date {} (expected ISO YYYY-MM-DD).",crate::foundation::utilities::python_repr_str(value)),cause:Box::new(cause) })?;
        if parsed.offset_microseconds.is_some() { return Err(invalid(format!("target_date {} must be timezone-naive (pass a bare ISO date, e.g. '2026-06-04').",crate::foundation::utilities::python_repr_str(value)))); }
        Ok(parsed.civil)
    }).transpose()?;
    if !settings.tropical_year_days.is_finite()
        || settings
            .general_years
            .values()
            .any(|value| !value.is_finite())
    {
        return Err(invalid("zodiacal-releasing durations must be finite"));
    }
    let mut span = cap as f64 * settings.tropical_year_days;
    if let Some(target) = target {
        let days = (target - birth)
            .num_microseconds()
            .ok_or_else(capacity)?
            .div_euclid(86_400_000_000);
        span = span.max(days as f64 + 10.0 * settings.tropical_year_days);
    }
    let (periods, indices) = Timeline {
        levels,
        target,
        fortune,
        settings,
    }
    .build(lot_sign, birth, span, 1)?;
    let current_path = model_path(&periods, &indices)?;
    let lot_degree = degree.rem_euclid(360.0) + 0.0;
    let lot_sign = *settings
        .signs
        .get(lot_sign)
        .ok_or_else(|| invalid("zodiacal-releasing sign table requires twelve entries"))?;
    Ok(ZodiacalReleasingTimeline {
        model: ZodiacalReleasing {
            lot: lot_name.into(),
            lot_sign,
            lot_degree,
            periods,
            current_path,
        },
        current_indices: indices,
    })
}
pub(super) fn compute(
    subject: &Subject,
    lot: &str,
    levels: i64,
    target: Option<&str>,
    cap: i64,
) -> Result<ZodiacalReleasing> {
    compute_with_input(
        subject.into(),
        &crate::foundation::time::CivilBirthMoment::from(subject),
        lot,
        levels,
        target,
        cap,
        &ZodiacalReleasingSettings::default(),
    )
    .map(|value| value.model)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn duration_microsecond_ties_reuse_checked_even_rounding() {
        for (days, expected) in [
            (1.0011574074074074e-9, 86),
            (1.1631944444444445e-9, 100),
            (1.1857638888888888e-8, 1024),
        ] {
            assert_eq!(timedelta(days).unwrap().num_microseconds(), Some(expected));
            assert_ne!((days * 86_400_000_000.0).round() as i64, expected);
        }
        assert_eq!(
            timedelta(1.5).unwrap().num_microseconds(),
            Some(129_600_000_000)
        );
        assert_eq!(
            timedelta(-1.5).unwrap().num_microseconds(),
            Some(-129_600_000_000)
        );
        assert!(timedelta(f64::NAN).is_err());
        assert!(timedelta(f64::INFINITY).is_err());
    }
    #[test]
    fn shared_lot_normalizes_tiny_negative_and_nonfinite_sign_fails() {
        let mut subject: Subject = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/validation/references/reference-subject-backend-comparison/natal-rome.json"
        )))
        .unwrap();
        subject.ascendant.as_mut().unwrap().abs_pos = 0.0;
        subject.sun.as_mut().unwrap().abs_pos = 0.0;
        subject.moon.as_mut().unwrap().abs_pos = 1e-14;
        subject.is_diurnal = Some(true);
        assert_eq!(lot(&subject, super::super::Lot::Spirit), Some(0.0));
        subject.moon.as_mut().unwrap().abs_pos = f64::NAN;
        assert!(
            compute(&subject, "spirit", 1, None, 1)
                .unwrap_err()
                .to_string()
                .contains("NaN")
        );
    }
    #[test]
    fn shared_birth_and_existing_iso_grammar_retain_actual_native_domains() {
        let mut subject: Subject = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/validation/references/reference-subject-backend-comparison/natal-rome.json"
        )))
        .unwrap();
        for target in ["20260101", "2026W011", "2026-01-01T12:00:00.1234567"] {
            assert!(compute(&subject, "fortune", 1, Some(target), 1).is_ok());
        }
        assert!(
            compute(&subject, "fortune", 1, Some("2026-01-01T12:00+01:00"), 1)
                .unwrap_err()
                .to_string()
                .contains("timezone-naive")
        );
        subject.year = 0;
        assert_eq!(
            compute(&subject, "fortune", 1, None, 1)
                .unwrap_err()
                .to_string(),
            "Invalid birth date on subject: year must be in 1..9999, not 0"
        );
    }
}
