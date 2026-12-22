//! Exact finite degree formatting for SVG grids, lists and information rows.
//!
//! Multiplications retain binary64 operation order. BigDecimal decodes that
//! value exactly before the integer floor and signed divmod operations.

use super::ArithmeticError as Error;
use bigdecimal::{BigDecimal, FromPrimitive, RoundingMode, num_bigint::BigInt};

fn floor(value: f64) -> Result<BigInt, Error> {
    if value.is_nan() {
        return Err(Error::Value("cannot convert float NaN to integer"));
    }
    if value.is_infinite() {
        return Err(Error::Overflow("cannot convert float infinity to integer"));
    }
    Ok(BigDecimal::from_f64(value)
        .expect("finite binary64 conversion")
        .with_scale_round(0, RoundingMode::Floor)
        .into_bigint_and_exponent()
        .0)
}
fn divmod(value: BigInt, divisor: i64) -> (BigInt, BigInt) {
    let mut quotient = &value / divisor;
    let mut remainder = value % divisor;
    if remainder < BigInt::from(0) {
        quotient -= 1;
        remainder += divisor;
    }
    (quotient, remainder)
}

/// Format degrees, degrees/minutes or degrees/minutes/seconds.
/// Other format tokens select seconds. Nonfinite floors return explicit errors.
pub(super) fn render(value: f64, format: &str) -> Result<String, Error> {
    if format == "1" {
        return Ok(format!("{}°", floor(value)?));
    }
    if format == "2" {
        let (degrees, minutes) = divmod(floor(value * 60.0)?, 60);
        return Ok(format!("{degrees}°{minutes:02}'"));
    }
    let (degrees, remaining) = divmod(floor(value * 3600.0)?, 3600);
    let (minutes, seconds) = divmod(remaining, 60);
    Ok(format!("{degrees}°{minutes:02}'{seconds:02}&quot;"))
}
