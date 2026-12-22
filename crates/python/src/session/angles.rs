//! Admit angle/coordinate scalars once and dispatch explicit native utilities.
//!
//! These helpers acquire no session or resources. Native engines retain their
//! own wrapping, rounding, flags and error semantics; no fallback is selected.

use crate::errors::native_error;
use kerykeion_core::backend::libephemeris::LibEphemerisBackend;
use kerykeion_core::foundation::systems::SiderealMode;
use pyo3::prelude::*;

/// Read a native radian midpoint from the two original angles.
/// The selected SDK owns the shorter arc and final normalization.
pub(crate) fn radian_midpoint(x: f64, y: f64, engine: &str) -> PyResult<f64> {
    match engine {
        "leb" => Ok(LibEphemerisBackend::radian_midpoint(x, y)),

        _ => Err(native_error(
            kerykeion_core::foundation::error::KerykeionError::InvalidConfiguration(
                "radian midpoint requires an available explicit engine".into(),
            ),
            &[],
        )),
    }
}

/// Read a native degree midpoint from the two original angles.
/// The selected SDK owns the shorter arc and final normalization.
pub(crate) fn degree_midpoint(x1: f64, x2: f64, engine: &str) -> PyResult<f64> {
    match engine {
        "leb" => Ok(LibEphemerisBackend::degree_midpoint(x1, x2)),

        _ => Err(native_error(
            kerykeion_core::foundation::error::KerykeionError::InvalidConfiguration(
                "degree midpoint requires an available explicit engine".into(),
            ),
            &[],
        )),
    }
}

/// Normalize degrees with the admitted engine, preserving its zero sign.
pub(crate) fn normalize_degrees(x: f64, engine: &str) -> PyResult<f64> {
    match engine {
        "leb" => Ok(LibEphemerisBackend::normalize_degrees(x)),

        _ => Err(native_error(
            kerykeion_core::foundation::error::KerykeionError::InvalidConfiguration(
                "degree normalization requires an available explicit native Swiss engine".into(),
            ),
            &[],
        )),
    }
}

/// Read the selected engine's positive degree difference without an owner.
pub(crate) fn positive_degree_difference(p1: f64, p2: f64, engine: &str) -> PyResult<f64> {
    match engine {
        "leb" => Ok(LibEphemerisBackend::positive_degree_difference(p1, p2)),

        _ => Err(native_error(
            kerykeion_core::foundation::error::KerykeionError::InvalidConfiguration(
                "positive degree difference requires an available explicit engine".into(),
            ),
            &[],
        )),
    }
}

/// Read native signed p1-minus-p2 degrees, retaining half-turn/NaN/zero behavior.
pub(crate) fn signed_degree_difference(p1: f64, p2: f64, engine: &str) -> PyResult<f64> {
    match engine {
        "leb" => Ok(LibEphemerisBackend::signed_degree_difference(p1, p2)),

        _ => Err(native_error(
            kerykeion_core::foundation::error::KerykeionError::InvalidConfiguration(
                "signed degree difference requires an available explicit engine".into(),
            ),
            &[],
        )),
    }
}

/// Read native signed p1-minus-p2 radians without a clock or configuration read.
pub(crate) fn signed_radian_difference(p1: f64, p2: f64, engine: &str) -> PyResult<f64> {
    match engine {
        "leb" => Ok(LibEphemerisBackend::signed_radian_difference(p1, p2)),

        _ => Err(native_error(
            kerykeion_core::foundation::error::KerykeionError::InvalidConfiguration(
                "signed radian difference requires an available explicit engine".into(),
            ),
            &[],
        )),
    }
}

/// Normalize radians with the selected native helper, retaining NaN/zero rules.
pub(crate) fn normalize_radians(x: f64, engine: &str) -> PyResult<f64> {
    match engine {
        "leb" => Ok(LibEphemerisBackend::normalize_radians(x)),

        _ => Err(native_error(
            kerykeion_core::foundation::error::KerykeionError::InvalidConfiguration(
                "radian normalization requires an available explicit engine".into(),
            ),
            &[],
        )),
    }
}

/// Return the selected SDK's five degree components or its input error.
pub(crate) fn split_degrees(
    handle: &crate::convert::ephe::EphemerisHandle,
    degree: f64,
    roundflag: i32,
) -> PyResult<(i64, i64, i64, f64, i64)> {
    let result = if handle.facade_is_leb() {
        LibEphemerisBackend::split_degrees(degree, roundflag)
    } else {
        {
            Err(
                kerykeion_core::foundation::error::KerykeionError::InvalidConfiguration(
                    "degree splitting requires an available explicit engine".into(),
                ),
            )
        }
    };
    result.map_err(|error| native_error(error, &[]))
}

/// Convert the C facade's signed integer, preserving index callback failures.
pub(crate) fn c_int(value: &Bound<'_, PyAny>) -> PyResult<i32> {
    let number = value.extract::<i64>()?;
    i32::try_from(number).map_err(|_| {
        pyo3::exceptions::PyOverflowError::new_err(if number < 0 {
            "signed integer is less than minimum"
        } else {
            "signed integer is greater than maximum"
        })
    })
}

/// Extract the first N coordinate words once, in their declared order.
/// Extra sequence items do not participate. Fewer than N words return a clear
/// value error; ordinary length/index/float-conversion errors propagate.
/// No units are converted and no backend is acquired here.
fn coordinate_sequence_words<const N: usize>(
    coord: &Bound<'_, PyAny>,
    operation: &str,
    argument: &str,
) -> PyResult<[f64; N]> {
    if coord.len()? < N {
        return Err(pyo3::exceptions::PyValueError::new_err(format!(
            "{operation}: {argument} requires at least {N} coordinate words"
        )));
    }
    let mut values = [0.0; N];
    for (index, value) in values.iter_mut().enumerate() {
        *value = coord.get_item(index)?.extract()?;
    }
    Ok(values)
}

/// Observer east/north degrees/metres and celestial degrees/caller-unit distance.
type HorizonSequenceWords = ((f64, f64, f64), (f64, f64, f64));

/// Admit geopos before xin, retaining the first three words and original errors.
/// No horizon geometry, clock or observer is acquired; extra words are inert.
#[pyfunction]
#[pyo3(signature = (*, geopos, xin))]
pub(crate) fn azalt_sequences(
    geopos: &Bound<'_, PyAny>,
    xin: &Bound<'_, PyAny>,
) -> PyResult<HorizonSequenceWords> {
    let geo = coordinate_sequence_words::<3>(geopos, "azalt", "geopos")?;
    let coord = coordinate_sequence_words::<3>(xin, "azalt", "xin")?;
    Ok(((geo[0], geo[1], geo[2]), (coord[0], coord[1], coord[2])))
}

/// Admit Gauquelin observer east/north degrees and metre height, without geometry.
#[pyfunction]
#[pyo3(signature = (*, geopos))]
pub(crate) fn gauquelin_sequence(geopos: &Bound<'_, PyAny>) -> PyResult<(f64, f64, f64)> {
    let values = coordinate_sequence_words::<3>(geopos, "gauquelin_sector", "geopos")?;
    Ok((values[0], values[1], values[2]))
}

/// Admit rise/transit observer east/north degrees and metre height before search.
#[pyfunction]
#[pyo3(signature = (*, geopos))]
pub(crate) fn rise_sequence(geopos: &Bound<'_, PyAny>) -> PyResult<(f64, f64, f64)> {
    let values = coordinate_sequence_words::<3>(geopos, "rise_trans", "geopos")?;
    Ok((values[0], values[1], values[2]))
}

/// Admit local-solar observer east/north degrees and metre height before search.
#[pyfunction]
#[pyo3(signature = (*, geopos))]
pub(crate) fn solar_local_sequence(geopos: &Bound<'_, PyAny>) -> PyResult<(f64, f64, f64)> {
    let values = coordinate_sequence_words::<3>(geopos, "sol_eclipse_when_loc", "geopos")?;
    Ok((values[0], values[1], values[2]))
}

/// Admit local-lunar observer east/north degrees and metre height before search.
#[pyfunction]
#[pyo3(signature = (*, geopos))]
pub(crate) fn lunar_local_sequence(geopos: &Bound<'_, PyAny>) -> PyResult<(f64, f64, f64)> {
    let values = coordinate_sequence_words::<3>(geopos, "lun_eclipse_when_loc", "geopos")?;
    Ok((values[0], values[1], values[2]))
}

/// Admit lunar-circumstance observer east/north degrees and metre height.
#[pyfunction]
#[pyo3(signature = (*, geopos))]
pub(crate) fn lunar_how_sequence(geopos: &Bound<'_, PyAny>) -> PyResult<(f64, f64, f64)> {
    let values = coordinate_sequence_words::<3>(geopos, "lun_eclipse_how", "geopos")?;
    Ok((values[0], values[1], values[2]))
}

/// Admit local-occultation observer east/north degrees and metre height.
#[pyfunction]
#[pyo3(signature = (*, geopos))]
pub(crate) fn occult_local_sequence(geopos: &Bound<'_, PyAny>) -> PyResult<(f64, f64, f64)> {
    let values = coordinate_sequence_words::<3>(geopos, "lun_occult_when_loc", "geopos")?;
    Ok((values[0], values[1], values[2]))
}

/// Admit solar-circumstance observer east/north degrees and metre height.
#[pyfunction]
#[pyo3(signature = (*, geopos))]
pub(crate) fn solar_how_sequence(geopos: &Bound<'_, PyAny>) -> PyResult<(f64, f64, f64)> {
    let values = coordinate_sequence_words::<3>(geopos, "sol_eclipse_how", "geopos")?;
    Ok((values[0], values[1], values[2]))
}

/// Return the full coordinate rotation in degrees and caller-unit distance.
/// Positive obliquity maps equatorial to ecliptic; missing native support fails.
pub(crate) fn rotate_coordinates_full(
    longitude: f64,
    latitude: f64,
    distance: f64,
    eps: f64,
) -> PyResult<(f64, f64, f64)> {
    let result: kerykeion_core::foundation::error::Result<[f64; 3]> = {
        let _ = (longitude, latitude, distance, eps);
        Err(
            kerykeion_core::foundation::error::KerykeionError::InvalidConfiguration(
                "full coordinate rotation is unavailable for this engine".into(),
            ),
        )
    };
    let values = result.map_err(|error| native_error(error, &[]))?;
    Ok((values[0], values[1], values[2]))
}

/// Rotate coordinates and rates in degrees, caller-unit distance and
/// corresponding per-day rates. Return all six native words without substitutes.
pub(crate) fn rotate_coordinates_with_rates_full(
    longitude: f64,
    latitude: f64,
    distance: f64,
    longitude_speed: f64,
    latitude_speed: f64,
    distance_speed: f64,
    eps: f64,
) -> PyResult<(f64, f64, f64, f64, f64, f64)> {
    let result: kerykeion_core::foundation::error::Result<[f64; 6]> = {
        let _ = (
            longitude,
            latitude,
            distance,
            longitude_speed,
            latitude_speed,
            distance_speed,
            eps,
        );
        Err(
            kerykeion_core::foundation::error::KerykeionError::InvalidConfiguration(
                "full coordinate/rate rotation is unavailable for this engine".into(),
            ),
        )
    };
    let values = result.map_err(|error| native_error(error, &[]))?;
    Ok((
        values[0], values[1], values[2], values[3], values[4], values[5],
    ))
}

/// Parse a canonical sidereal mode, retaining USER Julian Day and degree offset.
/// Adapter validation and astronomy occur later; unknown vocabulary fails here.
pub(crate) fn ayanamsa_mode_params(
    sidereal_mode: &str,
    custom_ayanamsa_t0: Option<f64>,
    custom_ayanamsa_ayan_t0: Option<f64>,
) -> PyResult<kerykeion_core::backend::SiderealModeWithParams> {
    Ok(kerykeion_core::backend::SiderealModeWithParams {
        mode: SiderealMode::parse(sidereal_mode).map_err(|error| native_error(error, &[]))?,
        custom_t0: custom_ayanamsa_t0,
        custom_ayan_t0: custom_ayanamsa_ayan_t0,
    })
}
