//! Typed public ephemeris extension adapter for subject construction.
//!
//! The unchanged built-in operations call the original native owning session.
//! Replaced public operations receive only typed arguments and their results
//! are extracted once. No Python value is used as a Core policy value type.

use std::collections::BTreeMap;

use kerykeion_core::backend::diagnostics::{BodyCoverage, CoverageService, TraceService};
use kerykeion_core::backend::*;
use kerykeion_core::configuration::settings::BodyId;
use kerykeion_core::foundation::enums::ZodiacType;
use kerykeion_core::foundation::models::NutationObliquity;
use kerykeion_core::foundation::systems::Perspective;
use kerykeion_core::subjects::subject::preparation::{
    SubjectPositionSample, SubjectProducer, SubjectProducerEvent,
};
use kerykeion_core::{KerykeionError, Result};
use pyo3::prelude::*;
use pyo3::types::{PyBytes, PyDict};

use crate::convert::ephe::CapturedEphe;
use crate::ephe_session::TraceCleanup;

/// One captured provider and immutable options for the typed subject executor.
/// Cloning copies borrowed configuration only. Independent backend/producer
/// views therefore see the same captured settings without cloning the session.
#[derive(Clone)]
pub(crate) struct SubjectBackend<'a, 'py> {
    pub(crate) captured: &'a CapturedEphe<'py>,
    pub(crate) gauquelin: bool,
    pub(crate) nutation: bool,
    pub(crate) presents_provenance: bool,
}

impl SubjectBackend<'_, '_> {
    fn native<T>(&self, call: impl FnOnce(&dyn EphemerisBackend) -> Result<T>) -> Result<T> {
        self.captured.with_native(call).unwrap_or_else(|| {
            Err(KerykeionError::UnsupportedCapability {
                operation: "native subject service".into(),
                reason: "the captured public provider has no native owning session".into(),
            })
        })
    }

    pub(crate) fn failure(error: PyErr) -> KerykeionError {
        crate::convert::callback_error(error)
    }

    /// Log the actual backend decision, before chart assembly narrows the
    /// Gauquelin record to the sectors retained by this subject.
    fn polar_warning(&self, message: &str) -> Result<()> {
        let py = self.captured.provider.py();
        crate::diagnostics::python_logger(py, "kerykeion.ephemeris_backend.backend")
            .and_then(|logger| logger.call_method1("warning", ("%s", message)))
            .map(|_| ())
            .map_err(Self::failure)
    }

    fn engine_id(&self) -> EngineId {
        self.captured
            .with_native(|native| PositionService::engine(native))
            .unwrap_or(EngineId::Swiss)
    }

    /// Translate typed source frame selection only at this adapter boundary.
    fn flags(zodiac: ZodiacType, perspective: Perspective) -> i32 {
        2 | 256
            | if zodiac == ZodiacType::Sidereal {
                65536
            } else {
                0
            }
            | match perspective {
                Perspective::TrueGeocentric => 16,
                Perspective::Heliocentric => 8,
                Perspective::Barycentric => 16384,
                Perspective::Topocentric => 32768,
                _ => 0,
            }
    }

    /// Acquire one star through the already captured public methods. Core owns
    /// omission and warning policy; this adapter only converts the declared
    /// ecliptic/equatorial words, preserving absent short-tuple fields.
    pub(crate) fn star_sample(
        &self,
        name: &str,
        request: &PositionRequest,
    ) -> Result<Option<kerykeion_core::subjects::subject::SubjectStarSample>> {
        let py = self.captured.provider.py();
        let trace = if self.presents_provenance {
            Self::begin_star_trace(self.captured).map_err(Self::failure)?
        } else {
            None
        };
        let result = (|| {
            let mut sample = self.star_place(name, request)?;
            sample.magnitude =
                kerykeion_core::subjects::subject::preparation::effect_warnings::optional_star_magnitude(
                    self.star_magnitude(name, request),
                )?;
            if trace.is_some() {
                let source = self
                    .star_trace_source(sample.source.take())
                    .map_err(Self::failure)?;
                sample.precision_class = source.as_deref().map(|label| {
                    kerykeion_core::backend::diagnostics::precision_class_for_source_label(label)
                        .to_owned()
                });
                sample.source = source;
            }
            Ok(Some(sample))
        })();
        if let Some(trace) = trace
            && let Err(error) = trace.finish(py)
            && !error.is_instance_of::<pyo3::exceptions::PyException>(py)
        {
            return Err(Self::failure(error));
        }
        result
    }

    pub(crate) fn begin_star_trace(captured: &CapturedEphe<'_>) -> PyResult<Option<TraceCleanup>> {
        let py = captured.provider.py();
        let reset = captured.operation("reset_tracing").ok();
        let started = if captured.original("start_tracing") {
            let Some(owner) = &captured.owner else {
                captured
                    .provider
                    .cast::<crate::convert::ephe::EphemerisHandle>()?
                    .get()
                    .require_open(py)?;
                return Ok(None);
            };
            crate::ephe_trace_typed::begin_on_owner(owner.clone()).and_then(|scope| {
                if captured.original("reset_tracing") {
                    return Ok(Some(TraceCleanup::Native(scope)));
                }
                let token = scope.generation().into_pyobject(py)?.into_any().unbind();
                Ok(Some(TraceCleanup::Callback {
                    token,
                    reset: reset.cloned().map(Bound::unbind),
                }))
            })
        } else if let Ok(start) = captured.operation("start_tracing") {
            start.call0().map(|token| {
                (!token.is_none()).then(|| TraceCleanup::Callback {
                    token: token.unbind(),
                    reset: reset.cloned().map(Bound::unbind),
                })
            })
        } else {
            Ok(None)
        };
        match started {
            Err(error) if error.is_instance_of::<pyo3::exceptions::PyAttributeError>(py) => {
                Ok(None)
            }
            result => result,
        }
    }

    fn star_trace_source(&self, native_source: Option<String>) -> PyResult<Option<String>> {
        use kerykeion_core::backend::diagnostics::unique_trace_source;
        let captured = self.captured;
        if captured.original("get_trace_results") {
            let owner = captured.owner.as_ref().expect("captured native owner");
            // The typed read isolates its own trace and returns its actual
            // source. Include it alongside the callback's trace labels.
            let native_source = native_source.filter(|_| captured.original("start_tracing"));
            return crate::session::facade_trace_snapshot(owner)
                .map(|trace| unique_trace_source(trace.into_values().chain(native_source)));
        }
        let py = captured.provider.py();
        let labels = match captured
            .operation("get_trace_results")
            .and_then(|read| read.call0())
            .and_then(|trace| trace.call_method0("values"))
        {
            Ok(labels) => labels,
            Err(error) if error.is_instance_of::<pyo3::exceptions::PyAttributeError>(py) => {
                return Ok(None);
            }
            Err(error) => return Err(error),
        };
        let labels = labels
            .try_iter()?
            .map(|label| label?.str()?.extract::<String>())
            .collect::<PyResult<Vec<_>>>()?;
        Ok(unique_trace_source(labels.into_iter()))
    }

    fn star_place(
        &self,
        name: &str,
        request: &PositionRequest,
    ) -> Result<kerykeion_core::subjects::subject::SubjectStarSample> {
        use crate::convert::ephe::EphemerisHandle;
        use kerykeion_core::subjects::subject::SubjectStarSample;
        if self.captured.original("fixstar_ut") {
            return self
                .native(|native| native.star(name, request))
                .map(|star| SubjectStarSample {
                    longitude: star.longitude,
                    latitude: Some(star.latitude),
                    speed: star.speed,
                    declination: Some(star.declination),
                    magnitude: star.magnitude,
                    source: match star.source {
                        EphemerisSource::Leb => Some("LEB".into()),
                        EphemerisSource::Spk => Some("SPK".into()),
                        _ => None,
                    },
                    precision_class: None,
                });
        }
        let acquire = || -> PyResult<_> {
            let flags = Self::flags(request.zodiac, request.perspective);
            let callback = self.captured.operation("fixstar_ut")?;
            let ecliptic = callback
                .call1((name, request.julian_day, flags))?
                .get_item(0)?;
            let longitude = ecliptic.get_item(0)?.extract()?;
            let latitude = if ecliptic.len()? > 1 {
                Some(ecliptic.get_item(1)?.extract()?)
            } else {
                None
            };
            let speed = if ecliptic.len()? > 3 {
                ecliptic.get_item(3)?.extract()?
            } else {
                0.0
            };
            let equatorial = callback
                .call1((name, request.julian_day, (flags & !65536) | 2048))?
                .get_item(0)?;
            let declination = if equatorial.len()? > 1 {
                Some(equatorial.get_item(1)?.extract()?)
            } else {
                None
            };
            Ok(SubjectStarSample {
                longitude,
                latitude,
                speed,
                declination,
                magnitude: None,
                source: None,
                precision_class: None,
            })
        };
        let acquire = || self.with_star_callback_sidereal(request, acquire);
        let result = if let Some(observer) = request.observer
            && let Ok(handle) = self.captured.provider.cast::<EphemerisHandle>()
        {
            handle.get().with_callback_observer(observer, acquire)
        } else {
            acquire()
        };
        result.map_err(Self::failure)
    }

    /// Read the captured magnitude operation without applying optional-data
    /// policy. Core distinguishes an ordinary failure from caller cancellation.
    fn star_magnitude(&self, name: &str, request: &PositionRequest) -> Result<Option<f64>> {
        let acquire = || -> PyResult<_> {
            self.captured
                .operation("fixstar2_mag")?
                .call1((name,))?
                .get_item(0)?
                .extract()
                .map(Some)
        };
        let result = if self.captured.original("fixstar2_mag") {
            acquire()
        } else {
            self.with_star_callback_sidereal(request, acquire)
        };
        result.map_err(Self::failure)
    }

    /// Let a public callback call the original raw star method using the
    /// subject's sidereal mode, then restore the caller's raw selection.
    fn with_star_callback_sidereal<T>(
        &self,
        request: &PositionRequest,
        acquire: impl FnOnce() -> PyResult<T>,
    ) -> PyResult<T> {
        use crate::convert::ephe::EphemerisHandle;
        if request.zodiac != ZodiacType::Sidereal {
            return acquire();
        }
        let Some(mode) = request.sidereal else {
            return acquire();
        };
        if self.captured.provider.cast::<EphemerisHandle>().is_err() {
            return acquire();
        }
        let mode = SiderealModeWithParams {
            mode,
            custom_t0: request.custom_ayanamsa_t0,
            custom_ayan_t0: request.custom_ayanamsa_ayan_t0,
        };
        self.with_callback_sidereal(mode, false, acquire)
    }

    fn with_callback_sidereal<T>(
        &self,
        mode: SiderealModeWithParams,
        observe_setter: bool,
        acquire: impl FnOnce() -> PyResult<T>,
    ) -> PyResult<T> {
        use crate::convert::ephe::EphemerisHandle;
        use kerykeion_core::backend::session::configuration::SiderealSelection;

        let code = self
            .captured
            .provider
            .getattr(format!("SIDM_{}", mode.mode.as_str()))?
            .extract()?;
        let t0 = mode.custom_t0.unwrap_or(0.0);
        let offset = mode.custom_ayan_t0.unwrap_or(0.0);
        let selection = SiderealSelection::Raw(code, t0, offset);
        let Ok(handle) = self.captured.provider.cast::<EphemerisHandle>() else {
            self.call_sidereal_setter(code, mode, t0, offset)?;
            return acquire();
        };
        let previous = handle.get().replace_callback_sidereal(Some(selection));
        let result = (|| {
            if observe_setter && !self.captured.original("set_sid_mode") {
                self.call_sidereal_setter(code, mode, t0, offset)?;
            }
            acquire()
        })();
        handle.get().replace_callback_sidereal(previous);
        result
    }

    fn call_sidereal_setter(
        &self,
        code: i32,
        mode: SiderealModeWithParams,
        t0: f64,
        offset: f64,
    ) -> PyResult<()> {
        let setter = self.captured.operation("set_sid_mode")?;
        if mode.mode.is_user_defined() {
            setter.call1((code, t0, offset))?;
        } else {
            setter.call1((code,))?;
        }
        Ok(())
    }

    fn position_sample(&self, request: &PositionRequest) -> Result<SubjectPositionSample> {
        let run = || -> PyResult<_> {
            let flags = Self::flags(request.zodiac, request.perspective);
            let operation = if request.planetocentric_center.is_some() {
                "calc_pctr"
            } else {
                "calc_ut"
            };
            let callback = self.captured.operation(operation)?;
            let julian_day = if request.planetocentric_center.is_some() {
                request.julian_day
                    + self
                        .captured
                        .operation("deltat")?
                        .call1((request.julian_day,))?
                        .extract::<f64>()?
            } else {
                request.julian_day
            };
            let acquire = |flags| match request.planetocentric_center {
                Some(center) => {
                    callback.call1((julian_day, request.body.raw(), center.raw(), flags))
                }
                None => callback.call1((julian_day, request.body.raw(), flags)),
            };
            let values = acquire(flags)?.get_item(0)?.extract::<Vec<f64>>()?;
            let equatorial = acquire((flags & !65536) | 2048)?
                .get_item(0)?
                .extract::<Vec<f64>>()?;
            let word = |values: &[f64], index| {
                values.get(index).copied().ok_or_else(|| {
                    pyo3::exceptions::PyValueError::new_err(
                        "ephemeris position requires six components",
                    )
                })
            };
            Ok(SubjectPositionSample {
                longitude: word(&values, 0)?,
                latitude: word(&values, 1)?,
                speed: word(&values, 3)?,
                declination: word(&equatorial, 1)?,
                source: None,
                precision_class: None,
                requested_source: None,
            })
        };
        run().map_err(Self::failure)
    }

    fn supplied_houses(&self, request: &HouseRequest) -> Result<HouseRing> {
        let run = || -> PyResult<_> {
            let raw = self.captured.operation("houses_ex2")?.call1((
                request.julian_day,
                request.latitude,
                request.longitude,
                PyBytes::new(self.captured.provider.py(), &[request.system.code() as u8]),
                if request.zodiac == ZodiacType::Sidereal {
                    65536
                } else {
                    0
                },
            ))?;
            let cusps = raw.get_item(0)?.extract::<[f64; 12]>()?;
            let angles = raw.get_item(1)?.extract::<[f64; 8]>()?;
            let cusp_speeds = raw.get_item(2)?.extract::<[f64; 12]>()?;
            let angle_speeds = raw.get_item(3)?.extract::<[f64; 8]>()?;
            Ok(HouseRing {
                cusps,
                cusp_speeds,
                ascendant: angles[0],
                medium_coeli: angles[1],
                vertex: angles[3],
                ascendant_speed: angle_speeds[0],
                medium_coeli_speed: angle_speeds[1],
                angle_houses: kerykeion_core::foundation::angles::angle_house_identities(
                    &cusps, angles[0], angles[1],
                )
                .into_iter()
                .map(|(name, house)| (name.key().to_owned(), house))
                .collect(),
                coincident_cusps: kerykeion_core::foundation::angles::coincident_cusp_groups(
                    &cusps,
                ),
                polar_fallback: None,
                effective_system: request.system,
                effective_system_name: request.system.name().into(),
                source: EphemerisSource::Other,
                source_is_requested: true,
            })
        };
        run().map_err(Self::failure)
    }

    fn supplied_nutation(&self, day: f64) -> Result<NutationObliquity> {
        let run = || -> PyResult<_> {
            let values = self
                .captured
                .operation("calc_ut")?
                .call1((day, -1, 2))?
                .get_item(0)?
                .extract::<[f64; 6]>()?;
            Ok(NutationObliquity {
                true_obliquity: values[0],
                mean_obliquity: values[1],
                nutation_longitude: values[2],
                nutation_obliquity: values[3],
            })
        };
        run().map_err(Self::failure)
    }
}

impl PositionService for SubjectBackend<'_, '_> {
    fn engine(&self) -> EngineId {
        self.engine_id()
    }
    fn position(&self, request: &PositionRequest) -> Result<EclipticPosition> {
        // Replaced positions enter SubjectProducer::position, whose neutral
        // sample preserves absent provenance without inventing a native label.
        self.native(|native| native.position(request))
    }
    fn speed_at(&self, request: &PositionRequest, delta: f64) -> Option<f64> {
        if self.captured.original("calc_ut") {
            return self
                .captured
                .with_native(|native| native.speed_at(request, delta))
                .flatten();
        }
        let flags = Self::flags(request.zodiac, request.perspective);
        self.captured
            .operation("calc_ut")
            .and_then(|callback| {
                callback
                    .call1((request.julian_day + delta, request.body.raw(), flags))?
                    .get_item(0)?
                    .get_item(3)?
                    .extract()
            })
            .ok()
    }
}

impl HouseService for SubjectBackend<'_, '_> {
    fn engine(&self) -> EngineId {
        self.engine_id()
    }

    fn begin_preparation_scope(
        &self,
    ) -> Option<Box<dyn kerykeion_core::backend::PreparationScope>> {
        self.captured
            .owner
            .as_ref()
            .and_then(crate::session::subject_preparation_scope)
    }
    fn houses(&self, request: &HouseRequest) -> Result<HouseRing> {
        if self.captured.original("houses_ex2") {
            self.native(|native| native.houses(request))
        } else {
            self.supplied_houses(request)
        }
    }
    fn houses_full(&self, request: &HouseCalculationRequest) -> Result<HouseCalculation> {
        self.native(|native| native.houses_full(request))
    }
}

impl ObserverService for SubjectBackend<'_, '_> {
    fn engine(&self) -> EngineId {
        self.engine_id()
    }
    fn sun_altitude(
        &self,
        day: f64,
        latitude: f64,
        longitude: f64,
        height: f64,
    ) -> Result<SunAltitude> {
        // Sect consumes the public Sun longitude and horizontal operations.
        // A convenience sun_altitude method on a replacement provider is not
        // the source of either acquisition and must not bypass their errors.
        if self.captured.original("calc_ut") && self.captured.original("azalt") {
            return self.native(|native| native.sun_altitude(day, latitude, longitude, height));
        }
        let tropical_longitude = (|| -> PyResult<f64> {
            self.captured
                .operation("calc_ut")?
                .call1((
                    day,
                    0,
                    Self::flags(ZodiacType::Tropical, Perspective::ApparentGeocentric),
                ))?
                .get_item(0)?
                .get_item(0)?
                .extract()
        })()
        .map_err(Self::failure)?;
        self.horizontal(&HorizontalRequest {
            julian_day: day,
            observer: (longitude, latitude, height),
            tropical_longitude,
            ecliptic_latitude: 0.0,
        })
        .map(|position| SunAltitude {
            altitude: position.altitude,
        })
    }

    fn horizontal(&self, request: &HorizontalRequest) -> Result<HorizontalPosition> {
        if self.captured.original("azalt") {
            return self.native(|native| native.horizontal(request));
        }
        (|| -> PyResult<_> {
            let result = self.captured.operation("azalt")?.call1((
                request.julian_day,
                0,
                request.observer,
                0.0,
                0.0,
                (request.tropical_longitude, request.ecliptic_latitude, 1.0),
            ))?;
            Ok(HorizontalPosition {
                azimuth: result.get_item(0)?.extract()?,
                altitude: result.get_item(1)?.extract()?,
            })
        })()
        .map_err(Self::failure)
    }
    fn gauquelin_sector(&self, request: &GauquelinSectorRequest) -> Result<f64> {
        self.native(|native| native.gauquelin_sector(request))
    }
    fn gauquelin_ring(&self, request: &GauquelinRingRequest) -> Result<GauquelinRing> {
        let ring = self.native(|native| native.gauquelin_ring(request))?;
        if let Some(record) = &ring.polar_fallback {
            self.polar_warning(&record.message)?;
        }
        Ok(ring)
    }
}

impl SiderealService for SubjectBackend<'_, '_> {
    fn engine(&self) -> EngineId {
        self.engine_id()
    }
    fn ayanamsa(&self, day: f64, mode: SiderealModeWithParams) -> Result<f64> {
        if self.captured.original("get_ayanamsa_ex_ut") && self.captured.original("set_sid_mode") {
            return self.native(|native| native.ayanamsa(day, mode));
        }
        self.with_callback_sidereal(mode, true, || {
            let ephe = &self.captured.provider;
            let flags = ephe.getattr("FLG_SWIEPH")?.extract::<i32>()?
                | ephe.getattr("FLG_SIDEREAL")?.extract::<i32>()?;
            self.captured
                .operation("get_ayanamsa_ex_ut")?
                .call1((day, flags))?
                .get_item(1)?
                .extract()
        })
        .map_err(Self::failure)
    }
    fn ayanamsa_in_frame(
        &self,
        day: f64,
        mode: SiderealModeWithParams,
        perspective: Perspective,
    ) -> Result<f64> {
        if self.captured.original("get_ayanamsa_ex_ut") {
            return self.native(|native| native.ayanamsa_in_frame(day, mode, perspective));
        }
        (|| {
            self.captured
                .operation("get_ayanamsa_ex_ut")?
                .call1((day, Self::flags(ZodiacType::Sidereal, perspective)))?
                .get_item(1)?
                .extract()
        })()
        .map_err(Self::failure)
    }
}

impl TimeAngleService for SubjectBackend<'_, '_> {
    fn engine(&self) -> EngineId {
        self.engine_id()
    }
    fn true_obliquity(&self, day: f64) -> Result<f64> {
        if self.captured.original("calc_ut") {
            self.native(|native| native.true_obliquity(day))
        } else {
            self.supplied_nutation(day)
                .map(|value| value.true_obliquity)
        }
    }
    fn obliquity_with_nutation_cache(&self, day: f64) -> Result<(f64, Option<NutationObliquity>)> {
        if self.captured.original("calc_ut") {
            self.native(|native| native.obliquity_with_nutation_cache(day))
        } else {
            self.supplied_nutation(day)
                .map(|value| (value.true_obliquity, Some(value)))
        }
    }
    fn ecliptic_nutation(&self, day: f64) -> Result<NutationObliquity> {
        if self.captured.original("calc_ut") {
            self.native(|native| native.ecliptic_nutation(day))
        } else {
            self.supplied_nutation(day)
        }
    }
    fn delta_t_days(&self, day: f64) -> Result<f64> {
        self.native(|native| native.delta_t_days(day))
    }
    fn greenwich_sidereal_time_hours(&self, day: f64) -> Result<f64> {
        self.native(|native| native.greenwich_sidereal_time_hours(day))
    }
    fn apparent_sidereal_time_hours(
        &self,
        day: f64,
        longitude: f64,
        obliquity: Option<f64>,
        nutation: Option<f64>,
    ) -> Result<f64> {
        self.native(|native| {
            native.apparent_sidereal_time_hours(day, longitude, obliquity, nutation)
        })
    }
}

impl StarService for SubjectBackend<'_, '_> {
    fn engine(&self) -> EngineId {
        self.engine_id()
    }
    fn star(&self, name: &str, request: &PositionRequest) -> Result<StarPosition> {
        self.native(|native| native.star(name, request))
    }
}
impl EquatorialService for SubjectBackend<'_, '_> {
    fn engine(&self) -> EngineId {
        self.engine_id()
    }
    fn equatorial(&self, request: &EquatorialRequest) -> Result<EquatorialPosition> {
        self.native(|native| native.equatorial(request))
    }
    fn equatorial_full(&self, request: &EquatorialRequest) -> Result<EquatorialFullPosition> {
        self.native(|native| native.equatorial_full(request))
    }
}
impl ReturnCrossingService for SubjectBackend<'_, '_> {
    fn engine(&self) -> EngineId {
        self.engine_id()
    }
    fn solar_crossing(&self, request: &ReturnCrossingRequest) -> Result<f64> {
        self.native(|native| native.solar_crossing(request))
    }
    fn lunar_crossing(&self, request: &ReturnCrossingRequest) -> Result<f64> {
        self.native(|native| native.lunar_crossing(request))
    }
    fn lunar_node_crossing(&self, request: &ReturnCrossingRequest) -> Result<LunarNodeCrossing> {
        self.native(|native| native.lunar_node_crossing(request))
    }
    fn heliocentric_crossing(&self, request: &ReturnCrossingRequest, body: BodyId) -> Result<f64> {
        self.native(|native| native.heliocentric_crossing(request, body))
    }
}
impl DataIdentityService for SubjectBackend<'_, '_> {
    fn engine(&self) -> EngineId {
        self.engine_id()
    }
    fn data_identity(&self) -> DataIdentity {
        self.captured
            .with_native(|native| native.data_identity())
            .unwrap_or(DataIdentity {
                engine: self.engine_id(),
                source: EphemerisSource::Other,
                data_path: None,
                source_is_requested: true,
                requested_source: EphemerisSource::Other,
                requested_data_path: None,
            })
    }
}
impl CoverageService for SubjectBackend<'_, '_> {
    fn engine(&self) -> EngineId {
        self.engine_id()
    }
    fn body_coverage(&self, body: i32, day: f64) -> Option<BodyCoverage> {
        self.captured
            .with_native(|native| native.body_coverage(body, day))
            .flatten()
    }
}
impl TraceService for SubjectBackend<'_, '_> {
    fn engine(&self) -> EngineId {
        self.engine_id()
    }
    fn trace_results(&self) -> Option<BTreeMap<i32, String>> {
        self.captured
            .with_native(|native| native.trace_results())
            .flatten()
    }

    /// Let the shared Core executor own the selected native provenance scope.
    /// Only the typed guard survives entry; no Python owner borrow spans work.
    fn begin_trace_scope(
        &self,
    ) -> Option<Box<dyn kerykeion_core::backend::diagnostics::TraceScope + '_>> {
        self.captured
            .owner
            .as_ref()
            .and_then(crate::session::subject_trace_scope)
    }
}
impl SubjectProducer for SubjectBackend<'_, '_> {
    fn presents_provenance(&self) -> bool {
        self.presents_provenance
    }
    fn trace_sources(&mut self) -> Option<Result<Vec<(i32, String)>>> {
        if !self.presents_provenance
            || self.captured.original("get_trace_results")
            || !self.captured.original("start_tracing")
            || !self.captured.original("reset_tracing")
        {
            return None;
        }
        let py = self.captured.provider.py();
        let value = match self
            .captured
            .operation("get_trace_results")
            .and_then(|read| read.call0())
        {
            Ok(value) => value,
            Err(error) if error.is_instance_of::<pyo3::exceptions::PyAttributeError>(py) => {
                return Some(Ok(Vec::new()));
            }
            Err(error) => return Some(Err(Self::failure(error))),
        };
        if value.is_none() {
            return Some(Ok(Vec::new()));
        }
        let read = || -> PyResult<_> {
            value
                .cast::<PyDict>()?
                .iter()
                .map(|(id, label)| Ok((id.extract()?, label.extract()?)))
                .collect()
        };
        Some(read().map_err(Self::failure))
    }
    fn typed_position(
        &mut self,
        request: &PositionRequest,
    ) -> Option<Result<SubjectPositionSample>> {
        let operation = if request.planetocentric_center.is_some() {
            "calc_pctr"
        } else {
            "calc_ut"
        };
        if self.captured.original(operation) {
            None
        } else {
            Some(self.position_sample(request))
        }
    }
    fn nakshatra_diagnostic(
        &mut self,
        diagnostic: &kerykeion_core::analysis::vedic::enrichment::Diagnostic,
    ) -> Result<()> {
        use kerykeion_core::analysis::vedic::enrichment::Level;
        let method = match diagnostic.level() {
            Level::Debug => "debug",
            Level::Warning => "warning",
            Level::Info => "info",
        };
        crate::diagnostics::python_logger(
            self.captured.provider.py(),
            "kerykeion.astrological_subject.factory",
        )
        .and_then(|logger| logger.call_method1(method, (diagnostic.message(),)))
        .map(|_| ())
        .map_err(Self::failure)
    }
    fn presents_fixed_star_warnings(&self) -> bool {
        true
    }
    fn fixed_star_warning(&mut self, message: &str) -> Result<()> {
        crate::diagnostics::python_logger(
            self.captured.provider.py(),
            "kerykeion.astrological_subject.factory",
        )
        .and_then(|logger| logger.call_method1("warning", (message,)))
        .map(|_| ())
        .map_err(Self::failure)
    }
    fn omission_diagnostic(&mut self, point: &str, error: &KerykeionError) -> Result<()> {
        crate::diagnostics::python_logger(
            self.captured.provider.py(),
            "kerykeion.astrological_subject.factory",
        )
        .and_then(|logger| {
            logger.call_method1("error", (format!("Error calculating {point}: {error}"),))
        })
        .map(|_| ())
        .map_err(Self::failure)
    }
    fn omission_coverage(&mut self, body: i32, day: f64) -> Option<Result<Option<BodyCoverage>>> {
        self.trace_coverage(body, day)
    }
    fn trace_coverage(&mut self, body: i32, day: f64) -> Option<Result<Option<BodyCoverage>>> {
        // Unchanged native methods stay on Core's infallible typed service,
        // including zero Python calls. Swiss has no public coverage channel.
        if !self.presents_provenance || self.captured.original("get_body_coverage") {
            return None;
        }
        let callback = match self.captured.operation("get_body_coverage") {
            Ok(callback) => callback,
            Err(_) => return Some(Ok(None)),
        };
        let read = || -> PyResult<Option<BodyCoverage>> {
            let value = callback.call1((body, day))?;
            if value.is_none() {
                return Ok(None);
            }
            // Extract the declared record once. Core owns inclusive membership
            // and warning policy; no Python calculation or contains call runs.
            Ok(Some(BodyCoverage {
                jd_start: value.getattr("jd_start")?.extract()?,
                jd_end: value.getattr("jd_end")?.extract()?,
                precision_class: value.getattr("precision_class")?.extract()?,
                reviewed: value.getattr("reviewed")?.extract()?,
            }))
        };
        Some(read().map_err(Self::failure))
    }
    /// Forward the producer's polar warning before subject-level projection.
    fn event(&mut self, event: &SubjectProducerEvent) -> Result<()> {
        if let SubjectProducerEvent::Polar(record) = event {
            self.polar_warning(&record.message)?;
        }
        Ok(())
    }
    fn trace_debug<'trace>(
        &mut self,
        subject: &str,
        rows: &mut dyn Iterator<Item = (&'trace str, f64, &'trace str)>,
    ) -> Result<()> {
        if !self.presents_provenance {
            return Ok(());
        }
        let Some(first) = rows.next() else {
            return Ok(());
        };
        (|| -> PyResult<()> {
            let py = self.captured.provider.py();
            let logger =
                crate::diagnostics::python_logger(py, "kerykeion.astrological_subject.factory")?;
            if !logger.call_method1("isEnabledFor", (10,))?.is_truthy()? {
                return Ok(());
            }
            logger.call_method1("debug", ("Ephemeris trace [%s]", subject))?;
            logger.call_method1("debug", ("  %-24s %8s  %s", "point", "deg", "backend"))?;
            for (point, longitude, label) in std::iter::once(first).chain(rows) {
                logger.call_method1("debug", ("  %-24s %8.2f  %s", point, longitude, label))?;
            }
            Ok(())
        })()
        .map_err(Self::failure)
    }
    fn gauquelin_requested(&mut self) -> Result<bool> {
        Ok(self.gauquelin)
    }
    fn nutation_requested(&mut self) -> Result<bool> {
        Ok(self.nutation)
    }
}

impl kerykeion_core::foundation::time::birth_conversion::BceCalendar for SubjectBackend<'_, '_> {
    fn julian_day(&self, year: i32, month: u8, day: u8, hour: f64) -> Result<f64> {
        self.captured
            .julday(year, month, day, hour, false)
            .map_err(Self::failure)
    }

    fn reverse_julian(&self, day: f64) -> Result<(i32, u8, u8, f64)> {
        self.captured.revjul(day, false).map_err(Self::failure)
    }
}
