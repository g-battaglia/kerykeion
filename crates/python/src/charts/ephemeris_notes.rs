//! Native projection for the public ephemeris-note helpers.

use std::collections::{BTreeMap, HashSet};

use kerykeion_core::configuration::translations::{ALL_LANGUAGES, ChartLanguage};
use kerykeion_core::foundation::models::SubjectRef;
use kerykeion_core::rendering::charts::ephemeris_notes::{self, NOTE_KEYS, SubjectNotes};
use kerykeion_core::subjects::chart_data::{ChartData, ChartSubjectRef};
use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyTuple};

use crate::convert::{callback_error, core_error};

#[pyfunction]
fn chart_note_labels(py: Python<'_>) -> PyResult<Bound<'_, PyDict>> {
    let labels = PyDict::new(py);
    for language in ALL_LANGUAGES {
        labels.set_item(
            language.as_code(),
            PyTuple::new(py, ephemeris_notes::note_labels(language))?,
        )?;
    }
    Ok(labels)
}

#[pyfunction]
#[pyo3(signature = (*, language_pack))]
fn chart_note_label_overrides<'py>(
    py: Python<'py>,
    language_pack: Option<&Bound<'py, PyAny>>,
) -> PyResult<Option<Bound<'py, PyDict>>> {
    let Some(language_pack) = language_pack else {
        return Ok(None);
    };
    let labels = PyDict::new(py);
    for key in NOTE_KEYS {
        if language_pack.contains(key)? {
            let value = language_pack.get_item(key)?;
            let label: String = value
                .extract()
                .map_err(|_| PyValueError::new_err(format!("{key} must be a string")))?;
            labels.set_item(key, label)?;
        }
    }
    Ok(Some(labels))
}

struct OwnedNotes {
    name: String,
    omitted: Vec<String>,
    approximate: Vec<String>,
}

impl OwnedNotes {
    fn as_notes(&self) -> SubjectNotes<'_> {
        SubjectNotes {
            name: &self.name,
            omitted: self.omitted.iter().map(String::as_str).collect(),
            approximate: self.approximate.iter().map(String::as_str).collect(),
        }
    }
}

fn append_if_approximate(point: &Bound<'_, PyAny>, names: &mut Vec<String>) -> PyResult<()> {
    if point.is_none() {
        return Ok(());
    }
    let precision = point.getattr("precision_class")?;
    if precision.extract::<Option<String>>()?.as_deref() == Some("approximate") {
        names.push(point.getattr("name")?.extract()?);
    }
    Ok(())
}

fn collect_subject(subject: &Bound<'_, PyAny>) -> PyResult<OwnedNotes> {
    let mut omitted = Vec::new();
    if let Some(warnings) = subject.getattr_opt("ephemeris_warnings")? {
        for warning in warnings.try_iter()? {
            omitted.push(warning?.getattr("point_name")?.extract()?);
        }
    }
    let mut approximate = Vec::new();
    if let Some(active) = subject.getattr_opt("active_points")? {
        for name in active.try_iter()? {
            let field = name?.extract::<String>()?.to_lowercase();
            if let Some(point) = subject.getattr_opt(&field)? {
                append_if_approximate(&point, &mut approximate)?;
            }
        }
    }
    for channel in ["fixed_stars", "active_midpoints"] {
        if let Some(points) = subject.getattr_opt(channel)? {
            for point in points.try_iter()? {
                append_if_approximate(&point?, &mut approximate)?;
            }
        }
    }
    let name = if omitted.is_empty() && approximate.is_empty() {
        String::new()
    } else {
        subject.getattr("name")?.str()?.to_str()?.into()
    };
    Ok(OwnedNotes {
        name,
        omitted,
        approximate,
    })
}

#[pyfunction]
#[pyo3(signature = (*, subjects, translate, language="EN", overrides=None))]
fn chart_collect_ephemeris_notes(
    subjects: &Bound<'_, PyAny>,
    translate: &Bound<'_, PyAny>,
    language: &str,
    overrides: Option<BTreeMap<String, String>>,
) -> PyResult<Vec<String>> {
    let py = subjects.py();
    let language = ChartLanguage::from_code(language).unwrap_or(ChartLanguage::En);
    let overrides = overrides.unwrap_or_default();
    let mut notes = Vec::new();
    let mut seen = HashSet::new();
    let mut owners = Vec::new();
    let mut translate_point = |key: &str, fallback: &str| {
        translate
            .call1((key, fallback))
            .and_then(|value| value.extract())
            .map_err(callback_error)
    };
    for root in subjects.try_iter()? {
        let mut pending = vec![(root?, None)];
        while let Some((owner, parent)) = pending.pop() {
            let subject = match parent {
                Some(slot) => match owner.getattr_opt(slot)? {
                    Some(parent) => parent,
                    None => continue,
                },
                None => owner,
            };
            if subject.is_none() || !seen.insert(subject.as_ptr()) {
                continue;
            }
            let source = collect_subject(&subject)?;
            notes.extend(
                ephemeris_notes::collect(
                    language,
                    &overrides,
                    [source.as_notes()],
                    &mut translate_point,
                )
                .map_err(|error| core_error(py, error))?,
            );
            // Read each parent after translating the preceding subject's notes.
            pending.extend([
                (subject.clone(), Some("second_subject")),
                (subject.clone(), Some("first_subject")),
            ]);
            owners.push(subject);
        }
    }
    Ok(notes)
}

/// Select the already converted note subjects using the identity of their public models.
pub(super) fn render_subjects<'a>(
    chart: &'a ChartData,
    first: &Bound<'_, PyAny>,
    second: &Bound<'_, PyAny>,
) -> PyResult<Option<Vec<SubjectRef<'a>>>> {
    let (first_subject, second_subject) = match chart {
        ChartData::CanonicalSingle(data) => (data.subject.as_ref(), None),
        ChartData::CanonicalDual(data) => (
            data.first_subject.as_ref(),
            Some(data.second_subject.as_ref()),
        ),
        _ => return Ok(None),
    };
    let mut seen = HashSet::new();
    let mut subjects = Vec::new();
    for (model, subject) in [(first, Some(first_subject)), (second, second_subject)] {
        let Some(subject) = subject else { continue };
        if !seen.insert(model.as_ptr()) {
            continue;
        }
        subjects.push(subject.fields());
        if let ChartSubjectRef::Composite(composite) = subject {
            for (slot, parent) in [
                ("first_subject", composite.first_subject.as_ref()),
                ("second_subject", composite.second_subject.as_ref()),
            ] {
                if seen.insert(model.getattr(slot)?.as_ptr()) {
                    subjects.push(parent.into());
                }
            }
        }
    }
    Ok(Some(subjects))
}

#[pyfunction]
#[pyo3(signature = (*, svg, notes, fill))]
fn chart_append_ephemeris_notes(
    py: Python<'_>,
    svg: String,
    notes: Vec<String>,
    fill: &str,
) -> PyResult<String> {
    ephemeris_notes::append(svg, &notes, fill).map_err(|error| core_error(py, error))
}

pub(super) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add("CHART_NOTE_KEYS", PyTuple::new(module.py(), NOTE_KEYS)?)?;
    module.add_function(wrap_pyfunction!(chart_note_labels, module)?)?;
    module.add_function(wrap_pyfunction!(chart_note_label_overrides, module)?)?;
    module.add_function(wrap_pyfunction!(chart_collect_ephemeris_notes, module)?)?;
    module.add_function(wrap_pyfunction!(chart_append_ephemeris_notes, module)?)?;
    Ok(())
}
