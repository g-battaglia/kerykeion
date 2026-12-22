//! Direct coordinate/rate conversion over the existing pure native kernels.
use crate::errors::native_error;
use kerykeion_core::backend::libephemeris::LibEphemerisBackend;
use pyo3::{
    IntoPyObjectExt,
    exceptions::PyTypeError,
    ffi,
    prelude::*,
    types::{PyDict, PyFloat, PyInt, PySequence, PyTuple},
};

pub(crate) fn operands<'py, const N: usize>(
    args: &Bound<'py, PyTuple>,
    kwargs: Option<&Bound<'py, PyDict>>,
    names: [&str; N],
    operation: &str,
    leb: bool,
    required: usize,
) -> PyResult<[Option<Bound<'py, PyAny>>; N]> {
    let total = args.len() + kwargs.map_or(0, PyDictMethods::len);
    if !leb && total > N {
        return Err(PyTypeError::new_err(format!(
            "function takes at most {N} arguments ({total} given)"
        )));
    }
    if args.len() > N {
        let count = if required == N {
            N.to_string()
        } else {
            format!("from {required} to {N}")
        };
        return Err(PyTypeError::new_err(format!(
            "{operation}() takes {count} positional arguments but {} were given",
            args.len()
        )));
    }
    let mut bound = std::array::from_fn(|_| None);
    let mut duplicate = None;
    for (slot, value) in bound.iter_mut().zip(args.iter()) {
        *slot = Some(value);
    }
    if let Some(kwargs) = kwargs {
        for (key, value) in kwargs.iter() {
            let name = key.extract::<&str>()?;
            if let Some(index) = names.iter().position(|candidate| *candidate == name) {
                if bound[index].is_some() {
                    if leb {
                        return Err(PyTypeError::new_err(format!(
                            "{operation}() got multiple values for argument '{name}'"
                        )));
                    }
                    duplicate = Some((index, names[index]));
                } else {
                    bound[index] = Some(value);
                }
            } else if leb {
                return Err(PyTypeError::new_err(format!(
                    "{operation}() got an unexpected keyword argument '{name}'"
                )));
            }
        }
    }
    let missing = (0..required)
        .filter(|&index| bound[index].is_none())
        .collect::<Vec<_>>();
    match missing.as_slice() {
        [] => {
            if let Some((index, name)) = duplicate {
                return Err(PyTypeError::new_err(format!(
                    "argument for function given by name ('{name}') and position ({})",
                    index + 1
                )));
            }
            Ok(bound)
        }
        [index, ..] if !leb => Err(PyTypeError::new_err(format!(
            "function missing required argument '{}' (pos {})",
            names[*index],
            index + 1
        ))),
        [index] => Err(PyTypeError::new_err(format!(
            "{operation}() missing 1 required positional argument: '{}'",
            names[*index]
        ))),
        [first, second] => Err(PyTypeError::new_err(format!(
            "{operation}() missing 2 required positional arguments: '{}' and '{}'",
            names[*first], names[*second]
        ))),
        [first @ .., last] => {
            let prefix = first
                .iter()
                .map(|&index| format!("'{}'", names[index]))
                .collect::<Vec<_>>()
                .join(", ");
            Err(PyTypeError::new_err(format!(
                "{operation}() missing {} required positional arguments: {prefix}, and '{}'",
                missing.len(),
                names[*last]
            )))
        }
    }
}

fn lib_float(value: &Bound<'_, PyAny>) -> PyResult<f64> {
    if !is_number(value) {
        value.py().get_type::<PyFloat>().call1((value,))?.extract()
    } else {
        value.extract()
    }
}

fn is_number(value: &Bound<'_, PyAny>) -> bool {
    // SAFETY: value is a live Python object and the numeric-slot check
    // does not call a conversion method.
    unsafe { ffi::PyNumber_Check(value.as_ptr()) != 0 }
}

/// Convert only the declared leading coordinate words once at entry.
fn lib_words<const N: usize>(value: &Bound<'_, PyAny>) -> PyResult<[f64; N]> {
    let mut result = [0.0; N];
    for (index, word) in result.iter_mut().enumerate() {
        *word = lib_float(&value.get_item(index)?)?;
    }
    Ok(result)
}

pub(crate) fn swiss_words<const N: usize>(
    value: &Bound<'_, PyAny>,
    operation: &str,
    argument: &str,
) -> PyResult<[f64; N]> {
    let short = || {
        PyTypeError::new_err(format!(
            "swisseph.{operation}: {argument}: is not a sequence of length >= {N}"
        ))
    };
    // SAFETY: value is a live Python object. This is the sequence-slot
    // predicate used by the Swiss wrapper, including built-in text sequences.
    if unsafe { ffi::PySequence_Check(value.as_ptr()) } == 0 {
        return Err(PyTypeError::new_err(format!(
            "swisseph.{operation}: {argument}: is not a sequence object"
        )));
    }
    // SAFETY: the sequence-slot predicate above succeeded.
    let coord = unsafe { value.cast_unchecked::<PySequence>() };
    let length = if argument == "geopos" {
        coord.len().map_err(|_| short())?
    } else {
        coord.len()?
    };
    if length < N {
        return Err(short());
    }
    let mut result = [0.0; N];
    for (index, word) in result.iter_mut().enumerate() {
        let item = coord.get_item(index)?;
        if !(item.is_instance_of::<PyFloat>() || item.is_instance_of::<PyInt>()) {
            let problem = if is_number(&item) {
                "must be a float or int"
            } else {
                "is not a number"
            };
            return Err(PyTypeError::new_err(format!(
                "swisseph.{operation}: {argument}: item {index} {problem}"
            )));
        }
        // SAFETY: item is a live float or int. AsDouble reports a conversion
        // error through the attached interpreter and does not call user slots
        // for these concrete types.
        *word = unsafe {
            if item.is_instance_of::<PyInt>() {
                ffi::PyLong_AsDouble(item.as_ptr())
            } else {
                ffi::PyFloat_AsDouble(item.as_ptr())
            }
        };
        if *word == -1.0
            && let Some(error) = PyErr::take(item.py())
        {
            return Err(error);
        }
    }
    Ok(result)
}

pub(crate) fn ephe_cotrans_typed<'py>(
    handle: &crate::convert::ephe::EphemerisHandle,
    args: &Bound<'py, PyTuple>,
    kwargs: Option<&Bound<'py, PyDict>>,
) -> PyResult<(f64, f64, Bound<'py, PyAny>)> {
    let engine = super::angle::engine(handle);
    let [coord, eps] = operands(
        args,
        kwargs,
        ["coord", "eps"],
        "cotrans",
        engine == "leb",
        2,
    )?;
    let (coord, eps) = (coord.expect("required coord"), eps.expect("required eps"));
    if engine == "leb" {
        let longitude = coord.get_item(0)?;
        let latitude = coord.get_item(1)?;
        let distance = coord.get_item(2)?;
        let longitude = longitude.extract::<f64>()?;
        let latitude = latitude.extract::<f64>()?;
        let eps = if is_number(&eps) {
            eps.extract()?
        } else {
            -eps.neg()?.extract::<f64>()?
        };
        let [first, second] = LibEphemerisBackend::rotate_coordinates(longitude, latitude, eps)
            .map_err(|error| native_error(error, &[]))?;
        Ok((first, second, distance))
    } else {
        let eps = eps.extract::<f64>()?;
        let [longitude, latitude, distance] = swiss_words::<3>(&coord, "cotrans", "coord")?;
        let (first, second, distance) =
            crate::session::rotate_coordinates_full(longitude, latitude, distance, eps)?;
        Ok((first, second, distance.into_bound_py_any(coord.py())?))
    }
}

pub(crate) fn ephe_cotrans_sp_typed<'py>(
    py: Python<'py>,
    handle: &crate::convert::ephe::EphemerisHandle,
    args: &Bound<'py, PyTuple>,
    kwargs: Option<&Bound<'py, PyDict>>,
) -> PyResult<Bound<'py, PyAny>> {
    let engine = super::angle::engine(handle);
    if engine != "leb" {
        let [coord, eps] = operands(args, kwargs, ["coord", "eps"], "cotrans_sp", false, 2)?;
        let eps = eps.expect("required eps").extract::<f64>()?;
        let [
            longitude,
            latitude,
            distance,
            longitude_speed,
            latitude_speed,
            distance_speed,
        ] = swiss_words::<6>(&coord.expect("required coord"), "cotrans_sp", "coord")?;
        let result = crate::session::rotate_coordinates_with_rates_full(
            longitude,
            latitude,
            distance,
            longitude_speed,
            latitude_speed,
            distance_speed,
            eps,
        )?;
        return Ok(PyTuple::new(
            py,
            [result.0, result.1, result.2, result.3, result.4, result.5],
        )?
        .into_any());
    }
    let [coord, eps_or_speed, eps] = operands(
        args,
        kwargs,
        ["coord", "eps_or_speed", "eps"],
        "cotrans_sp",
        true,
        2,
    )?;
    let coord = coord.expect("required coord");
    let eps_or_speed = eps_or_speed.expect("required eps_or_speed");
    let eps = eps.filter(|value| !value.is_none());
    let split = eps.is_some();
    let (position, speed, eps) = match eps {
        Some(eps) => {
            let eps = lib_float(&eps)?;
            (lib_words::<3>(&coord)?, lib_words::<3>(&eps_or_speed)?, eps)
        }
        None => {
            let eps = lib_float(&eps_or_speed)?;
            let [x, y, distance, dx, dy, radial] = lib_words::<6>(&coord)?;
            ([x, y, distance], [dx, dy, radial], eps)
        }
    };
    let [first, second, first_rate, second_rate] =
        LibEphemerisBackend::rotate_coordinates_with_rates(
            position[0],
            position[1],
            speed[0],
            speed[1],
            eps,
        )
        .map_err(|error| native_error(error, &[]))?;
    if split {
        Ok(PyTuple::new(
            py,
            [
                PyTuple::new(py, [first, second, position[2]])?,
                PyTuple::new(py, [first_rate, second_rate, speed[2]])?,
            ],
        )?
        .into_any())
    } else {
        Ok(PyTuple::new(
            py,
            [
                first,
                second,
                position[2],
                first_rate,
                second_rate,
                speed[2],
            ],
        )?
        .into_any())
    }
}
