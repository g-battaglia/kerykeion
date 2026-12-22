//! Moon-disc geometry and SVG from a supplied Sun–Moon elongation.
//!
//! Angles use degrees; the fixed disc radius is ten SVG pixels. No calendar,
//! subject projection or astronomical backend is involved.

use crate::foundation::error::KerykeionError as Error;
use crate::rendering::side_grids::MoonPhaseChartParams;

/// Normalize elongation and calculate the illuminated share and terminator.
///
/// Nonfinite elongations return the existing application configuration error.
/// The modulo, radians and cosine retain the same binary64 operation order.
pub(crate) fn native_parameters(value: f64) -> Result<MoonPhaseChartParams, Error> {
    if !value.is_finite() {
        return Err(Error::InvalidConfiguration(format!(
            "Invalid degree value: {}",
            crate::foundation::numbers::python_float_repr(value)
        )));
    }
    let phase_angle = value.rem_euclid(360.0);
    let radians = phase_angle.to_radians();
    let cosine = radians.cos();
    let illuminated_fraction = (1.0 - cosine) / 2.0;
    Ok(MoonPhaseChartParams {
        phase_angle,
        illuminated_fraction: illuminated_fraction.clamp(0.0, 1.0),
        shadow_ellipse_rx: 10.0 * cosine,
    })
}

/// Build the fixed orthographic terminator path, with four-place coordinates.
fn lune(right: bool, radius: f64) -> String {
    let radius = radius.clamp(0.0, 10.0);
    let sweep = u8::from(right);
    let mut path = format!("M 20.0000 0.0000 A 10.0000 10.0000 0 0 {sweep} 20.0000 20.0000");
    if radius <= 1e-6 {
        path.push_str(" L 20.0000 0.0000 Z");
    } else {
        use std::fmt::Write;
        write!(path, " A {radius:.4} 10.0000 0 0 {sweep} 20.0000 0.0000 Z")
            .expect("writing into an owned string cannot fail");
    }
    path
}

/// Render the unchanged lunar-disc fragment from a finite elongation.
///
/// Full and new phases retain their exact visibility gates; the terminator
/// chooses its sweep from waxing and dark-share values. Invalid elongations
/// propagate the same configuration error as [`native_parameters`].
pub(crate) fn native_render(value: f64) -> Result<String, Error> {
    let params = native_parameters(value)?;
    let dark_fraction = 1.0 - params.illuminated_fraction;
    let ellipse = params.shadow_ellipse_rx.abs();
    let bright = "var(--kerykeion-chart-color-lunar-phase-1)";
    let shadow = "var(--kerykeion-chart-color-lunar-phase-0)";
    let waxing = params.phase_angle < 180.0;
    let (base, path, overlay) = if dark_fraction <= 1e-6 {
        (bright, String::new(), "")
    } else if 1.0 - dark_fraction <= 1e-6 {
        (shadow, String::new(), "")
    } else {
        let major = dark_fraction >= 0.5;
        let path = lune(if major { !waxing } else { waxing }, ellipse);
        if major {
            (bright, path, shadow)
        } else {
            (shadow, path, bright)
        }
    };
    let mut svg = format!(
        "<g transform=\"rotate(0 20 10)\">\n    <defs>\n        <clipPath id=\"moonPhaseCutOffCircle\">\n            <circle cx=\"20\" cy=\"10\" r=\"10\" />\n        </clipPath>\n    </defs>\n    <circle cx=\"20\" cy=\"10\" r=\"10\" style=\"fill: {base}\" />"
    );
    if !path.is_empty() {
        use std::fmt::Write;
        write!(svg, "\n    <path d=\"{path}\" style=\"fill: {overlay}\" clip-path=\"url(#moonPhaseCutOffCircle)\" />")
            .expect("writing into an owned string cannot fail");
    }
    svg.push_str("\n    <circle cx=\"20\" cy=\"10\" r=\"10\" style=\"fill: none; stroke: var(--kerykeion-chart-color-lunar-phase-0); stroke-width: 0.5px; stroke-opacity: 0.5\" />\n</g>");
    Ok(svg)
}
