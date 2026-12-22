//! Typed optional-point warning messages shared by native subject production.

/// Shared omission message selected from the existing source code values.
pub fn message(code: &str) -> &'static str {
    match code {
        "date_outside_ephemeris_coverage" => {
            "Optional point omitted because no stored ephemeris or permitted local model produced a value for the requested date."
        }
        "unsupported_by_backend" => {
            "Optional point omitted because the active backend does not support it."
        }
        _ => "Optional point omitted because the active ephemeris backend could not calculate it.",
    }
}
