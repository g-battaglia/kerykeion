//! One-pass canonical inputs and captured public symbols for typed Core reports.

use crate::convert::{core_error, extract_model};
use kerykeion_core::reports::report::{
    self, ReportGenerator, ReportModel, ReportSettings, data, presentation::PresentationLimit,
};
use kerykeion_core::sky::fixed_stars::FixedStarMetadata;
use kerykeion_core::subjects::chart_data::{AnySubject, ChartData, DualChartData, SingleChartData};
use kerykeion_core::subjects::context::ContextDuration;
use pyo3::exceptions::{PyIndexError, PyTypeError, PyValueError};
use pyo3::prelude::*;
use pyo3::sync::PyOnceLock;
use pyo3::types::{PyDateTime, PyDelta, PyDict, PyType};
use serde::de::DeserializeOwned;
use std::{collections::HashMap, sync::OnceLock};

#[derive(Clone, Copy)]
enum Kind {
    Subject,
    Single,
    Dual,
    Moon,
    Profections,
    Firdaria,
    Horary,
    Receptions,
    Dominants,
    Releasing,
}
static TYPES: PyOnceLock<Vec<(Kind, Py<PyType>)>> = PyOnceLock::new();
fn kind(value: &Bound<'_, PyAny>) -> PyResult<Kind> {
    let py = value.py();
    let types = TYPES.get_or_try_init(py, || {
        let module = py.import("kerykeion.schemas.models")?;
        [
            (Kind::Moon, "MoonPhaseOverviewModel"),
            (Kind::Profections, "ProfectionsModel"),
            (Kind::Firdaria, "FirdariaModel"),
            (Kind::Horary, "HoraryIndicatorsModel"),
            (Kind::Receptions, "MutualReceptionsModel"),
            (Kind::Dominants, "DominantsModel"),
            (Kind::Releasing, "ZodiacalReleasingModel"),
            (Kind::Subject, "AstrologicalSubjectModel"),
            (Kind::Subject, "CompositeSubjectModel"),
            (Kind::Subject, "PlanetReturnModel"),
            (Kind::Single, "SingleChartDataModel"),
            (Kind::Dual, "DualChartDataModel"),
        ]
        .into_iter()
        .map(|(kind, name)| Ok((kind, module.getattr(name)?.cast_into::<PyType>()?.unbind())))
        .collect::<PyResult<Vec<_>>>()
    })?;
    let actual = value.get_type();
    for (kind, class) in types {
        // SAFETY: all operands are live actual types; no metaclass callback runs.
        if unsafe {
            pyo3::ffi::PyType_IsSubtype(actual.as_type_ptr(), class.bind(py).as_type_ptr())
        } != 0
        {
            return Ok(*kind);
        }
    }
    Err(PyTypeError::new_err(format!(
        "Unsupported model type {}. Supported models: AstrologicalSubjectModel, CompositeSubjectModel, PlanetReturnModel, SingleChartDataModel, DualChartDataModel, MoonPhaseOverviewModel, ProfectionsModel, FirdariaModel, HoraryIndicatorsModel, MutualReceptionsModel, DominantsModel, ZodiacalReleasingModel.",
        actual.repr()?.to_string_lossy()
    )))
}

#[pyclass(frozen, skip_from_py_object, module = "kerykeion._native")]
#[derive(Clone, Copy)]
struct ReportState {
    kind: Kind,
    include: bool,
    limit: PresentationLimit,
}

/// Classify the public model and prepare its report presentation state.
#[pyfunction]
#[pyo3(signature = (*, model, include_aspects, max_aspects))]
fn report_initialize<'py>(
    model: &Bound<'py, PyAny>,
    include_aspects: bool,
    max_aspects: Option<i64>,
) -> PyResult<Bound<'py, PyDict>> {
    let kind = kind(model)?;
    let chart_type = match kind {
        Kind::Subject => "Subject".to_owned(),
        Kind::Single | Kind::Dual => model.getattr("chart_type")?.extract()?,
        Kind::Moon => "MoonPhaseOverview".into(),
        Kind::Profections => "Profections".into(),
        Kind::Firdaria => "Firdaria".into(),
        Kind::Horary => "HoraryIndicators".into(),
        Kind::Receptions => "MutualReceptions".into(),
        Kind::Dominants => "Dominants".into(),
        Kind::Releasing => "ZodiacalReleasing".into(),
    };
    let py = model.py();
    let fields = PyDict::new(py);
    fields.set_item("model", model)?;
    fields.set_item("chart_type", chart_type)?;
    fields.set_item(
        "_state",
        Py::new(
            py,
            ReportState {
                kind,
                include: include_aspects,
                limit: limit(max_aspects),
            },
        )?,
    )?;
    Ok(fields)
}

fn limit(value: Option<i64>) -> PresentationLimit {
    value.map_or(PresentationLimit::Unlimited, |value| {
        PresentationLimit::from_signed(value as isize)
    })
}
fn field<T: DeserializeOwned>(model: &Bound<'_, PyAny>, name: &str) -> PyResult<T> {
    extract_model(&model.getattr(name)?)
}
fn optional<T: DeserializeOwned>(model: &Bound<'_, PyAny>, name: &str) -> PyResult<Option<T>> {
    let value = model.getattr(name)?;
    if value.is_none() {
        Ok(None)
    } else {
        extract_model(&value).map(Some)
    }
}
fn clock(value: Bound<'_, PyAny>) -> PyResult<Option<data::Clock>> {
    if value.is_none() {
        return Ok(None);
    }
    let value = value.cast::<PyDateTime>()?;
    Ok(Some(data::Clock {
        hour: value.getattr("hour")?.extract()?,
        minute: value.getattr("minute")?.extract()?,
    }))
}
fn moon(model: &Bound<'_, PyAny>) -> PyResult<data::Moon> {
    let moon = field(model, "moon")?;
    let location = optional(model, "location")?;
    let sun = model.getattr("sun")?;
    let sun = if sun.is_none() {
        None
    } else {
        let duration = sun.getattr("day_length")?;
        let duration = if duration.is_none() {
            None
        } else {
            let value = duration.cast::<PyDelta>()?;
            Some(
                ContextDuration::from_components(
                    value.getattr("days")?.extract()?,
                    value.getattr("seconds")?.extract()?,
                    value.getattr("microseconds")?.extract()?,
                )
                .map_err(|error| core_error(model.py(), error))?
                .native(),
            )
        };
        Some(data::Sun {
            sunrise: clock(sun.getattr("sunrise")?)?,
            sunset: clock(sun.getattr("sunset")?)?,
            solar_noon: clock(sun.getattr("solar_noon")?)?,
            day_length: duration,
            position: optional(&sun, "position")?,
            next_solar_eclipse: optional(&sun, "next_solar_eclipse")?,
        })
    };
    Ok(data::Moon {
        datestamp: model.getattr("datestamp")?.extract()?,
        moon,
        location,
        sun,
    })
}
fn chart(model: &Bound<'_, PyAny>, single: bool) -> PyResult<ChartData> {
    let first = crate::chart_factory::subject(&model.getattr(if single {
        "subject"
    } else {
        "first_subject"
    })?)?;
    let chart_type = field(model, "chart_type")?;
    let aspects = field(model, "aspects")?;
    let element_distribution = field(model, "element_distribution")?;
    let quality_distribution = field(model, "quality_distribution")?;
    let active_points = field(model, "active_points")?;
    let active_aspects = field(model, "active_aspects")?;
    if single {
        let single_return_type = first.as_ref().return_type();
        Ok(ChartData::CanonicalSingle(Box::new(SingleChartData {
            chart_type,
            subject: first,
            aspects,
            element_distribution,
            quality_distribution,
            angularities: field(model, "angularities")?,
            stelliums: field(model, "stelliums")?,
            active_points,
            active_aspects,
            single_return_type,
            composite_info: None,
        })))
    } else {
        let second = crate::chart_factory::subject(&model.getattr("second_subject")?)?;
        let first_return_type = first.as_ref().return_type();
        let second_return_type = second.as_ref().return_type();
        Ok(ChartData::CanonicalDual(Box::new(DualChartData {
            chart_type,
            first_subject: first,
            second_subject: second,
            aspects,
            house_comparison: field(model, "house_comparison")?,
            relationship_score: field(model, "relationship_score")?,
            element_distribution,
            quality_distribution,
            first_subject_angularities: field(model, "first_subject_angularities")?,
            first_subject_stelliums: field(model, "first_subject_stelliums")?,
            second_subject_angularities: field(model, "second_subject_angularities")?,
            second_subject_stelliums: field(model, "second_subject_stelliums")?,
            active_points,
            active_aspects,
            first_return_type,
            second_return_type,
        })))
    }
}
enum Input {
    Subject(AnySubject),
    Chart(ChartData),
    Technique(Box<data::Technique>),
}
fn input(model: &Bound<'_, PyAny>, kind: Kind) -> PyResult<Input> {
    Ok(match kind {
        Kind::Subject => Input::Subject(crate::chart_factory::subject(model)?),
        Kind::Single => Input::Chart(chart(model, true)?),
        Kind::Dual => Input::Chart(chart(model, false)?),
        Kind::Moon => Input::Technique(Box::new(data::Technique::Moon(moon(model)?))),
        Kind::Profections => Input::Technique(Box::new(data::Technique::Profections(
            extract_model(model)?,
        ))),
        Kind::Firdaria => {
            Input::Technique(Box::new(data::Technique::Firdaria(extract_model(model)?)))
        }
        Kind::Horary => Input::Technique(Box::new(data::Technique::Horary(extract_model(model)?))),
        Kind::Receptions => {
            Input::Technique(Box::new(data::Technique::Receptions(extract_model(model)?)))
        }
        Kind::Dominants => {
            Input::Technique(Box::new(data::Technique::Dominants(extract_model(model)?)))
        }
        Kind::Releasing => {
            Input::Technique(Box::new(data::Technique::Releasing(extract_model(model)?)))
        }
    })
}
impl Input {
    fn model(&self) -> ReportModel<'_> {
        match self {
            Self::Subject(AnySubject::Dated(model)) => ReportModel::Subject(model),
            Self::Subject(AnySubject::Composite(model)) => ReportModel::Composite(model),
            Self::Subject(AnySubject::Return(model)) => ReportModel::Return(model),
            Self::Chart(ChartData::CanonicalSingle(model)) => {
                ReportModel::CanonicalSingleChart(model)
            }
            Self::Chart(ChartData::CanonicalDual(model)) => ReportModel::CanonicalDualChart(model),
            Self::Chart(ChartData::Single(model)) => ReportModel::SingleChart(model),
            Self::Chart(ChartData::Dual(model)) => ReportModel::DualChart(model),
            Self::Technique(model) => ReportModel::Technique(model),
        }
    }
}
static CATALOG: OnceLock<Vec<FixedStarMetadata>> = OnceLock::new();
fn catalog() -> &'static [FixedStarMetadata] {
    CATALOG.get_or_init(|| {
        crate::session::fixed_star_catalog_metadata()
            .into_iter()
            .map(|(name, nomenclature, hip, magnitude)| {
                FixedStarMetadata::new(&name, Some(hip), Some(&nomenclature), Some(magnitude))
            })
            .collect()
    })
}
fn table_error(error: report::table::TableError) -> PyErr {
    match error {
        report::table::TableError::InconsistentLines => PyIndexError::new_err(error.to_string()),
        report::table::TableError::MissingCompositeSubject => {
            PyValueError::new_err(error.to_string())
        }
        report::table::TableError::InvalidModel => PyTypeError::new_err(error.to_string()),
    }
}

#[derive(pyo3::FromPyObject)]
#[pyo3(from_item_all)]
struct ReportRequest<'py> {
    state: Bound<'py, ReportState>,
    model: Bound<'py, PyAny>,
    chart_type: Option<String>,
    include_aspects: Option<bool>,
    max_aspects: Option<i64>,
    aspect_symbols: HashMap<String, String>,
    movement_symbols: HashMap<String, String>,
    horary_labels: HashMap<String, String>,
}

impl<'py> ReportRequest<'py> {
    fn extract(py: Python<'py>, request: Option<&Bound<'py, PyDict>>) -> PyResult<Self> {
        let fields = [
            "state",
            "model",
            "chart_type",
            "include_aspects",
            "max_aspects",
            "aspect_symbols",
            "movement_symbols",
            "horary_labels",
        ];
        crate::convert::request::extract(py, request, &fields, &fields)
    }
}

fn format_report(request: ReportRequest<'_>) -> PyResult<String> {
    let ReportRequest {
        state,
        model,
        chart_type,
        include_aspects,
        max_aspects,
        aspect_symbols,
        movement_symbols,
        horary_labels,
    } = request;
    let state = *state.borrow();
    let input = input(&model, state.kind)?;
    let mut generator = ReportGenerator::with_presentation_limit(
        input.model(),
        include_aspects.unwrap_or(state.include),
        max_aspects
            .map(|value| limit(Some(value)))
            .unwrap_or(state.limit),
    )
    .with_chart_type(chart_type.as_deref().unwrap_or(""))
    .with_settings(ReportSettings {
        aspect_symbols: Some(&aspect_symbols),
        movement_symbols: Some(&movement_symbols),
        horary_labels: Some(&horary_labels),
    });
    if generator.needs_catalog_metadata() {
        generator = generator.with_catalog_metadata(catalog());
    }
    generator.generate_report(None, None).map_err(table_error)
}

#[pyfunction]
#[pyo3(signature = (**request))]
fn report_generate<'py>(py: Python<'py>, request: Option<&Bound<'py, PyDict>>) -> PyResult<String> {
    format_report(ReportRequest::extract(py, request)?)
}

#[pyfunction]
#[pyo3(signature = (**request))]
fn report_print<'py>(py: Python<'py>, request: Option<&Bound<'py, PyDict>>) -> PyResult<()> {
    let report = format_report(ReportRequest::extract(py, request)?)?;
    // The caller may install a public output stream. Transport only Core text;
    // keep that stream and its actual write failures at the boundary.
    let output = py.import("sys")?.getattr("stdout")?;
    output.call_method1("write", (report,))?;
    output.call_method1("write", ("\n",))?;
    Ok(())
}

pub(super) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(report_initialize, module)?)?;
    module.add_function(wrap_pyfunction!(report_generate, module)?)?;
    module.add_function(wrap_pyfunction!(report_print, module)?)?;
    Ok(())
}
