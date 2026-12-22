//! Typed fragments for the public chart utility functions.

use super::wheel::{circles as circle, houses as house};
use super::{ChartType, StateNumber};

/// A structural circle selected by a public wheel helper.
#[derive(Clone, Copy, Debug)]
pub enum StructuralCircle {
    /// Full background disc.
    Background,
    /// First structural circumference.
    First,
    /// Second structural circumference.
    Second,
    /// Third structural circumference.
    Third,
    /// Transit band.
    Transit,
}

/// Draw a structural circle using its supplied numeric pixel kinds.
/// Integer and floating input spellings remain distinct; the existing circle
/// kernel owns all radii, styles and dual-wheel offsets. Colors are CSS text.
pub fn supplied_circle(
    kind: StructuralCircle,
    radius: StateNumber,
    offset: Option<StateNumber>,
    stroke: &str,
    fill: &str,
    chart_type: ChartType,
) -> Result<String, crate::rendering::aspect_grids::AspectListError> {
    let r = radius;
    let dual = super::is_dual_chart_type(chart_type);
    let offset = match (kind, dual, offset) {
        (StructuralCircle::First | StructuralCircle::Second, false, None) => {
            return Err(
                crate::rendering::aspect_grids::AspectListError::Application(
                    crate::foundation::error::KerykeionError::InvalidConfiguration(
                        if matches!(kind, StructuralCircle::First) {
                            "c1 is None"
                        } else {
                            "c2 is None"
                        }
                        .to_owned(),
                    ),
                ),
            );
        }
        (_, _, offset) => offset.unwrap_or(StateNumber::Integer(0)),
    };
    Ok(match kind {
        StructuralCircle::Background => circle::background(r, stroke, fill),
        StructuralCircle::First => circle::first(r, stroke, dual, offset),
        StructuralCircle::Second => circle::second(r, stroke, fill, dual, offset),
        StructuralCircle::Third => circle::third(r, stroke, fill, dual, offset),
        StructuralCircle::Transit => circle::transit(r, fill, stroke),
    })
}

/// Draw one public zodiac slice with the original integer or float pixel fields.
/// `number` is the zodiac index and cusp is an absolute longitude in degrees.
/// The shared slice kernel owns the glyph transform, path and metadata.
#[must_use]
pub fn supplied_zodiac_slice(
    offset: StateNumber,
    kind: ChartType,
    cusp: f64,
    number: u8,
    radius: StateNumber,
    style: &str,
    glyph: &str,
) -> String {
    super::primitives::supplied_zodiac_slice(
        offset,
        super::is_dual_chart_type(kind),
        cusp,
        number,
        radius,
        style,
        glyph,
    )
}

/// Draw classic cusp lines from the two supplied house channels.
/// Radius and offsets are SVG pixels. The shared house-ring owner preserves
/// the axis inks and reports any missing secondary channel.
pub fn supplied_house_cusps(
    first: &[&super::ChartPoint],
    second: Option<&[&super::ChartPoint]>,
    palette: house::ClassicCuspPalette<'_>,
    layout: house::ClassicCuspLayout,
    kind: ChartType,
) -> Result<String, crate::rendering::aspect_grids::AspectListError> {
    let house::ClassicCuspLayout {
        radius,
        c1,
        c3,
        external,
    } = layout;
    house::cusps(house::CuspInput {
        radius,
        first,
        second,
        numbers: None,
        standard: palette.standard,
        transit: palette.transit,
        axis: palette.axis,
        c1,
        c3,
        kind,
        external,
        seventh: None,
    })
}

/// Draw one supplied aspect with the caller's collision threshold and list.
/// Coordinates are SVG pixels and the orientation is degrees. All geometry,
/// metadata and collision effects remain in the shared typed line owner.
/// Returns its checked arithmetic/application errors; partial list updates stay.
pub fn supplied_aspect_line(
    aspect: &crate::analysis::aspects::Aspect,
    color: &str,
    layout: super::ClassicAspectLineLayout,
    positions: &mut Vec<(f64, f64, i64)>,
    threshold: f64,
) -> Result<String, crate::rendering::aspect_grids::AspectListError> {
    super::wheel::aspect_line::typed_render(aspect, color, layout, positions, threshold)
}
