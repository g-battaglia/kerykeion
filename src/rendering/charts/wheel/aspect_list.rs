//! Typed aspect-list bucketing, signed pixel layout and row painting.
//!
//! The first ten columns use the configured capacity. Later columns share a
//! baseline and the height-limited capacity; no aspect or setting is reordered.

use crate::analysis::aspects::Aspect;
use crate::rendering::aspect_grids::{
    AspectListError as Error, AspectSettings, SuppliedAspectListLayout,
};
use std::fmt::Write;

fn add(a: i64, b: i64) -> Result<i64, Error> {
    a.checked_add(b)
        .ok_or(Error::Overflow("integer addition exceeds native capacity"))
}
fn subtract(a: i64, b: i64) -> Result<i64, Error> {
    a.checked_sub(b).ok_or(Error::Overflow(
        "integer subtraction exceeds native capacity",
    ))
}
fn multiply(a: i64, b: i64) -> Result<i64, Error> {
    a.checked_mul(b).ok_or(Error::Overflow(
        "integer multiplication exceeds native capacity",
    ))
}
fn count(value: usize) -> Result<i64, Error> {
    i64::try_from(value).map_err(|_| Error::Overflow("list length exceeds native capacity"))
}
fn integer(value: f64) -> Result<i64, Error> {
    if value.is_nan() {
        return Err(Error::Value("cannot convert float NaN to integer"));
    }
    if value.is_infinite() {
        return Err(Error::Overflow("cannot convert float infinity to integer"));
    }
    if value < i64::MIN as f64 || value >= -(i64::MIN as f64) {
        return Err(Error::Overflow("integer exceeds native signed capacity"));
    }
    Ok(value as i64)
}
/// Compare a measured height with an exact integral stride without rounding it.
fn height_below_line(height: f64, line: i64) -> bool {
    if height.is_nan() || height >= -(i64::MIN as f64) {
        return false;
    }
    if height < i64::MIN as f64 {
        return true;
    }
    let whole = height as i64;
    whole < line || (whole == line && height.fract() < 0.0)
}
/// Capacity tail after the signed title-clearance limit has been calculated.
fn full_capacity(per: i64, height: f64, y: i64, line: i64, limit: i64) -> Result<i64, Error> {
    let available = height - y as f64 - 40.0;
    let allowed = if height_below_line(available, line) {
        // The selected max operand is the exact integral line stride.
        1
    } else {
        integer(crate::foundation::numbers::float_floor_divide(
            available,
            line as f64,
        ))?
    };
    let allowed = per.max(allowed);
    Ok(per.max(allowed.min(limit)))
}

/// Paint an aspect list with signed layout inputs, in SVG pixels.
///
/// Empty lists still validate the line stride and height capacity. Negative
/// capacities and strides retain the same layout; arithmetic failure is explicit.
pub(crate) fn render(
    title: &str,
    aspects: &[Aspect],
    settings: AspectSettings<'_>,
    layout: SuppliedAspectListLayout,
) -> Result<String, Error> {
    let SuppliedAspectListLayout {
        aspects_per_column: per,
        column_width,
        line_height: line,
        max_columns,
        chart_height: height,
        x_offset: x,
        y_offset: y,
    } = layout;
    let top = add(
        y.checked_neg()
            .ok_or(Error::Overflow("integer negation exceeds native capacity"))?,
        18,
    )?;
    let baseline = subtract(per, 1)?;
    if line == 0 {
        return Err(Error::ZeroDivision("division by zero"));
    }
    let top_index = integer((top as f64 / line as f64).ceil())?;
    let limit = add(subtract(baseline, top_index)?, 1)?;
    let full = match height {
        Some(height) => full_capacity(per, height, y, line, limit)?,
        None => per,
    };
    // Each bucket borrows one contiguous range from the original aspect list.
    let mut columns = Vec::new();
    let mut start = 0;
    while start < aspects.len() {
        let capacity = if columns.len() < 10 { per } else { full }.max(1);
        let remaining = aspects.len() - start;
        let length = usize::try_from(capacity)
            .unwrap_or(usize::MAX)
            .min(remaining);
        let end = start + length;
        columns.push((&aspects[start..end], capacity));
        start = end;
    }
    let mut inner = String::new();
    for (column_index, (column, capacity)) in columns.iter().enumerate() {
        let column_index = count(column_index)?;
        let horizontal = multiply(column_index, column_width)?;
        let column_len = count(column.len())?;
        for (row_index, aspect) in column.iter().enumerate() {
            let row_index = count(row_index)?;
            let mut vertical = multiply(row_index, line)?;
            if column_index >= 10 {
                let index = subtract(baseline, subtract(subtract(column_len, 1)?, row_index)?)?;
                vertical = multiply(index, line)?;
            } else if column_index >= max_columns && *capacity == per {
                let offset = 0.max(subtract(*capacity, column_len)?);
                vertical = multiply(add(offset, row_index)?, line)?;
            }
            write!(
                inner,
                "<g transform=\"translate({horizontal},{vertical})\">"
            )
            .expect("formatting SVG into a String is infallible");
            write!(
                inner,
                "<use transform=\"scale(0.4)\" x=\"0\" y=\"3\" xlink:href=\"#{}\" />",
                crate::rendering::charts::resolve_glyph_id(&aspect.p1_name)
            )
            .expect("formatting SVG into a String is infallible");
            if let Some(degree) = settings.degree(&aspect.aspect) {
                write!(
                    inner,
                    "<use x=\"15\" y=\"0\" xlink:href=\"#orb{degree}\" />"
                )
                .expect("formatting SVG into a String is infallible");
            }
            inner.push_str("<g transform=\"translate(30,0)\">");
            write!(
                inner,
                "<use transform=\"scale(0.4)\" x=\"0\" y=\"3\" xlink:href=\"#{}\" />",
                crate::rendering::charts::resolve_glyph_id(&aspect.p2_name)
            )
            .expect("formatting SVG into a String is infallible");
            inner.push_str("</g>");
            let degree = super::aspect_primitives::degree_text_checked(aspect.orbit, "3")?;
            write!(inner, "<text y=\"8\" x=\"45\" style=\"fill: var(--kerykeion-chart-color-paper-0); font-size: 10px;\">{degree}</text></g>").expect("formatting SVG into a String is infallible");
        }
    }
    let title = crate::rendering::charts::escape_svg_text(title);
    Ok(format!(
        "<g transform=\"translate({x},{y})\"><text y=\"-15\" x=\"0\" style=\"fill: var(--kerykeion-chart-color-paper-0); font-size: 14px;\">{title}:</text>{inner}</g>"
    ))
}
