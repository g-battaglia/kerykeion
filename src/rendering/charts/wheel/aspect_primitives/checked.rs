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

/// Integers up to this magnitude convert between binary64 and `i64` exactly.
const EXACT_INTEGER_LIMIT: f64 = 9_007_199_254_740_992.0;

/// The floor as a machine integer, when it converts exactly.
fn small_floor(value: f64) -> Option<i64> {
    let floor = value.floor();
    (floor.abs() < EXACT_INTEGER_LIMIT).then_some(floor as i64)
}

/// Format degrees, degrees/minutes or degrees/minutes/seconds.
/// Other format tokens select seconds. Nonfinite floors return explicit errors.
pub(super) fn render(value: f64, format: &str) -> Result<String, Error> {
    if format == "1" {
        if let Some(degrees) = small_floor(value) {
            return Ok(format!("{degrees}°"));
        }
        return Ok(format!("{}°", floor(value)?));
    }
    if format == "2" {
        if let Some(total) = small_floor(value * 60.0) {
            let (degrees, minutes) = (total.div_euclid(60), total.rem_euclid(60));
            return Ok(format!("{degrees}°{minutes:02}'"));
        }
        let (degrees, minutes) = divmod(floor(value * 60.0)?, 60);
        return Ok(format!("{degrees}°{minutes:02}'"));
    }
    if let Some(total) = small_floor(value * 3600.0) {
        let (degrees, remaining) = (total.div_euclid(3600), total.rem_euclid(3600));
        let (minutes, seconds) = (remaining / 60, remaining % 60);
        return Ok(format!("{degrees}°{minutes:02}'{seconds:02}&quot;"));
    }
    let (degrees, remaining) = divmod(floor(value * 3600.0)?, 3600);
    let (minutes, seconds) = divmod(remaining, 60);
    Ok(format!("{degrees}°{minutes:02}'{seconds:02}&quot;"))
}

#[cfg(test)]
mod tests {
    use super::{divmod, floor, render};

    #[test]
    fn machine_integers_match_the_arbitrary_integer_path() {
        for step in -4_000..4_000 {
            for value in [
                f64::from(step) / 60.0,
                f64::from(step) / 3600.0,
                f64::from(step) * 0.7311,
                f64::from(step) * 1e12,
            ] {
                let (degrees, minutes) = divmod(floor(value * 60.0).unwrap(), 60);
                assert_eq!(
                    render(value, "1").unwrap(),
                    format!("{}°", floor(value).unwrap())
                );
                assert_eq!(
                    render(value, "2").unwrap(),
                    format!("{degrees}°{minutes:02}'")
                );
                let (degrees, remaining) = divmod(floor(value * 3600.0).unwrap(), 3600);
                let (minutes, seconds) = divmod(remaining, 60);
                assert_eq!(
                    render(value, "3").unwrap(),
                    format!("{degrees}°{minutes:02}'{seconds:02}&quot;")
                );
            }
        }
    }
}
