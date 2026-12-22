//! Decimal rounding of the exact binary value, shared by numerical consumers.
//!
//! Multiplying a float by a decimal scale first can erase its distance from a
//! tie (2.675 is below the exact 2.675 decimal). We instead round the exact
//! significand, then convert the selected decimal value to the nearest f64.

use bigdecimal::{BigDecimal, FromPrimitive, RoundingMode};

/// Floating floor quotient with the interpreter's remainder-aware operation order.
///
/// Remove the floating remainder before dividing, correct the quotient when
/// operand signs differ, then select the nearest integral quotient. This keeps
/// negative subnormals at -1 instead of losing them through division underflow.
/// Zero quotients retain the sign of the actual division. NaN/infinite operands
/// retain their IEEE result; checked callers own zero-divisor and integer-domain
/// errors. The divisor must be nonzero. No application normalization occurs.
/// The scalar contract is CPython's `_float_div_mod` in Objects/floatobject.c:
/// <https://github.com/python/cpython/blob/v3.14.0/Objects/floatobject.c>.
pub(crate) fn float_floor_divide(value: f64, divisor: f64) -> f64 {
    debug_assert!(divisor != 0.0, "checked nonzero divisor");
    let remainder = value % divisor;
    let mut quotient = (value - remainder) / divisor;
    if remainder != 0.0 && ((divisor < 0.0) != (remainder < 0.0)) {
        quotient -= 1.0;
    }
    if quotient != 0.0 {
        let floor = quotient.floor();
        if quotient - floor > 0.5 {
            floor + 1.0
        } else {
            floor
        }
    } else {
        0.0_f64.copysign(value / divisor)
    }
}

/// Round a binary64 value to a nonnegative number of decimal places.
///
/// Ties select the even decimal coefficient, as Python's decimal-place float
/// rounding does. An integer fast path is used only when both conversion
/// operands are exactly representable as f64; otherwise BigDecimal represents
/// the exact binary input and rounds its decimal coefficient before conversion.
/// This is not an approximate scaled-float fallback. Zero (including -0), NaN
/// and infinities pass through. Negative values rounding to zero retain -0.
/// At 324 or more decimal places, the decimal rounding error is below half
/// the smallest binary64 spacing, so the original value is returned directly;
/// this also bounds allocation for arbitrarily large precision arguments.
///
/// ```
/// use kerykeion_core::foundation::numbers::round_half_even;
/// assert_eq!(round_half_even(2.5, 0), 2.0);
/// assert_eq!(round_half_even(2.675, 2), 2.67);
/// assert_eq!(round_half_even(0.12345, 4), 0.1235);
/// ```
pub fn round_half_even(value: f64, places: usize) -> f64 {
    if value == 0.0 || !value.is_finite() || places >= 324 {
        return value;
    }
    let places = places as u32;
    if places <= 8
        && let Some(magnitude) = rounded_coefficient(value, places)
        && magnitude <= (1_u128 << 53)
    {
        let rounded = magnitude as f64 / 10_f64.powi(places as i32);
        return rounded.copysign(value);
    }
    // Every finite binary64 has an exact finite decimal expansion. The
    // integer result after rounding converts back through decimal parsing,
    // avoiding the double rounding of a lossy coefficient-to-f64 conversion.
    let exact = BigDecimal::from_f64(value).expect("finite binary64 has a decimal expansion");
    let rounded = exact.with_scale_round(i64::from(places), RoundingMode::HalfEven);
    rounded
        .to_string()
        .parse::<f64>()
        .expect("exact decimal expansion is a valid binary64 input")
        .copysign(value)
}

/// Round `|value| * 10^places` without a floating multiplication.
///
/// Write the input as `mantissa * 2^exponent`, including subnormals. Multiply
/// the mantissa by `5^places` and shift by `exponent + places`; quotient and
/// remainder against the remaining power of two determine which side of a
/// tie the exact binary value occupies. Returns None on integer overflow,
/// including discarded high bits (checked_shl alone checks only shift width).
fn rounded_coefficient(value: f64, places: u32) -> Option<u128> {
    let bits = value.abs().to_bits();
    let exp_bits = ((bits >> 52) & 0x7ff) as i32;
    let (mantissa, exponent) = if exp_bits == 0 {
        (bits & 0x000f_ffff_ffff_ffff, -1074)
    } else {
        (
            (bits & 0x000f_ffff_ffff_ffff) | 0x0010_0000_0000_0000,
            exp_bits - 1075,
        )
    };
    let numerator = u128::from(mantissa).checked_mul(5_u128.checked_pow(places)?)?;
    let shift = exponent.checked_add(i32::try_from(places).ok()?)?;
    if shift >= 0 {
        let shift = u32::try_from(shift).ok()?;
        if shift >= 128 || numerator > (u128::MAX >> shift) {
            return None;
        }
        return Some(numerator << shift);
    }
    let denominator = 1_u128.checked_shl(shift.unsigned_abs())?;
    let quotient = numerator / denominator;
    let twice_remainder = (numerator % denominator).checked_mul(2)?;
    if twice_remainder < denominator || (twice_remainder == denominator && quotient % 2 == 0) {
        Some(quotient)
    } else {
        quotient.checked_add(1)
    }
}

/// Sum binary64 geometry terms with Neumaier's compensated accumulation.
///
/// The running total retains the usual left-to-right additions; a separate
/// correction accumulates the rounding error of each addition, choosing the
/// subtraction order by the larger operand's magnitude. Adding that correction
/// once at the end matches the floating-point `sum` used by Python 3.12. This
/// matters when a convex-search comparison involves almost equal costs: a
/// one-ulp sum difference can select a different search interval.
///
/// Inputs carry the caller's units, including dimensionless ratios. Non-finite
/// inputs propagate through the running total, and a non-finite correction is
/// discarded so an overflowing sum remains infinite rather than becoming NaN.
/// Empty input returns zero. This is not a correctly rounded arbitrary-length
/// summation and does not alter the caller's explicit pairwise additions.
pub(crate) fn compensated_sum(values: impl IntoIterator<Item = f64>) -> f64 {
    sum_with_compensation(0.0, values.into_iter().map(|value| (value, true)))
}

pub(crate) fn sum_with_compensation(
    mut total: f64,
    values: impl IntoIterator<Item = (f64, bool)>,
) -> f64 {
    let mut correction = 0.0;
    for (value, compensate) in values {
        let next = total + value;
        if compensate {
            correction += if total.abs() >= value.abs() {
                (total - next) + value
            } else {
                (value - next) + total
            };
        }
        total = next;
    }
    if correction != 0.0 && correction.is_finite() {
        total += correction;
    }
    total
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn float_floor_quotient_matches_source_operator_controls() {
        for (value, divisor, expected) in [
            (1.0, 0.1, 9.0_f64),
            (-1.0, 0.1, -10.0),
            (-f64::from_bits(1), 30.0, -1.0),
            (f64::from_bits(1), 30.0, 0.0),
            (-0.0, 30.0, -0.0),
            (0.0, -30.0, -0.0),
            (-0.0, -30.0, 0.0),
            (f64::MAX, f64::MAX, 1.0),
            (1.0, f64::INFINITY, 0.0),
            (-1.0, f64::INFINITY, -1.0),
            (1.0, f64::NEG_INFINITY, -1.0),
            (1e300, 30.0, 3.3333333333333335e298),
        ] {
            assert_eq!(
                float_floor_divide(value, divisor).to_bits(),
                expected.to_bits()
            );
        }
        for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert!(float_floor_divide(value, 30.0).is_nan());
        }
    }

    #[test]
    fn binary_near_ties_are_not_decimal_ties() {
        for (value, places, expected) in [
            (0.12345, 4, 0.1235),
            (2.675, 2, 2.67),
            (-2.675, 2, -2.67),
            (1.005, 2, 1.0),
        ] {
            assert_eq!(round_half_even(value, places), expected);
        }
    }

    #[test]
    fn exact_ties_choose_even_and_preserve_sign() {
        assert_eq!(round_half_even(2.5, 0), 2.0);
        assert_eq!(round_half_even(3.5, 0), 4.0);
        assert_eq!(round_half_even(-2.5, 0), -2.0);
        assert_eq!(round_half_even(-0.0001, 2).to_bits(), (-0.0_f64).to_bits());
        assert_eq!(round_half_even(-0.0, 4).to_bits(), (-0.0_f64).to_bits());
    }

    #[test]
    fn extreme_finite_values_do_not_take_lossy_scaled_fallback() {
        for value in [f64::MAX, 1e100, 1e40, -1e40] {
            for places in [0, 8, 309, 323, usize::MAX] {
                assert_eq!(round_half_even(value, places).to_bits(), value.to_bits());
            }
        }
        assert_eq!(round_half_even(f64::from_bits(1), 323), 0.0);
        assert_eq!(round_half_even(f64::from_bits(1), 324).to_bits(), 1);
        assert_eq!(round_half_even(f64::MIN_POSITIVE, 308), 2e-308);
    }

    #[test]
    fn non_finite_payloads_pass_through() {
        for value in [
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::from_bits(0x7ff8_0000_0000_0001),
        ] {
            assert_eq!(round_half_even(value, 4).to_bits(), value.to_bits());
        }
    }
}

/// Decimal number text used by model JSON and command-line inputs.
pub mod number_text;

/// Render the shortest round-trip spelling used by output formats that embed
/// Python-compatible floats. Fixed integral values include `.0` and preserve
/// negative zero. Nonzero magnitudes below `1e-4` or at least `1e16` use an
/// exponent with an explicit sign and at least two digits. Nonfinite values
/// use `nan`, `inf` and `-inf`.
pub fn python_float_repr(value: f64) -> String {
    if value.is_nan() {
        return "nan".to_owned();
    }
    if value.is_infinite() {
        return if value.is_sign_positive() {
            "inf".to_owned()
        } else {
            "-inf".to_owned()
        };
    }
    let magnitude = value.abs();
    if magnitude != 0.0 && !(1e-4..1e16).contains(&magnitude) {
        let scientific = format!("{value:e}");
        let (digits, exponent) = scientific.split_once('e').expect("scientific float format");
        let exponent: i32 = exponent.parse().expect("binary64 decimal exponent");
        format!("{digits}e{exponent:+03}")
    } else if value.fract() == 0.0 {
        format!("{value:.1}")
    } else {
        format!("{value}")
    }
}
