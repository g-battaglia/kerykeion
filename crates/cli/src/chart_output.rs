//! Canonical chart and model output encoders.

/// Number of spaces per indentation level in CLI JSON.
pub const JSON_INDENT: usize = 2;

/// Serialize a borrowed public model to compact UTF-8 JSON.
///
/// The encoder preserves model field order and uses the shared Python spelling
/// for finite `f64` values, including signed zero and exponent formatting.
///
/// # Errors
///
/// Returns the model's Serde serialization error.
#[cfg(test)]
pub fn compact_model_json<T: serde::Serialize>(value: &T) -> Result<Vec<u8>, serde_json::Error> {
    let mut bytes = Vec::new();
    let formatter = PythonFormatter(serde_json::ser::CompactFormatter);
    value.serialize(&mut serde_json::Serializer::with_formatter(
        &mut bytes, formatter,
    ))?;
    Ok(bytes)
}

/// Borrow a calculated chart for its ordered public model representation.
/// Public model fields retain their declaration order and JSON nulls. Each
/// chart shape retains its existing policy for optional return sidecars.
/// The caller chooses the encoder and whether to add a response envelope.
pub struct ChartModelJson<'a>(pub &'a kerykeion_core::ChartData);

impl serde::Serialize for ChartModelJson<'_> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use crate::output::subject_json::{
            CanonicalDualChartDataJson, CanonicalSingleChartDataJson, DualChartDataJson,
            SingleChartDataJson,
        };
        use kerykeion_core::ChartData;
        match self.0 {
            ChartData::Single(chart) => SingleChartDataJson(chart).serialize(serializer),
            ChartData::Dual(chart) => DualChartDataJson(chart).serialize(serializer),
            ChartData::CanonicalSingle(chart) => {
                CanonicalSingleChartDataJson(chart).serialize(serializer)
            }
            ChartData::CanonicalDual(chart) => {
                CanonicalDualChartDataJson(chart).serialize(serializer)
            }
        }
    }
}

/// Delegate JSON layout to Serde while retaining Python exponent spelling.
/// Existing shortest digits select scientific notation outside decimal exponent
/// -4..16, with an explicit sign and at least two exponent digits. No numeric
/// recomputation or precision rounding occurs; other primitive tokens are retained.
struct PythonFormatter<F>(F);

impl<F: serde_json::ser::Formatter> serde_json::ser::Formatter for PythonFormatter<F> {
    fn write_f64<W: ?Sized + std::io::Write>(
        &mut self,
        writer: &mut W,
        value: f64,
    ) -> std::io::Result<()> {
        // Ordinary magnitudes already have their final fixed spelling.
        if value == 0.0 || (1e-4..1e16).contains(&value.abs()) {
            let mut buffer = [0_u8; 40];
            let mut remaining = &mut buffer[..];
            self.0.write_f64(&mut remaining, value)?;
            let length = 40 - remaining.len();
            let text = &buffer[..length];
            if !text.contains(&b'e') {
                return writer.write_all(text);
            }
        }
        let mut bytes = Vec::new();
        self.0.write_f64(&mut bytes, value)?;
        if value != 0.0 && value.is_finite() && !bytes.contains(&b'e') {
            let negative = bytes.first() == Some(&b'-');
            let magnitude = &bytes[usize::from(negative)..];
            let point = magnitude
                .iter()
                .position(|byte| *byte == b'.')
                .unwrap_or(magnitude.len());
            let digits: Vec<u8> = magnitude
                .iter()
                .copied()
                .filter(|byte| *byte != b'.')
                .collect();
            if let Some(first) = digits.iter().position(|byte| *byte != b'0') {
                let exponent = point as i32 - first as i32 - 1;
                if !(-4..16).contains(&exponent) {
                    let last = digits
                        .iter()
                        .rposition(|byte| *byte != b'0')
                        .unwrap_or(first);
                    let significant = &digits[first..=last];
                    let mut scientific = Vec::new();
                    if negative {
                        scientific.push(b'-');
                    }
                    scientific.push(significant[0]);
                    if significant.len() > 1 {
                        scientific.push(b'.');
                        scientific.extend_from_slice(&significant[1..]);
                    }
                    scientific.extend_from_slice(format!("e{exponent:+03}").as_bytes());
                    bytes = scientific;
                }
            }
        }
        if let Some(exponent) = bytes.iter().position(|byte| *byte == b'e') {
            let digits = exponent
                + 1
                + usize::from(matches!(bytes.get(exponent + 1), Some(b'+') | Some(b'-')));
            if bytes.len() == digits + 1 {
                bytes.insert(digits, b'0');
            }
        }
        writer.write_all(&bytes)
    }
    fn write_f32<W: ?Sized + std::io::Write>(
        &mut self,
        writer: &mut W,
        value: f32,
    ) -> std::io::Result<()> {
        self.0.write_f32(writer, value)
    }
    fn begin_array<W: ?Sized + std::io::Write>(&mut self, writer: &mut W) -> std::io::Result<()> {
        self.0.begin_array(writer)
    }
    fn end_array<W: ?Sized + std::io::Write>(&mut self, writer: &mut W) -> std::io::Result<()> {
        self.0.end_array(writer)
    }
    fn begin_array_value<W: ?Sized + std::io::Write>(
        &mut self,
        writer: &mut W,
        first: bool,
    ) -> std::io::Result<()> {
        self.0.begin_array_value(writer, first)
    }
    fn end_array_value<W: ?Sized + std::io::Write>(
        &mut self,
        writer: &mut W,
    ) -> std::io::Result<()> {
        self.0.end_array_value(writer)
    }
    fn begin_object<W: ?Sized + std::io::Write>(&mut self, writer: &mut W) -> std::io::Result<()> {
        self.0.begin_object(writer)
    }
    fn end_object<W: ?Sized + std::io::Write>(&mut self, writer: &mut W) -> std::io::Result<()> {
        self.0.end_object(writer)
    }
    fn begin_object_key<W: ?Sized + std::io::Write>(
        &mut self,
        writer: &mut W,
        first: bool,
    ) -> std::io::Result<()> {
        self.0.begin_object_key(writer, first)
    }
    fn begin_object_value<W: ?Sized + std::io::Write>(
        &mut self,
        writer: &mut W,
    ) -> std::io::Result<()> {
        self.0.begin_object_value(writer)
    }
    fn end_object_value<W: ?Sized + std::io::Write>(
        &mut self,
        writer: &mut W,
    ) -> std::io::Result<()> {
        self.0.end_object_value(writer)
    }
}

/// Encode a typed JSON payload with the existing pretty serializer and ASCII policy.
/// Serde already escapes JSON syntax/control bytes; remaining DEL/non-ASCII
/// scalars occur only in quoted strings and use the shared Python string escape
/// owner. Preserve record/map order, numeric tokens and writer errors. This
/// does not parse encoded text or replace unsupported/non-finite input values.
pub(crate) fn typed_ascii_json<T: serde::Serialize>(
    value: &T,
) -> Result<String, serde_json::Error> {
    let mut bytes = Vec::new();
    let indentation = vec![b' '; JSON_INDENT];
    let formatter = PythonFormatter(serde_json::ser::PrettyFormatter::with_indent(&indentation));
    value.serialize(&mut serde_json::Serializer::with_formatter(
        &mut bytes, formatter,
    ))?;
    let text = String::from_utf8(bytes).map_err(serde::ser::Error::custom)?;
    Ok(ascii_escaped(text))
}

/// Escape DEL and non-ASCII scalars, reusing the text when it has none.
fn ascii_escaped(text: String) -> String {
    let needs_escape = |byte: u8| !byte.is_ascii() || byte == 0x7f;
    if !text.bytes().any(needs_escape) {
        return text;
    }
    let mut output = String::with_capacity(text.len());
    for character in text.chars() {
        if character.is_ascii() && character != '\u{7f}' {
            output.push(character);
        } else {
            let escaped = crate::cmd_techniques::py_json_escape(&character.to_string());
            output.push_str(&escaped[1..escaped.len() - 1]);
        }
    }
    output
}

/// Render one selected typed JSON payload with Source presentation defaults.
///
/// Borrow the original serialized model so declaration and mapping iteration
/// order survive. An envelope samples the existing provenance/warning owner
/// before payload serialization, as the Source dictionary expression does.
/// The existing encoder supplies two-space indentation, ASCII escaping and
/// numeric spelling; this stage adds only the command's final newline.
///
/// Bootstrap errors escape before envelope metadata; serializer errors retain
/// their original separate projection. Already projected
/// JSON maps keep their existing order; this function cannot recover order
/// discarded by an earlier projection or invoke Python extension callbacks.
pub(crate) fn typed_json_output<T: serde::Serialize>(
    value: &T,
    envelope: bool,
    warnings: &[String],
) -> Result<String, crate::profiles::EnvelopeError> {
    if envelope {
        crate::profiles::typed_envelope(value, warnings)
    } else {
        typed_ascii_json(value)
            .map(crate::ensure_trailing_newline)
            .map_err(crate::profiles::EnvelopeError::Serialization)
    }
}

#[cfg(test)]
mod tests {
    use super::{ascii_escaped, compact_model_json};

    #[test]
    fn ordinary_numbers_keep_the_general_spelling() {
        for (value, expected) in [
            (0.0, "0.0"),
            (-0.0, "-0.0"),
            (1.0, "1.0"),
            (-123.456, "-123.456"),
            (1e-4, "0.0001"),
            (0.00012345678901234567, "0.00012345678901234567"),
            (9.999e-5, "9.999e-05"),
            (123_456_789_012_345.6, "123456789012345.6"),
            (9_999_999_999_999_998.0, "9999999999999998.0"),
            (1e16, "1e+16"),
            (-2.5e-7, "-2.5e-07"),
        ] {
            assert_eq!(compact_model_json(&value).unwrap(), expected.as_bytes());
        }
    }

    #[test]
    fn only_text_beyond_printable_ascii_is_escaped() {
        assert_eq!(ascii_escaped("plain".to_owned()), "plain");
        assert_eq!(
            ascii_escaped("a\u{7f}é☽".to_owned()),
            "a\\u007f\\u00e9\\u263d"
        );
    }
}
