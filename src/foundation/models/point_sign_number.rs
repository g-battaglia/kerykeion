//! Sign-number literal admission for the canonical point declaration.
//! Integers, booleans and equal integral floats produce the existing u8 value;
//! no decimal-string coercion, angle normalization or alternate sign table exists.
use crate::foundation::enums::Sign;
use serde::de::{self, Unexpected, Visitor};
use std::fmt;

/// Read the existing twelve-value literal without broad plain-int conversion.
/// Required/null/malformed values retain Serde failures. The sign vocabulary
/// owns the domain; accepted values are canonical numeric indices, not booleans
/// or floating-point storage. No IO or caller-controlled conversion is invoked.
pub(crate) fn deserialize<'de, D: serde::Deserializer<'de>>(input: D) -> Result<u8, D::Error> {
    input.deserialize_any(SignNumber)
}

/// Raw scalar visitor with the original sign table as its sole value authority.
struct SignNumber;
impl<'de> Visitor<'de> for SignNumber {
    type Value = u8;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a sign-number literal from 0 through 11")
    }

    fn visit_u64<E: de::Error>(self, value: u64) -> Result<u8, E> {
        usize::try_from(value)
            .ok()
            .and_then(|index| Sign::ORDERED.get(index))
            .map(|sign| sign.number())
            .ok_or_else(|| E::invalid_value(Unexpected::Unsigned(value), &self))
    }

    fn visit_i64<E: de::Error>(self, value: i64) -> Result<u8, E> {
        match u64::try_from(value) {
            Ok(value) => self.visit_u64(value),
            Err(_) => Err(E::invalid_value(Unexpected::Signed(value), &self)),
        }
    }

    fn visit_f64<E: de::Error>(self, value: f64) -> Result<u8, E> {
        Sign::ORDERED
            .iter()
            .find(|sign| f64::from(sign.number()) == value)
            .map(|sign| sign.number())
            .ok_or_else(|| E::invalid_value(Unexpected::Float(value), &self))
    }

    fn visit_bool<E: de::Error>(self, value: bool) -> Result<u8, E> {
        self.visit_u64(u64::from(value))
    }
}
