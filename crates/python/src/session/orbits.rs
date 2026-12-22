//! Typed transport for the existing experimental selected orbital services.
use super::LebSession;
use kerykeion_core::backend::{
    positions::{nodes, phenomena as pheno},
    session::configuration::PositionConfiguration,
};
use pyo3::{prelude::*, types::PyDict};

/// Checked private native node and apsis operands.
#[derive(FromPyObject)]
#[pyo3(from_item_all)]
pub(crate) struct NativeNodesRequest {
    pub(crate) julian_day: f64,
    pub(crate) body: i32,
    #[pyo3(default = 1)]
    pub(crate) method: i32,
    #[pyo3(default = 258)]
    pub(crate) flags: i32,
    #[pyo3(default = None)]
    pub(crate) topo: Option<(f64, f64, f64)>,
    #[pyo3(default = String::from("FAGAN_BRADLEY"))]
    pub(crate) sidereal_mode: String,
    #[pyo3(default = None)]
    pub(crate) custom_ayanamsa_t0: Option<f64>,
    #[pyo3(default = None)]
    pub(crate) custom_ayanamsa_ayan_t0: Option<f64>,
}

impl NativeNodesRequest {
    pub(crate) fn extract<'py>(
        py: Python<'py>,
        request: Option<&Bound<'py, PyDict>>,
        explicit_method: bool,
    ) -> PyResult<Self> {
        let required = if explicit_method {
            &["julian_day", "body", "method"][..]
        } else {
            &["julian_day", "body"][..]
        };
        crate::convert::request::extract(
            py,
            request,
            &[
                "julian_day",
                "body",
                "method",
                "flags",
                "topo",
                "sidereal_mode",
                "custom_ayanamsa_t0",
                "custom_ayanamsa_ayan_t0",
            ],
            required,
        )
    }
}

/// Checked private full planetary phenomena operands.
#[derive(FromPyObject)]
#[pyo3(from_item_all)]
pub(crate) struct NativePhenomenaRequest {
    pub(crate) julian_day: f64,
    pub(crate) body: i32,
    #[pyo3(default = 2)]
    pub(crate) flags: i32,
    #[pyo3(default = None)]
    pub(crate) topo: Option<(f64, f64, f64)>,
    #[pyo3(default = String::from("FAGAN_BRADLEY"))]
    pub(crate) sidereal_mode: String,
    #[pyo3(default = None)]
    pub(crate) custom_ayanamsa_t0: Option<f64>,
    #[pyo3(default = None)]
    pub(crate) custom_ayanamsa_ayan_t0: Option<f64>,
}

impl NativePhenomenaRequest {
    pub(crate) fn extract<'py>(
        py: Python<'py>,
        request: Option<&Bound<'py, PyDict>>,
        explicit_flags: bool,
    ) -> PyResult<Self> {
        let required = if explicit_flags {
            &["julian_day", "body", "flags"][..]
        } else {
            &["julian_day", "body"][..]
        };
        crate::convert::request::extract(
            py,
            request,
            &[
                "julian_day",
                "body",
                "flags",
                "topo",
                "sidereal_mode",
                "custom_ayanamsa_t0",
                "custom_ayanamsa_ayan_t0",
            ],
            required,
        )
    }
}

/// Checked private native planet-centred position operands.
#[derive(FromPyObject)]
#[pyo3(from_item_all)]
pub(crate) struct NativePlanetcentricRequest {
    pub(crate) julian_day: f64,
    pub(crate) body: i32,
    pub(crate) center: i32,
    #[pyo3(default = 258)]
    pub(crate) flags: i32,
    #[pyo3(default = String::from("FAGAN_BRADLEY"))]
    pub(crate) sidereal_mode: String,
    #[pyo3(default = None)]
    pub(crate) custom_ayanamsa_t0: Option<f64>,
    #[pyo3(default = None)]
    pub(crate) custom_ayanamsa_ayan_t0: Option<f64>,
}

impl NativePlanetcentricRequest {
    pub(crate) fn extract<'py>(
        py: Python<'py>,
        request: Option<&Bound<'py, PyDict>>,
    ) -> PyResult<Self> {
        let required = &["julian_day", "body", "center"];
        crate::convert::request::extract(
            py,
            request,
            &[
                "julian_day",
                "body",
                "center",
                "flags",
                "sidereal_mode",
                "custom_ayanamsa_t0",
                "custom_ayanamsa_ayan_t0",
            ],
            required,
        )
    }
}

/// Invoke the existing raw service under the adapter's scoped configuration.
pub(crate) fn facade_pheno(
    owner: &Bound<'_, PyAny>,
    day: f64,
    body: i32,
    flags: i32,
    configuration: &PositionConfiguration,
    tt: bool,
) -> PyResult<[f64; 20]> {
    let py = owner.py();
    let owner = owner.cast::<LebSession>()?;
    let result = {
        let mut owner = owner.try_borrow_mut()?;
        if tt {
            owner
                .backend
                .facade_pheno_tt(day, body, flags, configuration)
        } else {
            owner
                .backend
                .facade_pheno_ut_with_diagnostic(day, body, flags, configuration)
                .map(|(_, values)| values)
        }
    };
    result.map_err(|error| {
        use kerykeion_core::backend::libephemeris::RawPositionError;
        match error {
            RawPositionError::Range(range) => crate::errors::ephemeris_range(py, &range),
            RawPositionError::MissingObserver => {
                let (message, suggestion) =
                    kerykeion_core::backend::libephemeris::phenomena_observer_error();
                crate::errors::leb_missing_observer(py, message, suggestion)
            }
            RawPositionError::UncuratedAsteroid(body) => {
                let message =
                    kerykeion_core::backend::libephemeris::phenomena_unknown_body_error(body);
                super::positions_facade::unknown_body(py, message, body)
            }
            RawPositionError::Body(body) => super::positions_facade::body_error(py, body),
            RawPositionError::LebDataUnavailable(message) => {
                crate::errors::leb_data_unavailable(message)
            }
            RawPositionError::Public { message, .. } => {
                crate::convert::ephe::public_error(py, "Error", message)
            }
            RawPositionError::Calculation(error) => crate::errors::native_error(error, &[]),
        }
    })
}

/// Invoke the existing raw four-vector service without a Python method call.
pub(crate) fn facade_nodes(
    owner: &Bound<'_, PyAny>,
    day: f64,
    body: i32,
    method: i32,
    flags: i32,
    configuration: &PositionConfiguration,
    tt: bool,
) -> PyResult<[[f64; 6]; 4]> {
    let py = owner.py();
    let owner = owner.cast::<LebSession>()?;
    let result = {
        let mut owner = owner.try_borrow_mut()?;
        if tt {
            owner
                .backend
                .facade_nod_aps_tt(day, body, method, flags, configuration)
        } else {
            owner
                .backend
                .facade_nod_aps_ut_observed(day, body, method, flags, configuration)
        }
    };
    result.map_err(|error| match error {
        kerykeion_core::backend::libephemeris::RawNodesError::Object { entry, detail } => {
            crate::convert::ephe::public_error(
                py,
                "Error",
                nodes::native_object_message(entry, &detail),
            )
        }
        kerykeion_core::backend::libephemeris::RawNodesError::Body(error) => {
            super::positions_facade::body_error(py, error)
        }
        kerykeion_core::backend::libephemeris::RawNodesError::Calculation(error) => {
            crate::errors::native_error(error, &[])
        }
    })
}

/// Read the existing typed physical service and release its borrow before projection.
pub(crate) fn facade_phenomena(
    owner: &Bound<'_, PyAny>,
    day: f64,
    body: i32,
) -> PyResult<pheno::Observation> {
    let owner = owner.cast::<LebSession>()?;
    let result = {
        let owner = owner.try_borrow()?;
        pheno::read(&owner.backend, day, body)
    };
    result.map_err(|error| crate::errors::native_error(error, &[]))
}

/// Read the existing typed node/apsis service and release its borrow before projection.
pub(crate) fn facade_orbital_nodes(
    owner: &Bound<'_, PyAny>,
    day: f64,
    body: i32,
    method: &str,
) -> PyResult<nodes::Observation> {
    let owner = owner.cast::<LebSession>()?;
    let result = {
        let owner = owner.try_borrow()?;
        nodes::read(&owner.backend, day, body, method)
    };
    result.map_err(|error| crate::errors::native_error(error, &[]))
}
