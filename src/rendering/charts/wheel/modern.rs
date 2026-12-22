//! Typed single- and dual-wheel orchestration over the shared SVG sections.
//!
//! Each input is already admitted at the public boundary. Borrowed points,
//! metadata and settings live through one synchronous render; no host values,
//! namespace lookups or executable policies participate in built-in rendering.

use crate::foundation::models::ChartPoint;
use crate::rendering::aspect_grids::AspectListError as Error;
use crate::rendering::charts::{self, GlyphSize};
use crate::rendering::modern_planet_ring as ring;
use crate::rendering::modern_profiles::{self as profiles, ModernClusterRing};
use std::{collections::HashMap, fmt::Write};

/// Typed SVG sections shared by public helpers and complete wheel rendering.
pub mod sections;

/// The second wheel of a dual chart, or the single wheel's sector convention.
pub(crate) enum WheelKind<'a> {
    Single {
        gauquelin: bool,
        cusps: Option<&'a [f64]>,
    },
    Dual {
        second: &'a [&'a ChartPoint],
        chart_type: &'a str,
    },
}
/// Complete borrowed inputs for one modern wheel. Longitudes are degrees and
/// all size/profile coordinates use the renderer's 100-unit SVG frame.
pub(crate) struct Wheel<'a> {
    pub points: &'a [&'a ChartPoint],
    pub houses: &'a [&'a ChartPoint],
    pub aspects: &'a [sections::AspectRef<'a>],
    pub point_colors: &'a HashMap<String, Option<String>>,
    pub aspect_colors: &'a HashMap<String, Option<String>>,
    pub seventh: f64,
    pub background: bool,
    pub motion: bool,
    pub movement: bool,
    pub glyph_size: GlyphSize,
    pub kind: WheelKind<'a>,
}

/// Build the concentric layers in paint order with the same typed profiles
/// used by the public planet-ring helpers. Checked geometry errors propagate
/// from the section that consumes the corresponding input.
pub(crate) fn render(input: Wheel<'_>) -> Result<String, Error> {
    let Wheel {
        points,
        houses,
        aspects,
        point_colors,
        aspect_colors,
        seventh,
        background,
        motion,
        movement,
        glyph_size,
        kind,
    } = input;
    let size_attr = if glyph_size == GlyphSize::Medium {
        String::new()
    } else {
        format!(" kr:glyphsize=\"{}\"", glyph_size.as_str())
    };
    let mut out = match &kind {
        WheelKind::Single { .. } => format!(
            "<g kr:node=\"ModernHoroscope\"{size_attr} font-family=\"{}\" transform=\"rotate(-90 50.0 50.0)\">\n",
            charts::CHART_TEXT_FONT_FAMILY
        ),
        WheelKind::Dual { chart_type, .. } => format!(
            "<g kr:node=\"ModernDualHoroscope\" kr:charttype=\"{chart_type}\"{size_attr} font-family=\"{}\" transform=\"rotate(-90 50.0 50.0)\">\n",
            charts::CHART_TEXT_FONT_FAMILY
        ),
    };
    if background {
        out.push_str(&ring::native_zodiac_background(seventh)?);
        let scale = charts::MODERN_ZODIAC_BG_SCALE;
        let tx = charts::MODERN_CENTER * (1.0 - scale);
        let ty = charts::MODERN_CENTER * (1.0 - scale);
        writeln!(
            out,
            "<g transform=\"translate({tx:.6} {ty:.6}) scale({scale:.6})\">"
        )
        .expect("String write");
    }
    writeln!(out,"<circle fill=\"{}\" r=\"50.0\" cx=\"50.0\" cy=\"50.0\" stroke=\"{}\" stroke-width=\"0.15\"/>",ring::MODERN_COLOR_BACKGROUND,ring::MODERN_COLOR_STROKE).expect("String write");
    let (gauquelin, cusps) = match &kind {
        WheelKind::Single { gauquelin, cusps } => (*gauquelin, *cusps),
        WheelKind::Dual { .. } => (false, None),
    };
    out.push_str(&if gauquelin {
        sections::gauquelin_cusp_ring(seventh, cusps)?
    } else {
        sections::cusp_ring(houses, seventh, background, Some("0"))?
    });
    out.push_str(&ring::native_ruler_ring());
    let house_degrees = houses.iter().map(|h| h.abs_pos).collect::<Vec<_>>();
    match kind {
        WheelKind::Single { .. } => {
            let profile = profiles::cluster_profile(glyph_size, ModernClusterRing::Natal);
            out.push_str(&sections::planet_ring(sections::PlanetRing {
                points,
                colors: point_colors,
                seventh,
                houses: &house_degrees,
                min_separation: profile.min_separation,
                inner: charts::MODERN_R_PLANET_INNER,
                outer: charts::MODERN_R_PLANET_OUTER,
                fill: ring::MODERN_COLOR_PLANET_RING,
                line_outer: profiles::MODERN_HOUSE_LINE_OUTER_Y,
                line_inner: ring::MODERN_HOUSE_LINE_INNER_Y,
                rows: profile.planet_y_config(),
                scales: profile.scale_config(),
                indicator: profile.indicator_config(),
                owner: None,
                gauquelin,
                cusps,
                background,
                motion,
                content_aware: true,
                dim: ring::MODERN_COLOR_CUSP_DIM,
            })?);
            out.push_str(&if gauquelin {
                sections::gauquelin_house_ring(seventh, cusps)?
            } else {
                sections::house_ring(sections::HouseRing {
                    cusps: &house_degrees,
                    seventh,
                    line_inner: charts::MODERN_R_HOUSE_INNER,
                    numbers: true,
                    inner: charts::MODERN_R_HOUSE_INNER,
                    outer: charts::MODERN_R_HOUSE_OUTER,
                    text_y: charts::MODERN_HOUSE_TEXT_Y,
                    owner: Some("0"),
                })?
            });
            out.push_str(&if gauquelin {
                sections::gauquelin_sectors(
                    seventh,
                    cusps,
                    charts::MODERN_R_HOUSE_INNER,
                    charts::MODERN_R_CUSP_OUTER,
                )?
            } else {
                sections::house_sectors(
                    &house_degrees,
                    seventh,
                    charts::MODERN_R_HOUSE_INNER,
                    charts::MODERN_R_CUSP_OUTER,
                    None,
                )?
            });
            out.push_str(&sections::aspect_core(
                aspects,
                aspect_colors,
                seventh,
                charts::MODERN_R_ASPECT,
                movement,
            )?);
        }
        WheelKind::Dual { second, .. } => {
            for (points, which, outer) in [
                (second, ModernClusterRing::DualOuter, true),
                (points, ModernClusterRing::DualInner, false),
            ] {
                let profile = profiles::cluster_profile(glyph_size, which);
                out.push_str(&sections::planet_ring(sections::PlanetRing {
                    points,
                    colors: point_colors,
                    seventh,
                    houses: &house_degrees,
                    min_separation: profile.min_separation,
                    inner: if outer {
                        charts::MODERN_SYN_R_OUTER_PLANET_INNER
                    } else {
                        charts::MODERN_SYN_R_INNER_PLANET_INNER
                    },
                    outer: if outer {
                        charts::MODERN_SYN_R_OUTER_PLANET_OUTER
                    } else {
                        charts::MODERN_SYN_R_INNER_PLANET_OUTER
                    },
                    fill: if outer {
                        ring::MODERN_COLOR_OUTER_PLANET_RING
                    } else {
                        ring::MODERN_COLOR_PLANET_RING
                    },
                    line_outer: if outer {
                        ring::MODERN_SYN_HOUSE_LINE_OUTER_Y1
                    } else {
                        ring::MODERN_SYN_HOUSE_LINE_INNER_Y1
                    },
                    line_inner: if outer {
                        ring::MODERN_SYN_HOUSE_LINE_OUTER_Y2
                    } else {
                        ring::MODERN_SYN_HOUSE_LINE_INNER_Y2
                    },
                    rows: profile.planet_y_config(),
                    scales: profile.scale_config(),
                    indicator: profile.indicator_config(),
                    owner: Some(if outer { "1" } else { "0" }),
                    gauquelin: false,
                    cusps: None,
                    background,
                    motion,
                    content_aware: true,
                    dim: if outer {
                        ring::MODERN_COLOR_CUSP_DIM_OUTER
                    } else {
                        ring::MODERN_COLOR_CUSP_DIM
                    },
                })?);
            }
            out.push_str(&sections::house_ring(sections::HouseRing {
                cusps: &house_degrees,
                seventh,
                line_inner: charts::MODERN_SYN_R_ASPECT,
                numbers: true,
                inner: charts::MODERN_SYN_R_HOUSE_INNER,
                outer: charts::MODERN_SYN_R_HOUSE_OUTER,
                text_y: 36.0,
                owner: Some("0"),
            })?);
            out.push_str(&sections::house_sectors(
                &house_degrees,
                seventh,
                charts::MODERN_SYN_R_HOUSE_INNER,
                charts::MODERN_R_CUSP_OUTER,
                Some("0"),
            )?);
            out.push_str(&sections::aspect_core(
                aspects,
                aspect_colors,
                seventh,
                charts::MODERN_SYN_R_ASPECT,
                movement,
            )?);
        }
    }
    if background {
        out.push_str("</g>\n");
    }
    out.push_str("</g>\n");
    Ok(out)
}
