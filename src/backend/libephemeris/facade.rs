//! Typed public raw queries sharing the selected LEB/native remote owner.
use super::{HouseError, HouseSpeedRing, LebSourceSelection, LibEphemerisBackend};
use crate::backend::diagnostics::LebCalculationMode;
use crate::backend::events::crossings::RawLongitudeCrossing;
use crate::backend::libephemeris::mapping::{position_flags, sidereal_operands};
use crate::backend::session::RawRiseTransitQuery;
use crate::backend::session::configuration::PositionConfiguration;
#[cfg(test)]
use crate::backend::session::configuration::SiderealSelection;
use crate::backend::session::updates::CoordinateFailure;
use crate::foundation::error::Result;
use libephemeris_core::{constants::FLG_SIDEREAL, native::Session};

impl LibEphemerisBackend {
    /// Normalize a degree scalar with the public native utility.
    ///
    /// Native wrapping, near-zero admission and the sign of an exact zero are
    /// preserved. This argument-only operation needs no session, data or
    /// provider configuration and remains available after an owner is closed.
    pub fn normalize_degrees(value: f64) -> f64 {
        libephemeris_core::utils::degnorm(value)
    }

    /// Admit a raw observer with the native SDK's data-free validation.
    ///
    /// Longitude/latitude are degrees east/north and altitude is metres. The
    /// returned tuple retains every input bit. Invalid coordinates retain the
    /// native Display message and f64 value; no Session or data file is opened.
    ///
    /// # Errors
    /// Returns the native rejected coordinate and its supported range. Height
    /// admits all finite f64 values; its internal bounds are not projected as
    /// geographic degree bounds by the public Python error record.
    pub fn validate_observer(
        site: (f64, f64, f64),
    ) -> std::result::Result<(f64, f64, f64), CoordinateFailure> {
        use libephemeris_core::context::Observer;
        use libephemeris_core::errors::Error;

        match Observer::new(site.0, site.1, site.2) {
            Ok(_) => Ok(site),
            Err(error @ Error::InvalidObserver { field, value }) => {
                let (coordinate, minimum, maximum) = match field {
                    "lat_deg" => ("latitude", -90.0, 90.0),
                    "lon_deg" => ("longitude", -180.0, 360.0),
                    "height_m" => ("height_m", f64::MIN, f64::MAX),
                    _ => unreachable!("native observer rejected an unknown coordinate"),
                };
                Err(CoordinateFailure {
                    coordinate,
                    value,
                    minimum,
                    maximum,
                    message: error.to_string(),
                })
            }
            Err(_) => unreachable!("native observer validation returns coordinate errors only"),
        }
    }

    /// Apply one typed scoped mode/site while the native owner is exclusively
    /// borrowed. No callbacks run here; both successful and failed reads restore
    /// the previous configuration before returning. Image/client owners stay put.
    pub(crate) fn with_facade_configuration<T, E>(
        &mut self,
        configuration: &PositionConfiguration,
        call: impl FnOnce(&Self) -> std::result::Result<T, E>,
    ) -> std::result::Result<T, E> {
        let sidereal = self.raw_sidereal;
        let topo = self.raw_topo;
        if let Some(mode) = configuration.sidereal {
            let (code, epoch, offset) = sidereal_operands(mode);
            self.set_sid_mode(code, epoch, offset);
        }
        if let Some((longitude, latitude, altitude)) = configuration.observer {
            self.set_topo(longitude, latitude, altitude);
        }
        let result = call(self);
        self.raw_sidereal = sidereal;
        self.raw_topo = topo;
        result
    }

    /// Admit a raw mode through the SDK's data-free sidereal selector.
    ///
    /// Returns the accepted base mode and retained projection bits as one
    /// mode word, and the SDK advisories in emission order. The caller owns
    /// storage and presentation. Epoch is a Julian day and offset is degrees.
    pub fn admit_raw_sidereal(mode: i32, epoch: f64, offset: f64) -> (i32, Vec<String>) {
        let mut selection = libephemeris_core::sidereal::SiderealSelection::unset();
        let warnings = selection.set_sidereal_mode(mode, epoch, offset);
        (
            selection.mode() | selection.bits(),
            warnings
                .into_iter()
                .map(|warning| warning.to_string())
                .collect(),
        )
    }

    /// Read native public mean ayanamsa in the captured frame.
    ///
    /// `tt` selects TT Julian days, otherwise UT1; the result is degrees.
    /// The SDK owns the plain getter's time conversion and mode policy.
    /// Scoped configuration is restored after success or native failure.
    pub fn facade_ayanamsa_mean(
        &mut self,
        day: f64,
        configuration: &PositionConfiguration,
        tt: bool,
    ) -> Result<f64> {
        self.facade_ayanamsa_mean_with_diagnostic(day, configuration, tt)
            .map(|(value, _)| value)
    }

    /// Read mean ayanamsa and the native diagnostic from the same SDK call.
    ///
    /// The primary SDK's scalar wrapper drops this field. Its underlying
    /// native entry returns it without an additional position or time read.
    ///
    /// # Errors
    /// Returns the same setup and calculation failures as the scalar facade.
    pub fn facade_ayanamsa_mean_with_diagnostic(
        &mut self,
        day: f64,
        configuration: &PositionConfiguration,
        tt: bool,
    ) -> Result<(f64, String)> {
        self.with_facade_configuration(configuration, |owner| {
            let context = owner.ayanamsa_context(None)?;
            let session = libephemeris_core::native::SessionBuilder::from_context(context)
                .build()
                .map_err(|error| crate::KerykeionError::InvalidConfiguration(error.to_string()))?;
            session
                .public_ayanamsha(day, 0, !tt, false)
                .map(|result| (result.value, result.diagnostic))
                .map_err(|error| super::map_leb_error("public mean ayanamsa", day, error))
        })
    }

    /// Read native public extended ayanamsa and its actual returned flags.
    ///
    /// Inputs are TT or UT1 Julian days and the caller's opaque flag word;
    /// output is `(returned_flags, degrees)`. Native admission decides which
    /// masks and modes are supported. No narrower consumer mask or numerical
    /// reconstruction intervenes; scoped configuration is always restored.
    pub fn facade_ayanamsa_extended(
        &mut self,
        day: f64,
        flags: i32,
        configuration: &PositionConfiguration,
        tt: bool,
    ) -> Result<(i32, f64)> {
        self.facade_ayanamsa_extended_with_diagnostic(day, flags, configuration, tt)
            .map(crate::backend::libephemeris::mapping::ayanamsa_with_flags)
    }

    /// Read the complete extended SDK result, including the native diagnostic.
    ///
    /// # Errors
    /// Returns the same setup and calculation failures as the extended facade.
    pub fn facade_ayanamsa_extended_with_diagnostic(
        &mut self,
        day: f64,
        flags: i32,
        configuration: &PositionConfiguration,
        tt: bool,
    ) -> Result<libephemeris_core::api::Ayanamsha> {
        self.with_facade_configuration(configuration, |owner| {
            let context = owner.ayanamsa_context(None)?;
            {
                let session = crate::backend::libephemeris::primary_session(context)?;
                if tt {
                    session.get_ayanamsa_ex(day, flags)
                } else {
                    session.get_ayanamsa_ex_ut(day, flags)
                }
            }
            .map_err(|error| super::map_leb_error("public extended ayanamsa", day, error))
        })
    }

    /// Run the selected native UT primitive once, preserving its six words and
    /// real returned flags. Dates are UT Julian days; units follow native flags.
    /// No mapping-only declination query, numerical reconstruction or retry runs.
    pub fn facade_calc_ut(
        &mut self,
        day: f64,
        body: i32,
        configuration: &PositionConfiguration,
    ) -> Result<([f64; 6], i32)> {
        self.facade_calc_ut_observed(day, body, configuration)
            .map_err(super::FacadeUtError::into_domain)
    }

    /// Read the same UT1 position while retaining the SDK's admission errors.
    ///
    /// # Errors
    /// The original calculation or setup failure, with native observer absence
    /// and unavailable or invalid configured LEB data available for public exception projection.
    pub fn facade_calc_ut_observed(
        &mut self,
        day: f64,
        body: i32,
        configuration: &PositionConfiguration,
    ) -> std::result::Result<([f64; 6], i32), super::FacadeUtError> {
        let flags = position_flags(configuration);
        self.with_facade_configuration(configuration, |owner| {
            owner.calc_ut_observed(day, body, flags)
        })
    }

    /// Transport the existing raw TT position without changing its clock/flags.
    pub fn facade_calc_tt(
        &mut self,
        day: f64,
        body: i32,
        flags: i32,
        configuration: &PositionConfiguration,
    ) -> std::result::Result<([f64; 6], i32), super::RawPositionError> {
        self.with_facade_configuration(configuration, |owner| owner.calc_tt_raw(day, body, flags))
    }

    /// Transport the existing planet-centric TT service under scoped settings.
    pub fn facade_calc_pctr_tt(
        &mut self,
        day: f64,
        body: i32,
        center: i32,
        flags: i32,
        configuration: &PositionConfiguration,
    ) -> Result<([f64; 6], i32)> {
        self.facade_calc_pctr_tt_observed(day, body, center, flags, configuration)
            .map_err(super::FacadePositionError::into_domain)
    }

    /// Read six planet-centric position words and returned flags at a TT Julian day.
    ///
    /// # Errors
    /// Preserves the producer's coverage window on a range failure. Setup,
    /// calculation and advisory failures propagate after restoring the frame.
    pub fn facade_calc_pctr_tt_observed(
        &mut self,
        day: f64,
        body: i32,
        center: i32,
        flags: i32,
        configuration: &PositionConfiguration,
    ) -> std::result::Result<([f64; 6], i32), super::FacadePositionError> {
        self.with_facade_configuration(configuration, |owner| {
            owner.planet_centric_position(day, body, center, flags, None)
        })
    }

    /// Read a UT1 fixed-star place through the original catalog entry.
    /// Captured observer and sidereal settings apply only to this call; native
    /// values, canonical name, returned flags and errors pass through unchanged.
    pub fn facade_fixstar_ut(
        &mut self,
        query: &str,
        day: f64,
        flags: i32,
        configuration: &PositionConfiguration,
    ) -> std::result::Result<super::RawStarPlace, super::RawStarError> {
        self.with_facade_configuration(configuration, |owner| {
            owner.fixstar_ut_raw(query, day, flags)
        })
    }

    /// Read a UT1 fixed-star place through the indexed catalog entry.
    /// Captured observer and sidereal settings apply only to this call; native
    /// values, canonical name, returned flags and errors pass through unchanged.
    pub fn facade_fixstar2_ut(
        &mut self,
        query: &str,
        day: f64,
        flags: i32,
        configuration: &PositionConfiguration,
    ) -> std::result::Result<super::RawStarPlace, super::RawStarError> {
        self.with_facade_configuration(configuration, |owner| {
            owner.fixstar2_ut_raw(query, day, flags)
        })
    }

    /// Read a TT fixed-star place through the original catalog entry.
    /// Captured observer and sidereal settings apply only to this call; native
    /// values, canonical name, returned flags and errors pass through unchanged.
    pub fn facade_fixstar(
        &mut self,
        query: &str,
        day: f64,
        flags: i32,
        configuration: &PositionConfiguration,
    ) -> std::result::Result<super::RawStarPlace, super::RawStarError> {
        self.with_facade_configuration(configuration, |owner| owner.fixstar_raw(query, day, flags))
    }

    /// Read a TT fixed-star place through the indexed catalog entry.
    /// Captured observer and sidereal settings apply only to this call; native
    /// values, canonical name, returned flags and errors pass through unchanged.
    pub fn facade_fixstar2(
        &mut self,
        query: &str,
        day: f64,
        flags: i32,
        configuration: &PositionConfiguration,
    ) -> std::result::Result<super::RawStarPlace, super::RawStarError> {
        self.with_facade_configuration(configuration, |owner| owner.fixstar2_raw(query, day, flags))
    }

    /// Read the existing twenty-word UT phenomena result in a scoped frame.
    /// Days, raw flags and word units are unchanged; actual backend errors propagate.
    pub fn facade_pheno_ut(
        &mut self,
        day: f64,
        body: i32,
        flags: i32,
        configuration: &PositionConfiguration,
    ) -> Result<(i32, [f64; 20])> {
        self.with_facade_configuration(configuration, |owner| {
            owner.pheno_ut_raw(day, body, flags, None, None)
        })
    }

    /// Read the scoped UT1 result with the original SDK public error.
    ///
    /// This is the public Python facade's projection. Rust callers that need
    /// the Core error category can use [Self::facade_pheno_ut].
    pub fn facade_pheno_ut_with_diagnostic(
        &mut self,
        day: f64,
        body: i32,
        flags: i32,
        configuration: &PositionConfiguration,
    ) -> std::result::Result<(i32, [f64; 20]), super::RawPositionError> {
        self.with_facade_configuration(configuration, |owner| {
            owner
                .read_phenomena(day, body, flags, None, None, false)
                .map_err(crate::backend::libephemeris::events::PhenomenaError::into_public)
        })
    }

    /// Read the existing twenty-word TT phenomena result in a scoped frame.
    /// No clock conversion, fallback or numerical reconstruction is added.
    pub fn facade_pheno_tt(
        &mut self,
        day: f64,
        body: i32,
        flags: i32,
        configuration: &PositionConfiguration,
    ) -> std::result::Result<[f64; 20], super::RawPositionError> {
        self.with_facade_configuration(configuration, |owner| {
            owner.pheno_tt_raw(day, body, flags, None, None)
        })
    }

    /// Read all four existing UT node/apsis vectors in a scoped frame.
    /// Position/rate words retain the native raw-mask units; errors propagate.
    pub fn facade_nod_aps_ut(
        &mut self,
        day: f64,
        body: i32,
        method: i32,
        flags: i32,
        configuration: &PositionConfiguration,
    ) -> Result<[[f64; 6]; 4]> {
        self.with_facade_configuration(configuration, |owner| {
            owner.nod_aps_ut_raw(day, body, method, flags, None, None)
        })
    }

    /// Read the four UT1 vectors with the same typed target diagnostics as the TT service.
    ///
    /// The Julian day, method and flags have the units and domains of [`Self::nod_aps_ut_raw`].
    ///
    /// # Errors
    /// Returns the native orbital refusal, body diagnostic or calculation failure
    /// after restoring the caller's frame and site.
    pub fn facade_nod_aps_ut_observed(
        &mut self,
        day: f64,
        body: i32,
        method: i32,
        flags: i32,
        configuration: &PositionConfiguration,
    ) -> std::result::Result<[[f64; 6]; 4], super::RawNodesError> {
        self.with_facade_configuration(configuration, |owner| {
            owner.nod_aps_ut_observed(day, body, method, flags, None, None)
        })
    }

    /// Read all four existing TT node/apsis vectors in a scoped frame.
    /// Object and calculation failures retain their existing typed variants.
    pub fn facade_nod_aps_tt(
        &mut self,
        day: f64,
        body: i32,
        method: i32,
        flags: i32,
        configuration: &PositionConfiguration,
    ) -> std::result::Result<[[f64; 6]; 4], super::RawNodesError> {
        self.with_facade_configuration(configuration, |owner| {
            owner.nod_aps_tt_raw(day, body, method, flags, None, None)
        })
    }

    /// Transport the existing experimental raw solar crossing in a scoped frame.
    /// No new solver, time conversion, fallback or supported domain is introduced.
    pub fn facade_solar_crossing(
        &mut self,
        target: f64,
        day: f64,
        flags: i32,
        backwards: bool,
        configuration: &PositionConfiguration,
        tt: bool,
    ) -> std::result::Result<f64, super::RawSolarCrossingError> {
        self.with_facade_configuration(configuration, |owner| {
            if tt {
                owner.solcross_tt_raw(target, day, flags, backwards)
            } else {
                owner.solcross_ut_raw(target, day, flags, backwards)
            }
        })
    }

    /// Transport the existing experimental raw lunar crossing in a scoped frame.
    /// No new solver, time conversion, fallback or supported domain is introduced.
    pub fn facade_lunar_crossing(
        &mut self,
        target: f64,
        day: f64,
        flags: i32,
        backwards: bool,
        configuration: &PositionConfiguration,
        tt: bool,
    ) -> std::result::Result<f64, super::RawLunarCrossingError> {
        self.with_facade_configuration(configuration, |owner| {
            if tt {
                owner.mooncross_tt_raw(target, day, flags, backwards)
            } else {
                owner.mooncross_ut_raw(target, day, flags, backwards)
            }
        })
    }

    /// Transport the existing experimental raw node crossing in a scoped frame.
    /// No new solver, time conversion, fallback or supported domain is introduced.
    pub fn facade_node_crossing(
        &mut self,
        day: f64,
        flags: i32,
        backwards: bool,
        configuration: &PositionConfiguration,
        tt: bool,
    ) -> std::result::Result<(f64, f64, f64), super::RawNodeCrossingError> {
        self.with_facade_configuration(configuration, |owner| {
            if tt {
                owner.mooncross_node_tt_raw(day, flags, backwards)
            } else {
                owner.mooncross_node_ut_raw(day, flags, backwards)
            }
        })
    }

    /// Transport the existing experimental raw helio crossing in a scoped frame.
    /// No new solver, time conversion, fallback or supported domain is introduced.
    pub fn facade_helio_crossing(
        &mut self,
        body: i32,
        query: RawLongitudeCrossing,
        configuration: &PositionConfiguration,
    ) -> std::result::Result<f64, super::RawHelioCrossingError> {
        let RawLongitudeCrossing {
            target,
            day,
            flags,
            backwards,
            tt,
        } = query;
        self.with_facade_configuration(configuration, |owner| {
            if tt {
                owner.helio_cross_tt_raw(body, target, day, flags, backwards)
            } else {
                owner.helio_cross_ut_raw(body, target, day, flags, backwards)
            }
        })
    }

    /// Read tropical cusps and angles through the SDK's plain house operation.
    ///
    /// The native selector determines the cusp count, and the flag word
    /// controls the solar acquisition used by Sunshine systems.
    ///
    /// # Errors
    /// Owner, data, invalid input and polar construction failures propagate.
    pub fn facade_houses(
        &mut self,
        day: f64,
        latitude: f64,
        longitude: f64,
        system: u8,
        flags: i32,
        configuration: &PositionConfiguration,
    ) -> Result<(Vec<f64>, [f64; 8])> {
        let system = char::from(system);
        self.with_facade_house_session(system, flags, configuration, false, |session| {
            session
                .public_houses(day, latitude, longitude, system, flags)
                .map_err(|error| super::map_leb_error("plain houses", day, error))
        })
    }

    /// Run one house calculation with scoped observer and sidereal settings.
    /// Keep the caller's error type so polar failures retain their metadata.
    fn with_facade_house_session<T, E: From<crate::KerykeionError>>(
        &mut self,
        system: char,
        flags: i32,
        configuration: &PositionConfiguration,
        configure_observer: bool,
        calculate: impl FnOnce(&Session) -> std::result::Result<T, E>,
    ) -> std::result::Result<T, E> {
        self.with_facade_configuration(configuration, |owner| {
            // The imported LEB Runtime owns its shared model session.
            // Unconfigured tropical houses do not require body files.
            if owner.lifecycle.requested_mode() == LebCalculationMode::Leb
                && matches!(
                    owner.lifecycle.source(),
                    LebSourceSelection::NativeRuntime { .. }
                )
                && owner.raw_sidereal.is_none()
                && owner.raw_topo.is_none()
                && flags & FLG_SIDEREAL == 0
                && !system.eq_ignore_ascii_case(&'I')
                && let Some(runtime) = &owner.runtime
            {
                owner.lifecycle.require_bound("native Session")?;
                let session = runtime
                    .house_session(system, flags)
                    .map_err(super::runtime::native_configuration_error)?;
                return calculate(&session);
            }

            let mut context = owner.house_context(None)?;
            if configure_observer {
                owner
                    .configure_house_observer(&mut context, system, flags, configuration.observer)
                    .map_err(super::HouseError::into_inner)?;
            }
            calculate(&Session::from_context(context))
        })
    }

    /// Read configured cusps and angles through the SDK's position-only operation.
    ///
    /// The selected sidereal plane, Sunshine observer and provider are scoped
    /// to this read. Cusps and angles follow the SDK's selector and unit rules.
    ///
    /// # Errors
    /// Returns the selected provider, observer, defining-epoch or geometry
    /// failure without substituting a different house system.
    pub fn facade_houses_ex(
        &mut self,
        day: f64,
        latitude: f64,
        longitude: f64,
        system: u8,
        flags: i32,
        configuration: &PositionConfiguration,
    ) -> Result<(Vec<f64>, [f64; 8])> {
        let system = char::from(system);
        self.with_facade_house_session(system, flags, configuration, true, |session| {
            session
                .public_houses_ex(day, latitude, longitude, system, flags)
                .map_err(|error| super::HouseError::from_native(error, "houses", day).into_inner())
        })
    }

    /// Read the four complete arrays from the SDK's public house-speed entry.
    /// Inputs are UT1 Julian days, north/east degrees, a house selector and
    /// SDK flags. The SDK owns selector aliases, the lowercase-g view and
    /// the units of central positions and daily rates.
    ///
    /// # Errors
    /// Owner acquisition, observer configuration and native house failures
    /// propagate through the same mapping used by the other house reads.
    pub fn facade_houses_ex2(
        &mut self,
        day: f64,
        latitude: f64,
        longitude: f64,
        system: u8,
        flags: i32,
        configuration: &PositionConfiguration,
    ) -> Result<HouseSpeedRing> {
        self.facade_houses_ex2_classified(day, latitude, longitude, system, flags, configuration)
            .map_err(HouseError::into_inner)
    }

    /// Read the same raw arrays as [`Self::facade_houses_ex2`] without losing
    /// the provider's polar classification. Day is UT1 JD; latitude and
    /// longitude are north/east degrees. This operation never retries.
    ///
    /// # Errors
    /// Returns [`HouseError::PolarCircle`] with the SDK's measured angles only
    /// for undefined geometry. Other errors retain their original Core cause.
    pub fn facade_houses_ex2_classified(
        &mut self,
        day: f64,
        latitude: f64,
        longitude: f64,
        system: u8,
        flags: i32,
        configuration: &PositionConfiguration,
    ) -> std::result::Result<HouseSpeedRing, HouseError> {
        let system = char::from(system);
        self.with_facade_house_session(system, flags, configuration, true, |session| {
            session
                .public_houses_ex2(day, latitude, longitude, system, flags)
                .map_err(|error| HouseError::from_native(error, "houses", day))
        })
    }
    /// Read one raw UT rise/transit result through the existing scoped owner.
    /// Native selector, explicit east/north/metre site and mbar/C atmosphere are
    /// unchanged. The backend service owns the search, absence and diagnostics.
    pub fn facade_rise_trans(
        &mut self,
        body: i32,
        star: Option<&str>,
        request: &crate::backend::events::rise::Request,
        configuration: &PositionConfiguration,
    ) -> Result<(i32, [f64; 10])> {
        self.with_facade_configuration(configuration, |owner| {
            owner.rise_trans_raw(RawRiseTransitQuery {
                julian_day: request.day,
                body,
                star_name: star,
                rsmi: request.event,
                geopos: request.observer,
                pressure: request.pressure,
                temperature: request.temperature,
                flags: request.flags,
            })
        })
    }
    /// Read one raw Gauquelin sector through the same scoped configuration.
    /// Existing geometric/event methods and error paths remain backend-owned.
    pub fn facade_gauquelin(
        &mut self,
        body: i32,
        star: Option<&str>,
        request: &crate::backend::events::gauquelin::Request,
        configuration: &PositionConfiguration,
    ) -> Result<f64> {
        self.with_facade_configuration(configuration, |owner| {
            owner.gauquelin_sector_raw(body, star, *request, None)
        })
    }
}

#[cfg(test)]
mod ayanamsa_session_tests {
    use super::*;
    use libephemeris_core::native::Session;

    #[test]
    fn public_ayanamsa_entries_match_the_same_native_session() {
        let Some(path) = crate::backend::libephemeris::external_test_data::base_core() else {
            return;
        };
        assert_eq!(std::fs::metadata(&path).unwrap().len(), 10_232_271);
        let mut backend = LibEphemerisBackend::with_leb_file(path).unwrap();
        for (mode, epoch, offset) in [(0, 0.0, 0.0), (1, 0.0, 0.0), (255, 2451545.0, 23.5)] {
            let native = Session::from_context(
                backend
                    .ayanamsa_context(Some((mode, epoch, offset)))
                    .unwrap(),
            );
            let configuration = PositionConfiguration {
                flags: None,
                zodiac: None,
                perspective: None,
                sidereal: Some(SiderealSelection::Raw(mode, epoch, offset)),
                observer: None,
            };
            for tt in [false, true] {
                // Start with a flag accepted by the native public operation
                // that the adapter's former admission mask incorrectly refused.
                for flags in [4, 0, 2, 64, 66, 68, 258, 65538] {
                    let expected = native
                        .public_ayanamsha(2451545.0, flags, !tt, true)
                        .expect("native public extended ayanamsa");
                    let result =
                        backend.facade_ayanamsa_extended(2451545.0, flags, &configuration, tt);
                    assert!(
                        result.is_ok(),
                        "adapter must admit a native-supported request"
                    );
                    let actual = result.unwrap();
                    assert!(
                        actual.0 == expected.returned_flags
                            && actual.1.to_bits() == expected.value.to_bits(),
                        "native ayanamsa flags and degrees must pass through unchanged"
                    );
                    assert!(
                        backend.raw_sidereal.is_none(),
                        "scoped mode must be restored"
                    );
                }
                let expected = native
                    .public_ayanamsha(2451545.0, 0, !tt, false)
                    .expect("native public mean ayanamsa");
                let actual = backend
                    .facade_ayanamsa_mean(2451545.0, &configuration, tt)
                    .expect("adapter public mean ayanamsa");
                assert!(
                    actual.to_bits() == expected.value.to_bits(),
                    "native mean ayanamsa degrees must pass through unchanged"
                );
                assert!(
                    backend.raw_sidereal.is_none(),
                    "scoped mode must be restored"
                );
            }
        }
    }
}

#[cfg(test)]
mod observer_admission_tests {
    use super::LibEphemerisBackend;
    use libephemeris_core::context::Observer;
    use libephemeris_core::errors::Error;

    #[test]
    fn raw_observer_admission_preserves_native_domain_value_and_message() {
        for site in [
            (-180.0, -90.0, 0.0),
            (360.0, 90.0, -0.0),
            (12.5, 41.9, 100.0),
        ] {
            Observer::new(site.0, site.1, site.2).unwrap();
            let actual = LibEphemerisBackend::validate_observer(site).unwrap();
            assert!(
                actual.0.to_bits() == site.0.to_bits()
                    && actual.1.to_bits() == site.1.to_bits()
                    && actual.2.to_bits() == site.2.to_bits(),
                "valid observer words changed at admission"
            );
        }
        for site in [(361.0, 91.0, 0.0), (361.0, 0.0, 0.0), (0.0, 0.0, f64::NAN)] {
            let expected = Observer::new(site.0, site.1, site.2).unwrap_err();
            let actual = LibEphemerisBackend::validate_observer(site).unwrap_err();
            assert_eq!(actual.message, expected.to_string());
            let Error::InvalidObserver { field, value } = expected else {
                panic!("native observer must identify its rejected coordinate");
            };
            let coordinate = match field {
                "lat_deg" => "latitude",
                "lon_deg" => "longitude",
                "height_m" => "height_m",
                _ => panic!("unknown native coordinate"),
            };
            assert_eq!(actual.coordinate, coordinate);
            assert!(
                actual.value.to_bits() == value.to_bits(),
                "native f64 error value changed"
            );
        }
    }
}
