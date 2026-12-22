//! Typed raw solar/lunar facade over the already selected native owner.
//! Arguments enter once; Core owns admission and public buffer layout. Native
//! owner borrows end before any public object or exception is constructed.

use crate::convert::ephe::EphemerisHandle;
use crate::ephe_calendar::arguments::lib_operand;
use crate::ephe_calendar::rotation::{operands, swiss_words};
use kerykeion_core::backend::lunar::{self as policy, Body, Direction, Request, Response};
use pyo3::{
    ffi,
    prelude::*,
    types::{PyDict, PyInt, PyString, PyTuple},
};

/// Declared bool/integer/text direction, without a Python sentinel or policy.
#[derive(Default)]
pub(crate) enum Backwards {
    #[default]
    Forward,
    Supplied(Direction),
}
impl<'a, 'py> FromPyObject<'a, 'py> for Backwards {
    type Error = PyErr;
    fn extract(value: Borrowed<'a, 'py, PyAny>) -> PyResult<Self> {
        if value.is_instance_of::<PyInt>() {
            return value.extract().map(Direction::Integer).map(Self::Supplied);
        }
        if value.is_instance_of::<PyString>() {
            return value.extract().map(Direction::Word).map(Self::Supplied);
        }
        let kind = value.get_type().name()?.to_string_lossy().into_owned();
        Err(pyo3::exceptions::PyTypeError::new_err(format!(
            "backwards must be a bool, int or str, got {kind}"
        )))
    }
}
impl Backwards {
    fn direction(self, py: Python<'_>, swiss: bool) -> PyResult<bool> {
        match self {
            Self::Forward => Ok(false),
            Self::Supplied(value) => {
                policy::direction(&value, swiss).map_err(|error| admission_error(py, error))
            }
        }
    }
}

fn admission_error(py: Python<'_>, error: kerykeion_core::KerykeionError) -> PyErr {
    match error {
        kerykeion_core::KerykeionError::InvalidType(message) => {
            pyo3::exceptions::PyTypeError::new_err(message)
        }
        error => crate::convert::core_error(py, error),
    }
}

fn swiss(owner: &Bound<'_, PyAny>) -> bool {
    {
        let _ = owner;
        false
    }
}

/// Acquire the owned buffers first; projection never holds a backend borrow.
fn read(
    py: Python<'_>,
    owner: &Bound<'_, PyAny>,
    request: Request,
    is_swiss: bool,
) -> PyResult<Response> {
    let response = crate::session::facade_raw_eclipse(owner, &request).map_err(|error| {
        if error.is_instance_of::<crate::errors::NativeEclipseSearchError>(py) {
            match error
                .value(py)
                .str()
                .and_then(|message| message.extract::<String>())
            {
                Ok(message) => crate::convert::ephe::public_error(py, "Error", message),
                Err(failed) => failed,
            }
        } else {
            error
        }
    })?;
    Ok(policy::project(&request, response, is_swiss))
}

fn project<'py>(py: Python<'py>, response: Response) -> PyResult<Bound<'py, PyAny>> {
    use pyo3::IntoPyObjectExt;
    match response {
        Response::Global { kind, times } => Ok((kind, PyTuple::new(py, times)?)
            .into_pyobject(py)?
            .into_any()),
        Response::Local {
            kind,
            times,
            attributes,
        } => Ok((
            kind,
            PyTuple::new(py, times)?,
            PyTuple::new(py, attributes)?,
        )
            .into_pyobject(py)?
            .into_any()),
        Response::Where {
            kind,
            geography,
            attributes,
        } => Ok((
            kind,
            PyTuple::new(py, geography)?,
            PyTuple::new(py, attributes)?,
        )
            .into_pyobject(py)?
            .into_any()),
        Response::How { kind, attributes } => (kind, PyTuple::new(py, attributes)?)
            .into_py_any(py)
            .map(|value| value.into_bound(py)),
    }
}

fn swiss_global_operands(
    args: &Bound<'_, PyTuple>,
    kwargs: Option<&Bound<'_, PyDict>>,
) -> PyResult<(f64, i32, i32, Backwards)> {
    let mut names = [
        c"tjdut".as_ptr().cast_mut(),
        c"flags".as_ptr().cast_mut(),
        c"ecltype".as_ptr().cast_mut(),
        c"backwards".as_ptr().cast_mut(),
        std::ptr::null_mut(),
    ];
    let (mut day, mut flags, mut eclipse_type, mut backwards) = (0.0f64, 2i32, 0i32, 0i32);
    // SAFETY: the live inputs and terminated names match the C parser's
    // double and three C integer output pointers.
    let parsed = unsafe {
        ffi::PyArg_ParseTupleAndKeywords(
            args.as_ptr(),
            kwargs.map_or(std::ptr::null_mut(), Bound::as_ptr),
            c"d|iii".as_ptr(),
            names.as_mut_ptr().cast(),
            &raw mut day,
            &raw mut flags,
            &raw mut eclipse_type,
            &raw mut backwards,
        )
    };
    if parsed == 0 {
        return Err(PyErr::fetch(args.py()));
    }
    Ok((
        day,
        flags,
        eclipse_type,
        Backwards::Supplied(Direction::Integer(i64::from(backwards))),
    ))
}

/// Search global solar/lunar contacts with the selected SDK's argument binding.
pub(crate) fn global<'py>(
    py: Python<'py>,
    handle: &EphemerisHandle,
    body: Body,
    args: &Bound<'py, PyTuple>,
    kwargs: Option<&Bound<'py, PyDict>>,
) -> PyResult<Bound<'py, PyAny>> {
    let (day, flags, eclipse_type, backwards) = if handle.facade_is_leb() {
        let name = match body {
            Body::Solar => "sol_eclipse_when_glob",
            Body::Lunar => "lun_eclipse_when",
        };
        let [day, flags, eclipse_type, backwards] = operands(
            args,
            kwargs,
            ["tjdut", "flags", "ecltype", "backwards"],
            name,
            true,
            1,
        )?;
        (
            lib_operand(&day.expect("required day"), "tjdut")?,
            lib_flags(flags.as_ref())?,
            eclipse_type
                .as_ref()
                .map(|value| lib_operand(value, "ecltype"))
                .transpose()?
                .unwrap_or(0),
            backwards
                .as_ref()
                .map(|value| lib_operand(value, "backwards"))
                .transpose()?
                .unwrap_or_default(),
        )
    } else {
        swiss_global_operands(args, kwargs)?
    };
    let owner = handle.facade_owner(py)?;
    let is_swiss = swiss(&owner);
    let backwards = backwards.direction(py, is_swiss)?;
    let eclipse_type = policy::eclipse_type(body, eclipse_type, is_swiss)
        .map_err(|message| crate::convert::ephe::public_error(py, "Error", message))?;
    let request = Request::Global {
        body,
        day,
        flags: policy::flags(flags, is_swiss, false),
        eclipse_type,
        backwards,
    };
    project(py, read(py, &owner, request, is_swiss)?)
}

fn swiss_observer_operands(
    args: &Bound<'_, PyTuple>,
    kwargs: Option<&Bound<'_, PyDict>>,
    operation: &str,
    search: bool,
) -> PyResult<(f64, ObserverSite, i32, Backwards)> {
    let mut names = [
        c"tjdut".as_ptr().cast_mut(),
        c"geopos".as_ptr().cast_mut(),
        c"flags".as_ptr().cast_mut(),
        if search {
            c"backwards".as_ptr().cast_mut()
        } else {
            std::ptr::null_mut()
        },
        std::ptr::null_mut(),
    ];
    let (mut day, mut site, mut flags, mut backwards) = (0.0f64, std::ptr::null_mut(), 2i32, 0i32);
    let keywords = kwargs.map_or(std::ptr::null_mut(), Bound::as_ptr);
    // SAFETY: the inputs are live, names are terminated and the typed
    // outputs match both formats. The fourth output is used only for search.
    let parsed = unsafe {
        ffi::PyArg_ParseTupleAndKeywords(
            args.as_ptr(),
            keywords,
            if search {
                c"dO|ii".as_ptr()
            } else {
                c"dO|i".as_ptr()
            },
            names.as_mut_ptr().cast(),
            &raw mut day,
            &raw mut site,
            &raw mut flags,
            &raw mut backwards,
        )
    };
    if parsed == 0 {
        return Err(PyErr::fetch(args.py()));
    }
    // SAFETY: successful parsing filled the required borrowed object from
    // the live argument tuple or dictionary.
    let site = unsafe { Bound::from_borrowed_ptr(args.py(), site) };
    let [lon, lat, alt] = swiss_words::<3>(&site, operation, "geopos")?;
    Ok((
        day,
        ObserverSite::Swiss((lon, lat, alt)),
        flags,
        Backwards::Supplied(Direction::Integer(i64::from(backwards))),
    ))
}

fn lib_flags(value: Option<&Bound<'_, PyAny>>) -> PyResult<i32> {
    Ok(value
        .map(|value| lib_operand(value, "flags"))
        .transpose()?
        .unwrap_or(2))
}

enum ObserverSite {
    Lib(Vec<f64>),
    Swiss((f64, f64, f64)),
}

impl ObserverSite {
    fn admit(self, py: Python<'_>, solar_local: bool) -> PyResult<(f64, f64, f64)> {
        match self {
            Self::Lib(words) => {
                policy::site(&words, solar_local).map_err(|error| admission_error(py, error))
            }
            Self::Swiss(site) => Ok(site),
        }
    }
}

/// Read local contacts or fixed-time circumstances at a degree/metre site.
pub(crate) fn observer<'py>(
    py: Python<'py>,
    handle: &EphemerisHandle,
    body: Body,
    search: bool,
    args: &Bound<'py, PyTuple>,
    kwargs: Option<&Bound<'py, PyDict>>,
) -> PyResult<Bound<'py, PyAny>> {
    let operation = match (body, search) {
        (Body::Solar, true) => "sol_eclipse_when_loc",
        (Body::Lunar, true) => "lun_eclipse_when_loc",
        (Body::Solar, false) => "sol_eclipse_how",
        (Body::Lunar, false) => "lun_eclipse_how",
    };
    let (day, site, flags, backwards) = if handle.facade_is_leb() {
        let (day, site, flags, backwards) = if search {
            let [day, site, flags, backwards] = operands(
                args,
                kwargs,
                ["tjdut", "geopos", "flags", "backwards"],
                operation,
                true,
                2,
            )?;
            (day, site, flags, backwards)
        } else {
            let [day, site, flags] = operands(
                args,
                kwargs,
                ["tjdut", "geopos", "flags"],
                operation,
                true,
                2,
            )?;
            (day, site, flags, None)
        };
        let day = lib_operand(&day.expect("required day"), "tjdut")?;
        let site = lib_operand(&site.expect("required site"), "geopos")?;
        let flags = lib_flags(flags.as_ref())?;
        let backwards = backwards
            .as_ref()
            .map(|value| lib_operand(value, "backwards"))
            .transpose()?
            .unwrap_or_default();
        (day, ObserverSite::Lib(site), flags, backwards)
    } else {
        swiss_observer_operands(args, kwargs, operation, search)?
    };
    let owner = handle.facade_owner(py)?;
    let is_swiss = swiss(&owner);
    let site = site.admit(py, search && body == Body::Solar)?;
    let request = if search {
        Request::Local {
            body,
            day,
            site,
            flags: policy::flags(flags, is_swiss, false),
            backwards: backwards.direction(py, is_swiss)?,
        }
    } else {
        Request::How {
            body,
            day,
            site,
            flags,
        }
    };
    project(py, read(py, &owner, request, is_swiss)?)
}

/// Read the complete solar geography/circumstance arrays at one UT instant.
pub(crate) fn geography<'py>(
    py: Python<'py>,
    handle: &EphemerisHandle,
    args: &Bound<'py, PyTuple>,
    kwargs: Option<&Bound<'py, PyDict>>,
) -> PyResult<Bound<'py, PyAny>> {
    let (day, flags) = if handle.facade_is_leb() {
        let [day, flags] = operands(
            args,
            kwargs,
            ["tjdut", "flags"],
            "sol_eclipse_where",
            true,
            1,
        )?;
        (
            lib_operand(&day.expect("required day"), "tjdut")?,
            lib_flags(flags.as_ref())?,
        )
    } else {
        let mut names = [
            c"tjdut".as_ptr().cast_mut(),
            c"flags".as_ptr().cast_mut(),
            std::ptr::null_mut(),
        ];
        let (mut day, mut flags) = (0.0f64, 2i32);
        // SAFETY: the live inputs and terminated names match the C parser's
        // double and integer output pointers.
        let parsed = unsafe {
            ffi::PyArg_ParseTupleAndKeywords(
                args.as_ptr(),
                kwargs.map_or(std::ptr::null_mut(), Bound::as_ptr),
                c"d|i".as_ptr(),
                names.as_mut_ptr().cast(),
                &raw mut day,
                &raw mut flags,
            )
        };
        if parsed == 0 {
            return Err(PyErr::fetch(py));
        }
        (day, flags)
    };
    let owner = handle.facade_owner(py)?;
    let is_swiss = swiss(&owner);
    let request = Request::Where { day, flags };
    project(py, read(py, &owner, request, is_swiss)?)
}
