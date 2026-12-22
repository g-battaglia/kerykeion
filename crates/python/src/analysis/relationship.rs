//! Typed relationship factory state, public model conversion and log projection.

use crate::convert::{callback_error, core_error, extract_model, validate_fields};
use kerykeion_core::analysis::aspects::{ActiveAspectConfig, AspectFrame};
use kerykeion_core::analysis::relationship::v2::{self, DiscepoloPositions};
use kerykeion_core::analysis::relationship::{
    PreparedRelationshipScore, RelationshipScoreEvent,
    RelationshipScoreFactoryV1 as RelationshipScoreFactory, RelationshipScoreModelFields,
    RelationshipScoreSettings, RelationshipSunInput,
};
use kerykeion_core::foundation::{models::Subject, points::AstrologicalPoint};
use pyo3::exceptions::{PyOverflowError, PyRuntimeError};
use pyo3::prelude::*;
use pyo3::types::{
    PyBool, PyBytes, PyDict, PyFloat, PyInt, PyList, PyMapping, PySequence, PyString, PyTuple,
};
use std::sync::Arc;

mod snapshot;
pub(crate) use snapshot::copy_subject;

/// The two detached Pydantic snapshots already own all fields needed by public
/// getters. Keep just the fixed scoring inputs here, not a second pair of charts.
struct V2Inputs {
    /// Absolute tropical longitudes in degrees, in subject order.
    positions: [DiscepoloPositions; 2],
    /// Original names for the score's reproducibility metadata.
    names: [String; 2],
}

/// A factory always owns exactly one prepared scoring profile.
///
/// An owned handle lets the caller release the Python borrow before callbacks.
#[derive(Clone)]
enum ScoringInputs {
    /// Constructor-time aspects, scored against current Sun values.
    V1(Arc<PreparedRelationshipScore>),
    /// Fixed coordinates from the two independent subject snapshots.
    V2(Arc<V2Inputs>),
}

/// The two Python references may be cleared by cyclic garbage collection.
#[pyclass(module = "kerykeion._native")]
struct RelationshipState {
    /// Profile and native inputs selected at construction.
    inputs: ScoringInputs,
    /// Live V1 reference or private V2 copy of the first subject.
    first: Option<Py<PyAny>>,
    /// Live V1 reference or private V2 copy of the second subject.
    second: Option<Py<PyAny>>,
}
#[pymethods]
impl RelationshipState {
    /// Visit both subject references for Python's cyclic garbage collector.
    fn __traverse__(&self, visit: pyo3::gc::PyVisit<'_>) -> Result<(), pyo3::gc::PyTraverseError> {
        if let Some(first) = &self.first {
            visit.call(first)?;
        }
        if let Some(second) = &self.second {
            visit.call(second)?;
        }
        Ok(())
    }

    /// Release both subject references when breaking a reference cycle.
    fn __clear__(&mut self) {
        self.first = None;
        self.second = None;
    }

    /// Return the first subject under the selected profile's ownership policy.
    #[getter]
    fn first_subject(&self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        self.subject(py, self.first.as_ref())
    }
    /// Return the second subject under the selected profile's ownership policy.
    #[getter]
    fn second_subject(&self, py: Python<'_>) -> PyResult<Py<PyAny>> {
        self.subject(py, self.second.as_ref())
    }
    /// Replace the first live V1 subject without rebuilding its prepared aspects.
    #[setter]
    fn set_first_subject(&mut self, value: Py<PyAny>) -> PyResult<()> {
        self.require_mutable_subjects()?;
        self.first = Some(value);
        Ok(())
    }
    /// Replace the second live V1 subject without rebuilding its prepared aspects.
    #[setter]
    fn set_second_subject(&mut self, value: Py<PyAny>) -> PyResult<()> {
        self.require_mutable_subjects()?;
        self.second = Some(value);
        Ok(())
    }
}

impl RelationshipState {
    /// V1 exposes its live input; V2 returns a fresh independent snapshot.
    fn subject(&self, py: Python<'_>, original: Option<&Py<PyAny>>) -> PyResult<Py<PyAny>> {
        let original = original.ok_or_else(|| {
            PyRuntimeError::new_err("relationship score factory is not initialized")
        })?;
        match self.inputs {
            ScoringInputs::V1(_) => Ok(original.clone_ref(py)),
            ScoringInputs::V2(_) => copy_subject(original.bind(py)),
        }
    }

    /// Reject reassignment before changing either V2 snapshot.
    fn require_mutable_subjects(&self) -> PyResult<()> {
        if matches!(self.inputs, ScoringInputs::V2(_)) {
            return Err(pyo3::exceptions::PyAttributeError::new_err(
                "V2 subject snapshots are read-only",
            ));
        }
        Ok(())
    }
}

/// Preserve which metadata fields the canonical factory explicitly supplies.
/// Policy defaults remain visible in dumps without becoming `model_fields_set` entries.
pub(crate) fn v2_fields<'py>(
    py: Python<'py>,
    score: &kerykeion_core::analysis::relationship::RelationshipScore,
) -> PyResult<Bound<'py, PyDict>> {
    let fields = pythonize::pythonize(py, score)?.cast_into::<PyDict>()?;
    let metadata = fields
        .get_item("metadata")?
        .ok_or_else(|| PyRuntimeError::new_err("V2 result is missing policy metadata"))?
        .cast_into::<PyDict>()?;
    let metadata = crate::convert::construct_model(
        py,
        "ScoreMetadataV2Model",
        &metadata,
        Some(&[
            "aspect_orbs",
            "point_awards",
            "tight_orb",
            "wrap_threshold",
            "evaluated_pairs",
        ]),
    )?;
    fields.set_item("metadata", metadata)?;
    Ok(fields)
}

/// Select a stored result by its declared extension fields before union parsing.
/// Invalid V2 metadata must not be silently admitted by the legacy union arm.
#[pyfunction]
#[pyo3(signature = (*, value))]
fn relationship_score_model<'py>(value: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
    if let Ok(fields) = value.cast::<PyDict>() {
        for name in [
            "contacts",
            "destiny_bonus_awarded",
            "destiny_bonus_suppressed",
            "metadata",
            "positions",
            "subject_names",
        ] {
            if fields.contains(name)? {
                return crate::convert::validate_fields(
                    value.py(),
                    "RelationshipScoreV2Model",
                    value,
                );
            }
        }
    }
    Ok(value.clone())
}

/// Construct independent public snapshots without dropping field-set metadata.
fn v2_result<'py>(
    state: &Bound<'py, RelationshipState>,
    inputs: &V2Inputs,
) -> PyResult<Bound<'py, PyAny>> {
    let py = state.py();
    // Avoid serializing native subject trees that would immediately be replaced.
    let score = v2::score_positions(
        inputs.positions[0],
        inputs.positions[1],
        [&inputs.names[0], &inputs.names[1]],
    )
    .map_err(|error| core_error(py, error))?;
    let (first, second) = {
        let state = state.try_borrow()?;
        (state.first_subject(py)?, state.second_subject(py)?)
    };
    let fields = v2_fields(py, &score)?;
    fields.set_item("subjects", PyList::new(py, [first, second])?)?;
    crate::convert::validate_fields(py, "RelationshipScoreV2Model", fields.as_any())
}

/// Read the fixed profile directly from a mapping or a subject snapshot. Both
/// entry points reject boolean and string coercion before conversion to f64.
fn read_positions<'py>(
    py: Python<'py>,
    read: impl Fn(&str, &str) -> PyResult<Bound<'py, PyAny>>,
) -> PyResult<DiscepoloPositions> {
    let longitude = |name: &str, field: &str| -> PyResult<f64> {
        let value = read(name, field)?;
        if value.is_instance_of::<PyBool>()
            || !(value.is_instance_of::<PyInt>() || value.is_instance_of::<PyFloat>())
        {
            return Err(core_error(
                py,
                kerykeion_core::KerykeionError::InvalidConfiguration(format!(
                    "Invalid {name} longitude: {}.",
                    value.repr()?.to_str()?
                )),
            ));
        }
        // Python integers are unbounded. A value too large for binary64 is
        // necessarily outside the longitude domain, not an engine failure.
        value.extract::<f64>().map_err(|error| {
            if !error.is_instance_of::<PyOverflowError>(py) {
                return error;
            }
            let invalid = core_error(
                py,
                kerykeion_core::KerykeionError::InvalidConfiguration(format!(
                    "Invalid {name} longitude; expected finite degrees in [0, 360)."
                )),
            );
            invalid.set_cause(py, Some(error));
            invalid
        })
    };
    Ok(DiscepoloPositions {
        sun: longitude("Sun", "sun")?,
        moon: longitude("Moon", "moon")?,
        ascendant: longitude("Ascendant", "ascendant")?,
        venus: longitude("Venus", "venus")?,
        mars: longitude("Mars", "mars")?,
    })
}

/// Read the five longitudes without synthesizing missing mapping entries.
fn positions(value: &Bound<'_, PyAny>) -> PyResult<DiscepoloPositions> {
    let py = value.py();
    let failure = |message: String| {
        core_error(
            py,
            kerykeion_core::KerykeionError::InvalidConfiguration(message),
        )
    };
    let missing = |name: &str| failure(format!("Discepolo v2 requires {name} in both subjects."));
    if let Ok(dict) = value.cast_exact::<PyDict>() {
        return read_positions(py, |name, _| {
            dict.get_item(name)?.ok_or_else(|| missing(name))
        });
    }
    let mapping = value
        .cast::<PyMapping>()
        .map_err(|_| failure("Discepolo v2 positions must map point names to degrees.".into()))?;
    read_positions(py, |name, _| {
        // Missing keys must not invoke a defaultdict's factory, and an
        // exception reading a present key is not a missing-point error.
        if !mapping.contains(name)? {
            return Err(missing(name));
        }
        mapping.get_item(name)
    })
}

/// Read longitudes in degrees and require every scoring point to be active.
fn subject_positions(subject: &Bound<'_, PyAny>) -> PyResult<DiscepoloPositions> {
    let py = subject.py();
    let coordinates = read_positions(py, |name, field| {
        let point = subject.getattr(field)?;
        if point.is_none() {
            return Err(core_error(
                py,
                kerykeion_core::KerykeionError::InvalidConfiguration(format!(
                    "Discepolo v2 requires {name} in both subjects' active_points."
                )),
            ));
        }
        point.getattr("abs_pos")
    })?;
    let active = extract_model::<Vec<AstrologicalPoint>>(&subject.getattr("active_points")?)?;
    coordinates
        .validate_for_subject(&active)
        .map_err(|error| core_error(py, error))?;
    Ok(coordinates)
}

/// Return validated longitudes in profile order without computing a score.
#[pyfunction]
#[pyo3(signature = (*, values))]
fn relationship_validate_positions<'py>(values: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
    let py = values.py();
    let coordinates = positions(values)?;
    coordinates
        .validate()
        .map_err(|error| core_error(py, error))?;
    Ok(pythonize::pythonize(py, &coordinates)?)
}

/// The public default is a tuple, but 6.1.1 also accepts other two-name
/// sequences. Do not accept strings, mappings or arbitrary iterators.
fn score_names(value: &Bound<'_, PyAny>) -> PyResult<(String, String)> {
    let invalid = || {
        core_error(
            value.py(),
            kerykeion_core::KerykeionError::InvalidConfiguration(
                "Exactly two string subject names are required.".into(),
            ),
        )
    };
    if value.is_exact_instance_of::<PyTuple>() {
        return value.extract().map_err(|_| invalid());
    }
    if value.is_instance_of::<PyString>() || value.is_instance_of::<PyBytes>() {
        return Err(invalid());
    }
    let sequence = value.cast::<PySequence>().map_err(|_| invalid())?;
    if sequence.len()? != 2 {
        return Err(invalid());
    }
    let name = |index| {
        sequence
            .get_item(index)?
            .extract::<String>()
            .map_err(|_| invalid())
    };
    Ok((name(0)?, name(1)?))
}

/// Score two position mappings and validate the resulting public V2 model.
#[pyfunction]
#[pyo3(signature = (*, first, second, subject_names))]
fn relationship_score_positions<'py>(
    first: &Bound<'py, PyAny>,
    second: &Bound<'py, PyAny>,
    subject_names: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let py = first.py();
    let names = score_names(subject_names)?;
    let score = v2::score_positions(positions(first)?, positions(second)?, [&names.0, &names.1])
        .map_err(|error| core_error(py, error))?;
    let fields = v2_fields(py, &score)?;
    crate::convert::validate_fields(py, "RelationshipScoreV2Model", fields.as_any())
}

/// Prepare the requested profile, checking V2 frames before reading coordinates.
#[pyfunction]
#[pyo3(signature = (*, factory, first, second, major, axis, version, active))]
fn relationship_score_initialize_selected<'py>(
    factory: &Bound<'py, PyAny>,
    first: &Bound<'py, PyAny>,
    second: &Bound<'py, PyAny>,
    major: Option<bool>,
    axis: Option<f64>,
    version: &str,
    active: &Bound<'py, PyAny>,
) -> PyResult<()> {
    let py = factory.py();
    let version = kerykeion_core::analysis::relationship::ScoreVersion::parse(version)
        .map_err(|error| core_error(py, error))?;
    if version == kerykeion_core::analysis::relationship::ScoreVersion::V1 {
        return relationship_score_initialize(
            factory,
            first,
            second,
            major.unwrap_or(true),
            axis,
            active,
        );
    }
    if major.is_some() || axis.is_some() {
        return Err(core_error(py, kerykeion_core::KerykeionError::InvalidConfiguration(
            "use_only_major_aspects and axis_orb_limit require score_version='v1'; V2 uses a fixed profile.".into(),
        )));
    }
    relationship_score_initialize_v2(factory, first, second)
}

/// Validate the fixed V2 profile and snapshot both canonical subjects.
#[pyfunction]
#[pyo3(signature = (*, factory, first, second))]
fn relationship_score_initialize_v2<'py>(
    factory: &Bound<'py, PyAny>,
    first: &Bound<'py, PyAny>,
    second: &Bound<'py, PyAny>,
) -> PyResult<()> {
    let py = factory.py();
    let class = py
        .import("kerykeion.schemas.models")?
        .getattr("AstrologicalSubjectModel")?;
    for subject in [first, second] {
        if !subject.is_instance(&class)? {
            return Err(core_error(
                py,
                kerykeion_core::KerykeionError::InvalidConfiguration(
                    "Discepolo v2 requires two AstrologicalSubjectModel instances.".into(),
                ),
            ));
        }
    }
    // Validate frames first, then score only from the detached snapshots.
    v2::require_score_frame(
        extract_model::<AspectFrame>(first)?,
        extract_model::<AspectFrame>(second)?,
    )
    .map_err(|error| core_error(py, error))?;
    let original_first = copy_subject(first)?;
    let original_second = copy_subject(second)?;
    let first = original_first.bind(py);
    let second = original_second.bind(py);
    let positions = [subject_positions(first)?, subject_positions(second)?];
    let names = [
        first.getattr("name")?.extract()?,
        second.getattr("name")?.extract()?,
    ];
    factory.setattr(
        "_state",
        RelationshipState {
            inputs: ScoringInputs::V2(Arc::new(V2Inputs { positions, names })),
            first: Some(original_first),
            second: Some(original_second),
        },
    )
}

/// Map non-model argument admission to the public Kerykeion frame diagnostic.
pub(crate) fn require_subject_models(
    first: &Bound<'_, PyAny>,
    second: &Bound<'_, PyAny>,
) -> PyResult<()> {
    let mut missing = Vec::new();
    for value in [first, second] {
        if crate::convert::models::declared_fields(value)?.is_none() {
            missing.push(value.get_type().name()?.to_str()?.to_owned());
        }
    }
    if !missing.is_empty() {
        let names = missing
            .iter()
            .map(|name| kerykeion_core::foundation::utilities::python_repr_str(name))
            .collect::<Vec<_>>()
            .join(", ");
        return Err(core_error(
            first.py(),
            kerykeion_core::KerykeionError::InvalidConfiguration(format!(
                "require_same_frame: input(s) of type [{names}] do not expose the chart frame attributes (zodiac_type/perspective_type); expected astrological subject models."
            )),
        ));
    }
    Ok(())
}

/// Convert admitted public subjects for V1 aspect preparation.
fn subjects(first: &Bound<'_, PyAny>, second: &Bound<'_, PyAny>) -> PyResult<(Subject, Subject)> {
    require_subject_models(first, second)?;
    Ok((extract_model(first)?, extract_model(second)?))
}

/// Capture only the current stored Sun components used by the prepared score.
/// The original subject models stay with the owner and returned public model.
fn current_sun(value: &Bound<'_, PyAny>) -> PyResult<Option<RelationshipSunInput>> {
    let sun = value.getattr("sun")?;
    if sun.is_none() {
        return Ok(None);
    }
    let fields = PyDict::new(value.py());
    for name in ["quality", "sign"] {
        fields.set_item(name, sun.getattr(name)?)?;
    }
    extract_model(fields.as_any()).map(Some)
}

/// Relay a Core aspect diagnostic to the Python logger.
fn aspect_diagnostic(
    py: Python<'_>,
    diagnostic: kerykeion_core::analysis::aspects::AspectDiagnostic,
) -> PyResult<()> {
    use kerykeion_core::analysis::aspects::{
        AspectDiagnosticArguments as Arguments, AspectDiagnosticLevel as Level,
    };
    let logger = crate::diagnostics::python_logger(py, diagnostic.logger)?;
    let method = match diagnostic.level {
        Level::Debug => "debug",
        Level::Warning => "warning",
    };
    match diagnostic.arguments {
        Arguments::None => {
            logger.call_method1(method, (diagnostic.message,))?;
        }
        Arguments::Name(name) => {
            logger.call_method1(method, (diagnostic.message, name))?;
        }
        Arguments::Names(names) => {
            logger.call_method1(method, (diagnostic.message, names))?;
        }
    }
    Ok(())
}

/// Prepare V1 aspects while retaining both live subject references.
#[pyfunction]
#[pyo3(signature = (*, factory, first, second, major, axis, active))]
fn relationship_score_initialize<'py>(
    factory: &Bound<'py, PyAny>,
    first: &Bound<'py, PyAny>,
    second: &Bound<'py, PyAny>,
    major: bool,
    axis: Option<f64>,
    active: &Bound<'py, PyAny>,
) -> PyResult<()> {
    let py = factory.py();
    let (first_value, second_value) = subjects(first, second)?;
    kerykeion_core::analysis::aspects::require_same_frame(&first_value, &second_value)
        .map_err(|error| core_error(py, error))?;
    let active = active
        .try_iter()?
        .map(|value| {
            let value = value?;
            Ok(ActiveAspectConfig {
                name: value.get_item("name")?.extract()?,
                orb: value.get_item("orb")?.extract()?,
            })
        })
        .collect::<PyResult<Vec<_>>>()?;
    let diagnostic = |record| aspect_diagnostic(py, record).map_err(callback_error);
    let prepared = RelationshipScoreFactory::with_active_aspects_and_diagnostics(
        &first_value,
        &second_value,
        major,
        axis,
        &active,
        &diagnostic,
    )
    .map_err(|error| core_error(py, error))?
    .into_prepared();
    factory.setattr(
        "_state",
        RelationshipState {
            inputs: ScoringInputs::V1(Arc::new(prepared)),
            first: Some(first.clone().unbind()),
            second: Some(second.clone().unbind()),
        },
    )?;
    factory.setattr("use_only_major_aspects", major)?;
    factory.setattr("score_value", 0)?;
    factory.setattr("relationship_score_description", "Minimal")?;
    factory.setattr("is_destiny_sign", false)?;
    factory.setattr("relationship_score_aspects", PyList::empty(py))?;
    factory.setattr("score_breakdown", PyList::empty(py))
}

/// Validate the actual V1 result with the canonical public declaration.
pub(crate) fn validate_v1_score<'py>(
    py: Python<'py>,
    score: &RelationshipScoreModelFields<'_>,
    first: &Bound<'py, PyAny>,
    second: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let fields = pythonize::pythonize(py, score)?.cast_into::<PyDict>()?;
    fields.set_item("subjects", PyList::new(py, [first, second])?)?;
    validate_fields(py, "RelationshipScoreModel", fields.as_any())
}

/// Factory state and V1 settings forwarded by the Python facade.
#[derive(pyo3::FromPyObject)]
#[pyo3(from_item_all)]
struct RelationshipScoreComputeRequest<'py> {
    /// Destination for V1 result attributes before logging callbacks.
    factory: Bound<'py, PyAny>,
    /// Prepared inputs and the two public subject handles.
    state: Bound<'py, RelationshipState>,
    /// Whether to restrict scoring to major aspects.
    major: Bound<'py, PyAny>,
    /// Aspect names admitted by the major-only filter.
    major_aspects: Bound<'py, PyAny>,
    /// Ordered descriptions and their upper score limits.
    score_mapping: Bound<'py, PyAny>,
    /// Bonus for matching Sun sign qualities.
    destiny_sign_points: i64,
    /// Inclusive limit for a high-precision aspect, in degrees.
    high_precision_orbit_threshold: f64,
    /// Award for a qualifying major contact inside the limit.
    major_points_high_precision: i64,
    /// Award for the same contact outside the limit.
    major_points_standard: i64,
    /// Award for remaining Sun–Sun and Sun–Moon contacts.
    minor_points: i64,
    /// Award for each Sun–Ascendant contact.
    sun_ascendant_points: i64,
    /// Award for each Moon–Ascendant contact.
    moon_ascendant_points: i64,
    /// Award for each Venus–Mars contact.
    venus_mars_points: i64,
}

/// Read the complete V1 scoring settings supplied by the Python facade.
#[pyfunction]
#[pyo3(signature = (**request))]
fn relationship_score_compute<'py>(
    request_python: pyo3::Python<'py>,
    request: Option<&pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> PyResult<Bound<'py, PyAny>> {
    let request = crate::convert::request::extract_complete::<RelationshipScoreComputeRequest<'py>>(
        request_python,
        request,
        &[
            "factory",
            "state",
            "major",
            "major_aspects",
            "score_mapping",
            "destiny_sign_points",
            "high_precision_orbit_threshold",
            "major_points_high_precision",
            "major_points_standard",
            "minor_points",
            "sun_ascendant_points",
            "moon_ascendant_points",
            "venus_mars_points",
        ],
    )?;
    compute_relationship_score(request)
}

/// Project the selected score, retaining V1 diagnostic order for delivery.
fn compute_relationship_score<'py>(
    request: RelationshipScoreComputeRequest<'py>,
) -> PyResult<Bound<'py, PyAny>> {
    let RelationshipScoreComputeRequest {
        factory,
        state,
        major,
        major_aspects,
        score_mapping,
        destiny_sign_points,
        high_precision_orbit_threshold,
        major_points_high_precision,
        major_points_standard,
        minor_points,
        sun_ascendant_points,
        moon_ascendant_points,
        venus_mars_points,
    } = request;
    let py = state.py();
    let inputs = state.try_borrow()?.inputs.clone();
    let prepared = match inputs {
        ScoringInputs::V1(prepared) => prepared,
        ScoringInputs::V2(factory) => return v2_result(&state, &factory),
    };
    let (first, second) = {
        let state = state.try_borrow()?;
        (state.first_subject(py)?, state.second_subject(py)?)
    };
    let first = first.into_bound(py);
    let second = second.into_bound(py);
    let major = major.extract()?;
    let settings = RelationshipScoreSettings {
        destiny_sign_points,
        high_precision_orbit_threshold,
        major_points_high_precision,
        major_points_standard,
        minor_points,
        sun_ascendant_points,
        moon_ascendant_points,
        venus_mars_points,
        major_aspects: major_aspects.extract()?,
        score_mapping: score_mapping.extract()?,
    };
    require_subject_models(&first, &second)?;
    let (score, events) = prepared
        .score_from_suns_for_model(
            current_sun(&first)?,
            current_sun(&second)?,
            major,
            &settings,
        )
        .map_err(|error| core_error(py, error))?;
    let result = validate_v1_score(py, &score, &first, &second)?;
    // Finish all fallible conversions before publishing results. Each debug
    // callback must observe the new values, including on reentrant scoring.
    let messages = v1_messages(py, &score, events)?;
    let aspects = copy_score_list(&result, "aspects")?;
    let breakdown = copy_score_list(&result, "score_breakdown")?;
    factory.setattr("score_value", score.score_value())?;
    factory.setattr("relationship_score_description", score.score_description)?;
    factory.setattr("is_destiny_sign", score.is_destiny_sign())?;
    factory.setattr("relationship_score_aspects", aspects)?;
    factory.setattr("score_breakdown", breakdown)?;
    if !messages.is_empty() {
        let logging = py.import("logging")?;
        for message in messages {
            logging.call_method1("debug", message.bind(py))?;
        }
    }
    Ok(result)
}

/// Share validated elements while keeping independent public V1 containers.
fn copy_score_list<'py>(
    result: &Bound<'py, PyAny>,
    attribute: &str,
) -> PyResult<Bound<'py, PyList>> {
    let values = PyList::empty(result.py());
    for item in result.getattr(attribute)?.try_iter()? {
        values.append(item?)?;
    }
    Ok(values)
}

/// Bind ordered V1 diagnostics to their scored aspects without emitting them.
fn v1_messages(
    py: Python<'_>,
    score: &RelationshipScoreModelFields<'_>,
    events: Vec<RelationshipScoreEvent>,
) -> PyResult<Vec<Py<PyTuple>>> {
    let mut messages = Vec::with_capacity(events.len());
    for event in events {
        let message = match event {
            RelationshipScoreEvent::Destiny { points, total } => (
                "Destiny sign found, adding %d points, total score: %d",
                points,
                total,
            )
                .into_pyobject(py)?,
            RelationshipScoreEvent::Aspect {
                index,
                points,
                total,
                count,
            } => {
                let aspect = score.aspects().get(index).ok_or_else(|| {
                    PyRuntimeError::new_err("relationship log aspect index is invalid")
                })?;
                (
                    "%s-%s aspect: %s with orbit %s degrees, adding %d points, total score: %d, total aspects: %d",
                    &aspect.p1_name, &aspect.p2_name, &aspect.aspect, aspect.orbit, points, total, count,
                ).into_pyobject(py)?
            }
        };
        messages.push(message.unbind());
    }
    Ok(messages)
}

/// Delay legacy scalar extraction until the selected profile actually uses it.
#[pyfunction]
#[pyo3(signature = (*, factory, state, settings, major_aspects, score_mapping))]
fn relationship_score_compute_selected<'py>(
    factory: Bound<'py, PyAny>,
    state: &Bound<'py, RelationshipState>,
    settings: &Bound<'py, PyAny>,
    major_aspects: Bound<'py, PyAny>,
    score_mapping: Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let inputs = state.try_borrow()?.inputs.clone();
    if let ScoringInputs::V2(factory) = inputs {
        return v2_result(state, &factory);
    }
    let major = factory
        .getattr_opt("use_only_major_aspects")?
        .unwrap_or_else(|| state.py().None().into_bound(state.py()));
    let (destiny, threshold, high, standard, minor, sun_axis, moon_axis, venus_mars): (
        i64,
        f64,
        i64,
        i64,
        i64,
        i64,
        i64,
        i64,
    ) = settings.extract()?;
    compute_relationship_score(RelationshipScoreComputeRequest {
        factory,
        state: state.clone(),
        major,
        major_aspects,
        score_mapping,
        destiny_sign_points: destiny,
        high_precision_orbit_threshold: threshold,
        major_points_high_precision: high,
        major_points_standard: standard,
        minor_points: minor,
        sun_ascendant_points: sun_axis,
        moon_ascendant_points: moon_axis,
        venus_mars_points: venus_mars,
    })
}

/// Return a fresh copy of the requested V2 subject.
#[pyfunction]
#[pyo3(signature = (*, state, second))]
fn relationship_score_subject_v2(
    state: PyRef<'_, RelationshipState>,
    second: bool,
) -> PyResult<Py<PyAny>> {
    if !matches!(state.inputs, ScoringInputs::V2(_)) {
        return Err(PyRuntimeError::new_err("expected V2 relationship state"));
    }
    if second {
        state.second_subject(state.py())
    } else {
        state.first_subject(state.py())
    }
}

/// Score the fixed V2 profile without reading any legacy scoring settings.
#[pyfunction]
#[pyo3(signature = (*, state))]
fn relationship_score_compute_v2<'py>(
    state: &Bound<'py, RelationshipState>,
) -> PyResult<Bound<'py, PyAny>> {
    let ScoringInputs::V2(inputs) = state.try_borrow()?.inputs.clone() else {
        return Err(PyRuntimeError::new_err("expected V2 relationship state"));
    };
    v2_result(state, &inputs)
}

/// Register the relationship score entry points and opaque state types.
pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_class::<RelationshipState>()?;
    module.add_function(wrap_pyfunction!(relationship_score_initialize_v2, module)?)?;
    module.add_function(wrap_pyfunction!(relationship_score_subject_v2, module)?)?;
    module.add_function(wrap_pyfunction!(relationship_score_compute_v2, module)?)?;
    module.add_function(wrap_pyfunction!(relationship_score_initialize, module)?)?;
    module.add_function(wrap_pyfunction!(relationship_score_compute, module)?)?;
    module.add_function(wrap_pyfunction!(relationship_validate_positions, module)?)?;
    module.add_function(wrap_pyfunction!(relationship_score_positions, module)?)?;
    module.add_function(wrap_pyfunction!(relationship_score_model, module)?)?;
    module.add_function(wrap_pyfunction!(
        relationship_score_compute_selected,
        module
    )?)?;
    module.add_function(wrap_pyfunction!(
        relationship_score_initialize_selected,
        module
    )?)?;
    Ok(())
}
