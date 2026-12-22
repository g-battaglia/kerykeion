//! Typed public numerical utilities over the shared Core kernels.
//!
//! Inputs are extracted once. No Python arithmetic, table initialization,
//! private namespace, compiled callable or host-object policy participates.

use kerykeion_core::foundation::utilities::DegreeInput;
use kerykeion_core::{
    KerykeionError,
    foundation::{angles, utilities},
};
use pyo3::exceptions::{PyKeyError, PyTypeError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::{PyBool, PyDict, PyFloat, PyInt, PyList};

mod css_utilities;
mod utility_ingress;

/// Convert the declared ordinary integer/float domain once.
fn degree(value: &Bound<'_, PyAny>) -> PyResult<DegreeInput> {
    if value.is_instance_of::<PyBool>() {
        Ok(DegreeInput::Boolean(value.extract()?))
    } else if value.is_instance_of::<PyInt>() {
        Ok(DegreeInput::Integer(value.extract()?))
    } else if value.is_instance_of::<PyFloat>() {
        Ok(DegreeInput::Float(value.extract()?))
    } else {
        Err(PyTypeError::new_err("degree must be an integer or float"))
    }
}

/// Convert the declared integer domain, including ordinary Boolean integers.
fn integer(value: &Bound<'_, PyAny>) -> PyResult<DegreeInput> {
    if value.is_instance_of::<PyInt>() {
        degree(value)
    } else {
        Err(PyTypeError::new_err("value must be an integer"))
    }
}

/// Keep native application error text while selecting this utility's ValueError.
fn value_error(error: KerykeionError) -> PyErr {
    let message = match error {
        KerykeionError::InvalidConfiguration(message)
        | KerykeionError::BackendFailure(message)
        | KerykeionError::ApplicationError(message) => message,
        other => other.to_string(),
    };
    PyValueError::new_err(message)
}

/// Admit the twelve named house coordinates without padding or fabrication.
fn house_cusps(values: Vec<f64>) -> PyResult<[f64; 12]> {
    values
        .get(..12)
        .and_then(|values| values.try_into().ok())
        .ok_or_else(|| {
            PyValueError::new_err("house cusp collection must contain at least twelve values")
        })
}

/// Normalize degrees with the shared point-safe positive-modulo kernel.
#[pyfunction]
#[pyo3(signature = (*, angle))]
pub(super) fn utility_normalize_degree(angle: &Bound<'_, PyAny>) -> PyResult<f64> {
    Ok(angles::normalize_degree(degree(angle)?.real()))
}

/// Wrap an ordinary angle to the signed range [-180,180).
#[pyfunction]
#[pyo3(signature = (*, angle))]
pub(super) fn utility_wrap_180(angle: &Bound<'_, PyAny>) -> PyResult<f64> {
    Ok(utilities::wrap_180(degree(angle)?.real()))
}

/// Normalize longitude while preserving the public in-range scalar result.
#[pyfunction]
#[pyo3(signature = (*, longitude))]
pub(super) fn utility_normalize_longitude<'py>(
    longitude: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let value = degree(longitude)?.real();
    let normalized = angles::normalize_longitude(value);
    if normalized.to_bits() == value.to_bits() {
        Ok(longitude.clone())
    } else {
        Ok(normalized.into_pyobject(longitude.py())?.into_any())
    }
}

/// Shortest degree separation with exact integral subtraction where applicable.
#[pyfunction]
#[pyo3(signature = (*, first, second))]
pub(super) fn utility_angular_separation(
    first: &Bound<'_, PyAny>,
    second: &Bound<'_, PyAny>,
) -> PyResult<f64> {
    Ok(utilities::angular_separation_inputs(
        degree(first)?,
        degree(second)?,
    ))
}

/// Circular mean using the sole typed native trigonometric kernel.
#[pyfunction]
#[pyo3(signature = (*, first, second))]
pub(super) fn utility_circular_mean(
    first: &Bound<'_, PyAny>,
    second: &Bound<'_, PyAny>,
) -> PyResult<f64> {
    Ok(utilities::circular_mean(
        degree(first)?.real(),
        degree(second)?.real(),
    ))
}

/// Stable circular ordering reconstructed from Core's original input indices.
#[pyfunction]
#[pyo3(signature = (*, degrees))]
pub(super) fn utility_circular_sort<'py>(
    degrees: &Bound<'py, PyList>,
) -> PyResult<Bound<'py, PyList>> {
    let mut values = Vec::with_capacity(degrees.len());
    for value in degrees.iter() {
        if !value.is_instance_of::<PyInt>() && !value.is_instance_of::<PyFloat>() {
            return Err(PyValueError::new_err(format!(
                "All elements must be numeric, found: {} of type {}",
                value.str()?,
                value.get_type().name()?
            )));
        }
        values.push(degree(&value)?);
    }
    let indices = utilities::circular_sort_inputs(&values).map_err(value_error)?;
    let items = indices
        .into_iter()
        .map(|index| degrees.get_item(index))
        .collect::<PyResult<Vec<_>>>()?;
    PyList::new(degrees.py(), items)
}

/// Canonical zodiac spelling and the existing public invalid-name diagnostic.
#[pyfunction]
#[pyo3(signature = (*, value))]
fn utility_normalize_zodiac_type(value: &str) -> PyResult<&'static str> {
    kerykeion_core::subjects::subject::birth_zodiac_name(value)
        .map(|value| value.as_str())
        .map_err(value_error)
}

/// Project directly calculable body identifiers in calculation order.
#[pyfunction]
fn utility_standard_planets(py: Python<'_>) -> PyResult<Bound<'_, PyDict>> {
    use kerykeion_core::configuration::settings::STANDARD_PLANETS_ORDERED;
    let standard = PyDict::new(py);
    for (point, number) in STANDARD_PLANETS_ORDERED {
        standard.set_item(point.as_str(), number)?;
    }
    Ok(standard)
}

/// Project all supported native and synthetic point identifiers in order.
#[pyfunction]
fn utility_point_number_map(py: Python<'_>) -> PyResult<Bound<'_, PyDict>> {
    let complete = PyDict::new(py);
    for (name, number) in utilities::point_number_entries() {
        complete.set_item(name, number)?;
    }
    Ok(complete)
}

/// Resolve a built-in identifier and retain the public missing-key cause.
#[pyfunction]
#[pyo3(signature = (*, name))]
fn utility_get_number_from_name(py: Python<'_>, name: &str) -> PyResult<i32> {
    utilities::get_number_from_name(name).map_err(|_| {
        let cause = PyKeyError::new_err(name.to_owned());
        let message = format!("Error in getting number from name! Name: {name}");
        let result = crate::canonical::application_error(py, &message, Some(cause.clone_ref(py)));
        result.set_context(py, Some(cause));
        result
    })
}

/// House-name conversion through the closed native declaration.
#[pyfunction]
#[pyo3(signature = (*, house_number))]
fn utility_get_house_name(house_number: &Bound<'_, PyAny>) -> PyResult<&'static str> {
    utilities::house_name_input(integer(house_number)?)
        .map(|house| house.as_str())
        .map_err(value_error)
}

/// House-number conversion through the same native declaration.
#[pyfunction]
#[pyo3(signature = (*, house_name))]
fn utility_get_house_number(house_name: &str) -> PyResult<u8> {
    utilities::house_number_from_name(house_name).map_err(value_error)
}

/// Validate latitude once and retain the unchanged public scalar result.
#[pyfunction]
#[pyo3(signature = (*, latitude))]
fn utility_validate_latitude<'py>(latitude: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
    utilities::validate_coordinate_input(degree(latitude)?, true)
        .map_err(|error| crate::convert::core_error(latitude.py(), error))?;
    Ok(latitude.clone())
}

/// Validate longitude once and retain the unchanged public scalar result.
#[pyfunction]
#[pyo3(signature = (*, longitude))]
fn utility_validate_longitude<'py>(longitude: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
    utilities::validate_coordinate_input(degree(longitude)?, false)
        .map_err(|error| crate::convert::core_error(longitude.py(), error))?;
    Ok(longitude.clone())
}

/// Apply the native cap and project its exact public logging record.
#[pyfunction]
#[pyo3(signature = (*, latitude))]
fn utility_check_and_adjust_polar_latitude<'py>(
    latitude: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let py = latitude.py();
    let input = degree(latitude)?;
    let (value, message) = utilities::polar_latitude_input(input)
        .map_err(|error| crate::convert::core_error(py, error))?;
    if let Some(message) = message {
        crate::diagnostics::python_logger(py, "kerykeion.utilities")?
            .call_method1("info", (message,))?;
        Ok(value.into_pyobject(py)?.into_any())
    } else {
        Ok(latitude.clone())
    }
}

/// Glyph for a declared lunation day through the shared phase table.
#[pyfunction]
#[pyo3(signature = (*, phase))]
fn utility_get_moon_emoji_from_phase_int(
    py: Python<'_>,
    phase: &Bound<'_, PyAny>,
) -> PyResult<&'static str> {
    let phase = utilities::phase_day_input(integer(phase)?)
        .map_err(|error| crate::convert::core_error(py, error))?;
    utilities::moon_emoji_from_phase_day(phase)
        .map(|value| value.as_str())
        .map_err(|error| crate::convert::core_error(py, error))
}

/// Name for a declared lunation day through the shared phase table.
#[pyfunction]
#[pyo3(signature = (*, phase))]
fn utility_get_moon_phase_name_from_phase_int(
    py: Python<'_>,
    phase: &Bound<'_, PyAny>,
) -> PyResult<&'static str> {
    let phase = utilities::phase_day_input(integer(phase)?)
        .map_err(|error| crate::convert::core_error(py, error))?;
    utilities::moon_phase_name_from_phase_day(phase)
        .map(|value| value.as_str())
        .map_err(|error| crate::convert::core_error(py, error))
}

/// Event-centred name/glyph windows from the sole native lunar kernel.
#[pyfunction]
#[pyo3(signature = (*, degrees))]
fn utility_lunar_phase_name_from_degrees(degrees: f64) -> (&'static str, &'static str) {
    let (name, emoji) = angles::lunar_phase_name_from_degrees(degrees);
    (name.as_str(), emoji.as_str())
}

/// Nearest major phase, retaining the native table's stable tie priority.
#[pyfunction]
#[pyo3(signature = (*, degrees))]
fn utility_lunar_major_phase_from_degrees(degrees: f64) -> &'static str {
    angles::lunar_major_phase_from_degrees(degrees).as_str()
}

/// Waxing/waning from the shared native half-circle classification.
#[pyfunction]
#[pyo3(signature = (*, degrees))]
fn utility_lunar_stage_from_degrees(degrees: f64) -> &'static str {
    match angles::lunar_stage_from_degrees(degrees) {
        kerykeion_core::foundation::points::LunarPhaseStage::Waxing => "waxing",
        kerykeion_core::foundation::points::LunarPhaseStage::Waning => "waning",
    }
}

#[derive(pyo3::FromPyObject)]
#[pyo3(from_item_all)]
struct UtilityGetKerykeionPointFromDegreeRequest<'py> {
    degree: f64,
    name: pyo3::pybacked::PyBackedStr,
    point_type: pyo3::pybacked::PyBackedStr,
    speed: Bound<'py, PyAny>,
    declination: Bound<'py, PyAny>,
    magnitude: Bound<'py, PyAny>,
    ecliptic_latitude: Bound<'py, PyAny>,
}

/// Construct exactly the original supplied point fields after native geometry.
#[pyfunction(signature=(**request))]
fn utility_get_kerykeion_point_from_degree<'py>(
    py: Python<'py>,
    request: Option<&pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> PyResult<Bound<'py, PyAny>> {
    let UtilityGetKerykeionPointFromDegreeRequest {
        degree,
        name: bound_name,
        point_type: bound_point_type,
        speed: bound_speed,
        declination: bound_declination,
        magnitude: bound_magnitude,
        ecliptic_latitude: bound_ecliptic_latitude,
    } = crate::convert::request::extract_complete(
        py,
        request,
        &[
            "degree",
            "name",
            "point_type",
            "speed",
            "declination",
            "magnitude",
            "ecliptic_latitude",
        ],
    )?;
    let name = bound_name.as_str();
    let point_type = bound_point_type.as_str();
    let speed = &bound_speed;
    let declination = &bound_declination;
    let magnitude = &bound_magnitude;
    let ecliptic_latitude = &bound_ecliptic_latitude;
    // A caller-supplied longitude is a public input error, not an SDK failure.
    let geometry = angles::PointGeometry::from_longitude(degree).map_err(|error| match error {
        KerykeionError::BackendFailure(message) => {
            crate::canonical::application_error(py, &message, None)
        }
        other => crate::convert::core_error(py, other),
    })?;
    let zodiac = geometry.sign().zodiac_sign();
    let fields = PyDict::new(py);
    fields.set_item("name", name)?;
    fields.set_item("quality", pythonize::pythonize(py, &zodiac.quality)?)?;
    fields.set_item("element", pythonize::pythonize(py, &zodiac.element)?)?;
    fields.set_item("sign", zodiac.sign.code())?;
    fields.set_item("sign_num", zodiac.sign_num)?;
    fields.set_item("position", geometry.position())?;
    fields.set_item("abs_pos", geometry.longitude())?;
    fields.set_item("emoji", zodiac.emoji)?;
    fields.set_item("point_type", point_type)?;
    fields.set_item("speed", speed)?;
    fields.set_item("declination", declination)?;
    fields.set_item("magnitude", magnitude)?;
    fields.set_item("ecliptic_latitude", ecliptic_latitude)?;
    crate::convert::validate_fields(py, "KerykeionPointModel", fields.as_any())
}

/// Build the canonical lunar result once from the shared native summary.
#[pyfunction]
#[pyo3(signature = (*, moon, sun))]
fn utility_calculate_moon_phase<'py>(
    py: Python<'py>,
    moon: &Bound<'py, PyAny>,
    sun: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let (phase, separation) = utilities::moon_phase_inputs(degree(moon)?, degree(sun)?);
    let fields = PyDict::new(py);
    match separation {
        DegreeInput::Integer(value) => fields.set_item("degrees_between_s_m", value)?,
        DegreeInput::Float(value) => fields.set_item("degrees_between_s_m", value)?,
        DegreeInput::Boolean(value) => fields.set_item("degrees_between_s_m", value)?,
    }
    fields.set_item("moon_phase", phase.moon_phase)?;
    fields.set_item("moon_emoji", phase.moon_emoji.as_str())?;
    fields.set_item("moon_phase_name", phase.moon_phase_name.as_str())?;
    fields.set_item("major_phase", phase.major_phase.as_str())?;
    fields.set_item(
        "stage",
        match phase.stage {
            kerykeion_core::foundation::points::LunarPhaseStage::Waxing => "waxing",
            kerykeion_core::foundation::points::LunarPhaseStage::Waning => "waning",
        },
    )?;
    crate::convert::validate_fields(py, "LunarPhaseModel", fields.as_any())
}

/// Clockwise arc membership over converted ordinary scalar inputs.
#[pyfunction]
#[pyo3(signature = (*, start, end, candidate, allow_reflex))]
fn utility_is_point_between(
    start: &Bound<'_, PyAny>,
    end: &Bound<'_, PyAny>,
    candidate: &Bound<'_, PyAny>,
    allow_reflex: bool,
) -> PyResult<bool> {
    utilities::point_between_inputs(
        degree(start)?,
        degree(end)?,
        degree(candidate)?,
        allow_reflex,
    )
    .map_err(|error| crate::convert::core_error(start.py(), error))
}

/// Twelve native widths and reversal flags, as plain output lists.
#[pyfunction]
#[pyo3(signature = (*, cusps))]
fn utility_house_spans(cusps: Vec<f64>) -> PyResult<(Vec<f64>, Vec<bool>)> {
    let (spans, reversed) = angles::house_spans(&house_cusps(cusps)?);
    Ok((spans.to_vec(), reversed.to_vec()))
}

/// Angle-on-cusp decision using captured documented tolerance.
#[pyfunction]
#[pyo3(signature = (*, angle_degree, cusps, cusp_index, tolerance))]
fn utility_angle_is_its_cusp(
    angle_degree: f64,
    cusps: Vec<f64>,
    cusp_index: i64,
    tolerance: f64,
) -> PyResult<bool> {
    let index =
        kerykeion_core::foundation::utilities::checked_sequence_index(cusp_index, cusps.len())
            .map_err(value_error)?;
    Ok(angles::angle_is_its_cusp_with_tolerance(
        angle_degree,
        &cusps,
        index,
        tolerance,
    ))
}

/// Original insertion-ordered angle identities with public settings captured once.
#[pyfunction]
#[pyo3(signature = (*, cusps, ascendant, medium_coeli, indices, tolerance))]
fn utility_angle_house_identities<'py>(
    py: Python<'py>,
    cusps: Vec<f64>,
    ascendant: f64,
    medium_coeli: f64,
    indices: &Bound<'py, PyDict>,
    tolerance: f64,
) -> PyResult<Bound<'py, PyDict>> {
    let indices = indices
        .iter()
        .map(|(field, index)| {
            let name = field.extract::<String>()?;
            let field = match name.as_str() {
                "ascendant" => angles::AngleField::Ascendant,
                "descendant" => angles::AngleField::Descendant,
                "medium_coeli" => angles::AngleField::MediumCoeli,
                "imum_coeli" => angles::AngleField::ImumCoeli,
                _ => return Err(PyKeyError::new_err(name)),
            };
            Ok((field, index.extract::<usize>()?))
        })
        .collect::<PyResult<Vec<_>>>()?;
    let identities = angles::configured_angle_house_identities(
        &house_cusps(cusps)?,
        ascendant,
        medium_coeli,
        &indices,
        tolerance,
    )
    .map_err(value_error)?;
    let output = PyDict::new(py);
    for (field, house) in identities {
        output.set_item(field.key(), house.as_str())?;
    }
    Ok(output)
}

/// Native house-division admission with the captured public cusp tolerance.
#[pyfunction]
#[pyo3(signature = (*, cusps, tolerance))]
fn utility_cusps_are_a_house_division(cusps: Vec<f64>, tolerance: f64) -> PyResult<bool> {
    Ok(angles::cusps_are_a_house_division_with_tolerances(
        &house_cusps(cusps)?,
        kerykeion_core::configuration::settings::HOUSE_WINDING_TOLERANCE_DEGREES,
        tolerance,
    ))
}

/// Shared native union/find groups using the captured public cusp tolerance.
#[pyfunction]
#[pyo3(signature = (*, cusps, tolerance))]
fn utility_coincident_cusp_groups(cusps: Vec<f64>, tolerance: f64) -> Vec<Vec<usize>> {
    angles::coincident_longitude_groups_with_tolerance(&cusps, tolerance)
}

/// Native nearest/ring/shortest-arc house choice without Python policy callbacks.
#[pyfunction]
#[pyo3(signature = (*, planet_degree, cusps, tolerance))]
fn utility_get_planet_house(
    planet_degree: &Bound<'_, PyAny>,
    cusps: &Bound<'_, PyAny>,
    tolerance: f64,
) -> PyResult<&'static str> {
    let planet = degree(planet_degree)?;
    let cusps = cusps
        .try_iter()?
        .map(|value| degree(&value?))
        .collect::<PyResult<Vec<_>>>()?;
    utilities::planet_house_inputs(planet, &cusps, tolerance)
        .map(|house| house.as_str())
        .map_err(value_error)
}

/// Shared exact rounding/clamping owner for text below an exclusive cusp.
#[pyfunction]
#[pyo3(signature = (*, value, upper_bound, decimals))]
fn utility_format_degrees_below_bound(
    value: f64,
    upper_bound: f64,
    decimals: i64,
) -> PyResult<String> {
    let decimals = utilities::degree_precision(decimals).map_err(value_error)?;
    Ok(utilities::format_degrees_below_bound(
        value,
        upper_bound,
        decimals,
    ))
}

/// Shared absolute-degree formatter, retaining public precision failures.
#[pyfunction]
#[pyo3(signature = (*, value, decimals))]
pub(super) fn utility_format_absolute_degrees(value: f64, decimals: i64) -> PyResult<String> {
    let decimals = utilities::degree_precision(decimals).map_err(value_error)?;
    Ok(utilities::format_absolute_degrees(value, decimals))
}

/// Ordered mapping conversion around the sole typed largest-remainder owner.
#[pyfunction]
#[pyo3(signature = (*, values))]
fn utility_distribute_percentages_to_100<'py>(
    values: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyDict>> {
    use kerykeion_core::subjects::chart_data::{PercentageAllocation, PercentageWeight};
    let ordered = values
        .iter()
        .map(|(key, value)| {
            let weight = if value.is_instance_of::<PyInt>() {
                match value.extract::<i64>() {
                    Ok(integer) => PercentageWeight::integer(integer),
                    Err(_) => {
                        let py = value.py();
                        // SAFETY: value is a live Python integer. PyNumber_ToBase
                        // returns an owned hexadecimal string or a Python error.
                        let hexadecimal = unsafe {
                            Bound::<PyAny>::from_owned_ptr_or_err(
                                py,
                                pyo3::ffi::PyNumber_ToBase(value.as_ptr(), 16),
                            )?
                        };
                        let hexadecimal = hexadecimal.extract::<String>()?;
                        PercentageWeight::from_hexadecimal(&hexadecimal)
                            .map_err(|error| crate::convert::core_error(py, error))?
                    }
                }
            } else {
                PercentageWeight::Float(value.extract()?)
            };
            Ok((key.extract::<String>()?, weight))
        })
        .collect::<PyResult<Vec<_>>>()?;
    let (keys, weights): (Vec<_>, Vec<_>) = ordered.into_iter().unzip();
    let entries = keys
        .iter()
        .map(String::as_str)
        .zip(weights)
        .collect::<Vec<_>>();
    let py = values.py();
    let result = kerykeion_core::subjects::chart_data::distribute_wide_percentages_to_100(
        &entries,
        py.version_info().minor >= 14,
    )
    .map_err(|error| crate::convert::core_error(py, error))?;
    let output = PyDict::new(py);
    match result {
        PercentageAllocation::Narrow(result) => {
            for key in &keys {
                output.set_item(key, result[key])?;
            }
        }
        PercentageAllocation::Wide(result) => {
            for key in &keys {
                let decimal =
                    std::ffi::CString::new(result[key].as_str()).expect("decimal integer");
                // SAFETY: the decimal text is live and NUL-terminated. CPython
                // returns an owned integer or a null pointer with a Python error.
                let integer = unsafe {
                    Bound::<PyAny>::from_owned_ptr_or_err(
                        py,
                        pyo3::ffi::PyLong_FromString(decimal.as_ptr(), std::ptr::null_mut(), 10),
                    )?
                };
                output.set_item(key, integer)?;
            }
        }
    }
    Ok(output)
}

/// Register the private delegates without replacing canonical Python models.
pub(super) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    css_utilities::register(module)?;
    utility_ingress::register(module)?;
    module.add_function(wrap_pyfunction!(utility_normalize_degree, module)?)?;
    module.add_function(wrap_pyfunction!(utility_wrap_180, module)?)?;
    module.add_function(wrap_pyfunction!(utility_normalize_longitude, module)?)?;
    module.add_function(wrap_pyfunction!(utility_angular_separation, module)?)?;
    module.add_function(wrap_pyfunction!(utility_circular_mean, module)?)?;
    module.add_function(wrap_pyfunction!(utility_circular_sort, module)?)?;
    module.add_function(wrap_pyfunction!(utility_normalize_zodiac_type, module)?)?;
    module.add_function(wrap_pyfunction!(utility_standard_planets, module)?)?;
    module.add_function(wrap_pyfunction!(utility_point_number_map, module)?)?;
    module.add_function(wrap_pyfunction!(utility_get_number_from_name, module)?)?;
    module.add_function(wrap_pyfunction!(utility_get_house_name, module)?)?;
    module.add_function(wrap_pyfunction!(utility_get_house_number, module)?)?;
    module.add_function(wrap_pyfunction!(utility_validate_latitude, module)?)?;
    module.add_function(wrap_pyfunction!(utility_validate_longitude, module)?)?;
    module.add_function(wrap_pyfunction!(
        utility_check_and_adjust_polar_latitude,
        module
    )?)?;
    module.add_function(wrap_pyfunction!(
        utility_get_moon_emoji_from_phase_int,
        module
    )?)?;
    module.add_function(wrap_pyfunction!(
        utility_get_moon_phase_name_from_phase_int,
        module
    )?)?;
    module.add_function(wrap_pyfunction!(
        utility_lunar_phase_name_from_degrees,
        module
    )?)?;
    module.add_function(wrap_pyfunction!(
        utility_lunar_major_phase_from_degrees,
        module
    )?)?;
    module.add_function(wrap_pyfunction!(utility_lunar_stage_from_degrees, module)?)?;
    module.add_function(wrap_pyfunction!(
        utility_get_kerykeion_point_from_degree,
        module
    )?)?;
    module.add_function(wrap_pyfunction!(utility_calculate_moon_phase, module)?)?;
    module.add_function(wrap_pyfunction!(utility_is_point_between, module)?)?;
    module.add_function(wrap_pyfunction!(utility_house_spans, module)?)?;
    module.add_function(wrap_pyfunction!(utility_angle_is_its_cusp, module)?)?;
    module.add_function(wrap_pyfunction!(utility_angle_house_identities, module)?)?;
    module.add_function(wrap_pyfunction!(
        utility_cusps_are_a_house_division,
        module
    )?)?;
    module.add_function(wrap_pyfunction!(utility_coincident_cusp_groups, module)?)?;
    module.add_function(wrap_pyfunction!(utility_get_planet_house, module)?)?;
    module.add_function(wrap_pyfunction!(
        utility_format_degrees_below_bound,
        module
    )?)?;
    module.add_function(wrap_pyfunction!(utility_format_absolute_degrees, module)?)?;
    module.add_function(wrap_pyfunction!(
        utility_distribute_percentages_to_100,
        module
    )?)?;
    Ok(())
}
