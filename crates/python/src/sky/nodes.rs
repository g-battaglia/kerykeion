//! Typed nodes/apsides inputs and canonical public model construction.
use crate::convert::{core_error, validate_fields};
use crate::planetary_phenomena::backend::{self, EventBackend};
use kerykeion_core::{
    backend::session::configuration::SessionConfiguration,
    foundation::{
        enums::{Element, Quality, Sign},
        models::ChartPoint,
        points::PointType,
    },
    sky::planetary_nodes::{ApsisKind, NodesPlan, PlanetaryNode, SharedChartPoint},
};
use pyo3::{
    prelude::*,
    types::{PyDict, PyList},
};

/// Apply only omitted canonical aliases; explicit nulls reach Pydantic unchanged.
#[pyfunction]
#[pyo3(signature = (*, _class, value))]
fn nodes_derive_aliases<'py>(
    _class: &Bound<'py, PyAny>,
    value: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let Ok(input) = value.cast::<PyDict>() else {
        return Ok(value.clone());
    };
    let py = value.py();
    let periapsis = pyo3::intern!(py, "periapsis");
    let apoapsis = pyo3::intern!(py, "apoapsis");
    let kind = pyo3::intern!(py, "apsis_kind");
    // Fully supplied output needs no alias projection or dictionary copy.
    // Presence is sufficient: explicit nulls must still reach validation.
    if input.contains(periapsis)? && input.contains(apoapsis)? && input.contains(kind)? {
        return Ok(value.clone());
    }
    let fields = input.copy()?;
    for (generic, legacy) in [
        (periapsis, pyo3::intern!(py, "perihelion")),
        (apoapsis, pyo3::intern!(py, "aphelion")),
    ] {
        if !fields.contains(generic)?
            && let Some(value) = fields.get_item(legacy)?
        {
            fields.set_item(generic, value)?;
        }
    }
    if !fields.contains(kind)? {
        let name = fields
            .get_item(pyo3::intern!(py, "planet_name"))?
            .and_then(|name| name.extract::<String>().ok())
            .unwrap_or_default();
        fields.set_item(kind, ApsisKind::of_planet(&name).as_str())?;
    }
    Ok(fields.into_any())
}
/// Project the thirteen fields passed by the public node-point producer.
///
/// Core creates these points directly from degree geometry, without subject
/// metadata. Preserve its typed values and four explicit optional operands while
/// avoiding a full ChartPoint serialization followed by dictionary inspection.
/// Longitude and position remain degrees; enum spellings still use their Serde
/// declarations. The ordinary canonical constructor retains validation, defaults
/// and exact field-set tracking; no session or computation is performed here.
fn point_fields<'py>(py: Python<'py>, value: &ChartPoint) -> PyResult<Bound<'py, PyDict>> {
    let fields = PyDict::new(py);
    fields.set_item(pyo3::intern!(py, "name"), &value.name)?;
    // Closed public vocabularies need no per-point serializer or new string.
    // Match every variant so future vocabulary additions require a typed update.
    let quality = match value.quality {
        Quality::Cardinal => pyo3::intern!(py, "Cardinal"),
        Quality::Fixed => pyo3::intern!(py, "Fixed"),
        Quality::Mutable => pyo3::intern!(py, "Mutable"),
    };
    let element = match value.element {
        Element::Fire => pyo3::intern!(py, "Fire"),
        Element::Earth => pyo3::intern!(py, "Earth"),
        Element::Air => pyo3::intern!(py, "Air"),
        Element::Water => pyo3::intern!(py, "Water"),
    };
    let sign = match value.sign {
        Sign::Ari => pyo3::intern!(py, "Ari"),
        Sign::Tau => pyo3::intern!(py, "Tau"),
        Sign::Gem => pyo3::intern!(py, "Gem"),
        Sign::Can => pyo3::intern!(py, "Can"),
        Sign::Leo => pyo3::intern!(py, "Leo"),
        Sign::Vir => pyo3::intern!(py, "Vir"),
        Sign::Lib => pyo3::intern!(py, "Lib"),
        Sign::Sco => pyo3::intern!(py, "Sco"),
        Sign::Sag => pyo3::intern!(py, "Sag"),
        Sign::Cap => pyo3::intern!(py, "Cap"),
        Sign::Aqu => pyo3::intern!(py, "Aqu"),
        Sign::Pis => pyo3::intern!(py, "Pis"),
    };
    fields.set_item(pyo3::intern!(py, "quality"), quality)?;
    fields.set_item(pyo3::intern!(py, "element"), element)?;
    fields.set_item(pyo3::intern!(py, "sign"), sign)?;
    fields.set_item(pyo3::intern!(py, "sign_num"), value.sign_num)?;
    fields.set_item(pyo3::intern!(py, "position"), value.position)?;
    fields.set_item(pyo3::intern!(py, "abs_pos"), value.abs_pos)?;
    fields.set_item(pyo3::intern!(py, "emoji"), &value.emoji)?;
    let point_type = match value.point_type {
        PointType::AstrologicalPoint => pyo3::intern!(py, "AstrologicalPoint"),
        PointType::House => pyo3::intern!(py, "House"),
        PointType::Midpoint => pyo3::intern!(py, "Midpoint"),
    };
    fields.set_item(pyo3::intern!(py, "point_type"), point_type)?;
    fields.set_item(pyo3::intern!(py, "speed"), value.speed)?;
    fields.set_item(pyo3::intern!(py, "declination"), value.declination)?;
    fields.set_item(pyo3::intern!(py, "magnitude"), value.magnitude)?;
    fields.set_item(
        pyo3::intern!(py, "ecliptic_latitude"),
        value.ecliptic_latitude,
    )?;
    Ok(fields)
}

/// Construct the canonical point after all typed fields have been projected.
#[cfg(test)]
fn point<'py>(py: Python<'py>, value: &ChartPoint) -> PyResult<Bound<'py, PyAny>> {
    validate_fields(py, "KerykeionPointModel", point_fields(py, value)?.as_any())
}

/// Project shared degree geometry without cloning its unused metadata. Only
/// primitive Python values are built while the read is held; returning releases
/// it before any canonical model constructor can run.
fn shared_point_fields<'py>(
    py: Python<'py>,
    value: &SharedChartPoint,
) -> PyResult<Bound<'py, PyDict>> {
    let point = value
        .try_read()
        .map_err(|error| pyo3::exceptions::PyRuntimeError::new_err(error.to_string()))?;
    point_fields(py, &point)
}

fn node<'py>(
    py: Python<'py>,
    value: &PlanetaryNode,
    class: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    // Release the native shared-point read before invoking a Python constructor.
    let peri = shared_point_fields(py, &value.periapsis)?;
    let apo = shared_point_fields(py, &value.apoapsis)?;
    let peri = validate_fields(py, "KerykeionPointModel", peri.as_any())?;
    let apo = validate_fields(py, "KerykeionPointModel", apo.as_any())?;
    // The canonical parent schema constructs the two unaliased nodes directly
    // from their typed fields. Shared apsides stay preconstructed so both public
    // aliases retain the same object, including mutations and field sets.
    let fields = PyDict::new(py);
    fields.set_item(pyo3::intern!(py, "planet_name"), &value.planet_name)?;
    fields.set_item(
        pyo3::intern!(py, "ascending_node"),
        point_fields(py, &value.ascending_node)?,
    )?;
    fields.set_item(
        pyo3::intern!(py, "descending_node"),
        point_fields(py, &value.descending_node)?,
    )?;
    fields.set_item(pyo3::intern!(py, "perihelion"), &peri)?;
    fields.set_item(pyo3::intern!(py, "aphelion"), &apo)?;
    fields.set_item(pyo3::intern!(py, "periapsis"), &peri)?;
    fields.set_item(pyo3::intern!(py, "apoapsis"), &apo)?;
    fields.set_item(pyo3::intern!(py, "apsis_kind"), value.apsis_kind.as_str())?;
    class.call((), Some(&fields))
}
struct NodeCalculation<'a> {
    day: f64,
    iso: String,
    method: &'a str,
    planets: Option<Vec<String>>,
}

fn calculate<'py>(
    py: Python<'py>,
    calculation: NodeCalculation<'_>,
    options: SessionConfiguration,
    methods: [i32; 2],
    node_class: &Bound<'py, PyAny>,
    collection_class: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let NodeCalculation {
        day,
        iso,
        method,
        planets,
    } = calculation;
    let names = planets
        .as_ref()
        .map(|values| values.iter().map(String::as_str).collect::<Vec<_>>());
    let plan = NodesPlan::new(day, iso, method, names.as_deref()).map_err(|e| core_error(py, e))?;
    let sidereal = options.zodiac_type.as_deref() == Some("Sidereal");
    // Retain native-entry admission, path setup, raw nodes and sidereal
    // selectors once. Unrelated subject/search callbacks are not consumed.
    let captured = crate::convert::ephe::CapturedEphe::capture_operations(
        py,
        &[
            "calc_ut",
            "set_ephe_path",
            "nod_aps_ut",
            "get_ayanamsa_ut",
            "get_ayanamsa_ex_ut",
        ],
    )?;
    let backend = EventBackend::new(&captured, options, methods)?;
    let rows = (|| {
        let offset = if sidereal {
            backend
                .ayanamsa(day)
                .map_err(crate::convert::callback_error)?
        } else {
            0.0
        };
        plan.rows(&backend, offset, &mut |message| {
            backend::warning(py, "kerykeion.planetary_nodes.factory", message)
        })
    })();
    let rows = backend::complete(py, rows, backend)?;
    let collection = plan.finish(rows).map_err(|e| core_error(py, e))?;
    let fields = PyDict::new(py);
    fields.set_item(pyo3::intern!(py, "iso_datetime"), collection.iso_datetime)?;
    fields.set_item(pyo3::intern!(py, "julian_day"), collection.julian_day)?;
    fields.set_item(pyo3::intern!(py, "method"), collection.method)?;
    fields.set_item(
        pyo3::intern!(py, "nodes"),
        PyList::new(
            py,
            collection
                .nodes
                .iter()
                .map(|value| node(py, value, node_class))
                .collect::<PyResult<Vec<_>>>()?,
        )?,
    )?;
    collection_class.call((), Some(&fields))
}
#[derive(pyo3::FromPyObject)]
#[pyo3(from_item_all)]
struct NodesFromSubjectRequest<'py> {
    subject: Bound<'py, PyAny>,
    method: pyo3::pybacked::PyBackedStr,
    planets: Option<Vec<String>>,
    mean: i32,
    osculating: i32,
    node_class: Bound<'py, PyAny>,
    collection_class: Bound<'py, PyAny>,
}

#[pyfunction]
#[pyo3(signature=(**request))]
fn nodes_from_subject<'py>(
    request_python: pyo3::Python<'py>,
    request: Option<&pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> PyResult<Bound<'py, PyAny>> {
    let NodesFromSubjectRequest {
        subject: bound_subject,
        method: bound_method,
        planets,
        mean,
        osculating,
        node_class: bound_node_class,
        collection_class: bound_collection_class,
    } = crate::convert::request::extract(
        request_python,
        request,
        &[
            "subject",
            "method",
            "planets",
            "mean",
            "osculating",
            "node_class",
            "collection_class",
        ],
        &[
            "subject",
            "method",
            "planets",
            "mean",
            "osculating",
            "node_class",
            "collection_class",
        ],
    )?;
    let subject = &bound_subject;
    let method = bound_method.as_str();
    let node_class = &bound_node_class;
    let collection_class = &bound_collection_class;
    let py = subject.py();
    let day = subject.getattr("julian_day")?;
    if day.is_none() {
        return Err(crate::canonical::application_error(
            py,
            "Subject is missing Julian Day — cannot compute planetary nodes (composite subjects are not supported here).",
            None,
        ));
    }
    let day =
        kerykeion_core::techniques::predictive::admit_julian_day(day.extract().ok(), "julian_day")
            .map_err(|error| core_error(py, error))?;
    calculate(
        py,
        NodeCalculation {
            day,
            iso: subject.getattr("iso_formatted_utc_datetime")?.extract()?,
            method,
            planets,
        },
        SessionConfiguration {
            zodiac_type: subject.getattr("zodiac_type")?.extract()?,
            sidereal_mode: subject.getattr("sidereal_mode")?.extract()?,
            custom_ayanamsa_t0: subject.getattr("custom_ayanamsa_t0")?.extract()?,
            custom_ayanamsa_ayan_t0: subject.getattr("custom_ayanamsa_ayan_t0")?.extract()?,
            ..Default::default()
        },
        [mean, osculating],
        node_class,
        collection_class,
    )
}
#[derive(pyo3::FromPyObject)]
#[pyo3(from_item_all)]
struct NodesFromJulianDayRequest<'py> {
    day: Bound<'py, PyAny>,
    method: pyo3::pybacked::PyBackedStr,
    planets: Option<Vec<String>>,
    mean: i32,
    osculating: i32,
    node_class: Bound<'py, PyAny>,
    collection_class: Bound<'py, PyAny>,
}

#[pyfunction]
#[pyo3(signature=(**request))]
fn nodes_from_julian_day<'py>(
    request_python: pyo3::Python<'py>,
    request: Option<&pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> PyResult<Bound<'py, PyAny>> {
    let NodesFromJulianDayRequest {
        day: bound_day,
        method: bound_method,
        planets,
        mean,
        osculating,
        node_class: bound_node_class,
        collection_class: bound_collection_class,
    } = crate::convert::request::extract(
        request_python,
        request,
        &[
            "day",
            "method",
            "planets",
            "mean",
            "osculating",
            "node_class",
            "collection_class",
        ],
        &[
            "day",
            "method",
            "planets",
            "mean",
            "osculating",
            "node_class",
            "collection_class",
        ],
    )?;
    let day = &bound_day;
    let method = bound_method.as_str();
    let node_class = &bound_node_class;
    let collection_class = &bound_collection_class;
    let py = day.py();
    let day =
        kerykeion_core::techniques::predictive::admit_julian_day(day.extract().ok(), "julian_day")
            .map_err(|error| core_error(py, error))?;
    calculate(
        py,
        NodeCalculation {
            day,
            iso: String::new(),
            method,
            planets,
        },
        Default::default(),
        [mean, osculating],
        node_class,
        collection_class,
    )
}
pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(nodes_derive_aliases, module)?)?;
    module.add_function(wrap_pyfunction!(nodes_from_subject, module)?)?;
    module.add_function(wrap_pyfunction!(nodes_from_julian_day, module)?)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn node_point_constructor_matches_independent_public_geometry_in_every_sign() {
        let _guard = crate::PYTHON_TEST_LOCK.lock().unwrap();
        Python::initialize();
        Python::attach(|py| -> PyResult<()> {
            let reference = py
                .import("kerykeion.utilities.core")?
                .getattr("get_kerykeion_point_from_degree")?;
            for sign in 0..12 {
                let expected = reference.call1((
                    f64::from(sign) * 30.0 + 0.125,
                    "Mars",
                    "AstrologicalPoint",
                ))?;
                let typed: ChartPoint = crate::convert::extract_model(&expected)?;
                let actual = point(py, &typed)?;
                assert!(actual.get_type().is(expected.get_type()));
                assert!(
                    actual
                        .getattr("model_fields_set")?
                        .eq(expected.getattr("model_fields_set")?)?
                );
                for method in ["model_dump", "model_dump_json"] {
                    assert!(
                        actual
                            .call_method0(method)?
                            .eq(expected.call_method0(method)?)?
                    );
                    let options = PyDict::new(py);
                    options.set_item("exclude_unset", true)?;
                    assert!(
                        actual
                            .call_method(method, (), Some(&options))?
                            .eq(expected.call_method(method, (), Some(&options))?)?
                    );
                }
            }
            Ok(())
        })
        .unwrap();
    }
}
