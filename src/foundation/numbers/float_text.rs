//! Decimal text of binary64 values without a heap allocation per number.
//!
//! Documents hold thousands of coordinates, so both spellings used there have
//! an exact fast path: the shortest round-trip text and the fixed-precision
//! text. Every value outside a fast path uses the standard formatter, and the
//! fast paths emit exactly the characters the standard formatter would.

use std::fmt::{self, Write};

/// Longest text: sign, 17 digits, point, and `e-308`, with room to spare.
const CAPACITY: usize = 32;

/// Shortest round-trip text of one value, stored inline.
///
/// The spelling is the one documented by [`super::python_float_repr`].
#[derive(Clone, Copy)]
pub(crate) struct FloatText {
    bytes: [u8; CAPACITY],
    length: usize,
}

impl FloatText {
    pub(crate) fn new(value: f64) -> Self {
        let mut text = Self {
            bytes: [0; CAPACITY],
            length: 0,
        };
        let magnitude = value.abs();
        if !value.is_finite() {
            text.push(if value.is_nan() {
                "nan"
            } else if value > 0.0 {
                "inf"
            } else {
                "-inf"
            });
        } else if magnitude < 1e16 && value.trunc() == value {
            text.push_integral(value);
        } else if (1e-4..1e16).contains(&magnitude) {
            if !text.push_shortest(value) {
                text.length = 0;
                write!(text, "{value}").expect("binary64 text fits the buffer");
            }
        } else {
            text.push_scientific(value);
        }
        text
    }

    pub(crate) fn as_str(&self) -> &str {
        std::str::from_utf8(&self.bytes[..self.length]).expect("number text is ASCII")
    }

    fn push(&mut self, part: &str) {
        let end = self.length + part.len();
        self.bytes[self.length..end].copy_from_slice(part.as_bytes());
        self.length = end;
    }

    /// Append an integral value below `1e16`, keeping the sign of zero.
    fn push_integral(&mut self, value: f64) {
        let mut digits = [0_u8; 20];
        let start = write_digits(value.abs() as u64, &mut digits);
        if value.is_sign_negative() {
            self.push("-");
        }
        self.push(std::str::from_utf8(&digits[start..]).expect("ASCII digits"));
        self.push(".0");
    }

    /// Append the shortest text, or report that the choice may be ambiguous.
    ///
    /// Both writers return the shortest decimal that reads back as `value` and
    /// prefer the closest one. They can differ only when two candidates are
    /// equally close. That takes at least 16 digits, because shorter decimals
    /// are spaced more widely than one binary64 interval, and a value that is
    /// a half-way point: a multiple of `2^-22` for magnitudes from `1e-4`.
    fn push_shortest(&mut self, value: f64) -> bool {
        let mut remaining = &mut self.bytes[..];
        if serde_json::to_writer(&mut remaining, &value).is_err() {
            return false;
        }
        self.length = CAPACITY - remaining.len();
        // At most a sign, a point and four leading zeros are not significant.
        let maybe_long = self.length >= 16;
        let scaled = value * 4_194_304.0;
        !(maybe_long && scaled.trunc() == scaled)
    }

    fn push_scientific(&mut self, value: f64) {
        write!(self, "{value:e}").expect("binary64 text fits the buffer");
        let split = self
            .as_str()
            .rfind('e')
            .expect("scientific text has an exponent");
        let exponent: i32 = self.as_str()[split + 1..]
            .parse()
            .expect("binary64 decimal exponent");
        self.length = split;
        write!(self, "e{exponent:+03}").expect("binary64 text fits the buffer");
    }
}

impl Write for FloatText {
    fn write_str(&mut self, part: &str) -> fmt::Result {
        if self.length + part.len() > CAPACITY {
            return Err(fmt::Error);
        }
        self.push(part);
        Ok(())
    }
}

impl fmt::Display for FloatText {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.pad(self.as_str())
    }
}

/// A value printed with an explicit precision, as in `{value:.6}`.
///
/// The text is identical to formatting the `f64` itself with the same format
/// specification.
#[derive(Clone, Copy)]
pub(crate) struct Fixed(pub(crate) f64);

impl Fixed {
    /// The text `format!("{value:.decimals$}")` gives, in one allocation.
    pub(crate) fn with_decimals(self, decimals: usize) -> String {
        format!("{self:.decimals$}")
    }
}

/// Powers of ten for the precisions with an exact integer path.
const POWERS_OF_TEN: [u64; 11] = [
    1,
    10,
    100,
    1_000,
    10_000,
    100_000,
    1_000_000,
    10_000_000,
    100_000_000,
    1_000_000_000,
    10_000_000_000,
];

impl fmt::Display for Fixed {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let plain = formatter.width().is_none()
            && !formatter.sign_plus()
            && !formatter.sign_aware_zero_pad();
        if let Some(precision @ 1..=10) = formatter.precision()
            && plain
            && self.0.abs() < 1e6
        {
            let mut buffer = [0_u8; 24];
            let start = write_fixed(self.0, precision, &mut buffer);
            formatter.write_str(std::str::from_utf8(&buffer[start..]).expect("ASCII digits"))
        } else {
            fmt::Display::fmt(&self.0, formatter)
        }
    }
}

/// Write `value` with `precision` decimals at the end of `buffer`.
///
/// The value is `significand / 2^shift` exactly, so scaling the integer
/// significand by a power of ten and rounding the shifted-out bits half to
/// even gives the correctly rounded decimal without an approximation.
fn write_fixed(value: f64, precision: usize, buffer: &mut [u8; 24]) -> usize {
    let bits = value.to_bits();
    let exponent = ((bits >> 52) & 0x7ff) as i32;
    let fraction = bits & ((1 << 52) - 1);
    let (significand, shift) = if exponent == 0 {
        (fraction, 1074)
    } else {
        (fraction | (1 << 52), 1075 - exponent)
    };
    let scaled = u128::from(significand) * u128::from(POWERS_OF_TEN[precision]);
    // Below 1e6 the shift is at least 33. The scaled significand has at most
    // 87 bits, so from a shift of 89 the value is below half of the last digit.
    let units = if shift >= 89 {
        0
    } else {
        let quotient = (scaled >> shift) as u64;
        let remainder = scaled & ((1_u128 << shift) - 1);
        let half = 1_u128 << (shift - 1);
        quotient + u64::from(remainder > half || (remainder == half && quotient & 1 == 1))
    };
    let power = POWERS_OF_TEN[precision];
    let mut decimals = units % power;
    let mut start = buffer.len();
    for _ in 0..precision {
        start -= 1;
        buffer[start] = b'0' + (decimals % 10) as u8;
        decimals /= 10;
    }
    start -= 1;
    buffer[start] = b'.';
    start = write_digits(units / power, &mut buffer[..start]);
    if value.is_sign_negative() {
        start -= 1;
        buffer[start] = b'-';
    }
    start
}

/// Write an integer at the end of `buffer` and return its first position.
fn write_digits(mut value: u64, buffer: &mut [u8]) -> usize {
    let mut start = buffer.len();
    loop {
        start -= 1;
        buffer[start] = b'0' + (value % 10) as u8;
        value /= 10;
        if value == 0 {
            return start;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Fixed, FloatText};

    /// The standard-formatter spelling that the inline text must reproduce.
    fn reference(value: f64) -> String {
        let magnitude = value.abs();
        if value.is_nan() {
            "nan".to_owned()
        } else if value.is_infinite() {
            format!("{value}")
        } else if magnitude != 0.0 && !(1e-4..1e16).contains(&magnitude) {
            let scientific = format!("{value:e}");
            let (digits, exponent) = scientific.split_once('e').unwrap();
            format!("{digits}e{:+03}", exponent.parse::<i32>().unwrap())
        } else if value.fract() == 0.0 {
            format!("{value:.1}")
        } else {
            format!("{value}")
        }
    }

    fn check(value: f64) {
        for value in [value, -value] {
            assert_eq!(FloatText::new(value).as_str(), reference(value));
            let fixed = Fixed(value);
            assert_eq!(format!("{fixed:.1}"), format!("{value:.1}"));
            assert_eq!(format!("{fixed:.2}"), format!("{value:.2}"));
            assert_eq!(format!("{fixed:.3}"), format!("{value:.3}"));
            assert_eq!(format!("{fixed:.4}"), format!("{value:.4}"));
            assert_eq!(format!("{fixed:.6}"), format!("{value:.6}"));
            assert_eq!(format!("{fixed:.10}"), format!("{value:.10}"));
        }
    }

    #[test]
    fn edge_values_match_the_standard_formatter() {
        for value in [
            0.0,
            f64::NAN,
            f64::INFINITY,
            f64::MAX,
            f64::MIN_POSITIVE,
            f64::from_bits(1),
            0.5,
            0.05,
            0.25,
            0.125,
            9.995,
            999_999.999_999_999_9,
            1e6,
            1e15,
            1e16,
            1e-4,
            1e-5,
        ] {
            check(value);
            if value.is_finite() {
                check(value.next_up());
                check(value.next_down());
            }
        }
        let value = Fixed(-1.25);
        assert_eq!(
            format!("{value}|{value:+.1}|{value:8.1}"),
            "-1.25|-1.2|    -1.2"
        );
    }

    #[test]
    fn generated_values_match_the_standard_formatter() {
        let mut state = 0x9e37_79b9_7f4a_7c15_u64;
        let mut next = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        for _ in 0..60_000 {
            let random = next();
            // Any bit pattern, then the magnitudes documents really contain.
            check(f64::from_bits(random));
            let unit = (random >> 11) as f64 / (1_u64 << 53) as f64;
            check(unit * 480.0);
            check(unit);
            // Dyadic values cover exact half-way points of both spellings.
            let scale = f64::from((next() % 40) as u32);
            check((random >> 11) as f64 / scale.exp2());
            check((random >> 40) as f64 / scale.exp2());
            check((random >> 11) as f64 * scale.exp2() / 1e6);
        }
    }
}
