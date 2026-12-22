//! Typed point/house-table chaining over borrowed chart points and labels.
//! Measurements use the existing glyph estimator and SVG pixel conventions.

use super::{
    vertical::Scalar,
    width_checked::{add, ceiling, integer, maximum},
};
use crate::rendering::aspect_grids::AspectListError as Error;
use crate::rendering::charts::ChartPoint;
use crate::rendering::side_grids::{
    MAIN_HOUSES_GRID_X, MAIN_PLANET_GRID_X, OUT_OF_BOUNDS_BADGE, OUT_OF_BOUNDS_BADGE_X,
    SECONDARY_HOUSES_GRID_X, SECONDARY_PLANET_GRID_X,
};

/// Point-table right edge, including its optional out-of-bounds badge.
pub(super) fn point_right(points: &[&ChartPoint], show: bool) -> f64 {
    let right = 87.0;
    if show
        && points
            .iter()
            .any(|point| point.is_out_of_bounds == Some(true))
    {
        let badge = OUT_OF_BOUNDS_BADGE_X as f64
            + crate::rendering::glyph_metrics::estimate_text_width(OUT_OF_BOUNDS_BADGE, 7.0);
        if badge > right { badge } else { right }
    } else {
        right
    }
}

/// Localized cusp-caption ink extending left of x=40, SVG pixels.
pub(super) fn label_left(label: &str) -> f64 {
    let width =
        crate::rendering::glyph_metrics::estimate_text_width(&format!("{label} 10:"), 10.0) - 40.0;
    if width > 0.0 { width } else { 0.0 }
}

/// Checked house-table origin after the current point-table right edge.
/// Integral preset/shift arithmetic remains checked until mixed with ink widths.
pub(super) fn origin(
    main: bool,
    points: &[&ChartPoint],
    show: bool,
    shift: i64,
    label: &str,
) -> Result<i64, Error> {
    let mut minimum = Scalar::Integer(i128::from(if main {
        MAIN_HOUSES_GRID_X
    } else {
        SECONDARY_HOUSES_GRID_X
    }));
    if main {
        minimum = add(minimum, Scalar::Integer(i128::from(shift)))?;
    }
    let mut chained = Scalar::Integer(i128::from(if main {
        MAIN_PLANET_GRID_X
    } else {
        SECONDARY_PLANET_GRID_X
    }));
    if main {
        chained = add(chained, Scalar::Integer(i128::from(shift)))?;
    }
    chained = add(chained, Scalar::Float(point_right(points, show)))?;
    chained = add(chained, Scalar::Float(label_left(label)))?;
    chained = add(chained, Scalar::Float(0.5))?;
    integer(ceiling(maximum(&[minimum, chained]))?)
}
