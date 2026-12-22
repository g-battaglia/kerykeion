//! Public information-builder calls over typed chart fields and Core rows.

use std::sync::Mutex;

use kerykeion_core::foundation::systems::SiderealMode;
use kerykeion_core::rendering::aspect_grids::AspectListError;
use kerykeion_core::rendering::charts::ChartDrawer;
use kerykeion_core::rendering::info_rows::{self as rows, InfoOptions, SiderealNameRowPrefix};
use kerykeion_core::subjects::chart_data::AnySubject;
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyTuple};

use super::DrawerInputs;
use super::render_error;
use crate::convert::ephe::{CapturedEphe, EphemerisHandle, original_native_operation};
use crate::convert::{callback_error, core_error};

/// Capture the shared provider at the admitted info stage. Ordinary mode names
/// use only native metadata, including when no ephemeris owner is open.
pub(super) fn sidereal_name(
    mode: SiderealMode,
    _prefix: SiderealNameRowPrefix<'_>,
) -> Result<String, AspectListError> {
    Python::attach(|py| resolve_sidereal_name(py, mode))
        .map_err(|error| AspectListError::Application(callback_error(error)))
}

/// Apply the caller-visible prefix before calling ephe. Leave its completed
/// keys alone after success so the callback can observe or edit the same dict.
pub(super) fn renderer_sidereal_name(
    mode: SiderealMode,
    prefix: SiderealNameRowPrefix<'_>,
    fields: &Py<PyDict>,
    written: &Mutex<Vec<&'static str>>,
) -> Result<String, AspectListError> {
    Python::attach(|py| {
        let fields = fields.bind(py);
        for (key, value) in prefix.fields() {
            fields.set_item(key, value)?;
        }
        written
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .extend(prefix.retained_keys());
        resolve_sidereal_name(py, mode)
    })
    .map_err(|error| AspectListError::Application(callback_error(error)))
}

fn resolve_sidereal_name(py: Python<'_>, mode: SiderealMode) -> PyResult<String> {
    let provider = CapturedEphe::capture_provider(py)?;
    let operation = provider.getattr("get_ayanamsa_name")?;
    let constant = provider.getattr(format!("SIDM_{}", mode.as_str()))?;
    if original_native_operation(&provider, &operation, "get_ayanamsa_name") {
        let handle = provider.extract::<PyRef<'_, EphemerisHandle>>()?;
        let mode = if handle.facade_is_leb() {
            crate::ephe_calendar::arguments::lib_operand(&constant, "sidmode")?
        } else {
            crate::session::c_int(&constant)?
        };
        return crate::ephe_calendar::names::ephe_ayanamsa_name_typed(&handle, mode);
    }
    let value = operation.call1((constant,))?;
    if value.is_none() {
        Ok("None".to_owned())
    } else {
        value.extract()
    }
}

fn subject(value: &Bound<'_, PyAny>) -> PyResult<AnySubject> {
    crate::chart_factory::subject(value)
}

fn optional_subject(value: &Bound<'_, PyAny>) -> PyResult<Option<AnySubject>> {
    if value.is_none() {
        Ok(None)
    } else {
        subject(value).map(Some)
    }
}

fn diurnal_wheel(value: &(AnySubject, String)) -> rows::DiurnalWheel<'_> {
    let fields = value.0.as_ref().fields();
    rows::DiurnalWheel {
        perspective: fields.perspective_type(),
        is_diurnal: fields.is_diurnal(),
        wheel_name: std::borrow::Cow::Borrowed(value.1.as_str()),
        utc_datetime: fields.iso_formatted_utc_datetime().unwrap_or(""),
    }
}

fn with_information<T>(
    owner: &DrawerInputs<'_>,
    build: impl FnOnce(&ChartDrawer<'_>, &InfoOptions) -> PyResult<T>,
) -> PyResult<T> {
    let (options, _) = owner.state()?;
    let options = owner.public_options(options)?;
    let flags = InfoOptions {
        show_diurnality: options.show_diurnality,
        show_relationship_score: options.show_relationship_score,
        show_polar_fallback_note: options.show_polar_fallback_note,
        show_ayanamsa_value: options.show_ayanamsa_value,
    };
    let chart = owner.document()?;
    let drawer = ChartDrawer::with_options(&chart, options)
        .map_err(|error| core_error(owner.py(), error))?;
    build(&drawer, &flags)
}

#[pyfunction]
#[pyo3(signature = (*, owner))]
fn drawer_zodiac_info(owner: DrawerInputs<'_>) -> PyResult<String> {
    with_information(&owner, |drawer, flags| {
        rows::zodiac_info_with_name_lookup(
            drawer.first_subject_fields(),
            drawer.second_subject_fields(),
            flags.show_ayanamsa_value,
            drawer.translator(),
            Some(&sidereal_name),
        )
        .map_err(|error| render_error(owner.py(), error))
    })
}

#[pyfunction]
#[pyo3(signature = (*, owner))]
fn drawer_zodiac_displays_ayanamsa(owner: DrawerInputs<'_>) -> PyResult<bool> {
    with_information(&owner, |drawer, _| {
        Ok(rows::zodiac_row_carries_an_ayanamsa_with_subjects(
            drawer.first_subject_fields(),
        ))
    })
}

#[pyfunction]
#[pyo3(signature = (*, owner, subject_model, prefix))]
fn drawer_lunar_phase_line(
    owner: DrawerInputs<'_>,
    subject_model: &Bound<'_, PyAny>,
    prefix: &str,
) -> PyResult<String> {
    with_information(&owner, |drawer, _| {
        let subject = subject(subject_model)?;
        rows::lunar_phase_info_line_with_subjects(
            subject.as_ref().fields(),
            prefix,
            drawer.translator(),
        )
        .map_err(|error| render_error(owner.py(), error))
    })
}

#[pyfunction]
#[pyo3(signature = (*, owner, second_subject, row_index))]
fn drawer_domification_info(
    owner: DrawerInputs<'_>,
    second_subject: &Bound<'_, PyAny>,
    row_index: u8,
) -> PyResult<String> {
    with_information(&owner, |drawer, flags| {
        let second = optional_subject(second_subject)?;
        rows::domification_info_with_subjects(
            drawer.first_subject_fields(),
            second.as_ref().map(|value| value.as_ref().fields()),
            flags,
            row_index,
            drawer.translator(),
        )
        .map_err(|error| render_error(owner.py(), error))
    })
}

#[pyfunction]
#[pyo3(signature = (*, owner, subject_model, row_index, drop))]
fn drawer_perspective_info(
    owner: DrawerInputs<'_>,
    subject_model: &Bound<'_, PyAny>,
    row_index: Option<u8>,
    drop: f64,
) -> PyResult<String> {
    with_information(&owner, |drawer, _| {
        let subject = subject(subject_model)?;
        rows::perspective_info(
            subject.as_ref().fields().perspective_type(),
            row_index,
            drop,
            drawer.translator(),
        )
        .map_err(|error| render_error(owner.py(), error))
    })
}

/// Update only the perspective row if packing moved it to a wider slot.
#[pyfunction]
#[pyo3(signature = (*, owner, template, subject_model, written_index, drop))]
fn drawer_refit_perspective(
    owner: DrawerInputs<'_>,
    template: &Bound<'_, PyDict>,
    subject_model: &Bound<'_, PyAny>,
    written_index: usize,
    drop: f64,
) -> PyResult<()> {
    with_information(&owner, |drawer, _| {
        let subject = subject(subject_model)?;
        let mut bottom = std::array::from_fn(|_| String::new());
        // Only rows below the target determine where it lands. Leave the
        // target empty so an unchanged slot is distinguishable from a refit.
        for (index, row) in bottom
            .iter_mut()
            .enumerate()
            .skip(written_index.saturating_add(1))
        {
            *row = template
                .get_item(format!("bottom_left_{index}"))?
                .map(|value| value.extract())
                .transpose()?
                .unwrap_or_default();
        }
        rows::refit_perspective_to_landing(
            &mut bottom,
            subject.as_ref().fields().perspective_type(),
            written_index,
            drop,
            drawer.translator(),
        )
        .map_err(|error| render_error(owner.py(), error))?;
        if let Some(row) = bottom.get(written_index).filter(|row| !row.is_empty()) {
            template.set_item(format!("bottom_left_{written_index}"), row)?;
        }
        Ok(())
    })
}

#[pyfunction]
#[pyo3(signature = (*, owner, subject_model, second_subject, row_index))]
fn drawer_houses_info(
    owner: DrawerInputs<'_>,
    subject_model: &Bound<'_, PyAny>,
    second_subject: &Bound<'_, PyAny>,
    row_index: u8,
) -> PyResult<String> {
    with_information(&owner, |drawer, flags| {
        let first = subject(subject_model)?;
        let second = optional_subject(second_subject)?;
        rows::houses_system_info_with_subjects(
            first.as_ref().fields(),
            second.as_ref().map(|value| value.as_ref().fields()),
            flags,
            row_index,
            drawer.translator(),
        )
        .map_err(|error| render_error(owner.py(), error))
    })
}

#[pyfunction]
#[pyo3(signature = (*, owner, template, subject_model, prefix, key, row_index))]
fn drawer_set_lunar_phase_row(
    owner: DrawerInputs<'_>,
    template: &Bound<'_, PyAny>,
    subject_model: &Bound<'_, PyAny>,
    prefix: &str,
    key: &str,
    row_index: Option<u8>,
) -> PyResult<()> {
    with_information(&owner, |drawer, _| {
        let subject = subject(subject_model)?;
        let row = rows::lunar_phase_info(
            subject.as_ref().fields().lunar_phase(),
            prefix,
            row_index,
            drawer.translator(),
        )
        .map_err(|error| render_error(owner.py(), error))?;
        template.set_item(key, row)
    })
}

#[pyfunction]
#[pyo3(signature = (*, owner, subject_model))]
fn drawer_diurnality_info(
    owner: DrawerInputs<'_>,
    subject_model: &Bound<'_, PyAny>,
) -> PyResult<String> {
    with_information(&owner, |drawer, flags| {
        let subject = subject(subject_model)?;
        Ok(rows::diurnality_info_with_subjects(
            subject.as_ref().fields(),
            flags.show_diurnality,
            drawer.translator(),
        ))
    })
}

#[pyfunction]
#[pyo3(signature = (*, owner))]
fn drawer_relationship_score_info(owner: DrawerInputs<'_>) -> PyResult<(String, String)> {
    with_information(&owner, |drawer, _| {
        drawer
            .relationship_score_rows()
            .map_err(|error| render_error(owner.py(), error))
    })
}

fn diurnal_subject(value: &Bound<'_, PyTuple>) -> PyResult<(AnySubject, String)> {
    Ok((subject(&value.get_item(0)?)?, value.get_item(1)?.extract()?))
}

#[pyfunction]
#[pyo3(signature = (*, owner, first, second, second_may_be_directed, row_index))]
fn drawer_dual_diurnality_info(
    owner: DrawerInputs<'_>,
    first: Option<&Bound<'_, PyTuple>>,
    second: Option<&Bound<'_, PyTuple>>,
    second_may_be_directed: bool,
    row_index: u8,
) -> PyResult<String> {
    with_information(&owner, |drawer, flags| {
        let first = first.map(diurnal_subject).transpose()?;
        let second = second.map(diurnal_subject).transpose()?;
        rows::dual_diurnality_info(
            first.as_ref().map(diurnal_wheel),
            second.as_ref().map(diurnal_wheel),
            second_may_be_directed,
            row_index,
            flags,
            drawer.translator(),
        )
        .map_err(|error| render_error(owner.py(), error))
    })
}

#[pyfunction]
#[pyo3(signature = (*, owner, latitude, longitude, use_abbreviations))]
fn drawer_location_coordinates(
    owner: DrawerInputs<'_>,
    latitude: f64,
    longitude: f64,
    use_abbreviations: bool,
) -> PyResult<(String, String)> {
    with_information(&owner, |drawer, _| {
        let labels = drawer.translator();
        let pair = if use_abbreviations {
            rows::location_coordinates(latitude, longitude, labels)
        } else {
            rows::location_coordinates_words(latitude, longitude, labels)
        };
        pair.map_err(|error| render_error(owner.py(), error))
    })
}

pub(super) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(drawer_zodiac_info, module)?)?;
    module.add_function(wrap_pyfunction!(drawer_zodiac_displays_ayanamsa, module)?)?;
    module.add_function(wrap_pyfunction!(drawer_lunar_phase_line, module)?)?;
    module.add_function(wrap_pyfunction!(drawer_domification_info, module)?)?;
    module.add_function(wrap_pyfunction!(drawer_perspective_info, module)?)?;
    module.add_function(wrap_pyfunction!(drawer_refit_perspective, module)?)?;
    module.add_function(wrap_pyfunction!(drawer_houses_info, module)?)?;
    module.add_function(wrap_pyfunction!(drawer_set_lunar_phase_row, module)?)?;
    module.add_function(wrap_pyfunction!(drawer_diurnality_info, module)?)?;
    module.add_function(wrap_pyfunction!(drawer_relationship_score_info, module)?)?;
    module.add_function(wrap_pyfunction!(drawer_dual_diurnality_info, module)?)?;
    module.add_function(wrap_pyfunction!(drawer_location_coordinates, module)?)?;
    Ok(())
}
