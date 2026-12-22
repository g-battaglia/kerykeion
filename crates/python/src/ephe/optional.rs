//! Typed convenience events on the same selected native ephemeris owner.
use crate::convert::ephe::EphemerisHandle;
use kerykeion_core::backend::session::optional_services as optional_event;
use kerykeion_core::backend::{EclipseSearchService, LocalEclipseService, OccultationService};
use pyo3::{
    exceptions::PyAttributeError,
    prelude::*,
    types::{PyDict, PyTuple},
};

/// Defer scalar conversion until the application's argument guards have run.
pub(crate) enum DeferredArgument<'py, T> {
    Default(T),
    Supplied(Bound<'py, PyAny>),
}

impl<'a, 'py, T> FromPyObject<'a, 'py> for DeferredArgument<'py, T> {
    type Error = PyErr;

    fn extract(value: Borrowed<'a, 'py, PyAny>) -> PyResult<Self> {
        Ok(Self::Supplied(value.to_owned()))
    }
}

impl<'py, T> DeferredArgument<'py, T> {
    pub(crate) fn resolve(
        self,
        convert: impl FnOnce(Bound<'py, PyAny>) -> PyResult<T>,
    ) -> PyResult<T> {
        match self {
            Self::Default(value) => Ok(value),
            Self::Supplied(value) => convert(value),
        }
    }
}

fn require_leb(handle: &EphemerisHandle, channel: optional_event::Channel) -> PyResult<()> {
    optional_event::require_leb(handle.metadata_state().engine, channel)
        .map_err(PyAttributeError::new_err)
}

trait EventBackend: EclipseSearchService + LocalEclipseService + OccultationService {}

impl<T: EclipseSearchService + LocalEclipseService + OccultationService> EventBackend for T {}

/// Select the captured session once and use its existing event projector.
fn with_event_backend<T>(
    py: Python<'_>,
    handle: &EphemerisHandle,
    project: impl Fn(&dyn EventBackend) -> PyResult<T>,
) -> PyResult<T> {
    let owner = handle.facade_owner(py)?;

    crate::session::with_event_backend(&owner, |backend| project(backend))?
}

/// Reuse the existing typed solar_eclipse calculation and public result projection.
pub(crate) fn solar_eclipse<'py>(
    py: Python<'py>,
    handle: &EphemerisHandle,
    julian_day: f64,
) -> PyResult<Option<Bound<'py, PyDict>>> {
    with_event_backend(py, handle, |backend| {
        crate::session::solar_eclipse_dict(py, backend, julian_day)
    })
}

/// Reuse the existing typed lunar_eclipse calculation and public result projection.
pub(crate) fn lunar_eclipse<'py>(
    py: Python<'py>,
    handle: &EphemerisHandle,
    julian_day: f64,
) -> PyResult<Option<Bound<'py, PyDict>>> {
    with_event_backend(py, handle, |backend| {
        crate::session::lunar_eclipse_dict(py, backend, julian_day)
    })
}

/// Reuse the existing typed solar_eclipse_local calculation and public result projection.
pub(crate) fn solar_eclipse_local<'py>(
    py: Python<'py>,
    handle: &EphemerisHandle,
    julian_day: f64,
    latitude: f64,
    longitude: f64,
) -> PyResult<Option<Bound<'py, PyDict>>> {
    with_event_backend(py, handle, |backend| {
        crate::session::solar_eclipse_local_dict(py, backend, julian_day, latitude, longitude)
    })
}

/// Reuse the existing typed lunar_eclipse_local calculation and public result projection.
pub(crate) fn lunar_eclipse_local<'py>(
    py: Python<'py>,
    handle: &EphemerisHandle,
    julian_day: f64,
    latitude: f64,
    longitude: f64,
) -> PyResult<Option<Bound<'py, PyDict>>> {
    with_event_backend(py, handle, |backend| {
        crate::session::lunar_eclipse_local_dict(py, backend, julian_day, latitude, longitude)
    })
}

/// Reuse the existing typed lunar_eclipse_magnitudes calculation and public result projection.
pub(crate) fn lunar_eclipse_magnitudes(
    py: Python<'_>,
    handle: &EphemerisHandle,
    julian_day: f64,
) -> PyResult<(f64, f64)> {
    with_event_backend(py, handle, |backend| {
        crate::session::lunar_eclipse_magnitudes_tuple(backend, julian_day)
    })
}

/// Reuse the existing typed solar_eclipse_saros calculation and public result projection.
pub(crate) fn solar_eclipse_saros(
    py: Python<'_>,
    handle: &EphemerisHandle,
    julian_day: f64,
) -> PyResult<Option<i32>> {
    with_event_backend(py, handle, |backend| {
        crate::session::solar_eclipse_saros_opt(backend, julian_day)
    })
}

/// Reuse the existing typed lunar_eclipse_saros calculation and public result projection.
pub(crate) fn lunar_eclipse_saros(
    py: Python<'_>,
    handle: &EphemerisHandle,
    julian_day: f64,
) -> PyResult<Option<i32>> {
    with_event_backend(py, handle, |backend| {
        crate::session::lunar_eclipse_saros_opt(backend, julian_day)
    })
}

/// Reuse the existing typed solar_eclipse_gamma calculation and public result projection.
pub(crate) fn solar_eclipse_gamma(
    py: Python<'_>,
    handle: &EphemerisHandle,
    julian_day: f64,
) -> PyResult<Option<f64>> {
    with_event_backend(py, handle, |backend| {
        crate::session::solar_eclipse_gamma_opt(backend, julian_day)
    })
}

/// Reuse the existing typed solar_eclipse_duration_minutes calculation and public result projection.
pub(crate) fn solar_eclipse_duration_minutes(
    py: Python<'_>,
    handle: &EphemerisHandle,
    julian_day: f64,
) -> PyResult<Option<f64>> {
    with_event_backend(py, handle, |backend| {
        crate::session::solar_eclipse_duration_opt(backend, julian_day)
    })
}

/// Reuse the existing typed occultation_global calculation and public result projection.
pub(crate) fn occultation_global<'py>(
    py: Python<'py>,
    handle: &EphemerisHandle,
    julian_day: f64,
    body: i32,
) -> PyResult<Option<Bound<'py, PyDict>>> {
    with_event_backend(py, handle, |backend| {
        crate::session::occultation_global_dict(py, backend, julian_day, body)
    })
}

/// Reuse the existing typed occultation_local calculation and public result projection.
pub(crate) fn occultation_local<'py>(
    py: Python<'py>,
    handle: &EphemerisHandle,
    julian_day: f64,
    body: i32,
    latitude: f64,
    longitude: f64,
) -> PyResult<Option<Bound<'py, PyDict>>> {
    with_event_backend(py, handle, |backend| {
        crate::session::occultation_local_dict(py, backend, julian_day, body, latitude, longitude)
    })
}

/// Read the existing pure Saros catalog; this never opens a selected image.
pub(crate) fn get_saros_number(
    handle: &EphemerisHandle,
    args: &Bound<'_, PyTuple>,
    kwargs: Option<&Bound<'_, PyDict>>,
) -> PyResult<i64> {
    require_leb(handle, optional_event::Channel::Saros)?;
    let [jd_eclipse, kind] = crate::ephe_calendar::rotation::operands(
        args,
        kwargs,
        ["jd_eclipse", "eclipse_type"],
        "get_saros_number",
        true,
        1,
    )?;
    let eclipse_type = kind.map_or(
        DeferredArgument::Default("solar"),
        DeferredArgument::Supplied,
    );
    let kind = eclipse_type.resolve(|value| {
        let Ok(kind) = value.cast::<pyo3::types::PyString>() else {
            let repr = value.repr()?;
            return Err(pyo3::exceptions::PyValueError::new_err(
                optional_event::saros_kind_error(repr.to_str()?),
            ));
        };
        optional_event::saros_kind(kind.to_str()?).map_err(pyo3::exceptions::PyValueError::new_err)
    })?;
    crate::session::saros_number(
        crate::ephe_calendar::arguments::lib_operand(
            &jd_eclipse.expect("required jd_eclipse"),
            "jd_eclipse",
        )?,
        kind,
    )
}

/// Run the existing optional maximum search using a typed optional observer.
pub(crate) fn sol_eclipse_max_time(
    handle: &EphemerisHandle,
    args: &Bound<'_, PyTuple>,
    kwargs: Option<&Bound<'_, PyDict>>,
) -> PyResult<(f64, f64)> {
    use crate::ephe_calendar::arguments::lib_operand;
    require_leb(handle, optional_event::Channel::Maximum)?;
    let [day, lat, lon, altitude, search_range, _flags] = crate::ephe_calendar::rotation::operands(
        args,
        kwargs,
        [
            "jd_approx",
            "lat",
            "lon",
            "altitude",
            "search_range",
            "flags",
        ],
        "sol_eclipse_max_time",
        true,
        1,
    )?;
    let lat = lat.filter(|value| !value.is_none());
    let lon = lon.filter(|value| !value.is_none());
    optional_event::validate_maximum_observer_pair(lat.is_some(), lon.is_some())
        .map_err(pyo3::exceptions::PyValueError::new_err)?;
    let day = lib_operand(&day.expect("required approximate day"), "jd_approx")?;
    let search_range = search_range
        .as_ref()
        .map(|value| lib_operand(value, "search_range"))
        .transpose()?
        .unwrap_or(0.125);
    let site = match lat.zip(lon) {
        Some((lat, lon)) => {
            let latitude = lib_operand(&lat, "lat")?;
            let longitude = lib_operand(&lon, "lon")?;
            let altitude = altitude
                .as_ref()
                .map(|value| lib_operand(value, "altitude"))
                .transpose()?
                .unwrap_or_default();
            Some((longitude, latitude, altitude))
        }
        None => None,
    };
    let owner = handle.facade_owner(args.py())?;
    crate::session::facade_optional_maximum(&owner, day, site, search_range)
}

/// Preserve native central-contact minutes with the existing ephemeris-bit mask.
pub(crate) fn calc_solar_eclipse_duration(
    handle: &EphemerisHandle,
    args: &Bound<'_, PyTuple>,
    kwargs: Option<&Bound<'_, PyDict>>,
) -> PyResult<f64> {
    use crate::ephe_calendar::{arguments::lib_operand, rotation::operands};
    require_leb(handle, optional_event::Channel::Duration)?;
    let [day, flags] = operands(
        args,
        kwargs,
        ["jd_max", "flags"],
        "calc_solar_eclipse_duration",
        true,
        1,
    )?;
    let day = lib_operand(&day.expect("required maximum day"), "jd_max")?;
    let flags = flags
        .as_ref()
        .map(|value| lib_operand(value, "flags"))
        .transpose()?
        .unwrap_or(2);
    let owner = handle.facade_owner(args.py())?;
    crate::session::facade_optional_duration(&owner, day, optional_event::duration_flags(flags))
}
