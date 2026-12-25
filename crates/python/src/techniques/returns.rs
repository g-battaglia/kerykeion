//! Typed return-factory arguments, captured backend services and public models.
use crate::convert::ephe::CapturedEphe;
use crate::convert::{callback_error, core_error, extract_model};
use kerykeion_core::{
    KerykeionError, Result,
    backend::*,
    configuration::settings::BodyId,
    foundation::{
        enums::ZodiacType,
        models::Subject,
        systems::{Perspective, SiderealMode},
    },
    techniques::returns::*,
};
use pyo3::{
    prelude::*,
    types::{PyDict, PyList, PyTuple, PyType},
};
use std::collections::HashMap;

fn mode(py: Python<'_>, value: Option<String>) -> PyResult<Option<SiderealMode>> {
    value
        .map(|value| {
            value.parse().map_err(|_| {
                core_error(
                    py,
                    kerykeion_core::subjects::subject::birth_name_error(
                        "NakshatraAyanamsa",
                        &value,
                    ),
                )
            })
        })
        .transpose()
}
fn diagnostic(py: Python<'_>, level: &str, message: &str) -> Result<()> {
    py.import("logging")
        .and_then(|logger| logger.call_method1(level, (message,)))
        .map(|_| ())
        .map_err(callback_error)
}
#[derive(pyo3::FromPyObject)]
#[pyo3(from_item_all)]
struct PlanetaryReturnInitializeRequest<'py> {
    subject: Bound<'py, PyAny>,
    city: Option<String>,
    nation: Option<String>,
    lng: Option<f64>,
    lat: Option<f64>,
    tz_str: Option<String>,
    online: bool,
    username: Option<String>,
    cache_days: i64,
    altitude: Option<f64>,
    custom_t0: Option<f64>,
    custom_angle: Option<f64>,
    stars: Option<Vec<String>>,
    dignities: bool,
    nakshatra: bool,
    ayanamsa: Bound<'py, PyAny>,
    gauquelin: bool,
    nutation: bool,
    local_space: bool,
    unset: Bound<'py, PyAny>,
    default_ayanamsa: Option<String>,
    default_username: String,
    username_warning: String,
}

#[pyfunction]
#[pyo3(signature=(**request))]
fn planetary_return_initialize<'py>(
    py: Python<'py>,
    request: Option<&pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> PyResult<Bound<'py, PyDict>> {
    let PlanetaryReturnInitializeRequest {
        subject: bound_subject,
        city,
        nation,
        lng,
        lat,
        tz_str,
        online,
        username,
        cache_days,
        altitude,
        custom_t0,
        custom_angle,
        stars,
        dignities,
        nakshatra,
        ayanamsa: bound_ayanamsa,
        gauquelin,
        nutation,
        local_space,
        unset: bound_unset,
        default_ayanamsa,
        default_username,
        username_warning,
    } = crate::convert::request::extract_complete(
        py,
        request,
        &[
            "subject",
            "city",
            "nation",
            "lng",
            "lat",
            "tz_str",
            "online",
            "username",
            "cache_days",
            "altitude",
            "custom_t0",
            "custom_angle",
            "stars",
            "dignities",
            "nakshatra",
            "ayanamsa",
            "gauquelin",
            "nutation",
            "local_space",
            "unset",
            "default_ayanamsa",
            "default_username",
            "username_warning",
        ],
    )?;
    let subject = &bound_subject;
    let ayanamsa = &bound_ayanamsa;
    let unset = &bound_unset;
    let omitted = ayanamsa.is(unset);
    let explicit = if omitted {
        None
    } else {
        Some(mode(py, ayanamsa.extract()?)?)
    };
    let natal = natal_subject(subject)?;
    let configuration = resolve_configuration(
        &natal,
        ReturnEnrichments {
            options: ReturnOptions {
                active_fixed_stars: stars,
                calculate_dignities: dignities,
                calculate_nakshatra: nakshatra,
                nakshatra_ayanamsa: explicit,
            },
            calculate_gauquelin: gauquelin,
            calculate_nutation: nutation,
            calculate_local_space: local_space,
            custom_ayanamsa_t0: custom_t0,
            custom_ayanamsa_ayan_t0: custom_angle,
        },
        mode(py, default_ayanamsa)?,
    )
    .map_err(|error| core_error(py, error))?;
    let ttl = if cache_days <= 0 {
        0
    } else {
        u32::try_from(cache_days)
            .map_err(|_| pyo3::exceptions::PyValueError::new_err("cache expiration is too large"))?
    };
    let resolved = resolve_location(
        ReturnLocationInput {
            city,
            nation,
            lng,
            lat,
            tz_str,
            online,
            username,
            cache_days: ttl,
            altitude,
        },
        &kerykeion_core::subjects::location::HttpGeonamesTransport::new(),
        &default_username,
        &username_warning,
        &|level, message| diagnostic(py, level, message),
    )
    .map_err(|error| core_error(py, error))?;
    let attributes = PyDict::new(py);
    attributes.set_item("subject", subject)?;
    attributes.set_item("online", online)?;
    attributes.set_item("cache_expire_after_days", cache_days)?;
    attributes.set_item("altitude", altitude)?;
    attributes.set_item("custom_ayanamsa_t0", configuration.custom_ayanamsa_t0)?;
    attributes.set_item(
        "custom_ayanamsa_ayan_t0",
        configuration.custom_ayanamsa_ayan_t0,
    )?;
    attributes.set_item("active_fixed_stars", configuration.active_fixed_stars)?;
    attributes.set_item("calculate_dignities", configuration.calculate_dignities)?;
    attributes.set_item("calculate_nakshatra", configuration.calculate_nakshatra)?;
    attributes.set_item(
        "nakshatra_ayanamsa",
        configuration.nakshatra_ayanamsa.map(|value| value.as_str()),
    )?;
    attributes.set_item("calculate_gauquelin", configuration.calculate_gauquelin)?;
    attributes.set_item("calculate_nutation", configuration.calculate_nutation)?;
    attributes.set_item("calculate_local_space", configuration.calculate_local_space)?;
    attributes.set_item("geonames_username", resolved.username)?;
    attributes.set_item("city", resolved.location.city)?;
    attributes.set_item("nation", resolved.location.nation)?;
    attributes.set_item("lng", resolved.location.lng)?;
    attributes.set_item("lat", resolved.location.lat)?;
    attributes.set_item("tz_str", resolved.location.tz_str)?;
    if let Some(data) = resolved.city_data {
        let fields = PyDict::new(py);
        for (key, value) in data {
            fields.set_item(key, pythonize::pythonize(py, &value)?)?;
        }
        attributes.set_item("city_data", fields)?;
    }
    Ok(attributes)
}
/// Returns require a dated natal subject even at construction. A copied model
/// may contain an explicit null despite the required Pydantic field.
fn natal_subject(subject: &Bound<'_, PyAny>) -> PyResult<Subject> {
    if subject.getattr("julian_day")?.is_none() {
        return Err(core_error(
            subject.py(),
            KerykeionError::InvalidConfiguration(
                "Subject is missing Julian Day — planetary returns require a dated natal subject."
                    .into(),
            ),
        ));
    }
    extract_model(subject)
}

/// Re-read mutable factory settings at the start of each search.
fn factory(py: Python<'_>, configuration: &Bound<'_, PyDict>) -> PyResult<ReturnFactory> {
    let field = |name| {
        configuration.get_item(name)?.ok_or_else(|| {
            pyo3::exceptions::PyAttributeError::new_err(format!(
                "PlanetaryReturnFactory has no attribute {name:?}"
            ))
        })
    };
    let natal = natal_subject(&field("subject")?)?;
    let location = ReturnLocation::offline(
        field("lng")?.extract()?,
        field("lat")?.extract()?,
        field("tz_str")?.extract::<Option<String>>()?.as_deref(),
        field("city")?.extract()?,
        field("nation")?.extract()?,
        field("altitude")?.extract()?,
    )
    .map_err(|error| core_error(py, error))?;
    let settings = ReturnConfiguration {
        active_fixed_stars: field("active_fixed_stars")?.extract()?,
        calculate_dignities: field("calculate_dignities")?.extract()?,
        calculate_nakshatra: field("calculate_nakshatra")?.extract()?,
        calculate_gauquelin: field("calculate_gauquelin")?.extract()?,
        calculate_nutation: field("calculate_nutation")?.extract()?,
        calculate_local_space: field("calculate_local_space")?.extract()?,
        nakshatra_ayanamsa: mode(py, field("nakshatra_ayanamsa")?.extract()?)?,
        custom_ayanamsa_t0: field("custom_ayanamsa_t0")?.extract()?,
        custom_ayanamsa_ayan_t0: field("custom_ayanamsa_ayan_t0")?.extract()?,
    };
    Ok(ReturnFactory::from_resolved(natal, location, settings))
}
/// The same captured ephemeris supplies the four return solvers and refinements.
/// Python replacement callbacks receive only public typed operands.
struct ReturnBackend<'a, 'py> {
    captured: &'a CapturedEphe<'py>,
}
fn flags(zodiac: ZodiacType, perspective: Perspective) -> i32 {
    2 | 256
        | if zodiac == ZodiacType::Sidereal {
            65536
        } else {
            0
        }
        | match perspective {
            Perspective::TrueGeocentric => 16,
            Perspective::Topocentric => 32768,
            Perspective::Heliocentric => 8,
            Perspective::Barycentric => 16384,
            _ => 0,
        }
}
impl ReturnBackend<'_, '_> {
    fn native<T>(&self, call: impl FnOnce(&dyn EphemerisBackend) -> Result<T>) -> Result<T> {
        self.captured.with_native(call).unwrap_or_else(|| {
            Err(KerykeionError::UnsupportedCapability {
                operation: "native return service".into(),
                reason: "the supplied provider has no native session".into(),
            })
        })
    }
    fn crossing(
        &self,
        name: &str,
        request: &ReturnCrossingRequest,
        body: Option<BodyId>,
    ) -> Result<Bound<'_, PyAny>> {
        let run = || -> PyResult<_> {
            let callback = self.captured.operation(name)?;
            let py = callback.py();
            let operands = PyList::empty(py);
            if let Some(body) = body {
                operands.append(body.raw())?;
            }
            if name != "mooncross_node_ut" {
                operands.append(request.target_longitude)?;
            }
            operands.append(request.julian_day)?;
            operands.append(flags(request.zodiac, request.perspective))?;
            let keywords = PyDict::new(py);
            if request.backwards {
                keywords.set_item("backwards", true)?;
            }
            callback.call(PyTuple::new(py, operands.iter())?, Some(&keywords))
        };
        run().map_err(callback_error)
    }
    fn native_crossing<T>(
        &self,
        request: &ReturnCrossingRequest,
        call: impl FnOnce(&dyn EphemerisBackend) -> Result<T>,
    ) -> Result<T> {
        self.native(|backend| {
            if request.backwards && ReturnCrossingService::engine(backend) == EngineId::Swiss {
                return Err(KerykeionError::InvalidType(
                    "the built-in Swiss crossing does not accept backwards".into(),
                ));
            }
            call(backend)
        })
    }
}
impl PositionService for ReturnBackend<'_, '_> {
    fn ecliptic_longitude_speed(&self, request: &PositionRequest) -> Result<(f64, f64)> {
        if self.captured.original("calc_ut") {
            return self.native(|native| native.ecliptic_longitude_speed(request));
        }
        self.position(request)
            .map(|position| (position.longitude, position.longitude_speed))
    }

    fn engine(&self) -> EngineId {
        self.captured
            .with_native(|native| PositionService::engine(native))
            .unwrap_or(EngineId::Swiss)
    }
    fn position(&self, request: &PositionRequest) -> Result<EclipticPosition> {
        if self.captured.original("calc_ut") {
            return self.native(|native| native.position(request));
        }
        let run = || -> PyResult<_> {
            let callback = self.captured.operation("calc_ut")?;
            let position = callback
                .call1((
                    request.julian_day,
                    request.body.raw(),
                    flags(request.zodiac, request.perspective),
                ))?
                .get_item(0)?
                .extract::<[f64; 6]>()?;
            Ok(EclipticPosition {
                longitude: position[0],
                latitude: position[1],
                distance: position[2],
                longitude_speed: position[3],
                latitude_speed: position[4],
                distance_speed: position[5],
                declination: 0.0,
                source: EphemerisSource::Other,
                precision_class: PrecisionClass::Ephemeris,
                source_is_requested: false,
            })
        };
        run().map_err(callback_error)
    }
}
impl ReturnCrossingService for ReturnBackend<'_, '_> {
    fn engine(&self) -> EngineId {
        PositionService::engine(self)
    }
    fn solar_crossing(&self, request: &ReturnCrossingRequest) -> Result<f64> {
        if self.captured.original("solcross_ut") {
            self.native_crossing(request, |native| native.solar_crossing(request))
        } else {
            self.crossing("solcross_ut", request, None)?
                .extract()
                .map_err(callback_error)
        }
    }
    fn lunar_crossing(&self, request: &ReturnCrossingRequest) -> Result<f64> {
        if self.captured.original("mooncross_ut") {
            self.native_crossing(request, |native| native.lunar_crossing(request))
        } else {
            self.crossing("mooncross_ut", request, None)?
                .extract()
                .map_err(callback_error)
        }
    }
    fn lunar_node_crossing(&self, request: &ReturnCrossingRequest) -> Result<LunarNodeCrossing> {
        if self.captured.original("mooncross_node_ut") {
            self.native_crossing(request, |native| native.lunar_node_crossing(request))
        } else {
            let value = self
                .crossing("mooncross_node_ut", request, None)?
                .extract::<(f64, f64, f64)>()
                .map_err(callback_error)?;
            Ok(LunarNodeCrossing {
                julian_day: value.0,
                longitude: value.1,
                latitude: value.2,
            })
        }
    }
    fn heliocentric_crossing(&self, request: &ReturnCrossingRequest, body: BodyId) -> Result<f64> {
        if self.captured.original("helio_cross_ut") {
            self.native_crossing(request, |native| {
                native.heliocentric_crossing(request, body)
            })
        } else {
            self.crossing("helio_cross_ut", request, Some(body))?
                .extract()
                .map_err(callback_error)
        }
    }
}
fn selected(mode: u8, arg: Option<String>) -> ReturnSearch {
    match mode {
        0 => ReturnSearch::SolarLunar(arg.unwrap_or_else(|| "None".into())),
        1 => ReturnSearch::Heliocentric(arg.unwrap_or_else(|| "None".into())),
        _ => ReturnSearch::LunarNode,
    }
}
fn planets(table: &Bound<'_, PyAny>) -> PyResult<Option<HashMap<String, BodyId>>> {
    if table.is_none() {
        return Ok(None);
    }
    let table = table.cast::<PyDict>()?;
    table
        .iter()
        .map(|(key, value)| Ok((key.extract()?, BodyId(value.extract()?))))
        .collect::<PyResult<_>>()
        .map(Some)
}
/// Match a complete public subject dump without calling a Python serializer.
fn complete_fields(py: Python<'_>, fields: &Bound<'_, PyDict>, name: &str) -> PyResult<()> {
    let names = crate::convert::models::canonical_fields(name).ok_or_else(|| {
        pyo3::exceptions::PyTypeError::new_err("unknown canonical return declaration")
    })?;
    for name in names {
        if !fields.contains(*name)? {
            if matches!(
                *name,
                "fixed_stars"
                    | "active_midpoints"
                    | "ephemeris_warnings"
                    | "polar_house_fallbacks"
                    | "coincident_house_cusps"
                    | "affects"
            ) {
                fields.set_item(*name, PyList::empty(py))?;
            } else {
                fields.set_item(*name, py.None())?;
            }
        }
    }
    Ok(())
}
fn result<'py>(
    py: Python<'py>,
    mut subject: Subject,
    name: String,
    kind: ReturnType,
    class: &Bound<'py, PyType>,
) -> PyResult<Bound<'py, PyAny>> {
    subject.name = name;
    let fields = crate::convert::models::project(py, &subject)?.cast_into::<PyDict>()?;
    fields.set_item("return_type", kind.as_str())?;
    complete_fields(py, &fields, "PlanetReturnModel")?;
    for (name, value) in fields.iter() {
        if let Ok(point) = value.cast::<PyDict>() {
            if point.contains("point_type")? {
                complete_fields(py, point, "KerykeionPointModel")?;
            }
        } else if let Ok(values) = value.cast::<PyList>() {
            for value in values.iter() {
                if let Ok(value) = value.cast::<PyDict>() {
                    if value.contains("point_type")? {
                        complete_fields(py, value, "KerykeionPointModel")?;
                    } else if name.extract::<String>()? == "ephemeris_warnings" {
                        complete_fields(py, value, "EphemerisWarningModel")?;
                    } else if name.extract::<String>()? == "polar_house_fallbacks" {
                        complete_fields(py, value, "PolarHouseFallbackModel")?;
                    }
                }
            }
        }
    }
    crate::convert::models::validate_registered_model(class.as_any(), fields.as_any())
}
struct ReturnQuery<'a> {
    jd: f64,
    search: &'a ReturnSearch,
    backwards: bool,
    table: Option<&'a HashMap<String, BodyId>>,
}

fn execute<'py>(
    py: Python<'py>,
    factory: &ReturnFactory,
    captured: &CapturedEphe<'py>,
    paths: &kerykeion_core::foundation::host_timezone::HostTimezonePaths,
    query: ReturnQuery<'_>,
) -> Result<(Subject, String, ReturnType)> {
    let ReturnQuery {
        jd,
        search,
        backwards,
        table,
    } = query;
    let recast =
        factory.prepare_julian_day(&ReturnBackend { captured }, jd, search, backwards, table)?;
    let prepared = kerykeion_core::techniques::progressions::PreparedProgression {
        birth: recast.request.birth,
        iso_utc: Some(recast.request.iso_utc_time),
        target_jd: jd,
        progressed_jd: jd,
    };
    let (subject, _) =
        crate::secondary_progressions::recast_with_paths(py, captured, prepared, paths)
            .map_err(callback_error)?;
    Ok((subject, recast.name, recast.return_type))
}
#[derive(pyo3::FromPyObject)]
#[pyo3(from_item_all)]
struct PlanetaryReturnJulianDayRequest<'py> {
    configuration: Bound<'py, PyDict>,
    jd: f64,
    arg: Option<String>,
    backwards: bool,
    mode: u8,
    table: Bound<'py, PyAny>,
    result_type: Bound<'py, PyType>,
}

#[pyfunction]
#[pyo3(signature=(**request))]
fn planetary_return_julian_day<'py>(
    py: Python<'py>,
    request: Option<&pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> PyResult<Bound<'py, PyAny>> {
    let request = crate::convert::request::extract_complete::<PlanetaryReturnJulianDayRequest<'py>>(
        py,
        request,
        &[
            "configuration",
            "jd",
            "arg",
            "backwards",
            "mode",
            "table",
            "result_type",
        ],
    )?;
    calculate_return_day(py, request)
}

fn calculate_return_day<'py>(
    py: Python<'py>,
    request: PlanetaryReturnJulianDayRequest<'py>,
) -> PyResult<Bound<'py, PyAny>> {
    let PlanetaryReturnJulianDayRequest {
        configuration,
        jd,
        arg,
        backwards,
        mode,
        table: bound_table,
        result_type: bound_result_type,
    } = request;
    let table = &bound_table;
    let result_type = &bound_result_type;
    let factory = factory(py, &configuration)?;
    let captured = CapturedEphe::capture(py)?;
    let table = planets(table)?;
    let paths = crate::host_timezone_bridge::python_paths(py)?;
    let (subject, name, kind) = execute(
        py,
        &factory,
        &captured,
        &paths,
        ReturnQuery {
            jd,
            search: &selected(mode, arg),
            backwards,
            table: table.as_ref(),
        },
    )
    .map_err(|error| core_error(py, error))?;
    result(py, subject, name, kind, result_type)
}
#[derive(pyo3::FromPyObject)]
#[pyo3(from_item_all)]
struct PlanetaryReturnIsoRequest<'py> {
    configuration: Bound<'py, PyDict>,
    iso: String,
    arg: Option<String>,
    backwards: bool,
    mode: u8,
    table: Bound<'py, PyAny>,
    result_type: Bound<'py, PyType>,
}

#[pyfunction]
#[pyo3(signature=(**request))]
fn planetary_return_iso<'py>(
    py: Python<'py>,
    request: Option<&pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> PyResult<Bound<'py, PyAny>> {
    let PlanetaryReturnIsoRequest {
        configuration,
        iso,
        arg,
        backwards,
        mode,
        table: bound_table,
        result_type: bound_result_type,
    } = crate::convert::request::extract_complete(
        py,
        request,
        &[
            "configuration",
            "iso",
            "arg",
            "backwards",
            "mode",
            "table",
            "result_type",
        ],
    )?;
    let table = &bound_table;
    let result_type = &bound_result_type;
    let factory = factory(py, &configuration)?;
    let captured = CapturedEphe::capture(py)?;
    let table = planets(table)?;
    let paths = crate::host_timezone_bridge::python_paths(py)?;
    let search = selected(mode, arg);
    let (subject, name, kind) = settled_return_with(
        &iso,
        backwards,
        &|jd| {
            execute(
                py,
                &factory,
                &captured,
                &paths,
                ReturnQuery {
                    jd,
                    search: &search,
                    backwards,
                    table: table.as_ref(),
                },
            )
        },
        &|value| Ok(value.0.julian_day),
    )
    .map_err(|error| core_error(py, error))?;
    result(py, subject, name, kind, result_type)
}
#[derive(pyo3::FromPyObject)]
#[pyo3(from_item_all)]
struct PlanetaryReturnDateRequest<'py> {
    configuration: Bound<'py, PyDict>,
    year: i32,
    month: i32,
    day: i32,
    arg: Option<String>,
    backwards: bool,
    mode: u8,
    table: Bound<'py, PyAny>,
    result_type: Bound<'py, PyType>,
    deprecated: Option<String>,
}

#[pyfunction]
#[pyo3(signature=(**request))]
fn planetary_return_date<'py>(
    py: Python<'py>,
    request: Option<&pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> PyResult<Bound<'py, PyAny>> {
    let PlanetaryReturnDateRequest {
        configuration,
        year,
        month,
        day,
        arg,
        backwards,
        mode,
        table: bound_table,
        result_type: bound_result_type,
        deprecated,
    } = crate::convert::request::extract_complete(
        py,
        request,
        &[
            "configuration",
            "year",
            "month",
            "day",
            "arg",
            "backwards",
            "mode",
            "table",
            "result_type",
            "deprecated",
        ],
    )?;
    if let Some(method) = deprecated {
        let message = format!(
            "{method} is deprecated and will be removed in kerykeion 7.0.0; use next_return_from_date instead"
        );
        py.import("warnings")?.call_method1(
            "warn",
            (
                message,
                py.get_type::<pyo3::exceptions::PyDeprecationWarning>(),
            ),
        )?;
    }
    let jd =
        return_date_seed(year, month, day, mode == 0).map_err(|error| core_error(py, error))?;
    calculate_return_day(
        py,
        PlanetaryReturnJulianDayRequest {
            configuration,
            jd,
            arg,
            backwards,
            mode,
            table: bound_table,
            result_type: bound_result_type,
        },
    )
}
pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(planetary_return_initialize, module)?)?;
    module.add_function(wrap_pyfunction!(planetary_return_julian_day, module)?)?;
    module.add_function(wrap_pyfunction!(planetary_return_iso, module)?)?;
    module.add_function(wrap_pyfunction!(planetary_return_date, module)?)?;
    Ok(())
}
