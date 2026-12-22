//! Canvas and comparison extents from the prepared typed drawer inputs.
//!
//! Pixel arithmetic preserves integral row counts until an operation actually
//! mixes them with a radius or measured text width. No model is copied and no
//! renderer or template runs during sizing.

use super::{
    super::{ChartDrawer, ChartType, DoubleChartAspectGridType, DualWidthInputs},
    vertical::Scalar,
    width_checked::{add, ceiling, divide, integer, maximum, multiply},
};
use crate::rendering::aspect_grids::AspectListError as Error;

fn count(value: usize) -> Scalar {
    Scalar::Integer(value as i128)
}
fn pixel(value: i64) -> Scalar {
    Scalar::Integer(i128::from(value))
}
fn wheel(radius: f64) -> Scalar {
    Scalar::Float(100.0 + 2.0 * radius)
}
fn main_grids(shift: i64, gauquelin: Option<i64>) -> Result<Vec<Scalar>, Error> {
    let first = add(pixel(645), pixel(shift))?;
    if let Some(width) = gauquelin {
        return Ok(vec![add(first, pixel(width))?]);
    }
    Ok(vec![
        add(first, pixel(80))?,
        add(add(pixel(750), pixel(shift))?, pixel(120))?,
    ])
}

/// Width of a complete single wheel and its prepared side grids, in pixels.
pub(super) fn single(
    rows: usize,
    shift: i64,
    radius: f64,
    gauquelin: Option<i64>,
    padding: i64,
) -> Result<i64, Error> {
    let mut extents = vec![wheel(radius)];
    extents.extend(main_grids(shift, gauquelin)?);
    extents.push(add(
        add(pixel(560), pixel(shift))?,
        multiply(pixel(14), count(rows.max(1)))?,
    )?);
    integer(add(maximum(&extents), pixel(padding))?)
}

/// Width of the selected dual aspect panel, preserving its list/table shape.
fn aspect_extent(inputs: &DualWidthInputs) -> Result<Scalar, Error> {
    let rows = count(inputs.union_rows.max(1));
    let list = inputs.mode == DoubleChartAspectGridType::List;
    if inputs.right_panel {
        let panel = inputs.panel;
        let body = if list {
            let per = count(panel.aspects_per_column.max(1));
            let columns = maximum(&[pixel(1), ceiling(divide(count(inputs.aspect_count), per)?)?]);
            multiply(columns, pixel(panel.column_width))?
        } else {
            multiply(pixel(14), add(rows, pixel(1))?)?
        };
        return add(add(Scalar::Float(50.0), pixel(panel.x_offset))?, body);
    }
    if list {
        let columns =
            super::double_chart_aspect_columns(inputs.aspect_count, inputs.canvas_height).max(1);
        add(
            pixel(565),
            multiply(
                count(columns),
                pixel(super::super::ASPECT_LIST_COLUMN_WIDTH),
            )?,
        )
    } else {
        add(pixel(550), multiply(pixel(14), add(rows, pixel(1))?)?)
    }
}

/// Returns the rightmost dual wheel or panel edge plus the requested padding in pixels.
pub(super) fn dual(inputs: DualWidthInputs, padding: i64) -> Result<i64, Error> {
    let mut extents = vec![wheel(inputs.main_radius)];
    extents.extend(main_grids(0, None)?);
    extents.push(aspect_extent(&inputs)?);
    extents.push(pixel(990));
    if matches!(
        inputs.chart_type,
        ChartType::Synastry | ChartType::DualReturnChart
    ) {
        extents.push(pixel(1135));
    }
    integer(add(maximum(&extents), pixel(padding))?)
}

/// Borrowed left-content extent before the dual chart's right aspect panel.
pub(super) fn left(drawer: &ChartDrawer<'_>) -> Result<f64, Error> {
    let kind = drawer.dual_data().chart_type;
    let mut extents = vec![wheel(super::super::MAIN_RADIUS)];
    extents.extend(main_grids(0, None)?);
    extents.push(pixel(990));
    if matches!(kind, ChartType::Synastry | ChartType::DualReturnChart) {
        extents.push(pixel(1135));
    }
    let comparisons = drawer.options.show_house_position_comparison
        || drawer.options.show_cusp_position_comparison;
    if matches!(kind, ChartType::Transit | ChartType::Progression)
        || (matches!(kind, ChartType::Synastry | ChartType::DualReturnChart) && comparisons)
    {
        extents.extend(
            drawer
                .dual_house_comparison_extents()?
                .into_iter()
                .map(Scalar::Float),
        );
    }
    Ok(maximum(&extents).float())
}

/// Historical rough text width, distinct from the measured glyph estimator.
pub(super) fn rough(text: &str, font: f64) -> f64 {
    if text.is_empty() {
        return 0.0;
    }
    let estimate = text.chars().count() as f64 * (font * 0.7);
    if estimate > font { estimate } else { font }
}

/// Required comparison-table width for its prepared localized labels.
pub(super) fn house_grid(
    labels: &[String],
    radix: bool,
    include_title: bool,
    minimum: f64,
    names: &[String],
    title: &str,
) -> Result<i64, Error> {
    let widest_name = names
        .iter()
        .map(|name| rough(name, 10.0))
        .reduce(|a, b| if b > a { b } else { a })
        .unwrap_or_else(|| rough("Sun", 10.0));
    let mut candidates = vec![Scalar::Float(15.0 + widest_name)];
    let widest_value = ["12", "-", "0"]
        .map(|text| rough(text, 10.0))
        .into_iter()
        .reduce(|a, b| if b > a { b } else { a })
        .expect("three fixed value samples");
    candidates.push(Scalar::Float(90.0 + widest_value));
    if radix {
        candidates.push(Scalar::Float(140.0 + widest_value));
    }
    let offsets = if radix {
        &[0.0, 77.0, 132.0][..]
    } else {
        &[0.0, 77.0][..]
    };
    for (index, offset) in offsets.iter().enumerate() {
        if let Some(label) = labels.get(index).filter(|label| !label.is_empty()) {
            candidates.push(Scalar::Float(offset + rough(label, 10.0)));
        }
    }
    if include_title {
        candidates.push(Scalar::Float(rough(title, 14.0)));
    }
    integer(maximum(&[maximum(&candidates), Scalar::Float(minimum)]))
}

/// Paired cusp origins following the widest of the prepared house tables.
pub(super) fn cusp_origins(first_width: f64, second_width: f64) -> Result<(i64, i64), Error> {
    let first = add(
        pixel(super::super::HOUSE_COMPARISON_GRID_X_FIRST),
        Scalar::Float(first_width),
    )?;
    let second = add(
        pixel(super::super::HOUSE_COMPARISON_GRID_X_SECOND),
        Scalar::Float(second_width),
    )?;
    let right = maximum(&[first, second]);
    let first = super::width_checked::truncated(add(
        right,
        Scalar::Float(super::super::CUSP_COMPARISON_GRID_GAP),
    )?)?;
    let second = add(first, pixel(super::super::CUSP_COMPARISON_GRID_STRIDE))?;
    Ok((integer(first)?, integer(second)?))
}

/// Single cusp origin following its prepared house table.
pub(super) fn single_cusp_origin(width: f64) -> Result<i64, Error> {
    integer(add(
        add(
            pixel(super::super::TRANSIT_HOUSE_COMPARISON_X),
            Scalar::Float(width),
        )?,
        Scalar::Float(super::super::SINGLE_CUSP_COMPARISON_GRID_GAP),
    )?)
}

/// Visible paired house/cusp right edges, in their original output order.
pub(super) fn pair_edges(widths: [f64; 2], cusp: bool) -> Vec<f64> {
    let first = super::super::HOUSE_COMPARISON_GRID_X_FIRST as f64 + widths[0];
    let second = super::super::HOUSE_COMPARISON_GRID_X_SECOND as f64 + widths[1];
    let mut extents = vec![first, second];
    if cusp {
        let right = if second > first { second } else { first };
        let block = super::super::CUSP_COMPARISON_GRID_STRIDE as f64 * 2.0;
        extents.push(
            ((right + super::super::CUSP_COMPARISON_GRID_GAP) + block)
                + super::super::CUSP_COMPARISON_GRID_RIGHT_MARGIN,
        );
    }
    extents
}

/// Visible transit-like comparison right edges, in house-then-cusp order.
pub(super) fn transit_edges(width: f64, house: bool, cusp: bool) -> Vec<f64> {
    let right = super::super::TRANSIT_HOUSE_COMPARISON_X as f64 + width;
    let mut extents = Vec::new();
    if house {
        extents.push(right);
    }
    if cusp {
        extents.push(if house {
            (right + super::super::SINGLE_CUSP_COMPARISON_GRID_GAP) + 260.0
        } else {
            right
        });
    }
    extents
}

/// Right-panel position and row budget for typed canvas and title lengths.
pub(super) fn panel(
    height: f64,
    aspect_y: f64,
    title_y: f64,
    left: f64,
) -> super::super::RightPanelAspectParams {
    let x = ((left - 50.0) + 30.0) as i128;
    let target = title_y + 18.0;
    let y = ((target + 15.0) - aspect_y) as i128;
    let (line, column) = if height < 1000.0 { (12, 85) } else { (14, 100) };
    let usable = (height - 40.0) - target;
    let rows = ((usable / line as f64) as i128).max(14);
    super::super::RightPanelAspectParams {
        x_offset: x.clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64,
        y_offset: y.clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64,
        aspects_per_column: rows.clamp(0, usize::MAX as i128) as usize,
        line_height: line,
        column_width: column,
    }
}

/// Standard full-height capacity with the title-clearance and bottom padding.
pub(super) fn full_capacity(height: Option<f64>) -> usize {
    let per = super::super::ASPECT_LIST_ASPECTS_PER_COLUMN as i128;
    let Some(height) = height else {
        return per as usize;
    };
    let baseline = per - 1;
    let top = (-255.0_f64 / 14.0).ceil() as i64 as i128;
    let limit = (baseline - top) + 1;
    let available = (height - 273.0) - 40.0;
    let available = if 14.0 > available { 14.0 } else { available };
    let allowed = per.max((available / 14.0).floor() as i64 as i128);
    per.max(allowed.min(limit)) as usize
}

/// Standard list column count, retaining rounding before the integral +10.
pub(super) fn columns(total: usize, height: f64) -> usize {
    if total == 0 {
        return 0;
    }
    let per = super::super::ASPECT_LIST_ASPECTS_PER_COLUMN as i128;
    let total = total as i128;
    let base = per * 10;
    let capacity = full_capacity(Some(height));
    if total <= base {
        return ((total as f64 / per as f64).ceil() as i64 as i128) as usize;
    }
    let remaining = (total - base).max(0);
    let extra = if remaining > 0 {
        (remaining as f64 / capacity as f64).ceil() as i64 as i128
    } else {
        0
    };
    (10 + extra) as usize
}

/// Minimum canvas width, retaining the existing typed f64-to-i64 boundary.
pub(super) fn minimum(wheel: f64, baseline: i64) -> i64 {
    ((wheel as i64).max(baseline) as f64) as i64
}

/// Comparison column labels for the two transit-like chart kinds.
pub(super) fn comparison_label(progressed: bool, cusp: bool) -> (&'static str, &'static str) {
    match (progressed, cusp) {
        (true, false) => ("progressed_point", "Progressed Point"),
        (true, true) => ("progressed_cusp", "Progressed Cusp"),
        (false, false) => ("transit_point", "Transit Point"),
        (false, true) => ("transit_cusp", "Transit Cusp"),
    }
}

/// Integral grid-only framing, including its additional dual header column.
pub(super) fn grid_box(count: usize, dual: bool, margin: i32) -> String {
    let count = count.max(1) as i128;
    let margin = i128::from(margin);
    let left = if dual {
        (50 - 14) - margin
    } else {
        50 - margin
    };
    let top = (250 - 14 * count) - margin;
    let right = (50 + 14 * count) + margin;
    let bottom = (250 + 14) + margin;
    let width = (right - left).max(1);
    let height = (bottom - top).max(1);
    format!("{left} {top} {width} {height}")
}

/// Wheel-only framing preserving the configured radius's numeric origin.
pub(super) fn wheel_box(radius: crate::rendering::charts::StateNumber, margin: i64) -> String {
    let margin = i128::from(margin);
    let left = 100 - margin;
    let top = 50 - margin;
    let size = match radius {
        crate::rendering::charts::StateNumber::Integer(radius) => {
            ((2 * i128::from(radius)) + (2 * margin)).to_string()
        }
        crate::rendering::charts::StateNumber::Float(radius) => {
            crate::rendering::charts::svg_num((2.0 * radius) + (2 * margin) as f64)
        }
    };
    format!("{left} {top} {size} {size}")
}
