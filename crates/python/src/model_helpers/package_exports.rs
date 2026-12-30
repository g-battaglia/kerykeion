//! Version identity and public package import diagnostics.
use kerykeion_core::foundation::exports::{
    removed_name_message, unknown_attribute_message, unknown_module_attribute_message,
};
use pyo3::{
    exceptions::{PyAttributeError, PyImportError},
    prelude::*,
};

/// Map a missing public package name through the Core migration diagnostics.
#[pyfunction]
#[pyo3(signature = (*, name))]
fn package_export_getattr(name: &str) -> PyResult<()> {
    match removed_name_message(name) {
        Some(message) => Err(PyImportError::new_err(message)),
        None => Err(PyAttributeError::new_err(unknown_attribute_message(name))),
    }
}

/// The chart schema loads the V2 model while the subject factory is still
/// importing. Only the factories depend on subjects; defer those imports.
#[pyfunction]
#[pyo3(signature = (*, name, v2_only))]
fn relationship_factory_export<'py>(
    py: Python<'py>,
    name: &str,
    v2_only: bool,
) -> PyResult<Bound<'py, PyAny>> {
    let home = match name {
        "RelationshipScoreFactoryV2" => "kerykeion.relationship_score.v2.factory",
        "RelationshipScoreFactory" | "RelationshipScoreFactoryV1" if !v2_only => {
            "kerykeion.relationship_score.factory"
        }
        _ => {
            let package = if v2_only {
                "kerykeion.relationship_score.v2"
            } else {
                "kerykeion.relationship_score"
            };
            return Err(PyAttributeError::new_err(unknown_module_attribute_message(
                package, name,
            )));
        }
    };
    py.import(home)?.getattr(name)
}

/// Include public submodules alongside the names available via star imports.
#[pyfunction]
#[pyo3(signature = (*, names, v2_only))]
fn relationship_exports(mut names: Vec<String>, v2_only: bool) -> Vec<String> {
    let modules = if v2_only {
        &["calculator", "factory", "models"][..]
    } else {
        &["factory", "v2"][..]
    };
    names.extend(modules.iter().map(|name| (*name).to_owned()));
    names.sort();
    names
}

/// Register public package boundary helpers and the production version identity.
pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    // Python follows the binding crate's release, not Core's independent SemVer.
    let version = env!("CARGO_PKG_VERSION").replace("-beta.", "b");
    module.add("KERYKEION_VERSION", version)?;
    module.add_function(wrap_pyfunction!(relationship_factory_export, module)?)?;
    module.add_function(wrap_pyfunction!(relationship_exports, module)?)?;
    module.add_function(wrap_pyfunction!(package_export_getattr, module)?)
}
