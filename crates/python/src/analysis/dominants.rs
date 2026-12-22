//! Typed public dominant factories, model conversion and extension callbacks.

use crate::convert::ephe::CapturedEphe;
use crate::convert::{callback_error, core_error, extract_model, validate_fields, validate_model};
use kerykeion_core::analysis::dominants::{
    self, BreakdownItem, Category, DominantMethod, DominantSelection, DominantsConfig,
};
use kerykeion_core::foundation::{enums::Sign, models::Subject};
use pyo3::exceptions::{PyException, PyNotImplementedError, PyTypeError};
use pyo3::prelude::*;
use pyo3::types::{IntoPyDict, PyDict, PyList, PyString, PyTuple};
use std::collections::{HashMap, HashSet};

/// Convert an insertion-ordered public mapping without calling serializers.
fn pairs<T>(value: &Bound<'_, PyAny>) -> PyResult<Vec<(String, T)>>
where
    for<'a, 'py> T: FromPyObject<'a, 'py>,
    for<'a, 'py> <T as FromPyObject<'a, 'py>>::Error: Into<PyErr>,
{
    value
        .cast::<PyDict>()?
        .iter()
        .map(|(k, v)| Ok((k.extract()?, v.extract().map_err(Into::into)?)))
        .collect()
}

fn distribution(
    py: Python<'_>,
    name: &str,
) -> PyResult<kerykeion_core::subjects::chart_data::DistributionMethod> {
    kerykeion_core::subjects::chart_data::DistributionMethod::parse(name)
        .map_err(|e| core_error(py, e))
}
fn config(value: &Bound<'_, PyAny>) -> PyResult<DominantsConfig> {
    Ok(DominantsConfig {
        active_points: value.getattr("active_points")?.extract()?,
        distribution_method: distribution(
            value.py(),
            &value.getattr("distribution_method")?.extract::<String>()?,
        )?,
        custom_weights: value.getattr("custom_weights")?.extract()?,
        include_accidental_dignities: value.getattr("include_accidental_dignities")?.extract()?,
        include_score_breakdown: value.getattr("include_score_breakdown")?.extract()?,
        dominant_planet_count: value.getattr("dominant_planet_count")?.extract()?,
    })
}
/// Build a canonical Python dataclass through its declared field names.
fn dataclass<'py>(
    py: Python<'py>,
    module: &str,
    name: &str,
    fields: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    py.import(module)?.getattr(name)?.call((), Some(fields))
}
fn config_model<'py>(py: Python<'py>, value: &DominantsConfig) -> PyResult<Bound<'py, PyAny>> {
    let fields = PyDict::new(py);
    fields.set_item("active_points", &value.active_points)?;
    fields.set_item("distribution_method", value.distribution_method.as_str())?;
    fields.set_item("custom_weights", &value.custom_weights)?;
    fields.set_item(
        "include_accidental_dignities",
        value.include_accidental_dignities,
    )?;
    fields.set_item("include_score_breakdown", value.include_score_breakdown)?;
    fields.set_item("dominant_planet_count", value.dominant_planet_count)?;
    dataclass(py, "kerykeion.dominants.base", "DominantsConfig", &fields)
}
fn syzygy(
    py: Python<'_>,
    birth_jd: f64,
    is_diurnal: Option<bool>,
    zodiac: kerykeion_core::foundation::enums::ZodiacType,
    ayanamsa: Option<f64>,
    captured: &CapturedEphe<'_>,
) -> PyResult<Option<dominants::SyzygyInfo>> {
    let result = if captured.original("calc_ut") {
        captured.with_native(|backend| {
            dominants::prenatal_syzygy_with_backend(backend, birth_jd, is_diurnal, zodiac, ayanamsa)
        })
    } else {
        None
    }
    .unwrap_or_else(|| {
        dominants::prenatal_syzygy_from_fields(birth_jd, is_diurnal, zodiac, ayanamsa, |jd| {
            let read = |body| -> PyResult<f64> {
                captured
                    .operation("calc_ut")?
                    .call1((jd, body, 258))?
                    .get_item(0)?
                    .get_item(0)?
                    .extract()
            };
            Ok((
                read(0).map_err(callback_error)?,
                read(1).map_err(callback_error)?,
            ))
        })
    });
    match result {
        Ok(value) => Ok(Some(value)),
        Err(error) => {
            let error = core_error(py, error);
            if !error.is_instance_of::<PyException>(py) {
                return Err(error);
            }
            crate::diagnostics::python_logger(py, "kerykeion.dominants.utils")?.call_method1(
                "debug",
                (
                    "Prenatal syzygy skipped (ephemeris unavailable): %s",
                    error.value(py),
                ),
            )?;
            Ok(None)
        }
    }
}
fn compute_value<'py>(
    py: Python<'py>,
    subject: &Subject,
    method: DominantMethod,
    config: &DominantsConfig,
    captured: Option<&CapturedEphe<'py>>,
) -> PyResult<dominants::Dominants> {
    let own = if method == DominantMethod::AlmutenFiguris && captured.is_none() {
        Some(CapturedEphe::capture(py)?)
    } else {
        None
    };
    let place = match captured.or(own.as_ref()) {
        Some(provider) if method == DominantMethod::AlmutenFiguris => syzygy(
            py,
            subject.julian_day,
            subject.is_diurnal,
            subject.zodiac_type,
            subject.ayanamsa_value,
            provider,
        )?,
        _ => None,
    };
    dominants::DominantsFactory::from_subject(
        subject,
        DominantSelection::Method(method),
        config,
        place.as_ref(),
    )
    .map_err(|error| core_error(py, error))
}
fn compute_typed<'py>(
    py: Python<'py>,
    subject: &Subject,
    method: DominantMethod,
    config: &DominantsConfig,
    captured: Option<&CapturedEphe<'py>>,
) -> PyResult<Bound<'py, PyAny>> {
    validate_model(
        py,
        "DominantsModel",
        &compute_value(py, subject, method, config, captured)?,
    )
}
struct StrategyIdentity {
    name: String,
    label: Option<String>,
}

impl StrategyIdentity {
    fn from_object(strategy: &Bound<'_, PyAny>) -> PyResult<Self> {
        Ok(Self {
            name: strategy.getattr("name")?.extract()?,
            label: strategy.getattr("method")?.extract()?,
        })
    }
}

fn named_typed<'py>(
    py: Python<'py>,
    subject: &Subject,
    method: DominantMethod,
    config: &DominantsConfig,
    captured: Option<&CapturedEphe<'py>>,
    identity: StrategyIdentity,
) -> PyResult<Bound<'py, PyAny>> {
    let result = compute_value(py, subject, method, config, captured)?;
    let fields = pythonize::pythonize(py, &result)?.cast_into::<PyDict>()?;
    fields.set_item("strategy_name", identity.name)?;
    fields.set_item("method", identity.label)?;
    validate_fields(py, "DominantsModel", fields.as_any())
}

fn compute<'py>(
    py: Python<'py>,
    subject: &Bound<'py, PyAny>,
    method: DominantMethod,
    config: &DominantsConfig,
    captured: Option<&CapturedEphe<'py>>,
) -> PyResult<Bound<'py, PyAny>> {
    compute_typed(py, &extract_model(subject)?, method, config, captured)
}

fn builtin(value: &Bound<'_, PyAny>) -> PyResult<Option<DominantMethod>> {
    if value.is_instance_of::<PyString>() {
        return DominantMethod::parse(&value.extract::<String>()?)
            .map(Some)
            .map_err(|e| core_error(value.py(), e));
    }
    for (module, name, kind) in [
        ("modern", "ModernDominantStrategy", DominantMethod::Modern),
        (
            "elemental",
            "ElementalBalanceStrategy",
            DominantMethod::Elemental,
        ),
        (
            "almuten_figuris",
            "AlmutenFigurisStrategy",
            DominantMethod::AlmutenFiguris,
        ),
    ] {
        if value.get_type().is(&value
            .py()
            .import(format!("kerykeion.dominants.strategies.{module}"))?
            .getattr(name)?)
        {
            return Ok(Some(kind));
        }
    }
    Ok(None)
}
fn invoke<'py>(
    py: Python<'py>,
    subject: &Bound<'py, PyAny>,
    strategy: &Bound<'py, PyAny>,
    config: &DominantsConfig,
    captured: Option<&CapturedEphe<'py>>,
) -> PyResult<Bound<'py, PyAny>> {
    if let Some(kind) = builtin(strategy)? {
        return if strategy.is_instance_of::<PyString>() {
            compute(py, subject, kind, config, captured)
        } else {
            named_typed(
                py,
                &extract_model(subject)?,
                kind,
                config,
                captured,
                StrategyIdentity::from_object(strategy)?,
            )
        };
    }
    if !strategy.hasattr("name")? || !strategy.hasattr("compute")? {
        return Err(core_error(py,kerykeion_core::KerykeionError::InvalidConfiguration("strategy must be a built-in method name (str) or a DominantStrategy instance (an object with a 'name' attribute and a 'compute(subject, config)' method).".into())));
    }
    strategy.call_method1("compute", (subject, config_model(py, config)?))
}
#[derive(pyo3::FromPyObject)]
#[pyo3(from_item_all)]
struct DominantsFromSubjectRequest<'py> {
    subject: Bound<'py, PyAny>,
    strategy: Bound<'py, PyAny>,
    active_points: Option<Vec<String>>,
    distribution_method: pyo3::pybacked::PyBackedStr,
    custom_weights: Option<HashMap<String, f64>>,
    include_accidental_dignities: bool,
    include_score_breakdown: bool,
}

#[pyfunction]
#[pyo3(signature = (**request))]
fn dominants_from_subject<'py>(
    py: Python<'py>,
    request: Option<&pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> PyResult<Bound<'py, PyAny>> {
    let DominantsFromSubjectRequest {
        subject: bound_subject,
        strategy: bound_strategy,
        active_points,
        distribution_method: bound_distribution_method,
        custom_weights,
        include_accidental_dignities,
        include_score_breakdown,
    } = crate::convert::request::extract(
        py,
        request,
        &[
            "subject",
            "strategy",
            "active_points",
            "distribution_method",
            "custom_weights",
            "include_accidental_dignities",
            "include_score_breakdown",
        ],
        &[
            "subject",
            "strategy",
            "active_points",
            "distribution_method",
            "custom_weights",
            "include_accidental_dignities",
            "include_score_breakdown",
        ],
    )?;
    let subject = &bound_subject;
    let strategy = &bound_strategy;
    let distribution_method = bound_distribution_method.as_str();
    let config = DominantsConfig {
        active_points,
        distribution_method: distribution(py, distribution_method)?,
        custom_weights,
        include_accidental_dignities,
        include_score_breakdown,
        ..Default::default()
    };
    invoke(py, subject, strategy, &config, None)
}
#[derive(pyo3::FromPyObject)]
#[pyo3(from_item_all)]
struct DominantsFromBirthDataRequest<'py> {
    name: String,
    year: i32,
    month: i32,
    day: i32,
    hour: i32,
    minute: i32,
    strategy: Bound<'py, PyAny>,
    active_points: Option<Vec<String>>,
    distribution_method: pyo3::pybacked::PyBackedStr,
    custom_weights: Option<HashMap<String, f64>>,
    include_accidental_dignities: bool,
    include_score_breakdown: bool,
    keywords: Bound<'py, PyDict>,
}

/// Native compound factory: one provider, one Subject result, no Python reentry.
#[pyfunction]
#[pyo3(signature = (**request))]
fn dominants_from_birth_data<'py>(
    py: Python<'py>,
    request: Option<&pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> PyResult<Bound<'py, PyAny>> {
    let DominantsFromBirthDataRequest {
        name,
        year,
        month,
        day,
        hour,
        minute,
        strategy: bound_strategy,
        active_points,
        distribution_method: bound_distribution_method,
        custom_weights,
        include_accidental_dignities,
        include_score_breakdown,
        keywords: bound_keywords,
    } = crate::convert::request::extract(
        py,
        request,
        &[
            "name",
            "year",
            "month",
            "day",
            "hour",
            "minute",
            "strategy",
            "active_points",
            "distribution_method",
            "custom_weights",
            "include_accidental_dignities",
            "include_score_breakdown",
            "keywords",
        ],
        &[
            "name",
            "year",
            "month",
            "day",
            "hour",
            "minute",
            "strategy",
            "active_points",
            "distribution_method",
            "custom_weights",
            "include_accidental_dignities",
            "include_score_breakdown",
            "keywords",
        ],
    )?;
    let strategy = &bound_strategy;
    let distribution_method = bound_distribution_method.as_str();
    let keywords = &bound_keywords;
    fn read<'py, T>(keywords: &Bound<'py, PyDict>, name: &str, default: T) -> PyResult<T>
    where
        for<'a> T: FromPyObject<'a, 'py>,
        for<'a> <T as FromPyObject<'a, 'py>>::Error: Into<PyErr>,
    {
        match keywords.get_item(name)? {
            Some(value) => value.extract().map_err(Into::into),
            None => Ok(default),
        }
    }
    let allowed = [
        "city",
        "nation",
        "lng",
        "lat",
        "tz_str",
        "geonames_username",
        "online",
        "zodiac_type",
        "sidereal_mode",
        "houses_system_identifier",
        "perspective_type",
        "cache_expire_after_days",
        "is_dst",
        "altitude",
        "active_points",
        "calculate_lunar_phase",
        "custom_ayanamsa_t0",
        "custom_ayanamsa_ayan_t0",
        "calculate_dignities",
        "calculate_nakshatra",
        "nakshatra_ayanamsa",
        "calculate_gauquelin",
        "calculate_nutation",
        "calculate_local_space",
        "active_fixed_stars",
        "seconds",
        "suppress_geonames_warning",
    ];
    for key in keywords.keys().iter() {
        let key: String = key.extract()?;
        if !allowed.contains(&key.as_str()) {
            return Err(PyTypeError::new_err(format!(
                "AstrologicalSubjectFactory.from_birth_data() got an unexpected keyword argument '{key}'"
            )));
        }
    }
    let arguments = crate::convert::birth::BirthArguments {
        name,
        year: Some(year),
        month: Some(month),
        day: Some(day),
        hour: Some(hour),
        minute: Some(minute),
        city: read(keywords, "city", None)?,
        nation: read(keywords, "nation", None)?,
        lng: read(keywords, "lng", None)?,
        lat: read(keywords, "lat", None)?,
        tz_str: read(keywords, "tz_str", None)?,
        geonames_username: read(keywords, "geonames_username", None)?,
        online: read(keywords, "online", true)?,
        zodiac_type: read(keywords, "zodiac_type", String::from("Tropical"))?,
        sidereal_mode: read(keywords, "sidereal_mode", None)?,
        houses_system_identifier: read(keywords, "houses_system_identifier", String::from("P"))?,
        perspective_type: read(
            keywords,
            "perspective_type",
            String::from("Apparent Geocentric"),
        )?,
        cache_expire_after_days: read(keywords, "cache_expire_after_days", 30)?,
        is_dst: read(keywords, "is_dst", None)?,
        altitude: read(keywords, "altitude", None)?,
        active_points: read(keywords, "active_points", None)?,
        calculate_lunar_phase: read(keywords, "calculate_lunar_phase", true)?,
        custom_ayanamsa_t0: read(keywords, "custom_ayanamsa_t0", None)?,
        custom_ayanamsa_ayan_t0: read(keywords, "custom_ayanamsa_ayan_t0", None)?,
        calculate_dignities: read(keywords, "calculate_dignities", false)?,
        calculate_nakshatra: read(keywords, "calculate_nakshatra", false)?,
        nakshatra_ayanamsa: read(keywords, "nakshatra_ayanamsa", Some(String::from("LAHIRI")))?,
        calculate_gauquelin: read(keywords, "calculate_gauquelin", false)?,
        calculate_nutation: read(keywords, "calculate_nutation", false)?,
        calculate_local_space: read(keywords, "calculate_local_space", false)?,
        active_fixed_stars: read(keywords, "active_fixed_stars", None)?,
        seconds: read(keywords, "seconds", Some(0))?,
        suppress_geonames_warning: read(keywords, "suppress_geonames_warning", false)?,
        lmt_offset_seconds: None,
    };
    let captured = CapturedEphe::capture(py)?;
    let (subject, nutation) = crate::subject_typed::birth_result(py, &captured, arguments)?;
    let config = DominantsConfig {
        active_points,
        distribution_method: distribution(py, distribution_method)?,
        custom_weights,
        include_accidental_dignities,
        include_score_breakdown,
        ..Default::default()
    };
    if let Some(method) = builtin(strategy)? {
        if strategy.is_instance_of::<PyString>() {
            compute_typed(py, &subject, method, &config, Some(&captured))
        } else {
            named_typed(
                py,
                &subject,
                method,
                &config,
                Some(&captured),
                StrategyIdentity::from_object(strategy)?,
            )
        }
    } else {
        let model = crate::convert::subject::subject_model(py, &subject, nutation)?;
        invoke(py, &model, strategy, &config, Some(&captured))
    }
}

#[pyfunction]
#[pyo3(signature = (*, name, label, subject, options, kind))]
fn dominants_strategy_compute<'py>(
    py: Python<'py>,
    name: String,
    label: Option<String>,
    subject: &Bound<'py, PyAny>,
    options: &Bound<'py, PyAny>,
    kind: &str,
) -> PyResult<Bound<'py, PyAny>> {
    let kind = DominantMethod::parse(kind).map_err(|e| core_error(py, e))?;
    named_typed(
        py,
        &extract_model(subject)?,
        kind,
        &config(options)?,
        None,
        StrategyIdentity { name, label },
    )
}
#[pyfunction]
fn dominants_available_methods() -> Vec<&'static str> {
    DominantMethod::available().to_vec()
}
#[pyfunction]
#[pyo3(signature = (*, class_name))]
fn dominants_base_compute(class_name: &str) -> PyResult<()> {
    Err(PyNotImplementedError::new_err(format!(
        "{class_name} must implement compute(subject, config)."
    )))
}
#[pyfunction]
#[pyo3(signature = (*, name, method, categories, breakdown))]
fn dominants_build_model<'py>(
    py: Python<'py>,
    name: &str,
    method: Option<&str>,
    categories: &Bound<'py, PyDict>,
    breakdown: Option<&Bound<'py, PyAny>>,
) -> PyResult<Bound<'py, PyAny>> {
    let categories = categories
        .iter()
        .map(|(name, category)| {
            let scores = pairs(&category.getattr("scores")?)?;
            let dominant = category.getattr("dominant")?.extract::<HashSet<String>>()?;
            let tiebreak_order = category.getattr("tiebreak_order")?.extract()?;
            Ok((
                name.extract::<String>()?,
                Category {
                    scores,
                    dominant,
                    tiebreak_order,
                },
            ))
        })
        .collect::<PyResult<HashMap<_, _>>>()?;
    let breakdown = match breakdown {
        Some(values) => values
            .try_iter()?
            .map(|v| {
                let v = v?;
                Ok(BreakdownItem {
                    category: v.getattr("category")?.extract()?,
                    target: v.getattr("target")?.extract()?,
                    rule: v.getattr("rule")?.extract()?,
                    points: v.getattr("points")?.extract()?,
                    detail: v.getattr("detail")?.extract()?,
                })
            })
            .collect::<PyResult<Vec<_>>>()?,
        None => Vec::new(),
    };
    let method = method
        .map(DominantMethod::parse)
        .transpose()
        .map_err(|e| core_error(py, e))?;
    let result = dominants::build_model(name, method, &categories, &breakdown)
        .map_err(|e| core_error(py, e))?;
    validate_model(py, "DominantsModel", &result)
}
#[pyfunction]
#[pyo3(signature = (*, degree))]
fn dominants_zodiac_breakdown(py: Python<'_>, degree: f64) -> PyResult<Bound<'_, PyAny>> {
    let value = dominants::zodiac_breakdown(degree).map_err(|e| core_error(py, e))?;
    let fields = PyDict::new(py);
    fields.set_item("sign", value.sign.code())?;
    fields.set_item("sign_num", value.sign_num)?;
    fields.set_item("position", value.position)?;
    fields.set_item("element", pythonize::pythonize(py, &value.element)?)?;
    fields.set_item("quality", pythonize::pythonize(py, &value.quality)?)?;
    dataclass(py, "kerykeion.dominants.utils", "ZodiacPosition", &fields)
}
#[pyfunction]
#[pyo3(signature = (*, subject))]
fn dominants_angle_degrees<'py>(subject: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyDict>> {
    let typed: Subject = extract_model(subject)?;
    let out = PyDict::new(subject.py());
    for (name, value) in dominants::ANGLE_NAMES
        .into_iter()
        .zip(dominants::angle_degrees(&typed))
    {
        out.set_item(name, value)?;
    }
    Ok(out)
}

#[pyfunction]
#[pyo3(signature = (*, subject))]
fn dominants_house_cusps(subject: &Bound<'_, PyAny>) -> PyResult<Vec<f64>> {
    let subject: Subject = extract_model(subject)?;
    Ok(dominants::house_cusps(&subject).to_vec())
}
#[pyfunction]
#[pyo3(signature = (*, subject))]
fn dominants_scoring_planets<'py>(subject: &Bound<'py, PyAny>) -> PyResult<Vec<Bound<'py, PyAny>>> {
    let points = [
        "sun", "moon", "mercury", "venus", "mars", "jupiter", "saturn", "uranus", "neptune",
        "pluto",
    ]
    .map(|name| crate::canonical::optional_attr(subject, name))
    .into_iter()
    .collect::<PyResult<Vec<_>>>()?;
    let present = std::array::from_fn(|index| !points[index].is_none());
    Ok(dominants::scoring_point_indices(&present)
        .into_iter()
        .map(|index| points[index].clone())
        .collect())
}

/// Return the lot in degrees for dated and composite charts, preserving unknown sect.
#[pyfunction]
#[pyo3(signature = (*, subject))]
fn dominants_part_of_fortune(subject: &Bound<'_, PyAny>) -> PyResult<Option<f64>> {
    let typed = crate::convert::subject::base_subject_with_sect(subject)?;
    Ok(dominants::part_of_fortune_degree(&typed))
}

/// Convert the public optional sect field once, then use the shared Core default.
#[pyfunction]
#[pyo3(signature = (*, subject))]
fn dominants_sect(subject: &Bound<'_, PyAny>) -> PyResult<bool> {
    let diurnal =
        crate::canonical::optional_attr(subject, "is_diurnal")?.extract::<Option<bool>>()?;
    Ok(kerykeion_core::foundation::utilities::resolve_sect_is_diurnal(diurnal))
}
#[pyfunction]
#[pyo3(signature = (*, degree, subject))]
fn dominants_to_subject_zodiac(degree: f64, subject: &Bound<'_, PyAny>) -> PyResult<f64> {
    Ok(dominants::to_subject_zodiac(
        degree,
        &extract_model(subject)?,
    ))
}
#[pyfunction]
#[pyo3(signature = (*, sign, rulers))]
fn dominants_sign_ruler<'py>(
    sign: &str,
    rulers: &Bound<'py, PyDict>,
) -> PyResult<Bound<'py, PyAny>> {
    let entries = rulers
        .iter()
        .map(|(key, value)| Ok((key.extract::<String>()?, value)))
        .collect::<PyResult<Vec<_>>>()?;
    let names = entries
        .iter()
        .map(|(name, _)| name.clone())
        .collect::<Vec<_>>();
    match dominants::sign_ruler_index(sign, &names) {
        Some(index) => Ok(entries[index].1.clone()),
        None => Ok(pyo3::types::PyList::empty(rulers.py()).into_any()),
    }
}

#[pyfunction]
#[pyo3(signature = (*, rulers))]
fn dominants_rulers_inverse<'py>(rulers: &Bound<'py, PyDict>) -> PyResult<Bound<'py, PyDict>> {
    let out = PyDict::new(rulers.py());
    for (name, signs) in dominants::invert_rulers(&pairs(rulers.as_any())?) {
        out.set_item(name, signs)?;
    }
    Ok(out)
}
#[pyfunction]
#[pyo3(signature = (*, subject))]
fn dominants_prenatal_syzygy<'py>(
    py: Python<'py>,
    subject: &Bound<'py, PyAny>,
) -> PyResult<Option<Bound<'py, PyAny>>> {
    let Some(julian_day) =
        crate::canonical::optional_attr(subject, "julian_day")?.extract::<Option<f64>>()?
    else {
        return Ok(None);
    };
    let diurnal =
        crate::canonical::optional_attr(subject, "is_diurnal")?.extract::<Option<bool>>()?;
    let zodiac = crate::canonical::optional_attr(subject, "zodiac_type")?
        .extract::<Option<String>>()?
        .unwrap_or_else(|| "Tropical".into());
    let zodiac = kerykeion_core::foundation::enums::ZodiacType::parse(&zodiac)
        .map_err(|e| core_error(py, e))?;
    let ayanamsa =
        crate::canonical::optional_attr(subject, "ayanamsa_value")?.extract::<Option<f64>>()?;
    let captured = CapturedEphe::capture(py)?;
    syzygy(py, julian_day, diurnal, zodiac, ayanamsa, &captured)?
        .map(|value| {
            let fields = PyDict::new(py);
            fields.set_item("degree", value.degree)?;
            fields.set_item("kind", value.kind.as_str())?;
            fields.set_item("julian_day", value.julian_day)?;
            dataclass(py, "kerykeion.dominants.utils", "SyzygyInfo", &fields)
        })
        .transpose()
}

/// Copy the built-in tables into their original public Python container types.
fn dominants_default_tables(py: Python<'_>) -> PyResult<Bound<'_, PyDict>> {
    use dominants::*;

    let tables = PyDict::new(py);
    for (name, value) in [
        ("ANGULARITY_ORB", ANGULARITY_ORB),
        ("ANGULARITY_MAX_POINTS", ANGULARITY_MAX_POINTS),
        ("ASPECT_BASE_POINTS", ASPECT_BASE_POINTS),
        ("ASPECT_TO_ANGLE_MULTIPLIER", ASPECT_TO_ANGLE_MULTIPLIER),
        ("PLANET_SPEED_TIER_DEFAULT", PLANET_SPEED_TIER_DEFAULT),
        ("RULER_BONUS_ASC", RULER_BONUS_ASC),
        ("RULER_BONUS_MC", RULER_BONUS_MC),
        ("RULER_BONUS_SUN_SIGN", RULER_BONUS_SUN_SIGN),
        ("RULER_BONUS_MOON_SIGN", RULER_BONUS_MOON_SIGN),
        ("ASC_SIGN_BONUS", ASC_SIGN_BONUS),
        ("ALMUTEN_DAY_RULER_BONUS", ALMUTEN_DAY_RULER_BONUS),
    ] {
        tables.set_item(name, value)?;
    }
    for (name, value) in [
        ("DOMINANT_PLANET_COUNT", DOMINANT_PLANET_COUNT),
        ("DOMINANT_SIGN_COUNT", DOMINANT_SIGN_COUNT),
        ("DOMINANT_HOUSE_COUNT", DOMINANT_HOUSE_COUNT),
    ] {
        tables.set_item(name, value)?;
    }
    for (name, values) in [
        ("CLASSICAL_PLANETS", CLASSICAL_PLANETS.as_slice()),
        ("ALMUTEN_TIEBREAK_ORDER", ALMUTEN_TIEBREAK_ORDER.as_slice()),
        ("WEEKDAY_RULERS", WEEKDAY_RULERS.as_slice()),
    ] {
        tables.set_item(name, PyTuple::new(py, values.iter().copied())?)?;
    }
    for (name, values) in [
        ("POLARITY_BY_ELEMENT", POLARITY_BY_ELEMENT.as_slice()),
        ("ELEMENT_LOWER_TO_TITLE", ELEMENT_LOWER_TO_TITLE.as_slice()),
        ("QUALITY_LOWER_TO_TITLE", QUALITY_LOWER_TO_TITLE.as_slice()),
    ] {
        tables.set_item(name, values.iter().copied().into_py_dict(py)?)?;
    }
    for (name, values) in [
        ("ANGLE_WEIGHTS", ANGLE_WEIGHTS.as_slice()),
        ("ASPECT_ORB_BY_NAME", DOMINANT_ASPECTS.as_slice()),
        ("PLANET_SPEED_TIER", PLANET_SPEED_TIER.as_slice()),
        ("DIGNITY_BONUS", DIGNITY_BONUS.as_slice()),
    ] {
        tables.set_item(name, values.iter().copied().into_py_dict(py)?)?;
    }
    tables.set_item("ASPECT_STRENGTH", ASPECT_STRENGTH.into_py_dict(py)?)?;
    // The historic tables expose integer weights, even though scores are floats.
    tables.set_item(
        "ESSENTIAL_DIGNITY_POINTS",
        ESSENTIAL_DIGNITY_POINTS
            .map(|(name, weight)| (name, weight as i32))
            .into_py_dict(py)?,
    )?;
    tables.set_item(
        "ALMUTEN_HOUSE_PLACEMENT_POINTS",
        ALMUTEN_HOUSE_PLACEMENT_POINTS
            .map(|(house, weight)| (house, weight as i32))
            .into_py_dict(py)?,
    )?;
    let aspects = DOMINANT_ASPECTS
        .iter()
        .map(|&(name, orb)| {
            let row = PyDict::new(py);
            row.set_item("name", name)?;
            row.set_item("orb", orb)?;
            Ok(row)
        })
        .collect::<PyResult<Vec<_>>>()?;
    tables.set_item("DOMINANT_ASPECTS", PyList::new(py, aspects)?)?;
    let rulers = PyDict::new(py);
    for sign in Sign::ORDERED {
        rulers.set_item(
            sign.code(),
            PyList::new(py, modern_rulers(sign).iter().copied())?,
        )?;
    }
    tables.set_item("MODERN_RULERS", rulers)?;
    Ok(tables)
}

pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add(
        "DOMINANT_DEFAULT_TABLES",
        dominants_default_tables(module.py())?,
    )?;
    module.add_function(wrap_pyfunction!(dominants_sect, module)?)?;
    module.add_function(wrap_pyfunction!(dominants_from_subject, module)?)?;
    module.add_function(wrap_pyfunction!(dominants_from_birth_data, module)?)?;
    module.add_function(wrap_pyfunction!(dominants_strategy_compute, module)?)?;
    module.add_function(wrap_pyfunction!(dominants_available_methods, module)?)?;
    module.add_function(wrap_pyfunction!(dominants_base_compute, module)?)?;
    module.add_function(wrap_pyfunction!(dominants_build_model, module)?)?;
    module.add_function(wrap_pyfunction!(dominants_zodiac_breakdown, module)?)?;
    module.add_function(wrap_pyfunction!(dominants_angle_degrees, module)?)?;
    module.add_function(wrap_pyfunction!(dominants_house_cusps, module)?)?;
    module.add_function(wrap_pyfunction!(dominants_scoring_planets, module)?)?;
    module.add_function(wrap_pyfunction!(dominants_part_of_fortune, module)?)?;
    module.add_function(wrap_pyfunction!(dominants_to_subject_zodiac, module)?)?;
    module.add_function(wrap_pyfunction!(dominants_sign_ruler, module)?)?;
    module.add_function(wrap_pyfunction!(dominants_rulers_inverse, module)?)?;
    module.add_function(wrap_pyfunction!(dominants_prenatal_syzygy, module)?)?;
    Ok(())
}
