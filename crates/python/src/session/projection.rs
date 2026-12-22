//! Project completed native results to Python values without recalculation.
//!
//! Tuple slots, returned flags, source labels and units are transported intact.
//! These helpers acquire no backend guard; callers retain responsibility for
//! owner borrowing and callback boundaries during Python allocation.

use super::{NativeEventTimes, NativePositionWords};
use kerykeion_core::backend::EphemerisSource;
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyString, PyTuple};
use pythonize::pythonize;

/// Copy all twenty physical-phenomena words into the source Python tuple.
///
/// Native order and units (degrees, illuminated fraction, visual magnitude and
/// native padding) remain unchanged, including NaNs and degenerate sentinels.
/// This transport performs no calculation or validation; allocation errors
/// propagate, while native model/domain errors occur before tuple construction.
pub(crate) fn native_phenomena_tuple(
    py: Python<'_>,
    values: [f64; 20],
) -> PyResult<Bound<'_, PyTuple>> {
    PyTuple::new(py, values)
}

/// A six-word native position followed by its actual returned flag word.
pub(crate) type NativePositionTuple = (NativePositionWords, i32);

/// Copy the six native position words and actual flags without changing units.
pub(crate) fn native_position_tuple((values, flags): ([f64; 6], i32)) -> NativePositionTuple {
    let [a, b, c, d, e, f] = values;
    ((a, b, c, d, e, f), flags)
}

/// Native six-word star place, actual catalog name and returned flag word.
pub(crate) type NativeStarTuple = (NativePositionWords, String, i32);

/// Copy a raw native star result without changing flags, name, units or rates.
///
/// Angular/Cartesian slots and per-day rates follow the adapter's raw flags.
/// There is no dictionary reconstruction or validation; calculation failures
/// precede this pure tuple transport.
pub(crate) fn native_star_tuple((values, name, flags): ([f64; 6], String, i32)) -> NativeStarTuple {
    let [a, b, c, d, e, f] = values;
    ((a, b, c, d, e, f), name, flags)
}

/// Four native six-word node/apse results, preserving all units and ordering.
pub(crate) type NativeNodesTuple = (
    NativePositionWords,
    NativePositionWords,
    NativePositionWords,
    NativePositionWords,
);

/// Transport ascending/descending node and peri/apoapsis without calculation.
///
/// Each native array keeps position then rate order, including zero/NaN
/// sentinels. Angular/radial/Cartesian units follow the adapter's flags. No
/// validation or field reconstruction occurs; native errors precede transport.
pub(crate) fn native_nodes_tuple(values: [[f64; 6]; 4]) -> NativeNodesTuple {
    let words = |[a, b, c, d, e, f]: [f64; 6]| (a, b, c, d, e, f);
    (
        words(values[0]),
        words(values[1]),
        words(values[2]),
        words(values[3]),
    )
}

/// Actual native event status followed by ten UT-day words in source order.
pub(crate) type NativeEventTuple = (i32, NativeEventTimes);

/// Local native status, ten UT times and twenty circumstances in source order.
pub(crate) type NativeLocalEventTuple<'py> = (i32, NativeEventTimes, Bound<'py, PyTuple>);

/// Native solar/occultation flags, ten geography words and twenty attributes.
pub(crate) type NativeOccultWhereTuple<'py> = (i32, Bound<'py, PyTuple>, Bound<'py, PyTuple>);

/// Copy fixed-instant native geography/circumstances without calculating fields.
///
/// Geographic words retain east/north degrees and native reserved zeros; local
/// attributes retain fractions/ratio, km width, degree angles and native tails.
/// Quiet status0 remains data with actual geography/circumstances. Native errors
/// precede this transport; tuple allocation failures propagate without a retry.
pub(crate) fn native_occult_where_tuple(
    py: Python<'_>,
    (status, geopos, attributes): (i32, [f64; 10], [f64; 20]),
) -> PyResult<NativeOccultWhereTuple<'_>> {
    Ok((
        status,
        PyTuple::new(py, geopos)?,
        PyTuple::new(py, attributes)?,
    ))
}

/// Transport a complete local event without changing native output or units.
///
/// Times retain UT days/zero/continuation; attributes retain family-specific
/// fractions/magnitudes, shadow width km, degree angles and native Saros/reserved
/// words. Native domain/search errors precede Python tuple allocation.
pub(crate) fn native_local_event_tuple(
    py: Python<'_>,
    (status, times, attributes): (i32, [f64; 10], [f64; 20]),
) -> PyResult<NativeLocalEventTuple<'_>> {
    let (status, times) = native_event_tuple((status, times));
    Ok((status, times, PyTuple::new(py, attributes)?))
}

/// Preserve every native UT-day event word and actual status without inference.
pub(crate) fn native_event_tuple((status, times): (i32, [f64; 10])) -> NativeEventTuple {
    let [a, b, c, d, e, f, g, h, i, j] = times;
    (status, (a, b, c, d, e, f, g, h, i, j))
}

/// Decode a raw Gauquelin/event body as an integer or unmodified star name.
///
/// String subclasses use the fixed-star channel; other values use integer
/// transport, preserving conversion errors. Zero on the name channel is an
/// unused native body slot, not a substituted celestial body. No lookup,
/// astronomy or name normalization occurs here; native catalogs own failures.
pub(crate) fn gauquelin_body(body: &Bound<'_, PyAny>) -> PyResult<(i32, Option<String>)> {
    if body.is_instance_of::<PyString>() {
        Ok((0, Some(body.extract()?)))
    } else {
        Ok((body.extract()?, None))
    }
}

/// Neutral source label for the private identity record, including refusals.
pub(crate) fn source_label(source: EphemerisSource) -> &'static str {
    match source {
        EphemerisSource::Analytical => "analytical",
        EphemerisSource::SwissFiles => "swiss_files",
        EphemerisSource::Jpl => "jpl",
        EphemerisSource::Leb => "leb",
        EphemerisSource::Spk => "spk",
        EphemerisSource::Other => "other",
    }
}

/// Project an already queried backend identity without repeating the service.
pub(crate) fn identity_model<'py>(
    py: Python<'py>,
    identity: kerykeion_core::backend::DataIdentity,
) -> PyResult<Bound<'py, PyDict>> {
    let fields = PyDict::new(py);
    fields.set_item("engine", identity.engine.as_str())?;
    fields.set_item("source", source_label(identity.source))?;
    fields.set_item("data_path", identity.data_path)?;
    fields.set_item("source_is_requested", identity.source_is_requested)?;
    fields.set_item("requested_source", source_label(identity.requested_source))?;
    fields.set_item("requested_data_path", identity.requested_data_path)?;
    Ok(fields)
}

/// Project a completed typed ring after every native borrow has ended.
/// Cusps and angles retain degrees; speeds retain degrees per day.
pub(crate) fn house_ring_model(
    py: Python<'_>,
    ring: kerykeion_core::backend::HouseRing,
) -> PyResult<Bound<'_, PyDict>> {
    let out = PyDict::new(py);
    out.set_item("cusps", ring.cusps.to_vec())?;
    out.set_item("cusp_speeds", ring.cusp_speeds.to_vec())?;
    out.set_item("ascendant", ring.ascendant)?;
    out.set_item("medium_coeli", ring.medium_coeli)?;
    out.set_item("ascendant_speed", ring.ascendant_speed)?;
    out.set_item("medium_coeli_speed", ring.medium_coeli_speed)?;
    out.set_item("vertex", ring.vertex)?;
    let angles = PyDict::new(py);
    for (name, house) in &ring.angle_houses {
        angles.set_item(name, house.number())?;
    }
    out.set_item("angle_houses", angles)?;
    let groups: Vec<Vec<u8>> = ring.coincident_cusps.clone();
    out.set_item("coincident_cusps", groups)?;
    out.set_item(
        "effective_house_system",
        ring.effective_system.code().to_string(),
    )?;
    out.set_item(
        "effective_house_system_name",
        ring.effective_system_name.clone(),
    )?;
    out.set_item("source", source_label(ring.source))?;
    out.set_item("source_is_requested", ring.source_is_requested)?;
    match &ring.polar_fallback {
        Some(fallback) => out.set_item("polar_fallback", pythonize(py, fallback)?)?,
        None => out.set_item("polar_fallback", py.None())?,
    }
    Ok(out)
}

/// Project a typed star result without another validation or native read.
/// Angles remain degrees, speed degrees/day and magnitude the native value.
pub(crate) fn star_position_dict<'py>(
    py: Python<'py>,
    star: kerykeion_core::backend::StarPosition,
) -> PyResult<Bound<'py, PyDict>> {
    let out = PyDict::new(py);
    out.set_item("name", star.name)?;
    out.set_item("longitude", star.longitude)?;
    out.set_item("latitude", star.latitude)?;
    out.set_item("speed", star.speed)?;
    out.set_item("declination", star.declination)?;
    out.set_item("magnitude", star.magnitude)?;
    out.set_item("source", source_label(star.source))?;
    out.set_item("precision_class", star.precision_class.as_str().to_owned())?;
    out.set_item("source_is_requested", star.source_is_requested)?;
    Ok(out)
}
