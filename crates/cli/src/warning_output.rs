//! Warning traversal, first-occurrence selection and presentation policy.
//!
//! The borrowed protocol retains caller models and getter order. Adapters own
//! container iteration, hashing, identity, text conversion and output streams;
//! this service owns every traversal and formatting decision. No astronomy runs.

/// Select the presentation for one warning.
#[derive(Clone, Copy, Debug)]
enum Helper {
    Ephemeris,
    Polar,
}

/// Text operations used while formatting a warning.
trait Presentation {
    /// Borrowed/owned value used for text and warning fields.
    type Value: Clone;
    /// Adapter formatting/conversion error.
    type Error;
    /// Construct a text value.
    fn text(&self, value: &str) -> Self::Value;
    /// Apply truth-value conversion.
    fn truth(&self, value: &Self::Value) -> Result<bool, Self::Error>;
    /// Interpolate an object with the interpreter's default format protocol.
    fn format(&self, value: &Self::Value) -> Result<String, Self::Error>;
    /// Convert using the defining str builtin (empty-warning fallback).
    fn string(&self, value: &Self::Value) -> Result<Self::Value, Self::Error>;
    /// Join raw values with spaces, preserving non-string errors.
    fn join(&self, values: Vec<Self::Value>) -> Result<Self::Value, Self::Error>;
}

/// Present already-read fields without another getter or warning snapshot.
///
/// Ephemeris fields are code/point/message; polar fields message/strategy/used.
/// Raw truth, format and join protocols remain adapter operations.
fn present<A: Presentation>(
    access: &A,
    helper: Helper,
    warning: &A::Value,
    fields: &[A::Value],
) -> Result<A::Value, A::Error> {
    if matches!(helper, Helper::Ephemeris) {
        let code = if access.truth(&fields[0])? {
            access.text(&format!("[{}]", access.format(&fields[0])?))
        } else {
            access.text("")
        };
        let point = if access.truth(&fields[1])? {
            fields[1].clone()
        } else {
            access.text("")
        };
        let message = if access.truth(&fields[2])? {
            fields[2].clone()
        } else {
            access.text("")
        };
        let mut parts = Vec::new();
        for part in [code, point, message] {
            if access.truth(&part)? {
                parts.push(part);
            }
        }
        let text = access.join(parts)?;
        if access.truth(&text)? {
            Ok(text)
        } else {
            access.string(warning)
        }
    } else {
        let mut head = if access.truth(&fields[1])? {
            format!("house fallback ({})", access.format(&fields[1])?)
        } else {
            "house fallback".to_owned()
        };
        if access.truth(&fields[2])? {
            head.push_str(&format!(" → {}", access.format(&fields[2])?));
        }
        if access.truth(&fields[0])? {
            head.push_str(&format!(": {}", access.format(&fields[0])?));
        }
        Ok(access.text(&head))
    }
}

/// Format already-owned warning strings with the same borrowed presentation rule.
///
/// Native subjects have string fields, so no object conversion is required. An
/// absent warning falls back to its adapter representation; no astronomy runs.
pub fn ephemeris_text(code: &str, point: &str, message: &str, empty: &str) -> String {
    let result = present(
        &OwnedText,
        Helper::Ephemeris,
        &empty.to_owned(),
        &[code.to_owned(), point.to_owned(), message.to_owned()],
    );
    match result {
        Ok(text) => text,
        Err(error) => match error {},
    }
}

/// Format owned polar fallback strings in the public CLI spelling.
pub fn polar_text(strategy: &str, used: &str, message: &str) -> String {
    let result = present(
        &OwnedText,
        Helper::Polar,
        &String::new(),
        &[message.to_owned(), strategy.to_owned(), used.to_owned()],
    );
    match result {
        Ok(text) => text,
        Err(error) => match error {},
    }
}

/// Infallible text operations over the native model's already-owned strings.
struct OwnedText;
impl Presentation for OwnedText {
    type Value = String;
    type Error = std::convert::Infallible;
    fn text(&self, value: &str) -> String {
        value.to_owned()
    }
    fn truth(&self, value: &String) -> Result<bool, Self::Error> {
        Ok(!value.is_empty())
    }
    fn format(&self, value: &String) -> Result<String, Self::Error> {
        Ok(value.clone())
    }
    fn string(&self, value: &String) -> Result<String, Self::Error> {
        Ok(value.clone())
    }
    fn join(&self, values: Vec<String>) -> Result<String, Self::Error> {
        Ok(values.join(" "))
    }
}

/// Output for Kerykeion-owned configuration warnings in a native invocation.
/// The caller owns the stream. Runtime warning filters and registries are not
/// part of this protocol; each warning is delivered once at its policy stage.
pub trait WarningOutput {
    /// Write an already formatted warning, retaining actual output failures.
    fn emit(&self, message: &str) -> Result<(), kerykeion_core::KerykeionError>;
}
impl<F: Fn(&str) -> Result<(), kerykeion_core::KerykeionError>> WarningOutput for F {
    fn emit(&self, message: &str) -> Result<(), kerykeion_core::KerykeionError> {
        self(message)
    }
}
