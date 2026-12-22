//! Typed raw heliacal facade on the same captured native owner.
use crate::{
    convert::ephe::EphemerisHandle,
    ephe_calendar::rotation::swiss_words,
    ephe_calendar::{arguments::lib_operand, rotation::operands},
    ephe_horizon_typed::Body,
};
use kerykeion_core::backend::events::heliacal::{
    self as policy, HeliacalConditions, Operation, RawHeliacalArguments, RawHeliacalWords, Request,
    Response,
};
use kerykeion_core::backend::libephemeris::LibEphemerisBackend;
use pyo3::{
    prelude::*,
    types::{PyDict, PyFloat, PyInt, PyList, PySequence, PyTuple},
};

/// Actual optional tuple/list values or a typed invalid-shape marker.
pub(crate) enum Parameters {
    Values(Vec<f64>),
    Invalid,
}
impl<'a, 'py> FromPyObject<'a, 'py> for Parameters {
    type Error = PyErr;
    fn extract(value: Borrowed<'a, 'py, PyAny>) -> PyResult<Self> {
        if !(value.is_instance_of::<PyTuple>() || value.is_instance_of::<PyList>()) {
            return Ok(Self::Invalid);
        }
        let sequence = value.cast::<PySequence>()?;
        let mut values = Vec::with_capacity(sequence.len()?);
        for index in 0..sequence.len()? {
            let word = sequence.get_item(index)?;
            if !(word.is_instance_of::<PyInt>() || word.is_instance_of::<PyFloat>()) {
                return Ok(Self::Invalid);
            }
            values.push(word.extract()?);
        }
        Ok(Self::Values(values))
    }
}
impl Parameters {
    fn borrowed(&self) -> policy::Parameters<'_> {
        match self {
            Self::Values(values) => policy::Parameters::Values(values),
            Self::Invalid => policy::Parameters::Invalid,
        }
    }
}

fn swiss(owner: &Bound<'_, PyAny>) -> bool {
    {
        let _ = owner;
        false
    }
}

fn object(owner: &Bound<'_, PyAny>, input: Body, operation: Operation) -> PyResult<(String, i32)> {
    let py = owner.py();
    let (name, number) = if let Some(name) = input.star {
        let number = crate::session::heliacal_object_number(&name)?;
        (name, number)
    } else {
        let name = LibEphemerisBackend::planet_name(input.id);
        (name, Some(input.id))
    };
    let number = policy::object(operation, &name, number)
        .map_err(|message| raw_error(py, swiss(owner), message))?;
    Ok((name, number))
}

fn raw_error(py: Python<'_>, swiss: bool, message: String) -> PyErr {
    let message = if swiss {
        message
    } else {
        format!("heliacal_ut: {message}")
    };
    crate::convert::ephe::public_error(py, "Error", message)
}

fn read(owner: &Bound<'_, PyAny>, request: &Request) -> PyResult<Response> {
    crate::session::facade_raw_heliacal(owner, request)?
        .map_err(|error| crate::errors::native_error(error, &[]))
}

/// Admit raw arguments in the selected wrapper's order.
pub(crate) fn raw_call<'py>(
    py: Python<'py>,
    handle: &EphemerisHandle,
    operation: Operation,
    args: &Bound<'py, PyTuple>,
    kwargs: Option<&Bound<'py, PyDict>>,
) -> PyResult<Bound<'py, PyTuple>> {
    let leb = handle.facade_is_leb();
    let name = match operation {
        Operation::Visibility => "heliacal_ut",
        Operation::Phenomena => "heliacal_pheno_ut",
    };
    let [day, site, atmosphere, observer, body, event, flags] = operands(
        args,
        kwargs,
        [
            "tjdut",
            "geopos",
            "atmo",
            "observer",
            "objname",
            "eventtype",
            "flags",
        ],
        name,
        true,
        6,
    )?;
    let day = day.expect("required day");
    let site = site.expect("required site");
    let atmosphere = atmosphere.expect("required atmosphere");
    let observer = observer.expect("required observer");
    let body = body.expect("required target");
    let event = event.expect("required event");
    if leb {
        raw(
            py,
            handle,
            RawHeliacalCall {
                operation,
                day: lib_operand(&day, "tjdut")?,
                observation: RawHeliacalWords {
                    site: &lib_operand::<Vec<f64>>(&site, "geopos")?,
                    atmosphere: &lib_operand::<Vec<f64>>(&atmosphere, "atmo")?,
                    observer: &lib_operand::<Vec<f64>>(&observer, "observer")?,
                },
                body: Body {
                    id: 0,
                    star: Some(lib_operand(&body, "objname")?),
                },
                event: lib_operand(&event, "eventtype")?,
                flags: flags
                    .as_ref()
                    .map(|value| lib_operand(value, "flags"))
                    .transpose()?
                    .unwrap_or(2),
            },
        )
    } else {
        let day = day.extract()?;
        let body = body.extract()?;
        let event = if operation == Operation::Phenomena {
            lib_operand(&event, "eventtype")?
        } else {
            event.extract()?
        };
        let flags = flags
            .as_ref()
            .map(|value| lib_operand(value, "flags"))
            .transpose()?
            .unwrap_or(2);
        // Swiss admits the leading 3/4/6 words only after scalar binding.
        let site = swiss_words::<3>(&site, name, "geopos")?;
        let atmosphere = swiss_words::<4>(&atmosphere, name, "atmo")?;
        let observer = swiss_words::<6>(&observer, name, "observer")?;
        raw(
            py,
            handle,
            RawHeliacalCall {
                operation,
                day,
                body,
                event,
                flags,
                observation: RawHeliacalWords {
                    site: &site,
                    atmosphere: &atmosphere,
                    observer: &observer,
                },
            },
        )
    }
}

struct RawHeliacalCall<'a> {
    operation: Operation,
    day: f64,
    observation: RawHeliacalWords<'a>,
    body: Body,
    event: i32,
    flags: i32,
}

/// Read the original complete raw layout after one argument conversion.
/// No native borrow is held during error or public tuple construction.
fn raw<'py>(
    py: Python<'py>,
    handle: &EphemerisHandle,
    call: RawHeliacalCall<'_>,
) -> PyResult<Bound<'py, PyTuple>> {
    let RawHeliacalCall {
        operation,
        day,
        observation,
        body,
        event,
        flags,
    } = call;
    let owner = handle.facade_owner(py)?;
    let is_swiss = swiss(&owner);
    let public_error = |message| raw_error(py, is_swiss, message);
    if !is_swiss && operation == Operation::Visibility {
        policy::validate_raw_event(event).map_err(public_error)?;
    }
    let (name, body) = object(&owner, body, operation)?;
    let optical = kerykeion_core::backend::libephemeris::HELIACAL_METADATA
        .iter()
        .find(|(name, _)| *name == "HELFLAG_OPTICAL_PARAMS")
        .map(|(_, value)| *value)
        .ok_or_else(|| {
            pyo3::exceptions::PyRuntimeError::new_err("native heliacal optical metadata is absent")
        })?;
    let request = policy::prepare(
        RawHeliacalArguments {
            operation,
            day,
            name,
            body,
            event,
            observation,
            flags,
        },
        is_swiss,
        optical,
    )
    .map_err(public_error)?;
    match read(&owner, &request)? {
        Response::Visibility(a, b, c) => (a, b, c).into_pyobject(py),
        Response::Phenomena(words) => PyTuple::new(py, words),
    }
}

/// Invoke the existing typed convenience service and project its small record.
pub(crate) fn next<'py>(
    py: Python<'py>,
    handle: &EphemerisHandle,
    day: f64,
    name: String,
    event: i32,
    conditions: HeliacalConditions<Option<Parameters>, Option<Parameters>>,
) -> PyResult<Option<Bound<'py, PyDict>>> {
    let request = policy::convenience(
        day,
        name,
        event,
        HeliacalConditions {
            site: conditions.site,
            atmosphere: conditions
                .atmosphere
                .as_ref()
                .map_or(policy::Parameters::Defaults, Parameters::borrowed),
            viewer: conditions
                .viewer
                .as_ref()
                .map_or(policy::Parameters::Defaults, Parameters::borrowed),
        },
    )
    .map_err(|error| crate::errors::native_error(error, &[]))?;
    let owner = handle.facade_owner(py)?;
    let result = crate::session::facade_next_heliacal(&owner, &request)?
        .map_err(|error| crate::errors::native_error(error, &[]))?;
    let Some(day) = result else {
        return Ok(None);
    };
    let out = PyDict::new(py);
    out.set_item("julian_day", day)?;
    out.set_item("event", policy::event_label(request.event))?;
    Ok(Some(out))
}
