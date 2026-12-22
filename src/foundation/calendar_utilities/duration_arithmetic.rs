//! Checked integer-microsecond primitives shared by native datetime adapters.

/// Round an exact signed rational to i64 using nearest, ties to even.
///
/// Zero divisors, quotient overflow and a rounded result outside i64 return None.
/// Unsigned remainder magnitudes preserve the complete i128 domain, including
/// MIN, without overflowing absolute values or doubling signed remainders.
pub(crate) fn nearest_i64_ratio(value: i128, divisor: i128) -> Option<i64> {
    let mut quotient = value.checked_div(divisor)?;
    let remainder = value.checked_rem(divisor)?;
    let twice = remainder.unsigned_abs().checked_mul(2)?;
    let denominator = divisor.unsigned_abs();
    if twice > denominator || (twice == denominator && quotient % 2 != 0) {
        quotient = quotient.checked_add(if (value < 0) == (divisor < 0) { 1 } else { -1 })?;
    }
    i64::try_from(quotient).ok()
}

/// Multiply integer microseconds by the exact value of a binary64 operand.
///
/// The float's significand/exponent form an integer rational; multiplication
/// never first projects the duration to f64. This preserves datetime's nearest
/// ties-even microsecond rounding. Nonfinite operands and results outside i64
/// return None; underflow rounds to zero. No calendar or time scale is selected.
pub(crate) fn scale_microseconds(value: i64, ratio: f64) -> Option<i64> {
    if !ratio.is_finite() {
        return None;
    }
    let bits = ratio.to_bits();
    let exponent = ((bits >> 52) & 0x7ff) as i32;
    let mantissa = (bits & ((1u64 << 52) - 1)) | if exponent == 0 { 0 } else { 1u64 << 52 };
    let power = if exponent == 0 {
        -1074
    } else {
        exponent - 1075
    };
    let mut numerator = i128::from(value).checked_mul(i128::from(mantissa))?;
    if bits >> 63 != 0 {
        numerator = numerator.checked_neg()?;
    }
    if numerator == 0 {
        return Some(0);
    }
    if power >= 0 {
        if power > 63 {
            return None;
        }
        i64::try_from(numerator.checked_mul(1i128 << power)?).ok()
    } else {
        let shift = power.unsigned_abs();
        // The numerator is at most 116 bits; larger denominators round to zero.
        if shift >= 127 {
            Some(0)
        } else {
            nearest_i64_ratio(numerator, 1i128 << shift)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_duration_products_preserve_wide_spans_and_half_even_ties() {
        assert_eq!(
            scale_microseconds(315_537_552_000_000_001, 1.0 / 12.0),
            Some(26_294_795_999_999_999)
        );
        assert_eq!(
            scale_microseconds(315_537_552_000_000_001, 11.0 / 12.0),
            Some(289_242_755_999_999_989)
        );
        for (input, output) in [(1, 0), (3, 2), (5, 2), (-1, 0), (-3, -2), (-5, -2)] {
            assert_eq!(scale_microseconds(input, 0.5), Some(output));
        }
        assert_eq!(scale_microseconds(i64::MIN, 1.0), Some(i64::MIN));
        assert_eq!(scale_microseconds(i64::MIN, -1.0), None);
        assert_eq!(scale_microseconds(i64::MAX, f64::from_bits(1)), Some(0));
        assert_eq!(scale_microseconds(0, f64::INFINITY), None);
        assert_eq!(nearest_i64_ratio(i128::MIN, i128::MIN), Some(1));
        assert_eq!(nearest_i64_ratio(i128::MIN, -1), None);
        assert_eq!(nearest_i64_ratio(1, 0), None);
    }
}
