//! Internal charts primitives implementation.

use std::borrow::Cow;

use super::wheel::aspect_primitives::ArithmeticError;
use super::{
    ChartType, ElementDistribution, HashMap, INFO_ROW_COUNT, KerykeionError, QualityDistribution,
    Result, Translator, distribute_percentages_to_100, inline_css_variables_in_svg,
    normalize_degree,
};

// ---------------------------------------------------------------------------
// Numeric and text primitives
// ---------------------------------------------------------------------------

/// Render a binary64 value with Python's default float interpolation spelling.
///
/// Finite values use shortest round-trip digits. Magnitudes below `1e-4` or
/// at least `1e16` use scientific notation with an explicit exponent sign and
/// at least two exponent digits. Fixed integral values retain `.0`, including
/// signed zero. Nonfinite values use `nan`, `inf` and `-inf`.
/// This changes only decimal presentation, never coordinate precision.
///
/// ```rust
/// use kerykeion_core::rendering::charts::svg_num;
/// assert_eq!(svg_num(240.0), "240.0");
/// assert_eq!(svg_num(1.25e-5), "1.25e-05");
/// ```
pub fn svg_num(value: f64) -> String {
    crate::foundation::numbers::python_float_repr(value)
}

/// The [`svg_num`] spelling as inline text, for writing straight into markup.
pub(crate) fn svg_float(value: f64) -> crate::foundation::numbers::float_text::FloatText {
    crate::foundation::numbers::float_text::FloatText::new(value)
}

/// Escape a plain-text value for safe embedding in SVG markup.
///
/// Converts `&`, `<`, `>` and both quote characters to XML entities so
/// user-supplied strings (subject names, cities, custom titles) cannot break
/// the SVG structure or inject markup; strips XML-1.0-illegal control
/// characters first; and defuses a literal `var(` token (its `(` becomes
/// `&#40;`, which renders identically) so the optional CSS-variable inliner
/// cannot rewrite a person's name into a theme color value.
///
/// Port of `utils.escape_svg_text`.
///
/// The chart-local strip keeps DEL (`0x7F`): the pin's chart translation
/// table (`charts/utils.py:69`) drops only code points below `0x20` except
/// tab/LF/CR, while the pin's own shared helper (serializer/report paths,
/// `utilities/core.py:65-67`) additionally drops DEL. The shared
/// `strip_illegal_control_chars` is therefore not used here; DEL is
/// XML-1.0-legal, so keeping it preserves both parseability and byte parity.
///
/// ```rust
/// use kerykeion_core::rendering::charts::escape_svg_text;
/// assert_eq!(escape_svg_text("A&B <C>"), "A&amp;B &lt;C&gt;");
/// assert_eq!(escape_svg_text("O'Brian \"Jr\""), "O&apos;Brian &quot;Jr&quot;");
/// assert_eq!(escape_svg_text("a\x01b"), "ab");
/// assert_eq!(escape_svg_text("a\x7fb"), "a\x7fb");
/// assert_eq!(escape_svg_text("var(--x)"), "var&#40;--x)");
/// ```
pub fn escape_svg_text(value: &str) -> String {
    // Names, codes and numbers rarely contain a character that changes.
    let changes =
        |byte: u8| byte < 0x20 || matches!(byte, b'&' | b'<' | b'>' | b'"' | b'\'' | b'(');
    if !value.bytes().any(changes) {
        return value.to_owned();
    }
    let clean: String = value
        .chars()
        .filter(|c| {
            let code = *c as u32;
            code == 0x09 || code == 0x0A || code == 0x0D || code >= 0x20
        })
        .collect();
    let mut out = String::with_capacity(clean.len());
    for ch in clean.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out.replace("var(", "var&#40;")
}

/// Project a wheel position onto its horizontal (x) screen coordinate.
///
/// Each `sign_index` step advances one 30° sector; `offset` rotates the whole
/// wheel. The origin is shifted by `radius` so the value is non-negative
/// (the wheel's left edge sits at x = 0).
///
/// Port of `utils.wheel_x`. Angles in degrees; lengths in the caller's units
/// (classic pixels or modern viewBox units).
///
/// ```rust
/// use kerykeion_core::rendering::charts::wheel_x;
/// assert!((wheel_x(0.0, 240.0, 0.0) - 480.0).abs() < 1e-9);
/// ```
pub fn wheel_x(sign_index: f64, radius: f64, offset: f64) -> f64 {
    super::wheel::template::coordinate(false, sign_index, radius, offset)
}

/// Project a wheel position onto its vertical (y) screen coordinate.
///
/// Mirrors [`wheel_x`] for the vertical axis. The sine term is negated for
/// the SVG convention (y grows downward); the origin is shifted by `radius`
/// so the value is non-negative.
///
/// Port of `utils.wheel_y`.
///
/// ```rust
/// use kerykeion_core::rendering::charts::wheel_y;
/// assert!((wheel_y(0.0, 240.0, 0.0) - 240.0).abs() < 1e-9);
/// ```
pub fn wheel_y(sign_index: f64, radius: f64, offset: f64) -> f64 {
    super::wheel::template::coordinate(true, sign_index, radius, offset)
}

/// Smallest absolute separation between two angles, in `[0, 180]` degrees.
///
/// Wrap-aware: 350° and 10° are 20° apart, not 340°.
///
/// Uses the same operation policy as `utils.degree_difference`, including the
/// checked fmod stage after subtraction and absolute value. NaN propagates;
/// finite inputs can also fail if their subtraction overflows to infinity.
///
/// ```rust
/// use kerykeion_core::rendering::charts::degree_difference;
/// assert_eq!(degree_difference(350.0, 10.0).unwrap(), 20.0);
/// assert_eq!(degree_difference(10.0, 190.0).unwrap(), 180.0);
/// ```
///
/// # Errors
///
/// An infinite absolute difference returns `Value("math domain error")` at the
/// fmod stage. NaN remains a successful NaN result rather than an input refusal.
pub fn degree_difference(a: f64, b: f64) -> std::result::Result<f64, ArithmeticError> {
    let gap = (a - b).abs();
    if gap.is_infinite() {
        return Err(ArithmeticError::Value("math domain error"));
    }
    let gap = gap % 360.0;
    Ok(if 360.0 - gap < gap { 360.0 - gap } else { gap })
}

/// Sum of two angles in degrees, normalized to `[0, 360)`.
///
/// Port of `utils.degree_sum` (which delegates to `normalize_degree`).
///
/// ```rust
/// use kerykeion_core::rendering::charts::degree_sum;
/// assert_eq!(degree_sum(350.0, 20.0), 10.0);
/// ```
pub fn degree_sum(a: f64, b: f64) -> f64 {
    normalize_degree(a + b)
}

/// Combine an hours/minutes/seconds triple into decimal hours.
///
/// Port of `utils.hms_to_decimal_hours`.
///
/// ```rust
/// use kerykeion_core::rendering::charts::hms_to_decimal_hours;
/// assert_eq!(hms_to_decimal_hours(12, 30, 0), 12.5);
/// ```
pub fn hms_to_decimal_hours(hours: i32, minutes: i32, seconds: i32) -> f64 {
    time_components_to_decimal_hours(i64::from(hours), i64::from(minutes), i64::from(seconds))
}

/// Combine integral hours, minutes and seconds without narrowing their i64 domain.
///
/// Components use hours, minutes and seconds respectively. The result is decimal
/// hours with the same left-associative division and addition as the chart API.
#[must_use]
pub fn time_components_to_decimal_hours(hours: i64, minutes: i64, seconds: i64) -> f64 {
    (hours as f64 + minutes as f64 / 60.0) + seconds as f64 / 3600.0
}

/// Express a UTC offset, given as a [`chrono::Duration`], in decimal hours.
///
/// Port of `utils.timedelta_to_decimal_hours`. The source reads the
/// normalized `timedelta` components (`days * 24 + seconds / 3600`, with
/// `seconds` in `0..86400` and sub-second micros dropped); the same shape
/// is reproduced here off whole microseconds with Euclidean division, so
/// negative offsets floor exactly like the source (`-90 min` → `-1.5`,
/// a lone negative microsecond → `-1 / 3600`). A missing offset is the
/// source's `KerykeionException("datetime_offset is None")`, carried here
/// as [`KerykeionError::InvalidDateTime`] holding that sentence verbatim
/// (rendered with the variant's standard prefix).
///
/// ```rust
/// use kerykeion_core::rendering::charts::timedelta_to_decimal_hours;
/// use kerykeion_core::foundation::error::KerykeionError;
/// use chrono::Duration;
/// assert_eq!(timedelta_to_decimal_hours(Some(Duration::hours(2))).unwrap(), 2.0);
/// assert_eq!(timedelta_to_decimal_hours(Some(Duration::minutes(-90))).unwrap(), -1.5);
/// assert_eq!(
///     timedelta_to_decimal_hours(Some(Duration::seconds(1) + Duration::microseconds(999_999))).unwrap(),
///     0.0002777777777777778, // pin `repr`: sub-second micros dropped, `1 / 3600`
/// );
/// assert_eq!(
///     timedelta_to_decimal_hours(Some(Duration::microseconds(-1))).unwrap(),
///     -0.0002777777777787094, // pin `repr`: `days=-1, seconds=86399` floor
/// );
/// assert!(matches!(
///     timedelta_to_decimal_hours(None),
///     Err(KerykeionError::InvalidDateTime(msg)) if msg == "datetime_offset is None",
/// ));
/// ```
pub fn timedelta_to_decimal_hours(offset: Option<chrono::Duration>) -> Result<f64> {
    const MICROS_PER_DAY: i128 = 86_400_000_000;
    let components = offset.map(|offset| {
        let micros = match offset.num_microseconds() {
            Some(micros) => i128::from(micros),
            None => i128::from(offset.num_seconds()) * 1_000_000,
        };
        (
            micros.div_euclid(MICROS_PER_DAY) as i64,
            (micros.rem_euclid(MICROS_PER_DAY) / 1_000_000) as i64,
        )
    });
    offset_components_to_decimal_hours(components)
}

/// Express normalized whole-day and leftover-second offset components in hours.
///
/// Days may be negative; seconds are the nonnegative remainder below one day.
/// Subsecond precision has already been omitted by the duration's normalized
/// representation. A missing offset returns the chart API's explicit error.
///
/// # Errors
/// Returns [`KerykeionError::InvalidDateTime`] when the offset is absent.
pub fn offset_components_to_decimal_hours(offset: Option<(i64, i64)>) -> Result<f64> {
    let (days, seconds) =
        offset.ok_or_else(|| KerykeionError::InvalidDateTime("datetime_offset is None".into()))?;
    Ok(days as f64 * 24.0 + seconds as f64 / 3600.0)
}

/// Convert a decimal degree value to a display string in one of three formats.
/// - `"1"`: `a°` (whole degrees, floored toward negative infinity).
/// - `"2"`: `a°b'` (degrees and minutes).
/// - `"3"` (default): `a°b'c&quot;` (degrees, minutes, seconds; the
///   seconds mark is entity-encoded because the result lands in SVG text
///   nodes where a literal `"` would be rewritten by post-processing).
///
/// Flooring (not truncation) keeps every format inside the sign: `29.9999°`
/// reads `"29°"` / `"29°59'59&quot;"`, never an out-of-sign `"30°"`, and
/// negative inputs never produce malformed `"-5°-30'"` fields.
///
/// Port of `utils.convert_decimal_to_degree_string`.
///
/// ```rust
/// use kerykeion_core::rendering::charts::convert_decimal_to_degree_string;
/// assert_eq!(convert_decimal_to_degree_string(15.9, "1").unwrap(), "15°");
/// assert_eq!(convert_decimal_to_degree_string(15.9, "2").unwrap(), "15°54'");
/// ```
///
/// # Errors
///
/// NaN floors return a value error; infinite floors return an overflow error.
/// Finite floors/divmod use arbitrary integers, preserving binary64 multiplication
/// order and exact decimal integer spelling without a native-width clamp.
pub fn convert_decimal_to_degree_string(
    dec: f64,
    format_type: &str,
) -> std::result::Result<String, super::wheel::aspect_primitives::ArithmeticError> {
    super::wheel::aspect_primitives::degree_text_checked(dec, format_type)
}

/// Clear width in pixels available to a bottom-left info row.
///
/// The rows sit inside the wheel's chord, which narrows going upward, and
/// text rises ~10px above its baseline — so the binding measurement for a
/// row drawn at `y` is the chord at `y - 10`.
///
/// Port of `drawer.info_row_clear_width` (first baseline `452`, step `14`,
/// text x `20`, rise `10`, centre `(340, 290)`, radius `240`).
///
/// ```rust
/// use kerykeion_core::rendering::charts::info_row_clear_width;
/// let top = info_row_clear_width(0, 0.0)?;
/// let bottom = info_row_clear_width(5, 0.0)?;
/// assert!(bottom > top);
/// # Ok::<(), kerykeion_core::rendering::aspect_grids::AspectListError>(())
/// ```
///
/// # Errors
///
/// Finite power overflow returns the source overflow failure before the chord
/// clamp. NaN/infinite operands retain zero-first maximum behavior.
pub fn info_row_clear_width(
    row_index: u8,
    drop: f64,
) -> std::result::Result<f64, super::wheel::aspect_primitives::ArithmeticError> {
    crate::rendering::info_rows::fitting::clear_width(f64::from(row_index), drop)
}

/// Pack single-wheel bottom-left rows downward and derive the block translates.
///
/// Port of the drawer post-renderer layout block (`_create_template_dictionary`,
/// after `self._renderer.render(template_dict)`): every renderer fills all
/// six rows, blanks included, so the rows are packed to the bottom instead —
/// downwards, not upwards, because the rows sit under the wheel's centre and
/// the chord widens as it descends, which makes moving a line down always
/// safe. Empty rows migrate to the top; all six nodes stay in the markup.
///
/// The glyph keeps its 10 px gap below the last *filled* row. On a Natal
/// wheel the block leads with the moon and closes level with the foot of
/// the aspect grid: the block drops [`NATAL_BLOCK_DROP`](super::NATAL_BLOCK_DROP) and the glyph
/// follows the first filled line (`blank_rows - 1` steps below
/// [`NATAL_MOON_GLYPH_Y`](super::NATAL_MOON_GLYPH_Y), riding the canvas offset with the block). On
/// every other single wheel the drift is measured off the legacy last
/// row, and a panel with no disc reclaims [`MOON_GLYPH_FOOTPRINT`](super::MOON_GLYPH_FOOTPRINT) so the
/// block closes where the disc's foot would have been. `offset_lunar_phase`
/// / `offset_bottom_left` are the grown canvas offsets (zero on the fixed
/// single-wheel canvas); the returned pair is
/// `(lunar_phase_translate_y, bottom_left_translate_y)` after the
/// source's `round()` coercion.
///
/// ```rust
/// use kerykeion_core::rendering::charts::pack_single_bottom_block;
/// use kerykeion_core::subjects::chart_data::ChartType;
/// let mut bottom = ["a".to_owned(), String::new(), String::new(),
///     String::new(), String::new(), String::new()];
/// pack_single_bottom_block(ChartType::Composite, &mut bottom, false, 0.0, 0.0);
/// assert_eq!(bottom[5], "a");
/// ```
#[allow(clippy::cast_possible_truncation)]
pub fn pack_single_bottom_block(
    chart_type: ChartType,
    bottom: &mut [String; INFO_ROW_COUNT],
    lunar_disc_present: bool,
    offset_lunar_phase: f64,
    offset_bottom_left: f64,
) -> (i64, i64) {
    let filled: Vec<String> = bottom
        .iter()
        .filter(|row| !row.is_empty())
        .cloned()
        .collect();
    for (index, slot) in (0..INFO_ROW_COUNT).map(|index| {
        (
            index,
            index as i64 - (INFO_ROW_COUNT as i64 - filled.len() as i64),
        )
    }) {
        bottom[index] = if slot >= 0 {
            filled[slot as usize].clone()
        } else {
            String::new()
        };
    }
    let (lunar_phase_y, bottom_left_y) =
        super::wheel::template::bottom_layout(super::wheel::template::BottomLayout {
            natal: chart_type == ChartType::Natal,
            filled: filled.len(),
            lunar_disc: lunar_disc_present,
            lunar: offset_lunar_phase,
            bottom: offset_bottom_left,
        });
    (
        lunar_phase_y.round_ties_even() as i64,
        bottom_left_y.round_ties_even() as i64,
    )
}

/// Substitute `$name` / `${name}` placeholders à la `string.Template`.
///
/// Port of the `Template(raw_template).substitute(...)` steps of the
/// `ChartDrawer` render paths (`kerykeion/charts/drawer.py` at the pin):
/// `$$` is an escaped dollar and placeholder names follow the pin's
/// ASCII identifier grammar (`[_A-Za-z][_A-Za-z0-9]*`, the `(?a:...)`
/// pattern of `string.Template`), matched over Unicode characters so
/// non-ASCII template bytes (e.g. the em-dash in the shipped template
/// comments) and values pass through untouched.
///
/// Values are read in token order. A missing mapping key is retained as a
/// checked key failure and malformed syntax reports its Unicode line/column.
/// The shared token and position policies also serve the live native boundary.
///
/// # Errors
///
/// Returns [`crate::rendering::aspect_grids::AspectListError::TemplateKey`] on the first
/// missing name, or [`crate::rendering::aspect_grids::AspectListError::TemplateInvalid`]
/// on the first malformed token. No visible-token or empty-string fallback runs.
///
/// ```rust
/// use std::collections::HashMap;
/// use kerykeion_core::rendering::charts::substitute_template;
/// let mut values = HashMap::new();
/// values.insert("name".to_owned(), "Rome".to_owned());
/// assert_eq!(substitute_template("Hi $name!", &values).unwrap(), "Hi Rome!");
/// assert_eq!(substitute_template("a — b $name", &values).unwrap(), "a — b Rome");
/// ```
pub fn substitute_template(
    template: &str,
    values: &HashMap<String, String>,
) -> std::result::Result<String, crate::rendering::aspect_grids::AspectListError> {
    use super::wheel::template::{Part, native_invalid_location, utf8_parts};
    use crate::rendering::aspect_grids::AspectListError;
    let parts = utf8_parts(template);
    // Reserve the finished length once: fragments are often larger than the
    // template, and growing would copy the document several times.
    let length = parts.iter().map(|part| match part {
        Part::Literal(span) => span.len(),
        Part::Value { name, .. } => values.get(&template[name.clone()]).map_or(0, String::len),
        Part::Dollar | Part::Invalid(_) => 1,
    });
    let mut output = String::with_capacity(length.sum());
    // The shared scanner admits ASCII placeholders. Copy borrowed UTF-8 spans
    // directly into the final document, including values containing `$` syntax;
    // inserted text is never interpreted as a second template.
    for part in parts {
        match part {
            Part::Literal(span) => output.push_str(&template[span]),
            Part::Dollar => output.push('$'),
            Part::Value { name, .. } => {
                let key = &template[name];
                let value = values
                    .get(key)
                    .ok_or_else(|| AspectListError::TemplateKey(key.to_owned()))?;
                output.push_str(value);
            }
            Part::Invalid(span) => {
                // Error positions are Unicode code points, while the successful
                // path needs only byte spans. Materialize code points solely
                // for this uncommon diagnostic and reuse its existing policy.
                let codes = template.chars().map(u32::from).collect::<Vec<_>>();
                let position = template[..span.start].chars().count();
                let (line, column) = native_invalid_location(&codes, position);
                return Err(AspectListError::TemplateInvalid { line, column });
            }
        }
    }
    Ok(output)
}

/// The source string-based minification fallback as a named step.
///
/// Used by [`apply_svg_post_processing`] after an optimizer error, with a
/// warning describing that error. Double quotes change to single quotes,
/// every whitespace run becomes
/// one space (`re.sub(r"\s+", " ", …)` — Python `\s` is Unicode-aware, as is
/// [`char::is_whitespace`]), `> <` → `><` (`re.sub(r">\s+<", "><", …)` on
/// the already-collapsed text), trimmed (`str.strip()`, likewise
/// Unicode-aware like [`str::trim`]).
///
/// This is a string transformation: it does not parse XML, simplify paths
/// or repair malformed markup. Visible text whitespace collapses too, matching
/// the exception path. Coordinate spellings and metadata attribute values
/// otherwise retain their original characters. The successful optimizer has a
/// separate decimal geometry and DOM pipeline.
///
/// ```rust
/// use kerykeion_core::rendering::charts::fallback_minify_svg;
/// assert_eq!(fallback_minify_svg("<svg>\n  <g>  x  </g>\n</svg>"), "<svg><g> x </g></svg>");
/// ```
pub fn fallback_minify_svg(svg: &str) -> String {
    let quoted = svg.replace('"', "'");
    // `re.sub(r"\s+", " ", …)`: every whitespace run becomes one space.
    let mut collapsed = String::with_capacity(quoted.len());
    let mut in_space = false;
    for ch in quoted.chars() {
        if ch.is_whitespace() {
            if !in_space {
                collapsed.push(' ');
                in_space = true;
            }
        } else {
            collapsed.push(ch);
            in_space = false;
        }
    }
    // Runs are single spaces now, so `re.sub(r">\s+<", "><", …)` is a
    // plain `"> <"` → `"><"` replacement.
    collapsed.replace("> <", "><").trim().to_owned()
}

/// Checked SVG configuration and source-profile optimizer over shared passes.
pub use crate::rendering::svg_minify::{
    NativeSvgResources, RasterIo, SvgMinifyError, SvgOptimizeOptions, SvgOptionValue,
    SvgRasterError, SvgRasterFile, SvgRasterUrl, SvgResourceError, SvgResources, embed_svg_raster,
    optimize_svg, optimize_svg_with_options, optimize_svg_with_resources,
};

/// Inline theme CSS variables and optionally optimize an SVG document.
///
/// With `remove_css_variables`, theme `var(--kerykeion-…)` references resolve
/// inline (see [`inline_css_variables_in_svg`]). Minification applies decimal
/// path, style, group, length and transform optimizations in a fixed order,
/// using five significant digits for rendering coordinates. This can alter
/// coordinate spelling and rounded geometry; astronomical data is untouched.
/// Malformed XML or unsupported optimizer constructs produce a warning and
/// use the exact string fallback. Without minification, only double quotes
/// change to single quotes. The optimizer preserves chart point attributes
/// while removing unused definitions and empty groups, as in the source.
///
/// ```rust
/// use kerykeion_core::rendering::charts::apply_svg_post_processing;
/// assert_eq!(apply_svg_post_processing("<svg  viewBox=\"0 0 1 1\">\n  <g />\n</svg>", false, false), "<svg  viewBox='0 0 1 1'>\n  <g />\n</svg>");
/// // Malformed XML uses the string fallback after a warning.
/// assert_eq!(apply_svg_post_processing("<svg>\n  <g>  x  </svg>", true, false), "<svg><g> x </svg>");
/// ```
pub fn apply_svg_post_processing(svg: &str, minify: bool, remove_css_variables: bool) -> String {
    postprocess_using(svg, minify, remove_css_variables, |text| {
        crate::rendering::svg_minify::optimize_svg_with_options(
            text,
            &SvgOptimizeOptions::default(),
        )
    })
}

/// Apply the same CSS/minify/fallback policy with an actual selected resource
/// provider. Provider failures keep the existing outer warning/string fallback;
/// direct checked optimization retains their original type. No second render
/// or quote-changing intermediate pass occurs.
pub fn apply_svg_post_processing_with_resources<R: SvgResources>(
    svg: &str,
    minify: bool,
    remove_css_variables: bool,
    resources: &mut R,
) -> String
where
    R::Error: std::fmt::Display,
{
    postprocess_using(svg, minify, remove_css_variables, |text| {
        crate::rendering::svg_minify::optimize_svg_with_resources(
            text,
            &SvgOptimizeOptions::default(),
            resources,
        )
    })
}

/// One existing postprocessor policy, parameterized only by its checked native
/// optimizer service. Valid/default output and warning/fallback order are shared.
fn postprocess_using<E: std::fmt::Display>(
    svg: &str,
    minify: bool,
    remove_css_variables: bool,
    optimize: impl FnOnce(&str) -> std::result::Result<String, E>,
) -> String {
    let (output, warning) = postprocess_report(svg, minify, remove_css_variables, optimize);
    if let Some(warning) = warning {
        eprintln!("warning: {warning}");
    }
    output
}

/// Apply the same SVG passes, returning any Kerykeion fallback notice separately.
///
/// Resource IO and fallback selection remain native. Bindings can map the
/// optional message to their normal logging channel after native work ends.
/// The returned SVG is valid output even when optimization selected the
/// existing string fallback; no exception or warning is silently discarded.
pub fn apply_svg_post_processing_with_notices<R: SvgResources>(
    svg: &str,
    minify: bool,
    remove_css_variables: bool,
    resources: &mut R,
) -> (String, Option<String>)
where
    R::Error: std::fmt::Display,
{
    postprocess_report(svg, minify, remove_css_variables, |text| {
        crate::rendering::svg_minify::optimize_svg_with_resources(
            text,
            &SvgOptimizeOptions::default(),
            resources,
        )
    })
}

fn postprocess_report<E: std::fmt::Display>(
    svg: &str,
    minify: bool,
    remove_css_variables: bool,
    optimize: impl FnOnce(&str) -> std::result::Result<String, E>,
) -> (String, Option<String>) {
    let svg = if remove_css_variables {
        Cow::Owned(inline_css_variables_in_svg(svg))
    } else {
        Cow::Borrowed(svg)
    };
    if !minify {
        // One byte replaces another, so the text length and boundaries stay.
        let mut bytes = svg.into_owned().into_bytes();
        for byte in &mut bytes {
            *byte = if *byte == b'"' { b'\'' } else { *byte };
        }
        let quoted = String::from_utf8(bytes).expect("replacing ASCII quotes keeps UTF-8 valid");
        return (quoted, None);
    }
    match optimize(svg.as_ref()) {
        Ok(optimized) => (optimized, None),
        Err(error) => {
            let warning = format!(
                "svg_polish failed on SVG minification, falling back to string-based minification: {error}"
            );
            (fallback_minify_svg(svg.as_ref()), Some(warning))
        }
    }
}

/// Translated element/quality panel strings for a chart wheel.
///
/// Port of the statistics block in `ChartDrawer._create_template_dictionary`:
/// the raw `fire`/`earth`/`air`/`water` (respectively
/// `cardinal`/`fixed`/`mutable`) point totals are shared through
/// [`distribute_percentages_to_100`] in the source tally order
/// (`fire`, `earth`, `air`, `water` / `cardinal`, `fixed`, `mutable`, so
/// remainder ties resolve identically), an all-zero total yields zeros, and
/// each row pairs the translated name with its integer percentage —
/// `"{Elements}:"` for the headers, `"{Fire} {pct}%"` for the rows.
///
/// The returned strings are unescaped plain text: the source escapes them
/// with `escape_svg_text` at the single template-model point (they are
/// members of `_PLAIN_TEXT_TEMPLATE_FIELDS`, so a custom or translated pack
/// containing markup-significant characters cannot break the XML); callers
/// insert them via [`escape_svg_text`]. Transit and Progression wheels never
/// show the panel — the Transit renderer blanks the pre-fill via
/// `_clear_element_quality_strings` (Progression inherits that call through
/// `TransitChartRenderer.setup_info_sections`), so those call sites insert
/// blanks instead of calling this helper.
///
/// Units: inputs are weighted point totals (dimensionless); outputs are
/// display strings with integer percentages summing to exactly 100.
///
/// ```rust
/// use std::collections::HashMap;
/// use kerykeion_core::subjects::chart_data::{ElementDistribution, QualityDistribution};
/// use kerykeion_core::rendering::charts::element_quality_strings;
/// use kerykeion_core::configuration::translations::Translator;
/// let elements = ElementDistribution::from_totals(
///     &[("fire", 1.0), ("earth", 1.0), ("air", 1.0), ("water", 0.0)]
///         .iter().map(|(k, v)| (k.to_string(), *v)).collect::<HashMap<_, _>>(),
/// ).unwrap();
/// let qualities = QualityDistribution::from_totals(
///     &[("cardinal", 4.0), ("fixed", 6.0), ("mutable", 5.0)]
///         .iter().map(|(k, v)| (k.to_string(), *v)).collect::<HashMap<_, _>>(),
/// ).unwrap();
/// let rows = element_quality_strings(&Translator::default(), &elements, &qualities).unwrap();
/// assert_eq!(rows[0], ("elements_string", "Elements:".to_owned()));
/// assert_eq!(rows[1], ("fire_string", "Fire 34%".to_owned()));
/// assert_eq!(rows[6], ("cardinal_string", "Cardinal 27%".to_owned()));
/// ```
/// # Errors
///
/// Positive totals use the checked percentage allocator; nonfinite integer
/// conversions and shares outside i64 fail explicitly. Nonpositive/NaN total
/// tests retain the source zero-panel branch. No chart models are changed.
pub fn element_quality_strings(
    translator: &Translator,
    elements: &ElementDistribution,
    qualities: &QualityDistribution,
) -> Result<[(&'static str, String); 9]> {
    element_quality_strings_from_totals(
        translator,
        [elements.fire, elements.earth, elements.air, elements.water],
        [qualities.cardinal, qualities.fixed, qualities.mutable],
    )
}

/// Run the existing panel allocation and translation on seven supplied totals.
/// Totals remain dimensionless f64 operands in Source order. Stored percentage
/// metadata is neither read nor narrowed; typed and stored charts share the
/// identical allocator, zero-total branch and translated output construction.
///
/// # Errors
/// Propagates the existing checked percentage-allocation error unchanged.
pub(super) fn element_quality_strings_from_totals(
    translator: &Translator,
    elements: [f64; 4],
    qualities: [f64; 3],
) -> Result<[(&'static str, String); 9]> {
    let [fire, earth, air, water] = elements;
    let [cardinal, fixed, mutable] = qualities;
    let total_elements = fire + water + earth + air;
    let element_percentages = if total_elements > 0.0 {
        distribute_percentages_to_100(&[
            ("fire", fire),
            ("earth", earth),
            ("air", air),
            ("water", water),
        ])?
    } else {
        ["fire", "earth", "air", "water"]
            .iter()
            .map(|key| ((*key).to_owned(), 0))
            .collect()
    };
    let total_qualities = cardinal + fixed + mutable;
    let quality_percentages = if total_qualities > 0.0 {
        distribute_percentages_to_100(&[
            ("cardinal", cardinal),
            ("fixed", fixed),
            ("mutable", mutable),
        ])?
    } else {
        ["cardinal", "fixed", "mutable"]
            .iter()
            .map(|key| ((*key).to_owned(), 0))
            .collect()
    };
    let pct = |table: &std::collections::HashMap<String, i64>, key: &str| {
        table.get(key).copied().unwrap_or(0)
    };
    Ok([
        (
            "elements_string",
            format!("{}:", translator.translate("elements", "Elements")),
        ),
        (
            "fire_string",
            format!(
                "{} {}%",
                translator.translate("fire", "Fire"),
                pct(&element_percentages, "fire")
            ),
        ),
        (
            "earth_string",
            format!(
                "{} {}%",
                translator.translate("earth", "Earth"),
                pct(&element_percentages, "earth")
            ),
        ),
        (
            "air_string",
            format!(
                "{} {}%",
                translator.translate("air", "Air"),
                pct(&element_percentages, "air")
            ),
        ),
        (
            "water_string",
            format!(
                "{} {}%",
                translator.translate("water", "Water"),
                pct(&element_percentages, "water")
            ),
        ),
        (
            "qualities_string",
            format!("{}:", translator.translate("qualities", "Qualities")),
        ),
        (
            "cardinal_string",
            format!(
                "{} {}%",
                translator.translate("cardinal", "Cardinal"),
                pct(&quality_percentages, "cardinal")
            ),
        ),
        (
            "fixed_string",
            format!(
                "{} {}%",
                translator.translate("fixed", "Fixed"),
                pct(&quality_percentages, "fixed")
            ),
        ),
        (
            "mutable_string",
            format!(
                "{} {}%",
                translator.translate("mutable", "Mutable"),
                pct(&quality_percentages, "mutable")
            ),
        ),
    ])
}

/// Tight `viewBox` framing the classic wheel inside `wheel_only.xml`.
///
/// Port of `ChartDrawer._wheel_only_viewbox` (`margin: int = 25`): the
/// wheel group sits at `translate(100, 50)` with diameter `2 ·
/// main_radius`, plus `margin` pixels on every side. The corner formats as
/// integers while this explicit `f64` API keeps floating dimensions (`530.0`).
/// Configured drawers retain their integral radius through the typed owner.
///
/// ```rust
/// use kerykeion_core::rendering::charts::{MAIN_RADIUS, wheel_only_viewbox};
/// assert_eq!(wheel_only_viewbox(MAIN_RADIUS, 25), "75 25 530.0 530.0");
/// ```
pub fn wheel_only_viewbox(main_radius: f64, margin: i64) -> String {
    wheel_only_viewbox_with_radius(super::StateNumber::Float(main_radius), margin)
}

/// Preserve integer configuration origins before the shared wheel framing.
pub(super) fn wheel_only_viewbox_with_radius(
    main_radius: super::StateNumber,
    margin: i64,
) -> String {
    super::layout::native_wheel_box(main_radius, margin)
}

// ---------------------------------------------------------------------------
// Classic-wheel fragments
// ---------------------------------------------------------------------------

/// Draw one zodiac sign slice with its symbol on the classic wheel.
///
/// Emits a `<g kr:node="ZodiacSign">` holding the 30° sector path and the
/// sign glyph (`<use xlink:href="#Ari">`, ...), centred 15° into its sector.
/// `offset` rotates the wheel so the seventh-house cusp sits at angle zero;
/// `dropin` insets single-wheel content (`c1`) while dual wheels use fixed
/// insets (`0` for the path, `54` for the glyph).
///
/// Port of `utils.draw_zodiac_slice`. `num` is the sign index (0 = Aries);
/// `glyph_id` is the template symbol id (see [`ZODIAC_SIGN_IDS`](crate::rendering::charts::ZODIAC_SIGN_IDS)).
pub fn draw_zodiac_slice(
    c1: f64,
    is_dual: bool,
    seventh_house_degree_ut: f64,
    num: u8,
    radius: f64,
    style: &str,
    glyph_id: &str,
) -> String {
    zodiac_slice_values(
        super::StateNumber::Float(c1),
        is_dual,
        seventh_house_degree_ut,
        num,
        super::StateNumber::Float(radius),
        style,
        glyph_id,
    )
}

/// Configuration radii retain their integral spelling while trig stays binary64.
pub(super) fn configured_zodiac_slice(
    c1: i64,
    is_dual: bool,
    cusp: f64,
    num: u8,
    radius: i64,
    style: &str,
    glyph_id: &str,
) -> String {
    zodiac_slice_values(
        super::StateNumber::Integer(c1),
        is_dual,
        cusp,
        num,
        super::StateNumber::Integer(radius),
        style,
        glyph_id,
    )
}

/// Preserve typed input pixel kinds at the public fragment boundary.
pub(super) fn supplied_zodiac_slice(
    offset: super::StateNumber,
    dual: bool,
    cusp: f64,
    number: u8,
    radius: super::StateNumber,
    style: &str,
    glyph: &str,
) -> String {
    zodiac_slice_values(offset, dual, cusp, number, radius, style, glyph)
}

fn zodiac_slice_values(
    c1: super::StateNumber,
    is_dual: bool,
    seventh_house_degree_ut: f64,
    num: u8,
    radius: super::StateNumber,
    style: &str,
    glyph_id: &str,
) -> String {
    super::wheel::template::zodiac_slice(
        c1,
        is_dual,
        seventh_house_degree_ut,
        num,
        radius,
        style,
        glyph_id,
    )
}

#[cfg(test)]
mod float_presentation_tests {
    use super::svg_num;

    #[test]
    fn svg_float_spelling_keeps_python_scientific_thresholds_and_signed_zero() {
        for (value, expected) in [
            (0.0, "0.0"),
            (-0.0, "-0.0"),
            (1.25e-5, "1.25e-05"),
            (-1.25e-8, "-1.25e-08"),
            (1e-4, "0.0001"),
            (1e15, "1000000000000000.0"),
            (1e16, "1e+16"),
            (f64::from_bits(1), "5e-324"),
            (f64::INFINITY, "inf"),
            (f64::NEG_INFINITY, "-inf"),
            (f64::NAN, "nan"),
        ] {
            assert_eq!(svg_num(value), expected);
        }
    }
}
