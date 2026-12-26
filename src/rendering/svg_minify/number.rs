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

/// Largest coefficient (exclusive) held by [`SmallDecimal`]: ten to the working
/// precision. Every smaller coefficient has at most that many digits, so the
/// working-context rounding of the value is the identity.
const COEFFICIENT_LIMIT: u128 = 10u128.pow(super::WORK_PRECISION as u32);

/// Largest scale admitted for integer arithmetic, enough for chart coordinates.
const SCALE_LIMIT: u32 = 28;

/// Powers of ten up to the largest scale difference.
const POWERS: [i128; SCALE_LIMIT as usize + 1] = {
    let mut powers = [1; SCALE_LIMIT as usize + 1];
    let mut index = 1;
    while index < powers.len() {
        powers[index] = powers[index - 1] * 10;
        index += 1;
    }
    powers
};

/// The exact value `coefficient * 10^-scale`, a cheap form of [`BigDecimal`].
///
/// Every operation either returns the exact result within the limits above or
/// `None`; callers then repeat it with [`BigDecimal`], so no digit is lost.
#[derive(Clone, Copy, Debug)]
pub(super) struct SmallDecimal {
    coefficient: i128,
    scale: u32,
}

impl SmallDecimal {
    /// Admit only results on which the working context is the identity.
    fn admitted(coefficient: i128, scale: u32) -> Option<Self> {
        (coefficient.unsigned_abs() < COEFFICIENT_LIMIT && scale <= SCALE_LIMIT)
            .then_some(Self { coefficient, scale })
    }

    /// Parse `[+-]digits[.digits]`. Exponents and other spellings return `None`
    /// and stay with the [`BigDecimal`] parser, which also owns their errors.
    pub(super) fn parse(text: &str) -> Option<Self> {
        let bytes = text.as_bytes();
        let (negative, digits) = match bytes.first()? {
            b'-' => (true, &bytes[1..]),
            b'+' => (false, &bytes[1..]),
            _ => (false, bytes),
        };
        if digits.len() > super::WORK_PRECISION as usize || digits.last()? == &b'.' {
            return None;
        }
        let mut coefficient = 0u64;
        let mut point = None;
        for (index, byte) in digits.iter().enumerate() {
            match byte {
                b'0'..=b'9' => {
                    coefficient = coefficient
                        .checked_mul(10)?
                        .checked_add(u64::from(byte - b'0'))?;
                }
                b'.' if point.is_none() => point = Some(index),
                _ => return None,
            }
        }
        let scale = point.map_or(0, |index| digits.len() - index - 1) as u32;
        let coefficient = i128::from(coefficient);
        Self::admitted(if negative { -coefficient } else { coefficient }, scale)
    }

    fn integer(value: i64) -> Self {
        Self {
            coefficient: i128::from(value),
            scale: 0,
        }
    }

    pub(super) fn is_zero(self) -> bool {
        self.coefficient == 0
    }

    /// Binary64 value within a few units in the last place.
    fn approximate(self) -> f64 {
        self.coefficient as f64 / 10f64.powi(self.scale as i32)
    }

    pub(super) fn to_big(self) -> BigDecimal {
        BigDecimal::new(self.coefficient.into(), i64::from(self.scale))
    }

    /// Both coefficients at the larger scale, unless that exceeds the integers.
    fn aligned(self, other: Self) -> Option<(i128, i128, u32)> {
        let scale = self.scale.max(other.scale);
        let raise = |value: Self| {
            value
                .coefficient
                .checked_mul(POWERS[(scale - value.scale) as usize])
        };
        Some((raise(self)?, raise(other)?, scale))
    }

    fn add(self, other: Self) -> Option<Self> {
        let (a, b, scale) = self.aligned(other)?;
        Self::admitted(a.checked_add(b)?, scale)
    }

    fn sub(self, other: Self) -> Option<Self> {
        let (a, b, scale) = self.aligned(other)?;
        Self::admitted(a.checked_sub(b)?, scale)
    }

    fn mul(self, other: Self) -> Option<Self> {
        Self::admitted(
            self.coefficient.checked_mul(other.coefficient)?,
            self.scale + other.scale,
        )
    }

    /// Division rarely terminates; its rounding belongs to [`BigDecimal`].
    fn div(self, _: Self) -> Option<Self> {
        None
    }

    /// Remainder with the dividend's sign, as in [`BigDecimal`].
    fn rem(self, other: Self) -> Option<Self> {
        let (a, b, scale) = self.aligned(other)?;
        let remainder = match (i64::try_from(a), i64::try_from(b)) {
            (Ok(a), Ok(b)) => i128::from(a.checked_rem(b)?),
            _ => a.checked_rem(b)?,
        };
        Self::admitted(remainder, scale)
    }

    fn compare(self, other: Self) -> Option<Ordering> {
        let (a, b, _) = self.aligned(other)?;
        Some(a.cmp(&b))
    }

    /// Spell the value under [`super::scour_number`]'s rule, in integers.
    ///
    /// Returns `None` outside the usual precisions, where the shared decimal
    /// implementation computes the same text.
    pub(super) fn scour(self, workaround: bool, digits: i64) -> Option<String> {
        if !(1..=18).contains(&digits) {
            return None;
        }
        if self.is_zero() {
            return Some("0".to_owned());
        }
        // Machine-word divisions are much faster and cover chart coordinates.
        let magnitude = u64::try_from(self.coefficient.unsigned_abs()).ok()?;
        // Round to the significant digits, then drop trailing zeros.
        let excess = decimal_length(magnitude).saturating_sub(digits as u32);
        let mut rounded = round_half_even(magnitude, excess);
        let mut exponent = i64::from(excess) - i64::from(self.scale);
        while rounded.is_multiple_of(10) {
            rounded /= 10;
            exponent += 1;
        }
        // Requantize the original value at the rounded scale, at least zero.
        let scale = u32::try_from((-exponent).max(0)).ok()?;
        let requantized = round_half_even(magnitude, self.scale - scale);
        let mut plain = String::with_capacity(32);
        if self.coefficient < 0 {
            plain.push('-');
        }
        push_decimal(&mut plain, requantized, scale, workaround);
        if plain.len() > 3 {
            let length = decimal_length(rounded);
            let scientific = i64::from(length) - 1 + exponent;
            let mut text = String::with_capacity(16);
            if self.coefficient < 0 {
                text.push('-');
            }
            push_decimal(&mut text, rounded, length - 1, true);
            text.push('e');
            text.push_str(&scientific.to_string());
            if text.len() < plain.len() {
                return Some(text);
            }
        }
        Some(plain)
    }
}

/// Number of decimal digits in a nonzero integer.
fn decimal_length(value: u64) -> u32 {
    value.ilog10() + 1
}

/// Divide by `10^places`, rounding an exact half to the even neighbour.
fn round_half_even(value: u64, places: u32) -> u64 {
    if places == 0 {
        return value;
    }
    let Some(unit) = 10u64.checked_pow(places) else {
        // An overflowing unit is more than twice any word, so nothing remains.
        return 0;
    };
    let (quotient, remainder) = (value / unit, value % unit);
    let up = match remainder.cmp(&(unit - remainder)) {
        Ordering::Less => false,
        Ordering::Equal => quotient % 2 == 1,
        Ordering::Greater => true,
    };
    quotient + u64::from(up)
}

/// Append `value * 10^-scale` with exactly `scale` decimals. `leading_zero`
/// keeps the zero before the point of a value smaller than one.
fn push_decimal(out: &mut String, value: u64, scale: u32, leading_zero: bool) {
    let digits = value.to_string();
    let scale = scale as usize;
    if scale == 0 {
        out.push_str(&digits);
    } else if digits.len() > scale {
        let (whole, fraction) = digits.split_at(digits.len() - scale);
        out.push_str(whole);
        out.push('.');
        out.push_str(fraction);
    } else {
        if leading_zero {
            out.push('0');
        }
        out.push('.');
        out.extend(std::iter::repeat_n('0', scale - digits.len()));
        out.push_str(&digits);
    }
}

/// Operands retain their selected engine. Integer constants are shared by both
/// modes, as Python int operands are; unlike mixed Decimal/float arithmetic,
/// adding these constants is allowed in either mode.
#[derive(Clone, Debug)]
pub(super) enum Coordinate {
    /// Exact decimal within the working precision, computed in integers.
    Small(SmallDecimal),
    /// Exact decimal whose digits exceed the integer representation.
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
        } else if let Some(value) = SmallDecimal::parse(text) {
            Ok(if value.is_zero() && text.starts_with('-') {
                Self::NegativeZero
            } else {
                Self::Small(value)
            })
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
            Self::Small(n) => Self::Decimal(n.to_big()).to_float(),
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
            Self::Small(n) => Ok(n.to_big()),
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

    /// Exact integer form of a decimal operand, when it is within the limits.
    pub(super) fn small(&self) -> Option<SmallDecimal> {
        match self {
            Self::Small(value) => Some(*value),
            Self::Integer(value) => Some(SmallDecimal::integer(*value)),
            Self::NegativeZero => Some(SmallDecimal::integer(0)),
            Self::Decimal(_) | Self::Float(_) => None,
        }
    }

    /// Whether the operand equals zero, without building a second operand.
    pub(super) fn is_zero(&self) -> bool {
        match self.small() {
            Some(value) => value.is_zero(),
            None => self == &Self::Integer(0),
        }
    }

    /// Spell the operand under the parent's shortest-number rule.
    pub(super) fn scour(&self, workaround: bool, digits: i64) -> Result<String, SvgMinifyError> {
        if let Some(text) = self
            .small()
            .and_then(|value| value.scour(workaround, digits))
        {
            return Ok(text);
        }
        Ok(super::scour_number(
            &self.output_decimal()?,
            workaround,
            digits,
        ))
    }

    /// Compare exact values without casting a Decimal to a rounded binary64.
    /// Float NaN has no ordering, as in Python; infinities bound finite values.
    fn compare(&self, other: &Self) -> Option<Ordering> {
        fn decimal(n: &Coordinate) -> Option<BigDecimal> {
            match n {
                Coordinate::Small(n) => Some(n.to_big()),
                Coordinate::Decimal(n) => Some(n.clone()),
                Coordinate::NegativeZero => Some(BigDecimal::from(0)),
                Coordinate::Integer(n) => Some(BigDecimal::from(*n)),
                Coordinate::Float(n) => BigDecimal::from_f64(*n),
            }
        }
        if let (Some(a), Some(b)) = (self.small(), other.small())
            && let Some(ordering) = a.compare(b)
        {
            return Some(ordering);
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

/// Whether `(x, y)` is certainly not on the line from the origin to `(dx, dy)`.
///
/// The exact test compares `y` with `dy / dx * x`, rounded twice to the working
/// precision. Binary64 cross products carry about 16 digits, so a relative gap
/// above `1e-9` proves inequality. `false` only means that the exact test decides.
pub(super) fn surely_off_line(
    dx: &Coordinate,
    dy: &Coordinate,
    x: &Coordinate,
    y: &Coordinate,
) -> bool {
    let (Some(dx), Some(dy), Some(x), Some(y)) = (dx.small(), dy.small(), x.small(), y.small())
    else {
        return false;
    };
    let on_line = dy.approximate() * x.approximate();
    let actual = y.approximate() * dx.approximate();
    (on_line - actual).abs() > 1e-9 * (on_line.abs() + actual.abs())
}

/// Decide `round_5(1 + b/a - d/c) == 1` when binary64 is clearly conclusive.
///
/// The rounded sum is one exactly when `b/a - d/c` lies in `[-5e-6, 5e-5]`
/// (both ends included, by half-even rounding). `None` leaves values near an end
/// to the exact decimal computation. `a` and `c` are nonzero.
pub(super) fn clearly_same_slope(
    a: &Coordinate,
    b: &Coordinate,
    c: &Coordinate,
    d: &Coordinate,
) -> Option<bool> {
    let first = b.small()?.approximate() / a.small()?.approximate();
    let second = d.small()?.approximate() / c.small()?.approximate();
    let difference = first - second;
    let margin = 1e-12 * (1.0 + first.abs() + second.abs());
    if difference > -5e-6 + margin && difference < 5e-5 - margin {
        Some(true)
    } else if difference < -5e-6 - margin || difference > 5e-5 + margin {
        Some(false)
    } else {
        None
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
                if $division && rhs.is_zero() {
                    return Err(SvgMinifyError("division or modulo by zero in SVG coordinate arithmetic".into()));
                }
                if let (Some(a), Some(b)) = (self.small(), rhs.small())
                    && let Some(value) = a.$method(b)
                {
                    return Ok(Small(value));
                }
                match (self, rhs) {
                    (Small(a), _) => (&Decimal(a.to_big())).$method(rhs),
                    (_, Small(b)) => self.$method(&Decimal(b.to_big())),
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
            Coordinate::Small(n) => Coordinate::Small(SmallDecimal {
                coefficient: -n.coefficient,
                scale: n.scale,
            }),
            Coordinate::Decimal(n) => Coordinate::Decimal(-n),
            Coordinate::Integer(n) => Coordinate::Decimal(-BigDecimal::from(*n)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Deterministic decimal tokens near rounding ties and digit limits.
    fn tokens() -> Vec<String> {
        let mut state = 7u64;
        let mut next = |bound: u64| {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (state >> 33) % bound
        };
        let mut out: Vec<String> = [
            "0",
            "-0",
            "+0",
            "0.0",
            "-0.000",
            "1",
            "-1",
            "+1",
            ".5",
            "-.5",
            "+.5",
            "360",
            "270",
            "-90",
            "99999.5",
            "999995",
            "0.000099999500",
            "1000000",
            "12345.5",
            "12344.5",
            "0.00001",
            "100000000000000000000000000",
            "9999999999999999999999999999",
        ]
        .map(str::to_owned)
        .into();
        for _ in 0..1500 {
            let mut token = ["", "-", "+"][next(3) as usize].to_owned();
            for _ in 0..next(12) {
                token.push_str(["0", "9", "5", "1", "4", "7"][next(6) as usize]);
            }
            token.push_str(["0", "5", "2"][next(3) as usize]);
            let decimals = next(18);
            if decimals > 0 {
                token.push('.');
                for _ in 0..decimals {
                    token.push_str(["0", "0", "9", "5", "3", "8"][next(6) as usize]);
                }
            }
            out.push(token);
        }
        out
    }

    #[test]
    fn integer_decimals_spell_like_the_decimal_formatter() {
        for token in tokens() {
            let big = BigDecimal::from_str(&token).unwrap();
            let Some(small) = SmallDecimal::parse(&token) else {
                continue;
            };
            assert_eq!(small.to_big(), big, "{token}");
            for digits in [1, 2, 3, 5, 8, 18] {
                for workaround in [false, true] {
                    assert_eq!(
                        small.scour(workaround, digits).unwrap(),
                        super::super::scour_number(&big, workaround, digits),
                        "{token} at {digits}"
                    );
                }
            }
        }
    }

    #[test]
    fn integer_arithmetic_matches_rounded_decimals() {
        let tokens = tokens();
        for (index, first) in tokens.iter().enumerate() {
            let second = &tokens[(index * 7 + 3) % tokens.len()];
            let (Some(a), Some(b)) = (SmallDecimal::parse(first), SmallDecimal::parse(second))
            else {
                continue;
            };
            let (x, y) = (a.to_big(), b.to_big());
            for (small, big) in [
                (a.add(b), &x + &y),
                (a.sub(b), &x - &y),
                (a.mul(b), &x * &y),
            ] {
                if let Some(small) = small {
                    assert_eq!(small.to_big(), big, "{first} {second}");
                    assert_eq!(small.to_big(), round_context(big), "{first} {second}");
                }
            }
            if !b.is_zero()
                && let Some(small) = a.rem(b)
            {
                assert_eq!(small.to_big(), &x % &y, "{first} {second}");
            }
            if let Some(ordering) = a.compare(b) {
                assert_eq!(ordering, x.cmp(&y), "{first} {second}");
            }
        }
    }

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
