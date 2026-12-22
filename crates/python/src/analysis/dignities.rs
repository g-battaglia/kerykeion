//! Typed public dignity settings, calculations and canonical model projection.
use kerykeion_core::analysis::dignities::{DignitySettings, DignityTables, TriplicityLookupError};
use pyo3::{
    exceptions::{PyKeyError, PyTypeError, PyValueError},
    prelude::*,
    types::{PyBool, PyDict, PyInt},
};
use std::collections::{HashMap, HashSet};

type RulerLists = HashMap<String, Vec<String>>;
type Exaltations = HashMap<String, (Option<String>, Option<i64>)>;
type Triplicities = HashMap<String, HashMap<String, String>>;
type Terms = HashMap<String, Vec<(String, i64, i64)>>;

/// Admit the declared sect value once; ordinary integer booleans retain their
/// truth value without invoking caller-defined operators or truth protocols.
fn sect(value: &Bound<'_, PyAny>) -> PyResult<bool> {
    if let Ok(value) = value.cast::<PyBool>() {
        return Ok(value.is_true());
    }
    if let Ok(value) = value.cast::<PyInt>() {
        return Ok(value.extract::<i64>()? != 0);
    }
    Err(PyTypeError::new_err(
        "is_diurnal must be a boolean or integer",
    ))
}

#[derive(pyo3::FromPyObject)]
#[pyo3(from_item_all)]
struct DignityCalculateRequest<'py> {
    planet_name: pyo3::pybacked::PyBackedStr,
    sign: pyo3::pybacked::PyBackedStr,
    element: pyo3::pybacked::PyBackedStr,
    position: f64,
    is_diurnal: Bound<'py, PyAny>,
    decans: RulerLists,
    detriments: RulerLists,
    planets: HashSet<String>,
    domiciles: RulerLists,
    terms: Terms,
    exaltations: Exaltations,
    falls: HashMap<String, Option<String>>,
    triplicities: Triplicities,
}

/// Convert public table values once and project the five ordered Core fields.
#[pyfunction]
#[pyo3(signature = (**request))]
fn dignity_calculate<'py>(
    py: Python<'py>,
    request: Option<&pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> PyResult<Bound<'py, PyDict>> {
    let DignityCalculateRequest {
        planet_name: bound_planet_name,
        sign: bound_sign,
        element: bound_element,
        position,
        is_diurnal: bound_is_diurnal,
        decans,
        detriments,
        planets,
        domiciles,
        terms,
        exaltations,
        falls,
        triplicities,
    } = crate::convert::request::extract(
        py,
        request,
        &[
            "planet_name",
            "sign",
            "element",
            "position",
            "is_diurnal",
            "decans",
            "detriments",
            "planets",
            "domiciles",
            "terms",
            "exaltations",
            "falls",
            "triplicities",
        ],
        &[
            "planet_name",
            "sign",
            "element",
            "position",
            "is_diurnal",
            "decans",
            "detriments",
            "planets",
            "domiciles",
            "terms",
            "exaltations",
            "falls",
            "triplicities",
        ],
    )?;
    let planet_name = bound_planet_name.as_str();
    let sign = bound_sign.as_str();
    let element = bound_element.as_str();
    let is_diurnal = &bound_is_diurnal;
    let tables = DignitySettings {
        planets,
        domiciles,
        detriments,
        exaltations,
        falls,
        triplicities,
        terms,
        decans,
    };
    let result = DignityTables::Captured(&tables)
        .calculate(planet_name, sign, element, position, sect(is_diurnal)?)
        .map_err(|error| crate::convert::core_error(py, error))?;
    let output = PyDict::new(py);
    output.set_item("decan_number", result.decan_number)?;
    output.set_item("decan_ruler", result.decan_ruler)?;
    output.set_item("term_ruler", result.term_ruler)?;
    output.set_item("essential_dignity", result.dignity)?;
    output.set_item("dignity_score", result.score)?;
    Ok(output)
}

/// Project the first classical ruler from the supplied public domicile table.
#[pyfunction]
#[pyo3(signature = (*, sign, domiciles))]
fn dignity_domicile(sign: &str, domiciles: RulerLists) -> PyResult<String> {
    if !domiciles.contains_key(sign) {
        return Err(PyKeyError::new_err(sign.to_owned()));
    }
    let tables = DignitySettings {
        domiciles,
        ..Default::default()
    };
    DignityTables::Captured(&tables)
        .domicile(sign)
        .map(str::to_owned)
        .ok_or_else(|| {
            PyValueError::new_err(format!("empty domicile ruler list for sign {sign:?}"))
        })
}

/// Project the nullable classical ruler from the public exaltation table.
#[pyfunction]
#[pyo3(signature = (*, sign, exaltations))]
fn dignity_exaltation(sign: &str, exaltations: Exaltations) -> PyResult<Option<String>> {
    if !exaltations.contains_key(sign) {
        return Err(PyKeyError::new_err(sign.to_owned()));
    }
    let tables = DignitySettings {
        exaltations,
        ..Default::default()
    };
    Ok(DignityTables::Captured(&tables)
        .exaltation(sign)
        .map(str::to_owned))
}

/// Order the captured triplicity lords in Core and validate one canonical model.
#[pyfunction]
#[pyo3(signature = (*, element, is_diurnal, triplicities, model))]
fn dignity_triplicity<'py>(
    py: Python<'py>,
    element: Option<&str>,
    is_diurnal: &Bound<'py, PyAny>,
    triplicities: Triplicities,
    model: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let settings = DignitySettings {
        triplicities,
        ..Default::default()
    };
    let tables = DignityTables::Captured(&settings);
    let element = element.ok_or_else(|| {
        crate::canonical::application_error(
            py,
            &tables.invalid_element_message(None),
            Some(PyKeyError::new_err((py.None(),))),
        )
    })?;
    let result = tables
        .triplicity(element, sect(is_diurnal)?)
        .map_err(|error| match error {
            TriplicityLookupError::Element => crate::canonical::application_error(
                py,
                &tables.invalid_element_message(Some(element)),
                Some(PyKeyError::new_err(element.to_owned())),
            ),
            TriplicityLookupError::Field(field) => PyKeyError::new_err(field),
        })?;
    let fields = PyDict::new(py);
    fields.set_item("element", element)?;
    fields.set_item("sect", result.sect.as_str())?;
    fields.set_item("primary", result.primary)?;
    fields.set_item("secondary", result.secondary)?;
    fields.set_item("participating", result.participating)?;
    model.call((), Some(&fields))
}

/// Register direct public dignity boundaries without namespace or host adapters.
pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(dignity_calculate, module)?)?;
    module.add_function(wrap_pyfunction!(dignity_domicile, module)?)?;
    module.add_function(wrap_pyfunction!(dignity_exaltation, module)?)?;
    module.add_function(wrap_pyfunction!(dignity_triplicity, module)?)
}
