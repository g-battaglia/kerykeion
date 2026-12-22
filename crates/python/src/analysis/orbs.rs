//! One-pass orb table extraction and typed Core resolver calls.

use kerykeion_core::analysis::aspects::{
    self, AspectDiagnostic, OrbAdjustmentStrategy, PointOrbAdjustment,
};
use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;
use pyo3::sync::PyOnceLock;
use pyo3::types::{PyBool, PyDict, PyFloat, PyInt, PyString};
use std::collections::HashMap;

/// Distinguish aspect mappings from scalar adjustments using the public mapping ABC.
fn mapping(value: &Bound<'_, PyAny>) -> PyResult<bool> {
    value.is_instance(&value.py().import("collections.abc")?.getattr("Mapping")?)
}

/// Format a rejected key or value using the caller's Python representation.
fn repr(value: &Bound<'_, PyAny>) -> PyResult<String> {
    value.repr()?.extract()
}

/// Read a numeric adjustment in degrees, rejecting booleans and unrepresentable inputs.
/// Core checks finiteness when validating the table or resolving the selected pair.
fn real(value: &Bound<'_, PyAny>, point: &str, aspect: Option<&str>) -> PyResult<f64> {
    let number = if !value.is_instance_of::<PyBool>()
        && (value.is_instance_of::<PyFloat>() || value.is_instance_of::<PyInt>())
    {
        value.extract::<f64>().ok()
    } else {
        None
    };
    if let Some(number) = number {
        return Ok(number);
    }
    let slot = aspect.map_or_else(
        || {
            format!(
                "[{}]",
                kerykeion_core::foundation::utilities::python_repr_str(point)
            )
        },
        |name| {
            format!(
                "[{}][{}]",
                kerykeion_core::foundation::utilities::python_repr_str(point),
                kerykeion_core::foundation::utilities::python_repr_str(name)
            )
        },
    );
    Err(PyValueError::new_err(format!(
        "point_orb_adjustments{slot} must be a finite number, got {}.",
        repr(value)?
    )))
}

/// Keep the Python number associated with a scalar or per-aspect adjustment.
struct OriginalLeaf<'py> {
    /// Point name in the outer mapping.
    point: String,
    /// Exact aspect key or `*`; `None` denotes a scalar entry.
    aspect: Option<String>,
    /// Original number, including the sign of a floating-point zero.
    value: Bound<'py, PyAny>,
}

/// One request's typed adjustments and the information needed to project a result.
#[derive(Default)]
struct ParsedTable<'py> {
    /// Adjustments in degrees; `None` means the table is absent or disabled.
    values: Option<HashMap<String, PointOrbAdjustment>>,
    /// Caller order for deterministic validation and warnings.
    order: Vec<String>,
    /// Original numbers for explicit selections and integer sums.
    originals: Vec<OriginalLeaf<'py>>,
}

/// Convert one point's scalar or nested mapping and retain its Python leaves.
fn entry<'py>(
    value: &Bound<'py, PyAny>,
    point: &str,
    originals: &mut Vec<OriginalLeaf<'py>>,
) -> PyResult<PointOrbAdjustment> {
    if mapping(value)? {
        let mut entries = Vec::new();
        for item in value.call_method0("items")?.try_iter()? {
            let item = item?;
            let key = item.get_item(0)?;
            if !key.is_instance_of::<PyString>() {
                return Err(PyValueError::new_err(format!(
                    "point_orb_adjustments[{}] keys must be aspect names or '*', got {}.",
                    kerykeion_core::foundation::utilities::python_repr_str(point),
                    repr(&key)?
                )));
            }
            let name: String = key.extract()?;
            let original = item.get_item(1)?;
            let scalar = real(&original, point, Some(&name))?;
            originals.push(OriginalLeaf {
                point: point.into(),
                aspect: Some(name.clone()),
                value: original,
            });
            entries.push((name, scalar));
        }
        Ok(PointOrbAdjustment::OrderedPerAspect(entries))
    } else {
        let scalar = real(value, point, None)?;
        originals.push(OriginalLeaf {
            point: point.into(),
            aspect: None,
            value: value.clone(),
        });
        Ok(PointOrbAdjustment::Scalar(scalar))
    }
}

/// Read a table once, preserving the distinction between `None` and an empty mapping.
fn parsed_table<'py>(value: &Bound<'py, PyAny>) -> PyResult<ParsedTable<'py>> {
    let mut result = ParsedTable::default();
    if value.is_none() {
        return Ok(result);
    }
    let mut table = HashMap::new();
    for item in value.call_method0("items")?.try_iter()? {
        let item = item?;
        let key = item.get_item(0)?;
        if !key.is_instance_of::<PyString>() {
            return Err(PyValueError::new_err(format!(
                "point_orb_adjustments keys must be point names, got {}.",
                repr(&key)?
            )));
        }
        let name: String = key.extract()?;
        let entry = entry(&item.get_item(1)?, &name, &mut result.originals)?;
        result.order.push(name.clone());
        table.insert(name, entry);
    }
    result.values = Some(table);
    Ok(result)
}
/// Typed point overrides paired with their declared insertion order.
type PointOrbTable = (Option<HashMap<String, PointOrbAdjustment>>, Vec<String>);

/// Convert declared mapping fields once, preserving point and aspect insertion order.
pub(crate) fn table(value: &Bound<'_, PyAny>) -> PyResult<PointOrbTable> {
    let parsed = parsed_table(value)?;
    Ok((parsed.values, parsed.order))
}

/// Recover the exact number selected by Core, including a matched wildcard key.
fn original<'a, 'py>(
    parsed: &'a ParsedTable<'py>,
    point: &str,
    aspect: Option<&str>,
) -> PyResult<&'a Bound<'py, PyAny>> {
    parsed
        .originals
        .iter()
        .find(|leaf| leaf.point == point && leaf.aspect.as_deref() == aspect)
        .map(|leaf| &leaf.value)
        .ok_or_else(|| {
            pyo3::exceptions::PyRuntimeError::new_err("resolved orb leaf has no input projection")
        })
}

/// Return a selected Python number unchanged or project the typed sum in degrees.
fn projection<'py>(
    py: Python<'py>,
    parsed: &ParsedTable<'py>,
    first: &str,
    second: &str,
    result: aspects::orb_adjustments::OrbResolution<'_>,
) -> PyResult<Bound<'py, PyAny>> {
    use aspects::orb_adjustments::OrbResolution;
    match result {
        OrbResolution::Zero => Ok(0.0_f64.into_pyobject(py)?.into_any()),
        OrbResolution::Explicit {
            second: is_second,
            leaf,
        } => Ok(original(
            parsed,
            if is_second { second } else { first },
            leaf.aspect_key,
        )?
        .clone()),
        OrbResolution::Sum {
            value,
            first: one,
            second: two,
        } => {
            let integer = |point: &str,
                           leaf: Option<aspects::orb_adjustments::OrbLeaf<'_>>|
             -> PyResult<Option<i64>> {
                let Some(leaf) = leaf else { return Ok(None) };
                let value = original(parsed, point, leaf.aspect_key)?;
                if value.is_instance_of::<PyInt>() {
                    value.extract().map(Some)
                } else {
                    Ok(None)
                }
            };
            if let Some(integer) =
                aspects::orb_adjustments::integer_sum(integer(first, one)?, integer(second, two)?)
                    .map_err(|error| crate::convert::core_error(py, error))?
            {
                Ok(integer.into_pyobject(py)?.into_any())
            } else {
                Ok(value.into_pyobject(py)?.into_any())
            }
        }
    }
}

/// Report an invalid strategy as a Python `ValueError` with Core's diagnostic.
fn error(error: kerykeion_core::KerykeionError) -> PyErr {
    PyValueError::new_err(error.to_string())
}

/// Parse the public combination strategy before attempting to read any adjustments.
pub(crate) fn strategy(value: &str) -> PyResult<OrbAdjustmentStrategy> {
    OrbAdjustmentStrategy::parse(value).map_err(error)
}

/// Retain the same named logger owners as the public aspect modules.
///
/// Only their identities are retained: each record still calls the logger's
/// public method, observing current levels, filters and handlers. Unknown names
/// use ordinary lookup; no caller configuration or logging result is cached.
fn aspect_logger<'py>(py: Python<'py>, name: &str) -> PyResult<Bound<'py, PyAny>> {
    static FACTORY: PyOnceLock<Py<PyAny>> = PyOnceLock::new();
    static UTILITIES: PyOnceLock<Py<PyAny>> = PyOnceLock::new();
    static ORBS: PyOnceLock<Py<PyAny>> = PyOnceLock::new();
    let lookup = || crate::diagnostics::python_logger(py, name);
    let cached = match name {
        "kerykeion.aspects.factory" => &FACTORY,
        "kerykeion.aspects.utils" => &UTILITIES,
        "kerykeion.aspects.orb_utils" => &ORBS,
        _ => return lookup(),
    };
    Ok(cached
        .get_or_try_init(py, || lookup().map(Bound::unbind))?
        .bind(py)
        .clone())
}

/// Project an application diagnostic; no aspect implementation runs in Python.
pub(crate) fn diagnostic(py: Python<'_>, record: AspectDiagnostic) -> PyResult<()> {
    use aspects::{AspectDiagnosticArguments as Args, AspectDiagnosticLevel as Level};
    let logger = aspect_logger(py, record.logger)?;
    let method = match record.level {
        Level::Debug => "debug",
        Level::Warning => "warning",
    };
    match record.arguments {
        Args::None => {
            logger.call_method1(method, (record.message,))?;
        }
        Args::Name(name) => {
            logger.call_method1(method, (record.message, name))?;
        }
        Args::Names(names) => {
            logger.call_method1(method, (record.message, names))?;
        }
    }
    Ok(())
}

/// Validate every adjustment in caller order, warning on unrecognized aspect names.
#[pyfunction]
#[pyo3(signature = (*, value))]
fn orb_validate_table(value: &Bound<'_, PyAny>) -> PyResult<()> {
    let (table, order) = table(value)?;
    let sink = |record| diagnostic(value.py(), record).map_err(crate::convert::callback_error);
    aspects::orb_adjustments::validate(table.as_ref(), Some(&order), Some(&sink))
        .map_err(|error| crate::convert::core_error(value.py(), error))
}

/// Report whether at least one point has a mapping rather than a scalar adjustment.
#[pyfunction]
#[pyo3(signature = (*, value))]
fn orb_has_aspect_entries(value: &Bound<'_, PyAny>) -> PyResult<bool> {
    let (table, _) = table(value)?;
    Ok(aspects::has_aspect_keyed_adjustments(table.as_ref()))
}

/// Select a scalar, explicit aspect or wildcard without validating its numeric value.
#[pyfunction]
#[pyo3(signature = (*, value, aspect))]
fn orb_lookup_point<'py>(
    value: &Bound<'py, PyAny>,
    aspect: Option<&str>,
) -> PyResult<Bound<'py, PyAny>> {
    if value.is_none() || !mapping(value)? {
        return Ok(value.clone());
    }
    let mut fields = Vec::new();
    let mut originals = Vec::new();
    for item in value.call_method0("items")?.try_iter()? {
        let item = item?;
        let name: String = item.get_item(0)?.extract()?;
        let original = item.get_item(1)?;
        fields.push((name, 0.0));
        originals.push(original)
    }
    let selected = aspects::orb_adjustments::lookup_ordered_index(&fields, aspect);
    Ok(selected
        .map(|index| originals[index].clone())
        .unwrap_or_else(|| value.py().None().into_bound(value.py())))
}

/// Resolve one point pair in degrees, without reading the table for a disabled strategy.
#[pyfunction]
#[pyo3(signature = (*, first, second, value, strategy_name, aspect))]
fn orb_resolve_pair<'py>(
    first: &str,
    second: &str,
    value: &Bound<'py, PyAny>,
    strategy_name: &str,
    aspect: Option<&str>,
) -> PyResult<Bound<'py, PyAny>> {
    let strategy = strategy(strategy_name)?;
    if strategy == OrbAdjustmentStrategy::None_ {
        return Ok(0.0_f64.into_pyobject(value.py())?.into_any());
    }
    let table = parsed_table(value)?;
    let result = aspects::orb_adjustments::resolve_projection(
        first,
        second,
        table.values.as_ref(),
        strategy,
        aspect,
    )
    .map_err(|error| crate::convert::core_error(value.py(), error))?;
    projection(value.py(), &table, first, second, result)
}

/// Resolve an iterable of aspects in caller order, keeping the first position of duplicate keys.
/// Empty input still validates the strategy and the pair's wildcard sum.
#[pyfunction]
#[pyo3(signature = (*, first, second, value, strategy_name, names))]
fn orb_resolve_aspects<'py>(
    first: &str,
    second: &str,
    value: &Bound<'py, PyAny>,
    strategy_name: &str,
    names: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyDict>> {
    // A one-shot iterator can update the table or raise. Finish consuming it
    // before validating the strategy or capturing any point adjustments.
    let names = names
        .try_iter()?
        .map(|item| item?.extract::<String>())
        .collect::<PyResult<Vec<_>>>()?;
    let strategy = strategy(strategy_name)?;
    let table = if strategy == OrbAdjustmentStrategy::None_ {
        ParsedTable::default()
    } else {
        parsed_table(value)?
    };
    let result = PyDict::new(value.py());
    if names.is_empty() {
        aspects::resolve_pair_orb_adjustment(first, second, table.values.as_ref(), strategy, None)
            .map_err(|error| crate::convert::core_error(value.py(), error))?;
    }
    for name in names {
        let resolved = aspects::orb_adjustments::resolve_projection(
            first,
            second,
            table.values.as_ref(),
            strategy,
            Some(&name),
        )
        .map_err(|error| crate::convert::core_error(value.py(), error))?;
        result.set_item(
            name,
            projection(value.py(), &table, first, second, resolved)?,
        )?;
    }
    Ok(result)
}

/// Register the five public orb utility delegates on the extension module.
pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(orb_validate_table, module)?)?;
    module.add_function(wrap_pyfunction!(orb_lookup_point, module)?)?;
    module.add_function(wrap_pyfunction!(orb_has_aspect_entries, module)?)?;
    module.add_function(wrap_pyfunction!(orb_resolve_pair, module)?)?;
    module.add_function(wrap_pyfunction!(orb_resolve_aspects, module)?)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    //! Exercise the live configuration of retained Python loggers.

    use super::*;

    /// Changing levels or handlers must affect the next diagnostic immediately.
    #[test]
    fn retained_logger_observes_current_levels_and_handlers() {
        use aspects::{AspectDiagnosticArguments as Args, AspectDiagnosticLevel as Level};
        let _guard = crate::PYTHON_TEST_LOCK.lock().unwrap();
        Python::initialize();
        Python::attach(|py| {
            let logging = py.import("logging").unwrap();
            let logger = aspect_logger(py, "kerykeion.aspects.factory").unwrap();
            let old_level = logger.getattr("level").unwrap();
            let old_propagate = logger.getattr("propagate").unwrap();
            let buffer = py
                .import("io")
                .unwrap()
                .getattr("StringIO")
                .unwrap()
                .call0()
                .unwrap();
            let handler = logging
                .getattr("StreamHandler")
                .unwrap()
                .call1((&buffer,))
                .unwrap();
            let formatter = logging
                .getattr("Formatter")
                .unwrap()
                .call1(("%(levelname)s:%(message)s",))
                .unwrap();
            handler.call_method1("setFormatter", (formatter,)).unwrap();
            logger.call_method1("addHandler", (&handler,)).unwrap();
            logger.setattr("propagate", false).unwrap();
            let check = (|| -> PyResult<String> {
                let emit = |level, message: &str, arguments| {
                    diagnostic(
                        py,
                        AspectDiagnostic {
                            logger: "kerykeion.aspects.factory",
                            level,
                            message: message.into(),
                            arguments,
                        },
                    )
                };
                logger.call_method1("setLevel", (logging.getattr("DEBUG")?,))?;
                emit(Level::Debug, "point=%s", Args::Name("Sun".into()))?;
                logger.call_method1("setLevel", (logging.getattr("ERROR")?,))?;
                emit(Level::Warning, "suppressed", Args::None)?;
                logger.call_method1("setLevel", (logging.getattr("DEBUG")?,))?;
                logger.call_method1("removeHandler", (&handler,))?;
                emit(Level::Debug, "no handler", Args::None)?;
                logger.call_method1("addHandler", (&handler,))?;
                logger.call_method1("setLevel", (logging.getattr("WARNING")?,))?;
                emit(
                    Level::Warning,
                    "points=%s",
                    Args::Names(vec!["Moon".into(), "Mercury".into()]),
                )?;
                buffer.call_method0("getvalue")?.extract()
            })();
            logger.call_method1("removeHandler", (&handler,)).unwrap();
            logger.call_method1("setLevel", (old_level,)).unwrap();
            logger.setattr("propagate", old_propagate).unwrap();
            assert_eq!(
                check.unwrap(),
                "DEBUG:point=Sun\nWARNING:points=['Moon', 'Mercury']\n"
            );
        });
    }
}
