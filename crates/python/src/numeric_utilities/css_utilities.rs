//! Typed CSS text conversion and Kerykeion warning projection.

use pyo3::prelude::*;

/// Convert the declared SVG string once and call the existing native CSS kernel.
#[pyfunction]
#[pyo3(signature = (*, value))]
fn utility_inline_css_variables_in_svg(py: Python<'_>, value: &str) -> PyResult<String> {
    let (value, limit_reached) =
        kerykeion_core::foundation::utilities::inline_css_variables_with_warning(value);
    if limit_reached {
        crate::diagnostics::python_logger(py, "kerykeion.utilities")?
            .call_method1(
                "warning",
                (
                    "inline_css_variables_in_svg reached the substitution pass limit (%d); returning the partially inlined SVG (possible circular CSS variable references).",
                    10,
                ),
            )?;
    }
    Ok(value)
}

pub(super) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(
        utility_inline_css_variables_in_svg,
        module
    )?)
}
