//! One-pass typed boundaries for the public semantic XML converters.

use crate::convert::{core_error, extract_model};
use kerykeion_core::subjects::context::{
    self, ContextDateTime, ContextDuration, MoonContext, SunContext,
};
use pyo3::exceptions::PyTypeError;
use pyo3::prelude::*;
use pyo3::sync::PyOnceLock;
use pyo3::types::{PyDateTime, PyDelta, PyList, PyType};
use serde::de::DeserializeOwned;

#[derive(Clone, Copy)]
enum ModelKind {
    Single,
    Dual,
    Transits,
    Transit,
    Moon,
    Subject,
    Point,
    Lunar,
    Aspect,
    Elements,
    Qualities,
    Placement,
    Houses,
    SolarArc,
    Midpoint,
}

/// Only immutable canonical class declarations are retained between calls.
/// Caller model fields are extracted anew on each public operation.
static TYPES: PyOnceLock<Vec<(ModelKind, Py<PyType>)>> = PyOnceLock::new();

fn model_kind(value: &Bound<'_, PyAny>) -> PyResult<Option<ModelKind>> {
    let py = value.py();
    let types = TYPES.get_or_try_init(py, || {
        [
            (
                ModelKind::Single,
                "kerykeion.schemas.models",
                "SingleChartDataModel",
            ),
            (
                ModelKind::Dual,
                "kerykeion.schemas.models",
                "DualChartDataModel",
            ),
            (
                ModelKind::Transits,
                "kerykeion.schemas.models",
                "TransitsTimeRangeModel",
            ),
            (
                ModelKind::Transit,
                "kerykeion.schemas.models",
                "TransitMomentModel",
            ),
            (
                ModelKind::Moon,
                "kerykeion.schemas.models",
                "MoonPhaseOverviewModel",
            ),
            (
                ModelKind::Subject,
                "kerykeion.schemas.models",
                "AstrologicalSubjectModel",
            ),
            (
                ModelKind::Subject,
                "kerykeion.schemas.models",
                "CompositeSubjectModel",
            ),
            (
                ModelKind::Subject,
                "kerykeion.schemas.models",
                "PlanetReturnModel",
            ),
            (
                ModelKind::Point,
                "kerykeion.schemas.models",
                "KerykeionPointModel",
            ),
            (
                ModelKind::Lunar,
                "kerykeion.schemas.models",
                "LunarPhaseModel",
            ),
            (ModelKind::Aspect, "kerykeion.schemas.models", "AspectModel"),
            (
                ModelKind::Elements,
                "kerykeion.schemas.models",
                "ElementDistributionModel",
            ),
            (
                ModelKind::Qualities,
                "kerykeion.schemas.models",
                "QualityDistributionModel",
            ),
            (
                ModelKind::Placement,
                "kerykeion.schemas.models",
                "PointInHouseModel",
            ),
            (
                ModelKind::Houses,
                "kerykeion.schemas.models",
                "HouseComparisonModel",
            ),
            (
                ModelKind::SolarArc,
                "kerykeion.secondary_progressions",
                "SolarArcSubjectModel",
            ),
            (ModelKind::Midpoint, "kerykeion.midpoints", "MidpointModel"),
        ]
        .into_iter()
        .map(|(kind, module, name)| {
            Ok((
                kind,
                py.import(module)?
                    .getattr(name)?
                    .cast_into::<PyType>()?
                    .unbind(),
            ))
        })
        .collect::<PyResult<Vec<_>>>()
    })?;
    let class = value.get_type();
    Ok(types.iter().find_map(|(kind, expected)| {
        // SAFETY: both pointers are live intrinsic type objects. The subtype
        // relation reads the declared hierarchy without Python metaclass calls.
        (unsafe {
            pyo3::ffi::PyType_IsSubtype(class.as_type_ptr(), expected.bind(py).as_type_ptr())
        } != 0)
            .then_some(*kind)
    }))
}

fn optional<T: DeserializeOwned>(value: Bound<'_, PyAny>) -> PyResult<Option<T>> {
    if value.is_none() {
        Ok(None)
    } else {
        extract_model(&value).map(Some)
    }
}

fn duration(value: &Bound<'_, PyAny>) -> PyResult<ContextDuration> {
    let value = value.cast::<PyDelta>()?;
    ContextDuration::from_components(
        value.getattr("days")?.extract()?,
        value.getattr("seconds")?.extract()?,
        value.getattr("microseconds")?.extract()?,
    )
    .map_err(|error| core_error(value.py(), error))
}

fn instant(value: Bound<'_, PyAny>) -> PyResult<Option<ContextDateTime>> {
    if value.is_none() {
        return Ok(None);
    }
    let value = value.cast::<PyDateTime>()?;
    // The datetime's public offset service is part of argument conversion.
    // No Python serializer, calendar arithmetic or timezone lookup is used.
    let offset = value.call_method0("utcoffset")?;
    if offset.is_none() {
        return Err(PyTypeError::new_err(
            "context datetime must be timezone-aware",
        ));
    }
    let offset = duration(&offset)?;
    ContextDateTime::from_components(
        kerykeion_core::subjects::context::ContextCivilLabel {
            year: value.getattr("year")?.extract()?,
            month: value.getattr("month")?.extract()?,
            day: value.getattr("day")?.extract()?,
            hour: value.getattr("hour")?.extract()?,
            minute: value.getattr("minute")?.extract()?,
            second: value.getattr("second")?.extract()?,
            microsecond: value.getattr("microsecond")?.extract()?,
        },
        offset,
    )
    .map(Some)
    .map_err(|error| core_error(value.py(), error))
}

#[pyfunction]
#[pyo3(signature = (*, point))]
fn context_point(point: &Bound<'_, PyAny>) -> PyResult<String> {
    let name: String = point.getattr("name")?.extract()?;
    let source: Option<String> = point.getattr("source")?.extract()?;
    let precision_class: Option<String> = point.getattr("precision_class")?.extract()?;
    Ok(context::point_fields_to_context(context::PointContext {
        name: &name,
        position: point.getattr("position")?.extract()?,
        sign: extract_model(&point.getattr("sign")?)?,
        abs_pos: point.getattr("abs_pos")?.extract()?,
        quality: extract_model(&point.getattr("quality")?)?,
        element: extract_model(&point.getattr("element")?)?,
        house: optional(point.getattr("house")?)?,
        retrograde: point.getattr("retrograde")?.extract()?,
        speed: point.getattr("speed")?.extract()?,
        declination: point.getattr("declination")?.extract()?,
        source: source.as_deref(),
        precision_class: precision_class.as_deref(),
    }))
}
#[pyfunction]
#[pyo3(signature = (*, lunar_phase))]
fn context_lunar(lunar_phase: &Bound<'_, PyAny>) -> PyResult<String> {
    let name: String = lunar_phase.getattr("moon_phase_name")?.extract()?;
    let emoji: String = lunar_phase.getattr("moon_emoji")?.extract()?;
    Ok(context::lunar_fields_to_context(context::LunarContext {
        name: &name,
        emoji: &emoji,
        phase: lunar_phase.getattr("moon_phase")?.extract()?,
        degrees_between: lunar_phase.getattr("degrees_between_s_m")?.extract()?,
    }))
}
#[pyfunction]
#[pyo3(signature = (*, aspect, is_synastry, is_transit))]
fn context_aspect(
    aspect: &Bound<'_, PyAny>,
    is_synastry: bool,
    is_transit: bool,
) -> PyResult<String> {
    Ok(context::aspect_to_context(
        &extract_model(aspect)?,
        is_synastry,
        is_transit,
    ))
}
#[pyfunction(signature=(*, point_in_house, is_transit, transit_subject_name))]
fn context_placement(
    point_in_house: &Bound<'_, PyAny>,
    is_transit: bool,
    transit_subject_name: Option<&str>,
) -> PyResult<String> {
    Ok(context::point_in_house_to_context(
        &extract_model(point_in_house)?,
        is_transit,
        transit_subject_name,
    ))
}
#[pyfunction]
#[pyo3(signature = (*, house_comparison, is_transit))]
fn context_houses(house_comparison: &Bound<'_, PyAny>, is_transit: bool) -> PyResult<String> {
    Ok(context::house_comparison_to_context(
        &extract_model(house_comparison)?,
        is_transit,
    ))
}
#[pyfunction]
#[pyo3(signature = (*, distribution))]
fn context_elements(distribution: &Bound<'_, PyAny>) -> PyResult<String> {
    Ok(context::element_distribution_to_context(&extract_model(
        distribution,
    )?))
}
#[pyfunction]
#[pyo3(signature = (*, distribution))]
fn context_qualities(distribution: &Bound<'_, PyAny>) -> PyResult<String> {
    Ok(context::quality_distribution_to_context(&extract_model(
        distribution,
    )?))
}
#[pyfunction]
#[pyo3(signature = (*, subject, is_transit_subject))]
fn context_subject(subject: &Bound<'_, PyAny>, is_transit_subject: bool) -> PyResult<String> {
    let value = crate::chart_factory::subject(subject)?;
    Ok(context::chart_subject_to_context(
        value.as_ref().into(),
        is_transit_subject,
    ))
}
fn chart_field<T: DeserializeOwned>(value: &Bound<'_, PyAny>, name: &str) -> PyResult<T> {
    extract_model(&value.getattr(name)?)
}

fn percentages<const N: usize>(
    value: &Bound<'_, PyAny>,
    field: &str,
    names: [&str; N],
) -> PyResult<[i64; N]> {
    let distribution = value.getattr(field)?;
    let mut values = [0; N];
    for (result, name) in values.iter_mut().zip(names) {
        *result = distribution.getattr(name)?.extract()?;
    }
    Ok(values)
}

/// Convert current public chart values directly into the consumed XML view.
/// Canonical models already own validation. The JSON/CLI model reader retains
/// its separate admission path; no document serialization or revalidation runs
/// when a caller supplies typed public objects here.
fn chart_context(value: &Bound<'_, PyAny>, single: bool) -> PyResult<String> {
    let first = crate::chart_factory::subject(&value.getattr(if single {
        "subject"
    } else {
        "first_subject"
    })?)?;
    let aspects: Vec<kerykeion_core::analysis::aspects::Aspect> = chart_field(value, "aspects")?;
    let active_points: Vec<String> = chart_field(value, "active_points")?;
    let active_aspects: Vec<kerykeion_core::analysis::aspects::ActiveAspectConfig> =
        chart_field(value, "active_aspects")?;
    let chart = context::ChartContext {
        chart_type: chart_field(value, "chart_type")?,
        aspects: &aspects,
        element_percentages: percentages(
            value,
            "element_distribution",
            [
                "fire_percentage",
                "earth_percentage",
                "air_percentage",
                "water_percentage",
            ],
        )?,
        quality_percentages: percentages(
            value,
            "quality_distribution",
            [
                "cardinal_percentage",
                "fixed_percentage",
                "mutable_percentage",
            ],
        )?,
        active_points: &active_points,
        active_aspects: &active_aspects,
    };
    if single {
        return Ok(chart.render_single(first.as_ref().into()));
    }
    let second = crate::chart_factory::subject(&value.getattr("second_subject")?)?;
    let houses = optional(value.getattr("house_comparison")?)?;
    let score = value.getattr("relationship_score")?;
    let score = if score.is_none() {
        None
    } else {
        Some((
            score.getattr("score_value")?.extract::<i64>()?,
            score.getattr("score_description")?.extract::<String>()?,
            score.getattr("is_destiny_sign")?.extract::<bool>()?,
        ))
    };
    Ok(chart.render_dual(
        first.as_ref().into(),
        second.as_ref().into(),
        houses.as_ref(),
        score.as_ref().map(
            |(value, description, destiny)| context::RelationshipContext {
                score_value: *value,
                score_description: description,
                is_destiny_sign: *destiny,
            },
        ),
    ))
}
#[pyfunction]
#[pyo3(signature = (*, chart_data))]
fn context_single(chart_data: &Bound<'_, PyAny>) -> PyResult<String> {
    chart_context(chart_data, true)
}
#[pyfunction]
#[pyo3(signature = (*, chart_data))]
fn context_dual(chart_data: &Bound<'_, PyAny>) -> PyResult<String> {
    chart_context(chart_data, false)
}
#[pyfunction]
#[pyo3(signature = (*, transit))]
fn context_transit(transit: &Bound<'_, PyAny>) -> PyResult<String> {
    Ok(context::transit_moment_to_context(&extract_model(transit)?))
}
#[pyfunction]
#[pyo3(signature = (*, transits))]
fn context_transits(transits: &Bound<'_, PyAny>) -> PyResult<String> {
    Ok(context::transits_time_range_to_context(&extract_model(
        transits,
    )?))
}
#[pyfunction]
#[pyo3(signature = (*, model))]
fn context_solar_arc(model: &Bound<'_, PyAny>) -> PyResult<String> {
    Ok(context::solar_arc_to_context(&extract_model(model)?))
}
#[pyfunction]
#[pyo3(signature = (*, midpoints))]
fn context_midpoints(midpoints: &Bound<'_, PyAny>) -> PyResult<String> {
    let values: Vec<kerykeion_core::analysis::midpoints::Midpoint> = extract_model(midpoints)?;
    Ok(context::midpoints_to_context(&values))
}
#[pyfunction]
#[pyo3(signature = (*, overview))]
fn context_moon(overview: &Bound<'_, PyAny>) -> PyResult<String> {
    let timestamp = overview.getattr("timestamp")?.extract()?;
    let datestamp: String = overview.getattr("datestamp")?.extract()?;
    let moon = extract_model(&overview.getattr("moon")?)?;
    let location = optional(overview.getattr("location")?)?;
    let sun = overview.getattr("sun")?;
    let (position, eclipse) = if sun.is_none() {
        (None, None)
    } else {
        (
            optional(sun.getattr("position")?)?,
            optional(sun.getattr("next_solar_eclipse")?)?,
        )
    };
    let sun = if sun.is_none() {
        None
    } else {
        let sunrise = instant(sun.getattr("sunrise")?)?;
        let sunset = instant(sun.getattr("sunset")?)?;
        let solar_noon = instant(sun.getattr("solar_noon")?)?;
        let day_length = sun.getattr("day_length")?;
        let day_length = if day_length.is_none() {
            None
        } else {
            Some(duration(&day_length)?)
        };
        Some(SunContext {
            sunrise,
            sunset,
            solar_noon,
            day_length,
            position: position.as_ref(),
            next_solar_eclipse: eclipse.as_ref(),
        })
    };
    Ok(context::moon_fields_to_context(MoonContext {
        timestamp,
        datestamp: &datestamp,
        sun,
        moon: &moon,
        location: location.as_ref(),
    }))
}

fn unsupported(value: &Bound<'_, PyAny>) -> PyErr {
    match value.get_type().name() {
        Ok(name) => PyTypeError::new_err(format!(
            "Unsupported model type: {name}. Supported types are: KerykeionPointModel, LunarPhaseModel, AstrologicalSubjectModel, CompositeSubjectModel, PlanetReturnModel, AspectModel, SingleChartDataModel, DualChartDataModel, ElementDistributionModel, QualityDistributionModel, TransitMomentModel, TransitsTimeRangeModel, PointInHouseModel, HouseComparisonModel, MoonPhaseOverviewModel, SolarArcSubjectModel, list[MidpointModel]"
        )),
        Err(error) => error,
    }
}
#[pyfunction]
#[pyo3(signature = (*, model))]
fn context_to_context(model: &Bound<'_, PyAny>) -> PyResult<String> {
    match model_kind(model)? {
        Some(ModelKind::Single) => context_single(model),
        Some(ModelKind::Dual) => context_dual(model),
        Some(ModelKind::Transits) => context_transits(model),
        Some(ModelKind::Transit) => context_transit(model),
        Some(ModelKind::Moon) => context_moon(model),
        Some(ModelKind::Subject) => context_subject(model, false),
        Some(ModelKind::Point) => context_point(model),
        Some(ModelKind::Lunar) => context_lunar(model),
        Some(ModelKind::Aspect) => context_aspect(model, false, false),
        Some(ModelKind::Elements) => context_elements(model),
        Some(ModelKind::Qualities) => context_qualities(model),
        Some(ModelKind::Placement) => context_placement(model, false, None),
        Some(ModelKind::Houses) => context_houses(model, false),
        Some(ModelKind::SolarArc) => context_solar_arc(model),
        _ => {
            if let Ok(values) = model.cast::<PyList>() {
                if values.is_empty() {
                    return Err(PyTypeError::new_err(
                        "Cannot serialize an empty list: its element type is ambiguous. For an intentionally empty midpoints set call midpoints_to_context([]) directly.",
                    ));
                }
                for item in values.iter() {
                    if !matches!(model_kind(&item)?, Some(ModelKind::Midpoint)) {
                        return Err(unsupported(model));
                    }
                }
                return context_midpoints(model);
            }
            Err(unsupported(model))
        }
    }
}

/// Register direct typed converters; no object-policy dispatcher is retained.
pub(super) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(context_point, module)?)?;
    module.add_function(wrap_pyfunction!(context_lunar, module)?)?;
    module.add_function(wrap_pyfunction!(context_aspect, module)?)?;
    module.add_function(wrap_pyfunction!(context_placement, module)?)?;
    module.add_function(wrap_pyfunction!(context_houses, module)?)?;
    module.add_function(wrap_pyfunction!(context_elements, module)?)?;
    module.add_function(wrap_pyfunction!(context_qualities, module)?)?;
    module.add_function(wrap_pyfunction!(context_subject, module)?)?;
    module.add_function(wrap_pyfunction!(context_single, module)?)?;
    module.add_function(wrap_pyfunction!(context_dual, module)?)?;
    module.add_function(wrap_pyfunction!(context_transit, module)?)?;
    module.add_function(wrap_pyfunction!(context_transits, module)?)?;
    module.add_function(wrap_pyfunction!(context_moon, module)?)?;
    module.add_function(wrap_pyfunction!(context_solar_arc, module)?)?;
    module.add_function(wrap_pyfunction!(context_midpoints, module)?)?;
    module.add_function(wrap_pyfunction!(context_to_context, module)?)?;
    Ok(())
}
