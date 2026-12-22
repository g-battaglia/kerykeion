//! Checked private horizon, sector and visibility inputs for native sessions.

use pyo3::{prelude::*, types::PyDict};

#[derive(FromPyObject)]
#[pyo3(from_item_all)]
pub(crate) struct SessionRiseRequest<'py> {
    pub(crate) julian_day: f64,
    pub(crate) body: Bound<'py, PyAny>,
    pub(crate) rsmi: i32,
    pub(crate) geopos: (f64, f64, f64),
    #[pyo3(default = 0.0)]
    pub(crate) pressure: f64,
    #[pyo3(default = 0.0)]
    pub(crate) temperature: f64,
    #[pyo3(default = 2)]
    pub(crate) flags: i32,
}

impl<'py> SessionRiseRequest<'py> {
    pub(crate) fn extract(py: Python<'py>, request: Option<&Bound<'py, PyDict>>) -> PyResult<Self> {
        crate::convert::request::extract(
            py,
            request,
            &[
                "julian_day",
                "body",
                "rsmi",
                "geopos",
                "pressure",
                "temperature",
                "flags",
            ],
            &["julian_day", "body", "rsmi", "geopos"],
        )
    }
}

#[derive(FromPyObject)]
#[pyo3(from_item_all)]
pub(crate) struct SessionGauquelinRequest<'py> {
    pub(crate) julian_day: f64,
    pub(crate) body: Bound<'py, PyAny>,
    pub(crate) method: i32,
    pub(crate) geopos: (f64, f64, f64),
    #[pyo3(default = 0.0)]
    pub(crate) pressure: f64,
    #[pyo3(default = 0.0)]
    pub(crate) temperature: f64,
    #[pyo3(default = 32770)]
    pub(crate) flags: i32,
    #[pyo3(default = String::from("FAGAN_BRADLEY"))]
    pub(crate) sidereal_mode: String,
    #[pyo3(default = None)]
    pub(crate) custom_ayanamsa_t0: Option<f64>,
    #[pyo3(default = None)]
    pub(crate) custom_ayanamsa_ayan_t0: Option<f64>,
}

impl<'py> SessionGauquelinRequest<'py> {
    pub(crate) fn extract(py: Python<'py>, request: Option<&Bound<'py, PyDict>>) -> PyResult<Self> {
        crate::convert::request::extract(
            py,
            request,
            &[
                "julian_day",
                "body",
                "method",
                "geopos",
                "pressure",
                "temperature",
                "flags",
                "sidereal_mode",
                "custom_ayanamsa_t0",
                "custom_ayanamsa_ayan_t0",
            ],
            &["julian_day", "body", "method", "geopos"],
        )
    }
}

#[derive(FromPyObject)]
#[pyo3(from_item_all)]
pub(crate) struct SessionVisibilityRequest {
    pub(crate) julian_day: f64,
    pub(crate) name: String,
    pub(crate) body: Option<i32>,
    pub(crate) geopos: (f64, f64, f64),
    pub(crate) atmo: (f64, f64, f64, f64),
    pub(crate) observer: Vec<f64>,
    #[pyo3(default = 2)]
    pub(crate) flags: i32,
}

impl SessionVisibilityRequest {
    pub(crate) fn extract<'py>(
        py: Python<'py>,
        request: Option<&Bound<'py, PyDict>>,
    ) -> PyResult<Self> {
        crate::convert::request::extract(
            py,
            request,
            &[
                "julian_day",
                "name",
                "body",
                "geopos",
                "atmo",
                "observer",
                "flags",
            ],
            &["julian_day", "name", "body", "geopos", "atmo", "observer"],
        )
    }
}

#[derive(FromPyObject)]
#[pyo3(from_item_all)]
pub(crate) struct SessionRawHeliacalRequest {
    pub(crate) julian_day: f64,
    pub(crate) body_name: String,
    pub(crate) body: i32,
    pub(crate) event_type: i32,
    pub(crate) geopos: (f64, f64, f64),
    pub(crate) atmo: (f64, f64, f64, f64),
    pub(crate) observer: Vec<f64>,
    #[pyo3(default = 2)]
    pub(crate) flags: i32,
}

impl SessionRawHeliacalRequest {
    pub(crate) fn extract<'py>(
        py: Python<'py>,
        request: Option<&Bound<'py, PyDict>>,
    ) -> PyResult<Self> {
        crate::convert::request::extract(
            py,
            request,
            &[
                "julian_day",
                "body_name",
                "body",
                "event_type",
                "geopos",
                "atmo",
                "observer",
                "flags",
            ],
            &[
                "julian_day",
                "body_name",
                "body",
                "event_type",
                "geopos",
                "atmo",
                "observer",
            ],
        )
    }
}

#[derive(FromPyObject)]
#[pyo3(from_item_all)]
pub(crate) struct SessionHeliacalRequest {
    pub(crate) julian_day: f64,
    pub(crate) body_name: String,
    pub(crate) event_type: i32,
    pub(crate) latitude: f64,
    pub(crate) longitude: f64,
    #[pyo3(default = 0.0)]
    pub(crate) altitude_m: f64,
    #[pyo3(default = None)]
    pub(crate) atmo: Option<(f64, f64, f64, f64)>,
    #[pyo3(default = None)]
    pub(crate) observer: Option<(f64, f64, f64, f64, f64, f64)>,
}

impl SessionHeliacalRequest {
    pub(crate) fn extract<'py>(
        py: Python<'py>,
        request: Option<&Bound<'py, PyDict>>,
    ) -> PyResult<Self> {
        crate::convert::request::extract(
            py,
            request,
            &[
                "julian_day",
                "body_name",
                "event_type",
                "latitude",
                "longitude",
                "altitude_m",
                "atmo",
                "observer",
            ],
            &[
                "julian_day",
                "body_name",
                "event_type",
                "latitude",
                "longitude",
            ],
        )
    }
}
