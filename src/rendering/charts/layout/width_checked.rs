//! Checked typed arithmetic for integral counts and measured SVG lengths.
//! Nonfinite conversions, division by zero and capacity failures are explicit.

use super::vertical::Scalar;
use crate::rendering::aspect_grids::AspectListError as Error;
use bigdecimal::{FromPrimitive, ToPrimitive, num_bigint::BigInt};
use std::cmp::Ordering;

/// Exact finite float→integer primitive, with checked native scalar capacity.
fn integral(v: f64) -> Result<i128, Error> {
    if v.is_nan() {
        return Err(Error::Value("cannot convert float NaN to integer"));
    }
    if v.is_infinite() {
        return Err(Error::Overflow("cannot convert float infinity to integer"));
    }
    BigInt::from_f64(v)
        .and_then(|v| v.to_i128())
        .ok_or(Error::Overflow("integer exceeds native signed capacity"))
}
/// Preserve exact integral comparisons; mixed values retain float fractions.
fn compare(a: Scalar, b: Scalar) -> Option<Ordering> {
    let mixed = |f: f64, i: i128| {
        if f.is_nan() {
            return None;
        }
        if f.is_infinite() {
            return Some(if f.is_sign_positive() {
                Ordering::Greater
            } else {
                Ordering::Less
            });
        }
        let whole = BigInt::from_f64(f)?;
        let order = whole.cmp(&BigInt::from(i));
        if order != Ordering::Equal {
            Some(order)
        } else {
            f.fract().partial_cmp(&0.0)
        }
    };
    match (a, b) {
        (Scalar::Integer(a), Scalar::Integer(b)) => Some(a.cmp(&b)),
        (Scalar::Float(a), Scalar::Integer(b)) => mixed(a, b),
        (Scalar::Integer(a), Scalar::Float(b)) => mixed(b, a).map(Ordering::reverse),
        _ => a.float().partial_cmp(&b.float()),
    }
}
/// Checked final native i64 count/pixel boundary, without saturation.
pub(super) fn integer(v: Scalar) -> Result<i64, Error> {
    let value = match v {
        Scalar::Integer(v) => v,
        Scalar::Float(v) => integral(v)?,
    };
    i64::try_from(value).map_err(|_| Error::Overflow("integer exceeds native signed capacity"))
}

/// Checked addition of integral counts or floating pixel measurements.
pub(super) fn add(a: Scalar, b: Scalar) -> Result<Scalar, Error> {
    Ok(match (a, b) {
        (Scalar::Integer(a), Scalar::Integer(b)) => Scalar::Integer(
            a.checked_add(b)
                .ok_or(Error::Overflow("integer addition exceeds native capacity"))?,
        ),
        _ => Scalar::Float(a.float() + b.float()),
    })
}

/// Checked multiplication preserving integral count arithmetic.
pub(super) fn multiply(a: Scalar, b: Scalar) -> Result<Scalar, Error> {
    Ok(match (a, b) {
        (Scalar::Integer(a), Scalar::Integer(b)) => Scalar::Integer(a.checked_mul(b).ok_or(
            Error::Overflow("integer multiplication exceeds native capacity"),
        )?),
        _ => Scalar::Float(a.float() * b.float()),
    })
}

/// Floating width ratio with the existing zero-divisor failure.
pub(super) fn divide(a: Scalar, b: Scalar) -> Result<Scalar, Error> {
    if b.float() == 0.0 {
        return Err(Error::ZeroDivision("division by zero"));
    }
    Ok(Scalar::Float(a.float() / b.float()))
}

/// Maximum of the nonempty ordered width candidates, retaining first ties.
pub(super) fn maximum(values: &[Scalar]) -> Scalar {
    let mut result = values[0];
    for value in &values[1..] {
        if compare(*value, result) == Some(Ordering::Greater) {
            result = *value;
        }
    }
    result
}

/// Truncate a finite pixel measurement without saturating the integer result.
pub(super) fn truncated(value: Scalar) -> Result<Scalar, Error> {
    Ok(match value {
        Scalar::Integer(_) => value,
        Scalar::Float(value) => Scalar::Integer(integral(value)?),
    })
}

/// Round a finite pixel measurement upward without narrowing its count.
pub(super) fn ceiling(value: Scalar) -> Result<Scalar, Error> {
    Ok(match value {
        Scalar::Integer(_) => value,
        Scalar::Float(value) => Scalar::Integer(integral(value.ceil())?),
    })
}
