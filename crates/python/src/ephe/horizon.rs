//! Typed raw horizon/event facade calls on the same selected native owner.
use crate::convert::ephe::EphemerisHandle;
use crate::ephe_calendar::{
    arguments::lib_operand,
    rotation::{operands, swiss_words},
};
use kerykeion_core::backend::{
    events::{gauquelin, horizon, rise},
    session::configuration::SessionConfiguration,
};
use pyo3::{
    exceptions::{PyTypeError, PyValueError},
    ffi,
    prelude::*,
    types::{PyDict, PyInt, PySequence, PyString, PyTuple},
};

/// One admitted native body number or exact public fixed-star name.
pub(crate) struct Body {
    pub(crate) id: i32,
    pub(crate) star: Option<String>,
}
impl<'a, 'py> FromPyObject<'a, 'py> for Body {
    type Error = PyErr;
    fn extract(value: Borrowed<'a, 'py, PyAny>) -> PyResult<Self> {
        if value.is_instance_of::<PyInt>() {
            Ok(Self {
                id: value.extract()?,
                star: None,
            })
        } else if value.is_instance_of::<PyString>() {
            Ok(Self {
                id: 0,
                star: Some(value.extract()?),
            })
        } else {
            Err(PyTypeError::new_err(
                "body must be an integer or a star name",
            ))
        }
    }
}
/// Explicit east/north/metre observer; extra sequence words are inert.
pub(crate) struct Site(pub(crate) [f64; 3]);
impl<'a, 'py> FromPyObject<'a, 'py> for Site {
    type Error = PyErr;
    fn extract(value: Borrowed<'a, 'py, PyAny>) -> PyResult<Self> {
        let values = value.cast::<PySequence>()?;
        if values.len()? < 3 {
            return Err(PyValueError::new_err(
                "geopos must be a sequence of [longitude, latitude, altitude]",
            ));
        }
        Ok(Self([
            values.get_item(0)?.extract()?,
            values.get_item(1)?.extract()?,
            values.get_item(2)?.extract()?,
        ]))
    }
}

/// Two celestial angles and, where supplied, the raw distance admission word.
pub(crate) struct Angles(pub(crate) Vec<f64>);
impl<'a, 'py> FromPyObject<'a, 'py> for Angles {
    type Error = PyErr;
    fn extract(value: Borrowed<'a, 'py, PyAny>) -> PyResult<Self> {
        let sequence = value.cast::<PySequence>()?;
        let count = sequence.len()?;
        if count < 2 {
            return Err(PyValueError::new_err(
                "xin must contain at least two angular coordinates",
            ));
        }
        let mut values = vec![
            sequence.get_item(0)?.extract()?,
            sequence.get_item(1)?.extract()?,
        ];
        if count > 2 {
            values.push(sequence.get_item(2)?.extract()?);
        }
        Ok(Self(values))
    }
}

fn backend<T>(
    owner: &Bound<'_, PyAny>,
    call: impl Fn(&dyn horizon::Backend) -> kerykeion_core::Result<T>,
) -> PyResult<T> {
    crate::session::with_horizon_backend(owner, |service| call(service))?
        .map_err(|error| crate::errors::native_error(error, &[]))
}

/// Raw UT rise/transit status and actual ten-word time layout.
pub(crate) fn rise_trans<'py>(
    py: Python<'py>,
    handle: &EphemerisHandle,
    body: Body,
    request: rise::Request,
) -> PyResult<Bound<'py, PyTuple>> {
    let _scope = crate::ephe_session::enter_read(py)?;
    let configuration =
        handle.positions_configuration(request.flags, &SessionConfiguration::default())?;
    let owner = handle.facade_owner(py)?;

    let (status, times) = crate::session::facade_rise_trans(
        &owner,
        body.id,
        body.star.as_deref(),
        &request,
        &configuration,
    )?;
    (status, PyTuple::new(py, times)?).into_pyobject(py)
}

/// Raw Gauquelin sector with active sidereal configuration and explicit site.
pub(crate) fn gauquelin_sector(
    py: Python<'_>,
    handle: &EphemerisHandle,
    body: Body,
    request: gauquelin::Request,
) -> PyResult<f64> {
    let _scope = crate::ephe_session::enter_read(py)?;
    let configuration =
        handle.positions_configuration(request.flags, &SessionConfiguration::default())?;
    let owner = handle.facade_owner(py)?;

    crate::session::facade_gauquelin(
        &owner,
        body.id,
        body.star.as_deref(),
        &request,
        &configuration,
    )
}

/// Admit the selected engine's six raw horizontal operands.
pub(crate) fn azalt_call(
    handle: &EphemerisHandle,
    args: &Bound<'_, PyTuple>,
    kwargs: Option<&Bound<'_, PyDict>>,
) -> PyResult<(f64, f64, f64)> {
    let py = args.py();
    let (day, flag, site, pressure, temperature, input) = if handle.facade_is_leb() {
        let [day, flag, site, pressure, temperature, input] = operands(
            args,
            kwargs,
            ["tjdut", "flag", "geopos", "atpress", "attemp", "xin"],
            "azalt",
            true,
            6,
        )?;
        (
            lib_operand(&day.expect("required day"), "tjdut")?,
            lib_operand(&flag.expect("required flag"), "flag")?,
            Site(lib_operand(&site.expect("required site"), "geopos")?),
            lib_operand(&pressure.expect("required pressure"), "atpress")?,
            lib_operand(&temperature.expect("required temperature"), "attemp")?,
            Angles(lib_operand::<[f64; 3]>(&input.expect("required coordinates"), "xin")?.to_vec()),
        )
    } else {
        let mut names = [
            c"tjdut".as_ptr().cast_mut(),
            c"flag".as_ptr().cast_mut(),
            c"geopos".as_ptr().cast_mut(),
            c"atpress".as_ptr().cast_mut(),
            c"attemp".as_ptr().cast_mut(),
            c"xin".as_ptr().cast_mut(),
            std::ptr::null_mut(),
        ];
        let (mut day, mut flag, mut site, mut pressure, mut temperature, mut input) = (
            0.0f64,
            0i32,
            std::ptr::null_mut(),
            0.0f64,
            0.0f64,
            std::ptr::null_mut(),
        );
        // SAFETY: live inputs, terminated names, and matching typed slots.
        let parsed = unsafe {
            ffi::PyArg_ParseTupleAndKeywords(
                args.as_ptr(),
                kwargs.map_or(std::ptr::null_mut(), Bound::as_ptr),
                c"diOddO".as_ptr(),
                names.as_mut_ptr().cast(),
                &raw mut day,
                &raw mut flag,
                &raw mut site,
                &raw mut pressure,
                &raw mut temperature,
                &raw mut input,
            )
        };
        if parsed == 0 {
            return Err(PyErr::fetch(py));
        }
        // SAFETY: successful parsing filled both pointers from live arguments.
        let (site, input) = unsafe {
            (
                Bound::from_borrowed_ptr(py, site),
                Bound::from_borrowed_ptr(py, input),
            )
        };
        (
            day,
            flag,
            Site(swiss_words::<3>(&site, "azalt", "geopos")?),
            pressure,
            temperature,
            Angles(swiss_words::<3>(&input, "azalt", "xin")?.to_vec()),
        )
    };
    azalt(py, handle, day, flag, site, (pressure, temperature), input)
}

/// Complete native horizontal triple; chart frame and stored site are inert.
pub(crate) fn azalt(
    py: Python<'_>,
    handle: &EphemerisHandle,
    day: f64,
    flag: i32,
    site: Site,
    atmosphere: (f64, f64),
    input: Angles,
) -> PyResult<(f64, f64, f64)> {
    let (pressure, temperature) = atmosphere;
    let input = input.0;
    if input.len() < 3 && flag == 0 {
        return Err(PyValueError::new_err(
            "xin must contain three ecliptic coordinates",
        ));
    }
    let owner = handle.facade_owner(py)?;
    let angles = input
        .get(..2)
        .and_then(|values| values.try_into().ok())
        .ok_or_else(|| {
            PyValueError::new_err("xin must contain at least two angular coordinates")
        })?;

    let [azimuth, true_altitude, apparent_altitude] =
        crate::session::facade_azalt(&owner, day, flag, site.0, pressure, temperature, angles)?;
    Ok((azimuth, true_altitude, apparent_altitude))
}

/// Typed physical equatorial view with inherited convenience perspective/site.
pub(crate) fn equatorial<'py>(
    py: Python<'py>,
    handle: &EphemerisHandle,
    day: f64,
    body: i32,
    perspective: Option<String>,
    topo: Option<(f64, f64, f64)>,
) -> PyResult<Bound<'py, PyDict>> {
    let options = SessionConfiguration {
        perspective_type: perspective,
        topo,
        ..Default::default()
    };
    let _scope = crate::ephe_session::enter_read(py)?;
    let configuration = handle.configured_position(None, &options)?;
    let owner = handle.facade_owner(py)?;
    let perspective = configuration
        .perspective
        .unwrap_or(kerykeion_core::foundation::systems::Perspective::ApparentGeocentric);
    let request =
        horizon::equatorial_request(day, body, perspective.as_str(), configuration.observer)
            .map_err(|error| crate::errors::native_error(error, &[]))?;
    let result = backend(&owner, |service| horizon::equatorial(service, &request))?;
    let output = PyDict::new(py);
    output.set_item("right_ascension", result.right_ascension)?;
    output.set_item("declination", result.declination)?;
    Ok(output)
}

/// True Sun altitude in degrees through the existing observer service.
pub(crate) fn sun_altitude(
    py: Python<'_>,
    handle: &EphemerisHandle,
    day: f64,
    latitude: f64,
    longitude: f64,
    altitude: f64,
) -> PyResult<f64> {
    let owner = handle.facade_owner(py)?;
    backend(&owner, |service| {
        horizon::sun_altitude(service, day, latitude, longitude, altitude)
    })
}

/// Next physical twilight crossing, or the backend's polar absence.
pub(crate) fn twilight_crossing(
    py: Python<'_>,
    handle: &EphemerisHandle,
    day: f64,
    kind: &str,
    rising: bool,
    latitude: f64,
    longitude: f64,
) -> PyResult<Option<f64>> {
    let owner = handle.facade_owner(py)?;
    backend(&owner, |service| {
        horizon::twilight(service, day, kind, rising, latitude, longitude)
    })
}

/// Complete rise/set dictionary, acquiring a transit only when requested.
pub(crate) fn rise_set<'py>(
    py: Python<'py>,
    handle: &EphemerisHandle,
    day: f64,
    body: i32,
    latitude: f64,
    longitude: f64,
    include_transit: bool,
) -> PyResult<Bound<'py, PyDict>> {
    let owner = handle.facade_owner(py)?;
    let result = backend(&owner, |service| {
        horizon::rise_set(service, day, body, latitude, longitude, include_transit)
    })?;
    let output = PyDict::new(py);
    output.set_item("body", body)?;
    output.set_item("point", result.point.as_str())?;
    output.set_item("rise_jd", result.rise_jd)?;
    output.set_item("set_jd", result.set_jd)?;
    output.set_item("transit_jd", result.transit_jd)?;
    Ok(output)
}

/// Next upper transit without a rise/set search.
pub(crate) fn meridian_transit(
    py: Python<'_>,
    handle: &EphemerisHandle,
    day: f64,
    body: i32,
    latitude: f64,
    longitude: f64,
) -> PyResult<Option<f64>> {
    let owner = handle.facade_owner(py)?;
    backend(&owner, |service| {
        horizon::meridian_transit(service, day, body, latitude, longitude)
    })
}

/// Temporary typed bridge for the still-live publication identity record.
#[pyfunction]
#[pyo3(signature = (*, day, latitude, longitude, altitude))]
fn ephe_sun_altitude_typed(
    py: Python<'_>,
    day: f64,
    latitude: f64,
    longitude: f64,
    altitude: f64,
) -> PyResult<f64> {
    crate::convert::ephe::published_sun_altitude(py, day, latitude, longitude, altitude)
}
/// Temporary typed bridge for the still-live publication identity record.
#[pyfunction]
#[pyo3(signature = (*, day, flag, site, pressure, temperature, input))]
fn ephe_azalt_typed(
    py: Python<'_>,
    day: f64,
    flag: i32,
    site: Site,
    pressure: f64,
    temperature: f64,
    input: Angles,
) -> PyResult<(f64, f64, f64)> {
    crate::convert::ephe::published_azalt(py, day, flag, site, pressure, temperature, input)
}
pub(crate) fn register(module: &Bound<'_, pyo3::types::PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(ephe_sun_altitude_typed, module)?)?;
    module.add_function(wrap_pyfunction!(ephe_azalt_typed, module)?)?;
    Ok(())
}
