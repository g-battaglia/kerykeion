//! Typed classic structural circles and five-degree tick painting.
//! Radii and offsets use SVG pixels; cusp/tick angles use degrees. Integral
//! configuration pixels retain their spelling independently of computed floats.

use crate::rendering::charts::{StateNumber, svg_float, wheel_x, wheel_y};
use std::fmt::Write;

fn circle(radius: StateNumber, adjusted: StateNumber, style: &str) -> String {
    let center = radius.text();
    format!(
        "<circle cx=\"{center}\" cy=\"{center}\" r=\"{}\" style=\"{style}",
        adjusted.text()
    )
}

/// Paint a background disc with its original CSS spacing.
pub(crate) fn background(radius: StateNumber, stroke: &str, fill: &str) -> String {
    circle(
        radius,
        radius,
        &format!("fill: {fill}; stroke: {stroke}; stroke-width: 1px;\" />"),
    )
}

/// Paint the first structural circle, using the dual wheel's fixed inset.
pub(crate) fn first(radius: StateNumber, stroke: &str, dual: bool, offset: StateNumber) -> String {
    let offset = if dual {
        StateNumber::Integer(36)
    } else {
        offset
    };
    let suffix = if dual {
        "; stroke-width: 1px; stroke-opacity:.4;\" />"
    } else {
        "; stroke-width: 1px; \" />"
    };
    circle(
        radius,
        radius.subtract(offset),
        &format!("fill: none; stroke: {stroke}{suffix}"),
    )
}

/// Paint the middle structural circle and its single/dual fill opacity.
pub(crate) fn second(
    radius: StateNumber,
    stroke: &str,
    fill: &str,
    dual: bool,
    offset: StateNumber,
) -> String {
    let offset = if dual {
        StateNumber::Integer(72)
    } else {
        offset
    };
    let opacity = if dual { ".4" } else { ".2" };
    circle(
        radius,
        radius.subtract(offset),
        &format!(
            "fill: {fill}; fill-opacity:{opacity}; stroke: {stroke}; stroke-opacity:.4; stroke-width: 1px\" />"
        ),
    )
}

/// Paint the inner structural circle, using the dual wheel's fixed inset.
pub(crate) fn third(
    radius: StateNumber,
    stroke: &str,
    fill: &str,
    dual: bool,
    offset: StateNumber,
) -> String {
    let offset = if dual {
        StateNumber::Integer(160)
    } else {
        offset
    };
    circle(
        radius,
        radius.subtract(offset),
        &format!("fill: {fill}; fill-opacity:.8; stroke: {stroke}; stroke-width: 1px\" />"),
    )
}

/// Paint the transit band and its outer hairline in their original order.
pub(crate) fn transit(radius: StateNumber, paper: &str, stroke: &str) -> String {
    let first = circle(
        radius,
        radius.subtract(StateNumber::Integer(18)),
        &format!("fill: none; stroke: {paper}; stroke-width: 36px; stroke-opacity: .4;\"/>"),
    );
    let second = circle(
        radius,
        radius,
        &format!("fill: none; stroke: {stroke}; stroke-width: 1px; stroke-opacity: .6;\"/>"),
    );
    first + &second
}

/// Paint 72 ticks, applying the original single-step angle correction.
/// Inner/outer arithmetic keeps its original order before wheel projection.
pub(crate) fn ticks(radius: f64, seventh: f64, inner: Option<f64>, stroke: Option<&str>) -> String {
    let mut out = String::from(if inner.is_some() {
        "<g id=\"degreeRing\">"
    } else {
        "<g id=\"transitRingDegreeSteps\">"
    });
    for index in 0..72 {
        let mut offset = f64::from(index * 5) - seventh;
        if offset < 0.0 {
            offset += 360.0;
        } else if offset > 360.0 {
            offset -= 360.0;
        }
        let coordinate = |outer: bool, vertical: bool| {
            let mut ring = if outer { radius + 2.0 } else { radius };
            if let Some(inset) = inner {
                ring -= inset;
            }
            let mut point = if vertical {
                wheel_y(0.0, ring, offset)
            } else {
                wheel_x(0.0, ring, offset)
            };
            if outer {
                point -= 2.0;
            }
            if let Some(inset) = inner {
                point += inset;
            }
            svg_float(point)
        };
        let x1 = coordinate(false, false);
        let y1 = coordinate(false, true);
        let x2 = coordinate(true, false);
        let y2 = coordinate(true, true);
        let stroke = stroke.unwrap_or("#F00");
        write!(out, "<line x1=\"{x1}\" y1=\"{y1}\" x2=\"{x2}\" y2=\"{y2}\" style=\"stroke: {stroke}; stroke-width: 1px; stroke-opacity:.9;\"/>").expect("formatting SVG into a String is infallible");
    }
    out.push_str("</g>");
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn typed_structural_circle_apis_keep_format_and_dual_opacity() {
        assert_eq!(
            crate::rendering::charts::draw_background_circle(240.0, "S", "F"),
            "<circle cx=\"240.0\" cy=\"240.0\" r=\"240.0\" style=\"fill: F; stroke: S; stroke-width: 1px;\" />"
        );
        let first = crate::rendering::charts::draw_first_circle(240.0, "S", 36.0);
        assert!(first.contains("r=\"204.0\""));
        assert!(!first.contains("stroke-opacity"));
        let second = crate::rendering::charts::draw_second_circle(240.0, "S", "F", 72.0);
        assert!(second.contains("r=\"168.0\""));
        assert!(second.contains("fill-opacity:.2"));
        let third = crate::rendering::charts::draw_third_circle(240.0, "S", "F", 160.0);
        assert!(third.contains("r=\"80.0\""));
        assert!(third.contains("fill-opacity:.8"));
        let [_, first, second, _] = crate::rendering::charts::classic::configured_circles(
            240,
            [36, 72, 160],
            true,
            "F",
            ["S", "T", "I"],
        );
        assert!(first.contains("r=\"204\""));
        assert!(first.contains("stroke-opacity:.4"));
        assert!(second.contains("r=\"168\""));
        assert!(second.contains("fill-opacity:.4"));
        assert_eq!(
            crate::rendering::charts::draw_transit_ring(240.0, "P", "S")
                .matches("<circle ")
                .count(),
            2
        );
    }

    #[test]
    fn typed_tick_apis_keep_count_and_cardinal_coordinates() {
        let main = crate::rendering::charts::draw_degree_ring(240.0, 36.0, 0.0, "S");
        assert!(main.starts_with(
            "<g id=\"degreeRing\"><line x1=\"444.0\" y1=\"240.0\" x2=\"446.0\" y2=\"240.0\""
        ));
        assert_eq!(main.matches("<line ").count(), 72);
        let transit = crate::rendering::charts::draw_transit_ring_degree_steps(240.0, 0.0);
        assert!(transit.starts_with("<g id=\"transitRingDegreeSteps\"><line x1=\"480.0\" y1=\"240.0\" x2=\"482.0\" y2=\"240.0\""));
        assert_eq!(transit.matches("<line ").count(), 72);
        assert!(transit.contains("stroke: #F00"));
    }
}
