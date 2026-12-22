//! Calendar transport admission and selected source binding policy.
//!
//! Calendar arithmetic remains in the existing neutral time/angle services.
//! Typed and live transports share admission; the live host supplies only
//! current scalar, mapping, callable, exception and context-manager primitives.

use crate::foundation::error::{KerykeionError, Result};

/// Select the existing neutral calendar branch from its transport declaration.
///
/// No date or source/backend selection is performed. Unknown names retain the
/// current transport diagnostic and error category; names are case-sensitive.
fn calendar(name: &str, operation: &str) -> Result<bool> {
    match name {
        "gregorian" => Ok(true),
        "julian" => Ok(false),
        other => Err(KerykeionError::InvalidConfiguration(format!(
            "unknown {operation} calendar {other:?}; expected 'gregorian' or 'julian'"
        ))),
    }
}

/// Admit integer civil fields and reuse their existing Julian-day owner.
///
/// Years are astronomical; months1–12, integer days and decimal hours produce
/// UT days. Check finite hours, month, then calendar name in existing transport
/// order. Days may normalize arithmetically. Existing errors propagate without
/// owner/session/timezone reads; wider calendar arithmetic is not certified.
pub fn julday(year: i32, month: u8, day: u8, hour: f64, name: &str) -> Result<f64> {
    if !hour.is_finite() {
        return Err(KerykeionError::InvalidConfiguration(
            "julday hour must be a finite number".into(),
        ));
    }
    if !(1..=12).contains(&month) {
        return Err(KerykeionError::InvalidConfiguration(format!(
            "julday month must be 1-12, got {month}"
        )));
    }
    Ok(if calendar(name, "julday")? {
        crate::foundation::time::julian_day_gregorian_calendar(year, month, day, hour)
    } else {
        crate::foundation::angles::julian_day_julian_calendar(year, month, day, hour)
    })
}

/// Reuse finite real-component calendar arithmetic after name admission.
///
/// Original fractional year/month/day/hour fields reach the existing floor
/// kernel without integer truncation. Return UT days; nonfinite/overflow and
/// unknown-name errors retain current order/text. No data, clock or owner runs.
pub fn julday_real(year: f64, month: f64, day: f64, hour: f64, name: &str) -> Result<f64> {
    crate::foundation::time::julian_day_calendar_real(
        year,
        month,
        day,
        hour,
        calendar(name, "julday")?,
    )
}

/// Admit finite UT days and reuse the existing calendar inverse.
///
/// Finite-day checks precede name admission. Return astronomical year/month/day
/// and decimal hours without second rounding. Existing errors remain explicit;
/// this performs no owner/clock lookup, fallback or scientific certification.
pub fn revjul(jd: f64, name: &str) -> Result<(i32, u8, u8, f64)> {
    if !jd.is_finite() {
        return Err(KerykeionError::InvalidConfiguration(
            "revjul julian day must be a finite number".into(),
        ));
    }
    Ok(if calendar(name, "revjul")? {
        crate::foundation::time::julian_to_civil_gregorian(jd)
    } else {
        crate::foundation::time::julian_to_civil_julian(jd)
    })
}

pub mod angles;
