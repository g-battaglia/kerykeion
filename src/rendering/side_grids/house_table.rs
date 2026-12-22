//! House-cusp side tables over borrowed canonical chart points.
//!
//! Rows retain input order and fourteen-pixel spacing. Both public table
//! variants use the same SVG/text and checked degree-formatting kernels.

use crate::foundation::models::ChartPoint;
use crate::rendering::aspect_grids::AspectListError;
use std::fmt::Write;

/// Compose a house table at integral SVG pixel coordinates.
///
/// The cusp label is escaped with the shared SVG text kernel. Every supplied
/// row is rendered, including lists longer or shorter than twelve houses.
/// Degree conversion failures propagate without returning a partial table.
pub(crate) fn draw(
    houses: &[&ChartPoint],
    label: &str,
    color: &str,
    x: i64,
    y: i64,
) -> Result<String, AspectListError> {
    let mut svg = format!("<g transform=\"translate({x},{y})\">");
    let label = crate::rendering::charts::escape_svg_text(label);
    for (index, house) in houses.iter().enumerate() {
        let increment = 10_i128 + 14 * index as i128;
        let number = if index < 9 {
            format!("&#160;&#160;{}", index + 1)
        } else {
            (index + 1).to_string()
        };
        let sign = house.sign.code();
        let position =
            crate::rendering::charts::convert_decimal_to_degree_string(house.position, "3")?;
        write!(svg, "<g transform=\"translate(0,{increment})\"><text text-anchor=\"end\" x=\"40\" style=\"fill:{color}; font-size: 10px;\">{label} {number}:</text><g transform=\"translate(40,-8)\"><use transform=\"scale(0.3)\" xlink:href=\"#{sign}\" /></g><text x=\"53\" style=\"fill:{color}; font-size: 10px;\"> {position}</text></g>")
            .expect("writing into an owned string cannot fail");
    }
    svg.push_str("</g>");
    Ok(svg)
}
