//! Preserve public subject values and ownership when taking Discepolo V2 snapshots.

use crate::convert::models::snapshot_attributes;
use pyo3::prelude::*;
use pyo3::types::{PyBool, PyDict, PyFloat, PyInt, PyList, PySet, PyString};
use std::collections::HashSet;

/// Only exact builtins are immutable here: a subclass can carry mutable data.
fn scalar(value: &Bound<'_, PyAny>) -> bool {
    value.is_none()
        || value.is_exact_instance_of::<PyString>()
        || value.is_exact_instance_of::<PyFloat>()
        || value.is_exact_instance_of::<PyInt>()
        || value.is_exact_instance_of::<PyBool>()
}

/// A point or lunar phase can be shallow-copied only if every field is immutable.
fn scalar_fields(value: &Bound<'_, PyAny>) -> PyResult<bool> {
    let supplied = value.getattr("model_fields_set")?.cast_into::<PySet>()?;
    let Some(attributes) = snapshot_attributes(value, &supplied)? else {
        return Ok(false);
    };
    for (_, key) in attributes {
        let Some(field) = value.getattr_opt(key.bind(value.py()))? else {
            // A partially constructed model needs the original copy semantics.
            return Ok(false);
        };
        if !scalar(&field) {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Copy a tree of canonical points, phases and scalar lists without invoking
/// Python's model iterator or dumping nested models to dictionaries. Read all
/// declared fields, including defaults that the caller never explicitly set.
fn copy_simple_subject<'py>(
    value: &Bound<'py, PyAny>,
    models: &Bound<'py, PyModule>,
) -> PyResult<Option<Bound<'py, PyAny>>> {
    let py = value.py();
    let supplied = value.getattr("model_fields_set")?.cast_into::<PySet>()?;
    let Some(attributes) = snapshot_attributes(value, &supplied)? else {
        return Ok(None);
    };
    let point = models.getattr("KerykeionPointModel")?;
    let phase = models.getattr("LunarPhaseModel")?;
    let mut seen = HashSet::new();
    let updates = PyDict::new(py);
    for (_, key) in attributes {
        let name = key.bind(py);
        let Some(child) = value.getattr_opt(name)? else {
            return Ok(None);
        };
        if scalar(&child) {
            continue;
        }
        // Independent per-field copies would split an internal alias.
        if !seen.insert(child.as_ptr()) {
            return Ok(None);
        }
        let kind = child.get_type();
        let copy = if kind.is(&point) || kind.is(&phase) {
            if !scalar_fields(&child)? {
                return Ok(None);
            }
            child.call_method0("model_copy")?
        } else if child.is_exact_instance_of::<PyList>()
            && child.cast::<PyList>()?.iter().all(|item| scalar(&item))
        {
            child.call_method0("copy")?
        } else {
            return Ok(None);
        };
        updates.set_item(name, copy)?;
    }
    let kwargs = PyDict::new(py);
    kwargs.set_item("update", updates)?;
    let copy = value.call_method("model_copy", (), Some(&kwargs))?;
    // model_copy(update=...) marks even default lists as explicitly supplied.
    // Restore provenance on the new set without touching the source model.
    copy.getattr("model_fields_set")?
        .call_method1("intersection_update", (supplied,))?;
    Ok(Some(copy))
}

/// Use the canonical deep-copy policy for subclasses, aliases and complex graphs.
pub(crate) fn copy_subject(value: &Bound<'_, PyAny>) -> PyResult<Py<PyAny>> {
    let py = value.py();
    let models = py.import("kerykeion.schemas.models")?;
    let class = models.getattr("AstrologicalSubjectModel")?;
    if value.get_type().is(&class)
        && let Some(copy) = copy_simple_subject(value, &models)?
    {
        return Ok(copy.unbind());
    }
    let kwargs = PyDict::new(py);
    kwargs.set_item("deep", true)?;
    Ok(class
        .getattr("model_copy")?
        .call((value,), Some(&kwargs))?
        .unbind())
}
