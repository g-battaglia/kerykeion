//! Project calculated chart fields onto the caller's canonical Python subjects.

use kerykeion_core::analysis::relationship::RelationshipScore;
use kerykeion_core::subjects::chart_data::{DualChartData, SingleChartData};
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyList};
use pythonize::pythonize;
use serde::Serialize;

use crate::convert::{construct_model, validate_model};

/// Validate each calculated row against its public declaration in calculation order.
fn models<'py, T: Serialize>(
    py: Python<'py>,
    name: &str,
    values: &[T],
) -> PyResult<Bound<'py, PyList>> {
    PyList::new(
        py,
        values
            .iter()
            .map(|value| validate_model(py, name, value))
            .collect::<PyResult<Vec<_>>>()?,
    )
}

/// Attach live subjects for V1 and independent snapshots with original field sets for V2.
fn score<'py>(
    py: Python<'py>,
    mut score: RelationshipScore,
    first: &Bound<'py, PyAny>,
    second: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    if score.v2.is_some() {
        // The Core subjects must not be serialized and validated a second time.
        score.subjects.clear();
        let fields = crate::relationship_score::v2_fields(py, &score)?;
        let subjects = [
            crate::relationship_score::copy_subject(first)?,
            crate::relationship_score::copy_subject(second)?,
        ];
        fields.set_item("subjects", PyList::new(py, subjects)?)?;
        return crate::convert::validate_fields(py, "RelationshipScoreV2Model", fields.as_any());
    }
    let fields = PyDict::new(py);
    fields.set_item("score_value", score.score_value)?;
    fields.set_item("score_description", score.score_description.as_str())?;
    fields.set_item("is_destiny_sign", score.is_destiny_sign)?;
    fields.set_item(
        "aspects",
        models(py, "RelationshipScoreAspectModel", &score.aspects)?,
    )?;
    fields.set_item(
        "score_breakdown",
        models(py, "ScoreBreakdownItemModel", &score.score_breakdown)?,
    )?;
    fields.set_item("subjects", PyList::new(py, [first, second])?)?;
    construct_model(py, "RelationshipScoreModel", &fields, None)
}

/// Keep the original subject and any nested composite parents on a single wheel.
pub(super) fn single<'py, S>(
    py: Python<'py>,
    chart: &SingleChartData<S>,
    original: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let fields = PyDict::new(py);
    fields.set_item("chart_type", chart.chart_type.as_str())?;
    fields.set_item("subject", original)?;
    fields.set_item("aspects", models(py, "AspectModel", &chart.aspects)?)?;
    fields.set_item(
        "element_distribution",
        validate_model(py, "ElementDistributionModel", &chart.element_distribution)?,
    )?;
    fields.set_item(
        "quality_distribution",
        validate_model(py, "QualityDistributionModel", &chart.quality_distribution)?,
    )?;
    fields.set_item(
        "angularities",
        models(py, "AngularityModel", &chart.angularities)?,
    )?;
    fields.set_item("stelliums", models(py, "StelliumModel", &chart.stelliums)?)?;
    fields.set_item("active_points", &chart.active_points)?;
    fields.set_item("active_aspects", pythonize(py, &chart.active_aspects)?)?;
    construct_model(py, "SingleChartDataModel", &fields, None)
}

/// Project two original subjects and their optional comparisons in public field order.
pub(super) fn dual<'py, F, S>(
    py: Python<'py>,
    chart: DualChartData<F, S>,
    first: &Bound<'py, PyAny>,
    second: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let fields = PyDict::new(py);
    fields.set_item("chart_type", chart.chart_type.as_str())?;
    fields.set_item("first_subject", first)?;
    fields.set_item("second_subject", second)?;
    fields.set_item("aspects", models(py, "AspectModel", &chart.aspects)?)?;
    fields.set_item(
        "house_comparison",
        chart
            .house_comparison
            .as_ref()
            .map(|value| validate_model(py, "HouseComparisonModel", value))
            .transpose()?,
    )?;
    fields.set_item(
        "relationship_score",
        chart
            .relationship_score
            .map(|value| score(py, value, first, second))
            .transpose()?,
    )?;
    fields.set_item(
        "element_distribution",
        validate_model(py, "ElementDistributionModel", &chart.element_distribution)?,
    )?;
    fields.set_item(
        "quality_distribution",
        validate_model(py, "QualityDistributionModel", &chart.quality_distribution)?,
    )?;
    fields.set_item(
        "first_subject_angularities",
        models(py, "AngularityModel", &chart.first_subject_angularities)?,
    )?;
    fields.set_item(
        "first_subject_stelliums",
        models(py, "StelliumModel", &chart.first_subject_stelliums)?,
    )?;
    fields.set_item(
        "second_subject_angularities",
        models(py, "AngularityModel", &chart.second_subject_angularities)?,
    )?;
    fields.set_item(
        "second_subject_stelliums",
        models(py, "StelliumModel", &chart.second_subject_stelliums)?,
    )?;
    fields.set_item("active_points", &chart.active_points)?;
    fields.set_item("active_aspects", pythonize(py, &chart.active_aspects)?)?;
    construct_model(py, "DualChartDataModel", &fields, None)
}
