//! Typed modern-wheel sections over borrowed points and measured cluster records.
//!
//! Longitudes and rotations are degrees; radii and row extents use the wheel's
//! 100-unit SVG frame. Placement, ink measurement and collision resolution stay
//! in their shared typed owners. No section interprets object operations.

use crate::foundation::models::ChartPoint;
use crate::foundation::numbers::float_text::Fixed;
use crate::rendering::aspect_grids::AspectListError as Error;
use crate::rendering::charts::wheel::houses;
use crate::rendering::charts::{self, ModernAspect, ModernAspectValue, escape_svg_text, svg_float};
use crate::rendering::modern_planet_ring::{self as ring, DimCluster};
use crate::rendering::modern_profiles::{
    self as profiles, ModernIndicatorConfig, ModernRowConfig, ModernScaleConfig,
};
use crate::rendering::modern_separation::{ClusterRowRadii, SeparationEntry};
use std::{collections::HashMap, fmt::Write};

fn at<T>(values: &[T], index: usize) -> Result<&T, Error> {
    values
        .get(index)
        .ok_or(Error::Index("list index out of range"))
}
fn angle(value: f64, seventh: f64) -> f64 {
    crate::foundation::angles::normalize_degree((value - seventh) + 180.0)
}
/// Preserve separate scalar sine/cosine operations for unrounded glyph centers.
/// The angle is radians; infinity retains the public math-domain error. These
/// shared call boundaries prevent release-only sin/cos fusion, not precision loss.
fn trig(value: f64) -> Result<(f64, f64), Error> {
    if value.is_infinite() {
        return Err(Error::Value("math domain error"));
    }
    use crate::rendering::charts::wheel::aspect_line::{scalar_cosine, scalar_sine};
    Ok((scalar_sine(value), scalar_cosine(value)))
}
fn owner_attr(owner: Option<&str>) -> String {
    owner.map_or_else(String::new, |owner| format!(" kr:horoscope=\"{owner}\""))
}
fn house_spans(values: &[f64]) -> Result<([f64; 12], [bool; 12]), Error> {
    let values: [f64; 12] = values
        .get(..12)
        .ok_or(Error::Index("list index out of range"))?
        .try_into()
        .expect("checked twelve cusp entries");
    Ok(crate::foundation::angles::house_spans(&values))
}
fn wheel_cusps(values: Option<&[f64]>, seventh: f64) -> Vec<f64> {
    values.map_or_else(
        || {
            (0..36)
                .map(|i| (360.0 - i as f64 * 10.0).rem_euclid(360.0))
                .collect()
        },
        |values| values.iter().map(|v| angle(*v, seventh)).collect(),
    )
}

/// Width in degrees of one cusp reading at the supplied uniform scale.
pub(crate) fn cusp_span(scale: f64) -> Result<f64, Error> {
    Ok((2.0 * charts::MODERN_CUSP_TEXT_OFFSET_DEGREES) * scale
        + charts::label_separation_degrees(
            crate::rendering::glyph_metrics::estimate_text_width(
                "59'",
                charts::MODERN_CUSP_FONT_SIZE * scale,
            ),
            charts::MODERN_R_CUSP_OUTER - 2.75,
            0.4,
        )?)
}

/// Alternating radial lanes only where neighboring cusp readings overlap.
pub(crate) fn cusp_lanes(angles: &[f64], band: f64) -> Vec<Option<bool>> {
    let count = angles.len();
    let mut lanes: Vec<Option<bool>> = vec![None; count];
    if count < 2 {
        return lanes;
    }
    let gaps = (0..count)
        .map(|i| ((angles[(i + 1) % count] - angles[i] + 180.0).rem_euclid(360.0) - 180.0).abs())
        .collect::<Vec<_>>();
    let tight = gaps.iter().map(|gap| *gap < band).collect::<Vec<_>>();
    if !tight.iter().any(|v| *v) {
        return lanes;
    }
    let start = (0..count)
        .find(|i| !tight[(i + count - 1) % count])
        .unwrap_or_else(|| {
            let mut largest = 0;
            for i in 1..count {
                if (angles[i] - angles[(i + count - 1) % count]).rem_euclid(360.0)
                    > (angles[largest] - angles[(largest + count - 1) % count]).rem_euclid(360.0)
                {
                    largest = i;
                }
            }
            largest
        });
    for step in 0..count {
        let index = (start + step) % count;
        let previous = (index + count - 1) % count;
        lanes[index] = if tight[previous] && lanes[previous].is_some() {
            Some(!lanes[previous].expect("checked preceding lane"))
        } else if tight[index] || tight[previous] {
            Some(false)
        } else {
            None
        };
    }
    lanes
}

/// Cusp annulus, measured degree/sign/minute readings and intercepted signs.
pub(crate) fn cusp_ring(
    houses: &[&ChartPoint],
    seventh: f64,
    background: bool,
    owner: Option<&str>,
) -> Result<String, Error> {
    let mut out = format!(
        "<g kr:node=\"CuspRing\">\n<path d=\"{}\" fill=\"{}\" fill-rule=\"evenodd\"/>\n",
        ring::modern_annulus_path(charts::MODERN_R_CUSP_OUTER, charts::MODERN_R_CUSP_INNER)?,
        ring::MODERN_COLOR_BACKGROUND
    );
    let angles = houses
        .iter()
        .map(|p| angle(p.abs_pos, seventh))
        .collect::<Vec<_>>();
    let count = angles.len();
    let gaps = if count == 12 {
        house_spans(&angles)?.0.to_vec()
    } else if count > 1 {
        (0..count)
            .map(|i| {
                ((angles[(i + 1) % count] - angles[i] + 180.0).rem_euclid(360.0) - 180.0).abs()
            })
            .collect()
    } else {
        vec![360.0]
    };
    let nominal = cusp_span(1.0)?;
    let shrink = gaps.iter().copied().fold(f64::INFINITY, f64::min) / nominal;
    let ink = crate::rendering::glyph_ink_metrics::fallback_sign_ink().1
        * charts::MODERN_CUSP_GLYPH_SCALE;
    let text = crate::rendering::glyph_ink_metrics::fallback_text_ink().1
        / crate::rendering::glyph_ink_metrics::TEXT_INK_REFERENCE_FONT_SIZE
        * charts::MODERN_CUSP_FONT_SIZE;
    let stagger = (charts::MODERN_CUSP_LABEL_Y
        - charts::MODERN_CUSP_RING_MARGIN
        - charts::MODERN_CUSP_LANE_GUTTER / 2.0)
        / (ink + (ink + text) / 2.0);
    let lane_offset = charts::MODERN_CUSP_LABEL_Y - charts::MODERN_CUSP_RING_MARGIN - ink * stagger;
    let fit = if shrink >= 1.0 {
        1.0
    } else if shrink >= stagger {
        shrink
    } else {
        let two = (0..count)
            .map(|i| gaps[i] + gaps[(i + 1) % count])
            .fold(f64::INFINITY, f64::min);
        stagger.min(charts::MODERN_CUSP_MIN_SCALE.max(two / nominal))
    };
    let round = |value| crate::foundation::numbers::round_half_even(value, 4);
    let font = svg_float(round(charts::MODERN_CUSP_FONT_SIZE * fit));
    let offset = charts::MODERN_CUSP_TEXT_OFFSET_DEGREES * fit;
    let glyph_scale = round(charts::MODERN_CUSP_GLYPH_SCALE * fit);
    let lanes = cusp_lanes(&angles, cusp_span(fit)?);
    let owner = owner_attr(owner);
    for ((house, a), lane) in houses.iter().zip(&angles).zip(lanes) {
        let label = lane.map_or(charts::MODERN_CUSP_LABEL_Y, |lane| {
            round(charts::MODERN_CUSP_LABEL_Y + if lane { lane_offset } else { -lane_offset })
        });
        let y = svg_float(label);
        let degrees = integral(house.position)?;
        let minutes = integral((house.position - degrees) * 60.0)?;
        let sign = house.sign.code();
        let upright = 90.0 + a;
        let angle_text = Fixed(*a);
        writeln!(out, "  <g kr:node=\"Cusp\" kr:absoluteposition=\"{}\" kr:signposition=\"{}\" kr:sign=\"{sign}\" kr:slug=\"{}\"{owner} transform=\"rotate(-{angle_text:.6} 50.0 50.0)\">", svg_float(house.abs_pos), svg_float(house.position), escape_svg_text(&house.name)).expect("String write");
        let direction = if *a >= 0.0 && *a < 180.0 { -1.0 } else { 1.0 };
        let minutes_offset = direction * offset;
        let degrees_offset = -minutes_offset;
        append_cusp_text(
            &mut out,
            &format!("{}'", integer_text(minutes)),
            y.as_str(),
            font.as_str(),
            minutes_offset,
            upright - minutes_offset,
        );
        let scale = svg_float(round(
            glyph_scale * profiles::modern_zodiac_cluster_scale(sign),
        ));
        let upright_text = Fixed(upright);
        write!(out, "    <g transform=\"translate(50.0 {y}) rotate({upright_text:.6}) scale({scale}) translate(-16 -16)\">\n      <use xlink:href=\"#{sign}\" fill=\"{}\" />\n    </g>\n", ring::MODERN_COLOR_TEXT).expect("String write");
        append_cusp_text(
            &mut out,
            &format!("{}º", integer_text(degrees)),
            y.as_str(),
            font.as_str(),
            degrees_offset,
            upright - degrees_offset,
        );
        out.push_str("  </g>\n");
    }
    if !background {
        for (i, sign) in charts::ZODIAC_SIGN_IDS.iter().enumerate() {
            if houses.iter().any(|h| usize::from(h.sign_num) == i) {
                continue;
            }
            let a = angle(i as f64 * 30.0 + 15.0, seventh);
            let upright = Fixed(90.0 + a);
            let angle_text = Fixed(a);
            let scale = svg_float(round(
                glyph_scale * profiles::modern_zodiac_cluster_scale(sign),
            ));
            write!(out, "<g transform=\"rotate(-{angle_text:.6} 50.0 50.0) translate(50.0 2.75) rotate({upright:.6}) scale({scale}) translate(-16 -16)\">\n  <use xlink:href=\"#{sign}\" fill=\"{}\"/>\n</g>\n", ring::MODERN_COLOR_TEXT).expect("String write");
        }
    }
    out.push_str("</g>\n");
    Ok(out)
}
fn integral(value: f64) -> Result<f64, Error> {
    if value.is_nan() {
        return Err(Error::Value("cannot convert float NaN to integer"));
    }
    if value.is_infinite() {
        return Err(Error::Overflow("cannot convert float infinity to integer"));
    }
    Ok(value.trunc())
}
fn integer_text(value: f64) -> String {
    if value == 0.0 {
        "0".to_owned()
    } else {
        format!("{value:.0}")
    }
}
fn append_cusp_text(out: &mut String, text: &str, y: &str, font: &str, offset: f64, upright: f64) {
    let [offset, upright] = [offset, upright].map(Fixed);
    writeln!(out, "    <text text-anchor=\"middle\" dominant-baseline=\"middle\" x=\"50.0\" y=\"{y}\" font-size=\"{font}\" fill=\"{}\" font-weight=\"500\" transform=\"rotate({offset:.6} 50.0 50.0) rotate({upright:.6} 50.0 {y})\">{text}</text>", ring::MODERN_COLOR_TEXT).expect("String write");
}

/// Gauquelin boundary lines and upright numbers in the outer cusp annulus.
pub(crate) fn gauquelin_cusp_ring(seventh: f64, cusps: Option<&[f64]>) -> Result<String, Error> {
    let outer = charts::MODERN_R_CUSP_OUTER;
    let inner = charts::MODERN_R_CUSP_INNER;
    let mut out = format!(
        "<path d=\"{}\" fill=\"{}\" fill-rule=\"evenodd\" stroke=\"{}\" stroke-width=\"0.25\"/>\n",
        ring::modern_annulus_path(outer, inner)?,
        ring::MODERN_COLOR_BACKGROUND,
        ring::MODERN_COLOR_STROKE
    );
    let offsets = wheel_cusps(cusps, seventh);
    let y = svg_float(charts::MODERN_CENTER - (outer + inner) / 2.0);
    for i in 0..36 {
        let a = at(&offsets, i)?;
        let angle_text = Fixed(*a);
        let angular = i % 9 == 0;
        writeln!(out, "<line x1=\"50.0\" y1=\"{}\" x2=\"50.0\" y2=\"{}\" stroke=\"{}\" stroke-width=\"{}\" transform=\"rotate(-{angle_text:.6} 50.0 50.0)\"/>", svg_float(50.0 - outer), svg_float(50.0 - inner), ring::MODERN_COLOR_CUSP, if angular { "0.6" } else { "0.3" }).expect("String write");
        let mid = houses::midpoint(&offsets, i)?;
        let mid_text = Fixed(mid);
        writeln!(out, "<text x=\"50.0\" y=\"{y}\" font-size=\"{}\" fill=\"{}\" font-weight=\"{}\" text-anchor=\"middle\" dominant-baseline=\"central\" transform=\"rotate(-{mid_text:.6} 50.0 50.0) rotate({:.6} 50.0 {y})\">{}</text>", if angular { "2.5" } else { "1.8" }, ring::MODERN_COLOR_TEXT, if angular { "bold" } else { "normal" }, Fixed(90.0 + mid), i+1).expect("String write");
    }
    Ok(out)
}

/// Thirty-six markers over the inner Gauquelin house annulus.
pub(crate) fn gauquelin_house_ring(seventh: f64, cusps: Option<&[f64]>) -> Result<String, Error> {
    let mut out = format!(
        "<path d=\"{}\" fill=\"{}\" fill-rule=\"evenodd\" stroke=\"{}\" stroke-width=\"0.15\"/>\n",
        ring::modern_annulus_path(charts::MODERN_R_HOUSE_OUTER, charts::MODERN_R_HOUSE_INNER)?,
        ring::MODERN_COLOR_HOUSE_RING,
        ring::MODERN_COLOR_STROKE
    );
    for i in 0..36 {
        let a = cusps.map_or(Ok((360.0 - i as f64 * 10.0).rem_euclid(360.0)), |c| {
            Ok(angle(*at(c, i)?, seventh))
        })?;
        let angle_text = Fixed(a);
        writeln!(out, "<line x1=\"50.0\" y1=\"{}\" x2=\"50.0\" y2=\"{}\" stroke=\"{}\" stroke-width=\"{}\" transform=\"rotate(-{angle_text:.6} 50.0 50.0)\"/>", svg_float(50.0 - charts::MODERN_R_HOUSE_OUTER), svg_float(50.0 - charts::MODERN_R_HOUSE_INNER), ring::MODERN_COLOR_CUSP, if i % 9 == 0 { "0.5" } else { "0.15" }).expect("String write");
    }
    Ok(out)
}

/// Borrowed house-number annulus parameters, in SVG wheel units.
pub(crate) struct HouseRing<'a> {
    pub cusps: &'a [f64],
    pub seventh: f64,
    pub line_inner: f64,
    pub numbers: bool,
    pub inner: f64,
    pub outer: f64,
    pub text_y: f64,
    pub owner: Option<&'a str>,
}
/// House dividers and least-movement, upright house numbers.
pub(crate) fn house_ring(input: HouseRing<'_>) -> Result<String, Error> {
    let HouseRing {
        cusps,
        seventh,
        line_inner,
        numbers,
        inner,
        outer,
        text_y,
        owner,
    } = input;
    let mut out = format!(
        "<g kr:node=\"HouseRing\">\n<path d=\"{}\" fill=\"{}\" fill-rule=\"evenodd\"/>\n",
        ring::modern_annulus_path(outer, inner)?,
        ring::MODERN_COLOR_HOUSE_RING
    );
    let angles = cusps
        .iter()
        .take(12)
        .map(|v| angle(*v, seventh))
        .collect::<Vec<_>>();
    let (spans, reversed) = house_spans(&angles)?;
    let wanted = (0..12)
        .map(|i| {
            crate::foundation::angles::normalize_degree(
                angles[i] + (if reversed[i] { -0.5 } else { 0.5 }) * spans[i],
            )
        })
        .collect::<Vec<_>>();
    let width = crate::rendering::glyph_metrics::estimate_text_width(
        "12",
        charts::MODERN_HOUSE_NUMBER_FONT_SIZE,
    );
    let placed = crate::rendering::spreading::spread_around_wheel(
        &wanted,
        charts::label_separation_degrees(width, (50.0 - text_y).max(0.1), 0.3)?,
        None,
    )?;
    let owner = owner_attr(owner);
    for (i, cusp) in cusps.iter().enumerate() {
        let a = angle(*cusp, seventh);
        let mid = at(&placed, i)?;
        let [angle_text, mid_text] = [a, *mid].map(Fixed);
        let stroke = if matches!(i + 1, 1 | 4 | 7 | 10) {
            "0.6"
        } else {
            "0.07"
        };
        writeln!(out, "<line x1=\"50.0\" y1=\"{}\" x2=\"50.0\" y2=\"{}\" stroke=\"{}\" stroke-width=\"{stroke}\" transform=\"rotate(-{angle_text:.6} 50.0 50.0)\"/>", svg_float(50.0-outer), svg_float(50.0-line_inner), ring::MODERN_COLOR_CUSP).expect("String write");
        if numbers {
            let y = svg_float(text_y);
            writeln!(out, "<g kr:node=\"HouseNumber\" kr:house=\"{}\"{owner}><text text-anchor=\"middle\" dominant-baseline=\"middle\" x=\"50.0\" y=\"{y}\" font-size=\"1.5\" fill=\"{}\" font-weight=\"500\" transform=\"rotate(-{mid_text:.6} 50.0 50.0) rotate({:.6} 50.0 {y})\">{}</text></g>", i+1, ring::MODERN_COLOR_TEXT, Fixed(90.0+mid), i+1).expect("String write");
        }
    }
    out.push_str("</g>\n");
    Ok(out)
}

fn sector_path(
    start: f64,
    end: f64,
    span: f64,
    reversed: bool,
    inner: f64,
    outer: f64,
) -> Result<String, Error> {
    let (ss, cs) = trig((-start - 90.0).to_radians())?;
    let (se, ce) = trig((-end - 90.0).to_radians())?;
    let large = u8::from(span > 180.0);
    let outer_sweep = u8::from(reversed);
    let inner_sweep = u8::from(!reversed);
    let (r, q) = (svg_float(outer), svg_float(inner));
    Ok(format!(
        "M {:.6},{:.6} A {r},{r} 0 {large},{outer_sweep} {:.6},{:.6} L {:.6},{:.6} A {q},{q} 0 {large},{inner_sweep} {:.6},{:.6} Z",
        Fixed(50.0 + outer * cs),
        Fixed(50.0 + outer * ss),
        Fixed(50.0 + outer * ce),
        Fixed(50.0 + outer * se),
        Fixed(50.0 + inner * ce),
        Fixed(50.0 + inner * se),
        Fixed(50.0 + inner * cs),
        Fixed(50.0 + inner * ss)
    ))
}
/// Clickable house sectors; crossing wedges retain widest-first paint order.
pub(crate) fn house_sectors(
    cusps: &[f64],
    seventh: f64,
    inner: f64,
    outer: f64,
    owner: Option<&str>,
) -> Result<String, Error> {
    let angles = cusps
        .iter()
        .take(12)
        .map(|v| angle(*v, seventh))
        .collect::<Vec<_>>();
    let (spans, reversed) = house_spans(&angles)?;
    let minimum = charts::MINIMUM_WEDGE_SPAN_DEGREES;
    let (angles, widened) = houses::separate(&angles, &spans, &reversed, minimum)?;
    let owner = owner_attr(owner);
    let mut sectors = Vec::with_capacity(12);
    for i in 0..12 {
        let start = angles[i];
        let mut end = angles[(i + 1) % 12];
        let mut span = widened[i];
        if span < minimum {
            span = minimum;
            end = start + if reversed[i] { -span } else { span };
        }
        let path = sector_path(start, end, span, reversed[i], inner, outer)?;
        sectors.push(format!("<g kr:node=\"HouseSector\" kr:house=\"{}\"{owner}><path d=\"{path}\" fill=\"transparent\" stroke=\"none\" pointer-events=\"all\"/></g>\n", i+1));
    }
    if houses::overlap(&spans, &reversed) {
        let mut order = (0..12).collect::<Vec<_>>();
        order.sort_by(|a, b| {
            spans[*b]
                .partial_cmp(&spans[*a])
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(b.cmp(a))
        });
        Ok(order.iter().map(|i| sectors[*i].as_str()).collect())
    } else {
        Ok(sectors.concat())
    }
}
/// Descending Gauquelin click sectors, from supplied longitudes or the 10° grid.
pub(crate) fn gauquelin_sectors(
    seventh: f64,
    cusps: Option<&[f64]>,
    inner: f64,
    outer: f64,
) -> Result<String, Error> {
    let mut out = String::new();
    for i in 0..36 {
        let (start, end, span) = if let Some(cusps) = cusps {
            let a = *at(cusps, i)?;
            let b = *at(cusps, (i + 1) % 36)?;
            (
                angle(a, seventh),
                angle(b, seventh),
                (a - b).rem_euclid(360.0),
            )
        } else {
            (
                (360.0 - i as f64 * 10.0).rem_euclid(360.0),
                (360.0 - ((i + 1) % 36) as f64 * 10.0).rem_euclid(360.0),
                10.0,
            )
        };
        let path = sector_path(start, end, span, true, inner, outer)?;
        writeln!(out,"<g kr:node=\"GauquelinSector\" kr:sector=\"{}\"><path d=\"{path}\" fill=\"transparent\" stroke=\"none\" pointer-events=\"all\"/></g>",i+1).expect("String write");
    }
    Ok(out)
}

/// Complete cluster-reading span intersecting one radial cusp line.
pub(crate) fn reading_span(
    line: f64,
    top: f64,
    bottom: f64,
    clusters: &[DimCluster],
    radii: &ClusterRowRadii,
) -> Result<Option<(f64, f64)>, Error> {
    let mut spans = Vec::new();
    for cluster in clusters {
        let Some(profile) = cluster.profile else {
            continue;
        };
        let a = cluster.display_angle;
        let gap = ((line - a + 180.0).rem_euclid(360.0) - 180.0).abs();
        if gap >= 90.0 {
            continue;
        }
        let mut here = Vec::with_capacity(5);
        for (extent, radius) in [
            (Some(profile.glyph), radii.glyph),
            (Some(profile.degrees), radii.degrees),
            (Some(profile.sign), radii.sign),
            (Some(profile.minutes), radii.minutes),
            (profile.rx, radii.rx),
        ] {
            let Some((w, h)) = extent else {
                continue;
            };
            let low = 50.0 - radius - h;
            let high = 50.0 - radius + h;
            if high > top && low < bottom {
                here.push((low, high, w, h, radius));
            }
        }
        if here.is_empty() {
            continue;
        }
        let (s, c) = trig(a.to_radians())?;
        let (gs, _) = trig(gap.to_radians())?;
        if here.iter().any(|(_, _, w, h, r)| {
            (r * gs).abs() <= w * s.abs() + h * c.abs() + ring::MODERN_CUSP_DIM_TOLERANCE
        }) {
            spans.push((
                here.iter().map(|v| v.0).fold(f64::INFINITY, f64::min),
                here.iter().map(|v| v.1).fold(f64::NEG_INFINITY, f64::max),
            ));
        }
    }
    Ok(if spans.is_empty() {
        None
    } else {
        Some((
            top.max(
                spans.iter().map(|v| v.0).fold(f64::INFINITY, f64::min)
                    - ring::MODERN_CUSP_DIM_MARGIN,
            ),
            bottom.min(
                spans.iter().map(|v| v.1).fold(f64::NEG_INFINITY, f64::max)
                    + ring::MODERN_CUSP_DIM_MARGIN,
            ),
        ))
    })
}
/// A continuous cusp line, dimmed only over complete intersecting readings.
pub(crate) fn cusp_line(
    a: f64,
    width: f64,
    outer_y: f64,
    inner_y: f64,
    clusters: &[DimCluster],
    radii: Option<&ClusterRowRadii>,
    dim: &str,
) -> Result<String, Error> {
    let (top, bottom) = if outer_y <= inner_y {
        (outer_y, inner_y)
    } else {
        (inner_y, outer_y)
    };
    let span = if clusters.is_empty() {
        None
    } else {
        radii
            .map(|r| reading_span(a, top, bottom, clusters, r))
            .transpose()?
            .flatten()
    };
    let angle_text = Fixed(a);
    let line = |y1: &dyn std::fmt::Display, y2: &dyn std::fmt::Display, ink: &str| {
        format!(
            "<line x1=\"50.0\" y1=\"{y1}\" x2=\"50.0\" y2=\"{y2}\" stroke=\"{ink}\" stroke-width=\"{}\" transform=\"rotate(-{angle_text:.6} 50.0 50.0)\"/>\n",
            svg_float(width)
        )
    };
    let Some((lo, hi)) = span else {
        return Ok(line(
            &svg_float(outer_y),
            &svg_float(inner_y),
            ring::MODERN_COLOR_CUSP,
        ));
    };
    let mut out = String::new();
    if lo > top + 0.05 {
        out.push_str(&line(
            &format_args!("{:.3}", Fixed(top)),
            &format_args!("{:.3}", Fixed(lo)),
            ring::MODERN_COLOR_CUSP,
        ));
    }
    out.push_str(&line(
        &format_args!("{:.3}", Fixed(lo)),
        &format_args!("{:.3}", Fixed(hi)),
        dim,
    ));
    if hi < bottom - 0.05 {
        out.push_str(&line(
            &format_args!("{:.3}", Fixed(hi)),
            &format_args!("{:.3}", Fixed(bottom)),
            ring::MODERN_COLOR_CUSP,
        ));
    }
    Ok(out)
}
/// Dividers crossing the planet band in supplied house order.
pub(crate) fn house_lines(
    cusps: &[f64],
    seventh: f64,
    outer: f64,
    inner: f64,
    clusters: &[DimCluster],
    radii: Option<&ClusterRowRadii>,
    dim: &str,
) -> Result<String, Error> {
    let mut out = String::new();
    for (i, cusp) in cusps.iter().enumerate() {
        out.push_str(&cusp_line(
            angle(*cusp, seventh),
            if matches!(i + 1, 1 | 4 | 7 | 10) {
                0.6
            } else {
                0.07
            },
            outer,
            inner,
            clusters,
            radii,
            dim,
        )?);
    }
    Ok(out)
}
/// Gauquelin dividers crossing the planet band.
pub(crate) fn gauquelin_lines(
    cusps: Option<&[f64]>,
    seventh: f64,
    outer: f64,
    inner: f64,
    clusters: &[DimCluster],
    radii: Option<&ClusterRowRadii>,
    dim: &str,
) -> Result<String, Error> {
    let mut out = String::new();
    for i in 0..36 {
        let a = cusps.map_or(Ok((360.0 - i as f64 * 10.0).rem_euclid(360.0)), |c| {
            Ok(angle(*at(c, i)?, seventh))
        })?;
        out.push_str(&cusp_line(
            a,
            if i % 9 == 0 { 0.6 } else { 0.07 },
            outer,
            inner,
            clusters,
            radii,
            dim,
        )?);
    }
    Ok(out)
}

/// Borrowed planet-ring inputs, resolved once before layout begins.
pub(crate) struct PlanetRing<'a> {
    pub points: &'a [&'a ChartPoint],
    pub colors: &'a HashMap<String, Option<String>>,
    pub seventh: f64,
    pub houses: &'a [f64],
    pub min_separation: f64,
    pub inner: f64,
    pub outer: f64,
    pub fill: &'a str,
    pub line_outer: f64,
    pub line_inner: f64,
    pub rows: ModernRowConfig,
    pub scales: ModernScaleConfig,
    pub indicator: Option<ModernIndicatorConfig>,
    pub owner: Option<&'a str>,
    pub gauquelin: bool,
    pub cusps: Option<&'a [f64]>,
    pub background: bool,
    pub motion: bool,
    pub content_aware: bool,
    pub dim: &'a str,
}
/// Draw a band, its dimmed dividers, clusters and tethers using one placement.
pub(crate) fn planet_ring(input: PlanetRing<'_>) -> Result<String, Error> {
    let PlanetRing {
        points,
        colors,
        seventh,
        houses,
        min_separation,
        inner,
        outer,
        fill,
        line_outer,
        line_inner,
        rows,
        scales,
        indicator,
        owner,
        gauquelin,
        cusps,
        background,
        motion,
        content_aware,
        dim,
    } = input;
    let attr = owner_attr(owner.filter(|v| !v.is_empty()));
    let mut out = format!(
        "<g kr:node=\"PlanetRing\"{attr}>\n<path d=\"{}\" fill=\"{fill}\" fill-rule=\"evenodd\" stroke=\"{}\" stroke-width=\"0.25\"/>\n",
        ring::modern_annulus_path(outer, inner)?,
        ring::MODERN_COLOR_STROKE
    );
    let entries = points
        .iter()
        .map(|p| {
            Ok(SeparationEntry {
                angle: angle(p.abs_pos, seventh),
                profile: if content_aware {
                    Some(profiles::cluster_row_profile(p, scales, motion)?)
                } else {
                    None
                },
            })
        })
        .collect::<Result<Vec<_>, Error>>()?;
    let radii = ClusterRowRadii {
        glyph: 50.0 - rows.glyph_y,
        degrees: 50.0 - rows.degrees_y,
        sign: 50.0 - rows.sign_y,
        minutes: 50.0 - rows.minutes_y,
        rx: 50.0 - rows.rx_y,
    };
    let placed = crate::rendering::modern_separation::resolve_planet_collisions(
        &entries,
        min_separation,
        content_aware.then_some(&radii),
        crate::rendering::modern_separation::MODERN_DEFAULT_CLUSTER_CLEARANCE,
    )?;
    let clusters = placed
        .placed
        .iter()
        .map(|p| DimCluster {
            display_angle: p.display_angle,
            profile: entries[p.source_index].profile,
        })
        .collect::<Vec<_>>();
    out.push_str(&if gauquelin {
        gauquelin_lines(
            cusps,
            seventh,
            line_outer,
            line_inner,
            &clusters,
            Some(&radii),
            dim,
        )?
    } else {
        house_lines(
            houses,
            seventh,
            line_outer,
            line_inner,
            &clusters,
            Some(&radii),
            dim,
        )?
    });
    for entry in &placed.placed {
        let point = points[entry.source_index];
        let key = point
            .name
            .to_lowercase()
            .replace(' ', "_")
            .replace(['\'', '’'], "");
        let color = colors
            .get(&key)
            .map_or(ring::MODERN_COLOR_TEXT, |v| v.as_deref().unwrap_or("None"));
        out.push_str(&ring::draw_single_planet_in_ring(
            point,
            color,
            ring::ModernPlanetGlyphLayout {
                display_angle: entry.display_angle,
                counter_rotation: entry.display_angle + 90.0,
                rows,
                scales,
                show_zodiac_background_ring: background,
                show_motion_state: motion,
            },
            owner,
        )?);
        out.push_str(&ring::draw_indicator_line(
            ring::ModernIndicatorLayout {
                real_angle: entry.angle,
                display_angle: entry.display_angle,
                start_y: indicator.map_or(profiles::MODERN_HOUSE_LINE_OUTER_Y, |v| v.start_y),
                tick_length: indicator.map_or(ring::MODERN_NATAL_INDICATOR_TICK, |v| v.tick_length),
                arc_radius: indicator.map(|v| v.arc_radius),
                start_tick_length: indicator.and_then(|v| v.start_tick_length),
            },
            &point.name,
            Some(point.abs_pos),
            owner,
        )?);
    }
    out.push_str("</g>\n");
    Ok(out)
}

/// Borrowed aspect fields, retaining metadata's declared integer/float spelling.
pub(crate) enum AspectRef<'a> {
    Computed(&'a crate::analysis::aspects::Aspect),
    Supplied(&'a ModernAspect),
}
struct AspectFields<'a> {
    name: &'a str,
    p1: f64,
    p2: f64,
    p1_text: String,
    p2_text: String,
    to: &'a str,
    from: &'a str,
    orb: String,
    degrees: String,
    diff: String,
    movement: &'a str,
}
fn metadata(v: &ModernAspectValue) -> String {
    match v {
        ModernAspectValue::Integer(v) => v.to_string(),
        ModernAspectValue::Float(v) => charts::svg_num(*v),
        ModernAspectValue::Text(v) => v.clone(),
        ModernAspectValue::Boolean(v) => if *v { "True" } else { "False" }.to_owned(),
        ModernAspectValue::None => "None".to_owned(),
    }
}
fn endpoint(v: &ModernAspectValue) -> Result<f64, Error> {
    match v {
        ModernAspectValue::Integer(v) => Ok(*v as f64),
        ModernAspectValue::Float(v) => Ok(*v),
        ModernAspectValue::Boolean(v) => Ok(f64::from(u8::from(*v))),
        _ => Err(Error::Value("modern aspect endpoints must be numeric")),
    }
}
impl<'a> AspectRef<'a> {
    fn name(&self) -> &str {
        match self {
            Self::Computed(v) => &v.aspect,
            Self::Supplied(v) => &v.aspect,
        }
    }
    fn fields(&self) -> Result<AspectFields<'a>, Error> {
        Ok(match self {
            Self::Computed(v) => AspectFields {
                name: &v.aspect,
                p1: v.p1_abs_pos,
                p2: v.p2_abs_pos,
                p1_text: charts::svg_num(v.p1_abs_pos),
                p2_text: charts::svg_num(v.p2_abs_pos),
                to: &v.p1_name,
                from: &v.p2_name,
                orb: charts::svg_num(v.orbit),
                degrees: v.aspect_degrees.to_string(),
                diff: charts::svg_num(v.diff),
                movement: v.aspect_movement.as_str(),
            },
            Self::Supplied(v) => AspectFields {
                name: &v.aspect,
                p1: endpoint(&v.p1_abs_pos)?,
                p2: endpoint(&v.p2_abs_pos)?,
                p1_text: metadata(&v.p1_abs_pos),
                p2_text: metadata(&v.p2_abs_pos),
                to: &v.p1_name,
                from: &v.p2_name,
                orb: metadata(&v.orbit),
                degrees: metadata(&v.aspect_degrees),
                diff: metadata(&v.diff),
                movement: &v.aspect_movement,
            },
        })
    }
}
/// Aspect chords and nonoverlapping glyphs, in original input order.
pub(crate) fn aspect_core(
    aspects: &[AspectRef<'_>],
    colors: &HashMap<String, Option<String>>,
    seventh: f64,
    radius: f64,
    movement: bool,
) -> Result<String, Error> {
    let mut out = format!(
        "<g kr:node=\"AspectCore\">\n<path d=\"{}\" fill=\"{}\" fill-rule=\"evenodd\"/>\n",
        ring::modern_annulus_path(radius, 0.0)?,
        ring::MODERN_COLOR_BACKGROUND
    );
    let scale = charts::MODERN_ASPECT_CORE_SCALE;
    let mut icons: Vec<(f64, f64, i32)> = Vec::new();
    for aspect in aspects {
        let Some(Some(color)) = colors.get(aspect.name()) else {
            continue;
        };
        if color.is_empty() {
            continue;
        }
        let a = aspect.fields()?;
        let (x1, y1) = ring::native_point_on_circle(angle(a.p1, seventh), radius)?;
        let (x2, y2) = ring::native_point_on_circle(angle(a.p2, seventh), radius)?;
        let sx1 = (x1 - 50.0) / scale + 50.0;
        let sy1 = (y1 - 50.0) / scale + 50.0;
        let sx2 = (x2 - 50.0) / scale + 50.0;
        let sy2 = (y2 - 50.0) / scale + 50.0;
        let mx = (sx1 + sx2) / 2.0;
        let my = (sy1 + sy2) / 2.0;
        writeln!(out,"<g kr:node=\"Aspect\" kr:aspectname=\"{}\" kr:to=\"{}\" kr:tooriginaldegrees=\"{}\" kr:from=\"{}\" kr:fromoriginaldegrees=\"{}\" kr:orb=\"{}\" kr:aspectdegrees=\"{}\" kr:planetsdiff=\"{}\" kr:aspectmovement=\"{}\" transform=\"translate(50.0 50.0) scale(0.37) translate(-50.0 -50.0)\">",escape_svg_text(a.name),escape_svg_text(a.to),a.p1_text,escape_svg_text(a.from),a.p2_text,a.orb,a.degrees,a.diff,a.movement).expect("String write");
        let dash = if movement && a.movement.to_lowercase() == "separating" {
            format!(
                " stroke-dasharray=\"{}\"",
                charts::SEPARATING_DASH_ARRAY_SCALED
            )
        } else {
            String::new()
        };
        let [sx1, sy1, sx2, sy2] = [sx1, sy1, sx2, sy2].map(Fixed);
        writeln!(out,"  <line x1=\"{sx1:.6}\" y1=\"{sy1:.6}\" x2=\"{sx2:.6}\" y2=\"{sy2:.6}\" stroke=\"{color}\" stroke-width=\"0.32\"{dash}/>").expect("String write");
        if let Some(degrees) = charts::modern_aspect_symbol_degrees(a.name)
            && !icons.iter().any(|(x, y, d)| {
                *d == degrees
                    && ((mx - x).powi(2) + (my - y).powi(2)).powf(0.5)
                        < charts::MODERN_ASPECT_ICON_COLLISION
            })
        {
            write!(out,"  <g transform=\"translate({:.6} {:.6}) rotate(90) scale(0.58) translate(-5 -5)\">\n    <use xlink:href=\"#orb{degrees}\" fill=\"{color}\"/>\n  </g>\n", Fixed(mx), Fixed(my)).expect("String write");
            icons.push((mx, my, degrees));
        }
        out.push_str("</g>\n");
    }
    out.push_str("</g>\n");
    Ok(out)
}

#[cfg(test)]
mod scalar_trig_tests {
    use super::*;

    #[inline(never)]
    fn expected_sine(radians: f64) -> f64 {
        radians.sin()
    }
    #[inline(never)]
    fn expected_cosine(radians: f64) -> f64 {
        radians.cos()
    }

    #[test]
    fn optimized_modern_trig_keeps_independent_scalar_results() {
        for index in -2880..=2880 {
            let radians = (std::f64::consts::PI * f64::from(index) / 4.0) / 180.0;
            let radians = std::hint::black_box(radians);
            let actual = trig(radians).unwrap();
            assert!(
                actual.0.to_bits() == expected_sine(radians).to_bits(),
                "scalar sine changed"
            );
            assert!(
                actual.1.to_bits() == expected_cosine(radians).to_bits(),
                "scalar cosine changed"
            );
        }
        assert!(trig(f64::INFINITY).is_err());
        let nan = trig(f64::NAN).unwrap();
        assert!(nan.0.is_nan() && nan.1.is_nan());
    }
}
