//! Direct built-in data capture and result construction for translation tables.
use kerykeion_core::configuration::translations::TranslationTree;
use pyo3::{
    prelude::*,
    types::{
        PyBool, PyBytes, PyDict, PyFloat, PyFrozenSet, PyInt, PyList, PyMappingProxy, PySet,
        PyString, PyTuple,
    },
};

/// Read Unicode code points intrinsically, including unpaired surrogates.
pub(super) fn codepoints(value: &Bound<'_, PyAny>) -> PyResult<Vec<u32>> {
    let text = value.cast::<PyString>()?;
    // SAFETY: the attached intrinsic string and every index remain valid.
    let length = unsafe { pyo3::ffi::PyUnicode_GetLength(text.as_ptr()) };
    if length < 0 {
        return Err(PyErr::fetch(text.py()));
    }
    let mut points = Vec::with_capacity(length as usize);
    for index in 0..length {
        let point = unsafe { pyo3::ffi::PyUnicode_ReadChar(text.as_ptr(), index) };
        if point == u32::MAX && PyErr::occurred(text.py()) {
            return Err(PyErr::fetch(text.py()));
        }
        points.push(point);
    }
    Ok(points)
}
fn capacity(depth: usize) -> PyResult<()> {
    if depth > 256 {
        Err(pyo3::exceptions::PyValueError::new_err(
            "settings nesting exceeds native capacity",
        ))
    } else {
        Ok(())
    }
}
/// Owned boundary references for one captured built-in mapping.
type MappingEntries<'py> = Vec<(Bound<'py, PyAny>, Bound<'py, PyAny>)>;

fn mapping_entries<'py>(value: &Bound<'py, PyAny>) -> PyResult<Option<MappingEntries<'py>>> {
    if let Ok(mapping) = value.cast::<PyDict>() {
        return Ok(Some(mapping.iter().collect()));
    }
    if let Ok(mapping) = value.cast::<PyMappingProxy>() {
        return Ok(Some(
            mapping
                .items()?
                .iter()
                .map(|pair| Ok((pair.get_item(0)?, pair.get_item(1)?)))
                .collect::<PyResult<_>>()?,
        ));
    }
    Ok(None)
}
/// Captured Python leaves never enter Core: its tree holds indices only.
pub(super) struct CapturedTranslations<'py> {
    values: Vec<Bound<'py, PyAny>>,
}
impl<'py> CapturedTranslations<'py> {
    pub(super) fn new() -> Self {
        Self { values: Vec::new() }
    }
    pub(super) fn capture(&mut self, value: &Bound<'py, PyAny>) -> PyResult<TranslationTree> {
        self.at(value, 0)
    }
    fn at(&mut self, value: &Bound<'py, PyAny>, depth: usize) -> PyResult<TranslationTree> {
        capacity(depth)?;
        let id = self.values.len();
        self.values.push(value.clone());
        if let Some(entries) = mapping_entries(value)? {
            let entries = entries
                .into_iter()
                .map(|(name, value)| Ok((codepoints(&name)?, self.at(&value, depth + 1)?)))
                .collect::<PyResult<_>>()?;
            return Ok(TranslationTree::Mapping {
                id: Some(id),
                entries,
            });
        }
        let truth = if value.is_none() {
            false
        } else if value.is_instance_of::<PyBool>() {
            value.extract::<bool>()?
        } else if value.is_instance_of::<PyInt>() {
            value.extract::<i64>()? != 0
        } else if value.is_instance_of::<PyFloat>() {
            value.extract::<f64>()? != 0.0
        } else if value.is_instance_of::<PyString>() {
            !codepoints(value)?.is_empty()
        } else if value.is_instance_of::<PyList>()
            || value.is_instance_of::<PyTuple>()
            || value.is_instance_of::<PySet>()
            || value.is_instance_of::<PyFrozenSet>()
            || value.is_instance_of::<PyBytes>()
        {
            value.len()? != 0
        } else {
            true
        }; // Opaque lookup leaves are returned directly, never evaluated.
        Ok(TranslationTree::Leaf {
            id,
            null: value.is_none(),
            truth,
        })
    }
    pub(super) fn original(&self, id: usize) -> Bound<'py, PyAny> {
        self.values[id].clone()
    }
    pub(super) fn construct(
        &self,
        py: Python<'py>,
        tree: &TranslationTree,
    ) -> PyResult<Bound<'py, PyAny>> {
        match tree {
            TranslationTree::Leaf { id, .. } => copy_data(&self.values[*id], 0),
            TranslationTree::Mapping { entries, .. } => {
                let mapping = PyDict::new(py);
                for (key, value) in entries {
                    mapping.set_item(
                        super::text_from_codepoints(py, key)?,
                        self.construct(py, value)?,
                    )?;
                }
                Ok(mapping.into_any())
            }
        }
    }
}
/// Build independent containers without Python copying hooks or serialization.
fn copy_data<'py>(value: &Bound<'py, PyAny>, depth: usize) -> PyResult<Bound<'py, PyAny>> {
    capacity(depth)?;
    let py = value.py();
    if value.is_none()
        || value.is_instance_of::<PyBool>()
        || value.is_instance_of::<PyInt>()
        || value.is_instance_of::<PyFloat>()
        || value.is_instance_of::<PyString>()
        || value.is_instance_of::<PyBytes>()
    {
        return Ok(value.clone());
    }
    if let Some(entries) = mapping_entries(value)? {
        let result = PyDict::new(py);
        for (key, item) in entries {
            result.set_item(copy_data(&key, depth + 1)?, copy_data(&item, depth + 1)?)?;
        }
        return Ok(result.into_any());
    }
    if let Ok(values) = value.cast::<PyList>() {
        return Ok(PyList::new(
            py,
            values
                .iter()
                .map(|item| copy_data(&item, depth + 1))
                .collect::<PyResult<Vec<_>>>()?,
        )?
        .into_any());
    }
    if let Ok(values) = value.cast::<PyTuple>() {
        return Ok(PyTuple::new(
            py,
            values
                .iter()
                .map(|item| copy_data(&item, depth + 1))
                .collect::<PyResult<Vec<_>>>()?,
        )?
        .into_any());
    }
    if let Ok(values) = value.cast::<PySet>() {
        return Ok(PySet::new(
            py,
            values
                .iter()
                .map(|item| copy_data(&item, depth + 1))
                .collect::<PyResult<Vec<_>>>()?,
        )?
        .into_any());
    }
    if let Ok(values) = value.cast::<PyFrozenSet>() {
        return Ok(PyFrozenSet::new(
            py,
            values
                .iter()
                .map(|item| copy_data(&item, depth + 1))
                .collect::<PyResult<Vec<_>>>()?,
        )?
        .into_any());
    }
    Err(pyo3::exceptions::PyTypeError::new_err(
        "settings copies support built-in data containers and immutable scalar values",
    ))
}
