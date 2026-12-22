//! Complete visibility transport on the existing selected native owner.
use crate::{
    convert::ephe::EphemerisHandle,
    ephe_calendar::rotation::swiss_words,
    ephe_calendar::{arguments::lib_operand, rotation::operands},
    ephe_horizon_typed::Body,
};
use kerykeion_core::backend::{events::heliacal::RawHeliacalWords, stars as policy};
use pyo3::{
    prelude::*,
    types::{PyDict, PyTuple},
};

pub(crate) fn visibility_call<'py>(
    py: Python<'py>,
    handle: &EphemerisHandle,
    args: &Bound<'py, PyTuple>,
    kwargs: Option<&Bound<'py, PyDict>>,
) -> PyResult<Bound<'py, PyTuple>> {
    const NAME: &str = "vis_limit_mag";
    let [day, site, atmosphere, observer, object, flags] = operands(
        args,
        kwargs,
        ["tjdut", "geopos", "atmo", "observer", "objname", "flags"],
        NAME,
        true,
        5,
    )?;
    let day = day.expect("required day");
    let site = site.expect("required site");
    let atmosphere = atmosphere.expect("required atmosphere");
    let observer = observer.expect("required observer");
    let object = object.expect("required object");
    let day = lib_operand(&day, "tjdut")?;
    if handle.facade_is_leb() {
        let site: Vec<f64> = lib_operand(&site, "geopos")?;
        let atmosphere: Vec<f64> = lib_operand(&atmosphere, "atmo")?;
        let observer: Vec<f64> = lib_operand(&observer, "observer")?;
        let object = Body {
            id: 0,
            star: Some(lib_operand(&object, "objname")?),
        };
        let flags = flags
            .as_ref()
            .map(|value| lib_operand(value, "flags"))
            .transpose()?
            .unwrap_or(2);
        visibility(
            py,
            handle,
            day,
            RawHeliacalWords {
                site: &site,
                atmosphere: &atmosphere,
                observer: &observer,
            },
            object,
            flags,
        )
    } else {
        let object = lib_operand(&object, "objname")?;
        let flags = flags
            .as_ref()
            .map(|value| lib_operand(value, "flags"))
            .transpose()?
            .unwrap_or(2);
        let site = swiss_words::<3>(&site, NAME, "geopos")?;
        let atmosphere = swiss_words::<4>(&atmosphere, NAME, "atmo")?;
        let observer = swiss_words::<6>(&observer, NAME, "observer")?;
        visibility(
            py,
            handle,
            day,
            RawHeliacalWords {
                site: &site,
                atmosphere: &atmosphere,
                observer: &observer,
            },
            object,
            flags,
        )
    }
}

/// Convert the declared arguments once and transport the complete native result.
/// Native borrows end before exception or public tuple construction.
fn visibility<'py>(
    py: Python<'py>,
    handle: &EphemerisHandle,
    day: f64,
    observation: RawHeliacalWords<'_>,
    object: Body,
    flags: i32,
) -> PyResult<Bound<'py, PyTuple>> {
    let (name, body) = match object.star {
        Some(name) => (name, None),
        None => (object.id.to_string(), Some(object.id)),
    };
    let request = policy::prepare_visibility(day, name, body, observation, flags, 512).map_err(
        |message| {
            let message = if handle.facade_is_leb() {
                format!("vis_limit_mag: {message}")
            } else {
                message
            };
            crate::convert::ephe::public_error(py, "Error", message)
        },
    )?;
    let owner = handle.facade_owner(py)?;

    let (status, words) = crate::session::facade_visibility_limit(&owner, &request)?;
    (status, PyTuple::new(py, words)?).into_pyobject(py)
}
