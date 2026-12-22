//! One-pass zodiacal inputs and canonical period/current-path construction.
use crate::convert::{core_error, extract_model, validate_fields};
use kerykeion_core::{
    foundation::{models::BaseSubject, time::CivilBirthMoment},
    techniques::zodiacal_releasing::*,
};
use pyo3::{
    prelude::*,
    types::{PyDict, PyList},
};
use serde::Deserialize;

/// Split fields are kept alongside their actual optional-base chart owner.
/// Serde consumes the same one public snapshot; no model field is read twice.
#[derive(Deserialize)]
struct Input {
    #[serde(flatten)]
    subject: BaseSubject,
    #[serde(default)]
    year: Option<i64>,
    #[serde(default)]
    month: Option<i64>,
    #[serde(default)]
    day: Option<i64>,
    #[serde(default)]
    hour: Option<i64>,
    #[serde(default)]
    minute: Option<i64>,
}
impl Input {
    fn birth(&self) -> CivilBirthMoment {
        CivilBirthMoment {
            year: self.year,
            month: self.month,
            day: self.day,
            hour: self.hour.map(|v| v as f64),
            minute: self.minute.map(|v| v as f64),
            seconds: None,
            local_iso: self.subject.iso_formatted_local_datetime.clone(),
            utc_iso: self.subject.iso_formatted_utc_datetime.clone(),
        }
    }
}
fn settings(
    signs: &Bound<'_, PyAny>,
    years: &Bound<'_, PyDict>,
    rulers: &Bound<'_, PyDict>,
    tropical: f64,
) -> PyResult<ZodiacalReleasingSettings> {
    Ok(ZodiacalReleasingSettings {
        signs: extract_model(signs)?,
        general_years: extract_model(years.as_any())?,
        rulers: extract_model(rulers.as_any())?,
        tropical_year_days: tropical,
    })
}
fn periods<'py>(
    py: Python<'py>,
    values: &[ZodiacalPeriod],
    selected: &[usize],
) -> PyResult<(Bound<'py, PyList>, Vec<Bound<'py, PyAny>>)> {
    let result = PyList::empty(py);
    let mut path = Vec::new();
    for (index, period) in values.iter().enumerate() {
        let contains = selected.first() == Some(&index);
        let (children, child_path) = periods(
            py,
            &period.subperiods,
            if contains { &selected[1..] } else { &[] },
        )?;
        let fields = PyDict::new(py);
        fields.set_item("sign", period.sign.code())?;
        fields.set_item("ruler", &period.ruler)?;
        fields.set_item("level", period.level)?;
        fields.set_item("start", &period.start)?;
        fields.set_item("end", &period.end)?;
        fields.set_item("years", period.years)?;
        fields.set_item("is_angular", period.is_angular)?;
        fields.set_item("is_loosing_the_bond", period.is_loosing_the_bond)?;
        fields.set_item("subperiods", children)?;
        let node = validate_fields(py, "ZRPeriodModel", fields.as_any())?;
        if contains {
            path.push(node.clone());
            path.extend(child_path);
        }
        result.append(node)?;
    }
    Ok((result, path))
}
#[derive(pyo3::FromPyObject)]
#[pyo3(from_item_all)]
struct ZodiacalReleasingFromSubjectRequest<'py> {
    subject: Bound<'py, PyAny>,
    lot: String,
    levels: i64,
    target_date: Option<pyo3::pybacked::PyBackedStr>,
    life_cap_years: i64,
    signs: Bound<'py, PyAny>,
    general_years: Bound<'py, PyDict>,
    rulers: Bound<'py, PyDict>,
    tropical_year_days: f64,
}

#[pyfunction]
#[pyo3(signature=(**request))]
fn zodiacal_releasing_from_subject<'py>(
    py: Python<'py>,
    request: Option<&pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> PyResult<Bound<'py, PyAny>> {
    let ZodiacalReleasingFromSubjectRequest {
        subject: bound_subject,
        lot,
        levels,
        target_date: bound_target_date,
        life_cap_years,
        signs: bound_signs,
        general_years: bound_general_years,
        rulers: bound_rulers,
        tropical_year_days,
    } = crate::convert::request::extract(
        py,
        request,
        &[
            "subject",
            "lot",
            "levels",
            "target_date",
            "life_cap_years",
            "signs",
            "general_years",
            "rulers",
            "tropical_year_days",
        ],
        &[
            "subject",
            "lot",
            "levels",
            "target_date",
            "life_cap_years",
            "signs",
            "general_years",
            "rulers",
            "tropical_year_days",
        ],
    )?;
    let subject = &bound_subject;
    let target_date = bound_target_date.as_deref();
    let signs = &bound_signs;
    let general_years = &bound_general_years;
    let rulers = &bound_rulers;
    Lot::parse(&lot).map_err(|error| core_error(py, error))?;
    let subject: Input = extract_model(subject)?;
    let settings = settings(signs, general_years, rulers, tropical_year_days)?;
    let timeline = ZodiacalReleasingFactory::from_input(
        (&subject.subject).into(),
        &subject.birth(),
        &lot,
        levels,
        target_date,
        life_cap_years,
        &settings,
    )
    .map_err(|error| core_error(py, error))?;
    let (periods, path) = periods(py, &timeline.model.periods, &timeline.current_indices)?;
    let fields = PyDict::new(py);
    fields.set_item("lot", timeline.model.lot)?;
    fields.set_item("lot_sign", timeline.model.lot_sign.code())?;
    fields.set_item("lot_degree", timeline.model.lot_degree)?;
    fields.set_item("periods", periods)?;
    fields.set_item("current_path", PyList::new(py, path)?)?;
    validate_fields(py, "ZodiacalReleasingModel", fields.as_any())
}
pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(zodiacal_releasing_from_subject, module)?)?;
    Ok(())
}
