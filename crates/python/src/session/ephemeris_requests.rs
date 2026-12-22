//! Checked private position, catalog and house inputs.

use super::SessionFrameArguments;
use pyo3::{prelude::*, types::PyDict};

#[derive(FromPyObject)]
#[pyo3(from_item_all)]
pub(crate) struct SessionPositionRequest {
    pub(crate) julian_day: f64,
    pub(crate) body: i32,
    #[pyo3(default = String::from("Tropical"))]
    pub(crate) zodiac_type: String,
    #[pyo3(default = None)]
    pub(crate) sidereal_mode: Option<String>,
    #[pyo3(default = None)]
    pub(crate) custom_ayanamsa_t0: Option<f64>,
    #[pyo3(default = None)]
    pub(crate) custom_ayanamsa_ayan_t0: Option<f64>,
    #[pyo3(default = String::from("Apparent Geocentric"))]
    pub(crate) perspective_type: String,
    #[pyo3(default = None)]
    pub(crate) topo: Option<(f64, f64, f64)>,
}

impl SessionPositionRequest {
    pub(crate) fn extract<'py>(
        py: Python<'py>,
        request: Option<&Bound<'py, PyDict>>,
    ) -> PyResult<Self> {
        crate::convert::request::extract(
            py,
            request,
            &[
                "julian_day",
                "body",
                "zodiac_type",
                "sidereal_mode",
                "custom_ayanamsa_t0",
                "custom_ayanamsa_ayan_t0",
                "perspective_type",
                "topo",
            ],
            &["julian_day", "body"],
        )
    }

    pub(crate) fn frame(&self) -> SessionFrameArguments<'_> {
        SessionFrameArguments {
            zodiac: &self.zodiac_type,
            mode: self.sidereal_mode.as_deref(),
            epoch: self.custom_ayanamsa_t0,
            offset: self.custom_ayanamsa_ayan_t0,
            perspective: &self.perspective_type,
            topo: self.topo,
        }
    }
}

#[derive(FromPyObject)]
#[pyo3(from_item_all)]
pub(crate) struct SessionStarRequest {
    pub(crate) julian_day: f64,
    pub(crate) catalog_name: String,
    #[pyo3(default = String::from("Tropical"))]
    pub(crate) zodiac_type: String,
    #[pyo3(default = None)]
    pub(crate) sidereal_mode: Option<String>,
    #[pyo3(default = None)]
    pub(crate) custom_ayanamsa_t0: Option<f64>,
    #[pyo3(default = None)]
    pub(crate) custom_ayanamsa_ayan_t0: Option<f64>,
    #[pyo3(default = String::from("Apparent Geocentric"))]
    pub(crate) perspective_type: String,
}

impl SessionStarRequest {
    pub(crate) fn extract<'py>(
        py: Python<'py>,
        request: Option<&Bound<'py, PyDict>>,
    ) -> PyResult<Self> {
        crate::convert::request::extract(
            py,
            request,
            &[
                "julian_day",
                "catalog_name",
                "zodiac_type",
                "sidereal_mode",
                "custom_ayanamsa_t0",
                "custom_ayanamsa_ayan_t0",
                "perspective_type",
            ],
            &["julian_day", "catalog_name"],
        )
    }

    pub(crate) fn frame(&self) -> SessionFrameArguments<'_> {
        SessionFrameArguments {
            zodiac: &self.zodiac_type,
            mode: self.sidereal_mode.as_deref(),
            epoch: self.custom_ayanamsa_t0,
            offset: self.custom_ayanamsa_ayan_t0,
            perspective: &self.perspective_type,
            topo: None,
        }
    }
}

#[derive(FromPyObject)]
#[pyo3(from_item_all)]
pub(crate) struct SessionHouseRequest {
    pub(crate) julian_day: f64,
    pub(crate) latitude: f64,
    pub(crate) longitude: f64,
    #[pyo3(default = String::from("P"))]
    pub(crate) house_system: String,
    #[pyo3(default = String::from("Tropical"))]
    pub(crate) zodiac_type: String,
    #[pyo3(default = None)]
    pub(crate) sidereal_mode: Option<String>,
    #[pyo3(default = None)]
    pub(crate) custom_ayanamsa_t0: Option<f64>,
    #[pyo3(default = None)]
    pub(crate) custom_ayanamsa_ayan_t0: Option<f64>,
    #[pyo3(default = String::from("Apparent Geocentric"))]
    pub(crate) perspective_type: String,
    #[pyo3(default = None)]
    pub(crate) topo: Option<(f64, f64, f64)>,
    #[pyo3(default = String::new())]
    pub(crate) context: String,
    #[pyo3(default = String::from("substitute_system"))]
    pub(crate) polar_strategy: String,
}

impl SessionHouseRequest {
    pub(crate) fn extract<'py>(
        py: Python<'py>,
        request: Option<&Bound<'py, PyDict>>,
        ring: bool,
    ) -> PyResult<Self> {
        let allowed = if ring {
            &[
                "julian_day",
                "latitude",
                "longitude",
                "house_system",
                "zodiac_type",
                "sidereal_mode",
                "custom_ayanamsa_t0",
                "custom_ayanamsa_ayan_t0",
                "perspective_type",
                "topo",
                "context",
                "polar_strategy",
            ][..]
        } else {
            &[
                "julian_day",
                "latitude",
                "longitude",
                "house_system",
                "zodiac_type",
                "sidereal_mode",
                "custom_ayanamsa_t0",
                "custom_ayanamsa_ayan_t0",
            ][..]
        };
        crate::convert::request::extract(
            py,
            request,
            allowed,
            &["julian_day", "latitude", "longitude"],
        )
    }

    pub(crate) fn frame(&self) -> SessionFrameArguments<'_> {
        SessionFrameArguments {
            zodiac: &self.zodiac_type,
            mode: self.sidereal_mode.as_deref(),
            epoch: self.custom_ayanamsa_t0,
            offset: self.custom_ayanamsa_ayan_t0,
            perspective: &self.perspective_type,
            topo: self.topo,
        }
    }
}
