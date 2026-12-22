//! Ordered largest-remainder percentage allocation for typed chart data.

use crate::foundation::error::{KerykeionError, Result};
use bigdecimal::{FromPrimitive, ToPrimitive, num_bigint::BigInt};
use std::collections::HashMap;

use super::{PercentageAllocation, PercentageWeight};

/// Scale value*100/total, truncate toward zero and allocate remaining points.
///
/// Preserve first insertion order and last duplicate values, stable remainder
/// ties, empty input and zero-total zeros. Negative weights retain the same
/// arithmetic; non-finite or out-of-i64 percentages return an explicit error.
pub(super) fn distribute(ordered: &[(&str, f64)]) -> Result<HashMap<String, i64>> {
    let values = unique_weights(ordered);
    let total = crate::foundation::utilities::sum_floats(values.iter().map(|(_, value)| **value));
    allocate(
        values
            .iter()
            .map(|(key, value)| (*key, *value * 100.0 / total)),
        total == 0.0,
    )
}

pub(super) fn distribute_for_integer_destination(
    ordered: &[(&str, PercentageWeight)],
    compensate_integers: bool,
) -> Result<PercentageAllocation> {
    let values = unique_weights(ordered);
    let total = mixed_total(&values, compensate_integers)?;
    let zero_total = match &total {
        PercentageWeight::Integer(value) => value == &BigInt::ZERO,
        PercentageWeight::Float(value) => *value == 0.0,
    };
    let scaled = values
        .into_iter()
        .map(|(key, value)| {
            let share = if zero_total {
                0.0
            } else {
                scaled_share(value, &total)?
            };
            Ok((key, share))
        })
        .collect::<Result<Vec<_>>>()?;
    if let Ok(result) = allocate(scaled.iter().copied(), zero_total) {
        return Ok(PercentageAllocation::Narrow(result));
    }
    let result = allocate_shares(scaled.into_iter(), zero_total, BigInt::ZERO, |scaled| {
        if scaled.is_nan() {
            return Err(KerykeionError::value_error(
                "cannot convert float NaN to integer",
            ));
        }
        if scaled.is_infinite() {
            return Err(KerykeionError::NumericalOverflow(
                "cannot convert float infinity to integer".into(),
            ));
        }
        Ok(BigInt::from_f64(scaled.trunc()).expect("finite binary64 integer"))
    })?;
    Ok(PercentageAllocation::Wide(
        result
            .into_iter()
            .map(|(key, value)| (key, value.to_string()))
            .collect(),
    ))
}

fn mixed_total(
    values: &[(&str, &PercentageWeight)],
    compensate_integers: bool,
) -> Result<PercentageWeight> {
    use PercentageWeight::{Float, Integer};
    let mut sum = BigInt::ZERO;
    for (index, (_, value)) in values.iter().enumerate() {
        match value {
            Integer(value) => sum += value,
            Float(value) => {
                let initial = integer_float(&sum)? + value;
                let tail = values[index + 1..]
                    .iter()
                    .map(|(_, value)| match value {
                        Integer(value) => Ok((integer_float(value)?, compensate_integers)),
                        Float(value) => Ok((*value, true)),
                    })
                    .collect::<Result<Vec<_>>>()?;
                return Ok(Float(crate::foundation::numbers::sum_with_compensation(
                    initial, tail,
                )));
            }
        }
    }
    Ok(Integer(sum))
}

fn integer_float(value: &BigInt) -> Result<f64> {
    value
        .to_f64()
        .filter(|value| value.is_finite())
        .ok_or_else(|| {
            KerykeionError::NumericalOverflow("int too large to convert to float".into())
        })
}

fn scaled_share(value: &PercentageWeight, total: &PercentageWeight) -> Result<f64> {
    use PercentageWeight::{Float, Integer};
    match (value, total) {
        (Integer(value), Integer(total)) => integer_ratio(&(value * 100_u8), total),
        (Integer(value), Float(total)) => Ok(integer_float(&(value * 100_u8))? / total),
        (Float(value), Integer(total)) => Ok(value * 100.0 / integer_float(total)?),
        (Float(value), Float(total)) => Ok(value * 100.0 / total),
    }
}

/// Round the exact integer quotient once to binary64, with ties to even.
fn integer_ratio(numerator: &BigInt, denominator: &BigInt) -> Result<f64> {
    use bigdecimal::num_bigint::BigUint;

    let negative = numerator.sign() != denominator.sign() && numerator != &BigInt::ZERO;
    let n = numerator.magnitude();
    let d = denominator.magnitude();
    let exponent = i128::from(n.bits()) - i128::from(d.bits());
    let overflow = || {
        KerykeionError::NumericalOverflow("integer division result too large for a float".into())
    };
    if exponent > 1024 {
        return Err(overflow());
    }
    let sign = if negative { 1_u64 << 63 } else { 0 };
    if n == &BigUint::ZERO || exponent < -1075 {
        return Ok(f64::from_bits(sign));
    }
    let mut exponent = exponent as i32;
    let below_power = if exponent >= 0 {
        n < &(d << exponent)
    } else {
        &(n << -exponent) < d
    };
    if below_power {
        exponent -= 1;
    }
    // Subnormals round to a multiple of 2^-1074.
    let shift = 52 - exponent.max(-1022);
    let (n, d) = if shift >= 0 {
        (n << shift, d.clone())
    } else {
        (n.clone(), d << -shift)
    };
    let mut quotient = (&n / &d).to_u64().expect("binary64 significand");
    let twice_remainder = (n % &d) << 1_u8;
    if twice_remainder > d || (twice_remainder == d && quotient % 2 != 0) {
        quotient += 1;
    }
    if exponent < -1022 {
        return Ok(f64::from_bits(sign | quotient));
    }
    if quotient == 1_u64 << 53 {
        quotient >>= 1;
        exponent += 1;
    }
    if exponent > 1023 {
        return Err(overflow());
    }
    let fraction = quotient - (1_u64 << 52);
    Ok(f64::from_bits(
        sign | (((exponent + 1023) as u64) << 52) | fraction,
    ))
}

fn unique_weights<'a, 'v, T>(ordered: &'v [(&'a str, T)]) -> Vec<(&'a str, &'v T)> {
    let mut values = Vec::with_capacity(ordered.len());
    for (key, value) in ordered {
        if let Some((_, previous)) = values.iter_mut().find(|(name, _)| *name == *key) {
            *previous = value;
        } else {
            values.push((*key, value));
        }
    }
    values
}

fn allocate<'a>(
    values: impl ExactSizeIterator<Item = (&'a str, f64)>,
    zero_total: bool,
) -> Result<HashMap<String, i64>> {
    allocate_shares(values, zero_total, 0_i128, |scaled| {
        if !(-((1_u64 << 63) as f64)..(1_u64 << 63) as f64).contains(&scaled) {
            return Err(capacity_error());
        }
        Ok(i128::from(scaled.trunc() as i64))
    })?
    .into_iter()
    .map(|(key, value)| Ok((key, i64::try_from(value).map_err(|_| capacity_error())?)))
    .collect()
}

fn capacity_error() -> KerykeionError {
    KerykeionError::InvalidConfiguration("percentage integer cannot be represented as i64".into())
}

fn allocate_shares<'a, I>(
    values: impl ExactSizeIterator<Item = (&'a str, f64)>,
    zero_total: bool,
    zero: I,
    truncate: impl Fn(f64) -> Result<I>,
) -> Result<Vec<(String, I)>>
where
    I: Clone + From<i32> + Ord + ToPrimitive + std::ops::AddAssign + std::ops::Sub<Output = I>,
{
    if zero_total {
        return Ok(values
            .map(|(key, _)| (key.to_owned(), zero.clone()))
            .collect());
    }
    let mut parts = Vec::with_capacity(values.len());
    let mut current = zero.clone();
    for (key, scaled) in values {
        let integer = truncate(scaled)?;
        let remainder = scaled - integer.to_f64().expect("finite binary64 integer");
        current += integer.clone();
        parts.push((key, integer, remainder));
    }
    let needed = (I::from(100) - current)
        .max(zero)
        .to_usize()
        .unwrap_or(parts.len());
    let mut indices: Vec<usize> = (0..parts.len()).collect();
    indices.sort_by(|first, second| {
        parts[*second]
            .2
            .partial_cmp(&parts[*first].2)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    for index in indices.into_iter().take(needed) {
        parts[index].1 += I::from(1);
    }
    Ok(parts
        .into_iter()
        .map(|(key, integer, _)| (key.to_owned(), integer))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::subjects::chart_data::distribute_wide_percentages_to_100;

    #[test]
    fn mixed_weights_preserve_versioned_cancellation_and_integer_prefix() {
        use PercentageWeight::Float;
        let integer = PercentageWeight::integer;
        let weights = [
            ("a", Float(1e16)),
            ("b", integer(1)),
            ("c", Float(-1e16)),
            ("d", integer(1)),
        ];
        let narrow = |values, compensate_integers| {
            let PercentageAllocation::Narrow(result) =
                distribute_wide_percentages_to_100(values, compensate_integers).unwrap()
            else {
                panic!("expected narrow test result");
            };
            result
        };
        let older = narrow(&weights, false);
        let newer = narrow(&weights, true);
        assert_eq!((older["b"], older["d"]), (100, 100));
        assert_eq!((newer["b"], newer["d"]), (50, 50));
        let prefix = [
            ("a", integer(10_000_000_000_000_000)),
            ("b", integer(1)),
            ("c", integer(-10_000_000_000_000_000)),
            ("d", Float(1.0)),
        ];
        assert_eq!(narrow(&prefix, false)["b"], 50);

        let wide = [
            ("large", Float(1e20)),
            ("one", Float(1.0)),
            ("negative", Float(-1e20)),
        ];
        let PercentageAllocation::Wide(result) =
            distribute_wide_percentages_to_100(&wide, true).unwrap()
        else {
            panic!("expected wide decimal allocations");
        };
        assert_eq!(
            result,
            HashMap::from([
                ("large".into(), "10000000000000000000000".into()),
                ("one".into(), "100".into()),
                ("negative".into(), "-10000000000000000000000".into()),
            ])
        );
    }
    #[test]
    fn stable_ties_zero_totals_and_signed_weights_keep_public_allocations() {
        assert_eq!(
            distribute(&[("a", 1.0), ("b", 1.0), ("c", 1.0)]).unwrap(),
            HashMap::from([("a".into(), 34), ("b".into(), 33), ("c".into(), 33)])
        );
        assert_eq!(
            distribute(&[("a", 1.0), ("b", -1.0)]).unwrap(),
            HashMap::from([("a".into(), 0), ("b".into(), 0)])
        );
        assert_eq!(
            distribute(&[("a", -2.0), ("b", 1.0)]).unwrap(),
            HashMap::from([("a".into(), 200), ("b".into(), -100)])
        );
    }
}
