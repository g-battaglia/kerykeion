//! Convert Python grid rows to display-only Core inputs without narrowing endpoint IDs.

use crate::convert::extract_model;
use kerykeion_core::rendering::aspect_grids::{
    AspectGridLayout, SuppliedGridAspect, SuppliedGridPlanet, draw_supplied_aspect_grid,
};
use pyo3::prelude::*;
use pyo3::types::{PyBool, PyDict, PyInt};

/// A point supplied to either the triangular or the rectangular grid.
#[derive(FromPyObject)]
#[pyo3(from_item_all)]
struct Planet<'py> {
    /// Public point name used when no glyph override is present.
    name: String,
    /// Arbitrary-size identifier shared with aspect endpoints.
    id: Bound<'py, PyInt>,
    /// Whether Core should include this point in the grid.
    is_active: bool,
    /// Optional SVG symbol override.
    #[pyo3(default = None)]
    glyph_id: Option<String>,
}

/// An already computed aspect, not a calculation request.
#[derive(FromPyObject)]
#[pyo3(from_item_all)]
struct Aspect<'py> {
    /// First endpoint, identifying the row in a rectangular grid.
    p1: Bound<'py, PyInt>,
    /// Second endpoint, identifying the column in a rectangular grid.
    p2: Bound<'py, PyInt>,
    /// Angle in degrees identifying the SVG symbol.
    aspect_degrees: i64,
    /// Name matched against an optional settings filter.
    #[pyo3(default = None)]
    aspect: Option<String>,
}

/// Only the name of a setting participates in grid filtering.
#[derive(serde::Deserialize)]
struct AspectName {
    /// Name as declared by the caller.
    name: String,
}

/// Assign one local index to each distinct integer in this render call.
///
/// Core uses IDs only to match pairs. A shared dictionary preserves equality
/// across both tables without truncating integers or formatting decimal text.
fn endpoint<'py>(ids: &Bound<'py, PyDict>, key: &Bound<'py, PyInt>) -> PyResult<i64> {
    if key.is_instance_of::<PyBool>() {
        return Err(pyo3::exceptions::PyTypeError::new_err(
            "grid endpoint IDs must be integers, not booleans",
        ));
    }
    let (_, index) = ids.set_default_with_result(key, ids.len())?;
    index.extract()
}

/// Preserve input order and duplicates; Core owns pair direction, filtering and SVG layout.
pub(super) fn render<'py>(
    stroke: &str,
    points: &Bound<'py, PyAny>,
    rows: &Bound<'py, PyAny>,
    layout: AspectGridLayout,
    settings: Option<&Bound<'py, PyAny>>,
) -> PyResult<String> {
    let ids = PyDict::new(points.py());
    let mut planets = Vec::new();
    for item in points.try_iter()? {
        let point = item?.extract::<Planet>()?;
        planets.push(SuppliedGridPlanet {
            name: point.name,
            id: endpoint(&ids, &point.id)?,
            is_active: point.is_active,
            glyph_id: point.glyph_id,
        });
    }
    let mut aspects = Vec::new();
    for item in rows.try_iter()? {
        let row = item?.extract::<Aspect>()?;
        aspects.push(SuppliedGridAspect {
            p1: endpoint(&ids, &row.p1)?,
            p2: endpoint(&ids, &row.p2)?,
            aspect_degrees: row.aspect_degrees,
            aspect: row.aspect,
        });
    }
    let names: Option<Vec<String>> = settings
        .map(extract_model::<Vec<AspectName>>)
        .transpose()?
        .map(|entries| entries.into_iter().map(|entry| entry.name).collect());
    Ok(draw_supplied_aspect_grid(
        stroke,
        &planets,
        &aspects,
        layout,
        names.as_deref(),
    ))
}
