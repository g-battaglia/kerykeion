//! Public polar-house wrappers over one captured typed house provider.
use crate::convert::{
    callback_error, core_error,
    ephe::{CapturedEphe, EphemerisHandle, original_native_operation},
};
use kerykeion_core::{
    KerykeionError, Result,
    backend::{houses::polar, session::configuration::SessionConfiguration},
    foundation::angles::AngleField,
};
use pyo3::{
    exceptions::{PyAttributeError, PyBaseException, PyException, PyValueError},
    prelude::*,
    types::{PyBytes, PyDict, PyModule, PyString, PyTuple, PyType},
};
use std::cell::{Cell, RefCell};

/// One captured ephemeris for the initial house calculation and any retry.
struct Provider<'py> {
    /// Operations bound to the selected backend for this request.
    captured: CapturedEphe<'py>,
    /// Public exceptions eligible for the polar policy.
    error_types: Bound<'py, PyTuple>,
    /// Optional provider callback for the house system's display name.
    name: Option<Bound<'py, PyAny>>,
    /// Whether the name can be read directly from the native facade.
    original_name: bool,
    /// Original Python arrays to return unchanged after a callback succeeds.
    arrays: RefCell<Option<[Bound<'py, PyAny>; 4]>>,
    /// Consumed only by the policy decision immediately following a failed read.
    native_polar: Cell<Option<polar::PolarMetadata>>,
}

impl<'py> Provider<'py> {
    /// Bind the provider before any operation can change the active session.
    fn capture(py: Python<'py>, error_types: Bound<'py, PyTuple>) -> PyResult<Self> {
        let captured = CapturedEphe::capture(py)?;
        let name = captured.public_optional("house_name")?;
        let original_name = name
            .as_ref()
            .is_some_and(|name| original_native_operation(&captured.provider, name, "house_name"));
        Ok(Self {
            captured,
            error_types,
            name,
            original_name,
            arrays: RefCell::new(None),
            native_polar: Cell::new(None),
        })
    }

    /// Take the native threshold or inspect the provider's declared exception.
    fn metadata(&self, error: &KerykeionError) -> PyResult<Option<polar::PolarMetadata>> {
        let py = self.captured.provider.py();
        if let Some(metadata) = self.native_polar.take() {
            return Ok(Some(metadata));
        }
        let KerykeionError::Callback(error) = error else {
            return Ok(None);
        };
        let Some(original) = error.original().downcast_ref::<PyErr>() else {
            return Ok(None);
        };
        let declared = original.value(py).is_instance(&self.error_types)?;
        let native =
            if !declared && original.is_instance_of::<crate::errors::NativeCalculationError>(py) {
                let args = original.value(py).getattr("args")?;
                if let Ok(args) = args.cast::<PyTuple>() {
                    if args.len() != 3 {
                        false
                    } else {
                        let kind = args.get_item(0)?;
                        let detail = args.get_item(1)?;
                        kind.cast::<PyString>().is_ok()
                            && detail.cast::<PyString>().is_ok()
                            && kind.extract::<String>()? == "backend_failure"
                            && detail.extract::<String>()?.contains("within polar circle")
                    }
                } else {
                    false
                }
            } else {
                false
            };
        if !declared && !native {
            return Ok(None);
        }
        let optional = |name| match original.value(py).getattr(name) {
            Ok(value) => value.extract::<Option<f64>>(),
            Err(error) if error.is_instance_of::<PyAttributeError>(py) => Ok(None),
            Err(error) => Err(error),
        };
        Ok(Some(polar::PolarMetadata {
            threshold: optional("threshold")?,
            obliquity: optional("obliquity")?,
        }))
    }

    /// Request cusps, angles and both speed arrays without applying a fallback.
    fn raw(
        &self,
        day: f64,
        latitude: f64,
        longitude: f64,
        system: u8,
        flags: i32,
    ) -> PyResult<polar::Arrays> {
        let py = self.captured.provider.py();
        if self.captured.original("houses_ex2") {
            let handle = self
                .captured
                .provider
                .extract::<PyRef<'_, EphemerisHandle>>()?;
            let _scope = crate::ephe_session::enter_read(py)?;
            let configuration =
                handle.positions_configuration(flags, &SessionConfiguration::default())?;
            let owner = handle.facade_owner(py)?;
            drop(handle);

            return crate::session::facade_polar_house_arrays(
                &owner,
                day,
                latitude,
                longitude,
                system,
                flags,
                &configuration,
            )?
            .map_err(|error| {
                if let kerykeion_core::backend::libephemeris::HouseError::PolarCircle {
                    threshold,
                    obliquity,
                } = error
                {
                    self.native_polar.set(Some(polar::PolarMetadata {
                        threshold: Some(threshold),
                        obliquity: Some(obliquity),
                    }));
                }
                crate::errors::native_error(error.into_inner(), &[])
            });
        }
        let result = self.captured.operation("houses_ex2")?.call1((
            day,
            latitude,
            longitude,
            PyBytes::new(py, &[system]),
            flags,
        ))?;
        let values = result.try_iter()?.collect::<PyResult<Vec<_>>>()?;
        let values: [Bound<'py, PyAny>; 4] = values.try_into().map_err(|values: Vec<_>| {
            PyValueError::new_err(format!(
                "house provider must return four arrays, got {}",
                values.len()
            ))
        })?;
        let arrays = [
            values[0].extract()?,
            values[1].extract()?,
            values[2].extract()?,
            values[3].extract()?,
        ];
        *self.arrays.borrow_mut() = Some(values);
        Ok(arrays)
    }

    /// Preserve callback array identity or materialize the four native tuples.
    fn output(&self, arrays: polar::Arrays) -> PyResult<[Bound<'py, PyAny>; 4]> {
        if let Some(values) = self.arrays.borrow_mut().take() {
            return Ok(values);
        }
        let py = self.captured.provider.py();
        let [cusps, angles, cusp_rates, angle_rates] = arrays;
        Ok([
            PyTuple::new(py, cusps)?.into_any(),
            PyTuple::new(py, angles)?.into_any(),
            PyTuple::new(py, cusp_rates)?.into_any(),
            PyTuple::new(py, angle_rates)?.into_any(),
        ])
    }
}

/// Forward a preformatted diagnostic as data rather than a format string.
fn log(py: Python<'_>, target: &str, severity: &str, message: &str) -> PyResult<()> {
    crate::diagnostics::python_logger(py, target)?.call_method1(severity, ("%s", message))?;
    Ok(())
}

impl polar::Backend for Provider<'_> {
    /// Start a fresh read so the retry cannot reuse the initial polar error.
    fn read(
        &self,
        day: f64,
        latitude: f64,
        longitude: f64,
        system: u8,
        flags: i32,
    ) -> Result<polar::Arrays> {
        self.native_polar.set(None);
        self.raw(day, latitude, longitude, system, flags)
            .map_err(callback_error)
    }
    /// Classify the preceding error before the policy decides whether to retry.
    fn polar_metadata(&self, error: &KerykeionError) -> Result<Option<polar::PolarMetadata>> {
        self.metadata(error).map_err(callback_error)
    }
    /// Resolve a diagnostic label without making an optional callback mandatory.
    fn house_name(&self, system: u8) -> Result<Option<String>> {
        let py = self.captured.provider.py();
        if self.original_name {
            let handle = self
                .captured
                .provider
                .cast::<EphemerisHandle>()
                .map_err(|error| callback_error(error.into()))?;
            return Ok(Some(crate::ephe_house_facade::name(handle.get(), system)));
        }
        let Some(getter) = &self.name else {
            return Ok(None);
        };
        match getter.call1((PyBytes::new(py, &[system]),)) {
            Ok(value) => value.extract().map_err(callback_error),
            Err(error) if error.is_instance_of::<PyException>(py) => Ok(None),
            Err(error) => Err(callback_error(error)),
        }
    }
    /// Keep the first exception primary unless the retry interrupted execution.
    fn retry_failure(&self, original: KerykeionError, retry: KerykeionError) -> KerykeionError {
        let py = self.captured.provider.py();
        let retry = core_error(py, retry);
        if !retry.is_instance_of::<PyException>(py) {
            return callback_error(retry);
        }
        let original = core_error(py, original);
        original.set_cause(py, Some(retry));
        callback_error(original)
    }
    /// Report a latitude adjustment to the utilities logger.
    fn latitude_notice(&self, message: &str) -> Result<()> {
        log(
            self.captured.provider.py(),
            "kerykeion.utilities",
            "info",
            message,
        )
        .map_err(callback_error)
    }
    /// Send the policy's warning to the public backend logger.
    fn fallback_warning(&self, message: &str) -> Result<()> {
        log(
            self.captured.provider.py(),
            "kerykeion.ephemeris_backend.backend",
            "warning",
            message,
        )
        .map_err(callback_error)
    }
}

/// Project the fallback record, or return `None` when no retry was needed.
fn fallback_model<'py>(
    py: Python<'py>,
    fallback: Option<kerykeion_core::foundation::models::PolarHouseFallback>,
) -> PyResult<Bound<'py, PyAny>> {
    let Some(value) = fallback else {
        return Ok(py.None().into_bound(py));
    };
    let fields = PyDict::new(py);
    fields.set_item("strategy", value.strategy)?;
    fields.set_item(
        "requested_house_system_identifier",
        value.requested_house_system_identifier,
    )?;
    fields.set_item(
        "requested_house_system_name",
        value.requested_house_system_name,
    )?;
    fields.set_item(
        "used_house_system_identifier",
        value.used_house_system_identifier,
    )?;
    fields.set_item("used_house_system_name", value.used_house_system_name)?;
    fields.set_item("latitude", value.latitude)?;
    fields.set_item("used_latitude", value.used_latitude)?;
    fields.set_item("threshold", value.threshold)?;
    fields.set_item("obliquity", value.obliquity)?;
    fields.set_item("affects", value.affects)?;
    fields.set_item("message", value.message)?;
    crate::convert::models::construct_model(py, "PolarHouseFallbackModel", &fields, None)
}

/// Read the public angle indices and cusp tolerance in degrees.
fn ring_settings(py: Python<'_>) -> PyResult<(Vec<(AngleField, usize)>, f64)> {
    let module = py.import("kerykeion.utilities.core")?;
    let indices = module.getattr("ANGLE_CUSP_INDEX")?.cast_into::<PyDict>()?;
    let indices = indices
        .iter()
        .map(|(name, index)| {
            let name = name.extract::<String>()?;
            let field = match name.as_str() {
                "ascendant" => AngleField::Ascendant,
                "descendant" => AngleField::Descendant,
                "medium_coeli" => AngleField::MediumCoeli,
                "imum_coeli" => AngleField::ImumCoeli,
                _ => return Err(pyo3::exceptions::PyKeyError::new_err(name)),
            };
            Ok((field, index.extract::<usize>()?))
        })
        .collect::<PyResult<Vec<_>>>()?;
    Ok((
        indices,
        module.getattr("ON_CUSP_TOLERANCE_DEGREES")?.extract()?,
    ))
}

/// Resolve only the captured provider's public polar-error declarations.
#[pyfunction]
#[pyo3(signature = (*, provider))]
fn ephe_polar_error_types<'py>(
    py: Python<'py>,
    provider: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyTuple>> {
    for name in ["PolarCircleError", "Error"] {
        let value = match provider.getattr(name) {
            Ok(value) => value,
            Err(error) if error.is_instance_of::<PyAttributeError>(py) => continue,
            Err(error) => return Err(error),
        };
        if let Ok(class) = value.cast::<PyType>()
            && class.is_subclass_of::<PyBaseException>()?
        {
            return PyTuple::new(py, [class]);
        }
    }
    Ok(PyTuple::empty(py))
}

/// Shared inputs for the extended array and house-ring views.
#[derive(pyo3::FromPyObject)]
#[pyo3(from_item_all)]
struct EphePolarExtendedRequest<'py> {
    /// Julian day in UT.
    day: f64,
    /// Geographic latitude in degrees, north positive.
    latitude: f64,
    /// Geographic longitude in degrees, east positive.
    longitude: f64,
    /// Requested house division before a possible substitution.
    system: crate::convert::ephe::HouseSystem,
    /// Backend calculation flags.
    flags: i32,
    /// Caller label for diagnostics.
    context: pyo3::pybacked::PyBackedStr,
    /// Polar strategy interpreted by Core.
    strategy: pyo3::pybacked::PyBackedStr,
    /// Provider exception classes eligible for fallback.
    error_types: Bound<'py, PyTuple>,
}

impl<'py> EphePolarExtendedRequest<'py> {
    /// Validate keywords before either view reads Python configuration.
    fn extract(py: Python<'py>, request: Option<&Bound<'py, PyDict>>) -> PyResult<Self> {
        crate::convert::request::extract_complete(
            py,
            request,
            &[
                "day",
                "latitude",
                "longitude",
                "system",
                "flags",
                "context",
                "strategy",
                "error_types",
            ],
        )
    }

    /// Run the policy once and keep the provider alive to return its original arrays.
    fn resolve(self, py: Python<'py>) -> PyResult<(Provider<'py>, polar::Resolved)> {
        let provider = Provider::capture(py, self.error_types)?;
        let resolved = polar::extended(
            &provider,
            polar::Request {
                day: self.day,
                latitude: self.latitude,
                longitude: self.longitude,
                system: self.system.0,
                flags: self.flags,
                context: self.context.as_str(),
                strategy: self.strategy.as_str(),
            },
        )
        .map_err(|error| core_error(py, error))?;
        Ok((provider, resolved))
    }
}

/// Return the four house arrays followed by the optional fallback record.
#[pyfunction]
#[pyo3(signature = (**request))]
fn ephe_polar_extended<'py>(
    py: Python<'py>,
    request: Option<&Bound<'py, PyDict>>,
) -> PyResult<Bound<'py, PyTuple>> {
    let (provider, resolved) = EphePolarExtendedRequest::extract(py, request)?.resolve(py)?;
    let fallback = fallback_model(py, resolved.fallback)?;
    let [cusps, angles, cusp_rates, angle_rates] = provider.output(resolved.arrays)?;
    PyTuple::new(py, [cusps, angles, cusp_rates, angle_rates, fallback])
}

/// The four-array API always substitutes the system and accepts no strategy.
#[derive(pyo3::FromPyObject)]
#[pyo3(from_item_all)]
struct EphePolarCompatibleRequest<'py> {
    /// Julian day in UT.
    day: f64,
    /// Geographic latitude in degrees, north positive.
    latitude: f64,
    /// Geographic longitude in degrees, east positive.
    longitude: f64,
    /// Original house division.
    system: crate::convert::ephe::HouseSystem,
    /// Backend calculation flags.
    flags: i32,
    /// Caller label for diagnostics.
    context: pyo3::pybacked::PyBackedStr,
    /// Provider exception classes eligible for fallback.
    error_types: Bound<'py, PyTuple>,
}

/// Request system substitution and return only the four resolved arrays.
#[pyfunction]
#[pyo3(signature = (**request))]
fn ephe_polar_compatible<'py>(
    py: Python<'py>,
    request: Option<&pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> PyResult<Bound<'py, PyTuple>> {
    let EphePolarCompatibleRequest {
        day,
        latitude,
        longitude,
        system,
        flags,
        context: bound_context,
        error_types,
    } = crate::convert::request::extract_complete(
        py,
        request,
        &[
            "day",
            "latitude",
            "longitude",
            "system",
            "flags",
            "context",
            "error_types",
        ],
    )?;
    let context = bound_context.as_str();
    let provider = Provider::capture(py, error_types)?;
    let resolved = polar::extended(
        &provider,
        polar::Request {
            day,
            latitude,
            longitude,
            system: system.0,
            flags,
            context,
            strategy: "substitute_system",
        },
    )
    .map_err(|error| core_error(py, error))?;
    // The compatibility view still constructs the canonical fallback before
    // omitting it, as the public extended wrapper does.
    let _fallback = fallback_model(py, resolved.fallback)?;
    PyTuple::new(py, provider.output(resolved.arrays)?)
}

/// Attach angle identities and coincident cusp groups to the resolved arrays.
#[pyfunction]
#[pyo3(signature = (**request))]
fn ephe_polar_ring<'py>(
    py: Python<'py>,
    request: Option<&Bound<'py, PyDict>>,
) -> PyResult<Bound<'py, PyAny>> {
    let request = EphePolarExtendedRequest::extract(py, request)?;
    let (indices, tolerance) = ring_settings(py)?;
    let (provider, resolved) = request.resolve(py)?;
    let (identities, groups) = polar::ring_geometry(&resolved.arrays, &indices, tolerance)
        .map_err(|error| core_error(py, error))?;
    let fallback = fallback_model(py, resolved.fallback)?;
    let [cusps, ascmc, cusps_speed, ascmc_speed] = provider.output(resolved.arrays)?;
    let angle_houses = PyDict::new(py);
    for (field, house) in identities {
        angle_houses.set_item(field.key(), house.as_str())?;
    }
    let class = py
        .import("kerykeion.ephemeris_backend.backend")?
        .getattr("HouseRing")?
        .cast_into::<PyType>()?;
    let values = [
        ("cusps", cusps),
        ("ascmc", ascmc),
        ("cusps_speed", cusps_speed),
        ("ascmc_speed", ascmc_speed),
        ("polar_fallback", fallback),
        ("angle_houses", angle_houses.into_any()),
        ("coincident_cusps", groups.into_pyobject(py)?.into_any()),
    ];
    let keywords = pyo3::types::PyDict::new(py);
    for (name, value) in values {
        keywords.set_item(name, value)?;
    }
    class.call((), Some(&keywords))
}

/// Register the provider exception lookup and the three house views.
pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(ephe_polar_error_types, module)?)?;
    module.add_function(wrap_pyfunction!(ephe_polar_extended, module)?)?;
    module.add_function(wrap_pyfunction!(ephe_polar_compatible, module)?)?;
    module.add_function(wrap_pyfunction!(ephe_polar_ring, module)?)?;
    Ok(())
}
