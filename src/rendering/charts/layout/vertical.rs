//! Typed canvas heights and vertical group origins, in SVG pixels.
//!
//! Integral packing arithmetic stays integral until it shifts the public f64
//! offsets. The result owns its offsets; no mutable field service is involved.

use super::super::{
    DEFAULT_CHART_HEIGHT, DoubleChartAspectGridType, DualCanvasLayout, MAX_TOP_SHIFT,
    SINGLE_GRID_ROW_HEIGHT, SingleCanvasLayout, TOP_SHIFT_FACTOR, VERTICAL_PADDING_TOP,
    VerticalOffsets,
};
use std::convert::Infallible;

/// Integral counts or measured pixel lengths used by checked width arithmetic.
#[derive(Clone, Copy)]
pub(super) enum Scalar {
    /// Exact intermediate count or pixel coordinate.
    Integer(i128),
    /// Measured SVG length or radius.
    Float(f64),
}
impl Scalar {
    /// Convert only at an operation that mixes integral and floating lengths.
    pub(super) fn float(self) -> f64 {
        match self {
            Self::Integer(value) => value as f64,
            Self::Float(value) => value,
        }
    }
}

fn maximum(a: f64, b: f64) -> f64 {
    if b > a { b } else { a }
}

/// Single-wheel packing using the configured rows and triangular grid extent.
pub(super) fn single(points: usize) -> SingleCanvasLayout {
    let mut offsets = VerticalOffsets::default();
    let minimum = f64::from(DEFAULT_CHART_HEIGHT);
    if points <= 20 {
        return SingleCanvasLayout {
            height: minimum,
            offsets,
        };
    }
    let extra = points as i128 - 20;
    let rows = extra as f64 * SINGLE_GRID_ROW_HEIGHT;
    let aspect_delta = (14 * points as i128 - 468 - 50 - i128::from(VERTICAL_PADDING_TOP)).max(0);
    let required = if aspect_delta as f64 > rows {
        (i128::from(DEFAULT_CHART_HEIGHT) + aspect_delta) as f64
    } else {
        minimum + rows
    };
    let height = maximum(minimum, required);
    let delta = maximum(height - minimum, 0.0);
    let shift = (extra * i128::from(TOP_SHIFT_FACTOR)).min(i128::from(MAX_TOP_SHIFT));
    let top = shift.div_euclid(2) as f64;
    offsets.grid += shift as f64;
    offsets.title += top;
    offsets.elements += top;
    offsets.qualities += top;
    offsets.shift_bottom_anchored_elements(delta);
    SingleCanvasLayout { height, offsets }
}

/// Dual-wheel packing and optional full-height aspect-column extension.
pub(super) fn dual(
    points: usize,
    aspects: usize,
    mode: DoubleChartAspectGridType,
    right_panel: bool,
    radius: f64,
) -> DualCanvasLayout {
    let minimum = f64::from(DEFAULT_CHART_HEIGHT);
    let mut height = minimum;
    let mut offsets = VerticalOffsets::default();
    let extra = (points as i128 - 14).max(0);
    offsets.title = -10.0;
    let denominator = maximum(SINGLE_GRID_ROW_HEIGHT, 1.0);
    let ratio = 15.0 / denominator;
    let factor =
        i128::from(TOP_SHIFT_FACTOR).max((TOP_SHIFT_FACTOR as f64 * ratio).ceil() as i64 as i128);
    let shift = (extra * factor).min(i128::from(MAX_TOP_SHIFT));
    let mut grid = ((shift + 36) + extra * 6).min(shift + i128::from(MAX_TOP_SHIFT));
    let mut top = (shift.div_euclid(2) + 12) + extra * 4;
    let allowed = shift + i128::from(MAX_TOP_SHIFT);
    let missing = 36 - (grid - top);
    grid = (grid + missing).min(allowed);
    if grid - top < 36 {
        top = 0.max(grid - 36);
    }
    offsets.grid += grid as f64;
    offsets.title += top as f64;
    offsets.elements += top as f64;
    offsets.qualities += top as f64;
    if right_panel {
        let grid_bottom = (offsets.grid + (points as i128 * 15) as f64) + 50.0;
        let diameter = 2.0 * radius + 30.0;
        let wheel = maximum(50.0, grid_bottom - diameter);
        offsets.wheel = wheel;
        offsets.aspect_grid = wheel;
        let bottom = maximum(grid_bottom, wheel + diameter);
        height = maximum(height, (bottom + 40.0) as i64 as f64);
        let delta = maximum(height - minimum, 0.0);
        offsets.lunar_phase = 518.0 + delta;
        offsets.bottom_left = delta;
    } else {
        height = maximum(
            height,
            (i128::from(DEFAULT_CHART_HEIGHT) + extra * 19) as f64,
        );
        let delta = maximum(height - minimum, 0.0);
        offsets.shift_bottom_anchored_elements(delta);
    }
    if mode == DoubleChartAspectGridType::List && !right_panel && aspects > 154 {
        let top = (-255.0_f64 / 14.0).ceil() as i64 as i128;
        let capacity = (13 - top) + 1;
        if capacity > 14 {
            let required = 313 + capacity * 14;
            if required as f64 > height {
                let delta = required as f64 - height;
                height = required as f64;
                offsets.shift_bottom_anchored_elements(delta);
            }
        }
    }
    DualCanvasLayout { height, offsets }
}

/// Unwrap an infallible typed template callback without changing its result.
pub(super) fn infallible<T>(value: Result<T, Infallible>) -> T {
    match value {
        Ok(value) => value,
        Err(never) => match never {},
    }
}
