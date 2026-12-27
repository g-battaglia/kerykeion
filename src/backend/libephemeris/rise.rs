//! Rise, set, transit and twilight requests through the primary Session.
//!
//! The SDK owns the event clock, frames, refraction, disc and solver policy.
//! Rise/set uses the existing 1013.25 mbar / 15 C atmosphere; twilight and
//! transit retain their explicit zero atmosphere inputs. Actual optional times
//! remain absent for no-event verdicts. Raw ten-slot public results preserve
//! complete native words or the protocol's reserved zero padding.

use crate::backend::session::RawRiseTransitQuery;
use libephemeris_core::constants::{
    BIT_ASTRO_TWILIGHT, BIT_CIVIL_TWILIGHT, BIT_NAUTIC_TWILIGHT, CALC_MTRANSIT, CALC_RISE,
    CALC_SET, FLG_SWIEPH, SUN,
};

use crate::backend::{EngineId, RiseSetEvents, RiseSetService, TwilightKind, TwilightService};
use crate::configuration::settings::BodyId;
use crate::foundation::error::{KerykeionError, Result};
use crate::foundation::points::AstrologicalPoint;

use crate::backend::libephemeris::mapping::diagnostic_body;

use super::{LibEphemerisBackend, map_body, map_leb_error, unknown_body};

/// Standard atmosphere for rise/set: 1013.25 hPa, 15 °C.
///
/// Same pair the source factory passes to the backend's `rise_trans`
/// call for the apparent-upper-limb search. Twilight and transit paths
/// pass `0.0`/`0.0` instead (geometric centre / pure hour angle).
const STANDARD_PRESSURE_HPA: f64 = 1013.25;
/// Standard temperature for rise/set, in degrees Celsius (see above).
const STANDARD_TEMPERATURE_C: f64 = 15.0;

/// Map a neutral body id or refuse it before any engine call.
///
/// Unknown ids surface as `UnsupportedCapability` (the factory's
/// explicit degrade-to-absent arm), never as an engine failure.
fn leb_body(point: AstrologicalPoint, julian_day: f64, id: i32) -> Result<i32> {
    map_body(id).ok_or_else(|| unknown_body(point, julian_day, id))
}

impl LibEphemerisBackend {
    /// Search a raw rise, set or meridian transit after a UT1 seed.
    ///
    /// The body or explicit star, event mask and position flags pass unchanged
    /// to the common primary API. `geopos` is east/north degrees and metres;
    /// pressure is mbar and temperature Celsius. Native zero defaults remain.
    ///
    /// # Returns
    ///
    /// Actual native status and the existing public ten-word time protocol.
    /// All supplied SDK words are retained; unprovided reserved slots are zero.
    /// An absent event keeps its native status and absence, never a guessed time.
    ///
    /// # Errors
    ///
    /// Native site, name, date, flag, coverage and search failures propagate.
    /// The SDK owns the entire numerical event pipeline.
    pub fn rise_trans_raw(&self, query: RawRiseTransitQuery<'_>) -> Result<(i32, [f64; 10])> {
        let RawRiseTransitQuery {
            julian_day,
            body,
            star_name,
            rsmi,
            geopos,
            pressure,
            temperature,
            flags,
        } = query;
        let target = match star_name {
            Some(name) => libephemeris_core::api::Target::Star(name.to_owned()),
            None => libephemeris_core::api::Target::Body(body),
        };
        crate::backend::libephemeris::primary_session(self.context_for(None)?)?
            .rise_trans(
                julian_day,
                &target,
                rsmi,
                geopos,
                pressure,
                temperature,
                flags,
            )
            .map(|result| {
                (
                    result.status,
                    crate::backend::libephemeris::mapping::rise_times(result.times),
                )
            })
            .map_err(|error| map_leb_error("rise/set", julian_day, error))
    }

    /// Read the actual optional event time from a primary result.
    ///
    /// Use a tropical context, explicit east/north degree site at zero height,
    /// and the caller's event/atmosphere inputs. No consumer search or status
    /// reinterpretation runs; SDK failures retain the public rise/set label.
    fn horizon_event(
        &self,
        julian_day: f64,
        native_body: i32,
        geopos: [f64; 3],
        rsmi: i32,
        atmosphere: (f64, f64),
    ) -> Result<Option<f64>> {
        let context = self.context_for(None)?;
        libephemeris_core::events::validate_geopos(geopos[0], geopos[1], geopos[2])
            .map_err(|error| map_leb_error("rise/set", julian_day, error))?;
        crate::backend::libephemeris::primary_session(context)?
            .rise_trans(
                julian_day,
                &libephemeris_core::api::Target::Body(native_body),
                rsmi,
                geopos,
                atmosphere.0,
                atmosphere.1,
                FLG_SWIEPH,
            )
            .map(|result| result.time)
            .map_err(|error| map_leb_error("rise/set", julian_day, error))
    }
}

impl RiseSetService for LibEphemerisBackend {
    fn engine(&self) -> EngineId {
        EngineId::LibEphemeris
    }

    /// Next rise and set of `body` after `julian_day` (UT), or `None`
    /// per absent event.
    ///
    /// Apparent upper limb on the horizon under a standard atmosphere
    /// (1013.25 hPa, 15 °C), like the source factory call: the sealed
    /// default disc point with refraction on. Circumpolar geometry
    /// degrades to `None` — a missing event is normal, never an error
    /// for the factory. Genuine failures propagate so the factory
    /// degrades them to absent fields per the source contract.
    fn rise_set(
        &self,
        julian_day: f64,
        body: BodyId,
        latitude: f64,
        longitude: f64,
    ) -> Result<RiseSetEvents> {
        Ok(RiseSetEvents {
            rise_jd: self.next_rise(julian_day, body, latitude, longitude)?,
            set_jd: self.next_set(julian_day, body, latitude, longitude)?,
        })
    }

    /// Rise and set are independent native searches. An event that is not used
    /// may be left out only where its search cannot fail.
    fn allows_single_events(&self, searched: [f64; 2]) -> bool {
        /// Positions read by the searches of an ordinary day.
        const SEARCH_READS: usize = 64;
        super::continuous_motion::prove(self, searched, SEARCH_READS).is_some()
    }

    fn next_rise(
        &self,
        julian_day: f64,
        body: BodyId,
        latitude: f64,
        longitude: f64,
    ) -> Result<Option<f64>> {
        let native = leb_body(diagnostic_body(body), julian_day, body.raw())?;
        self.horizon_event(
            julian_day,
            native,
            [longitude, latitude, 0.0],
            CALC_RISE,
            (STANDARD_PRESSURE_HPA, STANDARD_TEMPERATURE_C),
        )
    }

    fn next_set(
        &self,
        julian_day: f64,
        body: BodyId,
        latitude: f64,
        longitude: f64,
    ) -> Result<Option<f64>> {
        let native = leb_body(diagnostic_body(body), julian_day, body.raw())?;
        self.horizon_event(
            julian_day,
            native,
            [longitude, latitude, 0.0],
            CALC_SET,
            (STANDARD_PRESSURE_HPA, STANDARD_TEMPERATURE_C),
        )
    }

    /// Next upper-meridian transit (culmination) of `body` after
    /// `julian_day` (UT).
    ///
    /// Pure hour-angle search with no horizon, disc or refraction (the
    /// pressure/temperature arguments are `0.0`/`0.0`, like the source
    /// zeros on this path). The sealed core always converges to an
    /// instant here, so a successful search is `Some`; only a genuine
    /// failure propagates. The transit exists on days when rise and set
    /// do not — the body still culminates during polar night — so the
    /// caller must not gate it on them.
    fn meridian_transit(
        &self,
        julian_day: f64,
        body: BodyId,
        latitude: f64,
        longitude: f64,
    ) -> Result<Option<f64>> {
        let native = leb_body(diagnostic_body(body), julian_day, body.raw())?;
        crate::backend::libephemeris::primary_session(self.context_for(None)?)?
            .rise_trans(
                julian_day,
                &libephemeris_core::api::Target::Body(native),
                CALC_MTRANSIT,
                [longitude, latitude, 0.0],
                0.0,
                0.0,
                FLG_SWIEPH,
            )
            .map(|result| result.time)
            .map_err(|error| map_leb_error("meridian transit", julian_day, error))
    }
}

impl TwilightService for LibEphemerisBackend {
    fn engine(&self) -> EngineId {
        EngineId::LibEphemeris
    }

    /// Next Sun crossing of the twilight depression angle after
    /// `julian_day` (UT).
    ///
    /// Geometric centre at the fixed depression (civil 6°, nautical
    /// 12°, astronomical 18° below the horizon) with no refraction and
    /// no disc (`atpress = 0.0` / `attemp = 0.0`, like the source
    /// twilight helper). A missing twilight at this depression is
    /// normal (`None`); only genuine search failures propagate.
    fn twilight_crossing(
        &self,
        julian_day: f64,
        kind: TwilightKind,
        rising: bool,
        latitude: f64,
        longitude: f64,
    ) -> Result<Option<f64>> {
        let depression_bit = match kind {
            TwilightKind::Civil => BIT_CIVIL_TWILIGHT,
            TwilightKind::Nautical => BIT_NAUTIC_TWILIGHT,
            TwilightKind::Astronomical => BIT_ASTRO_TWILIGHT,
        };
        let direction = if rising { CALC_RISE } else { CALC_SET };
        self.horizon_event(
            julian_day,
            SUN,
            [longitude, latitude, 0.0],
            direction | depression_bit,
            (0.0, 0.0),
        )
        .map_err(|e| match e {
            // Keep the operation label twilight-specific: the shared
            // helper reports the generic horizon-event name.
            KerykeionError::BackendFailure(detail) => {
                KerykeionError::BackendFailure(detail.replacen("rise/set", "twilight crossing", 1))
            }
            KerykeionError::UnsupportedCapability { operation, reason } => {
                KerykeionError::UnsupportedCapability {
                    operation: operation.replacen("rise/set", "twilight crossing", 1),
                    reason,
                }
            }
            other => other,
        })
    }
}

#[cfg(test)]
mod raw_transit_tests {
    use super::*;
    use libephemeris_core::{constants::*, native::Session, time::Calendar};

    #[test]
    fn raw_horizon_crossings_match_native_words_and_failure_order() {
        use libephemeris_core::api::{RiseTransitTimes, Target};
        use libephemeris_core::errors::Error as NativeError;
        use std::error::Error;

        let Some(path) = crate::backend::libephemeris::external_test_data::base_core() else {
            return;
        };
        assert_eq!(std::fs::metadata(&path).unwrap().len(), 10_232_271);
        let backend = LibEphemerisBackend::with_leb_file(path).expect("admitted core image");
        let native = backend
            .context_for(None)
            .unwrap()
            .primary_session_builder()
            .build()
            .unwrap();
        let jd = libephemeris_core::time::julday(2026, 6, 15, 0.0, Calendar::Gregorian).unwrap();
        let site = [-0.1278, 51.5074, 30.0];
        let polar = [0.0, 85.0, 0.0];
        let [pressure, temperature] = [STANDARD_PRESSURE_HPA, STANDARD_TEMPERATURE_C];

        for (star, site, event, expected_status) in [
            (None, site, CALC_RISE, 0),
            (None, site, CALC_SET, 0),
            (Some("Sirius"), site, CALC_RISE, 0),
            (Some("Sirius"), site, CALC_SET, 0),
            (None, polar, CALC_RISE, -2),
            (None, polar, CALC_SET, -2),
        ] {
            let target = match star {
                Some(name) => Target::Star(name.to_owned()),
                None => Target::Body(SUN),
            };
            let expected = native
                .rise_trans(jd, &target, event, site, pressure, temperature, FLG_SWIEPH)
                .unwrap();
            let RiseTransitTimes::Ten(times) = expected.times else {
                panic!("LibEphemeris supplies ten raw event words");
            };
            let (status, values) = backend
                .rise_trans_raw(RawRiseTransitQuery {
                    julian_day: jd,
                    body: SUN,
                    star_name: star,
                    rsmi: event,
                    geopos: site,
                    pressure,
                    temperature,
                    flags: FLG_SWIEPH,
                })
                .unwrap();
            assert_eq!(expected.status, expected_status);
            assert_eq!(status, expected.status);
            assert_eq!(values.map(f64::to_bits), times.map(f64::to_bits));
        }

        let unknown = "UnlistedKerykeionContractStar";
        let target = Target::Star(unknown.to_owned());
        let invalid_site = [site[0], f64::NAN, site[2]];
        let expected = native
            .rise_trans(
                jd,
                &target,
                CALC_RISE,
                site,
                pressure,
                temperature,
                FLG_SWIEPH,
            )
            .unwrap_err();
        let cause = expected
            .source()
            .and_then(|cause| cause.downcast_ref::<NativeError>())
            .unwrap();
        assert!(matches!(cause, NativeError::StarNotFound { .. }));
        let detail = format!("libephemeris backend: rise/set failed (jd={jd}): {cause:?}");
        assert!(matches!(
            backend.rise_trans_raw(RawRiseTransitQuery { julian_day: jd, body: SUN, star_name: Some(unknown), rsmi: CALC_RISE, geopos: site, pressure, temperature, flags: FLG_SWIEPH }),
            Err(KerykeionError::BackendFailure(message)) if message == detail
        ));

        let target = Target::Body(SUN);
        let expected = native
            .rise_trans(
                jd,
                &target,
                CALC_RISE,
                invalid_site,
                pressure,
                temperature,
                FLG_SWIEPH,
            )
            .unwrap_err();
        let cause = expected
            .source()
            .and_then(|cause| cause.downcast_ref::<NativeError>())
            .unwrap();
        assert!(matches!(cause, NativeError::NonFiniteArgument { .. }));
        let detail = format!("libephemeris backend: rise/set failed (jd={jd}): {cause:?}");
        assert!(matches!(
            backend.rise_trans_raw(RawRiseTransitQuery { julian_day: jd, body: SUN, star_name: None, rsmi: CALC_RISE, geopos: invalid_site, pressure, temperature, flags: FLG_SWIEPH }),
            Err(KerykeionError::InvalidConfiguration(message)) if message == detail
        ));
    }

    #[test]
    fn raw_meridian_events_match_the_same_native_session() {
        let Some(path) = crate::backend::libephemeris::external_test_data::base_core() else {
            return;
        };
        assert_eq!(std::fs::metadata(&path).unwrap().len(), 10_232_271);
        let backend = LibEphemerisBackend::with_leb_file(path).expect("admitted core image");
        let session = Session::from_context(backend.context_for(None).unwrap());
        let site = [-0.1278, 51.5074, 0.0];
        for (year, month, day) in [(1990, 7, 15), (2026, 6, 15)] {
            let jd = libephemeris_core::time::julday(year, month, day, 0.0, Calendar::Gregorian)
                .unwrap();
            for mask in [CALC_MTRANSIT, CALC_ITRANSIT] {
                for flags in [FLG_SWIEPH, FLG_SWIEPH | FLG_SPEED] {
                    for star in [None, Some("Sirius")] {
                        let expected = match star {
                            Some(name) => {
                                session.star_rise_trans(name, jd, mask, site, 0.0, 0.0, flags)
                            }
                            None => session.rise_trans(jd, SUN, mask, site, 0.0, 0.0, flags),
                        }
                        .expect("native meridian event");
                        let actual = backend
                            .rise_trans_raw(RawRiseTransitQuery {
                                julian_day: jd,
                                body: SUN,
                                star_name: star,
                                rsmi: mask,
                                geopos: site,
                                pressure: 0.0,
                                temperature: 0.0,
                                flags,
                            })
                            .expect("adapter meridian event");
                        assert_eq!(actual.0, expected.0, "native event status");
                        assert!(
                            actual
                                .1
                                .iter()
                                .zip(expected.1)
                                .all(|(actual, expected)| actual.to_bits() == expected.to_bits()),
                            "all ten native event fields must be forwarded unchanged"
                        );
                    }
                }
            }
        }
    }
}
