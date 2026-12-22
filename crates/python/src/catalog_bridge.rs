//! Typed immutable catalog projection and canonical public-model construction.

use kerykeion_core::sky::fixed_stars::{self, FixedStarMetadata, find_star_index};
use pyo3::prelude::*;
use pyo3::sync::PyOnceLock;
use pyo3::types::{PyDict, PyFrozenSet, PyList, PyTuple, PyType};

struct Catalog {
    entries: Vec<FixedStarMetadata>,
    models: Py<PyTuple>,
    slugs: Py<PyFrozenSet>,
}

// Frozen public metadata is derived once from the existing canonical inventory.
// This owns no positional engine, mutable session or Python module namespace.
static CATALOG: PyOnceLock<Catalog> = PyOnceLock::new();

fn catalog<'py>(
    py: Python<'py>,
    model: &Bound<'py, PyType>,
    constellations: &Bound<'py, PyDict>,
) -> PyResult<&'static Catalog> {
    CATALOG.get_or_try_init(py, || {
        let names: Vec<(String, String)> = constellations
            .iter()
            .map(|(key, value)| Ok((key.extract()?, value.extract()?)))
            .collect::<PyResult<_>>()?;
        let names: Vec<(&str, &str)> = names
            .iter()
            .map(|(key, value)| (key.as_str(), value.as_str()))
            .collect();
        let entries: Vec<FixedStarMetadata> = crate::session::fixed_star_catalog_metadata()
            .into_iter()
            .map(|(name, designation, hip, magnitude)| {
                FixedStarMetadata::with_constellations(
                    &name,
                    Some(hip),
                    Some(&designation),
                    Some(magnitude),
                    &names,
                )
            })
            .collect();
        let mut objects = Vec::with_capacity(entries.len());
        for entry in &entries {
            let fields = PyDict::new(py);
            fields.set_item("name", &entry.name)?;
            fields.set_item("slug", &entry.slug)?;
            fields.set_item("hip_number", entry.hip_number)?;
            fields.set_item("nomenclature", &entry.nomenclature)?;
            fields.set_item("magnitude", entry.magnitude)?;
            fields.set_item("constellation", &entry.constellation)?;
            objects.push(model.call((), Some(&fields))?);
        }
        let models = PyTuple::new(py, objects)?.unbind();
        let slugs = PyFrozenSet::new(py, entries.iter().map(|entry| entry.slug.as_str()))?.unbind();
        Ok(Catalog {
            entries,
            models,
            slugs,
        })
    })
}

/// Borrow the immutable canonical metadata without constructing a Python list.
pub(crate) fn metadata<'py>(
    py: Python<'py>,
    model: &Bound<'py, PyType>,
    constellations: &Bound<'py, PyDict>,
) -> PyResult<&'static [FixedStarMetadata]> {
    Ok(&catalog(py, model, constellations)?.entries)
}

#[pyfunction]
#[pyo3(signature = (*, name))]
fn catalog_star_slug(name: &str) -> String {
    fixed_stars::star_slug(name)
}

#[pyfunction]
#[pyo3(signature = (*, model, constellations))]
fn catalog_list_all<'py>(
    py: Python<'py>,
    model: &Bound<'py, PyType>,
    constellations: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyList>> {
    let cached = catalog(py, model, constellations)?;
    PyList::new(py, cached.models.bind(py).iter())
}

#[pyfunction]
#[pyo3(signature = (*, model, constellations))]
fn catalog_count(
    py: Python<'_>,
    model: &Bound<'_, PyType>,
    constellations: &Bound<'_, PyDict>,
) -> PyResult<usize> {
    Ok(catalog(py, model, constellations)?.entries.len())
}

#[pyfunction]
#[pyo3(signature = (*, name, model, constellations))]
fn catalog_find<'py>(
    py: Python<'py>,
    name: &str,
    model: &Bound<'py, PyType>,
    constellations: &Bound<'py, PyDict>,
) -> PyResult<Option<Bound<'py, PyAny>>> {
    let cached = catalog(py, model, constellations)?;
    find_star_index(&cached.entries, name)
        .map(|index| cached.models.bind(py).get_item(index))
        .transpose()
}

#[pyfunction]
#[pyo3(signature = (*, name, model, constellations))]
fn catalog_is_known_name(
    py: Python<'_>,
    name: &str,
    model: &Bound<'_, PyType>,
    constellations: &Bound<'_, PyDict>,
) -> PyResult<bool> {
    catalog(py, model, constellations)?;
    Ok(
        kerykeion_core::backend::libephemeris::LibEphemerisBackend::fixed_star_catalog_contains(
            name,
        ),
    )
}

#[pyfunction]
#[pyo3(signature = (*, model, constellations))]
fn catalog_known_slugs<'py>(
    py: Python<'py>,
    model: &Bound<'py, PyType>,
    constellations: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyFrozenSet>> {
    Ok(catalog(py, model, constellations)?.slugs.bind(py).clone())
}

pub(super) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(catalog_star_slug, module)?)?;
    module.add_function(wrap_pyfunction!(catalog_list_all, module)?)?;
    module.add_function(wrap_pyfunction!(catalog_count, module)?)?;
    module.add_function(wrap_pyfunction!(catalog_find, module)?)?;
    module.add_function(wrap_pyfunction!(catalog_is_known_name, module)?)?;
    module.add_function(wrap_pyfunction!(catalog_known_slugs, module)?)?;
    Ok(())
}
