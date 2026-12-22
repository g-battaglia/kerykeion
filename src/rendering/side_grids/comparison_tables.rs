//! Typed house-comparison column sizing and SVG table emission.

use std::collections::HashSet;

use crate::analysis::house_comparison::HouseComparison;
use crate::configuration::translations::Translator;
use crate::rendering::aspect_grids::AspectListError as Error;
use crate::rendering::charts::{escape_svg_text, resolve_glyph_id};
use crate::rendering::glyph_metrics::estimate_text_width;
use crate::rendering::side_grids::{
    BOLD_WIDTH_FACTOR, HOUSE_COMPARISON_GUTTER, HOUSE_COMPARISON_NAME_X, decode_grid_point_name,
};

/// Preserve the first operand on equal or unordered measurements.
fn maximum(first: f64, second: f64) -> f64 {
    if second > first { second } else { first }
}

/// Existing name/header measurements and historic value-column floors, in pixels.
pub(crate) fn columns(
    headers: &[&str],
    names: &[&str],
    minimum: &[f64],
    font: f64,
) -> Result<Vec<f64>, Error> {
    let widest = names
        .iter()
        .map(|name| estimate_text_width(name, font))
        .reduce(maximum)
        .unwrap_or(0.0);
    let first = headers
        .first()
        .ok_or(Error::Index("list index out of range"))?;
    let mut left = maximum(
        HOUSE_COMPARISON_NAME_X + widest,
        estimate_text_width(first, font) * BOLD_WIDTH_FACTOR,
    );
    let mut columns = Vec::with_capacity(minimum.len());
    for (index, floor) in minimum.iter().enumerate() {
        let x = maximum(*floor, left + HOUSE_COMPARISON_GUTTER);
        columns.push(x);
        let header = headers
            .get(index + 1)
            .ok_or(Error::Index("list index out of range"))?;
        left = x + maximum(
            estimate_text_width(header, font) * BOLD_WIDTH_FACTOR,
            estimate_text_width("12", font),
        );
    }
    Ok(columns)
}

/// Draw supplied point/house metadata in first-wins comparison order.
pub(crate) fn house(
    comparison: &HouseComparison,
    active: &HashSet<String>,
    options: super::ComparisonGridOptions<'_>,
    label: &str,
    native: &str,
    projected: Option<&str>,
    translator: &Translator,
) -> Result<String, Error> {
    let super::ComparisonGridOptions {
        owner_subject_number: owner,
        text_color: color,
        title,
        x_position: x,
        y_position: y,
    } = options;
    let single = projected.is_none();
    let source = if owner == 1 {
        &comparison.first_points_in_second_houses
    } else {
        &comparison.second_points_in_first_houses
    };
    let mut seen = HashSet::new();
    let selected = source
        .iter()
        .filter(|point| {
            active.contains(&point.point_name) && seen.insert(point.point_name.as_str())
        })
        .collect::<Vec<_>>();
    let names = selected
        .iter()
        .map(|point| decode_grid_point_name(translator, &point.point_name))
        .collect::<Vec<_>>();
    let names = names.iter().map(String::as_str).collect::<Vec<_>>();
    let headers = if let Some(projected) = projected {
        vec![label, native, projected]
    } else {
        vec![label, native]
    };
    let floors: &[f64] = if single { &[90.0] } else { &[90.0, 140.0] };
    let columns = columns(&headers, &names, floors, 10.0)?;
    let first = columns[0];
    let mut svg = format!(
        "<g transform=\"translate({x},{y})\"><text text-anchor=\"start\" x=\"0\" y=\"-15\" style=\"fill:{color}; font-size: 14px;\">{}</text>",
        escape_svg_text(title),
    );
    svg.push_str(&format!(
        "<g transform=\"translate(0,10)\"><text text-anchor=\"start\" x=\"0\" style=\"fill:{color}; font-weight: bold; font-size: 10px;\">{}</text><text text-anchor=\"start\" x=\"{first:.1}\" style=\"fill:{color}; font-weight: bold; font-size: 10px;\">{}</text>",
        escape_svg_text(label), escape_svg_text(native),
    ));
    if let Some(projected) = projected {
        svg.push_str(&format!(
            "<text text-anchor=\"start\" x=\"{:.1}\" style=\"fill:{color}; font-weight: bold; font-size: 10px;\">{}</text>",
            columns[1], escape_svg_text(projected),
        ));
    }
    svg.push_str("</g>");
    for (index, point) in selected.iter().enumerate() {
        let increment = 25 + index * 12;
        let glyph = resolve_glyph_id(&point.point_name);
        let name = escape_svg_text(&decode_grid_point_name(translator, &point.point_name));
        let first_house = if single {
            point.projected_house_number.to_string()
        } else {
            point
                .point_owner_house_number
                .map_or_else(|| "None".to_owned(), |house| house.to_string())
        };
        svg.push_str(&format!(
            "<g transform=\"translate(0,{increment})\"><g transform=\"translate(0,-9)\"><use transform=\"scale(0.4)\" xlink:href=\"#{glyph}\" /></g><text text-anchor=\"start\" x=\"15\" style=\"fill:{color}; font-size: 10px;\">{name}</text><text text-anchor=\"start\" x=\"{first:.1}\" style=\"fill:{color}; font-size: 10px;\">{first_house}</text>"
        ));
        if !single {
            svg.push_str(&format!(
                "<text text-anchor=\"start\" x=\"{:.1}\" style=\"fill:{color}; font-size: 10px;\">{}</text>",
                columns[1], point.projected_house_number,
            ));
        }
        svg.push_str("</g>");
    }
    svg.push_str("</g>");
    Ok(svg)
}

/// Draw the selected cusp rows; both public wrappers share this same kernel.
pub(crate) fn cusp(
    comparison: &HouseComparison,
    options: super::ComparisonGridOptions<'_>,
    label: &str,
    projected: &str,
) -> Result<String, Error> {
    let super::ComparisonGridOptions {
        owner_subject_number: owner,
        text_color: color,
        title,
        x_position: x,
        y_position: y,
    } = options;
    let rows = if owner == 1 {
        &comparison.first_cusps_in_second_houses
    } else {
        &comparison.second_cusps_in_first_houses
    };
    if rows.is_empty() {
        return Ok(String::new());
    }
    // The public label splits on the four ASCII information separators too.
    // Select the final word before escaping control characters for SVG.
    let display_label = if label.is_empty() {
        "Cusp"
    } else {
        label
            .split(|c: char| c.is_whitespace() || matches!(c, '\u{1c}'..='\u{1f}'))
            .rfind(|word| !word.is_empty())
            .ok_or(Error::Index("list index out of range"))?
    };
    let mut svg = format!(
        "<g transform=\"translate({x},{y})\"><text text-anchor=\"start\" x=\"0\" y=\"-15\" style=\"fill:{color}; font-size: 12px; font-weight: bold;\">{}</text><g transform=\"translate(0,10)\"><text text-anchor=\"start\" x=\"0\" style=\"fill:{color}; font-weight: bold; font-size: 10px;\">{}</text><text text-anchor=\"start\" x=\"70\" style=\"fill:{color}; font-weight: bold; font-size: 10px;\">{}</text></g>",
        escape_svg_text(title),
        escape_svg_text(label),
        escape_svg_text(projected),
    );
    for (index, point) in rows.iter().enumerate() {
        let increment = 25 + index * 12;
        let owner = point
            .point_owner_house_number
            .filter(|house| *house != 0)
            .map_or_else(
                || "-".to_owned(),
                |house| format!("{display_label} {house}"),
            );
        svg.push_str(&format!(
            "<g transform=\"translate(0,{increment})\"><text text-anchor=\"start\" x=\"0\" style=\"fill:{color}; font-size: 10px;\">{}</text><text text-anchor=\"start\" x=\"70\" style=\"fill:{color}; font-size: 10px;\">{}</text></g>",
            escape_svg_text(&owner), point.projected_house_number,
        ));
    }
    svg.push_str("</g>");
    Ok(svg)
}
