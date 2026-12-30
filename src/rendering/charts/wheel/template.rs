//! Shared template token grammar and checked substitution boundaries.
//!
//! Public token positions and errors count Unicode code points. Native strings
//! use byte spans internally, borrowing UTF-8 text through the same ASCII token
//! grammar. Rendering uses typed numeric inputs; missing or malformed tokens
//! fail through the shared invalid-position policy without a fallback.

use std::ops::Range;

/// One ordered template span, with indices in its scanner's input units.
/// The public [`parts`] scanner uses Unicode code points; the native UTF-8
/// scanner uses byte offsets, with identical token kinds and ordering.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Part {
    /// Original ordinary text, copied without interpreting caller values.
    Literal(Range<usize>),
    /// An escaped `$$`, emitting one literal dollar.
    Dollar,
    /// Named placeholder and its complete original token range.
    Value {
        /// Identifier-only span used by the current mapping lookup.
        name: Range<usize>,
        /// Full original token retained for callers inspecting token spans.
        token: Range<usize>,
    },
    /// Malformed placeholder, classified before frontend error projection.
    Invalid(Range<usize>),
}

/// Tokenize the existing ASCII dollar-placeholder grammar in original order.
///
/// Raw code points are opaque outside ASCII syntax. Braced and bare names
/// share one identifier rule. Invalid tokens are retained as spans so a checked
/// frontend stops on the first invalid span. This performs no value lookup or
/// caller conversion.
pub fn parts(input: &[u32]) -> Vec<Part> {
    parts_in(input, |rest| {
        rest.iter().position(|&unit| unit == u32::from(b'$'))
    })
}

/// Tokenize UTF-8 directly, returning byte ranges into the original string.
///
/// Dollar signs and the identifier grammar are ASCII, so none can occur inside
/// a multibyte UTF-8 code point. Literal boundaries and admitted names therefore
/// always remain valid string boundaries. The native renderer can copy those
/// borrowed spans without allocating a code-point copy of the whole template.
pub(crate) fn utf8_parts(input: &str) -> Vec<Part> {
    parts_in(input.as_bytes(), |rest| memchr::memchr(b'$', rest))
}

/// Scan one grammar over either Unicode code points or UTF-8 bytes.
/// Ranges retain the input's indexing unit; non-ASCII units are opaque text.
/// `next_dollar` finds the first dollar unit of a slice.
fn parts_in<T: Copy + Into<u32>>(
    input: &[T],
    next_dollar: impl Fn(&[T]) -> Option<usize>,
) -> Vec<Part> {
    fn start(c: u32) -> bool {
        c == u32::from(b'_')
            || (u32::from(b'a')..=u32::from(b'z')).contains(&c)
            || (u32::from(b'A')..=u32::from(b'Z')).contains(&c)
    }
    fn continuation(c: u32) -> bool {
        start(c) || (u32::from(b'0')..=u32::from(b'9')).contains(&c)
    }
    let mut result = Vec::new();
    let mut position = 0;
    while position < input.len() {
        if input[position].into() != u32::from(b'$') {
            let beginning = position;
            position =
                next_dollar(&input[position..]).map_or(input.len(), |found| position + found);
            result.push(Part::Literal(beginning..position));
            continue;
        }
        let beginning = position;
        position += 1;
        match input.get(position).copied().map(Into::into) {
            Some(c) if c == u32::from(b'$') => {
                position += 1;
                result.push(Part::Dollar);
            }
            Some(c) if c == u32::from(b'{') => {
                position += 1;
                let name = position;
                while position < input.len() && input[position].into() != u32::from(b'}') {
                    position += 1;
                }
                let name_end = position;
                let closed = position < input.len();
                if closed {
                    position += 1;
                }
                if closed
                    && name < name_end
                    && start(input[name].into())
                    && input[name + 1..name_end]
                        .iter()
                        .copied()
                        .map(Into::into)
                        .all(continuation)
                {
                    result.push(Part::Value {
                        name: name..name_end,
                        token: beginning..position,
                    });
                } else {
                    result.push(Part::Invalid(beginning..position));
                }
            }
            Some(c) if start(c) => {
                let name = position;
                while position < input.len() && continuation(input[position].into()) {
                    position += 1;
                }
                result.push(Part::Value {
                    name: name..position,
                    token: beginning..position,
                });
            }
            _ => result.push(Part::Invalid(beginning..position)),
        }
    }
    result
}

/// Project a typed sector position with left-associative wheel arithmetic.
/// Index units are 30-degree sectors; offset is degrees and radius is SVG pixels.
/// Nonfinite trigonometric inputs retain the ordinary f64 result.
pub(crate) fn coordinate(vertical: bool, index: f64, radius: f64, offset: f64) -> f64 {
    projection(vertical, index, radius, offset).1
}
fn projection(vertical: bool, index: f64, radius: f64, offset: f64) -> (f64, f64) {
    let first = (std::f64::consts::PI / 6.0) * index;
    let second = (std::f64::consts::PI * offset) / 180.0;
    let angle = first + second;
    // Keep Python math's independent scalar calls in optimized x/y consumers.
    // Pairing sin/cos changes a few binary64 results on supported platforms;
    // reuse the same scalar boundaries as aspect lines, without rounding or
    // changing angle construction, arithmetic order or domain checks.
    let trig = if vertical {
        super::aspect_line::scalar_sine(angle)
    } else {
        super::aspect_line::scalar_cosine(angle)
    };
    let unit = if vertical { 1.0 - trig } else { 1.0 + trig };
    (angle, radius * unit)
}

/// Checked projection for consumers that expose scalar arithmetic failures.
/// An infinite trigonometric angle preserves the existing math-domain category.
pub(crate) fn checked_coordinate(
    vertical: bool,
    index: f64,
    radius: f64,
    offset: f64,
) -> Result<f64, crate::rendering::aspect_grids::AspectListError> {
    let (angle, point) = projection(vertical, index, radius, offset);
    if angle.is_infinite() {
        Err(crate::rendering::aspect_grids::AspectListError::Value(
            "math domain error",
        ))
    } else {
        Ok(point)
    }
}

/// Paint one zodiac sector and its glyph using declared numeric pixel kinds.
/// Radii/insets are SVG pixels; cusp is degrees and number is a zodiac index.
/// Computed coordinates retain float spelling while configuration lengths keep
/// their original integral or floating spelling.
pub(crate) fn zodiac_slice(
    c1: crate::rendering::charts::StateNumber,
    dual: bool,
    cusp: f64,
    number: u8,
    radius: crate::rendering::charts::StateNumber,
    style: &str,
    sign: &str,
) -> String {
    use crate::rendering::charts::{StateNumber, svg_num, wheel_x, wheel_y};
    let offset = 360.0 - cusp;
    let inset = if dual { StateNumber::Integer(0) } else { c1 };
    let coordinate = |vertical: bool, index: f64, inset: StateNumber, offset: f64| {
        let ring = radius.subtract(inset).number();
        let wheel = if vertical {
            wheel_y(index, ring, offset)
        } else {
            wheel_x(index, ring, offset)
        };
        svg_num(inset.number() + wheel)
    };
    let index = f64::from(number);
    let center = radius.text();
    let x = coordinate(false, index, inset, offset);
    let y = coordinate(true, index, inset, offset);
    let arc = radius.subtract(inset).text();
    let next_x = coordinate(false, index + 1.0, inset, offset);
    let next_y = coordinate(true, index + 1.0, inset, offset);
    let path = format!(
        "<path d=\"M{center},{center} L{x},{y} A{arc},{arc} 0 0,0 {next_x},{next_y} z\" style=\"{style}\"/>"
    );
    let offset = offset + 15.0;
    let inset = if dual {
        StateNumber::Integer(54)
    } else {
        StateNumber::Integer(18).add(c1)
    };
    let x = coordinate(false, index, inset, offset);
    let y = coordinate(true, index, inset, offset);
    format!(
        "<g kr:node=\"ZodiacSign\" kr:sign=\"{sign}\" kr:signnumber=\"{number}\">{path}<g transform=\"translate(-16,-16)\"><use x=\"{x}\" y=\"{y}\" xlink:href=\"#{sign}\" /></g></g>"
    )
}

/// Shared short-circuit selection of the wheel growth tier.
///
/// Each callback supplies one current primitive/field observation. Auto-size
/// precedes the dual-wheel gate, and height thresholds are read only in order.
/// The selected scale is returned raw; frontend errors propagate unchanged.
pub fn growth_by<V, E>(
    one: impl FnOnce() -> V,
    auto: impl FnOnce() -> Result<bool, E>,
    dual: impl FnOnce() -> Result<bool, E>,
    mut below: impl FnMut(bool) -> Result<bool, E>,
    scale: impl FnOnce(bool) -> Result<V, E>,
) -> Result<V, E> {
    if !auto()? || dual()? {
        return Ok(one());
    }
    if below(false)? {
        return Ok(one());
    }
    if below(true)? {
        scale(false)
    } else {
        scale(true)
    }
}

/// Borrowed presentation fields needed to position a bottom block.
/// Offsets and returned coordinates use SVG pixels; the count includes only
/// filled rows. Input rows and text are owned by the calling renderer.
pub(crate) struct BottomLayout {
    pub natal: bool,
    pub filled: usize,
    pub lunar_disc: bool,
    pub lunar: f64,
    pub bottom: f64,
}

/// Position the moon and bottom-left block using the existing packing constants.
/// Fractional pixels are retained; the public caller performs its final rounding.
pub(crate) fn bottom_layout(input: BottomLayout) -> (f64, f64) {
    use crate::rendering::charts::{
        INFO_ROW_COUNT, INFO_ROW_FIRST_Y, INFO_ROW_LEGACY_LAST_Y, INFO_ROW_STEP,
        MOON_GLYPH_FOOTPRINT, NATAL_BLOCK_DROP, NATAL_MOON_GLYPH_Y,
    };
    let mut lunar = input.lunar;
    let mut bottom = input.bottom;
    if input.natal {
        let blank = INFO_ROW_COUNT as f64 - input.filled as f64;
        bottom = input.bottom + NATAL_BLOCK_DROP;
        lunar = (NATAL_MOON_GLYPH_Y + INFO_ROW_STEP * (blank - 1.0)) + input.bottom;
    } else if input.filled != 0 {
        let last = INFO_ROW_FIRST_Y + INFO_ROW_STEP * (INFO_ROW_COUNT as f64 - 1.0);
        lunar = input.lunar + (last - INFO_ROW_LEGACY_LAST_Y);
        if !input.lunar_disc {
            bottom += MOON_GLYPH_FOOTPRINT;
        }
    }
    (lunar, bottom)
}

/// Apply shared template spans through checked raw frontend value services.
///
/// Lookup/string conversion occurs in token order and stops on its first error.
/// Invalid receives the original dollar's code-point position; a checked
/// frontend raises the actual ValueError there. Values remain raw strings until
/// its final intrinsic join, including live surrogate text. The typed renderer
/// forwards to this same owner and projects checked key/syntax failures.
pub fn substitute_by<V, E>(
    input: &[u32],
    mut literal: impl FnMut(Range<usize>) -> Result<V, E>,
    mut dollar: impl FnMut() -> Result<V, E>,
    mut value: impl FnMut(Range<usize>) -> Result<V, E>,
    mut invalid: impl FnMut(usize) -> Result<V, E>,
) -> Result<Vec<V>, E> {
    let mut output = Vec::new();
    for part in parts(input) {
        output.push(match part {
            Part::Literal(span) => literal(span)?,
            Part::Dollar => dollar()?,
            Part::Value { name, .. } => value(name)?,
            Part::Invalid(span) => invalid(span.start)?,
        });
    }
    Ok(output)
}

/// Select an invalid placeholder's line and column through current primitives.
///
/// The one-based index and already split prefix keep the caller's string type.
/// Empty prefixes use (1, 1); otherwise the previous-lines length is read,
/// subtracted, then the line count is read. Callback errors stop at that stage.
pub fn invalid_location_by<V: Clone, L, E>(
    index: V,
    lines: &L,
    one: V,
    truth: impl FnOnce(&L) -> Result<bool, E>,
    previous_length: impl FnOnce(&L) -> Result<V, E>,
    subtract: impl FnOnce(&V, &V) -> Result<V, E>,
    line_count: impl FnOnce(&L) -> Result<V, E>,
) -> Result<(V, V), E> {
    if !truth(lines)? {
        return Ok((one.clone(), one));
    }
    let previous = previous_length(lines)?;
    let column = subtract(&index, &previous)?;
    Ok((line_count(lines)?, column))
}

/// Native string primitives for the shared invalid-placeholder position policy.
///
/// Input and indices use Unicode code points. The supplied position is a token
/// start inside input, so its successor is in range. Split-lines follows the
/// standard string boundary set, pairing CRLF and retaining boundary lengths.
/// This does not tokenize placeholders or inspect template values.
pub(crate) fn native_invalid_location(input: &[u32], position: usize) -> (usize, usize) {
    let index = position + 1;
    let prefix = &input[..index];
    let mut lengths = Vec::new();
    let mut start = 0;
    let mut end = 0;
    while end < prefix.len() {
        let value = prefix[end];
        end += 1;
        if matches!(value, 0x0a..=0x0d | 0x1c..=0x1e | 0x85 | 0x2028 | 0x2029) {
            if value == 0x0d && prefix.get(end) == Some(&0x0a) {
                end += 1;
            }
            lengths.push(end - start);
            start = end;
        }
    }
    if start < end {
        lengths.push(end - start);
    }
    let result = invalid_location_by::<_, _, std::convert::Infallible>(
        index,
        &lengths,
        1,
        |lines| Ok(!lines.is_empty()),
        |lines| Ok(lines[..lines.len() - 1].iter().sum::<usize>()),
        |index, previous| Ok(index - previous),
        |lines| Ok(lines.len()),
    );
    match result {
        Ok(location) => location,
        Err(never) => match never {},
    }
}

/// Compose title punctuation around already-captured current helper values.
///
/// Field formatting remains lazy and ordered; typed/localized and live titles
/// share these exact separators. Lookup/date/truncation belong to their existing
/// caller services. Unknown shapes return their single name unchanged.
///
/// # Panics
///
/// The caller must supply the selected shape's prepared fields: two for Natal,
/// four for Composite/Synastry, three for Transit/returns/Progression, and one
/// for unknown shapes. This boundary performs no model lookup or preparation.
pub fn title_by<V: Clone, E>(
    kind: &str,
    fields: &[V],
    mut text: impl FnMut(&str) -> V,
    mut format: impl FnMut(&V) -> Result<V, E>,
) -> Result<Vec<V>, E> {
    Ok(match kind {
        "Natal" => vec![format(&fields[0])?, text(" - "), format(&fields[1])?],
        "Composite" | "Synastry" => vec![
            format(&fields[0])?,
            text(": "),
            format(&fields[1])?,
            text(" "),
            format(&fields[2])?,
            text(" "),
            format(&fields[3])?,
        ],
        "Transit" | "DualReturnChart" | "SingleReturnChart" => vec![
            format(&fields[0])?,
            text(" - "),
            format(&fields[1])?,
            text(" "),
            format(&fields[2])?,
        ],
        "Progression" => vec![
            format(&fields[0])?,
            text(": "),
            format(&fields[1])?,
            text(" — "),
            format(&fields[2])?,
        ],
        _ => vec![fields[0].clone()],
    })
}

#[cfg(test)]
mod scalar_projection_tests {
    use super::*;

    #[inline(never)]
    fn expected_sine(radians: f64) -> f64 {
        radians.sin()
    }
    #[inline(never)]
    fn expected_cosine(radians: f64) -> f64 {
        radians.cos()
    }

    #[inline(never)]
    fn paired_projection(radius: f64, offset: f64) -> (f64, f64) {
        (
            coordinate(false, 0.0, radius, offset),
            coordinate(true, 0.0, radius, offset),
        )
    }

    #[test]
    fn optimized_coordinate_pairs_keep_independent_scalar_trig_results() {
        // Synthetic input sweep only: no ephemeris or saved reference vector.
        // Exact bits matter for SVG spelling; this must also run in release.
        for index in -2880..=2880 {
            let offset = f64::from(index) / 4.0;
            let radius = std::hint::black_box(240.0);
            let angle =
                (std::f64::consts::PI / 6.0) * 0.0 + (std::f64::consts::PI * offset) / 180.0;
            let actual = paired_projection(radius, std::hint::black_box(offset));
            let expected = (
                radius * (1.0 + expected_cosine(angle)),
                radius * (1.0 - expected_sine(angle)),
            );
            assert!(
                actual.0.to_bits() == expected.0.to_bits(),
                "independent cosine result changed"
            );
            assert!(
                actual.1.to_bits() == expected.1.to_bits(),
                "independent sine result changed"
            );
        }
    }
}
