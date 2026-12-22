//! CLI validation for SVG output variants.

/// Match the exact variant spelling without case normalization.
pub fn text_variant(value: Option<&str>) -> Result<&str, String> {
    match value {
        None => Ok("full"),
        Some(variant @ ("full" | "wheel" | "aspect-grid")) => Ok(variant),
        Some(raw) => Err(format!(
            "--svg-variant must be one of aspect-grid, full, wheel, got {}",
            kerykeion_core::foundation::utilities::python_repr_str(raw)
        )),
    }
}
