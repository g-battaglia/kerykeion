//! Selected arithmetic for the existing SVG path/transform policies.
//!
//! svg_polish parses only path/transform operands as binary64 in float mode;
//! SVGLength and final precision formatting remain decimal. This value adapter
//! preserves that boundary without another geometry or optimization algorithm.
//! The parent's Apache-2.0 attribution covers the shared pass policies.

use super::SvgMinifyError;
use bigdecimal::{
    BigDecimal, RoundingMode,
    num_traits::{FromPrimitive, ToPrimitive},
};
use std::{cmp::Ordering, num::NonZeroU64, ops, str::FromStr};

/// Operands retain their selected engine. Integer constants are shared by both
/// modes, as Python int operands are; unlike mixed Decimal/float arithmetic,
/// adding these constants is allowed in either mode.
#[derive(Clone, Debug)]
pub(super) enum Coordinate {
    Decimal(BigDecimal),
    /// Decimal lexical negative zero, retained for SVG serialization.
    NegativeZero,
    Float(f64),
    Integer(i64),
}

impl Coordinate {
    /// Parse one already lexed operand in its selected numeric engine. Decimal
    /// inputs retain the existing parser's value; float parsing retains
    /// binary64 overflow for the final checked decimal conversion to diagnose.
    pub(super) fn parse(text: &str, float: bool) -> Result<Self, SvgMinifyError> {
        if float {
            text.parse::<f64>()
                .map(Self::Float)
                .map_err(|_| SvgMinifyError(format!("invalid float {text:?}")))
        } else {
            BigDecimal::from_str(text)
                .map(|value| {
                    if value == 0 && text.starts_with('-') {
                        Self::NegativeZero
                    } else {
                        Self::Decimal(value)
                    }
                })
                .map_err(|_| SvgMinifyError(format!("invalid decimal {text:?}")))
        }
    }

    /// Whether this operand came from the explicitly selected binary64 parser.
    pub(super) fn is_float(&self) -> bool {
        matches!(self, Self::Float(_))
    }

    /// Whether the source token carries a negative zero sign.
    pub(super) fn is_negative_zero(&self) -> bool {
        matches!(self, Self::NegativeZero)
            || matches!(self, Self::Float(value) if *value == 0.0 && value.is_sign_negative())
    }

    /// Source binary64 conversion at its explicit math/rotation boundary.
    /// Decimal values are converted once, not used to change the selected
    /// arithmetic engine. A value outside binary64 remains a checked failure.
    pub(super) fn to_float(&self) -> Result<f64, SvgMinifyError> {
        match self {
            Self::Float(n) => Ok(*n),
            Self::NegativeZero => Ok(-0.0),
            Self::Integer(n) => Ok(*n as f64),
            Self::Decimal(n) => n.to_f64().ok_or_else(|| {
                SvgMinifyError("SVG coordinate cannot be converted to float".into())
            }),
        }
    }

    /// Square a rotation coefficient in the selected engine. Float power uses
    /// the same libm power primitive as Python's float ** 2; Decimal rounds at
    /// the existing working context before the following additions/subtraction.
    pub(super) fn square(&self) -> Result<Self, SvgMinifyError> {
        if let Self::Float(n) = self {
            Ok(Self::Float(n.powf(2.0)))
        } else {
            (self * self).map(Self::context)
        }
    }

    /// Intermediate Decimal operations use the original working precision;
    /// binary64 operations have already rounded at the actual arithmetic step.
    pub(super) fn context(self) -> Self {
        match self {
            Self::Decimal(n) => Self::Decimal(round_context(n)),
            other => other,
        }
    }

    /// The final scouring formatter accepts Decimal(str(float)), rather than
    /// Decimal's exact expansion of the binary value. Reuse its existing decimal
    /// formatter after this checked scalar conversion. Nonfinite values cannot
    /// silently become fabricated SVG numbers.
    pub(super) fn output_decimal(&self) -> Result<BigDecimal, SvgMinifyError> {
        match self {
            Self::Decimal(n) => Ok(n.clone()),
            Self::NegativeZero => Ok(BigDecimal::from(0)),
            Self::Integer(n) => Ok(BigDecimal::from(*n)),
            Self::Float(n) if n.is_finite() => BigDecimal::from_str(&format!("{n:?}"))
                .map(round_context)
                .map_err(|e| SvgMinifyError(e.to_string())),
            Self::Float(_) => Err(SvgMinifyError(
                "nonfinite float cannot be formatted as an SVG coordinate".into(),
            )),
        }
    }

    /// Compare exact values without casting a Decimal to a rounded binary64.
    /// Float NaN has no ordering, as in Python; infinities bound finite values.
    fn compare(&self, other: &Self) -> Option<Ordering> {
        fn decimal(n: &Coordinate) -> Option<BigDecimal> {
            match n {
                Coordinate::Decimal(n) => Some(n.clone()),
                Coordinate::NegativeZero => Some(BigDecimal::from(0)),
                Coordinate::Integer(n) => Some(BigDecimal::from(*n)),
                Coordinate::Float(n) => BigDecimal::from_f64(*n),
            }
        }
        match (self, other) {
            (Self::Float(a), Self::Float(b)) => a.partial_cmp(b),
            (Self::Float(a), _) if !a.is_finite() => {
                if a.is_nan() {
                    None
                } else {
                    a.partial_cmp(&0.0)
                }
            }
            (_, Self::Float(b)) if !b.is_finite() => {
                if b.is_nan() {
                    None
                } else {
                    0.0.partial_cmp(b)
                }
            }
            _ => decimal(self)?.partial_cmp(&decimal(other)?),
        }
    }
}

/// Round only Decimal arithmetic to the original Python working context.
fn round_context(value: BigDecimal) -> BigDecimal {
    const PRECISION: NonZeroU64 = NonZeroU64::new(super::WORK_PRECISION)
        .expect("the configured working decimal precision is nonzero");
    value.with_precision_round(PRECISION, RoundingMode::HalfEven)
}

impl From<i64> for Coordinate {
    fn from(n: i64) -> Self {
        Self::Integer(n)
    }
}
impl PartialEq for Coordinate {
    fn eq(&self, other: &Self) -> bool {
        self.compare(other) == Some(Ordering::Equal)
    }
}
impl PartialOrd for Coordinate {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        self.compare(other)
    }
}

/// Select primitive arithmetic once, preserving checked division/remainder by
/// zero and refusing impossible mixed-engine operands rather than coercing them.
macro_rules! arithmetic {
    ($trait:ident, $method:ident, $operator:tt, $division:expr) => {
        impl ops::$trait<&Coordinate> for &Coordinate {
            type Output = Result<Coordinate, SvgMinifyError>;
            fn $method(self, rhs: &Coordinate) -> Self::Output {
                use Coordinate::*;
                if $division && rhs == &Integer(0) {
                    return Err(SvgMinifyError("division or modulo by zero in SVG coordinate arithmetic".into()));
                }
                match (self, rhs) {
                    (NegativeZero, _) => (&Decimal(BigDecimal::from(0))).$method(rhs),
                    (_, NegativeZero) => self.$method(&Decimal(BigDecimal::from(0))),
                    (Float(a), Float(b)) => Ok(Float(a $operator b)),
                    (Float(a), Integer(b)) => Ok(Float(a $operator (*b as f64))),
                    (Integer(a), Float(b)) => Ok(Float((*a as f64) $operator b)),
                    (Decimal(a), Decimal(b)) => Ok(Decimal(a $operator b)),
                    (Decimal(a), Integer(b)) => Ok(Decimal(a $operator BigDecimal::from(*b))),
                    (Integer(a), Decimal(b)) => Ok(Decimal(BigDecimal::from(*a) $operator b)),
                    (Integer(a), Integer(b)) => Ok(Decimal(BigDecimal::from(*a) $operator BigDecimal::from(*b))),
                    _ => Err(SvgMinifyError("mixed Decimal/float SVG coordinate arithmetic".into())),
                }
            }
        }
        impl ops::$trait<&Coordinate> for Coordinate {
            type Output = Result<Coordinate, SvgMinifyError>;
            fn $method(self, rhs: &Coordinate) -> Self::Output { (&self).$method(rhs) }
        }
        impl ops::$trait<Coordinate> for &Coordinate {
            type Output = Result<Coordinate, SvgMinifyError>;
            fn $method(self, rhs: Coordinate) -> Self::Output { self.$method(&rhs) }
        }
        impl ops::$trait<Coordinate> for Coordinate {
            type Output = Result<Coordinate, SvgMinifyError>;
            fn $method(self, rhs: Coordinate) -> Self::Output { (&self).$method(&rhs) }
        }
    };
}
arithmetic!(Add, add, +, false);
arithmetic!(Sub, sub, -, false);
arithmetic!(Mul, mul, *, false);
arithmetic!(Div, div, /, true);
arithmetic!(Rem, rem, %, true);

impl ops::Neg for &Coordinate {
    type Output = Coordinate;
    fn neg(self) -> Self::Output {
        match self {
            Coordinate::Float(n) => Coordinate::Float(-n),
            Coordinate::NegativeZero => Coordinate::Decimal(BigDecimal::from(0)),
            Coordinate::Decimal(n) => Coordinate::Decimal(-n),
            Coordinate::Integer(n) => Coordinate::Decimal(-BigDecimal::from(*n)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selected_float_arithmetic_returns_to_the_existing_decimal_formatter() {
        let parse = |s, float| Coordinate::parse(s, float).unwrap();
        let floating = (&parse("0.3", true) - &parse("0.2", true)).unwrap();
        let decimal = (&parse("0.3", false) - &parse("0.2", false)).unwrap();
        assert_eq!(
            floating.output_decimal().unwrap(),
            BigDecimal::from_str("0.09999999999999998").unwrap()
        );
        assert_eq!(decimal.output_decimal().unwrap().to_string(), "0.1");
        assert_eq!(
            parse("9007199254740993", true),
            parse("9007199254740992", true)
        );
        assert_ne!(
            parse("9007199254740993", false),
            parse("9007199254740992", false)
        );
        assert!((&parse("1", true) / Coordinate::from(0)).is_err());
    }
}
