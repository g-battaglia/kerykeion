//! Internal charts metadata implementation.

use super::svg_float;
use super::{ChartPointTag, IndicatorTag};
use crate::foundation::error::{KerykeionError, Result};
use regex::Regex;
use std::sync::LazyLock;

// ---------------------------------------------------------------------------
// SVG metadata passes
// ---------------------------------------------------------------------------

/// Rewrite every `kr:cx` / `kr:cy` attribute from wheel-local to SVG-root user space.
///
/// Port of `ChartDrawer._rebase_glyph_centers` (a classmethod in the source;
/// a free function here so fragment-level checks need no drawer): the
/// `ChartPoint` emitters write glyph centres in their own wheel-local frame
/// at draw time — they cannot know which template will consume the fragment —
/// so each output path normalises them through its known affine map
/// (`value * scale + offset`, `tx` on `cx`, `ty` on `cy`) to honour the
/// documented contract: `kr:cx` / `kr:cy` are in chart SVG root coordinates.
/// The attributes occur only on `ChartPoint` nodes, so a global rewrite is
/// safe (the source applies the same global `kr:(cx|cy)="([^"]+)"` pattern).
///
/// Only double-quoted attributes are rewritten: single-quoted lookalikes pass
/// through untouched, exactly like the source pattern. Rewritten values
/// render through [`svg_num`], the source `{value}` (Python `str(float)`)
/// interpolation.
///
/// Documented adaptation: the source lets `float()` raise `ValueError` on an
/// attribute value that is not numeric (the pinned harness records the exact
/// text); the Rust port leaves such an attribute untouched instead. The
/// divergence is unreachable through the renderers — every `kr:cx`/`kr:cy`
/// they write is numeric — so no render path can observe it; it only shows
/// on hand-fed malformed markup. The identity map (`scale == 1.0`,
/// `tx == 0.0`, `ty == 0.0`) returns the input unchanged without scanning.
///
/// Units: `scale` is a pure ratio; `tx`/`ty` and the attribute values are SVG
/// user-space units of the wheel-local frame.
///
/// ```rust
/// use kerykeion_core::rendering::charts::rebase_glyph_centers;
/// let svg = r#"<g kr:node="ChartPoint" kr:cx="240.0" kr:cy="120.0"/>"#;
/// assert_eq!(
///     rebase_glyph_centers(svg, 1.0, 100.0, 50.0),
///     r#"<g kr:node="ChartPoint" kr:cx="340.0" kr:cy="170.0"/>"#
/// );
/// // Identity map and single-quoted attributes pass through.
/// assert_eq!(rebase_glyph_centers(svg, 1.0, 0.0, 0.0), svg);
/// assert_eq!(
///     rebase_glyph_centers(r#"<g kr:cx='240.0'/>"#, 2.0, 1.0, 1.0),
///     r#"<g kr:cx='240.0'/>"#
/// );
/// ```
pub fn rebase_glyph_centers(svg: &str, scale: f64, tx: f64, ty: f64) -> String {
    if scale == 1.0 && tx == 0.0 && ty == 0.0 {
        return svg.to_owned();
    }
    // Both attribute names share this ASCII prefix. A single forward search
    // skips large glyph definitions once, and avoids rescanning the remainder
    // for an absent axis. ASCII matches always end on UTF-8 string boundaries.
    static CENTER_PREFIX: std::sync::OnceLock<memchr::memmem::Finder<'static>> =
        std::sync::OnceLock::new();
    let finder = CENTER_PREFIX.get_or_init(|| memchr::memmem::Finder::new(b"kr:c"));
    let mut edits = Vec::new();
    let mut position = 0;
    while let Some(found) = finder.find(&svg.as_bytes()[position..]) {
        let after_prefix = position + found + b"kr:c".len();
        position = after_prefix;
        let offset = match svg.as_bytes().get(after_prefix..after_prefix + 3) {
            Some(b"x=\"") => tx,
            Some(b"y=\"") => ty,
            _ => continue,
        };
        let start = after_prefix + 3;
        position = start;
        // An unterminated attribute stays as it is and the scan continues.
        if let Some(length) = svg[start..].find('"') {
            let end = start + length;
            let raw = &svg[start..end];
            if let Ok(value) = raw.parse::<f64>().or_else(|_| raw.trim().parse::<f64>()) {
                edits.push((start..end, svg_float(value * scale + offset)));
            }
            position = end + 1;
        }
    }
    replace_ranges(
        svg,
        edits.iter().map(|(range, text)| (range, text.as_str())),
    )
}

/// Copy a document once, replacing ordered, separate byte ranges.
///
/// The final length is known before the copy, so the document never grows
/// past it and no spare capacity stays with the result.
pub(super) fn replace_ranges<'a>(
    svg: &str,
    edits: impl Iterator<Item = (&'a std::ops::Range<usize>, &'a str)> + Clone,
) -> String {
    let (removed, added) = edits
        .clone()
        .fold((0, 0), |(removed, added), (range, text)| {
            (removed + range.len(), added + text.len())
        });
    let mut output = String::with_capacity(svg.len() - removed + added);
    let mut copied = 0;
    for (range, text) in edits {
        output.push_str(&svg[copied..range.start]);
        output.push_str(text);
        copied = range.end;
    }
    output.push_str(&svg[copied..]);
    output
}

/// Whether a byte can end a `\b` word boundary before a `kr:` attribute name.
///
/// Mirrors the source `\bkr:` patterns: `k` is a word character, so the
/// boundary holds unless the previous byte is ASCII alphanumeric or `_`.
/// The source `\b` is Unicode-aware while this checks ASCII bytes only;
/// renderer-produced markup always ASCII-separates attribute names (spaces,
/// `<`, quotes), so only hand-fed markup with a non-ASCII byte directly
/// before `kr:` could observe the difference.
fn is_word_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

/// Byte ranges of the `<g ...>` open tags carrying `kr:node="ChartPoint"`.
///
/// Port of the source `_CHART_POINT_TAG_RE`
/// (`<g\b(?=[^>]*\bkr:node=(["\'])ChartPoint\1)[^>]*>`): the tag runs from
/// `<g` (with a non-word follower, the `\b`) to the first `>`, and the node
/// marker — either quote style, with a word boundary before `kr` — must sit
/// inside that span. Attribute values in this codebase escape `>` (see
/// [`escape_svg_text`](crate::rendering::charts::escape_svg_text)), so the first-`>` scan matches the source's `[^>]*`
/// exactly on every document the renderers produce.
pub(super) fn chart_point_tag_ranges(svg: &str) -> Vec<(usize, usize)> {
    // These literal needles never depend on chart data or caller settings.
    // Reuse their search preprocessing across tags and render calls.
    static FINDERS: std::sync::OnceLock<[memchr::memmem::Finder<'static>; 3]> =
        std::sync::OnceLock::new();
    let [groups, double_quoted, single_quoted] = FINDERS.get_or_init(|| {
        [
            memchr::memmem::Finder::new(b"<g"),
            memchr::memmem::Finder::new(b"kr:node=\"ChartPoint\""),
            memchr::memmem::Finder::new(b"kr:node='ChartPoint'"),
        ]
    });
    let bytes = svg.as_bytes();
    let mut ranges = Vec::new();
    let mut i = 0;
    while i + 2 <= bytes.len() {
        let Some(found) = groups.find(&bytes[i..]) else {
            break;
        };
        let start = i + found;
        let after = start + 2;
        if after < bytes.len() && is_word_byte(bytes[after]) {
            i = after;
            continue;
        }
        let Some(close) = memchr::memchr(b'>', &bytes[after..]) else {
            break;
        };
        let end = after + close;
        let tag = &bytes[start..=end];
        let marked = [double_quoted, single_quoted].iter().any(|finder| {
            finder
                .find(tag)
                .is_some_and(|pos| pos == 0 || !is_word_byte(tag[pos - 1]))
        });
        if marked {
            ranges.push((start, end + 1));
        }
        i = end + 1;
    }
    ranges
}

/// Value of a `kr:{name}` attribute inside one open tag.
///
/// Port of the source `\bkr:(name)=["\'](.*?)quote` identity patterns: the
/// name needs a word boundary before `kr`, the value runs to the first
/// matching quote (either style, possibly empty). Returns `None` when no
/// well-formed occurrence exists; later occurrences are tried when an
/// earlier one is unterminated, mirroring regex backtracking. On repeated
/// attributes the first well-formed occurrence wins, while the source
/// identity dict keeps the last match instead; the emitters write each
/// attribute once, so only hand-fed markup can observe the difference.
pub(super) fn chart_point_attr(tag: &str, name: &str) -> Option<String> {
    let needle = format!("kr:{name}=");
    let bytes = tag.as_bytes();
    let mut start = 0;
    while let Some(found) = tag[start..].find(&needle) {
        let abs = start + found;
        let boundary = abs == 0 || !is_word_byte(bytes[abs - 1]);
        let after = abs + needle.len();
        if boundary && after < tag.len() && (bytes[after] == b'"' || bytes[after] == b'\'') {
            let quote = bytes[after] as char;
            if let Some(end) = tag[after + 1..].find(quote) {
                return Some(tag[after + 1..after + 1 + end].to_owned());
            }
        }
        start = abs + 1;
    }
    None
}

static POINTS: LazyLock<std::result::Result<Regex, regex::Error>> = LazyLock::new(|| {
    Regex::new(
        r#"<g\s+kr:node=['"]ChartPoint['"](?P<attributes>[^>]*transform=['"]rotate\(-(?P<angle>\d+(?:\.\d+)?)\s+50\.0\s+50\.0\)['"][^>]*)>"#,
    )
});
static INDICATORS: LazyLock<std::result::Result<Regex, regex::Error>> = LazyLock::new(|| {
    Regex::new(
        r#"<g\s+kr:node=['"]Indicator['"](?P<attributes>[^>]*transform=['"]rotate\(-(?P<angle>\d+(?:\.\d+)?)\s+50\.0\s+50\.0\)['"][^>]*)>"#,
    )
});

fn pattern(
    value: &'static LazyLock<std::result::Result<Regex, regex::Error>>,
) -> Result<&'static Regex> {
    value.as_ref().map_err(|error| {
        KerykeionError::InternalError(format!("invalid SVG metadata grammar: {error}"))
    })
}

fn number(value: &str) -> Result<f64> {
    crate::foundation::numbers::number_text::parse_py_float(value).ok_or_else(|| {
        KerykeionError::InvalidConfiguration(format!(
            "could not convert string to float: {}",
            crate::foundation::utilities::python_repr_str(value)
        ))
    })
}

fn optional_number(blob: &str, key: &str) -> Result<Option<f64>> {
    super::dual::metadata_attribute(blob, key)
        .as_deref()
        .map(number)
        .transpose()
}

fn angularities(value: Option<&str>) -> Result<Vec<(String, f64)>> {
    value
        .unwrap_or("")
        .split(' ')
        .filter_map(|token| {
            let (angle, distance) = token.rsplit_once(':')?;
            (!angle.is_empty()).then_some((angle, distance))
        })
        .map(|(angle, distance)| Ok((angle.to_owned(), number(distance)?)))
        .collect()
}

/// Parse point records in document order without retaining an interpreter host.
pub(super) fn points(svg: &str) -> Result<Vec<ChartPointTag>> {
    let mut result = Vec::new();
    for matched in pattern(&POINTS)?.captures_iter(svg) {
        let (Some(blob), Some(angle)) = (matched.name("attributes"), matched.name("angle")) else {
            continue;
        };
        let blob = blob.as_str();
        let Some(slug) = super::dual::metadata_attribute(blob, "slug") else {
            continue;
        };
        let attribute = |name| super::dual::metadata_attribute(blob, name);
        result.push(ChartPointTag {
            slug,
            horoscope: attribute("horoscope").unwrap_or_else(|| "0".to_owned()),
            display_angle: number(angle.as_str())?,
            sign: attribute("sign"),
            sign_position: optional_number(blob, "signposition")?,
            retrograde: attribute("retrograde").as_deref() == Some("true"),
            motion_state: attribute("motionstate"),
            speed: optional_number(blob, "speed")?,
            declination: optional_number(blob, "declination")?,
            out_of_bounds: attribute("oob").as_deref() == Some("true"),
            angularities: angularities(attribute("angularity").as_deref())?,
            stellium: attribute("stellium"),
            magnitude: optional_number(blob, "magnitude")?,
            near_point: attribute("nearpoint"),
            orb: optional_number(blob, "orb")?,
        });
    }
    Ok(result)
}

/// Parse tether records with the same grammar and ordered omission rules.
pub(super) fn indicators(svg: &str) -> Result<Vec<IndicatorTag>> {
    let mut result = Vec::new();
    for matched in pattern(&INDICATORS)?.captures_iter(svg) {
        let (Some(blob), Some(angle)) = (matched.name("attributes"), matched.name("angle")) else {
            continue;
        };
        let Some(slug) = super::dual::metadata_attribute(blob.as_str(), "slug") else {
            continue;
        };
        result.push(IndicatorTag {
            slug,
            horoscope: super::dual::metadata_attribute(blob.as_str(), "horoscope")
                .unwrap_or_else(|| "0".to_owned()),
            true_angle: number(angle.as_str())?,
        });
    }
    Ok(result)
}
