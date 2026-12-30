//! Typed eclipse services, captured calendar/session and canonical public models.
use std::cell::RefCell;

use crate::convert::ephe::{CapturedEphe, CapturedPositions, EphemerisHandle};
use crate::convert::{callback_error, core_error};
use kerykeion_core::backend::session::configuration::SessionConfiguration;
use kerykeion_core::foundation::enums::ZodiacType;
use kerykeion_core::foundation::systems::{SiderealMode, parse_search_zodiac};
use kerykeion_core::sky::eclipses::{
    EclipseEphemeris, EclipseFlags, EclipseRecord, EclipseRecords, LunarScanHit, SolarScanHit,
    ZodiacConfig,
};
use kerykeion_core::{KerykeionError, Result};
use pyo3::exceptions::{
    PyAttributeError, PyException, PyIndexError, PyNotImplementedError, PyRuntimeError,
};
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyList, PyType};

struct Config {
    base: i32,
    speed: i32,
    sidereal: i32,
    sun: i32,
    moon: i32,
    masks: EclipseFlags,
}
impl Config {
    fn capture(
        captured: &CapturedEphe<'_>,
        masks: [i32; 5],
        zodiac: ZodiacType,
        count: usize,
    ) -> PyResult<Self> {
        let provider = &captured.provider;
        Ok(Self {
            base: provider.getattr("FLG_SWIEPH")?.extract()?,
            speed: provider.getattr("FLG_SPEED")?.extract()?,
            sidereal: if zodiac == ZodiacType::Sidereal {
                provider.getattr("FLG_SIDEREAL")?.extract()?
            } else {
                0
            },
            sun: if count > 0 {
                provider.getattr("SUN")?.extract()?
            } else {
                0
            },
            moon: if count > 0 {
                provider.getattr("MOON")?.extract()?
            } else {
                1
            },
            masks: EclipseFlags {
                total: masks[0],
                annular_total: masks[1],
                annular: masks[2],
                partial: masks[3],
                penumbral: masks[4],
            },
        })
    }
}
struct Provider<'a, 'py> {
    captured: &'a CapturedEphe<'py>,
    positions: RefCell<Option<CapturedPositions<'a, 'py>>>,
    config: Config,
}
impl<'a, 'py> Provider<'a, 'py> {
    fn configure(&self, zodiac: ZodiacType, mode: Option<&str>) -> Result<()> {
        let flags = self.config.base
            | self.config.speed
            | if zodiac == ZodiacType::Sidereal {
                self.config.sidereal
            } else {
                0
            };
        self.captured
            .positions(
                flags,
                SessionConfiguration {
                    zodiac_type: Some(zodiac.as_str().into()),
                    sidereal_mode: mode.map(str::to_owned),
                    ..Default::default()
                },
            )
            .map(|positions| {
                self.positions.replace(Some(positions));
            })
            .map_err(callback_error)
    }
    fn finish(&self) -> PyResult<()> {
        let positions = self.positions.borrow_mut().take();
        positions
            .map(CapturedPositions::finish)
            .transpose()
            .map(|_| ())
    }

    fn optional(&self, name: &str) -> Option<&Bound<'py, PyAny>> {
        // Source Swiss has none of these three catalog extensions. An explicit
        // replacement callback remains admitted on either a custom or native handle.
        if self.captured.provider.is_instance_of::<EphemerisHandle>()
            && self.captured.original(name)
        {
            None
        } else {
            self.captured
                .operation(name)
                .ok()
                .filter(|operation| !operation.is_none())
        }
    }
    fn scan_error(&self, kind: &str, jd: f64, error: PyErr) -> KerykeionError {
        let py = self.captured.provider.py();
        if !error.is_instance_of::<PyException>(py) {
            return callback_error(error);
        }
        let detail = match error.value(py).str().and_then(|s| s.extract::<String>()) {
            Ok(value) => value,
            Err(error) => return callback_error(error),
        };
        kerykeion_core::sky::eclipses::search_failure(kind, jd, &detail, callback_error(error))
    }
    fn raw(
        &self,
        jd: f64,
        solar: bool,
        location: Option<(f64, f64)>,
    ) -> Result<(i32, Vec<f64>, Vec<f64>)> {
        let (name, label) = match (solar, location.is_some()) {
            (true, true) => ("sol_eclipse_when_loc", "Local solar"),
            (true, false) => ("sol_eclipse_when_glob", "Global solar"),
            (false, true) => ("lun_eclipse_when_loc", "Local lunar"),
            (false, false) => ("lun_eclipse_when", "Global lunar"),
        };
        if self.captured.original(name) {
            if let Some(result) = self.captured.with_native_leb(|backend| {
                if let Some((lat, lng)) = location {
                    let (flags, times, attributes) = if solar {
                        backend.sol_eclipse_when_loc_raw(
                            jd,
                            (lng, lat, 0.0),
                            self.config.base,
                            false,
                        )?
                    } else {
                        backend.lun_eclipse_when_loc_raw(
                            jd,
                            (lng, lat, 0.0),
                            self.config.base,
                            false,
                        )?
                    };
                    Ok((flags, times.to_vec(), attributes.to_vec()))
                } else {
                    // A global scan reads only the maximum and the type.
                    let (flags, maximum) = if solar {
                        backend.sol_eclipse_maximum_when_glob_raw(jd, self.config.base, 0, false)?
                    } else {
                        backend.lun_eclipse_maximum_when_raw(jd, self.config.base, 0, false)?
                    };
                    Ok((flags, vec![maximum], Vec::new()))
                }
            }) {
                return result
                    .and_then(|value| value.map_err(crate::errors::native_eclipse_error))
                    .map_err(|error| self.scan_error(label, jd, error));
            }

            return Err(callback_error(PyNotImplementedError::new_err(
                "the typed eclipse service requires the native Swiss owner",
            )));
        }
        // The primitive call and tuple assignment are the Source try block.
        // Contact indexing and attribute conversion happen outside that handler.
        let assigned = (|| -> PyResult<_> {
            let operation = self.captured.operation(name)?;
            let result = if let Some((lat, lng)) = location {
                operation.call1((jd, (lng, lat, 0.0), self.config.base))?
            } else if solar {
                operation.call1((jd, self.config.base))?
            } else {
                operation.call1((jd, self.config.base, 0))?
            };
            let items = crate::canonical::unpack(&result, if location.is_some() { 3 } else { 2 })?;
            let flags = items[0].extract::<i32>()?;
            Ok((flags, items[1].clone(), items.get(2).cloned()))
        })()
        .map_err(|error| self.scan_error(label, jd, error))?;
        let maximum = assigned
            .1
            .get_item(0)
            .and_then(|v| v.extract::<f64>())
            .map_err(callback_error)?;
        // A zero maximum never reads local attributes in Source.
        let attributes = if maximum == 0.0 {
            Vec::new()
        } else {
            assigned
                .2
                .map(|value| value.extract::<Vec<f64>>())
                .transpose()
                .map_err(callback_error)?
                .unwrap_or_default()
        };
        Ok((assigned.0, vec![maximum], attributes))
    }
    fn solar(&self, jd: f64, location: Option<(f64, f64)>) -> Result<Option<SolarScanHit>> {
        let (flags, times, attrs) = self.raw(jd, true, location)?;
        let maximum = *times
            .first()
            .ok_or_else(|| callback_error(PyIndexError::new_err("tuple index out of range")))?;
        Ok((maximum != 0.0).then(|| SolarScanHit {
            kind: self.config.masks.solar(flags),
            time_maximum_jd: maximum,
            magnitude: attrs.first().copied(),
            obscuration: attrs.get(2).copied(),
            sun_altitude: attrs.get(5).copied(),
            saros: None,
            gamma: None,
            duration_minutes: None,
        }))
    }
    fn lunar(&self, jd: f64, location: Option<(f64, f64)>) -> Result<Option<LunarScanHit>> {
        let (flags, times, attrs) = self.raw(jd, false, location)?;
        let maximum = *times
            .first()
            .ok_or_else(|| callback_error(PyIndexError::new_err("tuple index out of range")))?;
        Ok((maximum != 0.0).then(|| LunarScanHit {
            kind: self.config.masks.lunar(flags),
            time_maximum_jd: maximum,
            magnitude_umbral: attrs.first().copied(),
            magnitude_penumbral: attrs.get(1).copied(),
            saros: None,
        }))
    }
    fn longitude(&self, jd: f64, body: i32) -> Result<f64> {
        let positions = self.positions.borrow_mut().take().ok_or_else(|| {
            callback_error(PyRuntimeError::new_err(
                "eclipse positions are already in use",
            ))
        })?;
        let value = positions.calc_ut(jd, body).and_then(|(values, _)| {
            values
                .first()
                .copied()
                .ok_or_else(|| PyIndexError::new_err("tuple index out of range"))
        });
        self.positions.replace(Some(positions));
        value.map_err(callback_error)
    }
    fn saros(&self, jd: f64, kind: &str) -> Result<Option<i64>> {
        if self.captured.original("get_saros_number")
            && let Some(result) = self.captured.with_native_leb(|_| {
                kerykeion_core::backend::libephemeris::saros_series_number(jd, kind)
            })
        {
            return result.map_err(callback_error)?.map(Some);
        }
        self.optional("get_saros_number")
            .map(|operation| {
                let value = operation.call1((jd, kind))?;
                value
                    .py()
                    .get_type::<pyo3::types::PyInt>()
                    .call1((value,))?
                    .extract::<i64>()
            })
            .transpose()
            .map_err(callback_error)
    }
    fn log(&self, label: &str, error: &PyErr) -> PyResult<()> {
        let py = self.captured.provider.py();
        crate::diagnostics::python_logger(py, "kerykeion.eclipses.factory")?
            .call_method1("debug", (label, error.value(py)))?;
        Ok(())
    }
}
impl EclipseEphemeris for Provider<'_, '_> {
    fn search_start(
        &self,
        year: i32,
        _: &dyn kerykeion_core::techniques::progressions::ProgressionCalendar,
    ) -> Result<f64> {
        let result = if self.captured.original("julday") {
            self.captured.julday(year, 1, 1, 0.0, true)
        } else {
            self.captured
                .operation("julday")
                .and_then(|operation| operation.call1((year, 1, 1, 0.0))?.extract::<f64>())
        };
        result.map_err(callback_error)
    }
    fn next_solar_global(&self, jd: f64) -> Result<Option<SolarScanHit>> {
        self.solar(jd, None)
    }
    fn next_lunar_global(&self, jd: f64) -> Result<Option<LunarScanHit>> {
        self.lunar(jd, None)
    }
    fn next_solar_local(&self, jd: f64, lat: f64, lng: f64) -> Result<Option<SolarScanHit>> {
        self.solar(jd, Some((lat, lng)))
    }
    fn next_lunar_local(&self, jd: f64, lat: f64, lng: f64) -> Result<Option<LunarScanHit>> {
        self.lunar(jd, Some((lat, lng)))
    }
    fn lunar_magnitudes(&self, jd: f64) -> Result<(f64, f64)> {
        let (a, b) = self.lunar_magnitude_fields(jd)?;
        a.zip(b).ok_or_else(|| {
            KerykeionError::InvalidConfiguration("lunar magnitude attributes are incomplete".into())
        })
    }
    fn lunar_magnitude_fields(&self, jd: f64) -> Result<(Option<f64>, Option<f64>)> {
        let py = self.captured.provider.py();
        let mut values = (None, None);
        let result = (|| -> PyResult<()> {
            if self.captured.original("lun_eclipse_how") {
                if let Some(result) = self.captured.with_native_leb(|backend| {
                    backend.lun_eclipse_how_raw(jd, (0.0, 0.0, 0.0), self.config.base)
                }) {
                    let (_, attributes) = result?.map_err(|error| core_error(py, error))?;
                    values = (Some(attributes[0]), Some(attributes[1]));
                    return Ok(());
                }

                return Err(PyNotImplementedError::new_err(
                    "the typed eclipse service requires the native Swiss owner",
                ));
            }
            let Ok(operation) = self.captured.operation("lun_eclipse_how") else {
                return Ok(());
            };
            if operation.is_none() {
                return Ok(());
            }
            let raw = operation.call1((jd, (0.0, 0.0, 0.0), self.config.base))?;
            let parts = crate::canonical::unpack(&raw, 2)?;
            let attributes = &parts[1];
            if attributes.len()? > 0 {
                values.0 = Some(attributes.get_item(0)?.extract::<f64>()?);
            }
            if attributes.len()? > 1 {
                values.1 = Some(attributes.get_item(1)?.extract::<f64>()?);
            }
            Ok(())
        })();
        if let Err(error) = result {
            if !error.is_instance_of::<PyException>(py) {
                return Err(callback_error(error));
            }
            self.log("Lunar magnitude lookup failed: %s", &error)
                .map_err(callback_error)?;
        }
        Ok(values)
    }
    fn solar_saros_field(&self, jd: f64, _: Option<i32>) -> Result<Option<i64>> {
        self.saros(jd, "solar")
    }
    fn lunar_saros_field(&self, jd: f64, _: Option<i32>) -> Result<Option<i64>> {
        self.saros(jd, "lunar")
    }
    fn solar_gamma(&self, jd: f64, _: Option<f64>) -> Result<Option<f64>> {
        if self.captured.original("sol_eclipse_max_time")
            && let Some(result) = self.captured.with_native_leb(|backend| {
                // Keep the public native method's existing default search radius.
                backend.sol_eclipse_max_time_raw(jd, None, 0.125)
            })
        {
            return result
                .map_err(callback_error)?
                .map(|(_, gamma)| Some(gamma));
        }
        self.optional("sol_eclipse_max_time")
            .map(|operation| {
                let raw = operation.call1((jd,))?;
                let fields = crate::canonical::unpack(&raw, 2)?;
                fields[1].extract::<f64>()
            })
            .transpose()
            .map_err(callback_error)
    }
    fn solar_duration_field(&self, jd: f64, _: Option<f64>) -> Result<Option<Option<f64>>> {
        if self.captured.original("calc_solar_eclipse_duration")
            && let Some(result) = self
                .captured
                .with_native_leb(|backend| backend.calc_solar_eclipse_duration_raw(jd, 2))
        {
            return result
                .map_err(callback_error)?
                .map(|duration| Some(Some(duration)));
        }
        self.optional("calc_solar_eclipse_duration")
            .map(|operation| operation.call1((jd,))?.extract::<f64>().map(Some))
            .transpose()
            .map_err(callback_error)
    }
    fn validate_sidereal_mode(&self, mode: SiderealMode) -> Result<()> {
        let mode = mode.as_str();
        match self.captured.provider.getattr(format!("SIDM_{mode}")) {
            Ok(_) => Ok(()),
            Err(error) if error.is_instance_of::<PyAttributeError>(self.captured.provider.py()) => {
                Err(KerykeionError::InvalidConfiguration(format!(
                    "Unknown sidereal_mode: {}.",
                    kerykeion_core::foundation::utilities::python_repr_str(mode)
                )))
            }
            Err(error) => Err(callback_error(error)),
        }
    }
    fn sun_longitude(&self, jd: f64) -> Result<f64> {
        self.longitude(jd, self.config.sun)
    }
    fn moon_longitude(&self, jd: f64) -> Result<f64> {
        self.longitude(jd, self.config.moon)
    }
    fn scan_failure(&self, _: &str, _: f64, error: KerykeionError) -> KerykeionError {
        error
    }
    fn diagnostic(&self, label: &'static str, error: &KerykeionError) -> Result<()> {
        let py = self.captured.provider.py();
        let error = match error {
            KerykeionError::Callback(error) => error
                .original()
                .downcast_ref::<PyErr>()
                .map(|e| e.clone_ref(py)),
            _ => None,
        }
        .unwrap_or_else(|| PyRuntimeError::new_err(error.to_string()));
        self.log(label, &error).map_err(callback_error)
    }
}

fn model<'py, T: serde::Serialize>(
    py: Python<'py>,
    record: EclipseRecord<T>,
    class: &Bound<'py, PyType>,
) -> PyResult<Bound<'py, PyAny>> {
    let values = pythonize::pythonize(py, &record.value)?.cast_into::<PyDict>()?;
    let fields = PyDict::new(py);
    for name in record.fields {
        fields.set_item(
            name,
            values
                .get_item(name)?
                .unwrap_or_else(|| py.None().into_bound(py)),
        )?;
    }
    crate::convert::models::construct_registered_model(class.as_any(), &fields, None)
}
fn collection<'py>(
    py: Python<'py>,
    records: EclipseRecords,
    solar_class: &Bound<'py, PyType>,
    lunar_class: &Bound<'py, PyType>,
    result_class: &Bound<'py, PyType>,
) -> PyResult<Bound<'py, PyAny>> {
    let solar = PyList::empty(py);
    for event in records.solar {
        solar.append(model(py, event, solar_class)?)?;
    }
    let lunar = PyList::empty(py);
    for event in records.lunar {
        lunar.append(model(py, event, lunar_class)?)?;
    }
    let fields = PyDict::new(py);
    fields.set_item("solar_eclipses", solar)?;
    fields.set_item("lunar_eclipses", lunar)?;
    if let Some((lat, lng)) = records.location {
        fields.set_item("latitude", lat)?;
        fields.set_item("longitude", lng)?;
    }
    crate::convert::models::construct_registered_model(result_class.as_any(), &fields, None)
}
#[derive(pyo3::FromPyObject)]
#[pyo3(from_item_all)]
struct EclipsesSearchRequest<'py> {
    year: Option<i32>,
    count: i64,
    zodiac: String,
    mode: Option<String>,
    location: Option<(f64, f64)>,
    masks: [i32; 5],
    solar_class: Bound<'py, PyType>,
    lunar_class: Bound<'py, PyType>,
    result_class: Bound<'py, PyType>,
}

#[pyfunction]
#[pyo3(signature = (**request))]
fn eclipses_search<'py>(
    py: Python<'py>,
    request: Option<&pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> PyResult<Bound<'py, PyAny>> {
    let EclipsesSearchRequest {
        year,
        count,
        zodiac,
        mode,
        location,
        masks,
        solar_class,
        lunar_class,
        result_class,
    } = crate::convert::request::extract(
        py,
        request,
        &[
            "year",
            "count",
            "zodiac",
            "mode",
            "location",
            "masks",
            "solar_class",
            "lunar_class",
            "result_class",
        ],
        &[
            "year",
            "count",
            "zodiac",
            "mode",
            "location",
            "masks",
            "solar_class",
            "lunar_class",
            "result_class",
        ],
    )?;
    let (zodiac, sidereal) =
        parse_search_zodiac(&zodiac, mode.as_deref()).map_err(|error| core_error(py, error))?;
    let request = kerykeion_core::sky::eclipses::validate_search(count, zodiac, sidereal, location)
        .map_err(|error| core_error(py, error))?;
    let captured = CapturedEphe::capture(py)?;
    let config = Config::capture(&captured, masks, zodiac, request.count())?;
    let provider = Provider {
        captured: &captured,
        positions: RefCell::new(None),
        config,
    };
    let configure = |config: ZodiacConfig| {
        // The public ephemeris session validates supplied options, including a
        // USER selection alongside a tropical frame.
        provider.configure(
            config.zodiac,
            config
                .sidereal
                .map(SiderealMode::as_str)
                .or(mode.as_deref()),
        )
    };
    let result = kerykeion_core::sky::eclipses::search_with_calendar(
        &provider,
        year,
        request,
        &captured,
        Some(&configure),
    )
    .map_err(|e| core_error(py, e));
    match (result, provider.finish()) {
        (Ok(value), Ok(())) => collection(py, value, &solar_class, &lunar_class, &result_class),
        (Err(error), Ok(())) => Err(error),
        (result, Err(cleanup)) => {
            cleanup.set_context(py, result.err());
            Err(cleanup)
        }
    }
}
pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(eclipses_search, module)?)?;
    Ok(())
}
