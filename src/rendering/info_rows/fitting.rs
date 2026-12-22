//! Checked chord widths and typed glyph-measured text fitting.
//! All lengths and font sizes use SVG pixels. Text is traversed as Unicode
//! scalar values, retaining its first character even for an exhausted budget.

use crate::rendering::charts::wheel::aspect_primitives::ArithmeticError;

/// Floating power with the existing finite-input overflow failure.
/// Used by chord geometry and the modern renderer's squared layout costs.
pub(crate) fn power(base: f64, exponent: f64) -> Result<f64, ArithmeticError> {
    let value = base.powf(exponent);
    if base.is_finite() && exponent.is_finite() && value.is_infinite() {
        Err(ArithmeticError::Overflow("(34, 'Result too large')"))
    } else {
        Ok(value)
    }
}

/// Clear chord width for a row index and its vertical drop, in SVG pixels.
/// Finite power overflow propagates before the tangent clamp. Nonfinite spans
/// retain the zero-first maximum and therefore the tangent width.
pub(crate) fn clear_width(index: f64, drop: f64) -> Result<f64, ArithmeticError> {
    let baseline = (crate::rendering::charts::INFO_ROW_FIRST_Y
        + crate::rendering::charts::INFO_ROW_STEP * index)
        + drop;
    let measured = baseline - 10.0;
    let radial = power(crate::rendering::charts::WHEEL_RADIUS, 2.0)?;
    let delta = measured - crate::rendering::charts::WHEEL_CENTRE_Y;
    let height = power(delta, 2.0)?;
    let span = radial - height;
    let span = if span > 0.0 { span } else { 0.0 };
    let chord = span.sqrt();
    Ok((crate::rendering::charts::WHEEL_CENTRE_X - chord) - 20.0)
}

/// Fit text to a pixel budget with the existing glyph estimator and ellipsis.
/// An already fitting string is unchanged. Otherwise at least its first
/// character is retained, even when that character and ellipsis exceed budget.
pub fn truncate_native(text: &str, budget: f64, ellipsis: &str, size: f64) -> String {
    if text.is_empty() {
        return String::new();
    }
    if crate::rendering::glyph_metrics::estimate_text_width(text, size) <= budget {
        return text.to_owned();
    }
    let ellipsis_width = crate::rendering::glyph_metrics::estimate_text_width(ellipsis, size);
    let mut kept = String::new();
    for character in text.chars() {
        if !kept.is_empty() {
            let mut candidate = kept.clone();
            candidate.push(character);
            let width = crate::rendering::glyph_metrics::estimate_text_width(&candidate, size);
            if width + ellipsis_width > budget {
                break;
            }
        }
        kept.push(character);
    }
    kept.push_str(ellipsis);
    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checked_chord_rejects_finite_power_before_tangent_clamp() {
        assert_eq!(
            crate::rendering::charts::info_row_clear_width(0, 1e308),
            Err(ArithmeticError::Overflow("(34, 'Result too large')"))
        );
        for drop in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(
                crate::rendering::charts::info_row_clear_width(0, drop),
                Ok(320.0)
            );
        }
        let top = crate::rendering::charts::info_row_clear_width(0, 0.0).unwrap();
        let bottom = crate::rendering::charts::info_row_clear_width(5, 0.0).unwrap();
        assert!(bottom > top);
    }

    #[test]
    fn checked_perspective_propagates_selected_row_power_and_keeps_unfitted_gate() {
        let translator = crate::configuration::translations::Translator::default();
        let perspective = crate::foundation::systems::Perspective::ApparentGeocentric;
        assert_eq!(
            crate::rendering::info_rows::perspective_info(perspective, Some(0), 1e308, &translator),
            Err(ArithmeticError::Overflow("(34, 'Result too large')"))
        );
        assert_eq!(
            crate::rendering::info_rows::perspective_info(perspective, None, 1e308, &translator),
            Ok(crate::rendering::info_rows::perspective_string(
                perspective,
                &translator
            ))
        );
    }
}
