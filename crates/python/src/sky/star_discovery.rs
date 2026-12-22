//! Typed fixed-star discovery boundary over the captured public ephemeris seam.
use crate::convert::{
    callback_error, core_error,
    ephe::{CapturedCleanup, CapturedEphe},
};
use crate::ephe_session::TraceCleanup;
use crate::subject_typed_backend::SubjectBackend;
use kerykeion_core::{
    KerykeionError, Result,
    backend::{
        SiderealModeWithParams,
        session::configuration::{SessionConfiguration, SessionScope},
    },
    configuration::settings::DEFAULT_SIDEREAL_MODE,
    foundation::enums::ZodiacType,
    sky::fixed_stars::{self, DiscoveryPosition, DiscoveryProvider},
};
use pyo3::{
    exceptions::{PyOverflowError, PyTypeError},
    prelude::*,
    types::{PyDict, PyList, PyType},
};

struct Provider<'a, 'py> {
    captured: &'a CapturedEphe<'py>,
    day: f64,
    flags: i32,
    sidereal_flag: i32,
    equatorial_flag: i32,
    mode: Option<SiderealModeWithParams>,
    cleanup: Option<CapturedCleanup>,
    // A successful ecliptic call and its optional declination share one isolated
    // native trace. Nonconjunctions release it before the next star is read.
    star_trace_scope: Option<TraceCleanup>,
    trace_enabled: bool,
}
impl Provider<'_, '_> {
    /// Configure a replaced public reader once, before per-star recovery starts.
    /// Read the documented data path and, for sidereal inputs without an
    /// explicit mode, its public default. USER parameters retain their Julian
    /// reference day and degree offset; no position or clock conversion runs.
    /// Call only the captured provider's public path/mode setters, with the
    /// existing typed validation and missing-constant error mapping. Setter
    /// failures belong to session entry and still receive scope cleanup.
    fn configure_replacement(&self, zodiac: ZodiacType) -> PyResult<()> {
        let py = self.captured.provider.py();
        let mode = self.mode.map(|value| value.mode.as_str());
        SessionConfiguration {
            zodiac_type: Some(zodiac.as_str().to_owned()),
            sidereal_mode: mode.map(str::to_owned),
            custom_ayanamsa_t0: self.mode.and_then(|value| value.custom_t0),
            custom_ayanamsa_ayan_t0: self.mode.and_then(|value| value.custom_ayan_t0),
            ..SessionConfiguration::default()
        }
        .validate(true)
        .map_err(pyo3::exceptions::PyValueError::new_err)?;
        let path = py
            .import("kerykeion.ephemeris_backend.backend")?
            .getattr("EPHE_DATA_PATH")?
            .extract::<Option<String>>()?;
        self.captured
            .provider
            .getattr("set_ephe_path")?
            .call1((path,))?;
        if zodiac == ZodiacType::Sidereal {
            let name = mode.unwrap_or_else(|| DEFAULT_SIDEREAL_MODE.as_str());
            let constant = format!("SIDM_{name}");
            let code = match self.captured.provider.getattr(constant.as_str()) {
                Ok(value) => value.extract::<i32>()?,
                Err(error) if error.is_instance_of::<pyo3::exceptions::PyAttributeError>(py) => {
                    let mode = mode
                        .map(kerykeion_core::foundation::utilities::python_repr_str)
                        .unwrap_or_else(|| "None".into());
                    let message = format!(
                        "Unknown sidereal_mode {mode}: the ephemeris backend has no ayanamsa constant {}.",
                        kerykeion_core::foundation::utilities::python_repr_str(&constant)
                    );
                    let missing = pyo3::exceptions::PyValueError::new_err(message);
                    missing.set_context(py, Some(error));
                    missing.set_cause(py, None);
                    return Err(missing);
                }
                Err(error) => return Err(error),
            };
            let setter = self.captured.provider.getattr("set_sid_mode")?;
            if mode == Some("USER") {
                let mode = self.mode.expect("validated USER mode");
                setter.call1((
                    code,
                    mode.custom_t0.expect("validated USER epoch"),
                    mode.custom_ayan_t0.expect("validated USER offset"),
                ))?;
            } else {
                setter.call1((code,))?;
            }
        }
        Ok(())
    }

    /// Finish an opened reader or replacement-entry scope before projection.
    /// Empty scans do not enter; a replacement provider retains its captured
    /// cleanup callback. Taking the reader prevents cleanup retry.
    fn finish(&mut self, prior: Option<PyErr>) -> PyResult<()> {
        if let Some(cleanup) = self.cleanup.take() {
            cleanup.finish_with_context(self.captured.provider.py(), prior)?;
        }
        Ok(())
    }

    fn position(&mut self, name: &str, equatorial: bool) -> PyResult<Vec<f64>> {
        let flags = if equatorial {
            (self.flags & !self.sidereal_flag) | self.equatorial_flag
        } else {
            self.flags
        };
        if self.captured.original("fixstar_ut") {
            // The subject's explicit frame must not inherit a previous scan's reset mode.
            return self
                .captured
                .fixstar_ut_in_frame(name, self.day, flags, self.mode)
                .map(|(values, _, _)| values.to_vec());
        }
        self.captured
            .operation("fixstar_ut")?
            .call1((name, self.day, flags))?
            .get_item(0)?
            .extract()
    }
}
impl DiscoveryProvider for Provider<'_, '_> {
    fn ecliptic(&mut self, name: &str) -> Result<DiscoveryPosition> {
        if self.trace_enabled {
            self.star_trace_scope =
                SubjectBackend::begin_star_trace(self.captured).map_err(callback_error)?;
        }
        let values = self.position(name, false).map_err(callback_error)?;
        let longitude = values.first().copied().ok_or_else(|| {
            callback_error(pyo3::exceptions::PyIndexError::new_err(
                "tuple index out of range",
            ))
        })?;
        Ok(DiscoveryPosition {
            longitude,
            latitude: values.get(1).copied(),
            speed: values.get(3).copied().unwrap_or(0.0),
            source: None,
        })
    }
    fn declination(&mut self, name: &str) -> Result<Option<f64>> {
        self.position(name, true)
            .map(|values| values.get(1).copied())
            .map_err(callback_error)
    }
    fn finish_star(&mut self, source: Option<String>) -> Result<Option<String>> {
        let Some(scope) = self.star_trace_scope.take() else {
            return Ok(source);
        };
        let py = self.captured.provider.py();
        let read = if self.captured.original("get_trace_results")
            && let Some(owner) = &self.captured.owner
        {
            crate::session::facade_trace_snapshot(owner)
                .map(|snapshot| snapshot.into_values().next())
        } else {
            (|| {
                let values = self
                    .captured
                    .operation("get_trace_results")?
                    .call0()?
                    .call_method0("values")?;
                values
                    .try_iter()?
                    .next()
                    .map(|label| label?.str()?.extract())
                    .transpose()
            })()
        };
        if let Err(error) = scope.finish(py)
            && !error.is_instance_of::<pyo3::exceptions::PyException>(py)
        {
            return Err(callback_error(error));
        }
        match read {
            Err(error) if error.is_instance_of::<pyo3::exceptions::PyAttributeError>(py) => {
                Ok(None)
            }
            other => other.map_err(callback_error),
        }
    }
    fn recoverable(&self, error: &KerykeionError) -> bool {
        if let KerykeionError::Callback(error) = error
            && let Some(original) = error.original().downcast_ref::<PyErr>()
        {
            return original
                .is_instance_of::<pyo3::exceptions::PyException>(self.captured.provider.py());
        }
        true
    }
}

/// Keep a missing day distinct from a value that cannot be represented as a
/// Julian Day. Only numeric conversion errors belong to the input diagnostic.
fn subject_day(value: &Bound<'_, PyAny>) -> PyResult<Option<f64>> {
    let py = value.py();
    value.extract::<Option<f64>>().map_err(|error| {
        if !error.is_instance_of::<PyOverflowError>(py) && !error.is_instance_of::<PyTypeError>(py)
        {
            return error;
        }
        let message = match value.repr() {
            Ok(text) => format!("Subject Julian Day must be a finite number, got {text}."),
            // Very large Python integers can exceed the interpreter's digit limit.
            Err(cause) if cause.is_instance_of::<pyo3::exceptions::PyValueError>(py) => {
                "Subject Julian Day must be a finite number.".into()
            }
            Err(cause) => return cause,
        };
        crate::canonical::application_error(py, &message, Some(error))
    })
}

/// Convert canonical input once, run the shared scan and build public points.
#[pyfunction]
#[pyo3(signature = (*, subject, orb, metadata_class, constellations, backend_name, data_path))]
fn fixed_star_discovery<'py>(
    py: Python<'py>,
    subject: &Bound<'py, PyAny>,
    orb: f64,
    metadata_class: &Bound<'py, PyType>,
    constellations: &Bound<'py, PyDict>,
    backend_name: &str,
    data_path: Option<String>,
) -> PyResult<Bound<'py, PyList>> {
    let provider = CapturedEphe::capture_provider(py)?;
    // Orb admission precedes conversion of the subject, including empty inputs.
    fixed_stars::discovery_day(Some(0.0), orb).map_err(|error| core_error(py, error))?;
    let day = fixed_stars::discovery_day(subject_day(&subject.getattr("julian_day")?)?, orb)
        .map_err(|error| core_error(py, error))?;
    let active: Vec<kerykeion_core::foundation::points::AstrologicalPoint> =
        crate::convert::extract_model(&subject.getattr("active_points")?)?;
    let mut points = Vec::with_capacity(active.len());
    for name in active {
        let field = name.as_str().to_ascii_lowercase();
        let point = match subject.getattr(field.as_str()) {
            Ok(point) => point,
            Err(error) if error.is_instance_of::<pyo3::exceptions::PyAttributeError>(py) => {
                continue;
            }
            Err(error) => return Err(error),
        };
        if !point.is_none() {
            points.push((
                name.as_str().to_owned(),
                point.getattr("abs_pos")?.extract()?,
            ));
        }
    }
    let mut cusps = Vec::with_capacity(12);
    if !points.is_empty() {
        for house in kerykeion_core::foundation::enums::HouseName::ORDERED {
            cusps.push(
                subject
                    .getattr(house.as_str().to_ascii_lowercase().as_str())?
                    .getattr("abs_pos")?
                    .extract()?,
            );
        }
    }
    let cusps =
        if points.is_empty() {
            None
        } else {
            Some(cusps.try_into().map_err(|_| {
                pyo3::exceptions::PyValueError::new_err("expected twelve house cusps")
            })?)
        };
    let chart = fixed_stars::DiscoveryChart { points, cusps };
    let catalog = crate::catalog_bridge::metadata(py, metadata_class, constellations)?;
    if chart.points.is_empty() || catalog.is_empty() {
        return Ok(PyList::empty(py));
    }
    // Reject a nested calculation before opening or configuring its owner.
    // Hold the same typed lease through cleanup, then release before projection.
    let scope = py
        .detach(SessionScope::enter)
        .map_err(|error| core_error(py, error))?;
    let captured = CapturedEphe::capture_provider_operations(
        provider,
        &[
            "fixstar_ut",
            "start_tracing",
            "get_trace_results",
            "reset_tracing",
        ],
    )?;
    let mode: Option<kerykeion_core::foundation::systems::SiderealMode> =
        crate::convert::extract_model(&subject.getattr("sidereal_mode")?)?;
    let mode = mode
        .map(|mode| -> PyResult<_> {
            Ok(SiderealModeWithParams {
                mode,
                custom_t0: subject.getattr("custom_ayanamsa_t0")?.extract()?,
                custom_ayan_t0: subject.getattr("custom_ayanamsa_ayan_t0")?.extract()?,
            })
        })
        .transpose()?;
    let zodiac: ZodiacType = crate::convert::extract_model(&subject.getattr("zodiac_type")?)?;
    let constant = |name| captured.provider.getattr(name)?.extract::<i32>();
    let sidereal_flag = constant("FLG_SIDEREAL")?;
    let equatorial_flag = constant("FLG_EQUATORIAL")?;
    let flags = constant("FLG_SWIEPH")?
        | constant("FLG_SPEED")?
        | if zodiac == ZodiacType::Sidereal {
            sidereal_flag
        } else {
            0
        };
    let cleanup = captured.session_cleanup()?;
    let trace_enabled = captured
        .provider
        .cast::<crate::convert::ephe::EphemerisHandle>()
        .map_or(backend_name == "libephemeris", |handle| {
            handle.get().facade_is_leb()
        });
    let mut provider = Provider {
        captured: &captured,
        day,
        flags,
        sidereal_flag,
        equatorial_flag,
        mode,
        cleanup,
        star_trace_scope: None,
        trace_enabled,
    };
    let output = (|| {
        if !captured.original("fixstar_ut") {
            provider.configure_replacement(zodiac)?;
        }
        fixed_stars::discover_chart(&chart, catalog, &mut provider, orb)
            .map_err(|error| core_error(py, error))
    })();
    // Cleanup failure is primary, with a failed discovery retained as context.
    // Finish before projecting either results or skipped-star log records.
    let prior = output.as_ref().err().map(|error| error.clone_ref(py));
    if let Err(cleanup) = provider.finish(prior) {
        if cleanup.context(py).is_none()
            && let Err(original) = output
        {
            cleanup.set_context(py, Some(original));
        }
        return Err(cleanup);
    }
    drop(scope);
    let output = output?;
    if !output.skipped.is_empty() {
        let logger = crate::diagnostics::python_logger(py, "kerykeion.fixed_stars.factory")?;
        for message in &output.skipped {
            logger.call_method1("debug", (message,))?;
        }
        if backend_name == "swisseph"
            && let Some(message) =
                fixed_stars::swiss_discovery_warning(&output, data_path.as_deref())
        {
            logger.call_method1("warning", (message,))?;
        }
    }
    let result = PyList::empty(py);
    for point in &output.points {
        let fields = pythonize::pythonize(py, point)?.cast_into::<PyDict>()?;
        crate::convert::subject::point_fields(&fields)?;
        fields.set_item("latitude", point.latitude)?;
        result.append(crate::convert::validate_fields(
            py,
            "KerykeionPointModel",
            fields.as_any(),
        )?)?;
    }
    Ok(result)
}

pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(fixed_star_discovery, module)?)?;
    Ok(())
}
