//! Pure native-facade angle admission, without host objects.

/// Normalize finite facade degree inputs with the existing modulo convention.
pub fn normalize_ephe_degrees(value: f64) -> f64 {
    if value.abs() < 1e-13 {
        0.0
    } else {
        crate::foundation::angles::normalize_degree(value)
    }
}
