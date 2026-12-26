//! Typed classic-wheel point placement, glyphs and degree indicators.
//!
//! Points and display rows are borrowed for one render. The shared angle,
//! coordinate, state-metadata and text kernels own all calculations; this module
//! preserves sorted paint order and the established circular crowd layout.

use crate::foundation::models::ChartPoint;
use crate::rendering::aspect_grids::AspectListError as Error;
use crate::rendering::charts::{self, escape_svg_text, svg_float};
use crate::subjects::chart_data::ChartType;
use std::fmt::Write;

/// Borrowed display fields shared by canonical settings and supplied rows.
#[derive(Clone, Copy)]
pub(crate) struct Setting<'a> {
    pub name: &'a str,
    pub label: &'a str,
    pub color: &'a str,
    pub glyph: Option<&'a str>,
}
fn dual(kind: ChartType) -> bool {
    matches!(
        kind,
        ChartType::Transit
            | ChartType::Synastry
            | ChartType::DualReturnChart
            | ChartType::Progression
    )
}
fn house(name: &str) -> bool {
    crate::foundation::enums::HouseName::ORDERED
        .iter()
        .any(|v| v.as_str() == name)
}
/// Refuse only an absent secondary channel on a chart that requires it.
pub(crate) fn validate(kind: ChartType, present: bool) -> Result<(), Error> {
    if dual(kind) && !present {
        return Err(Error::Application(
            crate::foundation::error::KerykeionError::InvalidConfiguration(format!(
                "Secondary celestial points are required for {} charts",
                kind.as_str()
            )),
        ));
    }
    Ok(())
}
fn coordinate(y: bool, radius: f64, angle: f64) -> Result<f64, Error> {
    crate::rendering::charts::wheel::template::checked_coordinate(y, 0.0, radius, angle)
}
fn wheel(y: bool, radius: f64, drop: f64, angle: f64) -> Result<f64, Error> {
    Ok(coordinate(y, radius - drop, angle)? + drop)
}
fn integral(value: f64) -> Result<f64, Error> {
    if value.is_nan() {
        return Err(Error::Value("cannot convert float NaN to integer"));
    }
    if value.is_infinite() {
        return Err(Error::Overflow("cannot convert float infinity to integer"));
    }
    Ok(if value == 0.0 { 0.0 } else { value.trunc() })
}
fn offset(seventh: f64, position: f64, adjustment: f64) -> Result<f64, Error> {
    let v = -integral(seventh)? + integral(position + adjustment)?;
    Ok(if v == 0.0 { 0.0 } else { v })
}
fn sorted(positions: &[f64], count: usize, keep: impl Fn(usize) -> bool) -> Vec<usize> {
    let mut rows = (0..count).filter(|i| keep(*i)).collect::<Vec<_>>();
    rows.sort_by(|a, b| {
        positions[*a]
            .partial_cmp(&positions[*b])
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.cmp(b))
    });
    rows
}

/// Original circular indicator groups, preserving their rotation and input IDs.
fn indicator_groups(indices: &[usize], positions: &[f64]) -> Result<Vec<Vec<usize>>, Error> {
    let count = indices.len();
    if count < 2 {
        return Ok(Vec::new());
    }
    let close = (0..count)
        .map(|i| {
            Ok(charts::degree_difference(
                positions[indices[i]],
                positions[indices[(i + 1) % count]],
            )? <= charts::INDICATOR_GROUPING_THRESHOLD)
        })
        .collect::<Result<Vec<_>, Error>>()?;
    if close.iter().all(|v| *v) {
        return Ok(vec![indices.to_vec()]);
    }
    let start = (0..count)
        .find(|i| !close[(i + count - 1) % count])
        .expect("at least one open boundary");
    let mut groups = Vec::new();
    let mut current = vec![indices[start]];
    for step in 0..count {
        let i = (start + step) % count;
        if close[i] {
            current.push(indices[(i + 1) % count]);
        } else {
            if current.len() > 1 {
                groups.push(current);
            }
            current = vec![indices[(i + 1) % count]];
        }
    }
    Ok(groups)
}
fn apply_indicator_group(group: &[usize], adjustments: &mut [f64], secondary: bool) {
    let fixed = match (secondary, group.len()) {
        (false, 2) => Some(&[-1.5, 1.5][..]),
        (false, 3) => Some(&[-2.0, 0.0, 2.0][..]),
        (false, 4) => Some(&[-3.0, -1.0, 1.0, 3.0][..]),
        (true, 2) => Some(&[-1.0, 1.0][..]),
        (true, 3) => Some(&[-1.5, 0.0, 1.5][..]),
        (true, 4) => Some(&[-2.0, -1.0, 1.0, 2.0][..]),
        _ => None,
    };
    if let Some(values) = fixed {
        for (index, value) in group.iter().zip(values) {
            adjustments[*index] = *value;
        }
    } else if group.len() >= 5 {
        let middle = (group.len() - 1) as f64 / 2.0;
        let spread = if secondary { 1.0 } else { 1.5 };
        for (i, index) in group.iter().enumerate() {
            adjustments[*index] = (i as f64 - middle) * spread;
        }
    }
}
fn indicator_adjustments(
    positions: &[f64],
    settings: &[Setting<'_>],
    kind: ChartType,
    secondary: bool,
) -> Result<Vec<f64>, Error> {
    let indices = sorted(positions, settings.len().min(positions.len()), |i| {
        kind != ChartType::Transit || !house(settings[i].name)
    });
    let mut result = vec![0.0; settings.len()];
    for group in indicator_groups(&indices, positions)? {
        apply_indicator_group(&group, &mut result, secondary);
    }
    Ok(result)
}
/// Indicator spacing over supplied longitudes, aligned with input order.
pub(crate) fn indicator_offsets(positions: &[f64], secondary: bool) -> Result<Vec<f64>, Error> {
    let indices = sorted(positions, positions.len(), |_| true);
    let mut result = vec![0.0; positions.len()];
    for group in indicator_groups(&indices, positions)? {
        apply_indicator_group(&group, &mut result, secondary);
    }
    Ok(result)
}

#[derive(Clone, Copy)]
struct Neighbors {
    previous: f64,
    next: f64,
}
fn two(group: &[usize], neighbors: &[Neighbors], adjustments: &mut [f64], threshold: f64) {
    let a = group[0];
    let b = group[1];
    let previous = (a + neighbors.len() - 1) % neighbors.len();
    let next = (b + 1) % neighbors.len();
    let twice = 2.0 * threshold;
    if neighbors[a].previous > twice && neighbors[b].next > twice {
        adjustments[a] = -(threshold - neighbors[a].next) / 2.0;
        adjustments[b] = (threshold - neighbors[a].next) / 2.0;
    } else if neighbors[a].previous > twice {
        adjustments[a] = -threshold;
    } else if neighbors[b].next > twice {
        adjustments[b] = threshold;
    } else if neighbors[previous].previous > 2.4 * threshold
        && neighbors[next].next > 2.4 * threshold
    {
        adjustments[previous] = neighbors[a].previous - threshold * 2.0;
        adjustments[a] = -threshold * 0.5;
        adjustments[next] = -(neighbors[b].next - threshold * 2.0);
        adjustments[b] = threshold * 0.5;
    } else if neighbors[previous].previous > twice {
        adjustments[previous] = neighbors[a].previous - threshold * 2.5;
        adjustments[a] = -threshold * 1.2;
    } else if neighbors[next].next > twice {
        adjustments[next] = -(neighbors[b].next - threshold * 2.5);
        adjustments[b] = threshold * 1.2;
    }
}
fn many(group: &[usize], neighbors: &[Neighbors], adjustments: &mut [f64], threshold: f64) {
    let first = group[0];
    let last = group[group.len() - 1];
    let mut available = neighbors[first].previous;
    for i in group {
        available += neighbors[*i].next;
    }
    let needed = 3.0 * threshold + (1.2 * (group.len() - 1) as f64 * threshold);
    let leftover = available - needed;
    let before = neighbors[first].previous;
    let after = neighbors[last].next;
    let start = if before > needed * 0.5 && after > needed * 0.5 {
        before - needed * 0.5
    } else {
        let edge = before + after;
        if edge != 0.0 {
            (leftover / edge) * before
        } else {
            before
        }
    };
    let step = if available > needed {
        adjustments[first] = start - neighbors[first].previous + (1.5 * threshold);
        1.2 * threshold
    } else {
        let step = available / (group.len() + 1) as f64;
        adjustments[first] = step - neighbors[first].previous;
        step
    };
    for pair in group.windows(2) {
        adjustments[pair[1]] = step + adjustments[pair[0]] - neighbors[pair[0]].next;
    }
}
/// Sorted-position adjustments from the established circular planet crowd rule.
/// The resulting slots correspond to the supplied sorted indices, not point IDs.
fn planet_offsets(
    positions: &[f64],
    indices: &[usize],
    settings_count: usize,
    diagnostics: Option<(&[Setting<'_>], &DiagnosticSink<'_>)>,
) -> Result<Vec<f64>, Error> {
    let count = indices.len();
    let mut result = vec![0.0; settings_count];
    if count == 0 {
        return Ok(result);
    }
    let neighbors = (0..count)
        .map(|i| {
            if count == 1 {
                Ok(Neighbors {
                    previous: 360.0,
                    next: 360.0,
                })
            } else {
                Ok(Neighbors {
                    previous: charts::degree_difference(
                        positions[indices[(i + count - 1) % count]],
                        positions[indices[i]],
                    )?,
                    next: charts::degree_difference(
                        positions[indices[(i + 1) % count]],
                        positions[indices[i]],
                    )?,
                })
            }
        })
        .collect::<Result<Vec<_>, Error>>()?;
    let mut start = 0;
    for i in 1..count {
        if neighbors[i].previous > neighbors[start].previous {
            start = i;
        }
    }
    let mut groups: Vec<Vec<usize>> = Vec::new();
    let mut opened = false;
    for step in 0..count {
        let i = (start + step) % count;
        if neighbors[i].next < charts::PLANET_GROUPING_THRESHOLD {
            if opened {
                groups.last_mut().expect("open crowd").push(i);
            } else {
                opened = true;
                groups.push(vec![i]);
            }
        } else {
            if opened {
                groups.last_mut().expect("open crowd").push(i);
            }
            opened = false;
        }
    }
    for group in &groups {
        if group.len() == 2 {
            two(
                group,
                &neighbors,
                &mut result,
                charts::PLANET_GROUPING_THRESHOLD,
            );
        } else if group.len() >= 3 {
            many(
                group,
                &neighbors,
                &mut result,
                charts::PLANET_GROUPING_THRESHOLD,
            );
        }
    }
    if let Some((settings, sink)) = diagnostics
        && !groups.is_empty()
    {
        sink(&charts::ClassicLayoutDiagnostic {
            message: "Layout overlap groups".to_owned(),
        })?;
        for (ordinal, group) in groups.iter().enumerate() {
            let entries = group
                .iter()
                .map(|slot| {
                    format!(
                        "{}({:.2})",
                        settings[indices[*slot]].label, positions[indices[*slot]]
                    )
                })
                .collect::<Vec<_>>();
            sink(&charts::ClassicLayoutDiagnostic {
                message: format!("  group {}: {}", ordinal + 1, entries.join(" ")),
            })?;
        }
    }
    Ok(result)
}
/// Public collision helper projection from sorted slots back to original IDs.
pub(crate) fn collision_adjustments(
    positions: &[f64],
    secondary: Option<bool>,
) -> Result<Vec<f64>, Error> {
    if let Some(secondary) = secondary {
        return indicator_offsets(positions, secondary);
    }
    let indices = sorted(positions, positions.len(), |_| true);
    let adjusted = planet_offsets(positions, &indices, positions.len(), None)?;
    let mut result = vec![0.0; positions.len()];
    for (i, index) in indices.iter().enumerate() {
        result[*index] = adjusted[i];
    }
    Ok(result)
}

/// Position and display settings for a classic point glyph.
pub struct PointGlyph<'a> {
    /// Canonical point metadata and motion state.
    pub point: &'a ChartPoint,
    /// Horizontal glyph coordinate in pixels.
    pub x: f64,
    /// Vertical glyph coordinate in pixels.
    pub y: f64,
    /// SVG glyph scale factor.
    pub scale: f64,
    /// Configured point name used to resolve the fallback glyph.
    pub name: &'a str,
    /// Optional horoscope identifier for the glyph.
    pub owner: Option<&'a str>,
    /// Explicit symbol identifier, defaulting to the configured point glyph.
    pub glyph: Option<&'a str>,
    /// Whether to emit station-state metadata and ink.
    pub motion: bool,
}

/// Generate the SVG group for one dual-wheel point glyph.
///
/// The glyph centre lands exactly at `(x, y)`: the wrapping translate
/// cancels the half-offset the symbol's own coordinate system imposes, and
/// the inner `scale` wrapper doubles the `use` coordinates back. A stopping
/// body takes the bottom-right foot with its `SR`/`SD` mark when
/// `show_motion_state` is set (a station wins that spot over the ℞, which
/// is the rarer and more specific event); otherwise a retrograde body keeps
/// the ℞.
///
/// Port of `draw_planets._generate_point_svg`. `setting_name` is the
/// settings-row name (glyph fallback identity); the `kr:slug` echoes the
/// point's own name, like the source. `horoscope_id` is `"0"` (inner) or
/// `"1"` (outer).
/// # Errors
///
/// Propagates the original zero-scale division and checked numeric failures
/// from the shared borrowed point/collision owner before later SVG emission.
pub fn point_svg(input: PointGlyph<'_>) -> Result<String, Error> {
    let PointGlyph {
        point,
        x,
        y,
        scale,
        name,
        owner,
        glyph,
        motion,
    } = input;
    let retro = point.retrograde == Some(true);
    let owner = owner
        .filter(|v| !v.is_empty())
        .map_or_else(String::new, |v| format!(" kr:horoscope=\"{v}\""));
    let gauq = point.gauquelin_sector.map_or_else(String::new, |v| {
        format!(" kr:gauquelinsector=\"{}\"", svg_float(v))
    });
    let glyph = glyph.filter(|v| !v.is_empty()).unwrap_or_else(|| {
        if point.point_type == crate::foundation::points::PointType::House {
            name
        } else {
            charts::resolve_glyph_id(name)
        }
    });
    let mut out = format!(
        "<g kr:node=\"ChartPoint\" kr:house=\"{}\" kr:sign=\"{}\" kr:absoluteposition=\"{}\" kr:signposition=\"{}\" kr:slug=\"{}\"{retro_attr}{owner}{gauq}{} kr:cx=\"{}\" kr:cy=\"{}\" transform=\"translate(-{},-{}) scale({})\"><use x=\"{}\" y=\"{}\" xlink:href=\"#{glyph}\" />",
        point.house.map_or("None", |h| h.as_str()),
        point.sign.code(),
        svg_float(point.abs_pos),
        svg_float(point.position),
        escape_svg_text(&point.name),
        charts::point_state_attributes(point),
        svg_float(x),
        svg_float(y),
        svg_float(12.0 * scale),
        svg_float(12.0 * scale),
        svg_float(scale),
        svg_float(x * divide(1.0, scale)?),
        svg_float(y * divide(1.0, scale)?),
        retro_attr = if retro { " kr:retrograde=\"true\"" } else { "" }
    );
    append_marker(
        &mut out,
        x * divide(1.0, scale)? + 22.0,
        y * divide(1.0, scale)? + 18.0,
        point,
        motion,
        retro,
    );
    out.push_str("</g>");
    Ok(out)
}
fn divide(a: f64, b: f64) -> Result<f64, Error> {
    if b == 0.0 {
        Err(Error::ZeroDivision("float division by zero"))
    } else {
        Ok(a / b)
    }
}
fn append_marker(out: &mut String, x: f64, y: f64, point: &ChartPoint, motion: bool, retro: bool) {
    let station = if motion {
        point.motion_state.and_then(charts::station_label)
    } else {
        None
    };
    if let Some(station) = station {
        write!(out,"<text x=\"{}\" y=\"{}\" style=\"fill: var(--kerykeion-color-warning); font-size: 11px; font-weight: bold;\">{station}</text>",svg_float(x),svg_float(y+6.0)).expect("String write");
    } else if retro {
        write!(
            out,
            "<g transform=\"translate({},{}) scale(0.55)\"><use xlink:href=\"#retrograde\" /></g>",
            svg_float(x),
            svg_float(y)
        )
        .expect("String write");
    }
}

/// Geometry and metadata for a point's external-view connectors.
pub struct ExternalConnector<'a> {
    /// Main wheel radius in pixels.
    pub radius: f64,
    /// Third-circle offset in pixels.
    pub third: f64,
    /// Glyph-lane offset in pixels.
    pub lane: f64,
    /// Unadjusted wheel angle in degrees.
    pub true_offset: f64,
    /// Collision-adjusted wheel angle in degrees.
    pub adjusted: f64,
    /// CSS stroke color.
    pub color: &'a str,
    /// Point name for escaped SVG metadata.
    pub name: &'a str,
    /// Absolute ecliptic longitude in degrees.
    pub position: f64,
}

/// Connecting lines joining a point's true position to its spread-adjusted
/// position in external view.
///
/// Port of `draw_planets._draw_external_natal_lines`: two segments, chart
/// edge to the intermediate stop at the true offset, then on to the final
/// stop at the adjusted offset, carrying the source `kr:node`/
/// `kr:slug`/`kr:absoluteposition` metadata (the position float is the same
/// one the `ChartPoint` tag interpolates, so the attribute strings match).
/// Takes no output accumulator (callers splice the returned fragment, like
/// the source `output + ...` tail); `abs_pos` is always emitted (the source
/// `None` arm is unrepresentable through the typed callers, which always
/// pass the owning point's position).
///
/// ```rust
/// use kerykeion_core::rendering::charts::{ExternalConnector, draw_external_natal_lines};
/// let svg = draw_external_natal_lines(ExternalConnector { radius: 240.0, third: 120.0, lane: 10.0, true_offset: 100.0, adjusted: 102.0, color: "#ff0000", name: "Sun", position: 123.456 }).unwrap();
/// assert!(svg.contains("kr:node=\"ConnectingLine\""));
/// assert!(svg.contains("kr:slug=\"Sun\""));
/// assert!(svg.contains("kr:absoluteposition=\"123.456\""));
/// assert_eq!(svg.matches("<line").count(), 2);
/// ```
pub fn external_lines(input: ExternalConnector<'_>) -> Result<String, Error> {
    let ExternalConnector {
        radius,
        third,
        lane,
        true_offset,
        adjusted,
        color,
        name,
        position,
    } = input;
    let x1 = wheel(false, radius, third, true_offset)?;
    let y1 = wheel(true, radius, third, true_offset)?;
    let x2 = coordinate(false, radius - lane - 30.0, true_offset)? + lane + 30.0;
    let y2 = coordinate(true, radius - lane - 30.0, true_offset)? + lane + 30.0;
    let x3 = coordinate(false, radius - lane - 10.0, adjusted)? + lane + 10.0;
    let y3 = coordinate(true, radius - lane - 10.0, adjusted)? + lane + 10.0;
    Ok(format!(
        "<g kr:node=\"ConnectingLine\" kr:slug=\"{}\" kr:absoluteposition=\"{}\"><line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" style=\"stroke-width:1px;stroke:{color};stroke-opacity:.3;\"/>\n<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" style=\"stroke-width:1px;stroke:{color};stroke-opacity:.5;\"/>\n</g>",
        escape_svg_text(name),
        svg_float(position),
        svg_float(x1),
        svg_float(y1),
        svg_float(x2),
        svg_float(y2),
        svg_float(x2),
        svg_float(y2),
        svg_float(x3),
        svg_float(y3)
    ))
}

/// Primary or inner degree ticks and horizontal labels over admitted rows.
pub(crate) fn indicators(
    points: &[&ChartPoint],
    settings: &[Setting<'_>],
    radius: f64,
    seventh: f64,
    first: Option<f64>,
) -> Result<String, Error> {
    let positions = points.iter().map(|p| p.abs_pos).collect::<Vec<_>>();
    // This helper never filters house names, even when used by a dual chart.
    let adjustments = indicator_adjustments(&positions, settings, ChartType::Natal, false)?;
    let inner = first.is_none();
    let base = first.unwrap_or(72.0);
    let text_radius = if inner { 72.0 + 5.0 } else { base - 10.0 };
    let mut out = String::new();
    for i in 0..points.len().min(settings.len()) {
        let point = points[i];
        let setting = settings[i];
        let mut a = (360.0 - seventh) + point.abs_pos;
        if a > 360.0 {
            a -= 360.0;
        }
        let x1 = coordinate(false, radius - base + 4.0, a)? + base - 4.0;
        let y1 = coordinate(true, radius - base + 4.0, a)? + base - 4.0;
        let x2 = coordinate(false, radius - base - 4.0, a)? + base + 4.0;
        let y2 = coordinate(true, radius - base - 4.0, a)? + base + 4.0;
        let x = wheel(false, radius, text_radius, a + adjustments[i])?;
        let y = wheel(true, radius, text_radius, a + adjustments[i])?;
        let degrees = charts::convert_decimal_to_degree_string(point.position, "1")?;
        write!(out,"<g kr:node=\"Indicator\" kr:slug=\"{}\" kr:absoluteposition=\"{}\"{owner}><line class=\"{class}\" x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" style=\"stroke: {}; stroke-width: 1px; stroke-opacity:.8;\"/><g transform=\"translate({},{})\"><text text-anchor=\"middle\" dominant-baseline=\"middle\" style=\"fill: {}; font-size: {font}px;\">{degrees}</text></g></g>",escape_svg_text(setting.name),svg_float(point.abs_pos),svg_float(x1),svg_float(y1),svg_float(x2),svg_float(y2),setting.color,svg_float(x),svg_float(y),setting.color,owner=if inner {" kr:horoscope=\"0\""} else {""},class=if inner {"planet-degree-line-inner"} else {"planet-degree-line"},font=if inner {8} else {10}).expect("String write");
    }
    Ok(out)
}

/// Outer-ring glyphs and optional degree indicators. Transit alone excludes
/// house settings; glyphs remain present when indicators are disabled.
pub(crate) fn secondary_points(
    points: &[&ChartPoint],
    settings: &[Setting<'_>],
    radius: f64,
    seventh: f64,
    kind: ChartType,
    show: bool,
    motion: bool,
) -> Result<String, Error> {
    let positions = points.iter().map(|p| p.abs_pos).collect::<Vec<_>>();
    let adjustments = indicator_adjustments(&positions, settings, kind, true)?;
    let indices = sorted(&positions, settings.len().min(points.len()), |i| {
        kind != ChartType::Transit || !house(settings[i].name)
    });
    let mut out = String::new();
    let mut alternate = false;
    for i in indices {
        let point = points[i];
        let setting = settings[i];
        let lane = if alternate { 18.0 } else { 26.0 };
        alternate = !alternate;
        let mut a = (360.0 - seventh) + point.abs_pos;
        if a > 360.0 {
            a -= 360.0;
        }
        let x = wheel(false, radius, lane, a)?;
        let y = wheel(true, radius, lane, a)?;
        let glyph = setting.glyph.filter(|v| !v.is_empty()).unwrap_or_else(|| {
            if point.point_type == crate::foundation::points::PointType::House {
                setting.name
            } else {
                charts::resolve_glyph_id(setting.name)
            }
        });
        write!(out,"<g kr:node=\"ChartPoint\" kr:slug=\"{}\" kr:horoscope=\"1\" kr:house=\"{}\" kr:sign=\"{}\" kr:absoluteposition=\"{}\" kr:signposition=\"{}\"{} kr:cx=\"{}\" kr:cy=\"{}\"{retro} class=\"transit-planet-name\" transform=\"translate(-6,-6)\"><g transform=\"scale(0.5)\"><use x=\"{}\" y=\"{}\" xlink:href=\"#{glyph}\" />",escape_svg_text(setting.name),point.house.map_or("None",|h|h.as_str()),point.sign.code(),svg_float(point.abs_pos),svg_float(point.position),charts::point_state_attributes(point),svg_float(x),svg_float(y),svg_float(x*2.0),svg_float(y*2.0),retro=if point.retrograde==Some(true) {" kr:retrograde=\"true\""} else {""}).expect("String write");
        append_marker(
            &mut out,
            x * 2.0 + 22.0,
            y * 2.0 + 18.0,
            point,
            motion,
            point.retrograde == Some(true),
        );
        out.push_str("</g></g>");
        if show {
            let x1 = coordinate(false, radius + 3.0, a)? - 3.0;
            let y1 = coordinate(true, radius + 3.0, a)? - 3.0;
            let x2 = coordinate(false, radius - 3.0, a)? + 3.0;
            let y2 = coordinate(true, radius - 3.0, a)? + 3.0;
            let tx = wheel(false, radius, -9.0, a + adjustments[i])?;
            let ty = wheel(true, radius, -9.0, a + adjustments[i])?;
            let degrees = charts::convert_decimal_to_degree_string(point.position, "1")?;
            write!(out,"<g kr:node=\"Indicator\" kr:slug=\"{}\" kr:absoluteposition=\"{}\" kr:horoscope=\"1\"><line class=\"transit-planet-line\" x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" style=\"stroke: {}; stroke-width: 1px; stroke-opacity:.8;\"/><g transform=\"translate({},{})\"><text text-anchor=\"middle\" dominant-baseline=\"middle\" style=\"fill: {}; font-size: 10px;\">{degrees}</text></g></g>",escape_svg_text(setting.name),svg_float(point.abs_pos),svg_float(x1),svg_float(y1),svg_float(x2),svg_float(y2),setting.color,svg_float(tx),svg_float(ty),setting.color).expect("String write");
        }
    }
    Ok(out)
}

/// Complete point channels and geometry for one classic wheel layer.
pub(crate) struct Input<'a> {
    pub points: &'a [&'a ChartPoint],
    pub settings: &'a [Setting<'a>],
    pub secondary: Option<(&'a [&'a ChartPoint], &'a [Setting<'a>])>,
    pub layout: Layout,
}

/// Wheel geometry and the requested display layers.
#[derive(Debug, Clone, Copy)]
pub struct Layout {
    /// Radius of the wheel in SVG pixels.
    pub radius: f64,
    /// Third-circle inset in SVG pixels.
    pub third: f64,
    /// Seventh-house cusp in degrees, used as the wheel orientation.
    pub seventh: f64,
    /// Chart kind selecting the wheel arrangement.
    pub kind: ChartType,
    /// Optional first-circle inset in SVG pixels.
    pub first_circle: Option<f64>,
    /// Whether to paint the single chart's exterior glyph ring.
    pub external: bool,
    /// Whether to paint the point-degree indicators.
    pub show: bool,
    /// Whether to paint the glyphs for station and motion states.
    pub motion: bool,
}
pub(crate) type DiagnosticSink<'a> =
    dyn Fn(&charts::ClassicLayoutDiagnostic) -> Result<(), Error> + Sync + 'a;

/// Retain the Classic preparation diagnostics when its glyph layer is replaced.
/// Uses the same circular crowd owner as drawing, without producing discarded SVG.
pub(crate) fn layout_diagnostics(
    points: &[&ChartPoint],
    settings: &[Setting<'_>],
    diagnostics: &DiagnosticSink<'_>,
) -> Result<(), Error> {
    let positions = points.iter().map(|point| point.abs_pos).collect::<Vec<_>>();
    let indices = sorted(&positions, settings.len().min(points.len()), |_| true);
    planet_offsets(
        &positions,
        &indices,
        settings.len(),
        Some((settings, diagnostics)),
    )?;
    Ok(())
}
/// Render primary points, outer content and degree indicators in order.
/// Optional diagnostics run after layout, before glyph emission.
pub(crate) fn draw_with_diagnostics(
    input: Input<'_>,
    diagnostics: Option<&DiagnosticSink<'_>>,
) -> Result<String, Error> {
    let Input {
        points,
        settings,
        secondary,
        layout,
    } = input;
    let Layout {
        radius,
        third,
        seventh,
        kind,
        first_circle,
        external,
        show,
        motion,
    } = layout;
    validate(kind, secondary.is_some())?;
    let positions = points.iter().map(|p| p.abs_pos).collect::<Vec<_>>();
    let indices = sorted(&positions, settings.len().min(points.len()), |_| true);
    let adjustments = planet_offsets(
        &positions,
        &indices,
        settings.len(),
        diagnostics.map(|sink| (settings, sink)),
    )?;
    let mut out = String::new();
    for (slot, index) in indices.iter().enumerate() {
        let point = points[*index];
        let setting = settings[*index];
        let lane = if dual(kind) {
            if slot % 2 != 0 {
                charts::DUAL_CHART_PLANET_RADIUS_A
            } else {
                charts::DUAL_CHART_PLANET_RADIUS_B
            }
        } else {
            charts::single_point_radius(slot % 2 != 0, external)
        };
        let adjusted = offset(seventh, point.abs_pos, adjustments[slot])?;
        let true_offset = offset(seventh, point.abs_pos, 0.0)?;
        let x = wheel(false, radius, lane, adjusted)?;
        let y = wheel(true, radius, lane, adjusted)?;
        if external {
            out.push_str(&external_lines(ExternalConnector {
                radius,
                third,
                lane,
                true_offset,
                adjusted,
                color: setting.color,
                name: setting.name,
                position: point.abs_pos,
            })?);
        }
        out.push_str(&point_svg(PointGlyph {
            point,
            x,
            y,
            scale: if dual(kind) || external { 0.8 } else { 1.0 },
            name: setting.name,
            owner: dual(kind).then_some("0"),
            glyph: setting.glyph,
            motion,
        })?);
    }
    if matches!(
        kind,
        ChartType::Natal | ChartType::Composite | ChartType::SingleReturnChart
    ) {
        if show
            && !external
            && let Some(first) = first_circle
        {
            out.push_str(&indicators(points, settings, radius, seventh, Some(first))?);
        }
    } else if dual(kind) {
        if let Some((points, settings)) = secondary
            && !points.is_empty()
        {
            out.push_str(&secondary_points(
                points, settings, radius, seventh, kind, show, motion,
            )?);
        }
        if show {
            out.push_str(&indicators(points, settings, radius, seventh, None)?);
        }
    }
    Ok(out)
}

/// Angular clearance for a label of a given width on a positive radius.
/// Nonpositive radii and an underflowed arc retain the zero-spacing early exit.
pub(crate) fn label_separation(width: f64, radius: f64, gutter: f64) -> f64 {
    if radius <= 0.0 {
        return 0.0;
    }
    let arc = ((2.0 * std::f64::consts::PI) * radius) / 360.0;
    if arc != 0.0 {
        (width + gutter) / arc
    } else {
        0.0
    }
}
