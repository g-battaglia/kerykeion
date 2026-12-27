//! Typed Moon overview inputs, native services and canonical public construction.
use crate::convert::ephe::CapturedEphe;
use crate::convert::{callback_error, core_error, extract_model, validate_fields};
use crate::sky::geocentric::{MOON, SUN, is_geocentric_longitude};
use kerykeion_core::backend::session::RawRiseTransitQuery;
use kerykeion_core::{
    KerykeionError, Result,
    backend::*,
    configuration::settings::BodyId,
    sky::{lunations::LunationEphemeris, moon_phase::*},
};
use pyo3::{
    exceptions::{PyAttributeError, PyIndexError, PyRuntimeError, PyTypeError, PyValueError},
    prelude::*,
    types::{PyDict, PyTuple},
};

struct Config {
    sun: i32,
    moon: i32,
    flags: i32,
    speed: i32,
    equatorial: i32,
    rise: i32,
    set: i32,
    transit: i32,
    pressure: f64,
    temperature: f64,
    solar_bits: [i32; 4],
    lunar_bits: [i32; 3],
    au: f64,
}
pub(crate) fn public_constant(
    provider: &Bound<'_, PyAny>,
    name: &str,
    default: i32,
) -> PyResult<i32> {
    match provider.getattr(name) {
        Ok(value) => value.extract(),
        Err(error) if error.is_instance_of::<PyAttributeError>(provider.py()) => Ok(default),
        Err(error) => Err(error),
    }
}
impl Config {
    fn capture(
        captured: &CapturedEphe<'_>,
        pressure: f64,
        temperature: f64,
        au: f64,
        solar_bits: [i32; 4],
        lunar_bits: [i32; 3],
    ) -> PyResult<Self> {
        let provider = &captured.provider;
        Ok(Self {
            sun: public_constant(provider, "SUN", 0)?,
            moon: public_constant(provider, "MOON", 1)?,
            flags: public_constant(provider, "FLG_SWIEPH", 2)?,
            speed: public_constant(provider, "FLG_SPEED", 256)?,
            equatorial: public_constant(provider, "FLG_EQUATORIAL", 2048)?,
            rise: public_constant(
                provider,
                "CALC_RISE",
                public_constant(provider, "SE_CALC_RISE", 1)?,
            )?,
            set: public_constant(
                provider,
                "CALC_SET",
                public_constant(provider, "SE_CALC_SET", 2)?,
            )?,
            transit: public_constant(
                provider,
                "CALC_MTRANSIT",
                public_constant(provider, "SE_CALC_MTRANSIT", 4)?,
            )?,
            pressure,
            temperature,
            au,
            solar_bits,
            lunar_bits,
        })
    }
}
pub(crate) struct MoonBackend<'a, 'py> {
    captured: &'a CapturedEphe<'py>,
    config: Config,
    error_class: Bound<'py, PyAny>,
    /// Overview utility path captured separately from the public session path.
    callback_path: Option<&'a Option<String>>,
}
impl<'a, 'py> MoonBackend<'a, 'py> {
    /// Reuse the same typed raw event boundary for the public solar-day owner.
    pub(crate) fn for_solar_events(
        captured: &'a CapturedEphe<'py>,
        pressure: f64,
        temperature: f64,
    ) -> PyResult<Self> {
        Self::new(
            captured,
            Config::capture(
                captured,
                pressure,
                temperature,
                ASTRONOMICAL_UNIT_KM,
                [4, 32, 8, 16],
                [4, 16, 64],
            )?,
        )
    }
    /// Captured public Sun id, rise/set masks and base flags, without rereads.
    pub(crate) fn solar_parameters(&self) -> (i32, i32, i32, i32) {
        (
            self.config.sun,
            self.config.rise,
            self.config.set,
            self.config.flags,
        )
    }
    /// Read actual solar equatorial coordinates for the typed polar geometry.
    pub(crate) fn solar_equatorial(&self, jd: f64) -> Result<EquatorialPosition> {
        let values = self
            .calculation(
                jd,
                self.config.sun,
                self.config.flags | self.config.equatorial,
            )
            .map_err(callback_error)?;
        Ok(EquatorialPosition {
            right_ascension: *values.first().ok_or_else(|| {
                callback_error(PyIndexError::new_err("Sun right ascension is missing"))
            })?,
            declination: *values.get(1).ok_or_else(|| {
                callback_error(PyIndexError::new_err("Sun declination is missing"))
            })?,
        })
    }
    fn new(captured: &'a CapturedEphe<'py>, config: Config) -> PyResult<Self> {
        let py = captured.provider.py();
        let error_class = match captured.provider.getattr("Error") {
            Ok(value) => value,
            Err(error) if error.is_instance_of::<PyAttributeError>(py) => {
                py.get_type::<PyRuntimeError>().into_any()
            }
            Err(error) => return Err(error),
        };
        Ok(Self {
            captured,
            config,
            error_class,
            callback_path: None,
        })
    }
    fn configure_utility_path(&self) -> PyResult<()> {
        match self.callback_path {
            Some(path) => self.captured.configure_legacy_path(path.as_deref(), false),
            None => Ok(()),
        }
    }

    /// Identify the captured native owner without recapturing the public seam.
    pub(crate) fn engine_id(&self) -> EngineId {
        self.captured
            .with_native(|backend| PositionService::engine(backend))
            .unwrap_or(EngineId::Swiss)
    }

    fn calculation(&self, jd: f64, body: i32, flags: i32) -> PyResult<Vec<f64>> {
        if self.captured.original("calc_ut") {
            let (values, _) = self.captured.current_positions(flags)?.calc_ut(jd, body)?;
            return Ok(values.to_vec());
        }
        self.captured
            .operation("calc_ut")?
            .call1((jd, body, flags))?
            .get_item(0)?
            .extract()
    }
    fn handled<T>(
        &self,
        result: PyResult<T>,
        expected: &str,
        unexpected: &str,
        indices: bool,
        values: bool,
    ) -> PyResult<Option<T>> {
        self.handle_failure(
            result,
            "kerykeion.moon_phase_details.utils",
            expected,
            unexpected,
            indices,
            values,
        )
    }
    fn handle_failure<T>(
        &self,
        result: PyResult<T>,
        logger: &str,
        expected: &str,
        unexpected: &str,
        indices: bool,
        values: bool,
    ) -> PyResult<Option<T>> {
        match result {
            Ok(value) => Ok(Some(value)),
            Err(error) => {
                let py = self.captured.provider.py();
                let expected_error = error.is_instance_of::<PyRuntimeError>(py)
                    || error.is_instance(py, &self.error_class)
                    || error.is_instance_of::<crate::errors::NativeCalculationError>(py);
                let unexpected_error = error.is_instance_of::<PyAttributeError>(py)
                    || error.is_instance_of::<PyTypeError>(py)
                    || (indices && error.is_instance_of::<PyIndexError>(py))
                    || (values && error.is_instance_of::<PyValueError>(py));
                if !expected_error && !unexpected_error {
                    return Err(error);
                }
                let logger = crate::diagnostics::python_logger(py, logger)?;
                logger.call_method1(
                    if expected_error { "debug" } else { "error" },
                    (
                        if expected_error { expected } else { unexpected },
                        error.value(py),
                    ),
                )?;
                Ok(None)
            }
        }
    }
    fn rise_pair(
        &self,
        jd: f64,
        body: i32,
        latitude: f64,
        longitude: f64,
    ) -> Result<RiseSetEvents> {
        let result = (|| {
            self.configure_utility_path()?;
            let rise = self.raw_rise(
                jd,
                body,
                self.config.rise,
                (latitude, longitude),
                self.config.pressure,
                self.config.temperature,
            )?;
            let set = self.raw_rise(
                jd,
                body,
                self.config.set,
                (latitude, longitude),
                self.config.pressure,
                self.config.temperature,
            )?;
            Ok(RiseSetEvents {
                rise_jd: rise,
                set_jd: set,
            })
        })();
        self.handled(
            result,
            "Rise/set calculation failed (expected for polar regions): %s",
            "Unexpected error in rise/set calculation: %s",
            true,
            true,
        )
        .map(|value| {
            value.unwrap_or(RiseSetEvents {
                rise_jd: None,
                set_jd: None,
            })
        })
        .map_err(callback_error)
    }
    /// Whether horizon events and positions come from the unchanged native service,
    /// and it proves that no search between the two days can fail.
    pub(crate) fn allows_single_events(&self, searched: [f64; 2]) -> bool {
        /// Positions read by the searches of an ordinary day.
        const SEARCH_READS: usize = 64;
        self.captured.original("rise_trans")
            && self.captured.original("calc_ut")
            && self.config.sun == SUN
            && self
                .captured
                .continuous_motion(searched, SEARCH_READS)
                .is_some()
    }
    /// Read one half of [`Self::rise_pair`]. The caller repeats a failed search
    /// through the pair, which reports the failure.
    pub(crate) fn single_event(
        &self,
        jd: f64,
        rising: bool,
        latitude: f64,
        longitude: f64,
    ) -> Result<Option<f64>> {
        self.configure_utility_path()
            .and_then(|()| {
                self.raw_rise(
                    jd,
                    self.config.sun,
                    if rising {
                        self.config.rise
                    } else {
                        self.config.set
                    },
                    (latitude, longitude),
                    self.config.pressure,
                    self.config.temperature,
                )
            })
            .map_err(callback_error)
    }
    pub(crate) fn raw_rise(
        &self,
        jd: f64,
        body: i32,
        mask: i32,
        location: (f64, f64),
        pressure: f64,
        temperature: f64,
    ) -> PyResult<Option<f64>> {
        let (latitude, longitude) = location;
        if self.captured.original("rise_trans") {
            if let Some(result) = self.captured.with_native_leb(|backend| {
                backend.rise_trans_raw(RawRiseTransitQuery {
                    julian_day: jd,
                    body,
                    star_name: None,
                    rsmi: mask,
                    geopos: [longitude, latitude, 0.0],
                    pressure,
                    temperature,
                    flags: self.config.flags,
                })
            }) {
                return result?
                    .map(|(status, times)| (status == 0).then_some(times[0]))
                    .map_err(|error| core_error(self.captured.provider.py(), error));
            }

            return Err(pyo3::exceptions::PyNotImplementedError::new_err(
                "the typed Moon service requires the native Swiss owner",
            ));
        }
        let py = self.captured.provider.py();
        let options = PyDict::new(py);
        options.set_item("atpress", pressure)?;
        options.set_item("attemp", temperature)?;
        options.set_item("flags", self.config.flags)?;
        let value = self
            .captured
            .operation("rise_trans")?
            .call((jd, body, mask, (longitude, latitude, 0.0)), Some(&options))?;
        let Ok(value) = value.cast::<PyTuple>() else {
            return Ok(None);
        };
        if value.len() < 2 {
            return Ok(None);
        }
        let status = value.get_item(0)?.extract::<i32>()?;
        let times = value.get_item(1)?.extract::<Vec<f64>>()?;
        Ok((status == 0).then(|| times.first().copied()).flatten())
    }
    fn raw_eclipse(&self, jd: f64, solar: bool) -> PyResult<Option<(i32, f64)>> {
        let name = if solar {
            "sol_eclipse_when_glob"
        } else {
            "lun_eclipse_when"
        };
        let result = (|| {
            self.configure_utility_path()?;
            if self.captured.original(name) {
                if let Some(result) = self.captured.with_native_leb(|backend| {
                    if solar {
                        backend.sol_eclipse_when_glob_raw(jd, self.config.flags, 0, false)
                    } else {
                        backend.lun_eclipse_when_raw(jd, self.config.flags, 0, false)
                    }
                }) {
                    return result?
                        .map(|(flags, times)| Some((flags, times[0])))
                        .map_err(crate::errors::native_eclipse_error);
                }

                return Err(pyo3::exceptions::PyNotImplementedError::new_err(
                    "the typed Moon service requires the native Swiss owner",
                ));
            }
            let value = self
                .captured
                .operation(name)?
                .call1((jd, self.config.flags))?;
            let Ok(value) = value.cast::<PyTuple>() else {
                return Ok(None);
            };
            if value.len() < 2 {
                return Ok(None);
            }
            let flags = value.get_item(0)?.extract::<i32>()?;
            let times = value.get_item(1)?.extract::<Vec<f64>>()?;
            Ok(times.first().map(|jd| (flags, *jd)))
        })();
        self.handled(
            result,
            if solar {
                "Solar eclipse calculation failed (expected): %s"
            } else {
                "Lunar eclipse calculation failed (expected): %s"
            },
            if solar {
                "Unexpected error in solar eclipse calculation: %s"
            } else {
                "Unexpected error in lunar eclipse calculation: %s"
            },
            false,
            false,
        )
        .map(Option::flatten)
    }
    fn sun_position(
        &self,
        jd: f64,
        latitude: f64,
        longitude: f64,
    ) -> Result<Option<MoonPhaseSunPosition>> {
        let result = (|| {
            self.configure_utility_path()?;
            let values =
                self.calculation(jd, self.config.sun, self.config.flags | self.config.speed)?;
            let distance = *values
                .get(2)
                .ok_or_else(|| PyIndexError::new_err("Sun position requires a distance"))?;
            let values = self.calculation(
                jd,
                self.config.sun,
                self.config.flags | self.config.speed | self.config.equatorial,
            )?;
            let ra = *values
                .first()
                .ok_or_else(|| PyIndexError::new_err("Sun position requires right ascension"))?;
            let dec = *values
                .get(1)
                .ok_or_else(|| PyIndexError::new_err("Sun position requires declination"))?;
            sun_position_from_equatorial_with_unit(
                ra,
                dec,
                distance,
                jd,
                latitude,
                longitude,
                self.config.au,
            )
            .map_err(|error| core_error(self.captured.provider.py(), error))
        })();
        self.handled(
            result,
            "Sun position calculation failed (expected): %s",
            "Unexpected error in Sun position calculation: %s",
            true,
            false,
        )
        .map(|value| {
            value.map(|(altitude, azimuth, distance)| MoonPhaseSunPosition {
                altitude: Some(altitude),
                azimuth: Some(azimuth),
                distance: Some(distance),
            })
        })
        .map_err(callback_error)
    }
}
impl RiseSetService for MoonBackend<'_, '_> {
    fn engine(&self) -> EngineId {
        self.engine_id()
    }
    fn rise_set(
        &self,
        jd: f64,
        body: BodyId,
        latitude: f64,
        longitude: f64,
    ) -> Result<RiseSetEvents> {
        let body = if body.raw() == 0 {
            self.config.sun
        } else if body.raw() == 1 {
            self.config.moon
        } else {
            body.raw()
        };
        self.rise_pair(jd, body, latitude, longitude)
    }

    fn meridian_transit(
        &self,
        jd: f64,
        body: BodyId,
        latitude: f64,
        longitude: f64,
    ) -> Result<Option<f64>> {
        let body = if body.raw() == 0 {
            self.config.sun
        } else {
            body.raw()
        };
        self.handled(
            self.configure_utility_path().and_then(|()| {
                self.raw_rise(
                    jd,
                    body,
                    self.config.transit,
                    (latitude, longitude),
                    0.0,
                    0.0,
                )
            }),
            "Sun transit calculation failed: %s",
            "Unexpected error in Sun transit calculation: %s",
            true,
            true,
        )
        .map(Option::flatten)
        .map_err(callback_error)
    }
}
fn solar_kind(flags: i32, bits: [i32; 4]) -> SolarEclipseKind {
    if flags & bits[0] != 0 {
        SolarEclipseKind::Total
    } else if flags & bits[1] != 0 {
        SolarEclipseKind::Hybrid
    } else if flags & bits[2] != 0 {
        SolarEclipseKind::Annular
    } else if flags & bits[3] != 0 {
        SolarEclipseKind::Partial
    } else {
        SolarEclipseKind::Other
    }
}
fn lunar_kind(flags: i32, bits: [i32; 3]) -> LunarEclipseKind {
    if flags & bits[0] != 0 {
        LunarEclipseKind::Total
    } else if flags & bits[1] != 0 {
        LunarEclipseKind::Partial
    } else if flags & bits[2] != 0 {
        LunarEclipseKind::Penumbral
    } else {
        LunarEclipseKind::Other
    }
}
impl EclipseSearchService for MoonBackend<'_, '_> {
    fn engine(&self) -> EngineId {
        self.engine_id()
    }
    fn next_solar_eclipse(&self, jd: f64) -> Result<Option<GlobalSolarEclipse>> {
        self.raw_eclipse(jd, true)
            .map(|value| {
                value.map(|(flags, time_maximum_jd)| GlobalSolarEclipse {
                    time_maximum_jd,
                    kind: solar_kind(flags, self.config.solar_bits),
                })
            })
            .map_err(callback_error)
    }
    fn next_lunar_eclipse(&self, jd: f64) -> Result<Option<GlobalLunarEclipse>> {
        self.raw_eclipse(jd, false)
            .map(|value| {
                value.map(|(flags, time_maximum_jd)| GlobalLunarEclipse {
                    time_maximum_jd,
                    kind: lunar_kind(flags, self.config.lunar_bits),
                })
            })
            .map_err(callback_error)
    }
}
impl MoonBackend<'_, '_> {
    /// Read the Sun then the Moon longitude, without reporting a failure.
    fn sun_moon_pair(&self, jd: f64) -> PyResult<(f64, f64)> {
        let sun = self.calculation(jd, self.config.sun, self.config.flags)?;
        let moon = self.calculation(jd, self.config.moon, self.config.flags)?;
        Ok((
            *sun.first()
                .ok_or_else(|| PyIndexError::new_err("Sun longitude is missing"))?,
            *moon
                .first()
                .ok_or_else(|| PyIndexError::new_err("Moon longitude is missing"))?,
        ))
    }
}
impl LunationEphemeris for MoonBackend<'_, '_> {
    /// The unchanged native service reports real positions; a replaced one may
    /// not, and neither do other bodies or flags in the public constants.
    fn continuous_motion(
        &self,
        range: [f64; 2],
        complete_reads: usize,
    ) -> Option<kerykeion_core::backend::ContinuousMotion> {
        let is_native = self.captured.original("calc_ut")
            && [self.config.sun, self.config.moon] == [SUN, MOON]
            && is_geocentric_longitude(self.config.flags);
        is_native
            .then(|| self.captured.continuous_motion(range, complete_reads))
            .flatten()
    }
    fn sun_moon_tropical(&self, jd: f64) -> Result<(f64, f64)> {
        match self
            .handled(
                self.sun_moon_pair(jd),
                "Lunar phase calculation failed (expected): %s",
                "Unexpected error in lunar phase calculation: %s",
                true,
                false,
            )
            .map_err(callback_error)?
        {
            Some(value) => Ok(value),
            None => Err(KerykeionError::BackendFailure(
                "lunar phase calculation is unavailable".into(),
            )),
        }
    }
    fn sun_moon_chart(&self, jd: f64) -> Result<(f64, f64)> {
        self.sun_moon_tropical(jd)
    }
}

impl MoonPhaseSessions for MoonBackend<'_, '_> {
    fn run<T>(&self, operation: impl FnOnce() -> Result<T>) -> Result<T> {
        let py = self.captured.provider.py();
        let scope = self
            .captured
            .positions(self.config.flags, Default::default())
            .map_err(callback_error)?;
        match operation() {
            Ok(value) => {
                scope.finish().map_err(callback_error)?;
                Ok(value)
            }
            Err(error) => Err(callback_error(scope.finish_after(core_error(py, error)))),
        }
    }

    fn moon_horizon(
        &self,
        operation: impl FnOnce() -> Result<RiseSetEvents>,
    ) -> Result<Option<RiseSetEvents>> {
        let py = self.captured.provider.py();
        self.handle_failure(
            self.run(operation).map_err(|error| core_error(py, error)),
            "kerykeion.moon_phase_details.factory",
            "Moonrise/moonset calculation failed (expected): %s",
            "Unexpected error calculating moonrise/moonset: %s",
            false,
            true,
        )
        .map_err(callback_error)
    }

    fn phase_search(
        &self,
        ephemeris: &dyn LunationEphemeris,
        jd: f64,
        angle: f64,
        forward: bool,
    ) -> Result<Option<f64>> {
        let configured = self.handled(
            self.configure_utility_path(),
            "Lunar phase calculation failed (expected): %s",
            "Unexpected error in lunar phase calculation: %s",
            true,
            false,
        );
        match configured.map_err(callback_error)? {
            Some(()) => ephemeris.phase_search(jd, angle, forward),
            None => Ok(None),
        }
    }
}
fn default_config(captured: &CapturedEphe<'_>) -> PyResult<Config> {
    Config::capture(
        captured,
        1013.25,
        15.0,
        ASTRONOMICAL_UNIT_KM,
        [4, 32, 8, 16],
        [4, 16, 64],
    )
}
fn datetime<'py>(
    py: Python<'py>,
    value: (i32, u32, u32, u32, u32, u32, u32),
) -> PyResult<Bound<'py, PyAny>> {
    let module = py.import("datetime")?;
    let utc = module.getattr("timezone")?.getattr("utc")?;
    module.getattr("datetime")?.call1((
        value.0, value.1, value.2, value.3, value.4, value.5, value.6, utc,
    ))
}
#[pyfunction]
#[pyo3(signature = (*, value))]
fn moon_parse_iso<'py>(py: Python<'py>, value: Option<String>) -> PyResult<Bound<'py, PyAny>> {
    let moment =
        parse_iso_datetime_components(value.as_deref()).map_err(|error| core_error(py, error))?;
    datetime(py, moment)
}
#[pyfunction]
#[pyo3(signature = (*, flags, bits))]
fn moon_solar_type(flags: i32, bits: [i32; 4]) -> &'static str {
    describe_solar_eclipse(solar_kind(flags, bits))
}
#[pyfunction]
#[pyo3(signature = (*, flags, bits))]
fn moon_lunar_type(flags: i32, bits: [i32; 3]) -> &'static str {
    describe_lunar_eclipse(lunar_kind(flags, bits))
}
#[pyfunction]
#[pyo3(signature = (*, path))]
fn moon_configure_path(py: Python<'_>, path: Option<String>) -> PyResult<i32> {
    let captured = CapturedEphe::capture(py)?;
    captured.configure_legacy_path(path.as_deref(), true)?;
    public_constant(&captured.provider, "FLG_SWIEPH", 2)
}
#[pyfunction]
#[pyo3(signature = (*, jd, solar, path))]
fn moon_eclipse(
    py: Python<'_>,
    jd: f64,
    solar: bool,
    path: Option<String>,
) -> PyResult<Option<(i32, f64)>> {
    let captured = CapturedEphe::capture(py)?;
    captured.configure_legacy_path(path.as_deref(), false)?;
    MoonBackend::new(&captured, default_config(&captured)?)?.raw_eclipse(jd, solar)
}
#[derive(pyo3::FromPyObject)]
#[pyo3(from_item_all)]
struct MoonRiseSetRequest {
    jd: f64,
    latitude: f64,
    longitude: f64,
    body: Option<i32>,
    path: Option<String>,
    pressure: f64,
    temperature: f64,
}

#[pyfunction]
#[pyo3(signature=(**request))]
fn moon_rise_set<'py>(
    py: Python<'_>,
    request: Option<&pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> PyResult<(Option<f64>, Option<f64>)> {
    let MoonRiseSetRequest {
        jd,
        latitude,
        longitude,
        body,
        path,
        pressure,
        temperature,
    } = crate::convert::request::extract(
        py,
        request,
        &[
            "jd",
            "latitude",
            "longitude",
            "body",
            "path",
            "pressure",
            "temperature",
        ],
        &[
            "jd",
            "latitude",
            "longitude",
            "body",
            "path",
            "pressure",
            "temperature",
        ],
    )?;
    let captured = CapturedEphe::capture(py)?;
    captured.configure_legacy_path(path.as_deref(), false)?;
    let backend = MoonBackend::new(
        &captured,
        Config::capture(
            &captured,
            pressure,
            temperature,
            ASTRONOMICAL_UNIT_KM,
            [4, 32, 8, 16],
            [4, 16, 64],
        )?,
    )?;
    let body = body.unwrap_or(backend.config.sun);
    let value = backend
        .rise_pair(jd, body, latitude, longitude)
        .map_err(|error| core_error(py, error))?;
    Ok((value.rise_jd, value.set_jd))
}
#[pyfunction]
#[pyo3(signature = (*, jd, latitude, longitude, path))]
fn moon_transit(
    py: Python<'_>,
    jd: f64,
    latitude: f64,
    longitude: f64,
    path: Option<String>,
) -> PyResult<Option<f64>> {
    let captured = CapturedEphe::capture(py)?;
    captured.configure_legacy_path(path.as_deref(), false)?;
    let backend = MoonBackend::new(&captured, default_config(&captured)?)?;
    backend
        .meridian_transit(jd, BodyId(backend.config.sun), latitude, longitude)
        .map_err(|error| core_error(py, error))
}
#[pyfunction]
#[pyo3(signature = (*, jd, target, forward, path))]
fn moon_phase_jd(
    py: Python<'_>,
    jd: f64,
    target: f64,
    forward: bool,
    path: Option<String>,
) -> PyResult<Option<f64>> {
    let captured = CapturedEphe::capture(py)?;
    captured.configure_legacy_path(path.as_deref(), false)?;
    let backend = MoonBackend::new(&captured, default_config(&captured)?)?;
    kerykeion_core::sky::moon_phase::solve_phase(&backend, jd, target, forward)
        .map_err(|error| core_error(py, error))
}
#[pyfunction]
#[pyo3(signature = (*, jd))]
fn moon_gmst(py: Python<'_>, jd: f64) -> PyResult<f64> {
    greenwich_mean_sidereal_time(jd).map_err(|error| core_error(py, error))
}
#[pyfunction]
#[pyo3(signature = (*, ra, dec, jd, lat, lng))]
fn moon_horizontal(
    py: Python<'_>,
    ra: f64,
    dec: f64,
    jd: f64,
    lat: f64,
    lng: f64,
) -> PyResult<(f64, f64)> {
    equatorial_to_horizontal(ra, dec, jd, lat, lng).map_err(|error| core_error(py, error))
}
#[pyfunction]
#[pyo3(signature=(*, jd, lat, lng, path, au))]
fn moon_sun_position(
    py: Python<'_>,
    jd: f64,
    lat: f64,
    lng: f64,
    path: Option<String>,
    au: f64,
) -> PyResult<(Option<f64>, Option<f64>, Option<f64>)> {
    let captured = CapturedEphe::capture(py)?;
    captured.configure_legacy_path(path.as_deref(), false)?;
    let backend = MoonBackend::new(
        &captured,
        Config::capture(&captured, 1013.25, 15.0, au, [4, 32, 8, 16], [4, 16, 64])?,
    )?;
    let value = backend
        .sun_position(jd, lat, lng)
        .map_err(|error| core_error(py, error))?;
    Ok(value.map_or((None, None, None), |value| {
        (value.altitude, value.azimuth, value.distance)
    }))
}

/// Read only the declared public fields actually consumed by the Core request.
fn input(subject: &Bound<'_, PyAny>) -> PyResult<MoonPhaseInput> {
    let phase = subject.getattr("lunar_phase")?;
    let lunar_phase = if phase.is_none() {
        None
    } else {
        Some(MoonPhaseLunarInput {
            degrees_between_s_m: phase.getattr("degrees_between_s_m")?.extract()?,
            moon_phase_name: extract_model(&phase.getattr("moon_phase_name")?)?,
            moon_emoji: extract_model(&phase.getattr("moon_emoji")?)?,
        })
    };
    let sign = |name: &str| -> PyResult<Option<MoonPhasePointInput>> {
        let point = subject.getattr(name)?;
        if point.is_none() {
            Ok(None)
        } else {
            Ok(Some(MoonPhasePointInput {
                sign: extract_model(&point.getattr("sign")?)?,
            }))
        }
    };
    Ok(MoonPhaseInput {
        iso_formatted_utc_datetime: subject.getattr("iso_formatted_utc_datetime")?.extract()?,
        iso_formatted_local_datetime: subject.getattr("iso_formatted_local_datetime")?.extract()?,
        lat: subject.getattr("lat")?.extract()?,
        lng: subject.getattr("lng")?.extract()?,
        tz_str: subject.getattr("tz_str")?.extract()?,
        lunar_phase,
        sun: sign("sun")?,
        moon: sign("moon")?,
    })
}

/// The exact constructor operands of each canonical returned model.
#[derive(Clone, Copy)]
enum Model {
    Overview,
    Moon,
    Sun,
    Location,
    Detailed,
    Upcoming,
    Window,
    Moment,
    SolarEclipse,
    LunarEclipse,
    Zodiac,
    Illumination,
    SunPosition,
}
fn projection<'py>(
    py: Python<'py>,
    value: &serde_json::Value,
    model: Model,
) -> PyResult<Bound<'py, PyAny>> {
    use Model::*;
    let (name, keys): (&str, &[&str]) = match model {
        Overview => (
            "MoonPhaseOverviewModel",
            &["timestamp", "datestamp", "sun", "moon", "location"],
        ),
        Moon => (
            "MoonPhaseMoonSummaryModel",
            &[
                "phase",
                "phase_name",
                "major_phase",
                "stage",
                "illumination",
                "age_days",
                "age_days_precise",
                "lunar_cycle",
                "emoji",
                "zodiac",
                "moonrise",
                "moonrise_timestamp",
                "moonset",
                "moonset_timestamp",
                "next_lunar_eclipse",
                "detailed",
            ],
        ),
        Sun => (
            "MoonPhaseSunInfoModel",
            &[
                "sunrise",
                "sunset",
                "solar_noon",
                "day_length",
                "position",
                "next_solar_eclipse",
            ],
        ),
        Location => (
            "MoonPhaseLocationModel",
            &[
                "latitude",
                "longitude",
                "precision",
                "using_default_location",
            ],
        ),
        Detailed => (
            "MoonPhaseMoonDetailedModel",
            &[
                "position",
                "visibility",
                "upcoming_phases",
                "illumination_details",
            ],
        ),
        Upcoming => (
            "MoonPhaseUpcomingPhasesModel",
            &["new_moon", "first_quarter", "full_moon", "last_quarter"],
        ),
        Window => ("MoonPhaseMajorPhaseWindowModel", &["last", "next"]),
        Moment => ("MoonPhaseEventMomentModel", &["timestamp", "datestamp"]),
        SolarEclipse => (
            "MoonPhaseSolarEclipseModel",
            &["timestamp", "datestamp", "type", "visibility_regions"],
        ),
        LunarEclipse => (
            "MoonPhaseEclipseModel",
            &["timestamp", "datestamp", "type", "visibility_regions"],
        ),
        Zodiac => ("MoonPhaseZodiacModel", &["sun_sign", "moon_sign"]),
        Illumination => (
            "MoonPhaseIlluminationDetailsModel",
            &["percentage", "visible_fraction", "phase_angle"],
        ),
        SunPosition => (
            "MoonPhaseSunPositionModel",
            &["altitude", "azimuth", "distance"],
        ),
    };
    let fields = PyDict::new(py);
    let null = serde_json::Value::Null;
    for key in keys {
        let value = value.get(*key).unwrap_or(&null);
        let child = match (model, *key) {
            (Overview, "moon") => Some(Moon),
            (Overview, "sun") => Some(Sun),
            (Overview, "location") => Some(Location),
            (Moon, "zodiac") => Some(Zodiac),
            (Moon, "detailed") => Some(Detailed),
            (Moon, "next_lunar_eclipse") => Some(LunarEclipse),
            (Sun, "position") => Some(SunPosition),
            (Sun, "next_solar_eclipse") => Some(SolarEclipse),
            (Detailed, "upcoming_phases") => Some(Upcoming),
            (Detailed, "illumination_details") => Some(Illumination),
            (Upcoming, _) => Some(Window),
            (Window, _) => Some(Moment),
            _ => None,
        };
        if let Some(child) = child.filter(|_| !value.is_null()) {
            fields.set_item(*key, projection(py, value, child)?)?;
        } else {
            fields.set_item(*key, pythonize::pythonize(py, value)?)?;
        }
    }
    if matches!(model, Moment) {
        for key in ["days_ago", "days_ahead"] {
            if let Some(value) = value.get(key) {
                fields.set_item(key, pythonize::pythonize(py, value)?)?;
            }
        }
    }
    validate_fields(py, name, fields.as_any())
}
#[derive(pyo3::FromPyObject)]
#[pyo3(from_item_all)]
struct MoonDetailsRequest<'py> {
    subject: Bound<'py, PyAny>,
    default_location: bool,
    precision: i64,
    synodic: f64,
    path: Option<String>,
    au: f64,
    pressure: f64,
    temperature: f64,
    bits: [i32; 5],
}

#[pyfunction]
#[pyo3(signature=(**request))]
fn moon_details<'py>(
    py: Python<'py>,
    request: Option<&pyo3::Bound<'py, pyo3::types::PyDict>>,
) -> PyResult<Bound<'py, PyAny>> {
    let MoonDetailsRequest {
        subject: bound_subject,
        default_location,
        precision,
        synodic,
        path,
        au,
        pressure,
        temperature,
        bits,
    } = crate::convert::request::extract(
        py,
        request,
        &[
            "subject",
            "default_location",
            "precision",
            "synodic",
            "path",
            "au",
            "pressure",
            "temperature",
            "bits",
        ],
        &[
            "subject",
            "default_location",
            "precision",
            "synodic",
            "path",
            "au",
            "pressure",
            "temperature",
            "bits",
        ],
    )?;
    let subject = &bound_subject;
    let input = input(subject)?;
    let captured = CapturedEphe::capture(py)?;
    let has_callbacks = captured.moon_overview_has_callbacks()?;
    if !has_callbacks {
        captured.configure_legacy_path(path.as_deref(), false)?;
    }
    let mut backend = MoonBackend::new(
        &captured,
        Config::capture(
            &captured,
            pressure,
            temperature,
            au,
            [bits[0], bits[1], bits[2], bits[3]],
            [bits[0], bits[3], bits[4]],
        )?,
    )?;
    if has_callbacks {
        backend.callback_path = Some(&path);
    }
    let paths = if input.lat.zip(input.lng).is_some() {
        crate::host_timezone_bridge::python_paths(py)?
    } else {
        kerykeion_core::foundation::host_timezone::HostTimezonePaths {
            directories: Vec::new(),
            package_fallback: None,
            ignored_relative: Vec::new(),
        }
    };
    let solar = |jd, lat, lng| backend.sun_position(jd, lat, lng);
    let services = MoonPhaseServices {
        calendar: MoonPhaseServices::civil_calendar(),
        paths: &paths,
        synodic_month_days: synodic,
        phases: Some(&backend),
        solar_position: Some(&solar),
    };
    let result = if has_callbacks {
        MoonPhaseDetailsFactory::from_input_with_sessions(
            &backend,
            &input,
            default_location,
            precision,
            &services,
            &backend,
        )
    } else {
        MoonPhaseDetailsFactory::from_input(
            &backend,
            &input,
            default_location,
            precision,
            &services,
        )
    }
    .map_err(|error| core_error(py, error))?;
    let fields =
        serde_json::to_value(result).map_err(|error| PyValueError::new_err(error.to_string()))?;
    projection(py, &fields, Model::Overview)
}
/// Register the typed public Moon factory and utility entry points.
pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(moon_parse_iso, module)?)?;
    module.add_function(wrap_pyfunction!(moon_solar_type, module)?)?;
    module.add_function(wrap_pyfunction!(moon_lunar_type, module)?)?;
    module.add_function(wrap_pyfunction!(moon_configure_path, module)?)?;
    module.add_function(wrap_pyfunction!(moon_eclipse, module)?)?;
    module.add_function(wrap_pyfunction!(moon_rise_set, module)?)?;
    module.add_function(wrap_pyfunction!(moon_transit, module)?)?;
    module.add_function(wrap_pyfunction!(moon_phase_jd, module)?)?;
    module.add_function(wrap_pyfunction!(moon_gmst, module)?)?;
    module.add_function(wrap_pyfunction!(moon_horizontal, module)?)?;
    module.add_function(wrap_pyfunction!(moon_sun_position, module)?)?;
    module.add_function(wrap_pyfunction!(moon_details, module)?)?;
    Ok(())
}
