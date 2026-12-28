//! Public transit input snapshots and canonical result construction.
use crate::convert::{
    callback_error, core_error, ephe::CapturedEphe, extract_model, models::project, validate_fields,
};
use crate::sky::geocentric::is_geocentric_longitude;
use kerykeion_core::backend::session::configuration::SessionConfiguration;
use kerykeion_core::{
    Result,
    analysis::aspects::AspectRuntimeSettings,
    foundation::models::Subject,
    techniques::transits::{TransitLogLevel, TransitRuntime, TransitsFactory},
};
use pyo3::{
    prelude::*,
    types::{PyBool, PyDict, PyFloat, PyInt, PyList},
};
use std::cell::RefCell;

fn log(py: Python<'_>, level: TransitLogLevel, message: &str) -> PyResult<()> {
    py.import("logging")?
        .call_method1(
            match level {
                TransitLogLevel::Warning => "warning",
                TransitLogLevel::Info => "info",
            },
            (message,),
        )
        .map(|_| ())
}
struct Input<'py> {
    factory: TransitsFactory,
    natal: Bound<'py, PyAny>,
    samples: Vec<Bound<'py, PyAny>>,
}
#[derive(pyo3::FromPyObject)]
#[pyo3(from_item_all)]
struct TransitInputs<'py> {
    natal: Bound<'py, PyAny>,
    samples: Bound<'py, PyAny>,
    points: Vec<String>,
    aspects: Bound<'py, PyAny>,
    axis: Option<f64>,
}

fn current(request: TransitInputs<'_>) -> PyResult<Input<'_>> {
    let TransitInputs {
        natal,
        samples,
        points,
        aspects,
        axis,
    } = request;
    let samples = samples.try_iter()?.collect::<PyResult<Vec<_>>>()?;
    let natal_value = extract_model::<Subject>(&natal)?;
    // Native subjects are large: reserve once instead of growing by doubling.
    let mut values = Vec::with_capacity(samples.len());
    for sample in &samples {
        values.push(extract_model::<Subject>(sample)?);
    }
    let factory =
        TransitsFactory::from_current(natal_value, values, points, extract_model(&aspects)?, axis);
    Ok(Input {
        factory,
        natal,
        samples,
    })
}
#[derive(pyo3::FromPyObject)]
#[pyo3(from_item_all)]
struct TransitsInitializeRequest<'py> {
    natal: Bound<'py, PyAny>,
    samples: Bound<'py, PyAny>,
    points: Option<Vec<String>>,
    aspects: Option<Bound<'py, PyAny>>,
    settings_file: Bound<'py, PyAny>,
    axis: Bound<'py, PyAny>,
    default_points: Vec<String>,
    default_aspects: Bound<'py, PyAny>,
}

#[pyfunction]
#[pyo3(signature=(**request))]
fn transits_initialize<'py>(
    request_python: pyo3::Python<'py>,
    request: Option<&pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> PyResult<Bound<'py, PyDict>> {
    let TransitsInitializeRequest {
        natal: bound_natal,
        samples: bound_samples,
        points,
        aspects: bound_aspects,
        settings_file: bound_settings_file,
        axis: bound_axis,
        default_points,
        default_aspects: bound_default_aspects,
    } = crate::convert::request::extract(
        request_python,
        request,
        &[
            "natal",
            "samples",
            "points",
            "aspects",
            "settings_file",
            "axis",
            "default_points",
            "default_aspects",
        ],
        &[
            "natal",
            "samples",
            "points",
            "aspects",
            "settings_file",
            "axis",
            "default_points",
            "default_aspects",
        ],
    )?;
    let natal = &bound_natal;
    let samples = &bound_samples;
    let aspects = bound_aspects.as_ref();
    let settings_file = &bound_settings_file;
    let axis = &bound_axis;
    let default_aspects = &bound_default_aspects;
    let py = request_python;
    let fields = PyDict::new(py);
    let points = points.unwrap_or(default_points);
    let aspects = aspects
        .unwrap_or(default_aspects)
        .try_iter()?
        .map(|item| item?.cast_into::<PyDict>()?.copy())
        .collect::<PyResult<Vec<_>>>()?;
    fields.set_item("natal_chart", natal)?;
    fields.set_item("ephemeris_data_points", samples)?;
    fields.set_item("active_points", points.clone())?;
    let aspects = PyList::new(py, aspects)?;
    fields.set_item("active_aspects", &aspects)?;
    fields.set_item("settings_file", settings_file)?;
    let scalar = if axis.is_none() {
        None
    } else if axis.is_instance_of::<PyBool>() {
        Some(kerykeion_core::foundation::utilities::DegreeInput::Boolean(
            axis.extract()?,
        ))
    } else if axis.is_instance_of::<PyInt>() {
        Some(kerykeion_core::foundation::utilities::DegreeInput::Integer(
            axis.extract()?,
        ))
    } else if axis.is_instance_of::<PyFloat>() {
        Some(kerykeion_core::foundation::utilities::DegreeInput::Float(
            axis.extract()?,
        ))
    } else {
        return Err(pyo3::exceptions::PyTypeError::new_err(
            "axis_orb_limit must be a number or None",
        ));
    };
    kerykeion_core::techniques::transits::validate_axis_scalar(scalar)
        .map_err(|e| core_error(py, e))?;
    fields.set_item("axis_orb_limit", axis)?;
    let natal = extract_model(natal)?;
    // Only a list reports its length here, so no caller-defined method runs.
    let mut values =
        Vec::<Subject>::with_capacity(samples.cast::<PyList>().map_or(0, |list| list.len()));
    for sample in samples.try_iter()? {
        values.push(extract_model(&sample?)?);
    }
    let factory = TransitsFactory::from_current(
        natal,
        values,
        points,
        extract_model(aspects.as_any())?,
        scalar.map(|value| value.real()),
    );
    factory
        .configuration_warnings(&mut |message| {
            log(py, TransitLogLevel::Warning, message).map_err(callback_error)
        })
        .map_err(|e| core_error(py, e))?;
    Ok(fields)
}
struct Settings<'py> {
    value: AspectRuntimeSettings,
    captured: Option<CapturedEphe<'py>>,
}
fn settings<'py>(
    empty: bool,
    defaults: &Bound<'py, PyAny>,
    base: &Bound<'py, PyAny>,
    celestial: &Bound<'py, PyAny>,
    axes: Vec<String>,
    artifacts: &Bound<'py, PyAny>,
) -> PyResult<Settings<'py>> {
    Ok(Settings {
        value: if empty {
            AspectRuntimeSettings::default()
        } else {
            crate::aspects_factory::settings(base, celestial, defaults, axes, artifacts)?
        },
        captured: if empty {
            None
        } else {
            Some(CapturedEphe::capture(base.py())?)
        },
    })
}
fn geometry(state: &Settings<'_>, one: f64, two: f64) -> Result<f64> {
    match state
        .captured
        .as_ref()
        .filter(|ephe| !ephe.original("difdeg2n"))
    {
        None => Ok(kerykeion_core::analysis::aspects::difdeg2n(one, two)),
        Some(ephe) => ephe
            .operation("difdeg2n")
            .and_then(|operation| operation.call1((one, two)))
            .and_then(|value| value.extract())
            .map_err(callback_error),
    }
}
#[derive(pyo3::FromPyObject)]
#[pyo3(from_item_all)]
struct TransitsMomentsRequest<'py> {
    inputs: TransitInputs<'py>,
    include: bool,
    defaults: Bound<'py, PyAny>,
    base: Bound<'py, PyAny>,
    celestial: Bound<'py, PyAny>,
    axes: Vec<String>,
    artifacts: Bound<'py, PyAny>,
}

#[pyfunction]
#[pyo3(signature = (**request))]
fn transits_moments<'py>(
    request_python: pyo3::Python<'py>,
    request: Option<&pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> PyResult<Bound<'py, PyAny>> {
    let TransitsMomentsRequest {
        inputs,
        include,
        defaults: bound_defaults,
        base: bound_base,
        celestial: bound_celestial,
        axes,
        artifacts: bound_artifacts,
    } = crate::convert::request::extract(
        request_python,
        request,
        &[
            "inputs",
            "include",
            "defaults",
            "base",
            "celestial",
            "axes",
            "artifacts",
        ],
        &[
            "inputs",
            "include",
            "defaults",
            "base",
            "celestial",
            "axes",
            "artifacts",
        ],
    )?;
    let defaults = &bound_defaults;
    let base = &bound_base;
    let celestial = &bound_celestial;
    let artifacts = &bound_artifacts;
    let py = request_python;
    let input = current(inputs)?;
    let state = settings(
        input.samples.is_empty(),
        defaults,
        base,
        celestial,
        axes,
        artifacts,
    )?;
    let geometry = |one, two| geometry(&state, one, two);
    let diagnostic =
        |record| crate::orb_adjustments::diagnostic(py, record).map_err(callback_error);
    let logger =
        |level: TransitLogLevel, message: &str| log(py, level, message).map_err(callback_error);
    let runtime = TransitRuntime {
        settings: Some(&state.value),
        geometry: &geometry,
        diagnostics: Some(&diagnostic),
        log: Some(&logger),
    };
    let result = input
        .factory
        .transit_moments_with(false, &runtime)
        .map_err(|e| core_error(py, e))?;
    let moments = PyList::empty(py);
    for (index, moment) in result.transits.iter().enumerate() {
        let fields = PyDict::new(py);
        fields.set_item("date", &moment.date)?;
        fields.set_item(
            "aspects",
            crate::aspects_factory::aspect_models(py, &moment.aspects)?,
        )?;
        fields.set_item(
            "subject",
            if include {
                input.samples[index].clone()
            } else {
                py.None().into_bound(py)
            },
        )?;
        moments.append(validate_fields(py, "TransitMomentModel", fields.as_any())?)?;
    }
    let fields = PyDict::new(py);
    fields.set_item("dates", result.dates)?;
    fields.set_item("subject", input.natal)?;
    fields.set_item("transits", moments)?;
    validate_fields(py, "TransitsTimeRangeModel", fields.as_any())
}
fn refined(
    input: &TransitsFactory,
    state: &Settings<'_>,
    names: [&str; 3],
    dates: [&str; 2],
    iterations: usize,
) -> Result<Option<(String, f64)>> {
    let Some(ephe) = state.captured.as_ref() else {
        return Ok(None);
    };
    let py = ephe.provider.py();
    let natal = input.natal();
    let flags = (|| -> PyResult<i32> {
        Ok(ephe.provider.getattr("FLG_SWIEPH")?.extract::<i32>()?
            | ephe.provider.getattr("FLG_SPEED")?.extract::<i32>()?
            | if natal.zodiac_type == kerykeion_core::foundation::enums::ZodiacType::Sidereal {
                ephe.provider.getattr("FLG_SIDEREAL")?.extract::<i32>()?
            } else {
                0
            }
            | if natal.perspective_type
                == kerykeion_core::foundation::systems::Perspective::TrueGeocentric
            {
                ephe.provider.getattr("FLG_TRUEPOS")?.extract::<i32>()?
            } else {
                0
            })
    })()
    .map_err(callback_error)?;
    let configuration = SessionConfiguration {
        zodiac_type: Some(natal.zodiac_type.as_str().into()),
        sidereal_mode: natal.sidereal_mode.map(|mode| mode.as_str().into()),
        custom_ayanamsa_t0: natal.custom_ayanamsa_t0,
        custom_ayanamsa_ayan_t0: natal.custom_ayanamsa_ayan_t0,
        perspective_type: Some(natal.perspective_type.as_str().into()),
        topo: None,
    };
    // Opening the scope selects the data, so the proof is requested only then.
    let positions = RefCell::new(None);
    let refused = RefCell::new(None);
    let open = || -> PyResult<()> {
        if positions.borrow().is_none() {
            let scope = ephe.positions(flags, configuration.clone())?;
            positions.replace(Some(scope));
        }
        Ok(())
    };
    // Replaced callables may answer anything, so they receive every probe. So do
    // frames other than the measured one, selected through the public constants.
    let is_native =
        ephe.original("calc_ut") && ephe.original("difdeg2n") && is_geocentric_longitude(flags);
    let calculation = input.refine_with_motion(
        &|range, complete_reads| {
            if !is_native {
                return None;
            }
            match open() {
                Ok(()) => ephe.continuous_motion(range, complete_reads),
                Err(error) => {
                    // The first probe reports it.
                    refused.replace(Some(error));
                    None
                }
            }
        },
        names,
        dates,
        iterations,
        &state.value,
        &|one, two| match geometry(state, one, two) {
            Ok(value) => Ok(Some(value)),
            Err(error) => {
                let original = core_error(py, error);
                if original.is_instance_of::<pyo3::exceptions::PyException>(py) {
                    Ok(None)
                } else {
                    Err(callback_error(original))
                }
            }
        },
        &mut |jd, _point, body| {
            match refused.take().map_or_else(open, Err) {
                Ok(()) => {}
                Err(error)
                    if error.is_instance_of::<pyo3::exceptions::PyOSError>(py)
                        || error.is_instance_of::<pyo3::exceptions::PyValueError>(py) =>
                {
                    return Ok(None);
                }
                Err(error) => return Err(callback_error(error)),
            }
            let result = (|| -> PyResult<f64> {
                let (words, _) = positions
                    .borrow()
                    .as_ref()
                    .expect("prepared probe scope")
                    .calc_ut(jd, body.0)?;
                words.first().copied().ok_or_else(|| {
                    pyo3::exceptions::PyIndexError::new_err("position coordinate sequence is empty")
                })
            })();
            match result {
                Ok(longitude) => Ok(Some(longitude)),
                Err(error) if error.is_instance_of::<pyo3::exceptions::PyException>(py) => Ok(None),
                Err(error) => Err(callback_error(error)),
            }
        },
    );
    let calculation = calculation.map_err(|error| core_error(py, error));
    match (
        calculation,
        positions
            .into_inner()
            .map_or(Ok(()), |positions| positions.finish()),
    ) {
        (Ok(value), Ok(())) => Ok(value),
        (Err(error), Ok(())) => Err(callback_error(error)),
        (result, Err(cleanup)) => {
            if let Err(original) = result {
                cleanup.set_context(py, Some(original));
            }
            Err(callback_error(cleanup))
        }
    }
}
#[derive(pyo3::FromPyObject)]
#[pyo3(from_item_all)]
struct TransitsEventsRequest<'py> {
    inputs: TransitInputs<'py>,
    refine: bool,
    iterations: i64,
    defaults: Bound<'py, PyAny>,
    base: Bound<'py, PyAny>,
    celestial: Bound<'py, PyAny>,
    axes: Vec<String>,
    artifacts: Bound<'py, PyAny>,
}

#[pyfunction]
#[pyo3(signature = (**request))]
fn transits_events<'py>(
    request_python: pyo3::Python<'py>,
    request: Option<&pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> PyResult<Bound<'py, PyAny>> {
    let TransitsEventsRequest {
        inputs,
        refine,
        iterations,
        defaults: bound_defaults,
        base: bound_base,
        celestial: bound_celestial,
        axes,
        artifacts: bound_artifacts,
    } = crate::convert::request::extract(
        request_python,
        request,
        &[
            "inputs",
            "refine",
            "iterations",
            "defaults",
            "base",
            "celestial",
            "axes",
            "artifacts",
        ],
        &[
            "inputs",
            "refine",
            "iterations",
            "defaults",
            "base",
            "celestial",
            "axes",
            "artifacts",
        ],
    )?;
    let defaults = &bound_defaults;
    let base = &bound_base;
    let celestial = &bound_celestial;
    let artifacts = &bound_artifacts;
    let py = request_python;
    let input = current(inputs)?;
    let state = settings(
        input.samples.is_empty(),
        defaults,
        base,
        celestial,
        axes,
        artifacts,
    )?;
    let geometry = |one, two| geometry(&state, one, two);
    let diagnostic =
        |record| crate::orb_adjustments::diagnostic(py, record).map_err(callback_error);
    let logger =
        |level: TransitLogLevel, message: &str| log(py, level, message).map_err(callback_error);
    let runtime = TransitRuntime {
        settings: Some(&state.value),
        geometry: &geometry,
        diagnostics: Some(&diagnostic),
        log: Some(&logger),
    };
    let mut refiner = |names: [&str; 3], dates: [&str; 2], count: usize| {
        refined(&input.factory, &state, names, dates, count)
    };
    let result = input
        .factory
        .transit_events_with(
            &runtime,
            if refine { Some(&mut refiner) } else { None },
            usize::try_from(iterations).unwrap_or(0),
        )
        .map_err(|e| core_error(py, e))?;
    let fields = PyDict::new(py);
    fields.set_item(
        "events",
        PyList::new(
            py,
            result
                .events
                .iter()
                .map(|event| {
                    let fields = project(py, event)?.cast_into::<PyDict>()?;
                    for name in ["applying_start", "separating_end", "orb_rate"] {
                        if !fields.contains(name)? {
                            fields.set_item(name, py.None())?;
                        }
                    }
                    validate_fields(py, "TransitEventModel", fields.as_any())
                })
                .collect::<PyResult<Vec<_>>>()?,
        )?,
    )?;
    fields.set_item("subject", input.natal)?;
    validate_fields(py, "TransitEventsTimeRangeModel", fields.as_any())
}
pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(transits_initialize, module)?)?;
    module.add_function(wrap_pyfunction!(transits_moments, module)?)?;
    module.add_function(wrap_pyfunction!(transits_events, module)?)?;
    Ok(())
}
