//! Typed classic house-cusp, sector and Gauquelin wheel rendering.
//!
//! Longitudes are degrees; radii are SVG pixels. Borrowed chart points retain
//! supplied metadata, while the existing winding and spreading kernels place
//! upright labels and preserve overlapping-sector paint order.

use crate::foundation::models::ChartPoint;
use crate::foundation::numbers::float_text::Fixed;
use crate::rendering::aspect_grids::AspectListError as Error;
use crate::rendering::charts::{StateNumber, escape_svg_text, svg_float};
use crate::subjects::chart_data::ChartType;
use std::fmt::Write;

fn index<T>(values: &[T], at: usize) -> Result<&T, Error> {
    values
        .get(at)
        .ok_or(Error::Index("list index out of range"))
}
fn integral(value: f64) -> Result<f64, Error> {
    if value.is_nan() {
        return Err(Error::Value("cannot convert float NaN to integer"));
    }
    if value.is_infinite() {
        return Err(Error::Overflow("cannot convert float infinity to integer"));
    }
    let value = value.trunc();
    Ok(if value == 0.0 { 0.0 } else { value })
}
fn sub(a: StateNumber, b: StateNumber) -> Result<StateNumber, Error> {
    Ok(match (a, b) {
        (StateNumber::Integer(a), StateNumber::Integer(b)) => StateNumber::Integer(
            a.checked_sub(b)
                .ok_or(Error::Overflow("integer exceeds native signed capacity"))?,
        ),
        _ => StateNumber::Float(a.number() - b.number()),
    })
}
fn coordinate(y: bool, radius: f64, angle: f64) -> Result<f64, Error> {
    crate::rendering::charts::wheel::template::checked_coordinate(y, 0.0, radius, angle)
}
fn wheel(y: bool, radius: f64, drop: f64, angle: f64) -> Result<f64, Error> {
    Ok(coordinate(y, radius - drop, angle)? + drop)
}
fn spans(cusps: &[f64]) -> Result<([f64; 12], [bool; 12]), Error> {
    let values: [f64; 12] = cusps
        .get(..12)
        .ok_or(Error::Index("list index out of range"))?
        .try_into()
        .expect("checked twelve cusp entries");
    Ok(crate::foundation::angles::house_spans(&values))
}

/// Half-widths in degrees of upright house-number labels on a given radius.
/// Nonpositive radii retain the original zero-width early return.
pub(crate) fn half_extents(angles: &[f64], radius: f64) -> Result<Vec<f64>, Error> {
    let arc = ((2.0 * std::f64::consts::PI) * radius) / 360.0;
    if arc <= 0.0 {
        return Ok(vec![0.0; angles.len()]);
    }
    let height = (crate::rendering::charts::HOUSE_NUMBER_FONT_SIZE
        * crate::rendering::charts::DIGIT_CAP_HEIGHT_RATIO)
        / 2.0;
    angles
        .iter()
        .enumerate()
        .map(|(i, angle)| {
            let width = crate::rendering::glyph_metrics::estimate_text_width(
                &(i + 1).to_string(),
                crate::rendering::charts::HOUSE_NUMBER_FONT_SIZE,
            ) / 2.0;
            let radians = angle.to_radians();
            if radians.is_infinite() {
                return Err(Error::Value("math domain error"));
            }
            let left = width * radians.sin().abs();
            let reach = left + height * radians.cos().abs();
            Ok((reach + crate::rendering::charts::HOUSE_NUMBER_GUTTER / 2.0) / arc)
        })
        .collect()
}

fn placed(
    houses: &[&ChartPoint],
    first: &[&ChartPoint],
    radius: f64,
    outer: bool,
    seventh: Option<f64>,
) -> Result<Vec<f64>, Error> {
    let cusps = houses
        .iter()
        .take(12)
        .map(|h| {
            if outer {
                Ok(h.abs_pos)
            } else {
                integral(h.abs_pos)
            }
        })
        .collect::<Result<Vec<_>, _>>()?;
    let (widths, directions) = spans(&cusps)?;
    let zero = if let Some(seventh) = seventh {
        -integral(seventh)?
    } else if outer {
        -index(first, 6)?.abs_pos
    } else {
        -integral(index(first, 6)?.abs_pos)?
    };
    let zero = if !outer && zero == 0.0 { 0.0 } else { zero };
    let wanted = (0..12)
        .map(|i| {
            let factor = if directions[i] { -0.5 } else { 0.5 };
            (zero + cusps[i]) + factor * widths[i]
        })
        .collect::<Vec<_>>();
    let radius = if 1.0 > radius { 1.0 } else { radius };
    let extents = half_extents(&wanted, radius)?;
    crate::rendering::spreading::spread_around_wheel(&wanted, 0.0, Some(&extents))
}

/// Pixel radii and orientation option for classic cusp geometry.
#[derive(Clone, Copy, Debug)]
pub struct ClassicCuspLayout {
    /// Main wheel radius in pixels.
    pub radius: f64,
    /// Offset in pixels of the first structural circle.
    pub c1: f64,
    /// Offset in pixels of the third structural circle.
    pub c3: f64,
    /// Whether house numbers sit on the external-view lane.
    pub external: bool,
}

/// CSS inks for the primary and optional secondary classic cusp lines.
#[derive(Clone, Copy, Debug)]
pub struct ClassicCuspPalette<'a> {
    /// Default primary cusp ink.
    pub standard: &'a str,
    /// Ascendant, midheaven, descendant and imum coeli inks, in order.
    pub axis: [&'a str; 4],
    /// Secondary cusp ink for a dual wheel.
    pub transit: Option<&'a str>,
}

/// Borrowed cusp inputs for both classic wheel variants.
pub(crate) struct CuspInput<'a> {
    pub radius: f64,
    pub first: &'a [&'a ChartPoint],
    pub second: Option<&'a [&'a ChartPoint]>,
    pub numbers: Option<&'a [u8]>,
    pub standard: &'a str,
    pub transit: Option<&'a str>,
    pub axis: [&'a str; 4],
    pub c1: f64,
    pub c3: f64,
    pub kind: ChartType,
    pub external: bool,
    pub seventh: Option<f64>,
}
fn cusp_header(output: &mut String, house: &ChartPoint, owner: u8) {
    write!(output,"<g kr:node=\"Cusp\" kr:absoluteposition=\"{}\" kr:signposition=\"{}\" kr:sign=\"{}\" kr:slug=\"{}\" kr:horoscope=\"{owner}\">", svg_float(house.abs_pos), svg_float(house.position), house.sign.code(), escape_svg_text(&house.name)).expect("writing into an owned string cannot fail");
}

/// Draw the same twelve primary cusps, with optional outer-wheel cusps.
/// Missing dual inputs retain the application error; short lists and scalar
/// conversion failures retain the existing checked rendering errors.
pub(crate) fn cusps(input: CuspInput<'_>) -> Result<String, Error> {
    let CuspInput {
        radius: r,
        first,
        second,
        numbers,
        standard,
        transit,
        axis,
        c1,
        c3,
        kind,
        external,
        seventh,
    } = input;
    let dual = crate::rendering::charts::is_dual_chart_type(kind);
    let number_drop = if external {
        100.0
    } else if dual {
        84.0
    } else {
        48.0
    };
    let first_placed = placed(first, first, r - number_drop, false, seventh)?;
    let second_placed = second
        .map(|second| placed(second, first, r - 8.0, true, None))
        .transpose()?
        .unwrap_or_default();
    let mut output = String::new();
    for i in 0..12 {
        let drop = if dual { 160.0 } else { c3 };
        let offset_radius = if dual { 72.0 } else { c1 };
        let seventh = match seventh {
            Some(v) => v,
            None => index(first, 6)?.abs_pos,
        };
        let offset = -integral(seventh)? + integral(index(first, i)?.abs_pos)?;
        let offset = if offset == 0.0 { 0.0 } else { offset };
        let x1 = wheel(false, r, drop, offset)?;
        let y1 = wheel(true, r, drop, offset)?;
        let x2 = wheel(false, r, offset_radius, offset)?;
        let y2 = wheel(true, r, offset_radius, offset)?;
        let text_offset = *index(&first_placed, i)?;
        let color = match i {
            0 => axis[0],
            9 => axis[1],
            6 => axis[2],
            3 => axis[3],
            _ => standard,
        };
        let number = if let Some(numbers) = numbers {
            usize::from(*index(numbers, i)?)
        } else {
            i + 1
        };
        if dual {
            let (Some(second), Some(transit)) = (second, transit) else {
                return Err(Error::Application(crate::foundation::error::KerykeionError::InvalidConfiguration("second_subject_houses_list or transit_house_cusp_color is None for dual-wheel chart".into())));
            };
            let zero = 360.0 - index(first, 6)?.abs_pos;
            let offset = (zero + index(second, i)?.abs_pos).rem_euclid(360.0);
            let tx1 = wheel(false, r, 36.0, offset)?;
            let ty1 = wheel(true, r, 36.0, offset)?;
            let tx2 = coordinate(false, r, offset)?;
            let ty2 = coordinate(true, r, offset)?;
            let text = *index(&second_placed, i)?;
            let t_color = if matches!(i, 0 | 9 | 6 | 3) {
                color
            } else {
                transit
            };
            let xt = wheel(false, r, 8.0, text)?;
            let yt = wheel(true, r, 8.0, text)?;
            let opacity = if kind == ChartType::Transit {
                "0"
            } else {
                ".4"
            };
            write!(output,"<g kr:node=\"HouseNumber\" kr:house=\"{number}\" kr:horoscope=\"1\"><text style=\"fill: var(--kerykeion-chart-color-house-number); fill-opacity: {opacity}; font-size: 14px\"><tspan x=\"{}\" y=\"{}\">{number}</tspan></text></g>",svg_float(xt-3.0),svg_float(yt+3.0)).expect("writing into an owned string cannot fail");
            let opacity = if kind == ChartType::Transit {
                "0"
            } else {
                ".3"
            };
            cusp_header(&mut output, index(second, i)?, 1);
            write!(output,"<line x1='{}' y1='{}' x2='{}' y2='{}' style='stroke: {t_color}; stroke-width: 1px; stroke-opacity:{opacity};'/></g>",svg_float(tx1),svg_float(ty1),svg_float(tx2),svg_float(ty2)).expect("writing into an owned string cannot fail");
        }
        let xt = wheel(false, r, number_drop, text_offset)?;
        let yt = wheel(true, r, number_drop, text_offset)?;
        cusp_header(&mut output, index(first, i)?, 0);
        write!(output,"<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" style=\"stroke: {color}; stroke-width: 1px; stroke-dasharray:3,2; stroke-opacity:.4;\"/></g><g kr:node=\"HouseNumber\" kr:house=\"{number}\" kr:horoscope=\"0\"><text style=\"fill: var(--kerykeion-chart-color-house-number); fill-opacity: .6; font-size: 14px\"><tspan x=\"{}\" y=\"{}\">{number}</tspan></text></g>",svg_float(x1),svg_float(y1),svg_float(x2),svg_float(y2),svg_float(xt-3.0),svg_float(yt+3.0)).expect("writing into an owned string cannot fail");
    }
    Ok(output)
}

/// Separate collapsed wedges only when their common winding can tile the ring.
pub(crate) fn separate(
    boundaries: &[f64],
    widths: &[f64],
    directions: &[bool],
    minimum: f64,
) -> Result<(Vec<f64>, Vec<f64>), Error> {
    let unchanged = || (boundaries.to_vec(), widths.to_vec());
    let deficit = crate::rendering::spreading::compensated_sum(
        widths
            .iter()
            .copied()
            .filter(|v| *v < minimum)
            .map(|v| minimum - v),
    );
    if deficit <= 0.0 {
        return Ok(unchanged());
    }
    let Some(first_direction) = directions.first() else {
        return Ok(unchanged());
    };
    if directions.iter().any(|v| v != first_direction) {
        return Ok(unchanged());
    }
    let surplus = crate::rendering::spreading::compensated_sum(
        widths
            .iter()
            .copied()
            .filter(|v| *v > minimum)
            .map(|v| v - minimum),
    );
    if surplus <= deficit {
        return Ok(unchanged());
    }
    let shrink = 1.0 - deficit / surplus;
    let adjusted = widths
        .iter()
        .map(|v| {
            if *v <= minimum {
                minimum
            } else {
                minimum + (*v - minimum) * shrink
            }
        })
        .collect::<Vec<_>>();
    let step = if *first_direction { -1.0 } else { 1.0 };
    let mut rebuilt = vec![*index(boundaries, 0)?];
    for span in adjusted.iter().take(adjusted.len().saturating_sub(1)) {
        rebuilt.push(rebuilt.last().copied().expect("initial boundary exists") + step * span);
    }
    Ok((rebuilt, adjusted))
}

/// Whether winding disagreement or the measured span sum requires paint ordering.
pub(crate) fn overlap(widths: &[f64], directions: &[bool]) -> bool {
    let Some(first) = directions.first() else {
        return true;
    };
    if directions.iter().any(|v| v != first) {
        return true;
    }
    (crate::rendering::spreading::compensated_sum(widths.iter().copied()) - 360.0).abs()
        > crate::configuration::settings::HOUSE_WINDING_TOLERANCE_DEGREES
}

/// Descending midpoint between a supplied sector and the next of 36 sectors.
pub(crate) fn midpoint(offsets: &[f64], at: usize) -> Result<f64, Error> {
    let a = *index(offsets, at)?;
    let b = *index(offsets, (at + 1) % 36)?;
    let span = (a - b).rem_euclid(360.0);
    Ok((b + span / 2.0).rem_euclid(360.0))
}
fn offsets(seventh: f64, cusps: Option<&[f64]>) -> Vec<f64> {
    cusps.map_or_else(
        || (0..36).map(|i| -180.0 - (i as f64 * 10.0)).collect(),
        |cusps| cusps.iter().map(|cusp| -seventh + cusp).collect(),
    )
}
fn coordinates(
    radius: StateNumber,
    outer: StateNumber,
    inner: StateNumber,
    start: f64,
    end: f64,
) -> Result<[f64; 8], Error> {
    let outer_drop = sub(radius, outer)?.number();
    let inner_drop = sub(radius, inner)?.number();
    let mut result = [0.0; 8];
    for (i, (r, drop, angle)) in [
        (outer, outer_drop, start),
        (outer, outer_drop, end),
        (inner, inner_drop, start),
        (inner, inner_drop, end),
    ]
    .into_iter()
    .enumerate()
    {
        result[i * 2] = coordinate(false, r.number(), angle)? + drop;
        result[i * 2 + 1] = coordinate(true, r.number(), angle)? + drop;
    }
    Ok(result)
}
fn path(
    outer: StateNumber,
    inner: StateNumber,
    large: u8,
    outer_sweep: u8,
    inner_sweep: u8,
    coords: [f64; 8],
) -> String {
    let [x0, y0, x1, y1, x2, y2, x3, y3] = coords.map(svg_float);
    let outer = outer.text();
    let inner = inner.text();
    format!(
        "M {x0},{y0} A {outer},{outer} 0 {large},{outer_sweep} {x1},{y1} L {x3},{y3} A {inner},{inner} 0 {large},{inner_sweep} {x2},{y2} Z"
    )
}

/// Draw the supplied or equally divided Gauquelin boundaries and number labels.
pub(crate) fn gauquelin(
    radius: f64,
    inner: f64,
    outer: f64,
    seventh: f64,
    color: &str,
    cusps: Option<&[f64]>,
) -> Result<String, Error> {
    let offsets = offsets(seventh, cusps);
    let mut output = String::new();
    for i in 0..36 {
        let offset = *index(&offsets, i)?;
        let x1 = wheel(false, radius, outer, offset)?;
        let y1 = wheel(true, radius, outer, offset)?;
        let x2 = wheel(false, radius, inner, offset)?;
        let y2 = wheel(true, radius, inner, offset)?;
        let quadrant = i % 9 == 0;
        let width = svg_float(if quadrant { 1.8 } else { 0.6 });
        let opacity = svg_float(if quadrant { 1.0 } else { 0.7 });
        let [x1, y1, x2, y2] = [x1, y1, x2, y2].map(Fixed);
        writeln!(output,"<line x1=\"{x1:.2}\" y1=\"{y1:.2}\" x2=\"{x2:.2}\" y2=\"{y2:.2}\" style=\"stroke:{color}; stroke-width:{width}px; stroke-opacity:{opacity}; pointer-events:none;\" />").expect("writing into an owned string cannot fail");
        let middle = midpoint(&offsets, i)?;
        let text_radius = (radius - inner) + (inner - outer) * 0.5;
        let x = coordinate(false, text_radius, middle)? + (radius - text_radius);
        let y = coordinate(true, text_radius, middle)? + (radius - text_radius);
        let font = if quadrant { 8 } else { 6 };
        let weight = if quadrant { "bold" } else { "normal" };
        let [x, y] = [x, y].map(Fixed);
        writeln!(output,"<text x=\"{x:.2}\" y=\"{y:.2}\" style=\"fill:{color}; font-size:{font}px; font-weight:{weight}; opacity:0.9; text-anchor:middle; dominant-baseline:central; pointer-events:none;\">{}</text>",i+1).expect("writing into an owned string cannot fail");
    }
    Ok(output)
}

/// Draw all 36 transparent Gauquelin hit regions with their original radius kinds.
pub(crate) fn gauquelin_hits(
    radius: StateNumber,
    c1: StateNumber,
    c3: StateNumber,
    seventh: f64,
    cusps: Option<&[f64]>,
) -> Result<String, Error> {
    let outer = sub(radius, c1)?;
    let inner = sub(radius, c3)?;
    let offsets = offsets(seventh, cusps);
    let mut output = String::new();
    for i in 0..36 {
        let start = *index(&offsets, i)?;
        let end = *index(&offsets, (i + 1) % 36)?;
        let d = path(
            outer,
            inner,
            0,
            1,
            0,
            coordinates(radius, outer, inner, start, end)?,
        );
        write!(output,"<g kr:node=\"GauquelinSector\" kr:sector=\"{}\"><path d=\"{d}\" style=\"fill: transparent; stroke: none; pointer-events: all;\"/></g>",i+1).expect("writing into an owned string cannot fail");
    }
    Ok(output)
}

/// Declared house-sector inputs, keeping integer and floating radii distinct.
pub struct SectorInput<'a> {
    /// Main wheel radius in pixels, preserving its integer or float kind.
    pub radius: StateNumber,
    /// Ordered ecliptic cusp longitudes in degrees.
    pub cusps: &'a [f64],
    /// Single-wheel first-circle offset in pixels.
    pub c1: StateNumber,
    /// Single-wheel third-circle offset in pixels.
    pub c3: StateNumber,
    /// Chart variant, selecting the existing single or dual sector layout.
    pub kind: ChartType,
    /// Optional horoscope metadata for the wedge owner.
    pub owner: Option<&'a str>,
    /// Override for the seventh-cusp orientation in degrees.
    pub seventh: Option<f64>,
    /// Optional dual-wheel outer offset in pixels.
    pub outer_offset: Option<StateNumber>,
    /// Optional dual-wheel inner offset in pixels.
    pub inner_offset: Option<StateNumber>,
    /// Whether the cusp placement uses whole-degree offsets.
    pub quantize: bool,
}

/// Draw the twelve clickable house wedges in their existing winding/paint order.
pub fn sectors(input: SectorInput<'_>) -> Result<String, Error> {
    let SectorInput {
        radius,
        cusps,
        c1,
        c3,
        kind,
        owner,
        seventh,
        outer_offset,
        inner_offset,
        quantize,
    } = input;
    let seventh = match seventh {
        Some(v) => v,
        None => *index(cusps, 6)?,
    };
    let (outer, inner) = if crate::rendering::charts::is_dual_chart_type(kind) {
        (
            sub(radius, outer_offset.unwrap_or(StateNumber::Integer(72)))?,
            sub(radius, inner_offset.unwrap_or(StateNumber::Integer(160)))?,
        )
    } else {
        (sub(radius, c1)?, sub(radius, c3)?)
    };
    let boundaries = cusps
        .iter()
        .take(12)
        .map(|cusp| {
            if quantize {
                let result = -integral(seventh)? + integral(*cusp)?;
                Ok(if result == 0.0 { 0.0 } else { result })
            } else {
                Ok(-seventh + cusp)
            }
        })
        .collect::<Result<Vec<_>, Error>>()?;
    let (drawn, directions) = spans(&boundaries)?;
    let (true_spans, _) = spans(cusps)?;
    let (boundaries, widths) = separate(
        &boundaries,
        &drawn,
        &directions,
        crate::rendering::charts::MINIMUM_WEDGE_SPAN_DEGREES,
    )?;
    let mut parts = Vec::with_capacity(12);
    for (i, &reverse) in directions.iter().enumerate() {
        let start = *index(&boundaries, i)?;
        let mut end = *index(&boundaries, (i + 1) % 12)?;
        let mut span = *index(&widths, i)?;
        if span < crate::rendering::charts::MINIMUM_WEDGE_SPAN_DEGREES {
            span = crate::rendering::charts::MINIMUM_WEDGE_SPAN_DEGREES;
            end = start + if reverse { -span } else { span };
        }
        let coords = coordinates(radius, outer, inner, start, end)?;
        let (outer_sweep, inner_sweep) = if reverse { (1, 0) } else { (0, 1) };
        let d = path(
            outer,
            inner,
            u8::from(span > 180.0),
            outer_sweep,
            inner_sweep,
            coords,
        );
        let owner = owner
            .filter(|owner| !owner.is_empty())
            .map_or_else(String::new, |owner| format!(" kr:horoscope=\"{owner}\""));
        parts.push(format!("<g kr:node=\"HouseSector\" kr:house=\"{}\"{owner}><path d=\"{d}\" style=\"fill: transparent; stroke: none; pointer-events: all;\"/></g>",i+1));
    }
    if overlap(&drawn, &directions) {
        let mut order = (0..12).collect::<Vec<_>>();
        order.sort_by(|a, b| {
            true_spans[*b]
                .partial_cmp(&true_spans[*a])
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| b.cmp(a))
        });
        Ok(order.into_iter().map(|i| parts[i].as_str()).collect())
    } else {
        Ok(parts.concat())
    }
}
