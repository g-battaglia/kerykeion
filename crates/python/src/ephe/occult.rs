//! Typed public lunar-occultation facade over the captured native owner.
use crate::{
    convert::ephe::EphemerisHandle,
    ephe_calendar::{
        arguments::lib_operand,
        rotation::{operands, swiss_words},
    },
    ephe_horizon_typed::Body,
};
use kerykeion_core::backend::events::occultations::{
    self as policy, Direction, Request, Response, Target,
};
use pyo3::{
    ffi,
    prelude::*,
    types::{PyDict, PyInt, PyModule, PyString, PyTuple},
};

/// Declared direction bits or explicit experimental direction text.
#[derive(Default)]
enum Backwards {
    #[default]
    Forward,
    Supplied(Direction),
}
impl<'a, 'py> FromPyObject<'a, 'py> for Backwards {
    type Error = PyErr;
    fn extract(value: Borrowed<'a, 'py, PyAny>) -> PyResult<Self> {
        if value.is_instance_of::<PyInt>() {
            value.extract().map(Direction::Bits).map(Self::Supplied)
        } else if value.is_instance_of::<PyString>() {
            value.extract().map(Direction::Word).map(Self::Supplied)
        } else {
            Err(pyo3::exceptions::PyTypeError::new_err(
                "backwards must be an integer or direction string",
            ))
        }
    }
}
impl Backwards {
    fn controls(self, py: Python<'_>, swiss: bool) -> PyResult<policy::Search> {
        match self {
            Self::Forward => Ok(policy::Search::default()),
            Self::Supplied(value) => {
                policy::direction(&value, swiss).map_err(|error| match error {
                    kerykeion_core::KerykeionError::InvalidType(message) => {
                        pyo3::exceptions::PyTypeError::new_err(message)
                    }
                    error => crate::convert::core_error(py, error),
                })
            }
        }
    }
}

fn swiss(owner: &Bound<'_, PyAny>) -> bool {
    {
        let _ = owner;
        false
    }
}

fn target(py: Python<'_>, body: Body, swiss: bool, catalog: bool) -> PyResult<Target> {
    let mut target = Target {
        body: body.id,
        star: body.star,
    };
    target
        .admit(swiss)
        .map_err(|message| crate::convert::ephe::public_error(py, "Error", message))?;
    if !swiss && catalog {
        target.map_catalog(&crate::session::fixed_star_id_names());
    }
    Ok(target)
}

fn query_object<'py>(py: Python<'py>, target: &Target) -> PyResult<Bound<'py, PyAny>> {
    use pyo3::IntoPyObjectExt;
    match &target.star {
        Some(name) => name.into_bound_py_any(py),
        None => target.body.into_bound_py_any(py),
    }
}

/// Only explicit experimental structured failures need the existing public
/// exception records. No text is classified and original calculation causes
/// keep the normal native projection.
fn experimental_error(
    py: Python<'_>,
    error: kerykeion_core::backend::libephemeris::RawOccultationError,
    query: &Target,
) -> PyErr {
    use kerykeion_core::backend::libephemeris::{RawOccultationError, RawStarError};
    let exception =
        |name: &str, message: String, body: Option<i32>| -> PyResult<Bound<'_, PyAny>> {
            let class =
                PyModule::import(py, "kerykeion.ephemeris_backend.backend")?.getattr(name)?;
            match body {
                Some(body) => class.call1((message, body)),
                None => class.call1((message,)),
            }
        };
    let result = match error {
        RawOccultationError::Value(message) => {
            return pyo3::exceptions::PyValueError::new_err(message);
        }
        RawOccultationError::Search(message) => exception("Error", message, None),
        RawOccultationError::MissingObserver {
            message,
            suggestion,
        } => return crate::errors::leb_missing_observer(py, message, suggestion),
        RawOccultationError::UncuratedAsteroid(_) => {
            let body = query.body;
            exception(
                "IllegalBodyError",
                format!(
                    "Asteroid {} (body ID {}) has no curated local model and online/SPK sources are disabled in calculation mode 'leb'.",
                    body - 10000,
                    body
                ),
                Some(body),
            )
        }
        RawOccultationError::MissingStoredBody(_) => {
            let body = query.body;
            exception(
                "IllegalBodyError",
                format!(
                    "Body {body} is not stored in the active LEB file. LEB mode does not silently substitute a non-LEB source for a missing body."
                ),
                Some(body),
            )
        }
        RawOccultationError::Star(RawStarError::NotFound {
            message,
            search_type,
        }) => PyModule::import(py, "kerykeion.ephemeris_backend.backend").and_then(|module| {
            module.getattr("StarNotFoundError")?.call1((
                message,
                query_object(py, query)?,
                search_type,
            ))
        }),
        RawOccultationError::Star(error) => return crate::errors::native_star_error(error),
        RawOccultationError::Calculation(error) => return crate::errors::native_error(error, &[]),
    };
    match result {
        Ok(error) => PyErr::from_value(error),
        Err(error) => error,
    }
}

fn read(py: Python<'_>, owner: &Bound<'_, PyAny>, request: &Request) -> PyResult<Response> {
    crate::session::facade_raw_occultation(owner, request)?.map_err(|error| {
        let (Request::Global { target, .. }
        | Request::Local { target, .. }
        | Request::Where { target, .. }) = request;
        experimental_error(py, error, target)
    })
}

fn project<'py>(py: Python<'py>, response: Response) -> PyResult<Bound<'py, PyTuple>> {
    match response {
        Response::Global { kind, times } => (kind, PyTuple::new(py, times)?).into_pyobject(py),
        Response::Local {
            kind,
            times,
            attributes,
        } => (
            kind,
            PyTuple::new(py, times)?,
            PyTuple::new(py, attributes)?,
        )
            .into_pyobject(py),
        Response::Where {
            kind,
            geography,
            attributes,
        } => (
            kind,
            PyTuple::new(py, geography)?,
            PyTuple::new(py, attributes)?,
        )
            .into_pyobject(py),
    }
}

#[derive(Clone, Copy)]
enum Operation {
    Global,
    Local,
    Where,
}

impl Operation {
    const fn name(self) -> &'static str {
        match self {
            Self::Global => "lun_occult_when_glob",
            Self::Local => "lun_occult_when_loc",
            Self::Where => "lun_occult_where",
        }
    }
}

struct Operands {
    day: f64,
    body: Body,
    flags: i32,
    filter: i32,
    backwards: Backwards,
    site: Option<[f64; 3]>,
}

/// Reject an out-of-range target instead of wrapping it to a different body.
fn swiss_body(body: &Bound<'_, PyAny>, operation: Operation) -> PyResult<Body> {
    if body.is_exact_instance_of::<PyInt>() {
        return Ok(Body {
            id: body.extract::<i32>()?,
            star: None,
        });
    }
    if body.is_exact_instance_of::<PyString>() {
        return Ok(Body {
            id: 0,
            star: Some(body.extract()?),
        });
    }
    Err(pyo3::exceptions::PyTypeError::new_err(format!(
        "swisseph.{}: invalid body type",
        operation.name(),
    )))
}

fn swiss_operands(
    operation: Operation,
    args: &Bound<'_, PyTuple>,
    kwargs: Option<&Bound<'_, PyDict>>,
) -> PyResult<Operands> {
    let mut day = 0.0f64;
    let mut body = std::ptr::null_mut();
    let mut site = std::ptr::null_mut();
    let (mut flags, mut filter, mut backwards) = (2i32, 0i32, 0i32);
    let keywords = kwargs.map_or(std::ptr::null_mut(), Bound::as_ptr);
    // SAFETY: each branch supplies a terminated keyword array and live
    // outputs matching the pinned wrapper's C format and widths.
    let parsed = unsafe {
        match operation {
            Operation::Global => ffi::PyArg_ParseTupleAndKeywords(
                args.as_ptr(),
                keywords,
                c"dO|iii".as_ptr(),
                [
                    c"tjdut".as_ptr(),
                    c"body".as_ptr(),
                    c"flags".as_ptr(),
                    c"ecltype".as_ptr(),
                    c"backwards".as_ptr(),
                    std::ptr::null(),
                ]
                .as_mut_ptr()
                .cast(),
                &raw mut day,
                &raw mut body,
                &raw mut flags,
                &raw mut filter,
                &raw mut backwards,
            ),
            Operation::Local => ffi::PyArg_ParseTupleAndKeywords(
                args.as_ptr(),
                keywords,
                c"dOO|ii".as_ptr(),
                [
                    c"tjdut".as_ptr(),
                    c"body".as_ptr(),
                    c"geopos".as_ptr(),
                    c"flags".as_ptr(),
                    c"backwards".as_ptr(),
                    std::ptr::null(),
                ]
                .as_mut_ptr()
                .cast(),
                &raw mut day,
                &raw mut body,
                &raw mut site,
                &raw mut flags,
                &raw mut backwards,
            ),
            Operation::Where => ffi::PyArg_ParseTupleAndKeywords(
                args.as_ptr(),
                keywords,
                c"dO|i".as_ptr(),
                [
                    c"tjdut".as_ptr(),
                    c"body".as_ptr(),
                    c"flags".as_ptr(),
                    std::ptr::null(),
                ]
                .as_mut_ptr()
                .cast(),
                &raw mut day,
                &raw mut body,
                &raw mut flags,
            ),
        }
    };
    if parsed == 0 {
        return Err(PyErr::fetch(args.py()));
    }
    // SAFETY: successful parsing filled the required borrowed body. Local
    // search also filled the site, with both arguments kept live by the call.
    let body = swiss_body(
        &unsafe { Bound::from_borrowed_ptr(args.py(), body) },
        operation,
    )?;
    let site = if matches!(operation, Operation::Local) {
        let site = unsafe { Bound::from_borrowed_ptr(args.py(), site) };
        Some(swiss_words::<3>(&site, operation.name(), "geopos")?)
    } else {
        None
    };
    Ok(Operands {
        day,
        body,
        flags,
        filter,
        site,
        backwards: Backwards::Supplied(Direction::Bits(i64::from(backwards))),
    })
}

fn lib_operands(
    operation: Operation,
    args: &Bound<'_, PyTuple>,
    kwargs: Option<&Bound<'_, PyDict>>,
) -> PyResult<Operands> {
    let (day, body, site, flags, filter, backwards) = match operation {
        Operation::Global => {
            let [day, body, flags, filter, backwards] = operands(
                args,
                kwargs,
                ["tjdut", "body", "flags", "ecltype", "backwards"],
                operation.name(),
                true,
                2,
            )?;
            (day, body, None, flags, filter, backwards)
        }
        Operation::Local => {
            let [day, body, site, flags, backwards] = operands(
                args,
                kwargs,
                ["tjdut", "body", "geopos", "flags", "backwards"],
                operation.name(),
                true,
                3,
            )?;
            (day, body, site, flags, None, backwards)
        }
        Operation::Where => {
            let [day, body, flags] = operands(
                args,
                kwargs,
                ["tjdut", "body", "flags"],
                operation.name(),
                true,
                1,
            )?;
            (day, body, None, flags, None, None)
        }
    };
    Ok(Operands {
        day: lib_operand(&day.expect("required day"), "tjdut")?,
        body: body
            .as_ref()
            .map(|value| lib_operand(value, "body"))
            .transpose()?
            .unwrap_or(Body { id: 0, star: None }),
        site: site.as_ref().map(lib_site).transpose()?,
        flags: flags
            .as_ref()
            .map(|value| lib_operand(value, "flags"))
            .transpose()?
            .unwrap_or(2),
        filter: filter
            .as_ref()
            .map(|value| lib_operand(value, "ecltype"))
            .transpose()?
            .unwrap_or(0),
        backwards: backwards
            .as_ref()
            .map(|value| lib_operand(value, "backwards"))
            .transpose()?
            .unwrap_or_default(),
    })
}

fn lib_site(value: &Bound<'_, PyAny>) -> PyResult<[f64; 3]> {
    let words: Vec<f64> = lib_operand(value, "geopos")?;
    let (lon, lat, alt) = kerykeion_core::backend::lunar::site(&words, true)
        .map_err(|error| crate::convert::core_error(value.py(), error))?;
    Ok([lon, lat, alt])
}

fn execute<'py>(
    py: Python<'py>,
    handle: &EphemerisHandle,
    operation: Operation,
    args: &Bound<'py, PyTuple>,
    kwargs: Option<&Bound<'py, PyDict>>,
) -> PyResult<Bound<'py, PyTuple>> {
    let Operands {
        day,
        body,
        flags,
        filter,
        backwards,
        site,
    } = if handle.facade_is_leb() {
        lib_operands(operation, args, kwargs)?
    } else {
        swiss_operands(operation, args, kwargs)?
    };
    let owner = handle.facade_owner(py)?;
    let is_swiss = swiss(&owner);
    let target = target(py, body, is_swiss, !matches!(operation, Operation::Global))?;
    let request = match operation {
        Operation::Global => {
            let search = backwards.controls(py, is_swiss)?;
            let filter = policy::filter(filter, &target, is_swiss)
                .map_err(|message| crate::convert::ephe::public_error(py, "Error", message))?;
            Request::Global {
                day,
                target,
                flags,
                filter,
                search,
            }
        }
        Operation::Where => Request::Where { day, target, flags },
        Operation::Local => {
            let search = backwards.controls(py, is_swiss)?;
            Request::Local {
                day,
                target,
                site: site.expect("required site"),
                flags,
                search,
            }
        }
    };
    project(py, read(py, &owner, &request)?)
}

pub(crate) fn global<'py>(
    py: Python<'py>,
    handle: &EphemerisHandle,
    args: &Bound<'py, PyTuple>,
    kwargs: Option<&Bound<'py, PyDict>>,
) -> PyResult<Bound<'py, PyTuple>> {
    execute(py, handle, Operation::Global, args, kwargs)
}

pub(crate) fn geography<'py>(
    py: Python<'py>,
    handle: &EphemerisHandle,
    args: &Bound<'py, PyTuple>,
    kwargs: Option<&Bound<'py, PyDict>>,
) -> PyResult<Bound<'py, PyTuple>> {
    execute(py, handle, Operation::Where, args, kwargs)
}

pub(crate) fn local<'py>(
    py: Python<'py>,
    handle: &EphemerisHandle,
    args: &Bound<'py, PyTuple>,
    kwargs: Option<&Bound<'py, PyDict>>,
) -> PyResult<Bound<'py, PyTuple>> {
    execute(py, handle, Operation::Local, args, kwargs)
}
