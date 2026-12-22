//! Typed public settings entry points and canonical built-in data construction.
use crate::convert::core_error;
use kerykeion_core::configuration::{
    chart_settings::{self, DynamicSettingKind},
    translations,
};
use pyo3::{
    exceptions::{PyAttributeError, PyDeprecationWarning, PyTypeError},
    prelude::*,
    types::{PyDict, PyFrozenSet, PyList, PySet, PyString, PyTuple},
};
mod data;
use data::{CapturedTranslations, codepoints};

/// Construct Unicode text from native code points without executing Python.
/// Surrogates remain intact; invalid code points report the decoder's error.
pub(super) fn text_from_codepoints<'py>(
    py: Python<'py>,
    points: &[u32],
) -> PyResult<Bound<'py, PyAny>> {
    let bytes = points
        .iter()
        .flat_map(|point| point.to_le_bytes())
        .collect::<Vec<_>>();
    let mut order = -1;
    // SAFETY: the byte buffer lives for the synchronous stable-ABI conversion.
    unsafe {
        Bound::from_owned_ptr_or_err(
            py,
            pyo3::ffi::PyUnicode_DecodeUTF32(
                bytes.as_ptr().cast(),
                bytes.len() as isize,
                c"surrogatepass".as_ptr(),
                &mut order,
            ),
        )
    }
}

/// Project one immutable built-in language pack as a fresh Python dictionary.
pub(crate) fn builtin_language(
    py: Python<'_>,
    language: translations::ChartLanguage,
) -> PyResult<Bound<'_, PyDict>> {
    let output = PyDict::new(py);
    for (key, text) in translations::language_entries(language) {
        if let Some((block, leaf)) = key.split_once('.') {
            let nested = match output.get_item(block)? {
                Some(existing) => existing.cast_into::<PyDict>()?,
                None => {
                    let nested = PyDict::new(py);
                    output.set_item(block, &nested)?;
                    nested
                }
            };
            nested.set_item(leaf, text)?;
        } else {
            output.set_item(key, text)?;
        }
    }
    Ok(output)
}

#[pyfunction]
fn settings_default_languages(py: Python<'_>) -> PyResult<Bound<'_, PyDict>> {
    let table = PyDict::new(py);
    for language in translations::ALL_LANGUAGES {
        table.set_item(language.as_code(), builtin_language(py, language)?)?;
    }
    Ok(table)
}

fn language_for(value: &Bound<'_, PyAny>) -> Option<translations::ChartLanguage> {
    let code = value.cast::<PyString>().ok()?.to_str().ok()?;
    translations::ChartLanguage::from_code(code)
}

fn builtin_pair(
    py: Python<'_>,
    selected: Option<translations::ChartLanguage>,
) -> PyResult<Bound<'_, PyDict>> {
    let table = PyDict::new(py);
    let english = translations::ChartLanguage::En;
    table.set_item(english.as_code(), builtin_language(py, english)?)?;
    if let Some(language) = selected.filter(|language| *language != english) {
        table.set_item(language.as_code(), builtin_language(py, language)?)?;
    }
    Ok(table)
}

#[pyfunction]
#[pyo3(signature = (*, overrides = None))]
fn settings_load_language_settings<'py>(
    py: Python<'py>,
    overrides: Option<&Bound<'py, PyAny>>,
) -> PyResult<Bound<'py, PyAny>> {
    let table = settings_default_languages(py)?;
    let Some(overrides) = overrides else {
        return Ok(table.into_any());
    };
    let mut values = CapturedTranslations::new();
    let table = values.capture(table.as_any())?;
    let overrides = values.capture(overrides)?;
    let merged = translations::load_captured_languages(&table, Some(&overrides))
        .map_err(|error| core_error(py, error))?;
    values.construct(py, &merged)
}

#[pyfunction]
#[pyo3(signature = (*, language, overrides = None))]
fn settings_load_language_pair<'py>(
    language: &Bound<'py, PyAny>,
    overrides: Option<&Bound<'py, PyAny>>,
) -> PyResult<(Bound<'py, PyAny>, Bound<'py, PyAny>)> {
    let py = language.py();
    let table = builtin_pair(py, language_for(language))?;
    let language = codepoints(language)?;
    let mut values = CapturedTranslations::new();
    let table = values.capture(table.as_any())?;
    let overrides = overrides.map(|value| values.capture(value)).transpose()?;
    let (selected, english) =
        translations::load_captured_language_pair(&table, &language, overrides.as_ref())
            .map_err(|error| core_error(py, error))?;
    Ok((
        values.construct(py, &selected)?,
        values.construct(py, &english)?,
    ))
}

#[pyfunction]
#[pyo3(signature = (*, path, default, language = None, explicit = None, fallback = None))]
fn settings_get_translations<'py>(
    path: &Bound<'py, PyAny>,
    default: &Bound<'py, PyAny>,
    language: Option<&Bound<'py, PyAny>>,
    explicit: Option<&Bound<'py, PyAny>>,
    fallback: Option<&Bound<'py, PyAny>>,
) -> PyResult<Bound<'py, PyAny>> {
    let selected = language.and_then(language_for);
    let table = builtin_pair(path.py(), selected)?;
    let path = codepoints(path)?;
    let language = language.map(codepoints).transpose()?;
    let mut values = CapturedTranslations::new();
    let table = values.capture(table.as_any())?;
    let explicit = explicit.map(|value| values.capture(value)).transpose()?;
    let fallback = fallback.map(|value| values.capture(value)).transpose()?;
    Ok(translations::captured_translation(
        &table,
        &path,
        language.as_deref(),
        explicit.as_ref(),
        fallback.as_ref(),
    )
    .map(|id| values.original(id))
    .unwrap_or_else(|| default.clone()))
}

#[pyfunction]
#[pyo3(signature = (*, source = None))]
fn settings_load_settings_mapping<'py>(
    py: Python<'py>,
    source: Option<&Bound<'py, PyAny>>,
) -> PyResult<Bound<'py, PyAny>> {
    let kwargs = PyDict::new(py);
    kwargs.set_item("stacklevel", 2)?;
    py.import("warnings")?.getattr("warn")?.call(("load_settings_mapping is deprecated and will be removed in kerykeion 7.0.0; use kerykeion.settings.translations.load_language_settings instead",py.get_type::<PyDeprecationWarning>()),Some(&kwargs))?;
    let languages = settings_load_language_settings(py, source)?;
    let result = PyDict::new(py);
    result.set_item("language_settings", languages)?;
    Ok(result.into_any())
}

fn data_items<'py>(value: &Bound<'py, PyAny>) -> PyResult<Vec<Bound<'py, PyAny>>> {
    if let Ok(value) = value.cast::<PyList>() {
        return Ok(value.iter().collect());
    }
    if let Ok(value) = value.cast::<PyTuple>() {
        return Ok(value.iter().collect());
    }
    if let Ok(value) = value.cast::<PySet>() {
        return Ok(value.iter().collect());
    }
    if let Ok(value) = value.cast::<PyFrozenSet>() {
        return Ok(value.iter().collect());
    }
    Err(PyTypeError::new_err(
        "settings sequences must be built-in lists, tuples or sets",
    ))
}
#[pyfunction]
#[pyo3(signature = (*, name, known))]
fn settings_resolve_glyph_id<'py>(
    name: &Bound<'py, PyAny>,
    known: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let points = codepoints(name)?;
    let known = data_items(known)?
        .iter()
        .map(codepoints)
        .collect::<PyResult<Vec<_>>>()?
        .contains(&points);
    match chart_settings::resolve_captured_glyph(&points, known) {
        Some(symbol) => Ok(PyString::new(name.py(), symbol).into_any()),
        None => Ok(name.clone()),
    }
}
fn dynamic_settings<'py>(
    names: &Bound<'py, PyAny>,
    existing: &Bound<'py, PyAny>,
    base: i64,
    color: &Bound<'py, PyAny>,
    kind: DynamicSettingKind,
) -> PyResult<Bound<'py, PyAny>> {
    let py = names.py();
    let names = data_items(names)?;
    let points = names.iter().map(codepoints).collect::<PyResult<Vec<_>>>()?;
    let mut known = Vec::new();
    for entry in data_items(existing)? {
        let mapping = entry.cast::<PyDict>()?;
        if let Some(name) = mapping.get_item("name")?
            && name.is_instance_of::<PyString>()
        {
            known.push(codepoints(&name)?);
        }
    }
    codepoints(color)?;
    let entries = chart_settings::dynamic_settings_entries(kind, &points, &known, base)
        .map_err(|error| core_error(py, error))?;
    let output = PyList::empty(py);
    for entry in entries {
        let fields = PyDict::new(py);
        fields.set_item("id", entry.id)?;
        fields.set_item("name", &names[entry.input])?;
        fields.set_item("color", color)?;
        fields.set_item("element_points", 0)?;
        fields.set_item("label", text_from_codepoints(py, &entry.label)?)?;
        fields.set_item("glyph_id", kind.glyph())?;
        output.append(fields)?;
    }
    Ok(output.into_any())
}
#[pyfunction]
#[pyo3(signature = (*, names, existing, base, color))]
fn settings_dynamic_fixed_stars<'py>(
    names: &Bound<'py, PyAny>,
    existing: &Bound<'py, PyAny>,
    base: i64,
    color: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    dynamic_settings(names, existing, base, color, DynamicSettingKind::FixedStar)
}
#[pyfunction]
#[pyo3(signature = (*, names, existing, base, color))]
fn settings_dynamic_midpoints<'py>(
    names: &Bound<'py, PyAny>,
    existing: &Bound<'py, PyAny>,
    base: i64,
    color: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    dynamic_settings(names, existing, base, color, DynamicSettingKind::Midpoint)
}
#[pyfunction]
#[pyo3(signature = (*, text))]
fn settings_has_visible_text(text: &Bound<'_, PyAny>) -> PyResult<bool> {
    Ok(chart_settings::has_visible_codepoints(codepoints(text)?))
}
fn optional_attribute<'py>(
    value: &Bound<'py, PyAny>,
    name: &str,
    declarations: Option<&[&str]>,
) -> PyResult<Option<Bound<'py, PyAny>>> {
    if declarations.is_some_and(|fields| !fields.contains(&name)) {
        return Ok(None);
    }
    match value.getattr(name) {
        Ok(value) => Ok(Some(value)),
        Err(error) if error.is_instance_of::<PyAttributeError>(value.py()) => Ok(None),
        Err(error) => Err(error),
    }
}
#[pyfunction]
#[pyo3(signature = (*, subject))]
fn settings_return_label_keys(
    subject: &Bound<'_, PyAny>,
) -> PyResult<(&'static str, &'static str)> {
    let declarations = crate::convert::models::declared_fields(subject)?;
    let name = optional_attribute(subject, "return_type", declarations)?
        .and_then(|value| value.extract::<String>().ok());
    let kind = name
        .as_deref()
        .and_then(|name| kerykeion_core::techniques::returns::ReturnType::parse(name).ok());
    Ok(kerykeion_core::techniques::returns::return_label_keys(kind))
}
#[pyfunction]
#[pyo3(signature = (*, subject, eligible))]
fn settings_subject_diurnality(
    subject: &Bound<'_, PyAny>,
    eligible: &Bound<'_, PyAny>,
) -> PyResult<bool> {
    let declarations = crate::convert::models::declared_fields(subject)?;
    let perspective = optional_attribute(subject, "perspective_type", declarations)?
        .filter(|value| value.is_instance_of::<PyString>())
        .map(|value| codepoints(&value))
        .transpose()?;
    let eligible = data_items(eligible)?
        .iter()
        .map(codepoints)
        .collect::<PyResult<Vec<_>>>()?;
    let present = optional_attribute(subject, "is_diurnal", declarations)?
        .is_some_and(|value| !value.is_none());
    Ok(chart_settings::captured_subject_diurnality(
        perspective.as_deref(),
        present,
        &eligible,
    ))
}
#[pyfunction]
fn settings_default_sweph_download_dir(py: Python<'_>) -> PyResult<Bound<'_, PyAny>> {
    let path = kerykeion_core::backend::data_setup::default_target_dir_checked()
        .map_err(|error| pyo3::exceptions::PyOSError::new_err(error.to_string()))?;
    Ok(path.into_os_string().into_pyobject(py)?.into_any())
}
/// Expose the built-in default sidereal mode to public settings modules.
#[pyfunction]
fn settings_default_sidereal_mode() -> &'static str {
    kerykeion_core::configuration::settings::DEFAULT_SIDEREAL_MODE.as_str()
}

pub(super) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(settings_default_sidereal_mode, module)?)?;
    module.add_function(wrap_pyfunction!(settings_default_languages, module)?)?;
    module.add_function(wrap_pyfunction!(settings_load_language_settings, module)?)?;
    module.add_function(wrap_pyfunction!(settings_load_language_pair, module)?)?;
    module.add_function(wrap_pyfunction!(settings_get_translations, module)?)?;
    module.add_function(wrap_pyfunction!(settings_load_settings_mapping, module)?)?;
    module.add_function(wrap_pyfunction!(settings_resolve_glyph_id, module)?)?;
    module.add_function(wrap_pyfunction!(settings_dynamic_fixed_stars, module)?)?;
    module.add_function(wrap_pyfunction!(settings_dynamic_midpoints, module)?)?;
    module.add_function(wrap_pyfunction!(settings_has_visible_text, module)?)?;
    module.add_function(wrap_pyfunction!(settings_return_label_keys, module)?)?;
    module.add_function(wrap_pyfunction!(settings_subject_diurnality, module)?)?;
    module.add_function(wrap_pyfunction!(
        settings_default_sweph_download_dir,
        module
    )?)?;
    Ok(())
}
