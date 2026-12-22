//! Typed planet and Gauquelin side-table composition.
//!
//! Point records are borrowed, labels use the existing translator and glyph
//! kernels, and layout preserves the public column and row conventions.

use crate::configuration::translations::Translator;
use crate::foundation::models::ChartPoint;
use crate::rendering::aspect_grids::AspectListError as Error;
use crate::rendering::side_grids as grids;
use crate::subjects::chart_data::ChartType;
use bigdecimal::{FromPrimitive, ToPrimitive, num_bigint::BigInt};
use std::fmt::Write;

/// Shorten a Unicode label while retaining its existing trailing marker.
pub(crate) fn abbreviation(name: &str, maximum: f64, font: f64) -> String {
    let measure = |text: &str| crate::rendering::glyph_metrics::estimate_text_width(text, font);
    if measure(name) <= maximum {
        return name.to_owned();
    }
    let trimmed = name.trim_end_matches(char::is_whitespace);
    let marker = trimmed.strip_suffix(')').and_then(|without| {
        let open = without.rfind('(')?;
        let inside = &without[open + 1..];
        (!inside.is_empty() && inside.chars().count() <= 3 && !inside.contains(['(', ')']))
            .then_some((
                trimmed[..open].trim_end_matches(char::is_whitespace),
                &trimmed[open..],
            ))
    });
    let (head, marker) = marker.map_or((name, String::new()), |(head, marker)| {
        (head, format!(" {marker}"))
    });
    let budget = maximum - measure(&marker);
    let head: Vec<char> = head.chars().collect();
    for cut in (1..head.len()).rev() {
        let prefix: String = head[..cut].iter().collect();
        let candidate = format!("{}.", prefix.trim_end_matches(char::is_whitespace));
        if measure(&candidate) <= budget {
            return candidate + &marker;
        }
    }
    let first: String = head.iter().take(1).collect();
    format!("{first}.{marker}")
}

/// Render the optional out-of-bounds badge with unchanged text and placement.
pub(crate) fn badge(show: bool, color: &str) -> String {
    if !show {
        return String::new();
    }
    format!(
        "<text text-anchor=\"start\" x=\"{}\" style=\"fill:{color}; font-size: 7px; font-weight: 700;\">{}</text>",
        grids::OUT_OF_BOUNDS_BADGE_X,
        grids::OUT_OF_BOUNDS_BADGE
    )
}

/// Resolve leftward column offset and row, checking the public i64 result.
pub(crate) fn layout(
    index: usize,
    thresholds: (usize, usize, usize),
    width: i64,
    _gauquelin: bool,
) -> Result<(i64, usize), Error> {
    let (second, third, fourth) = thresholds;
    let (column, row) = if index < second {
        (0_i128, index)
    } else if index < third {
        (1, index - second)
    } else if index < fourth {
        (2, index - third)
    } else {
        (3, index - fourth)
    };
    let offset = -(i128::from(width) * column);
    Ok((
        i64::try_from(offset)
            .map_err(|_| Error::Overflow("integer exceeds native signed capacity"))?,
        row,
    ))
}

/// Render a primary or secondary planet table from complete borrowed rows.
pub(crate) fn planets(
    points: &[&ChartPoint],
    options: grids::PlanetGridOptions<'_>,
    translator: &Translator,
    secondary: bool,
) -> Result<String, Error> {
    let grids::PlanetGridOptions {
        title,
        subject_name: name,
        chart_type: kind,
        text_color: color,
        x_position: x,
        y_position: y,
        show_out_of_bounds: show,
    } = options;
    let mut svg = format!("<g transform=\"translate({x},{y})\">");
    if secondary {
        let transit = matches!(kind, ChartType::Transit | ChartType::Progression);
        let header = if transit {
            name.to_owned()
        } else {
            format!("{title} {name}")
        };
        let header = crate::rendering::charts::escape_svg_text(&header);
        let offset = if transit { -50 } else { 0 };
        write!(svg, "<g transform=\"translate({offset}, 15)\"><text style=\"fill:{color}; font-size: 14px;\">{header}</text></g>")
            .expect("writing into an owned string cannot fail");
    } else if grids::is_double_chart_type(kind) {
        let title = crate::rendering::charts::escape_svg_text(title);
        let name = crate::rendering::charts::escape_svg_text(name);
        write!(svg, "<g transform=\"translate(0, 15)\"><text style=\"fill:{color}; font-size: 14px;\">{title} {name}</text></g>")
            .expect("writing into an owned string cannot fail");
    }
    let thresholds = grids::select_planet_grid_thresholds(kind, points.len());
    let labels: Vec<String> = points
        .iter()
        .map(|point| grids::grid_point_label_with(translator, &point.name))
        .collect();
    let column = grids::planet_grid_column_width(&labels, show);
    for (index, (point, label)) in points.iter().zip(labels).enumerate() {
        let (offset, row) = layout(index, thresholds, column, false)?;
        let line = 30_i128 + (10 + row as i128 * 14);
        let label = crate::rendering::charts::escape_svg_text(&label);
        let glyph = crate::rendering::charts::resolve_glyph_id(&point.name);
        let position =
            crate::rendering::charts::convert_decimal_to_degree_string(point.position, "3")?;
        let sign = point.sign.code();
        write!(svg, "<g transform=\"translate({offset},{line})\"><text text-anchor=\"end\" style=\"fill:{color}; font-size: 10px;\">{label}</text><g transform=\"translate(5,-8)\"><use transform=\"scale(0.4)\" xlink:href=\"#{glyph}\" /></g><text text-anchor=\"end\" x=\"{}\" style=\"fill:{color}; font-size: 10px;\">{position}</text><g transform=\"translate({},-8)\"><use transform=\"scale(0.3)\" xlink:href=\"#{sign}\" /></g>", grids::GRID_READING_RIGHT, grids::GRID_SIGN_X)
            .expect("writing into an owned string cannot fail");
        if point.retrograde == Some(true) {
            write!(svg, "<g transform=\"translate({},-6)\"><use transform=\"scale(.5)\" xlink:href=\"#retrograde\" /></g>", grids::GRID_RETROGRADE_X)
                .expect("writing into an owned string cannot fail");
        }
        if show {
            svg.push_str(&badge(point.is_out_of_bounds == Some(true), color));
        }
        svg.push_str("</g>");
    }
    svg.push_str("</g>");
    Ok(svg)
}

/// Convert an existing scalar to the same arbitrary truncation-toward-zero value.
fn integer(value: f64) -> Result<BigInt, Error> {
    if value.is_nan() {
        return Err(Error::Value("cannot convert float NaN to integer"));
    }
    if value.is_infinite() {
        return Err(Error::Overflow("cannot convert float infinity to integer"));
    }
    Ok(BigInt::from_f64(value).expect("finite binary64 conversion"))
}

/// Format the supplied declination with the unchanged left-associative arithmetic.
fn declination(value: Option<f64>) -> Result<String, Error> {
    let Some(value) = value else {
        return Ok(String::new());
    };
    let absolute = value.abs();
    let degrees = integer(absolute)?;
    let degrees_float = degrees
        .to_f64()
        .ok_or(Error::Overflow("int too large to convert to float"))?;
    let minutes = integer((absolute - degrees_float) * 60.0)?;
    let minutes_float = minutes
        .to_f64()
        .ok_or(Error::Overflow("int too large to convert to float"))?;
    let seconds = integer(((absolute - degrees_float) * 60.0 - minutes_float) * 60.0)?;
    let direction = if value >= 0.0 { "N" } else { "S" };
    Ok(format!(
        "{degrees:02}°{minutes:02}'{seconds:02}&quot;{direction}"
    ))
}

/// Draw the default plus-zone colors with the same typed table implementation.
pub(crate) fn gauquelin(
    points: &[&ChartPoint],
    color: &str,
    x: i64,
    y: i64,
    show: bool,
    translator: &Translator,
) -> Result<String, Error> {
    gauquelin_with_ink(
        points,
        color,
        x,
        y,
        show,
        Some(translator),
        grids::GAUQUELIN_PLUS_ZONE_COLOR,
    )
}

/// Draw Gauquelin rows, omitting only points with no supplied sector.
pub(crate) fn gauquelin_with_ink(
    points: &[&ChartPoint],
    color: &str,
    x: i64,
    y: i64,
    show: bool,
    translator: Option<&Translator>,
    plus_color: &str,
) -> Result<String, Error> {
    let points: Vec<_> = points
        .iter()
        .copied()
        .filter_map(|point| point.gauquelin_sector.map(|sector| (point, sector)))
        .collect();
    let n = points.len();
    if n == 0 {
        return Ok(String::new());
    }
    let (row_height, font, glyph_scale, max_name): (i128, i64, f64, usize) = if n <= 16 {
        (14, 10, 0.3_f64, 10)
    } else if n <= 24 {
        (12, 9, 0.27, 9)
    } else {
        (10, 8, 0.22, 8)
    };
    let badge = show
        && points
            .iter()
            .any(|(point, _)| point.is_out_of_bounds == Some(true));
    let sector_end = 212
        + if badge {
            grids::GAUQUELIN_OOB_BADGE_WIDTH
        } else {
            0
        };
    let column = grids::gauquelin_column_width(badge);
    let thresholds = grids::gauquelin_grid_thresholds(n);
    let columns = if n <= thresholds.0 {
        1
    } else if n <= thresholds.1 {
        2
    } else if n <= thresholds.2 {
        3
    } else {
        4
    };
    let mut svg = format!(
        "<g transform=\"translate({x},{y})\"><text style=\"fill:{color}; font-size:{}px; font-weight:bold;\" y=\"12\">Gauquelin Sectors</text>",
        font + 2
    );
    let header_font = (font - 1).max(7);
    for col in 0..columns {
        let offset = -(i128::from(column) * col);
        write!(svg, "<g transform=\"translate({offset},24)\" opacity=\"0.55\"><text text-anchor=\"end\" x=\"55\" style=\"fill:{color}; font-size:{header_font}px;\">Planet</text><text x=\"70\" style=\"fill:{color}; font-size:{header_font}px;\">Longitude</text><text x=\"135\" style=\"fill:{color}; font-size:{header_font}px;\">Decl.</text><text text-anchor=\"end\" x=\"{sector_end}\" style=\"fill:{color}; font-size:{header_font}px;\">Sector</text></g>")
            .expect("writing into an owned string cannot fail");
    }
    for (index, (point, sector)) in points.into_iter().enumerate() {
        let (offset, row) = layout(index, thresholds, column, true)?;
        let y = 30_i128 + 10 + row as i128 * row_height;
        let name = translator.map_or_else(
            || point.name.replace('_', " "),
            |translator| grids::decode_grid_point_name(translator, &point.name),
        );
        let name = if name.chars().count() > max_name {
            name.chars().take(max_name - 1).collect::<String>() + "."
        } else {
            name
        };
        let name = crate::rendering::charts::escape_svg_text(&name);
        let longitude =
            crate::rendering::charts::convert_decimal_to_degree_string(point.position, "3")?;
        let retrograde = if point.retrograde == Some(true) {
            " R"
        } else {
            ""
        };
        let oob = if show && point.is_out_of_bounds == Some(true) {
            " OOB"
        } else {
            ""
        };
        let declination = declination(point.declination)?;
        let sector_integer = integer(sector)?;
        let plus = grids::GAUQUELIN_PLUS_ZONES
            .iter()
            .any(|value| sector_integer == BigInt::from(*value));
        let sector_color = if plus { plus_color } else { color };
        let weight = if plus { "bold" } else { "normal" };
        let glyph_y = (glyph_scale * 24.0).trunc() as i64;
        let sign = point.sign.code();
        let glyph_scale = crate::foundation::numbers::python_float_repr(glyph_scale);
        write!(svg, "<g transform=\"translate({offset},{y})\"><text text-anchor=\"end\" x=\"55\" style=\"fill:{color}; font-size:{font}px;\">{name}</text><g transform=\"translate(58,-{glyph_y})\"><use transform=\"scale({glyph_scale})\" xlink:href=\"#{sign}\" /></g><text x=\"70\" style=\"fill:{color}; font-size:{font}px;\">{longitude}{retrograde}</text><text x=\"135\" style=\"fill:{color}; font-size:{font}px;\">{declination}{oob}</text><text text-anchor=\"end\" x=\"{sector_end}\" style=\"fill:{sector_color}; font-size:{font}px; font-weight:{weight};\">{sector:.2}</text></g>")
            .expect("writing into an owned string cannot fail");
    }
    svg.push_str("</g>");
    Ok(svg)
}
