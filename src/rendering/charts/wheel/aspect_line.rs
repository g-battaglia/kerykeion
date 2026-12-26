//! Typed classic aspect-line geometry, icon collision and SVG painting.
//!
//! Positions are degrees and SVG pixels. The original exact integer truncation
//! precedes wheel projection; collision records are appended only for drawn icons.

use super::aspect_primitives::ArithmeticError as Error;
use crate::analysis::aspects::{Aspect, AspectMovement};
use crate::rendering::charts::{escape_svg_text, svg_float, wheel_x, wheel_y};
use bigdecimal::{BigDecimal, FromPrimitive, RoundingMode, ToPrimitive, num_bigint::BigInt};

fn truncated(value: f64) -> Result<BigInt, Error> {
    if value.is_nan() {
        return Err(Error::Value("cannot convert float NaN to integer"));
    }
    if value.is_infinite() {
        return Err(Error::Overflow("cannot convert float infinity to integer"));
    }
    Ok(BigDecimal::from_f64(value)
        .expect("finite binary64 conversion")
        .with_scale_round(0, RoundingMode::Down)
        .into_bigint_and_exponent()
        .0)
}
/// Whole degrees from the wheel origin to a position, both truncated first.
///
/// Truncated values up to `2^52` and their difference are exact in `i64` and
/// in binary64; larger ones use arbitrary integers.
fn truncated_difference(origin: f64, position: f64) -> Result<f64, Error> {
    const EXACT_LIMIT: f64 = 4_503_599_627_370_496.0;
    if origin.abs() < EXACT_LIMIT && position.abs() < EXACT_LIMIT {
        return Ok((position as i64 - origin as i64) as f64);
    }
    float(&(-truncated(origin)? + truncated(position)?))
}
fn float(value: &BigInt) -> Result<f64, Error> {
    value
        .to_f64()
        .filter(|value| value.is_finite())
        .ok_or(Error::Overflow("int too large to convert to float"))
}
/// Evaluate one scalar sine of a radian angle without pairing it with cosine.
/// The call boundary preserves the independent host operation; finite and NaN
/// behavior remains ordinary f64 sine, with domain checks owned by the caller.
#[inline(never)]
pub(crate) fn scalar_sine(radians: f64) -> f64 {
    radians.sin()
}

/// Evaluate one scalar cosine of a radian angle independently of sine.
/// This boundary preserves the original scalar kernel without changing the
/// angle, precision or the caller's checked-domain policy.
#[inline(never)]
pub(crate) fn scalar_cosine(radians: f64) -> f64 {
    radians.cos()
}

/// Project the horizontal wheel component through its independent scalar call.
/// Ring units are pixels and offset is degrees. The shared public helper retains
/// the complete multiplication, division, zero-sector addition and radius order.
#[inline(never)]
fn scalar_wheel_x(ring: f64, offset: f64) -> f64 {
    wheel_x(0.0, ring, offset)
}

/// Project the vertical wheel component without combining its sine with cosine.
/// Inputs and arithmetic follow the shared public helper; this boundary keeps
/// horizontal and vertical projections as independent scalar host operations.
#[inline(never)]
fn scalar_wheel_y(ring: f64, offset: f64) -> f64 {
    wheel_y(0.0, ring, offset)
}

fn wheel(radius: f64, ring: f64, offset: f64) -> Result<(f64, f64), Error> {
    // Keep the existing wheel helpers' left-associative pi * offset / 180.
    if (std::f64::consts::PI * offset / 180.0).is_infinite() {
        return Err(Error::Value("math domain error"));
    }
    Ok((
        scalar_wheel_x(ring, offset) + (radius - ring),
        scalar_wheel_y(ring, offset) + (radius - ring),
    ))
}
fn square(value: f64) -> Result<f64, Error> {
    let result = value.powf(2.0);
    if value.is_finite() && result.is_infinite() {
        return Err(Error::Overflow("(34, 'Result too large')"));
    }
    Ok(result)
}

/// Draw one borrowed aspect with the supplied icon-collision threshold.
///
/// Metadata is emitted unchanged and XML-escaped where required. The caller's
/// collision list is updated before returning the fragment. Checked conversion,
/// geometry and collision arithmetic failures retain their existing categories.
pub(in crate::rendering::charts) fn typed_render(
    aspect: &Aspect,
    color: &str,
    layout: crate::rendering::charts::ClassicAspectLineLayout,
    positions: &mut Vec<(f64, f64, i64)>,
    threshold: f64,
) -> Result<String, Error> {
    let crate::rendering::charts::ClassicAspectLineLayout {
        radius,
        aspect_ring: ring,
        seventh_house_degree_ut: seventh,
        show_aspect_icons: icons,
        show_aspect_movement: movement,
    } = layout;
    let first_offset = truncated_difference(seventh, aspect.p1_abs_pos)?;
    let (x1, y1) = wheel(radius, ring, first_offset)?;
    let second_offset = truncated_difference(seventh, aspect.p2_abs_pos)?;
    let (x2, y2) = wheel(radius, ring, second_offset)?;
    let mut icon = String::new();
    if icons {
        let (mid_x, mid_y) = if aspect.aspect_degrees == 0 {
            let p1 = aspect.p1_abs_pos.to_radians();
            let p2 = aspect.p2_abs_pos.to_radians();
            if p1.is_infinite() || p2.is_infinite() {
                return Err(Error::Value("math domain error"));
            }
            let sin = (scalar_sine(p1) + scalar_sine(p2)) / 2.0;
            let cos = (scalar_cosine(p1) + scalar_cosine(p2)) / 2.0;
            let mut average = sin.atan2(cos).to_degrees() % 360.0;
            if average == 0.0 {
                average = 0.0;
            } else if average.is_sign_negative() {
                average += 360.0;
            }
            let offset = truncated_difference(seventh, 0.0)? + average;
            wheel(radius, ring + 4.0, offset)?
        } else {
            ((x1 + x2) / 2.0, (y1 + y2) / 2.0)
        };
        let mut render = true;
        for (x, y, degree) in positions.iter() {
            if *degree == aspect.aspect_degrees {
                let distance = (square(mid_x - x)? + square(mid_y - y)?).sqrt();
                if distance < threshold {
                    render = false;
                    break;
                }
            }
        }
        if render {
            icon = format!(
                "<use x=\"{}\" y=\"{}\" xlink:href=\"#orb{}\" />",
                svg_float(mid_x - 6.0),
                svg_float(mid_y - 6.0),
                aspect.aspect_degrees
            );
            positions.push((mid_x, mid_y, aspect.aspect_degrees));
        }
    }
    let dash = if movement && aspect.aspect_movement == AspectMovement::Separating {
        format!(
            " stroke-dasharray: {};",
            crate::rendering::charts::SEPARATING_DASH_ARRAY
        )
    } else {
        String::new()
    };
    Ok(format!(
        "<g kr:node=\"Aspect\" kr:aspectname=\"{}\" kr:to=\"{}\" kr:tooriginaldegrees=\"{}\" kr:from=\"{}\" kr:fromoriginaldegrees=\"{}\" kr:orb=\"{}\" kr:aspectdegrees=\"{}\" kr:planetsdiff=\"{}\" kr:aspectmovement=\"{}\"><line class=\"aspect\" x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" style=\"stroke: {color}; stroke-width: 1; stroke-opacity: .9;{dash}\"/>{icon}</g>",
        escape_svg_text(&aspect.aspect),
        escape_svg_text(&aspect.p1_name),
        svg_float(aspect.p1_abs_pos),
        escape_svg_text(&aspect.p2_name),
        svg_float(aspect.p2_abs_pos),
        svg_float(aspect.orbit),
        aspect.aspect_degrees,
        svg_float(aspect.diff),
        aspect.aspect_movement.as_str(),
        svg_float(x1),
        svg_float(y1),
        svg_float(x2),
        svg_float(y2),
    ))
}

#[cfg(test)]
mod tests {
    use super::{float, truncated, truncated_difference};

    #[test]
    fn machine_differences_match_arbitrary_integers() {
        let positions = [
            -0.0, 0.9, -0.9, 359.999, -721.5, 4.4e15, 4.6e15, -1e18, 1e300,
        ];
        for origin in positions {
            for position in positions {
                let expected =
                    float(&(-truncated(origin).unwrap() + truncated(position).unwrap())).unwrap();
                let actual = truncated_difference(origin, position).unwrap();
                assert_eq!(actual.to_bits(), expected.to_bits());
            }
        }
        assert!(truncated_difference(f64::NAN, 1.0).is_err());
        assert!(truncated_difference(1.0, f64::INFINITY).is_err());
    }
}
