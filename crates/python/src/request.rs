//! Immutable private Python handle to a fully resolved native subject request.

use super::errors::native_error;
use super::input::SubjectInput;
use kerykeion_core::subjects::subject::{BirthData, PreparedSubject};
use pyo3::prelude::*;
use pyo3::types::PyType;
use pythonize::depythonize;

/// Checked native input prepared without an engine, clock or timezone lookup.
///
/// Frozen at the Python boundary as well as in the core. This is not a public
/// AstrologicalSubjectModel: that mutable Pydantic class belongs to the facade.
#[pyclass(frozen, module = "kerykeion._native")]
pub(super) struct PreparedRequest {
    /// Owned checked core request, never exposed for unchecked mutation.
    pub(super) subject: PreparedSubject,
}

#[pymethods]
impl PreparedRequest {
    /// Prepare complete caller-resolved fields and whole-second local-minus-UTC.
    #[new]
    fn new(fields: &Bound<'_, PyAny>, offset_seconds: i32) -> PyResult<Self> {
        let input: SubjectInput = depythonize(fields)?;
        let birth = BirthData::from(input);
        Ok(Self {
            subject: PreparedSubject::from_civil_offset(&birth, offset_seconds)
                .map_err(|e| native_error(e, &[]))?,
        })
    }

    /// Consume the current helper's resolved JD/ISO values without offset re-resolution.
    ///
    /// Raw Python conversions remain this private checked boundary's errors;
    /// the public source helper runs before it, with its own narrower handlers.
    #[classmethod]
    fn from_resolved_moment(
        _class: &Bound<'_, PyType>,
        fields: &Bound<'_, PyAny>,
        julian_day: f64,
        local_iso: String,
        utc_iso: String,
    ) -> PyResult<Self> {
        let input: SubjectInput = depythonize(fields)?;
        let birth = BirthData::from(input);
        Ok(Self {
            subject: PreparedSubject::from_resolved_moment(
                &birth,
                kerykeion_core::foundation::time::ResolvedMoment {
                    local_iso,
                    utc_iso,
                    julian_day,
                },
            )
            .map_err(|e| native_error(e, &[]))?,
        })
    }

    /// Effective UT Julian day, computed before any ephemeris operation.
    #[getter]
    fn julian_day(&self) -> f64 {
        self.subject.julian_day()
    }
}
