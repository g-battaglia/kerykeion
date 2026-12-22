//! Raw node/apse transport through the configured native Session owner.

use super::{LibEphemerisBackend, PositionBodyError, map_leb_error};
use crate::backend::SiderealModeWithParams;
use crate::foundation::error::{KerykeionError, Result};
use libephemeris_core::constants::{FLG_BARYCTR, FLG_HELCTR, FLG_TOPOCTR};
use libephemeris_core::errors::Error as LebError;
use libephemeris_core::positions::PositionResult;

/// Typed orbital-object failures separate from required native calculation errors.
///
/// Native entry/detail remain owned for the public source protocol; no
/// human-readable error is classified or orbital output synthesized.
#[derive(Debug)]
pub enum RawNodesError {
    /// Native orbital kernel does not implement the requested object.
    Object {
        /// Actual native operation name.
        entry: &'static str,
        /// Actual native object diagnostic.
        detail: String,
    },
    /// The provider could not resolve the target or access its required source.
    Body(PositionBodyError),
    /// Native configuration, clock, channel, frame or other calculation error.
    Calculation(KerykeionError),
}

/// Preserve a failure that occurred before the orbital kernel returned a result.
impl From<KerykeionError> for RawNodesError {
    /// Keep the original domain error intact.
    fn from(error: KerykeionError) -> Self {
        Self::Calculation(error)
    }
}

/// Complete orbital request for one native session read.
struct NodeApsisQuery {
    /// Julian day on the scale selected by `tt_input`.
    julian_day: f64,
    /// Native target identifier.
    body: i32,
    /// Model, center and focal selectors, passed unchanged.
    method: i32,
    /// Raw position and output flags.
    flags: i32,
    /// Optional per-call sidereal frame.
    mode: Option<SiderealModeWithParams>,
    /// East longitude and north latitude in degrees, altitude in metres.
    topo: Option<(f64, f64, f64)>,
    /// Select TT rather than UT1 without converting the epoch.
    tt_input: bool,
}

impl LibEphemerisBackend {
    /// Read ascending/descending node and peri/apoapsis as four native six-word arrays.
    ///
    /// Pass UT1 Julian Day, raw body ID, integer method before flags to the
    /// configured native Session. It owns observation-clock conversion, lunar
    /// providers, central and speed-side epochs, sidereal/observer projection
    /// and output shaping. The effective observer is east/north degrees and
    /// metres; an owner-local site overrides the per-call site. Heliocentric
    /// and barycentric flags leave the observer unused by this operation.
    /// Each row contains angular degrees and distance AU, with degrees/day and
    /// AU/day rates; EQUATORIAL, RADIANS and XYZ retain their native meanings.
    /// Native zeros/NaNs and date/body/data/frame errors pass through unchanged.
    /// No alternate source, hand-built rotation or adapter rate stencil is
    /// used. This interface does not establish full numerical acceptance.
    pub fn nod_aps_ut_raw(
        &self,
        julian_day: f64,
        body: i32,
        method: i32,
        flags: i32,
        mode: Option<SiderealModeWithParams>,
        topo: Option<(f64, f64, f64)>,
    ) -> Result<[PositionResult; 4]> {
        self.nod_aps_ut_observed(julian_day, body, method, flags, mode, topo)
            .map_err(|error| match error {
                RawNodesError::Object { entry, detail } => map_leb_error(
                    "raw UT nodes/apsides",
                    julian_day,
                    LebError::InvalidOrbitalObject { entry, detail },
                ),
                RawNodesError::Body(error) => error.into_domain(),
                RawNodesError::Calculation(error) => error,
            })
    }

    /// Retain the provider's typed UT1 refusal until the caller chooses its error boundary.
    pub(super) fn nod_aps_ut_observed(
        &self,
        julian_day: f64,
        body: i32,
        method: i32,
        flags: i32,
        mode: Option<SiderealModeWithParams>,
        topo: Option<(f64, f64, f64)>,
    ) -> std::result::Result<[PositionResult; 4], RawNodesError> {
        self.nod_aps_raw(NodeApsisQuery {
            julian_day,
            body,
            method,
            flags,
            mode,
            topo,
            tt_input: false,
        })
    }

    /// Read four complete node/apse arrays at a Terrestrial Time Julian Day.
    ///
    /// Pass TT directly to the configured native Session without a UT getter
    /// or adapter timescale conversion. Method, center, raw sidereal bits and
    /// the effective geographic site retain their native semantics. Row order,
    /// units and representations match [`Self::nod_aps_ut_raw`]; all six words,
    /// including native zeros/NaNs and rates, are returned without projection.
    /// Invalid orbital objects retain their typed native entry/detail; other
    /// date, observer, mode, channel and calculation failures remain errors.
    /// No fallback or separate node/apse implementation is used.
    pub fn nod_aps_tt_raw(
        &self,
        julian_day: f64,
        body: i32,
        method: i32,
        flags: i32,
        mode: Option<SiderealModeWithParams>,
        topo: Option<(f64, f64, f64)>,
    ) -> std::result::Result<[PositionResult; 4], RawNodesError> {
        self.nod_aps_raw(NodeApsisQuery {
            julian_day,
            body,
            method,
            flags,
            mode,
            topo,
            tt_input: true,
        })
    }

    /// Bind per-call configuration and select the native UT or TT entry point.
    ///
    /// Reuse the backend's lifecycle, named/raw sidereal precedence and site
    /// admission. Only geographic flags consume the effective site; the
    /// configured Session owns clocks, orbital admission, provider acquisition,
    /// frame/rate stencils and all four six-word outputs. Convert only the
    /// existing asteroid offset and error carrier; preserve native object
    /// diagnostics without classifying text. Configuration and native failures
    /// propagate without another engine or geometry fallback.
    fn nod_aps_raw(
        &self,
        query: NodeApsisQuery,
    ) -> std::result::Result<[PositionResult; 4], RawNodesError> {
        let NodeApsisQuery {
            julian_day,
            body,
            method,
            flags,
            mode,
            topo,
            tt_input,
        } = query;
        let needs_observer = flags & FLG_TOPOCTR != 0 && flags & (FLG_HELCTR | FLG_BARYCTR) == 0;
        let read = |session: &libephemeris_core::api::Session| {
            if tt_input {
                session.nod_aps(julian_day, body, method, flags)
            } else {
                session.nod_aps_ut(julian_day, body, method, flags)
            }
        };
        let points = if mode.is_none() && !needs_observer {
            // Use the same owner frame as the typed events and position reads.
            self.with_event_session(|session| Ok(read(session)))?
        } else {
            let sidereal = mode
                .map(|mode| {
                    Self::sidereal_selection(
                        crate::foundation::enums::ZodiacType::Sidereal,
                        Some(mode.mode),
                        mode.custom_t0,
                        mode.custom_ayan_t0,
                    )
                })
                .transpose()?
                .flatten();
            let mut ctx = self.context_for(sidereal)?;
            if needs_observer {
                if let Some(observer) = Self::topo_observer(self.effective_topo(topo))? {
                    ctx.set_observer(observer);
                } else {
                    ctx.clear_observer();
                }
            }
            read(&crate::backend::libephemeris::primary_session(ctx)?)
        };
        points
            .map(crate::backend::libephemeris::mapping::nodes_and_apsides)
            .map_err(|error| {
                let operation = if tt_input {
                    "raw TT nodes/apsides"
                } else {
                    "raw UT nodes/apsides"
                };
                if let Some(LebError::InvalidOrbitalObject { entry, detail }) =
                    super::mapping::native_cause(&error).map(LebError::primary_error)
                {
                    return RawNodesError::Object {
                        entry,
                        detail: detail.clone(),
                    };
                }
                if let Some(body) = PositionBodyError::from_error(operation, julian_day, &error) {
                    return RawNodesError::Body(body);
                }
                RawNodesError::Calculation(map_leb_error(operation, julian_day, error))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use libephemeris_core::constants::{
        FLG_SIDEREAL, FLG_SPEED, FLG_SWIEPH, FLG_TOPOCTR, SIDBIT_ECL_T0, SIDM_J2000, SIDM_LAHIRI,
    };
    use libephemeris_core::native::Session;

    fn assert_native_words(
        actual: [PositionResult; 4],
        expected: libephemeris_core::native::NodesApsides,
    ) {
        let expected = [
            expected.ascending,
            expected.descending,
            expected.perihelion,
            expected.aphelion,
        ];
        for point in 0..4 {
            for word in 0..6 {
                assert!(
                    actual[point][word].to_bits() == expected[point][word].to_bits(),
                    "native Session transport differs at point {point}, word {word}"
                );
            }
        }
    }

    #[test]
    fn raw_nodes_session_keeps_observer_and_ut_tt_entry_points() {
        let mut backend = LibEphemerisBackend::with_default_leb_file().unwrap();
        let site = (12.5, 41.9, 100.0);
        let mut context = backend.context_for(None).unwrap();
        context.set_observer(
            LibEphemerisBackend::topo_observer(Some(site))
                .unwrap()
                .unwrap(),
        );
        let native = Session::from_context(context);
        let flags = FLG_SWIEPH | FLG_SPEED | FLG_TOPOCTR;
        let expected_tt = native.nod_aps(2451545.0, 4, 1, flags).unwrap();
        let expected_ut = native.nod_aps_ut(2451545.0, 4, 1, flags).unwrap();
        assert_native_words(
            backend
                .nod_aps_tt_raw(2451545.0, 4, 1, flags, None, Some(site))
                .unwrap(),
            expected_tt,
        );
        assert_native_words(
            backend
                .nod_aps_ut_raw(2451545.0, 4, 1, flags, None, Some(site))
                .unwrap(),
            expected_ut.clone(),
        );
        backend.set_topo(site.0, site.1, site.2);
        assert_native_words(
            backend
                .nod_aps_ut_raw(2451545.0, 4, 1, flags, None, Some((0.0, 0.0, 0.0)))
                .unwrap(),
            expected_ut.clone(),
        );
        backend.clear_topo();
        assert!(
            backend
                .nod_aps_ut_raw(2451545.0, 4, 1, flags, None, Some(site))
                .is_err()
        );
    }

    #[test]
    fn warm_nodes_match_all_native_words_and_trace_in_both_clocks() {
        use libephemeris_core::trace::capture_events;

        let backend = LibEphemerisBackend::with_default_leb_file().unwrap();
        let day = 2_451_545.0;
        let body = 4;
        let method = 1;
        let flags = FLG_SWIEPH | FLG_SPEED;
        backend.calc_ut_raw(day, body, flags).unwrap();
        let sdk = Session::from_context(backend.context_for(None).unwrap());
        let (expected_ut, expected_ut_events) =
            capture_events(|| sdk.nod_aps_ut(day, body, method, flags).unwrap());
        let (actual_ut, actual_ut_events) = capture_events(|| {
            backend
                .nod_aps_ut_raw(day, body, method, flags, None, None)
                .unwrap()
        });
        let (expected_tt, expected_tt_events) =
            capture_events(|| sdk.nod_aps(day, body, method, flags).unwrap());
        let (actual_tt, actual_tt_events) = capture_events(|| {
            backend
                .nod_aps_tt_raw(day, body, method, flags, None, None)
                .unwrap()
        });
        assert_native_words(actual_ut, expected_ut);
        assert_native_words(actual_tt, expected_tt);
        assert_eq!(actual_ut_events, expected_ut_events);
        assert_eq!(actual_tt_events, expected_tt_events);
    }

    #[test]
    fn raw_nodes_session_keeps_fixed_epoch_and_raw_sidereal_projection() {
        let mut backend = LibEphemerisBackend::with_default_leb_file().unwrap();
        let flags = FLG_SWIEPH | FLG_SPEED | FLG_SIDEREAL;
        for (body, mode) in [(4, SIDM_J2000), (1, SIDM_LAHIRI | SIDBIT_ECL_T0)] {
            backend.set_sid_mode(mode, 0.0, 0.0);
            let native = Session::from_context(backend.context_for(None).unwrap());
            assert_native_words(
                backend
                    .nod_aps_tt_raw(2451545.0, body, 1, flags, None, None)
                    .unwrap(),
                native.nod_aps(2451545.0, body, 1, flags).unwrap(),
            );
            assert_native_words(
                backend
                    .nod_aps_ut_raw(2451545.0, body, 1, flags, None, None)
                    .unwrap(),
                native.nod_aps_ut(2451545.0, body, 1, flags).unwrap(),
            );
        }
    }
}
