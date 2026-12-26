//! Fixed modern-wheel geometry and background SVG.
//!
//! Angles are degrees; radii and coordinates are SVG units in the existing
//! hundred-unit wheel. Formatting and operation order match the shared renderer.

use crate::foundation::numbers::float_text::Fixed;
use crate::rendering::aspect_grids::AspectListError as Error;
use crate::rendering::charts::{
    MODERN_CENTER as CENTER, MODERN_R_RULER_INNER, MODERN_R_RULER_OUTER, MODERN_R_ZODIAC_BG_INNER,
    MODERN_R_ZODIAC_BG_OUTER, ZODIAC_SIGN_IDS, svg_float,
};
use crate::rendering::modern_planet_ring::{MODERN_COLOR_BACKGROUND, MODERN_COLOR_STROKE};
use std::fmt::Write;

/// Convert supplied degrees using the renderer's multiply-then-divide order.
pub(crate) fn radians(value: f64) -> f64 {
    value * std::f64::consts::PI / 180.0
}

/// Coordinates in the existing counterclockwise wheel convention.
/// Infinite trigonometric arguments retain the shared math-domain error.
pub(crate) fn point(angle: f64, radius: f64) -> Result<(f64, f64), Error> {
    let rad = radians(-angle - 90.0);
    if rad.is_infinite() {
        return Err(Error::Value("math domain error"));
    }
    Ok((CENTER + radius * rad.cos(), CENTER + radius * rad.sin()))
}

/// Normalize an absolute zodiac longitude relative to the seventh cusp.
pub(crate) fn wheel_angle(position: f64, seventh: f64) -> f64 {
    crate::foundation::angles::normalize_degree((position - seventh) + 180.0)
}

/// Annulus path with an optional positive inner hole, in SVG units.
pub(crate) fn annulus(outer: f64, inner: f64) -> String {
    let center = svg_float(CENTER);
    let mut path = String::new();
    for radius in [Some(outer), (inner > 0.0).then_some(inner)]
        .into_iter()
        .flatten()
    {
        let left = svg_float(CENTER - radius);
        let right = svg_float(CENTER + radius);
        let radius = svg_float(radius);
        write!(path, "M {left},{center} A {radius},{radius} 0 1,1 {right},{center} A {radius},{radius} 0 1,1 {left},{center} ")
            .expect("writing into an owned string cannot fail");
    }
    path.push('Z');
    path
}

/// Render the unchanged twelve zodiac wedges and upright sign glyphs.
/// Nonfinite trig inputs follow the same checked scalar error path.
pub(crate) fn zodiac(seventh: f64) -> Result<String, Error> {
    let mut svg = String::from("<g kr:node=\"ZodiacBackgrounds\">\n");
    let center = svg_float(CENTER);
    let inner = MODERN_R_ZODIAC_BG_INNER;
    let outer = MODERN_R_ZODIAC_BG_OUTER;
    let middle = (inner + outer) / 2.0;
    let glyph_y = svg_float(CENTER - middle);
    let inner_text = svg_float(inner);
    let outer_text = svg_float(outer);
    for (number, sign) in ZODIAC_SIGN_IDS.iter().enumerate() {
        let start = number as f64 * 30.0;
        let end = start + 30.0;
        let middle = start + 15.0;
        let start = wheel_angle(start, seventh);
        let end = wheel_angle(end, seventh);
        let middle = wheel_angle(middle, seventh);
        // The background uses the standard radians primitive; the point helper
        // above deliberately retains its separate multiply-then-divide formula.
        let start_rad = (-start - 90.0).to_radians();
        let end_rad = (-end - 90.0).to_radians();
        if start_rad.is_infinite() || end_rad.is_infinite() {
            return Err(Error::Value("math domain error"));
        }
        let ox1 = CENTER + outer * start_rad.cos();
        let oy1 = CENTER + outer * start_rad.sin();
        let ox2 = CENTER + outer * end_rad.cos();
        let oy2 = CENTER + outer * end_rad.sin();
        let ix1 = CENTER + inner * end_rad.cos();
        let iy1 = CENTER + inner * end_rad.sin();
        let ix2 = CENTER + inner * start_rad.cos();
        let iy2 = CENTER + inner * start_rad.sin();
        let counter = middle + 90.0;
        let negative_middle = -middle;
        let color = format!("var(--kerykeion-modern-zodiac-bg-{number})");
        let [ox1, oy1, ox2, oy2] = [ox1, oy1, ox2, oy2].map(Fixed);
        let [ix1, iy1, ix2, iy2] = [ix1, iy1, ix2, iy2].map(Fixed);
        let [counter, negative_middle] = [counter, negative_middle].map(Fixed);
        writeln!(
            svg,
            "  <g kr:node=\"ZodiacSign\" kr:sign=\"{sign}\" kr:signnumber=\"{number}\">"
        )
        .expect("writing into an owned string cannot fail");
        writeln!(svg, "  <path d=\"M {ox1:.6},{oy1:.6} A {outer_text},{outer_text} 0 0,0 {ox2:.6},{oy2:.6} L {ix1:.6},{iy1:.6} A {inner_text},{inner_text} 0 0,1 {ix2:.6},{iy2:.6} Z\" fill=\"{color}\" style=\"fill-opacity: var(--kerykeion-modern-zodiac-bg-opacity, 0.5)\" />")
            .expect("writing into an owned string cannot fail");
        writeln!(svg, "  <path kr:highlight=\"sign-full\" d=\"M {center},{center} L {ox1:.6},{oy1:.6} A {outer_text},{outer_text} 0 0,0 {ox2:.6},{oy2:.6} Z\" fill=\"{color}\" fill-opacity=\"0\" pointer-events=\"none\" />")
            .expect("writing into an owned string cannot fail");
        write!(svg, "  <g transform=\"rotate({negative_middle:.6} {center} {center})\">\n    <g transform=\"translate({center} {glyph_y}) rotate({counter:.6}) scale(0.09) translate(-16 -16)\">\n      <use xlink:href=\"#{sign}\" />\n    </g>\n  </g>\n  </g>\n")
            .expect("writing into an owned string cannot fail");
    }
    for radius in [inner_text, outer_text] {
        writeln!(svg, "  <circle r=\"{radius}\" cx=\"{center}\" cy=\"{center}\" fill=\"none\" stroke=\"{MODERN_COLOR_STROKE}\" stroke-width=\"0.15\"/>")
            .expect("writing into an owned string cannot fail");
    }
    svg.push_str("</g>\n");
    Ok(svg)
}

/// Render the fixed white graduated annulus with 360, 72 and 36 marks.
pub(crate) fn ruler() -> String {
    let path = annulus(MODERN_R_RULER_OUTER, MODERN_R_RULER_INNER);
    let center = svg_float(CENTER);
    let mut svg = format!(
        "<g kr:node=\"RulerRing\">\n<path d=\"{path}\" fill=\"{MODERN_COLOR_BACKGROUND}\" fill-rule=\"evenodd\" stroke=\"{MODERN_COLOR_STROKE}\" stroke-width=\"0.2\"/>\n"
    );
    for (drop, marks, dash, width) in [
        (0.15, 360.0, 0.0975, "0.3"),
        (0.35, 72.0, 0.13, "0.7"),
        (0.5, 36.0, 0.26, "1"),
    ] {
        let radius = MODERN_R_RULER_INNER + drop;
        let circumference = (2.0 * std::f64::consts::PI) * radius;
        let gap = (circumference / marks) - dash;
        let radius = svg_float(radius);
        writeln!(svg, "<circle r=\"{radius}\" cx=\"{center}\" cy=\"{center}\" fill=\"none\" stroke=\"{MODERN_COLOR_STROKE}\" stroke-dasharray=\"{dash:.4} {gap:.6}\" stroke-width=\"{width}\"/>")
            .expect("writing into an owned string cannot fail");
    }
    svg.push_str("</g>\n");
    svg
}
