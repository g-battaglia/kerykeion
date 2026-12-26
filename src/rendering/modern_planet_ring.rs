//! Planet-ring emission for the modern concentric-rings wheel.
//!
//! Source at the pin (`f7608a1` in `g-battaglia/kerykeion`, tag
//! `v6.0.3`): `kerykeion/charts/draw_modern.py` (`_draw_planet_ring`,
//! `_draw_single_planet_in_ring`, `_draw_indicator_line`,
//! `_draw_house_division_lines`, `_cusp_line_svg`, `_reading_span_on_line`,
//! `_zodiac_to_wheel_angle`, `_annulus_path` and the ring/indicator/colour
//! constants).
//!
//! A planet ring is the band that carries one subject's planet data clusters:
//! the ring background annulus, the house division lines crossing it (dimmed
//! where a reading is written across them), and one upright data cluster per
//! point — planet glyph, degrees text, sign glyph, minutes text and an
//! optional marker row — joined to its true longitude by a tether/indicator
//! line. Clusters sit at display angles resolved by
//! [`crate::rendering::modern_separation::resolve_planet_collisions`]
//! from the ink each cluster actually draws (see
//! [`crate::rendering::modern_profiles::cluster_row_profile`]); the
//! ring draws them in ascending true-angle order, like the source.
//!
//! The single wheel draws the natal ring; dual wheels draw the outer ring
//! (second subject) before the inner ring (first subject) over the shared
//! first-subject houses. Gauquelin sector lines are an explicit remainder:
//! the source threads a `gauquelin_sectors`/`gauquelin_cusps` arm through the
//! same entry point, but no caller draws a modern Gauquelin wheel yet, so
//! this module draws house division lines only.
//!
//! Numeric fidelity: operation order follows the source line by line, in
//! `f64`. Python `str(float)` renders through [`crate::rendering::charts::svg_float`],
//! fixed-decimal fields (`:.6f`, `:.10f`, `:.4f`, `:.3f`) through Rust fixed
//! precision formatting, and the source `round(..., 4)` bankers rounding
//! through the internal `round_half_even` helper.
//! The `% 360.0` floor modulo in the span test is
//! [`rem_euclid`](f64::rem_euclid), matching Python `%` on floats. The only
//! platform-sensitive inputs are `sin`/`cos` of wheel angles (host libm
//! implementations may differ by a unit in the last place); conformance
//! comparisons against the pinned Python therefore predeclare a `1e-9`
//! degree allowance on display-angle–derived output, exactly like the
//! separation-model suite.

use crate::foundation::models::ChartPoint;
use crate::foundation::numbers::float_text::Fixed;
use crate::rendering::modern_profiles::{ModernRowConfig, ModernScaleConfig};
use crate::rendering::modern_separation::ClusterRowRadii;
use std::collections::HashMap;

mod geometry;
pub(crate) use geometry::{
    point as native_point_on_circle, ruler as native_ruler_ring, zodiac as native_zodiac_background,
};

/// Planet-glyph layout box, in glyph units.
///
/// The glyph `<use>` is centred on its row by translating half a box before
/// drawing, so the symbol's own box stays centred on the cluster axis.
///
/// Port of `draw_modern.PLANET_GLYPH_BOX`.
pub const MODERN_PLANET_GLYPH_BOX: f64 = 24.0;

/// Display offset below which an indicator is a straight tick, in degrees.
///
/// A displaced cluster draws a tether arc back to its true longitude; a
/// cluster within half a degree of home draws a straight tick instead.
///
/// Port of `draw_modern.STRAIGHT_TETHER_THRESHOLD`, shared with the
/// displacement report so its "straight" population matches the renderer.
pub const MODERN_STRAIGHT_TETHER_THRESHOLD: f64 = 0.5;

/// Natal tether tick length, in wheel units.
///
/// The default `_draw_indicator_line` falls back to when a ring passes no
/// indicator config — the medium natal profile carries none, so the default
/// path reads these very numbers.
///
/// Port of `draw_modern.NATAL_INDICATOR_TICK`.
pub const MODERN_NATAL_INDICATOR_TICK: f64 = 1.075;

/// Natal tether arc drop: ruler-edge radius minus arc radius, wheel units.
///
/// Port of `draw_modern.NATAL_INDICATOR_ARC_DROP`.
pub const MODERN_NATAL_INDICATOR_ARC_DROP: f64 = 1.0;

/// Inner end of the natal house division lines, in wheel-local y.
///
/// The lines cross the planet ring from just inside the ruler
/// ([`MODERN_HOUSE_LINE_OUTER_Y`](crate::rendering::modern_profiles::MODERN_HOUSE_LINE_OUTER_Y))
/// to the house-ring boundary.
///
/// Port of `draw_modern.HOUSE_LINE_INNER_Y`.
pub const MODERN_HOUSE_LINE_INNER_Y: f64 = 28.0;

/// Outer end of the dual outer-ring division lines, in wheel-local y.
///
/// Same anchor as the natal lines: the inner edge of the ruler.
///
/// Port of `draw_modern.SYN_HOUSE_LINE_OUTER_Y1`.
pub const MODERN_SYN_HOUSE_LINE_OUTER_Y1: f64 = 5.348;

/// Inner end of the dual outer-ring division lines, at the ring boundary.
///
/// Port of `draw_modern.SYN_HOUSE_LINE_OUTER_Y2`.
pub const MODERN_SYN_HOUSE_LINE_OUTER_Y2: f64 = 20.5;

/// Outer end of the dual inner-ring division lines, at the ring boundary.
///
/// Port of `draw_modern.SYN_HOUSE_LINE_INNER_Y1`.
pub const MODERN_SYN_HOUSE_LINE_INNER_Y1: f64 = 20.5;

/// Inner end of the dual inner-ring division lines, near the house numbers.
///
/// Port of `draw_modern.SYN_HOUSE_LINE_INNER_Y2`.
pub const MODERN_SYN_HOUSE_LINE_INNER_Y2: f64 = 34.5;

/// Stroke width of angular (1, 4, 7, 10) division lines.
///
/// Port of `draw_modern.ANGULAR_STROKE_WIDTH`.
pub const MODERN_ANGULAR_STROKE_WIDTH: f64 = 0.6;

/// Stroke width of ordinary division lines.
///
/// Port of `draw_modern.NORMAL_STROKE_WIDTH`.
pub const MODERN_NORMAL_STROKE_WIDTH: f64 = 0.07;

/// Houses whose division lines draw angular-wide: 1, 4, 7 and 10.
///
/// Port of `draw_modern.ANGULAR_HOUSES`.
pub const MODERN_ANGULAR_HOUSES: [u8; 4] = [1, 4, 7, 10];

/// Ink-to-line closeness that dims a division line, in wheel units.
///
/// A hair past touching: measured ink, so a wider tolerance would dim lines
/// still visibly clear of the text.
///
/// Port of `draw_modern.CUSP_DIM_TOLERANCE`.
pub const MODERN_CUSP_DIM_TOLERANCE: f64 = 0.10;

/// Air left at each end of a dimmed division-line stretch, wheel units.
///
/// Port of `draw_modern.CUSP_DIM_MARGIN`.
pub const MODERN_CUSP_DIM_MARGIN: f64 = 0.45;

/// Fill of the natal/inner planet-ring band.
///
/// Port of `draw_modern.COLOR_PLANET_RING` (CSS variable with a neutral
/// fallback so the ring reads without a theme present).
pub const MODERN_COLOR_PLANET_RING: &str = "var(--kerykeion-modern-planet-ring, #e8e8ed)";

/// Fill of the dual outer planet-ring band.
///
/// Port of `draw_modern.COLOR_OUTER_PLANET_RING`.
pub const MODERN_COLOR_OUTER_PLANET_RING: &str =
    "var(--kerykeion-modern-planet-ring-outer, #d8d9e4)";

/// Fill of the wheel background disc.
///
/// Port of `draw_modern.COLOR_BACKGROUND` (CSS variable with a neutral
/// fallback so the wheel reads without a theme present).
pub const MODERN_COLOR_BACKGROUND: &str = "var(--kerykeion-chart-color-paper-1, #ffffff)";

/// Fill of the house-number ring band.
///
/// Port of `draw_modern.COLOR_HOUSE_RING`.
pub const MODERN_COLOR_HOUSE_RING: &str = "var(--kerykeion-modern-house-ring, #d5d5dd)";

/// Ring-outline stroke.
///
/// Port of `draw_modern.COLOR_STROKE`.
pub const MODERN_COLOR_STROKE: &str = "var(--kerykeion-modern-stroke, #b0b0bf)";

/// House/sector boundary stroke.
///
/// Port of `draw_modern.COLOR_CUSP`.
pub const MODERN_COLOR_CUSP: &str =
    "var(--kerykeion-modern-cusp, var(--kerykeion-modern-stroke, #81818d))";

/// Solid dimmed tone of a division line where a reading lies across it.
///
/// The pre-composited tone of the cusp colour over the natal-ring fill, so
/// the axis stays continuous and visible on hosts that show through the
/// chart, where a translucent dim used to vanish.
///
/// Port of `draw_modern.COLOR_CUSP_DIM`.
pub const MODERN_COLOR_CUSP_DIM: &str = "var(--kerykeion-modern-cusp-dim, #c4c4cb)";

/// Solid dimmed tone over the dual outer-ring fill.
///
/// Port of `draw_modern.COLOR_CUSP_DIM_OUTER`.
pub const MODERN_COLOR_CUSP_DIM_OUTER: &str = "var(--kerykeion-modern-cusp-dim-outer, #babac6)";

/// Default point ink.
///
/// Port of `draw_modern.COLOR_TEXT`.
pub const MODERN_COLOR_TEXT: &str = "var(--kerykeion-chart-color-paper-0, #333333)";

/// Retrograde-cluster ink.
///
/// Port of `draw_modern.COLOR_RETROGRADE`.
pub const MODERN_COLOR_RETROGRADE: &str = "var(--kerykeion-modern-retrograde, #c43a5e)";

/// Station-cluster ink.
///
/// A reader who asked to see stations should not have to tell one apart
/// from an ordinary retrograde by reading the two letters.
///
/// Port of `draw_modern.COLOR_STATIONARY`.
pub const MODERN_COLOR_STATIONARY: &str = "var(--kerykeion-modern-stationary, #c07c1e)";

/// Tether/indicator-line ink.
///
/// Port of `draw_modern.COLOR_INDICATOR`.
pub const MODERN_COLOR_INDICATOR: &str = "var(--kerykeion-modern-indicator, #8a8a9e)";

/// Wheel rotation angle of an absolute longitude, in degrees.
///
/// The wheel is oriented with the Ascendant at 9 o'clock and positions are
/// stated from the top through `rotate(−w)` transforms (the enclosing group
/// carries the global −90° rotation), so the angle is `abs − seventh + 180`
/// (mod 360): the Ascendant sits at zero, the Descendant at 180.
///
/// Port of `draw_modern._zodiac_to_wheel_angle`. This is the source wheel
/// angle used in `rotate()` transforms — not the maths-convention angle of
/// the polar helpers.
///
/// ```rust
/// use kerykeion_core::rendering::modern_planet_ring::zodiac_wheel_angle;
/// assert_eq!(zodiac_wheel_angle(0.0, 180.0).unwrap(), 0.0);
/// assert_eq!(zodiac_wheel_angle(180.0, 180.0).unwrap(), 180.0);
/// ```
/// # Errors
///
/// Propagates the shared native numeric, math-domain and indexing errors at
/// the consumed source stage; no saturating conversion or silent clamp is used.
pub fn zodiac_wheel_angle(
    abs_pos: f64,
    seventh_house_degree_ut: f64,
) -> Result<f64, crate::rendering::aspect_grids::AspectListError> {
    Ok(geometry::wheel_angle(abs_pos, seventh_house_degree_ut))
}

/// SVG path data for an annulus (donut) centred at
/// [`crate::rendering::charts::MODERN_CENTER`].
///
/// Two concentric circle subpaths with `fill-rule="evenodd"` punch the hole
/// geometrically, without SVG masks (which break under CSS transforms).
///
/// Port of `draw_modern._annulus_path`.
///
/// ```rust
/// use kerykeion_core::rendering::modern_planet_ring::modern_annulus_path;
/// let d = modern_annulus_path(44.652, 22.0).unwrap();
/// assert!(d.starts_with("M 5.347999999999999,50.0 "));
/// assert!(d.ends_with("Z"));
/// ```
/// # Errors
///
/// Propagates the shared native numeric, math-domain and indexing errors at
/// the consumed source stage; no saturating conversion or silent clamp is used.
pub fn modern_annulus_path(
    outer_r: f64,
    inner_r: f64,
) -> Result<String, crate::rendering::aspect_grids::AspectListError> {
    Ok(geometry::annulus(outer_r, inner_r))
}

/// Pixel geometry and angular placement of a modern indicator.
#[derive(Clone, Copy, Debug)]
pub struct ModernIndicatorLayout {
    /// The point's true angle in degrees.
    pub real_angle: f64,
    /// The point's displayed angle in degrees.
    pub display_angle: f64,
    /// Start position of the indicator in local SVG units.
    pub start_y: f64,
    /// Length of the end tab in local SVG units.
    pub tick_length: f64,
    /// Radius of the connecting arc. Uses the natal ring geometry when absent.
    pub arc_radius: Option<f64>,
    /// Length of the straight start tab. Uses the end tab length when absent.
    pub start_tick_length: Option<f64>,
}

/// Draw a tether/indicator line from a displaced planet to its true position.
///
/// The indicator is a thin path from a starting position, with a small arc
/// connecting to the display position when the cluster was moved. Within
/// [`MODERN_STRAIGHT_TETHER_THRESHOLD`] of home it is a straight tick of
/// `start_tick_length`; otherwise the visible dash (capped at the arc's
/// depth, never below the end tab's length) hands off to an arc of
/// `arc_radius` ending in an inward/outward end tab of `tick_length`.
///
/// `arc_radius` defaults to the ruler-edge radius minus
/// [`MODERN_NATAL_INDICATOR_ARC_DROP`]; `start_tick_length` defaults to
/// `tick_length` (the historical behaviour). `abs_pos` must be the owning
/// point's absolute position — the same float the `ChartPoint` tag
/// interpolates, so the `kr:absoluteposition` strings match exactly
/// (downstream focus code matches them by string equality). `horoscope_id`
/// (`"0"`/`"1"`) ties the indicator to its ring on dual charts.
///
/// Port of `draw_modern._draw_indicator_line`.
///
/// ```rust
/// use kerykeion_core::rendering::modern_planet_ring::{draw_indicator_line, ModernIndicatorLayout};
/// let layout = ModernIndicatorLayout {
///     real_angle: 10.0, display_angle: 10.0, start_y: 5.348, tick_length: 1.075,
///     arc_radius: None, start_tick_length: None,
/// };
/// let svg = draw_indicator_line(layout, "Sun", Some(10.0), None).unwrap();
/// assert!(svg.contains("kr:node=\"Indicator\""));
/// assert!(svg.contains("l 0 1.075"));
/// ```
/// # Errors
///
/// Propagates the shared native numeric, math-domain and indexing errors at
/// the consumed source stage; no saturating conversion or silent clamp is used.
pub fn draw_indicator_line(
    layout: ModernIndicatorLayout,
    planet_slug: &str,
    abs_pos: Option<f64>,
    horoscope_id: Option<&str>,
) -> Result<String, crate::rendering::aspect_grids::AspectListError> {
    let ModernIndicatorLayout {
        real_angle,
        display_angle,
        start_y,
        tick_length,
        arc_radius,
        start_tick_length,
    } = layout;
    use crate::rendering::charts::{
        MODERN_CENTER as CENTER, MODERN_R_PLANET_OUTER, escape_svg_text, svg_float,
    };
    use std::fmt::Write;

    let arc_radius = arc_radius.unwrap_or(MODERN_R_PLANET_OUTER - MODERN_NATAL_INDICATOR_ARC_DROP);
    let start_tick_length = start_tick_length.unwrap_or(tick_length);
    let mut out = String::with_capacity(400);
    out.push_str("<g kr:node=\"Indicator\"");
    if !planet_slug.is_empty() {
        write!(out, " kr:slug=\"{}\"", escape_svg_text(planet_slug)).expect("String write");
    }
    if let Some(position) = abs_pos {
        write!(out, " kr:absoluteposition=\"{}\"", svg_float(position)).expect("String write");
    }
    if let Some(owner) = horoscope_id {
        write!(out, " kr:horoscope=\"{owner}\"").expect("String write");
    }
    let center = svg_float(CENTER);
    let real_angle_text = Fixed(real_angle);
    writeln!(
        out,
        " transform=\"rotate(-{real_angle_text:.6} {center} {center})\">"
    )
    .expect("String write");
    let angle_diff = crate::foundation::utilities::wrap_180(display_angle - real_angle);
    if angle_diff.abs() < MODERN_STRAIGHT_TETHER_THRESHOLD {
        writeln!(out,
            "  <path d=\"M {center} {} l 0 {}\" fill=\"transparent\" stroke=\"{MODERN_COLOR_INDICATOR}\" stroke-width=\"0.1\"/>",
            svg_float(start_y), svg_float(start_tick_length),
        ).expect("String write");
    } else {
        let sweep = if angle_diff > 0.0 { 0 } else { 1 };
        let depth = (CENTER - arc_radius) - start_y;
        let deepest = if tick_length > depth {
            tick_length
        } else {
            depth
        };
        let initial_tick = if deepest < start_tick_length {
            deepest
        } else {
            start_tick_length
        };
        let arc_start_tick = crate::foundation::numbers::round_half_even(initial_tick, 4);
        // This expression intentionally differs from to_radians: the shared
        // degree helper multiplies by pi before dividing by 180.
        let radians = angle_diff * std::f64::consts::PI / 180.0;
        if radians.is_infinite() {
            return Err(crate::rendering::aspect_grids::AspectListError::Value(
                "math domain error",
            ));
        }
        let end_x = CENTER - arc_radius * radians.sin();
        let end_y = CENTER - arc_radius * radians.cos();
        let tick_sign = if tick_length >= 0.0 { 1.0 } else { -1.0 };
        let end_x_inner = CENTER - (arc_radius - tick_sign * tick_length.abs()) * radians.sin();
        let end_y_inner = CENTER - (arc_radius - tick_sign * tick_length.abs()) * radians.cos();
        let radius = svg_float(arc_radius);
        let [end_x, end_y, end_x_inner, end_y_inner] =
            [end_x, end_y, end_x_inner, end_y_inner].map(Fixed);
        writeln!(out,
            "  <path d=\"M {center} {} l 0 {} A {radius} {radius} 0 0 {sweep} {end_x:.10} {end_y:.10} L {end_x_inner:.10} {end_y_inner:.10}\" fill=\"transparent\" stroke=\"{MODERN_COLOR_INDICATOR}\" stroke-width=\"0.1\"/>",
            svg_float(start_y), svg_float(arc_start_tick),
        ).expect("String write");
    }
    out.push_str("</g>\n");
    Ok(out)
}

/// Pixel placement and optional layers of a modern planet glyph.
#[derive(Clone, Copy, Debug)]
pub struct ModernPlanetGlyphLayout {
    /// The angle at which the cluster is displayed, in degrees.
    pub display_angle: f64,
    /// Counter-rotation of the cluster, in degrees.
    pub counter_rotation: f64,
    /// Row anchors in local SVG units.
    pub rows: ModernRowConfig,
    /// Display scales for the cluster's individual rows.
    pub scales: ModernScaleConfig,
    /// Whether to paint the point's sign against its background.
    pub show_zodiac_background_ring: bool,
    /// Whether to paint the point's motion markers.
    pub show_motion_state: bool,
}

/// Draw one planet with its data cluster in the planet ring.
///
/// Elements draw in descending size order — planet glyph (outermost,
/// largest), then degrees text, zodiac sign, minutes text and the marker
/// (innermost). The cluster is counter-rotated by `counter_rotation` (`display_angle + 90`)
/// so the upright rows survive both the cluster rotation and the wheel's
/// global −90° group. A station mark takes the marker row and its ink;
/// plain retrograde takes `"RX"` in retrograde ink.
///
/// The `kr:cx`/`kr:cy` attributes carry the glyph centre in the wheel-local
/// 100-unit frame (composing the `ChartPoint` rotation, the optional
/// zodiac-background wrapper and the global −90° rotation), so every final
/// SVG carries true root-space coordinates after the drawer's rebase pass.
///
/// `rows`/`scales` are the ring's row anchors and element sizes (the same
/// ones handed to
/// [`crate::rendering::modern_profiles::cluster_row_profile`], so
/// the separation model reserves exactly what gets drawn).
///
/// Port of `draw_modern._draw_single_planet_in_ring`.
///
/// ```rust
/// use kerykeion_core::foundation::angles::point_from_degree;
/// use kerykeion_core::rendering::modern_planet_ring::{draw_single_planet_in_ring, ModernPlanetGlyphLayout};
/// use kerykeion_core::rendering::modern_profiles::{MEDIUM_NATAL_CLUSTER};
/// use kerykeion_core::foundation::points::PointType;
///
/// let point = point_from_degree(154.2, "Sun", PointType::AstrologicalPoint).unwrap();
/// let profile = MEDIUM_NATAL_CLUSTER;
/// let svg = draw_single_planet_in_ring(
///     &point, "#333333",
///     ModernPlanetGlyphLayout {
///         display_angle: 154.2, counter_rotation: 244.2,
///         rows: profile.planet_y_config(), scales: profile.scale_config(),
///         show_zodiac_background_ring: true, show_motion_state: false,
///     },
///     None,
/// ).unwrap();
/// assert!(svg.contains("kr:node=\"ChartPoint\""));
/// assert!(svg.contains("kr:node=\"Glyph\""));
/// ```
/// # Errors
///
/// Propagates the shared native numeric, math-domain and indexing errors at
/// the consumed source stage; no saturating conversion or silent clamp is used.
pub fn draw_single_planet_in_ring(
    point: &ChartPoint,
    color: &str,
    layout: ModernPlanetGlyphLayout,
    horoscope_id: Option<&str>,
) -> Result<String, crate::rendering::aspect_grids::AspectListError> {
    let ModernPlanetGlyphLayout {
        display_angle,
        counter_rotation,
        rows,
        scales,
        show_zodiac_background_ring,
        show_motion_state,
    } = layout;
    use crate::rendering::charts::{
        MODERN_CENTER as CENTER, MODERN_ZODIAC_BG_SCALE, escape_svg_text, svg_float,
    };
    use crate::rendering::modern_profiles::{
        format_modern_degrees_text, format_modern_minutes_text, modern_glyph_size_factor,
        modern_motion_marker, modern_zodiac_cluster_scale,
    };
    use std::fmt::Write;

    let degrees_text = format_modern_degrees_text(point.position)?;
    let minutes_text = format_modern_minutes_text(point.position)?;
    let sign = point.sign.code();
    let retrograde = point.retrograde == Some(true);
    let marker = modern_motion_marker(point, show_motion_state);
    let fill_color = match marker {
        Some("SR" | "SD") => MODERN_COLOR_STATIONARY,
        _ if retrograde => MODERN_COLOR_RETROGRADE,
        _ => color,
    };
    let slug = &point.name;
    let planet_id = if point.point_type == crate::foundation::points::PointType::House {
        slug.as_str()
    } else {
        crate::rendering::charts::resolve_glyph_id(slug)
    };
    let angle_rad = display_angle.to_radians();
    if angle_rad.is_infinite() {
        return Err(crate::rendering::aspect_grids::AspectListError::Value(
            "math domain error",
        ));
    }
    let dy = rows.glyph_y - CENTER;
    // Metadata centers are unrounded public coordinates. Keep the source's
    // independent scalar calls here too: pairing sin/cos under release LTO can
    // change their last bits even when the visible transform is unchanged.
    use crate::rendering::charts::wheel::aspect_line::{scalar_cosine, scalar_sine};
    let mut gx = CENTER + dy * scalar_sine(angle_rad);
    let mut gy = CENTER + dy * scalar_cosine(angle_rad);
    if show_zodiac_background_ring {
        let scale = MODERN_ZODIAC_BG_SCALE;
        let offset = CENTER * (1.0 - scale);
        gx = gx * scale + offset;
        gy = gy * scale + offset;
    }
    let glyph_cx = CENTER + (gy - CENTER);
    let glyph_cy = CENTER - (gx - CENTER);
    let center = svg_float(CENTER);
    let escaped_slug = escape_svg_text(slug);
    let mut out = String::with_capacity(1800);
    write!(out,
        "<g kr:node=\"ChartPoint\" kr:house=\"{}\" kr:sign=\"{sign}\" kr:absoluteposition=\"{}\" kr:signposition=\"{}\" kr:slug=\"{escaped_slug}\"",
        point.house.map_or("None", |house| house.as_str()), svg_float(point.abs_pos), svg_float(point.position),
    ).expect("String write");
    if retrograde {
        out.push_str(" kr:retrograde=\"true\"");
    }
    if let Some(owner) = horoscope_id.filter(|value| !value.is_empty()) {
        write!(out, " kr:horoscope=\"{owner}\"").expect("String write");
    }
    if let Some(sector) = point.gauquelin_sector {
        write!(out, " kr:gauquelinsector=\"{}\"", svg_float(sector)).expect("String write");
    }
    out.push_str(&crate::rendering::charts::point_state_attributes(point));
    writeln!(
        out,
        " kr:cx=\"{}\" kr:cy=\"{}\" transform=\"rotate(-{:.6} {center} {center})\">",
        svg_float(glyph_cx),
        svg_float(glyph_cy),
        Fixed(display_angle),
    )
    .expect("String write");
    let rotation = Fixed(counter_rotation);
    let planet_scale = scales.planet_scale_base * modern_glyph_size_factor(planet_id);
    writeln!(out,
        "  <g transform=\"translate({center} {}) rotate({rotation:.6}) scale({}) translate(-12 -12)\">\n    <use xlink:href=\"#{planet_id}\" kr:slug=\"{escaped_slug}\" kr:node=\"Glyph\" fill=\"{fill_color}\" />\n  </g>",
        svg_float(rows.glyph_y), svg_float(planet_scale),
    ).expect("String write");
    append_cluster_text(
        &mut out,
        &degrees_text,
        rows.degrees_y,
        scales.degrees_font_size,
        fill_color,
        counter_rotation,
    );
    let sign_scale = scales.sign_scale_base * modern_zodiac_cluster_scale(sign);
    writeln!(out,
        "  <g transform=\"translate({center} {}) rotate({rotation:.6}) scale({}) translate(-16 -16)\">\n    <use xlink:href=\"#{sign}\" fill=\"{fill_color}\" />\n  </g>",
        svg_float(rows.sign_y), svg_float(sign_scale),
    ).expect("String write");
    append_cluster_text(
        &mut out,
        &minutes_text,
        rows.minutes_y,
        scales.minutes_font_size,
        fill_color,
        counter_rotation,
    );
    if let Some(marker) = marker {
        append_cluster_text(
            &mut out,
            marker,
            rows.rx_y,
            scales.rx_font_size,
            fill_color,
            counter_rotation,
        );
    }
    out.push_str("</g>\n");
    Ok(out)
}

/// Emit one upright text row from the existing measured baseline correction.
fn append_cluster_text(
    out: &mut String,
    text: &str,
    y: f64,
    size: f64,
    color: &str,
    rotation: f64,
) {
    use crate::rendering::charts::{MODERN_CENTER, svg_float};
    use std::fmt::Write;
    let center = svg_float(MODERN_CENTER);
    let y = svg_float(y);
    let offset = Fixed(crate::rendering::glyph_ink_metrics::text_ink_offset(
        text, size,
    ));
    let rotation = Fixed(rotation);
    writeln!(out,
        "  <text text-anchor=\"middle\" dominant-baseline=\"middle\" x=\"{center}\" y=\"{y}\" font-size=\"{}\" fill=\"{color}\" font-weight=\"500\" transform=\"rotate({rotation:.6} {center} {y}) translate(0 {offset:.4})\">{text}</text>",
        svg_float(size),
    ).expect("String write");
}

/// One resolved cluster as the division lines see it.
///
/// Port of the `clusters` entries `_reading_span_on_line` consults: the
/// display angle plus the row ink reaches (`None` when the cluster carries
/// no profile, e.g. on the uniform-separation arm — such clusters never dim
/// a line).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DimCluster {
    /// Display angle after collision resolution, in degrees.
    pub display_angle: f64,
    /// Ink reach of each drawn row, when profiled.
    pub profile: Option<crate::rendering::modern_profiles::ClusterRowProfile>,
}

/// The stretch of a cusp line that a cluster's reading lies across.
///
/// A cusp runs radially while the readings stay upright for the reader, so
/// which side of a mark faces the line changes with the angle: on the
/// horizon the line runs the length of the reading and only the text's
/// height keeps them apart, at the Midheaven it crosses the words and their
/// width does. The projection `half_w·|sin θ| + half_h·|cos θ|` carries
/// both. All or nothing per reading: one row touching commits the whole
/// cluster, from its first mark to its last.
///
/// Returns `None` when no reading touches this segment — the common case,
/// and why an ordinary cusp draws in one piece.
///
/// Port of `draw_modern._reading_span_on_line`.
///
/// ```rust
/// use kerykeion_core::rendering::modern_planet_ring::reading_span_on_line;
/// use kerykeion_core::rendering::modern_separation::ClusterRowRadii;
/// assert_eq!(reading_span_on_line(0.0, 5.348, 28.0, &[], &ClusterRowRadii::natal()).unwrap(), None);
/// ```
/// # Errors
///
/// Propagates the shared native numeric, math-domain and indexing errors at
/// the consumed source stage; no saturating conversion or silent clamp is used.
pub fn reading_span_on_line(
    line_angle: f64,
    y_top: f64,
    y_bottom: f64,
    clusters: &[DimCluster],
    row_radii: &ClusterRowRadii,
) -> Result<Option<(f64, f64)>, crate::rendering::aspect_grids::AspectListError> {
    use crate::rendering::charts::wheel::modern::sections;
    sections::reading_span(line_angle, y_top, y_bottom, clusters, row_radii)
}

/// One cusp line, dimmed over the stretch a reading is written across.
///
/// The line is never broken: the dimmed stretch draws in `dim_stroke` — the
/// solid pre-composited tone of the cusp colour over the ring fill — so the
/// axis stays continuous and passes behind the words instead of through
/// them. Without clusters to consult it comes out whole, exactly as before.
///
/// Port of `draw_modern._cusp_line_svg`.
///
/// ```rust
/// use kerykeion_core::rendering::modern_planet_ring::cusp_line_svg;
/// let svg = cusp_line_svg(12.0, 0.6, 5.348, 28.0, &[], None, "dim").unwrap();
/// assert!(svg.contains("rotate(-12.000000 50.0 50.0)"));
/// assert!(!svg.contains("dim"));
/// ```
/// # Errors
///
/// Propagates the shared native numeric, math-domain and indexing errors at
/// the consumed source stage; no saturating conversion or silent clamp is used.
pub fn cusp_line_svg(
    cusp_angle: f64,
    stroke_width: f64,
    line_outer_y: f64,
    line_inner_y: f64,
    clusters: &[DimCluster],
    row_radii: Option<&ClusterRowRadii>,
    dim_stroke: &str,
) -> Result<String, crate::rendering::aspect_grids::AspectListError> {
    use crate::rendering::charts::wheel::modern::sections;
    sections::cusp_line(
        cusp_angle,
        stroke_width,
        line_outer_y,
        line_inner_y,
        clusters,
        row_radii,
        dim_stroke,
    )
}

/// House division lines crossing the planet ring.
///
/// Angular houses (1, 4, 7, 10) draw thicker. Each line dims over the
/// stretch a resolved cluster's reading lies across (see
/// [`reading_span_on_line`]). Takes the twelve absolute cusp longitudes
/// directly; the source reads the same floats off its house models.
///
/// Port of `draw_modern._draw_house_division_lines`.
///
/// ```rust
/// use kerykeion_core::rendering::modern_planet_ring::house_division_lines;
/// use kerykeion_core::rendering::modern_separation::ClusterRowRadii;
/// let cusps: Vec<f64> = (0..12).map(|i| i as f64 * 30.0).collect();
/// let svg = house_division_lines(&cusps, 180.0, 5.348, 28.0, &[], &ClusterRowRadii::natal(), "dim").unwrap();
/// assert_eq!(svg.matches("<line").count(), 12);
/// ```
/// # Errors
///
/// Propagates the shared native numeric, math-domain and indexing errors at
/// the consumed source stage; no saturating conversion or silent clamp is used.
pub fn house_division_lines(
    house_cusps: &[f64],
    seventh_house_degree_ut: f64,
    line_outer_y: f64,
    line_inner_y: f64,
    clusters: &[DimCluster],
    row_radii: &ClusterRowRadii,
    dim_stroke: &str,
) -> Result<String, crate::rendering::aspect_grids::AspectListError> {
    use crate::rendering::charts::wheel::modern::sections;
    sections::house_lines(
        house_cusps,
        seventh_house_degree_ut,
        line_outer_y,
        line_inner_y,
        clusters,
        Some(row_radii),
        dim_stroke,
    )
}

/// Gauquelin sector division lines crossing the planet ring.
///
/// The 36-sector replacement for [`house_division_lines`] on Gauquelin
/// charts: angular sectors (1, 10, 19, 28 — every ninth, 0-indexed) draw
/// thicker, each line dims over the stretch a resolved cluster's reading
/// lies across (see [`reading_span_on_line`]). With `gauquelin_cusps` the
/// lines follow the 36 sector-boundary longitudes; without them they fall
/// back to the descending 10° grid with the Ascendant at wheel angle 0,
/// like the source.
///
/// Port of `draw_modern._draw_gauquelin_division_lines`.
///
/// ```rust
/// use kerykeion_core::rendering::modern_planet_ring::gauquelin_division_lines;
/// use kerykeion_core::rendering::modern_separation::ClusterRowRadii;
/// let cusps: Vec<f64> = (0..36).map(|i| 300.0 - i as f64 * 10.0).collect();
/// let svg = gauquelin_division_lines(Some(&cusps), 120.0, 5.348, 28.0, &[], &ClusterRowRadii::natal(), "dim").unwrap();
/// assert_eq!(svg.matches("<line").count(), 36);
/// ```
/// # Errors
///
/// Propagates the shared native numeric, math-domain and indexing errors at
/// the consumed source stage; no saturating conversion or silent clamp is used.
pub fn gauquelin_division_lines(
    gauquelin_cusps: Option<&[f64]>,
    seventh_house_degree_ut: f64,
    line_outer_y: f64,
    line_inner_y: f64,
    clusters: &[DimCluster],
    row_radii: &ClusterRowRadii,
    dim_stroke: &str,
) -> Result<String, crate::rendering::aspect_grids::AspectListError> {
    use crate::rendering::charts::wheel::modern::sections;
    sections::gauquelin_lines(
        gauquelin_cusps,
        seventh_house_degree_ut,
        line_outer_y,
        line_inner_y,
        clusters,
        Some(row_radii),
        dim_stroke,
    )
}

/// Geometry and display options for a modern ring of planet glyphs.
#[derive(Clone, Copy, Debug)]
pub struct ModernPlanetRingLayout<'a> {
    /// Seventh-house cusp in degrees, used as the wheel orientation.
    pub seventh_house_degree_ut: f64,
    /// Ordered absolute house cusps in degrees for the division lines.
    pub house_cusps: &'a [f64],
    /// Sized row, mark, spacing and indicator geometry.
    pub profile: &'a crate::rendering::modern_profiles::ClusterProfile,
    /// Inner radius in local SVG units.
    pub ring_inner_r: f64,
    /// Outer radius in local SVG units.
    pub ring_outer_r: f64,
    /// CSS fill for the annulus.
    pub ring_fill_color: &'a str,
    /// Outer endpoint of a division line in local SVG units.
    pub line_outer_y: f64,
    /// Inner endpoint of a division line in local SVG units.
    pub line_inner_y: f64,
    /// Ring owner on dual charts.
    pub horoscope_id: Option<&'a str>,
    /// Whether to paint background sign markers.
    pub show_zodiac_background_ring: bool,
    /// Whether to paint individual motion markers.
    pub show_motion_state: bool,
    /// Whether to measure each cluster when setting the separation.
    pub content_aware_separation: bool,
    /// CSS ink of dimmed division lines behind a glyph.
    pub cusp_dim_stroke: &'a str,
    /// Whether to draw the Gauquelin sector divisions.
    pub gauquelin_sectors: bool,
    /// Optional absolute Gauquelin sector longitudes in degrees.
    pub gauquelin_cusps: Option<&'a [f64]>,
}

/// Draw the planet ring with data clusters and indicator lines.
///
/// Emits the ring background annulus, the house division lines (dimmed
/// where readings lie across them), then one data cluster plus tether per
/// point at the display angles resolved by
/// [`crate::rendering::modern_separation::resolve_planet_collisions`].
/// With `content_aware_separation`, each pair's separation derives from the
/// ink it actually draws (narrow content packs tighter, capped at the
/// profile's `min_separation`); without it, every pair takes the uniform
/// separation — the arm the measurement harness probes.
///
/// `house_cusps` are the twelve absolute cusp longitudes the division lines
/// follow (the ring's own subject houses on single wheels, the first
/// subject's on dual wheels). `profile` carries the ring's row anchors,
/// element sizes, separation ceiling and tether geometry (the same profile
/// the caller resolved from the glyph size). `colors` maps point names to
/// ink, falling back to `fallback_color` for points without a setting.
/// `horoscope_id` stamps the ring and its clusters/indicators on dual
/// wheels (`"0"` first subject, `"1"` second); single wheels pass `None`.
/// `gauquelin_sectors` with `gauquelin_cusps` swaps the 12 house division
/// lines for the 36 Gauquelin sector lines (see
/// [`gauquelin_division_lines`]); dual wheels never set it, like the
/// source.
///
/// Port of `draw_modern._draw_planet_ring`.
/// # Errors
///
/// Propagates the shared native numeric, math-domain and indexing errors at
/// the consumed source stage; no saturating conversion or silent clamp is used.
pub fn draw_planet_ring(
    points: &[&ChartPoint],
    colors: &HashMap<String, String>,
    fallback_color: &str,
    layout: ModernPlanetRingLayout<'_>,
) -> Result<String, crate::rendering::aspect_grids::AspectListError> {
    let ModernPlanetRingLayout {
        seventh_house_degree_ut,
        house_cusps,
        profile,
        ring_inner_r,
        ring_outer_r,
        ring_fill_color,
        line_outer_y,
        line_inner_y,
        horoscope_id,
        show_zodiac_background_ring,
        show_motion_state,
        content_aware_separation,
        cusp_dim_stroke,
        gauquelin_sectors,
        gauquelin_cusps,
    } = layout;
    use crate::rendering::charts::wheel::modern::sections;
    let colors = points
        .iter()
        .map(|p| {
            (
                p.name.to_lowercase().replace(' ', "_"),
                Some(
                    colors
                        .get(&p.name)
                        .map_or(fallback_color, String::as_str)
                        .to_owned(),
                ),
            )
        })
        .collect();
    sections::planet_ring(sections::PlanetRing {
        points,
        colors: &colors,
        seventh: seventh_house_degree_ut,
        houses: house_cusps,
        min_separation: profile.min_separation,
        inner: ring_inner_r,
        outer: ring_outer_r,
        fill: ring_fill_color,
        line_outer: line_outer_y,
        line_inner: line_inner_y,
        rows: profile.planet_y_config(),
        scales: profile.scale_config(),
        indicator: profile.indicator_config(),
        owner: horoscope_id,
        gauquelin: gauquelin_sectors,
        cusps: gauquelin_cusps,
        background: show_zodiac_background_ring,
        motion: show_motion_state,
        content_aware: content_aware_separation,
        dim: cusp_dim_stroke,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::foundation::angles::point_from_degree;
    use crate::foundation::points::MotionState;
    use crate::foundation::points::PointType;
    use crate::rendering::modern_profiles::{
        MEDIUM_NATAL_CLUSTER, ModernClusterRing, cluster_profile,
    };

    #[inline(never)]
    fn expected_ring_sine(radians: f64) -> f64 {
        radians.sin()
    }

    #[inline(never)]
    fn expected_ring_cosine(radians: f64) -> f64 {
        radians.cos()
    }

    #[test]
    fn optimized_ring_centers_keep_independent_scalar_results() {
        use crate::rendering::charts::{MODERN_CENTER as CENTER, MODERN_ZODIAC_BG_SCALE};

        // Exercise the actual emitter, including optional background rebasing,
        // over synthetic angles. No astronomical outputs or SVG goldens are kept.
        let point = point_from_degree(0.0, "Sun", PointType::AstrologicalPoint).unwrap();
        let rows = MEDIUM_NATAL_CLUSTER.planet_y_config();
        let scales = MEDIUM_NATAL_CLUSTER.scale_config();
        for background in [false, true] {
            for index in -2880..=2880 {
                let angle = std::hint::black_box(f64::from(index) / 4.0);
                let radians = angle.to_radians();
                let dy = rows.glyph_y - CENTER;
                let mut gx = CENTER + dy * expected_ring_sine(radians);
                let mut gy = CENTER + dy * expected_ring_cosine(radians);
                if background {
                    let scale = MODERN_ZODIAC_BG_SCALE;
                    let offset = CENTER * (1.0 - scale);
                    gx = gx * scale + offset;
                    gy = gy * scale + offset;
                }
                let expected = [CENTER + (gy - CENTER), CENTER - (gx - CENTER)];
                let svg = draw_single_planet_in_ring(
                    &point,
                    "#333333",
                    ModernPlanetGlyphLayout {
                        display_angle: angle,
                        counter_rotation: 0.0,
                        rows,
                        scales,
                        show_zodiac_background_ring: background,
                        show_motion_state: false,
                    },
                    None,
                )
                .unwrap();
                for (attribute, value) in ["kr:cx=\"", "kr:cy=\""].into_iter().zip(expected) {
                    let raw = svg
                        .split_once(attribute)
                        .unwrap()
                        .1
                        .split('"')
                        .next()
                        .unwrap();
                    let actual: f64 = raw.parse().unwrap();
                    assert!(
                        actual.to_bits() == value.to_bits(),
                        "scalar glyph center changed"
                    );
                }
            }
        }
    }

    #[test]
    fn wheel_angle_zero_at_ascendant() {
        assert_eq!(zodiac_wheel_angle(0.0, 180.0).unwrap(), 0.0);
        assert_eq!(zodiac_wheel_angle(180.0, 180.0).unwrap(), 180.0);
        assert_eq!(zodiac_wheel_angle(90.0, 180.0).unwrap(), 90.0);
    }

    #[test]
    fn annulus_path_edges() {
        let d = modern_annulus_path(44.652, 22.0).unwrap();
        assert!(d.starts_with("M 5.347999999999999,50.0 "));
        assert!(d.ends_with("Z"));
        assert_eq!(
            modern_annulus_path(10.0, 0.0).unwrap().matches('A').count(),
            2
        );
        assert_eq!(d.matches('A').count(), 4);
    }

    #[test]
    fn straight_tether_below_threshold() {
        let svg = draw_indicator_line(
            ModernIndicatorLayout {
                real_angle: 10.0,
                display_angle: 10.2,
                start_y: 5.348,
                tick_length: MODERN_NATAL_INDICATOR_TICK,
                arc_radius: None,
                start_tick_length: None,
            },
            "Sun",
            Some(100.0),
            None,
        )
        .unwrap();
        assert!(svg.contains("kr:node=\"Indicator\""));
        assert!(svg.contains("l 0 1.075"));
        assert!(!svg.contains('A'));
    }

    #[test]
    fn displaced_tether_draws_arc_with_end_tab() {
        let svg = draw_indicator_line(
            ModernIndicatorLayout {
                real_angle: 10.0,
                display_angle: 20.0,
                start_y: 5.348,
                tick_length: MODERN_NATAL_INDICATOR_TICK,
                arc_radius: None,
                start_tick_length: None,
            },
            "Sun",
            Some(100.0),
            Some("1"),
        )
        .unwrap();
        assert!(svg.contains("kr:horoscope=\"1\""));
        assert!(svg.contains("kr:absoluteposition=\"100.0\""));
        assert!(svg.contains(" 0 0 1 ") || svg.contains(" 0 0 0 "));
    }

    #[test]
    fn empty_ring_draws_annulus_and_divisions_only() {
        let cusps: Vec<f64> = (0..12).map(|i| i as f64 * 30.0).collect();
        let svg = draw_planet_ring(
            &[],
            &HashMap::new(),
            "#000",
            ModernPlanetRingLayout {
                seventh_house_degree_ut: 180.0,
                house_cusps: &cusps,
                profile: &MEDIUM_NATAL_CLUSTER,
                ring_inner_r: 22.0,
                ring_outer_r: 44.652,
                ring_fill_color: MODERN_COLOR_PLANET_RING,
                line_outer_y: 5.348,
                line_inner_y: MODERN_HOUSE_LINE_INNER_Y,
                horoscope_id: None,
                show_zodiac_background_ring: true,
                show_motion_state: false,
                content_aware_separation: true,
                cusp_dim_stroke: MODERN_COLOR_CUSP_DIM,
                gauquelin_sectors: false,
                gauquelin_cusps: None,
            },
        )
        .unwrap();
        assert!(svg.starts_with("<g kr:node=\"PlanetRing\">\n"));
        assert_eq!(svg.matches("<line").count(), 12);
        assert!(!svg.contains("ChartPoint"));
    }

    #[test]
    fn ring_profile_selection_matches_source_call_sites() {
        assert_eq!(
            cluster_profile(
                crate::rendering::charts::GlyphSize::Medium,
                ModernClusterRing::Natal
            )
            .min_separation,
            7.75
        );
        assert!(
            cluster_profile(
                crate::rendering::charts::GlyphSize::Medium,
                ModernClusterRing::Natal
            )
            .indicator_config()
            .is_none()
        );
        assert!(
            cluster_profile(
                crate::rendering::charts::GlyphSize::Medium,
                ModernClusterRing::DualOuter
            )
            .indicator_config()
            .is_some()
        );
    }

    #[test]
    fn single_planet_marks_station_over_retrograde() {
        let mut point = point_from_degree(154.2, "Mars", PointType::AstrologicalPoint).unwrap();
        point.retrograde = Some(true);
        point.motion_state = Some(MotionState::StationaryDirect);
        let profile = MEDIUM_NATAL_CLUSTER;
        let svg = draw_single_planet_in_ring(
            &point,
            "#333333",
            ModernPlanetGlyphLayout {
                display_angle: 154.2,
                counter_rotation: 244.2,
                rows: profile.planet_y_config(),
                scales: profile.scale_config(),
                show_zodiac_background_ring: true,
                show_motion_state: true,
            },
            None,
        )
        .unwrap();
        assert!(svg.contains(">SD</text>"));
        assert!(svg.contains(MODERN_COLOR_STATIONARY));
    }
}
