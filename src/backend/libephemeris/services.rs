//! Backend-neutral services over the existing native resource owners.
//!
//! Each implementation retains its original admission order, configuration
//! snapshot and call-scoped preparation. Native geometry and provider dispatch
//! stay in their existing helpers; this module does not acquire replacement
//! owners or retain calculation results.

use libephemeris_core::constants::{FLG_EQUATORIAL, FLG_SIDEREAL, FLG_SPEED, FLG_SWIEPH};
use libephemeris_core::context::ProviderMode;
use libephemeris_core::houses::{ASCMC_ASC, ASCMC_MC, ASCMC_VERTEX};

use crate::backend::diagnostics::LebCalculationMode;
use crate::backend::{
    ContinuousMotion, DataIdentity, DataIdentityService, EclipticPosition, EngineId,
    EquatorialFullPosition, EquatorialPosition, EquatorialRequest, EquatorialService,
    HouseCalculation, HouseCalculationRequest, HouseDivision, HouseRequest, HouseRing,
    HouseService, PositionRequest, PositionService, PrecisionClass, SiderealModeWithParams,
    SiderealService, TimeAngleService,
};
use crate::foundation::enums::ZodiacType;
use crate::foundation::error::{KerykeionError, Result};
use crate::foundation::models::NutationObliquity;
use crate::foundation::systems::{Perspective, SiderealMode};

use crate::backend::libephemeris::{
    HouseError, LibEphemerisBackend, map_body, map_leb_error, normalize, polar_houses,
    position_diagnostics::observe_position_range, search_positions, unknown_body,
};

impl PositionService for LibEphemerisBackend {
    fn engine(&self) -> EngineId {
        EngineId::LibEphemeris
    }

    fn continuous_motion(
        &self,
        range: [f64; 2],
        complete_reads: usize,
    ) -> Option<ContinuousMotion> {
        super::continuous_motion::prove(self, range, complete_reads)
    }

    /// Geocentric LEB longitude without an unrequested speed/equatorial read.
    /// Other providers and perspectives retain complete-position admission.
    fn ecliptic_longitude(&self, request: &PositionRequest) -> Result<f64> {
        search_positions::ecliptic_longitude(self, request)
    }

    /// Longitude and speed from the sealed ecliptic route for geocentric
    /// queries and tropical heliocentric major planets. Other configurations
    /// use the complete position service.
    fn ecliptic_longitude_speed(&self, request: &PositionRequest) -> Result<(f64, f64)> {
        search_positions::ecliptic_longitude_speed(self, request)
    }

    /// Keep unavailable channels distinct for direct position callers.
    fn position(&self, request: &PositionRequest) -> Result<EclipticPosition> {
        self.calculate_position(request, PositionPurpose::Direct)
    }

    /// Preserve the warning category for a target the SDK actually attempted.
    fn subject_position(&self, request: &PositionRequest) -> Result<EclipticPosition> {
        self.calculate_position(request, PositionPurpose::Subject)
    }

    /// Return the shifted longitude speed for station trend classification.
    fn speed_at(&self, request: &PositionRequest, delta_days: f64) -> Option<f64> {
        let mut shifted = request.clone();
        shifted.julian_day += delta_days;
        self.position(&shifted).map(|pos| pos.longitude_speed).ok()
    }
}

/// The two consumers share position calculations but report target misses differently.
enum PositionPurpose {
    /// A direct caller needs the SDK capability classification.
    Direct,
    /// A subject records a warning for each omitted optional point.
    Subject,
}

impl LibEphemerisBackend {
    /// Calculate the requested position and a separate tropical declination.
    ///
    /// # Errors
    ///
    /// Propagates frame, data and calculation failures. Only a planetocentric
    /// subject's attempted target miss changes category, never a center error.
    fn calculate_position(
        &self,
        request: &PositionRequest,
        purpose: PositionPurpose,
    ) -> Result<EclipticPosition> {
        let raw = request.body.raw();
        let body =
            map_body(raw).ok_or_else(|| unknown_body(request.point, request.julian_day, raw))?;
        let lunar = libephemeris_core::lunar::is_lunar_point(body);
        if lunar {
            Self::refuse_planetocentric_lunar(
                request.perspective,
                request.planetocentric_center,
                request.point,
                "position",
            )?;
        }
        if lunar
            && matches!(
                request.perspective,
                Perspective::Heliocentric | Perspective::Barycentric
            )
        {
            return Err(KerykeionError::UnsupportedCapability {operation:format!("{} position",request.point.as_str()),
                reason:"libephemeris backend: lunar nodes/apsides have no heliocentric or barycentric place (release zero sentinel not surfaced; the pin drops these points pre-call)".to_owned()});
        }
        if request.planetocentric_center.is_none()
            && Self::is_planetocentric_perspective(request.perspective)
        {
            return Err(KerykeionError::UnsupportedCapability {operation:format!("{} planetocentric position",request.point.as_str()),
                reason:"libephemeris backend: planetocentric perspectives need a routing center body; none was provided".to_owned()});
        }
        let sidereal = Self::sidereal_selection(
            request.zodiac,
            request.sidereal,
            request.custom_ayanamsa_t0,
            request.custom_ayanamsa_ayan_t0,
        )?;
        if self.lifecycle.requested_mode() == LebCalculationMode::Horizons {
            return self.horizons_typed_position(request, body, lunar, sidereal);
        }
        if self.lifecycle.uses_auto_position(body) && request.planetocentric_center.is_none() {
            return self.auto_typed_position(request, body, lunar, sidereal);
        }
        let retained = if request.perspective == Perspective::Topocentric {
            // This request may supply a site independent of the raw owner.
            None
        } else {
            self.retained_position_session(sidereal)
                .transpose()
                .map_err(super::runtime::ContextAdmissionError::into_domain)?
        };
        let shared;
        let session = if let Some(session) = retained.as_deref() {
            session
        } else {
            let request_site = if !lunar
                && request.planetocentric_center.is_none()
                && request.perspective == Perspective::Topocentric
            {
                self.effective_topo(request.observer)
            } else {
                None
            };
            shared = self.service_session(sidereal, request_site)?;
            shared.as_ref()
        };
        let base = FLG_SWIEPH | FLG_SPEED;
        let flags = base | if sidereal.is_some() { FLG_SIDEREAL } else { 0 };
        let compute = |flags| {
            if let Some(center_id) = request.planetocentric_center {
                let center = map_body(center_id.raw()).ok_or_else(|| {
                    unknown_body(request.point, request.julian_day, center_id.raw())
                })?;
                let tt = request.julian_day
                    + session
                        .deltat(request.julian_day)
                        .map_err(|e| map_leb_error("delta-T", request.julian_day, e))?
                        .days;
                session.calc_pctr(tt, body, center, flags).map_err(|error| {
                    let target_miss = matches!(purpose, PositionPurpose::Subject)
                        && body != center
                        && matches!(super::mapping::native_cause(&error),
                                Some(super::LebError::UnknownBody { body_id }) if *body_id == body);
                    match map_leb_error("planetocentric position", request.julian_day, error) {
                        KerykeionError::UnsupportedCapability { reason, .. } if target_miss => {
                            KerykeionError::BackendFailure(reason)
                        }
                        other => other,
                    }
                })
            } else {
                session
                    .calc_ut(
                        request.julian_day,
                        body,
                        flags | Self::center_flags(request.perspective),
                    )
                    .map_err(|error| {
                        observe_position_range(self, request.point, request.julian_day, &error);
                        map_leb_error("position", request.julian_day, error)
                    })
            }
        };
        let pos = compute(flags)?.values;
        let equ = compute(base | FLG_EQUATORIAL)?.values;
        Ok(EclipticPosition {
            longitude: normalize(pos[0]),
            latitude: pos[1],
            distance: pos[2],
            longitude_speed: pos[3],
            latitude_speed: pos[4],
            distance_speed: pos[5],
            declination: equ[1],
            source: self.lifecycle.data_source(),
            precision_class: PrecisionClass::Ephemeris,
            source_is_requested: true,
        })
    }
}

impl HouseService for LibEphemerisBackend {
    fn engine(&self) -> EngineId {
        EngineId::LibEphemeris
    }

    fn begin_preparation_scope(&self) -> Option<Box<dyn crate::backend::PreparationScope>> {
        self.owned_preparation_scope()
    }

    /// Complete raw cusp/sector and eight-angle arrays from one native call.
    ///
    /// Uses the selected owned context and its sidereal configuration, then
    /// delegates to the producer's house/sector entry point and speed stencil.
    /// Inputs are finite UT days and degrees, with latitude in [-90, 90];
    /// output is degrees and degrees/day, without a reserved leading cusp.
    /// Polar failures propagate without retry; no chart fallback, center
    /// correction, synthesized angle or alternate data source is introduced.
    fn houses_full(&self, request: &HouseCalculationRequest) -> Result<HouseCalculation> {
        if !request.julian_day.is_finite()
            || !request.latitude.is_finite()
            || !request.longitude.is_finite()
            || !(-90.0..=90.0).contains(&request.latitude)
        {
            return Err(KerykeionError::InvalidConfiguration(
                "raw houses require finite UT/coordinates and latitude within ±90 degrees".into(),
            ));
        }
        if request.zodiac == ZodiacType::Sidereal
            && request.sidereal == Some(SiderealMode::User)
            && !matches!(
                (request.custom_ayanamsa_t0, request.custom_ayanamsa_ayan_t0),
                (Some(t0), Some(offset)) if t0.is_finite() && offset.is_finite()
            )
        {
            return Err(KerykeionError::InvalidConfiguration(
                "sidereal_mode='USER' requires finite custom_ayanamsa_t0 and custom_ayanamsa_ayan_t0".into(),
            ));
        }
        let sidereal = Self::sidereal_selection(
            request.zodiac,
            request.sidereal,
            request.custom_ayanamsa_t0,
            request.custom_ayanamsa_ayan_t0,
        )?;
        let ctx = self.house_context(sidereal)?;
        let letter = match request.division {
            HouseDivision::Houses(system) => system.code(),
            HouseDivision::Gauquelin => 'G',
        };
        let flags = FLG_SWIEPH | FLG_SPEED | if sidereal.is_some() { FLG_SIDEREAL } else { 0 };
        let (cusps, angles, cusp_speeds, angle_speeds) = self
            .houses_ex2(
                &ctx,
                super::RawHouseGeometry {
                    julian_day: request.julian_day,
                    latitude: request.latitude,
                    longitude: request.longitude,
                    letter,
                    flags,
                    topo_observer: None,
                    rates: super::HouseRates::Read,
                },
            )
            .map_err(|error| match error {
                HouseError::PolarCircle { .. } => KerykeionError::BackendFailure(
                    "libephemeris backend: polar-circle failure on the requested house system"
                        .into(),
                ),
                HouseError::Other(error) => error,
            })?;
        Ok(HouseCalculation {
            cusps,
            angles,
            cusp_speeds,
            angle_speeds,
        })
    }

    /// House ring for `request`: cusps, angles and their speeds.
    ///
    /// Runs the native Session house path in the selected context. Bound LEB
    /// retains its sealed position/time/ayanamsha providers; Horizons can serve
    /// model-only rings, while unsupported solar/anchor acquisition keeps the
    /// public kernel's error. Cusp/angle speeds use the release `ex2` stencil.
    /// Core's shared polar policy owns error-driven system substitution or
    /// latitude clamping, including its native-threshold margin and fallback
    /// metadata. Each retry delegates unchanged raw inputs to the same SDK
    /// context; unrelated native errors propagate without another provider.
    ///
    /// Topocentric positions and observer-independent cusps.
    /// the request routes `FLG_TOPOCTR` with the observer lat/lon (see
    /// `house_flags`), and the Sunshine Sun-declination fetch
    /// follows the request observer — but the producer cusp/angle kernels
    /// take no observer altitude, so the ring geometry itself carries no
    /// topocentric correction on this path. The pin serves topocentric
    /// houses without error, so this path serves them too (never refused,
    /// never zeros); cusp-level topo-vs-geocentric comparison against the
    /// default product is covered by the backend comparison. Planetocentric perspectives read
    /// the geocentric ring with no center bits, like the pinned source
    /// session, which sets no calculation flag for them.
    fn houses(&self, request: &HouseRequest) -> Result<HouseRing> {
        let sidereal = Self::sidereal_selection(
            request.zodiac,
            request.sidereal,
            request.custom_ayanamsa_t0,
            request.custom_ayanamsa_ayan_t0,
        )?;
        let ctx = self.house_context(sidereal)?;
        let topo_observer = (request.perspective == Perspective::Topocentric)
            .then_some(request.observer)
            .flatten();

        let flags = Self::house_flags(request.perspective, sidereal.is_some());

        let polar_houses::Resolved {
            system,
            fallback,
            native,
        } = polar_houses::resolve(self, &ctx, request, flags, topo_observer)?;
        let (cusps_vec, ascmc, cusp_speeds_vec, ascmc_speeds) = native;

        if cusps_vec.len() != 12 || cusp_speeds_vec.len() != 12 {
            return Err(KerykeionError::InternalError(format!(
                "libephemeris backend: expected 12 cusps, got {}/{}",
                cusps_vec.len(),
                cusp_speeds_vec.len()
            )));
        }
        let mut cusps = [0.0; 12];
        let mut cusp_speeds = [0.0; 12];
        for (i, (cusp, speed)) in cusps.iter_mut().zip(cusp_speeds.iter_mut()).enumerate() {
            *cusp = normalize(cusps_vec[i]);
            *speed = cusp_speeds_vec[i];
        }
        // ASCMC layout: 0 Ascendant, 1 MC, 3 Vertex (2 is ARMC).
        let angle_houses = crate::foundation::angles::angle_house_identities(
            &cusps,
            ascmc[ASCMC_ASC],
            ascmc[ASCMC_MC],
        )
        .into_iter()
        .map(|(field, house)| (field.key().to_owned(), house))
        .collect();
        let coincident = crate::foundation::angles::coincident_cusp_groups(&cusps)
            .into_iter()
            .map(|group| group.into_iter().collect())
            .collect();

        Ok(HouseRing {
            cusps,
            cusp_speeds,
            ascendant: normalize(ascmc[ASCMC_ASC]),
            medium_coeli: normalize(ascmc[ASCMC_MC]),
            ascendant_speed: ascmc_speeds[ASCMC_ASC],
            medium_coeli_speed: ascmc_speeds[ASCMC_MC],
            vertex: normalize(ascmc[ASCMC_VERTEX]),
            angle_houses,
            coincident_cusps: coincident,
            polar_fallback: fallback,
            effective_system: system,
            effective_system_name: system.name().to_owned(),
            source: self.lifecycle.data_source(),
            // Native model-only houses publish no acquired physical source.
            source_is_requested: self.lifecycle.requested_mode() != LebCalculationMode::Horizons,
        })
    }
}

impl EquatorialService for LibEphemerisBackend {
    fn engine(&self) -> EngineId {
        EngineId::LibEphemeris
    }

    /// Tropical equatorial request, with explicit center/observer and errors.
    fn equatorial(&self, request: &EquatorialRequest) -> Result<EquatorialPosition> {
        let full = self.equatorial_full(request)?;
        Ok(EquatorialPosition {
            right_ascension: full.right_ascension,
            declination: full.declination,
        })
    }

    /// Full tropical equatorial state, with distance, rates and source.
    ///
    /// Same single acquisition as [`EquatorialService::equatorial`]
    /// (tropical, perspective flags kept), with speeds enabled so all six
    /// producer words are served: right ascension, declination, distance
    /// and their daily rates. Units: degrees, AU and per-day rates;
    /// `julian_day` is UT days. Backend failures surface unchanged, never
    /// zeroed. Horizons uses its persistent native raw owner and actual trace
    /// source; the existing sealed selection remains unchanged.
    fn equatorial_full(&self, request: &EquatorialRequest) -> Result<EquatorialFullPosition> {
        let raw = request.body.raw();
        let body =
            map_body(raw).ok_or_else(|| unknown_body(request.point, request.julian_day, raw))?;
        let lunar = libephemeris_core::lunar::is_lunar_point(body);
        if lunar {
            Self::refuse_planetocentric_lunar(
                request.perspective,
                request.planetocentric_center,
                request.point,
                "equatorial",
            )?;
        }
        if lunar
            && matches!(
                request.perspective,
                Perspective::Heliocentric | Perspective::Barycentric
            )
        {
            return Err(KerykeionError::UnsupportedCapability {operation:format!("{} equatorial",request.point.as_str()),reason:"libephemeris backend: lunar nodes/apsides have no heliocentric or barycentric place (release zero sentinel not surfaced; the pin drops these points pre-call)".to_owned()});
        }
        if request.planetocentric_center.is_none()
            && Self::is_planetocentric_perspective(request.perspective)
        {
            return Err(KerykeionError::UnsupportedCapability {operation:format!("{} planetocentric equatorial",request.point.as_str()),reason:"libephemeris backend: planetocentric perspectives need a routing center body; none was provided".to_owned()});
        }
        if self.lifecycle.requested_mode() == LebCalculationMode::Horizons {
            return self.horizons_typed_equatorial(request, body, lunar);
        }
        if self.lifecycle.uses_auto_position(body) && request.planetocentric_center.is_none() {
            return self.auto_typed_equatorial(request, body, lunar);
        }
        let retained = if request.planetocentric_center.is_none()
            && request.perspective != Perspective::Topocentric
        {
            self.matching_position_session()
        } else {
            None
        };
        let shared;
        let session = if let Some(session) = retained.as_deref() {
            session
        } else {
            let request_site = if !lunar
                && request.planetocentric_center.is_none()
                && request.perspective == Perspective::Topocentric
            {
                self.effective_topo(request.observer)
            } else {
                None
            };
            shared = self.service_session(None, request_site)?;
            shared.as_ref()
        };
        let result = if let Some(center_id) = request.planetocentric_center {
            let center = map_body(center_id.raw())
                .ok_or_else(|| unknown_body(request.point, request.julian_day, center_id.raw()))?;
            let tt = request.julian_day
                + session
                    .deltat(request.julian_day)
                    .map_err(|e| map_leb_error("delta-T", request.julian_day, e))?
                    .days;
            session.calc_pctr(tt, body, center, FLG_SWIEPH | FLG_SPEED | FLG_EQUATORIAL)
        } else {
            session.calc_ut(
                request.julian_day,
                body,
                FLG_SWIEPH | FLG_SPEED | FLG_EQUATORIAL | Self::center_flags(request.perspective),
            )
        };
        let p = result
            .map_err(|e| map_leb_error("equatorial", request.julian_day, e))?
            .values;
        Ok(EquatorialFullPosition {
            right_ascension: normalize(p[0]),
            declination: p[1],
            distance: p[2],
            ra_speed: p[3],
            dec_speed: p[4],
            distance_speed: p[5],
            source: self.lifecycle.data_source(),
            source_is_requested: true,
        })
    }
}

impl TimeAngleService for LibEphemerisBackend {
    fn engine(&self) -> EngineId {
        EngineId::LibEphemeris
    }

    /// TT minus UT, in days, from the selected session's explicit clock/model.
    ///
    /// Validates finite UT Julian Day, then delegates once to the producer's
    /// deltat entry. Model/date failures propagate without source fallback or
    /// conversion to seconds; no sidereal/observer configuration is involved.
    /// Horizons consumes its retained native scalar configuration without HTTP.
    fn delta_t_days(&self, julian_day: f64) -> Result<f64> {
        if !julian_day.is_finite() {
            return Err(KerykeionError::InvalidConfiguration(
                "Delta-T requires finite UT Julian Day".into(),
            ));
        }
        crate::backend::libephemeris::primary_session(self.time_angle_context()?)?
            .deltat(julian_day)
            .map(|result| result.days)
            .map_err(|error| map_leb_error("Delta-T", julian_day, error))
    }

    /// True (apparent) obliquity of the ecliptic at `julian_day` (UT),
    /// in degrees: the `eps_true` word of the native frame composition.
    /// The selected model clock and nutation chain own date/domain errors;
    /// no house ring, Sun position, remote vector or fallback is acquired.
    fn true_obliquity(&self, julian_day: f64) -> Result<f64> {
        let ctx = self.time_angle_context()?;
        Self::frame_at(&ctx, julian_day)
            .map(|(_, eps_true)| eps_true)
            .map_err(|e| map_leb_error("obliquity", julian_day, e))
    }

    /// Native four-word nutation/obliquity result at UT Julian days, in degrees.
    ///
    /// The public Session ECL_NUT entry owns its independent time/frame models,
    /// flags and error order. Project its first four words without conversion:
    /// true and mean obliquity, longitude nutation and obliquity nutation. No body,
    /// observer, remote vector, configured Delta-T or source label is acquired.
    /// Closed/context/model failures propagate without a replacement result.
    fn ecliptic_nutation(&self, julian_day: f64) -> Result<NutationObliquity> {
        crate::backend::libephemeris::primary_session(self.time_angle_context()?)?
            .calc_ut(
                julian_day,
                libephemeris_core::constants::ECL_NUT,
                FLG_SWIEPH | FLG_SPEED,
            )
            .map(|position| NutationObliquity {
                true_obliquity: position.values[0],
                mean_obliquity: position.values[1],
                nutation_longitude: position.values[2],
                nutation_obliquity: position.values[3],
            })
            .map_err(|error| map_leb_error("ecliptic nutation", julian_day, error))
    }

    /// Greenwich apparent sidereal hours from the engine's configured frame chain.
    /// UT Julian days enter the same public Session sidtime chain; output is
    /// hours. Closed/configuration/date errors propagate without an image or
    /// remote query. This does not admit a body, house or position service.
    fn greenwich_sidereal_time_hours(&self, julian_day: f64) -> Result<f64> {
        crate::backend::libephemeris::primary_session(self.time_angle_context()?)?
            .sidtime(julian_day)
            .map(|result| result.hours)
            .map_err(|e| map_leb_error("sidereal time", julian_day, e))
    }

    /// Use the public native sidereal clock with its own ECL_NUT acquisition.
    ///
    /// This is the clock also exposed by LibEphemeris Python. The SDK selects
    /// missing angles and applies longitude before reducing the result to hours.
    fn apparent_sidereal_time_hours(
        &self,
        julian_day: f64,
        longitude: f64,
        obliquity: Option<f64>,
        nutation: Option<f64>,
    ) -> Result<f64> {
        libephemeris_core::native::Session::from_context(self.time_angle_context()?)
            .sidtime_with(julian_day, longitude, obliquity, nutation)
            .map_err(|error| map_leb_error("sidereal time", julian_day, error))
    }

    /// Apparent sidereal hours with individually optional angular overrides.
    ///
    /// UT days and degree-valued true obliquity/longitude nutation must be
    /// finite. Missing obliquity comes from the selected session's frame;
    /// missing nutation uses its UT-to-TT shift and public nut06a model.
    /// Supplied words are retained, then the producer's sidtime0 performs
    /// the time/continuity calculation. No mean-obliquity composition, Python
    /// kernel or data substitution is introduced; all model/date errors
    /// propagate. This does not expose a full ECL_NUT array.
    fn greenwich_sidereal_time_custom(
        &self,
        julian_day: f64,
        obliquity: Option<f64>,
        nutation: Option<f64>,
    ) -> Result<f64> {
        if !julian_day.is_finite()
            || obliquity.is_some_and(|value| !value.is_finite())
            || nutation.is_some_and(|value| !value.is_finite())
        {
            return Err(KerykeionError::InvalidConfiguration(
                "sidereal time requires finite UT/obliquity/nutation".into(),
            ));
        }
        let context = self.time_angle_context()?;
        let session = crate::backend::libephemeris::primary_session(context.clone())?;
        let acquire = |error| map_leb_error("custom sidereal time", julian_day, error);
        let eps = match obliquity {
            Some(value) => value,
            None => {
                Self::frame_at(&context, julian_day)
                    .map_err(|error| map_leb_error("custom sidereal time", julian_day, error))?
                    .1
            }
        };
        let nut = match nutation {
            Some(value) => value,
            None => {
                let tt = julian_day + session.deltat(julian_day).map_err(acquire)?.days;
                libephemeris_core::erfa::nut06a(tt)
                    .map_err(|error| map_leb_error("custom sidereal time", julian_day, error))?
                    .0
                    .to_degrees()
            }
        };
        session
            .sidtime0(julian_day, eps, nut)
            .map(|result| result.hours)
            .map_err(acquire)
    }
}

impl SiderealService for LibEphemerisBackend {
    fn engine(&self) -> EngineId {
        EngineId::LibEphemeris
    }

    /// Returns the frame-independent offset in degrees for node and nakshatra calculations.
    fn ayanamsa(&self, julian_day: f64, mode: SiderealModeWithParams) -> Result<f64> {
        self.ayanamsa_with_flags(julian_day, mode, 0)
    }

    /// Reads the chart offset with the same perspective flags used for the subject.
    /// True geocentric charts need the uncorrected anchor direction for star-based modes.
    fn ayanamsa_in_frame(
        &self,
        julian_day: f64,
        mode: SiderealModeWithParams,
        perspective: Perspective,
    ) -> Result<f64> {
        let flags = FLG_SWIEPH | FLG_SPEED | FLG_SIDEREAL | Self::center_flags(perspective);
        self.ayanamsa_with_flags(julian_day, mode, flags)
    }
}

impl LibEphemerisBackend {
    /// Reads the selected session's extended offset in degrees at a UT Julian day.
    ///
    /// # Errors
    ///
    /// Propagates invalid user epochs, unavailable anchors and provider failures.
    fn ayanamsa_with_flags(
        &self,
        julian_day: f64,
        mode: SiderealModeWithParams,
        flags: i32,
    ) -> Result<f64> {
        let sidereal = Self::sidereal_selection(
            ZodiacType::Sidereal,
            Some(mode.mode),
            mode.custom_t0,
            mode.custom_ayan_t0,
        )?;
        let session = if self.lifecycle.requested_mode() == LebCalculationMode::Horizons {
            std::sync::Arc::new(crate::backend::libephemeris::primary_session(
                self.ayanamsa_context(sidereal)?,
            )?)
        } else {
            self.service_session(sidereal, None)?
        };
        session
            .get_ayanamsa_ex_ut(julian_day, flags)
            .map(|a| a.value)
            .map_err(|e| map_leb_error("ayanamsa", julian_day, e))
    }
}

impl DataIdentityService for LibEphemerisBackend {
    fn engine(&self) -> EngineId {
        EngineId::LibEphemeris
    }

    /// Identity of the selected bound LEB image set or local NativeJpl SPK.
    /// This describes the actual registered owner, independently of source-bit
    /// echoes in native results; requested and actual configured data agree.
    /// After [`Self::close`] the preserved request is
    /// reported with no live image (see
    /// [`crate::backend::libephemeris::LebLifecycle::closed_data_identity`]), never a stale serving
    /// identity.
    fn data_identity(&self) -> DataIdentity {
        if !self.lifecycle.is_serving() {
            return self.lifecycle.closed_data_identity();
        }
        if self.lifecycle.requested_mode() == LebCalculationMode::Horizons {
            return DataIdentity {
                engine: EngineId::LibEphemeris,
                source: crate::backend::EphemerisSource::Other,
                data_path: None,
                source_is_requested: true,
                requested_source: crate::backend::EphemerisSource::Other,
                requested_data_path: None,
            };
        }
        // Sealed explicit owners retain their admitted file or directory even
        // when a JPL configuration edit clears the last Runtime snapshot.
        let explicit_leb =
            self.lifecycle.requested_mode() == LebCalculationMode::Leb && self.image.is_some();
        if self.runtime.is_some() && !explicit_leb {
            let opened_main = if self.lifecycle.requested_mode() == LebCalculationMode::Skyfield {
                self.main_image
                    .lock()
                    .unwrap_or_else(|error| error.into_inner())
                    .current_owner()
                    .map(|owner| owner.registry_key().to_owned())
            } else {
                None
            };
            let context = self
                .runtime_context
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            let path = opened_main.or_else(|| {
                context.as_ref().and_then(|context| {
                    if context.mode() == ProviderMode::NativeJpl {
                        // An explicit SPK label is identity only while the
                        // actual native registry still owns that admitted file.
                        context
                            .spk_registry()
                            .kernel(&self.label)
                            .map(|_| self.label.clone())
                    } else {
                        context
                            .leb_files()
                            .first()
                            .map(|image| image.path().to_owned())
                    }
                })
            });
            return DataIdentity {
                engine: EngineId::LibEphemeris,
                source: self.lifecycle.data_source(),
                data_path: path.clone(),
                source_is_requested: true,
                requested_source: self.lifecycle.data_source(),
                requested_data_path: path,
            };
        }
        DataIdentity {
            engine: EngineId::LibEphemeris,
            source: self.lifecycle.data_source(),
            data_path: Some(
                self.dataset_directory
                    .as_ref()
                    .unwrap_or(&self.label)
                    .clone(),
            ),
            source_is_requested: true,
            requested_source: self.lifecycle.data_source(),
            requested_data_path: Some(
                self.dataset_directory
                    .as_ref()
                    .unwrap_or(&self.label)
                    .clone(),
            ),
        }
    }
}
