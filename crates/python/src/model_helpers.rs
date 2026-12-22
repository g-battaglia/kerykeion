//! Native pure helpers consumed by the canonical Python model validators.

pub(super) mod schema_exports;

pub(super) mod star_lookup;

pub(super) mod package_exports;

use kerykeion_core::foundation::angles;
use pyo3::prelude::*;

/// Signed shortest angular difference with the core's two-stage rounding.
///
/// Inputs are degrees; subtraction first folds into [0,360), then values at
/// or above 180 lose 360. This preserves tiny-positive/tiny-negative asymmetry
/// at an exact zero orb and maps both half-turns to −180. Zero is positive;
/// non-finite arithmetic propagates NaN. No backend, validation or retry occurs.
#[pyfunction]
#[pyo3(signature = (*, first, second))]
pub(super) fn difdeg2n(first: f64, second: f64) -> f64 {
    kerykeion_core::analysis::aspects::difdeg2n(first, second)
}

/// Four-way major lunar phase from Moon-minus-Sun separation in degrees.
///
/// Delegates normalization, circular distance and first-major-phase tie ordering
/// to the core. The finite-angle contract returns a canonical Python literal;
/// no new Pydantic validation or backend call is introduced.
#[pyfunction]
#[pyo3(signature = (*, degrees))]
pub(super) fn lunar_major_phase_from_degrees(degrees: f64) -> &'static str {
    angles::lunar_major_phase_from_degrees(degrees).as_str()
}

/// Waxing/waning lunar stage from Moon-minus-Sun separation in degrees.
///
/// For finite angles the core normalizes modulo 360: [0, 180) is waxing and
/// [180, 360) waning. Direct Python serialization returns the literal string;
/// model validation remains owned by the Python model, not this private helper.
#[pyfunction]
#[pyo3(signature = (*, degrees))]
pub(super) fn lunar_stage_from_degrees<'py>(
    py: Python<'py>,
    degrees: f64,
) -> PyResult<Bound<'py, PyAny>> {
    Ok(pythonize::pythonize(
        py,
        &angles::lunar_stage_from_degrees(degrees),
    )?)
}

/// Single-linkage coincident-longitude groups for an arbitrary input sequence.
///
/// Angles are degrees. Core circular separation uses the strict default house
/// cusp tolerance; groups contain sorted one-based indices, omit singletons
/// and preserve first-index ordering. Empty/large sequences are allowed; there
/// is no twelve-house restriction, custom tolerance parameter or backend call.
/// The core union/find algorithm takes O(n²) comparisons and O(n) storage.
#[pyfunction]
#[pyo3(signature = (*, cusps))]
pub(super) fn coincident_cusp_groups(cusps: Vec<f64>) -> Vec<Vec<usize>> {
    angles::coincident_longitude_groups(&cusps)
}
