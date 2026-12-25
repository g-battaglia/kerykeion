//! Raw calculation transport through the common immutable primary API.
use super::{
    ContextAdmissionError, EphemerisContext, KerykeionError, LebCalculationMode, LebError,
    LibEphemerisBackend, Result, map_leb_error,
};

/// Actual native position-format masks, requiring no date, owner or data.
///
/// XYZ selects Cartesian AU and RADIANS angular radians where the requested
/// operation serves them. Dimensionless metadata is not a support guarantee;
/// reading these constants cannot fail or acquire a calculation context.
pub const POSITION_FORMAT_METADATA: [(&str, i32); 2] = [
    ("FLG_XYZ", libephemeris_core::constants::FLG_XYZ),
    ("FLG_RADIANS", libephemeris_core::constants::FLG_RADIANS),
];

/// Typed direct-position admission failures, distinct from calculation errors.
///
/// Native observer and curated-body verdicts retain their identity for the
/// public error protocol; no human-readable error text is classified.
#[derive(Debug)]
pub enum RawPositionError {
    /// TOP requires an observer absent from this owned native context.
    MissingObserver,
    /// A numbered asteroid has no entry in the actual native curated table.
    UncuratedAsteroid(i32),
    /// Native diagnostic for an unavailable or invalid configured LEB image.
    LebDataUnavailable(String),
    /// SDK public error with its original message and retained Rust failure.
    Public {
        /// Native display message.
        message: String,
        /// Original domain failure.
        cause: KerykeionError,
    },
    /// The SDK reported a position outside its ephemeris window.
    Range(Box<super::EphemerisRange>),
    /// The position service rejected the body or lacks its satellite source.
    Body(super::PositionBodyError),
    /// Native clock, data, frame or other required calculation failure.
    Calculation(KerykeionError),
}

/// Return the SDK diagnostic for an uncurated asteroid missing from a TT position image.
///
/// The raw Rust API keeps the numeric `UncuratedAsteroid` verdict. Its LEB
/// position message differs from the unknown-body diagnostic for phenomena.
pub fn missing_position_body_message(body_id: i32) -> String {
    LebError::LebBodyNotFound { body_id }.to_string()
}

/// Original name for errors from the UT1 position facade.
pub use FacadePositionError as FacadeUtError;

/// Failure from a configured position or its dependent solar clock.
#[derive(Debug)]
pub enum FacadePositionError {
    /// The SDK reported a position outside its ephemeris window.
    Range(Box<super::EphemerisRange>),
    /// Native diagnostic for an unavailable or invalid configured LEB image.
    LebDataUnavailable(String),
    /// Strict precision requires a usable SPK for this body and date.
    SpkRequired {
        /// Native display message, including coverage detail when available.
        message: String,
        /// Native body identifier.
        body: i32,
        /// Original failure for Rust callers.
        cause: KerykeionError,
    },
    /// Native observer absence and its original display message and advice.
    MissingObserver {
        /// The SDK's error message.
        message: String,
        /// The SDK's observer setup advice.
        suggestion: &'static str,
        /// Original adapter failure for Rust callers of the raw operation.
        cause: KerykeionError,
    },
    /// The position service rejected the body or lacks its satellite source.
    Body(super::PositionBodyError),
    /// Existing acquisition or calculation failure.
    Calculation(KerykeionError),
}

/// Configuration and setup errors have no position window to report.
impl From<KerykeionError> for FacadePositionError {
    fn from(error: KerykeionError) -> Self {
        Self::Calculation(error)
    }
}

impl FacadePositionError {
    /// Retain the producer's body verdict only for direct position requests.
    pub(super) fn position<E: std::error::Error + 'static>(
        operation: &'static str,
        day: f64,
        error: E,
    ) -> Self {
        match super::PositionBodyError::from_error(operation, day, &error) {
            Some(body) => Self::Body(body),
            None => Self::calculation(operation, day, error),
        }
    }

    /// Preserve the producer's range verdict before mapping a general failure.
    pub(super) fn calculation<E: std::error::Error + 'static>(
        operation: &'static str,
        day: f64,
        error: E,
    ) -> Self {
        match super::EphemerisRange::from_error(operation, day, &error) {
            Some(range) => Self::Range(range),
            None => Self::Calculation(map_leb_error(operation, day, error)),
        }
    }

    /// Return the original error for operations that expose Core diagnostics.
    pub(super) fn into_domain(self) -> KerykeionError {
        match self {
            Self::Range(range) => range.into_domain(),
            Self::Body(body) => body.into_domain(),
            Self::LebDataUnavailable(message) => KerykeionError::BackendFailure(message),
            Self::Calculation(error)
            | Self::MissingObserver { cause: error, .. }
            | Self::SpkRequired { cause: error, .. } => error,
        }
    }
}

#[derive(PartialEq, Eq)]
pub(super) struct RawPositionFrameKey {
    sidereal: Option<(i32, u64, u64)>,
    observer: Option<Option<[u64; 3]>>,
}

impl RawPositionFrameKey {
    pub(super) fn new(backend: &LibEphemerisBackend, sidereal: Option<(i32, f64, f64)>) -> Self {
        Self {
            sidereal: backend
                .raw_sidereal
                .or(sidereal)
                .map(|(mode, epoch, offset)| (mode, epoch.to_bits(), offset.to_bits())),
            observer: backend
                .raw_topo
                .map(|site| site.map(|(lon, lat, alt)| [lon, lat, alt].map(f64::to_bits))),
        }
    }
}

pub(super) struct PreparedRawPositions {
    frame: RawPositionFrameKey,
    session: std::sync::Arc<libephemeris_core::api::Session>,
    /// Whether the immutable prepared frame would change on a native reset.
    pub(super) needs_reset: bool,
}

impl LibEphemerisBackend {
    /// Reuse the SDK session for one sealed LEB frame. Configuration edits
    /// keep the images but retire the cached frame when its raw words change.
    pub(super) fn retained_position_session(
        &self,
        sidereal: Option<(i32, f64, f64)>,
    ) -> Option<
        std::result::Result<std::sync::Arc<libephemeris_core::api::Session>, ContextAdmissionError>,
    > {
        if self.lifecycle.requested_mode() != LebCalculationMode::Leb {
            return None;
        }
        let frame = RawPositionFrameKey::new(self, sidereal);
        Some(self.with_leb_preparation(|prepared| {
            if let Some(cached) = &prepared.raw_positions
                && cached.frame == frame
            {
                return Ok(std::sync::Arc::clone(&cached.session));
            }
            let context = self.configure_context(prepared.context.clone(), sidereal)?;
            // Match the SDK Runtime's reset rule for an already neutral frame.
            let needs_reset = frame.sidereal.is_some()
                || frame.observer.is_some()
                || context.observer().is_some()
                || !matches!(
                    context.sidereal(),
                    libephemeris_core::context::SiderealConfig::Tropical
                )
                || !context.angles_cache().is_empty();
            let session =
                std::sync::Arc::new(crate::backend::libephemeris::primary_session(context)?);
            prepared.raw_positions = Some(PreparedRawPositions {
                frame,
                session: std::sync::Arc::clone(&session),
                needs_reset,
            });
            Ok(session)
        }))
    }

    /// Borrow an already prepared sealed frame. An equatorial lookup uses the
    /// ordinary session path when preparation is absent or uses another frame.
    pub(super) fn matching_position_session(
        &self,
    ) -> Option<std::sync::Arc<libephemeris_core::api::Session>> {
        if self.lifecycle.requested_mode() != LebCalculationMode::Leb || !self.is_serving() {
            return None;
        }
        let frame = RawPositionFrameKey::new(self, None);
        let prepared = self
            .leb_context
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let cached = prepared.as_ref()?.raw_positions.as_ref()?;
        (cached.frame == frame).then(|| std::sync::Arc::clone(&cached.session))
    }

    /// Snapshot the late SDK opener with the same path generation as the
    /// calculation context. Explicit main registrations keep their existing
    /// native route. The SDK decides whether the request needs an image.
    fn raw_position_resources(
        &self,
        body: i32,
    ) -> std::result::Result<
        (
            EphemerisContext,
            Option<libephemeris_core::native::MainImageLifecycle>,
        ),
        ContextAdmissionError,
    > {
        use libephemeris_core::constants::{EARTH, PLUTO, SUN};
        // The native overload takes explicit acquisition policy. Keep the
        // ordinary primary entry for minor bodies and its implicit supplier.
        if !matches!(body, SUN..=PLUTO | EARTH)
            || self.runtime.is_none()
            || self.lifecycle.requested_mode() != LebCalculationMode::Skyfield
        {
            let context = self.raw_position_context_observed()?;
            return Ok(if self.lifecycle.uses_auto_position(body) {
                (context, None)
            } else {
                (self.non_planetary_context(context), None)
            });
        }
        let lifecycle = self
            .main_image
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let context = self.raw_position_context_observed()?;
        let registered_main = context
            .spk_registry()
            .registered_bodies()
            .iter()
            .any(|registration| registration.naif_id == 10);
        Ok((context, (!registered_main).then(|| lifecycle.clone())))
    }

    /// Configure only the admitted native ayanamsa context at its existing owner.
    ///
    /// Horizons snapshots its actual open native configuration before applying
    /// the same named/retained raw site and sidereal selection. Epochs are Julian
    /// days and offsets degrees; the public Session owns UT/TT clocks, USER bits,
    /// and any selected anchor acquisition. Other modes keep their existing
    /// context path. No generic service, alternate provider or image is admitted.
    /// Closed/busy/poisoned owners and configuration errors propagate before the
    /// scalar kernel. No lock is retained across its native execution.
    pub(crate) fn ayanamsa_context(
        &self,
        sidereal: Option<(i32, f64, f64)>,
    ) -> Result<EphemerisContext> {
        if self.lifecycle.requested_mode() == LebCalculationMode::Horizons {
            self.lifecycle.require_bound("Horizons ayanamsa context")?;
            self.configure_context(self.horizons_context_snapshot()?, sidereal)
        } else {
            self.context_for(sidereal)
        }
    }

    /// Read the configured primary mean TT ayanamsha in degrees.
    ///
    /// The producer owns clocks, model selection and errors. No consumer-side
    /// TT/UT round trip, anchor assembly or numerical correction is performed.
    pub fn retained_mean_tt(&self, day: f64) -> Result<f64> {
        crate::backend::libephemeris::primary_session(self.ayanamsa_context(None)?)?
            .get_ayanamsa(day)
            .map(|result| result.value)
            .map_err(|error| map_leb_error("retained mean TT ayanamsa", day, error))
    }

    /// Calculate six native position words and actual flags at UT1 Julian day.
    ///
    /// Body identifiers, flags, resources, observer and sidereal settings pass
    /// to the configured primary session unchanged. No fallback is introduced.
    pub fn calc_ut_raw(&self, day: f64, body: i32, flags: i32) -> Result<([f64; 6], i32)> {
        self.calc_ut_observed(day, body, flags)
            .map_err(FacadeUtError::into_domain)
    }

    pub(super) fn calc_ut_observed(
        &self,
        day: f64,
        body: i32,
        flags: i32,
    ) -> std::result::Result<([f64; 6], i32), FacadeUtError> {
        let setup = FacadeUtError::Calculation;
        let admission = |error| match error {
            ContextAdmissionError::LebDataUnavailable(message) => {
                FacadeUtError::LebDataUnavailable(message)
            }
            ContextAdmissionError::Calculation(error) => FacadeUtError::Calculation(error),
        };
        if let Some(session) = self.retained_position_session(None) {
            return session
                .map_err(admission)?
                .calc_ut(day, body, flags)
                .map(|position| (position.values, position.returned_flags))
                .map_err(|error| raw_ut_error(day, error));
        }
        let (context, main) = self.raw_position_resources(body).map_err(admission)?;
        if let Some(main) = main {
            return libephemeris_core::native::SessionBuilder::from_context(context)
                .build()
                .map_err(|error| setup(KerykeionError::InvalidConfiguration(error.to_string())))?
                .calc_ut_with_main_image(day, body, flags, &main)
                .map(|position| (position.values, position.returned_flags))
                .map_err(|error| raw_ut_error(day, error));
        }
        crate::backend::libephemeris::primary_session(context)
            .map_err(setup)?
            .calc_ut(day, body, flags)
            .map(|position| (position.values, position.returned_flags))
            .map_err(|error| raw_ut_error(day, error))
    }

    /// Calculate six native position words directly at a TT Julian day.
    ///
    /// Units follow the requested native flags. The genuine native cause keeps
    /// missing observer and uncurated-asteroid admission distinct from a failed
    /// calculation; no UT getter or reconstructed position intervenes.
    pub fn calc_tt_raw(
        &self,
        day: f64,
        body: i32,
        flags: i32,
    ) -> std::result::Result<([f64; 6], i32), RawPositionError> {
        let admission = |error| match error {
            ContextAdmissionError::LebDataUnavailable(message) => {
                RawPositionError::LebDataUnavailable(message)
            }
            ContextAdmissionError::Calculation(error) => RawPositionError::Calculation(error),
        };
        if let Some(session) = self.retained_position_session(None) {
            return session
                .map_err(admission)?
                .calc(day, body, flags)
                .map(|position| (position.values, position.returned_flags))
                .map_err(|error| raw_tt_error(day, error));
        }
        let (context, main) = self.raw_position_resources(body).map_err(admission)?;
        if let Some(main) = main {
            return libephemeris_core::native::SessionBuilder::from_context(context)
                .build()
                .map_err(|error| raw_tt_error(day, error))?
                .calc_with_main_image(day, body, flags, &main)
                .map(|position| (position.values, position.returned_flags))
                .map_err(|error| raw_tt_error(day, error));
        }
        let session = context
            .primary_session_builder()
            .build()
            .map_err(|error| raw_tt_error(day, error))?;
        session
            .calc(day, body, flags)
            .map(|position| (position.values, position.returned_flags))
            .map_err(|error| raw_tt_error(day, error))
    }
}

/// Distinguish observer and SPK admission from a failed UT position read.
fn raw_ut_error<E: std::error::Error + 'static>(day: f64, error: E) -> FacadeUtError {
    if let Some(
        cause
        @ (LebError::SpkRequired { body } | LebError::SpkRegisteredOutOfCoverage { body, .. }),
    ) = crate::backend::libephemeris::mapping::native_cause(&error)
    {
        return FacadeUtError::SpkRequired {
            message: cause.to_string(),
            body: *body,
            cause: map_leb_error("raw retained sidereal position", day, error),
        };
    }
    if let Some(
        cause @ LebError::ConfigurationMissing {
            missing_config: "observer_location",
            suggestion,
        },
    ) = crate::backend::libephemeris::mapping::native_cause(&error)
    {
        return FacadeUtError::MissingObserver {
            message: cause.to_string(),
            suggestion,
            cause: map_leb_error("raw retained sidereal position", day, error),
        };
    }
    FacadeUtError::position("raw retained sidereal position", day, error)
}

/// Classify the genuine native cause while retaining primary error ownership.
pub(super) fn raw_tt_error<E: std::error::Error + 'static>(day: f64, error: E) -> RawPositionError {
    if let Some(range) = super::EphemerisRange::from_error("raw TT position", day, &error) {
        return RawPositionError::Range(range);
    }
    match crate::backend::libephemeris::mapping::native_cause(&error) {
        Some(LebError::ConfigurationMissing {
            missing_config: "observer_location",
            ..
        }) => RawPositionError::MissingObserver,
        Some(LebError::LebBodyNotFound { body_id })
            if *body_id > libephemeris_core::constants::AST_OFFSET
                && *body_id < libephemeris_core::constants::FIXSTAR_OFFSET
                && libephemeris_core::minor_bodies::minor_body_elements(*body_id).is_none() =>
        {
            RawPositionError::UncuratedAsteroid(*body_id)
        }
        _ => match super::PositionBodyError::from_error("raw TT position", day, &error) {
            Some(body) => RawPositionError::Body(body),
            None => RawPositionError::Calculation(map_leb_error("raw TT position", day, error)),
        },
    }
}

#[cfg(test)]
mod raw_position_tests {
    use super::*;
    use libephemeris_core::api::{
        FLG_EQUATORIAL, FLG_SIDEREAL, FLG_SPEED, FLG_SWIEPH, FLG_TOPOCTR,
    };
    use libephemeris_core::{
        constants::{MOON, SUN},
        native::Session,
    };

    #[test]
    fn spk_refusal_projection_retains_native_detail_in_the_domain_cause() {
        let day = 2_460_310.5;
        for native in [
            LebError::SpkRequired { body: 15 },
            LebError::SpkRegisteredOutOfCoverage {
                body: 15,
                requested_jd: day,
            },
        ] {
            let expected = KerykeionError::BackendFailure(format!(
                "libephemeris backend: raw retained sidereal position failed (jd={day}): {native:?}"
            ));
            let expected_message = native.to_string();
            let FacadeUtError::SpkRequired {
                body,
                message,
                cause,
            } = raw_ut_error(day, native)
            else {
                panic!("expected the native SPK refusal");
            };
            assert_eq!(body, 15);
            assert_eq!(message, expected_message);
            assert_eq!(cause, expected);
        }
    }

    #[test]
    fn sealed_raw_ut_and_tt_reuse_sdk_session_until_reset() {
        let Some(path) = crate::backend::libephemeris::external_test_data::base_core() else {
            return;
        };
        let mut backend = LibEphemerisBackend::with_leb_file(path).expect("admitted core image");
        let capture = |backend: &LibEphemerisBackend| {
            backend
                .retained_position_session(None)
                .unwrap()
                .map_err(ContextAdmissionError::into_domain)
                .unwrap()
        };
        let first = capture(&backend);
        let direct =
            crate::backend::libephemeris::primary_session(backend.raw_position_context().unwrap())
                .unwrap();
        let flags = FLG_SWIEPH | FLG_SPEED;
        for day in [2_451_545.0, 2_451_545.0, 2_460_310.5] {
            for body in [SUN, MOON] {
                let ut = backend.calc_ut_raw(day, body, flags).unwrap();
                let tt = backend.calc_tt_raw(day, body, flags).unwrap();
                for ((words, flags), expected) in [
                    (ut, direct.calc_ut(day, body, flags).unwrap()),
                    (tt, direct.calc(day, body, flags).unwrap()),
                ] {
                    assert_eq!(words.map(f64::to_bits), expected.values.map(f64::to_bits));
                    assert_eq!(flags, expected.returned_flags);
                }
            }
        }
        assert!(std::sync::Arc::ptr_eq(&first, &capture(&backend)));
        backend.reset_session().unwrap();
        assert!(std::sync::Arc::ptr_eq(&first, &capture(&backend)));
        let ut = backend.calc_ut_raw(2_451_545.0, SUN, flags).unwrap();
        let expected = direct.calc_ut(2_451_545.0, SUN, flags).unwrap();
        assert_eq!(ut.0.map(f64::to_bits), expected.values.map(f64::to_bits));
        assert_eq!(ut.1, expected.returned_flags);
        backend.set_topo(12.5, 41.9, 100.0);
        let local = capture(&backend);
        assert!(!std::sync::Arc::ptr_eq(&first, &local));
        assert!(std::sync::Arc::ptr_eq(&local, &capture(&backend)));
        backend.set_sid_mode(1, 0.0, 0.0);
        let sidereal = capture(&backend);
        assert!(!std::sync::Arc::ptr_eq(&local, &sidereal));
        assert!(std::sync::Arc::ptr_eq(&sidereal, &capture(&backend)));
        backend.reset_session().unwrap();
        let restored = capture(&backend);
        assert!(!std::sync::Arc::ptr_eq(&first, &restored));
        assert!(!std::sync::Arc::ptr_eq(&sidereal, &restored));
        backend.close();
        assert!(backend.retained_position_session(None).unwrap().is_err());
    }

    #[test]
    fn raw_ut_tt_preserve_native_session_configuration_words_and_flags() {
        let Some(path) = crate::backend::libephemeris::external_test_data::base_core() else {
            return;
        };
        assert_eq!(std::fs::metadata(&path).unwrap().len(), 10_232_271);
        let mut backend = LibEphemerisBackend::with_leb_file(path).expect("admitted core image");
        let base = FLG_SWIEPH | FLG_SPEED;
        for site in [(12.5, 41.9, 100.0), (-70.0, -33.0, 1200.0)] {
            backend.set_topo(site.0, site.1, site.2);
            for (mode, epoch, offset) in [(0, 0.0, 0.0), (1, 0.0, 0.0), (255, 2451545.0, 23.5)] {
                backend.set_sid_mode(mode, epoch, offset);
                let session = Session::from_context(backend.raw_position_context().unwrap());
                for jd in [2_451_545.0, 2_460_310.5] {
                    for body in [SUN, MOON] {
                        for flags in [
                            base,
                            base | FLG_SIDEREAL,
                            base | FLG_SIDEREAL | FLG_TOPOCTR,
                            base | FLG_SIDEREAL | FLG_EQUATORIAL,
                        ] {
                            for is_ut in [true, false] {
                                let expected = if is_ut {
                                    session.calc_ut(jd, body, flags)
                                } else {
                                    session.calc(jd, body, flags)
                                }
                                .expect("native configured position");
                                let actual = if is_ut {
                                    backend
                                        .calc_ut_raw(jd, body, flags)
                                        .expect("raw UT position")
                                } else {
                                    backend
                                        .calc_tt_raw(jd, body, flags)
                                        .expect("raw TT position")
                                };
                                assert!(
                                    actual.0.map(f64::to_bits) == expected.values.map(f64::to_bits),
                                    "all six native position fields must be forwarded unchanged"
                                );
                                assert_eq!(
                                    actual.1, expected.returned_flags,
                                    "native returned flags must not be reconstructed"
                                );
                            }
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod horizons_transport_tests {
    use super::*;
    use crate::backend::diagnostics::{
        CalculationModeStatus, CoverageService, DiagnosticsService, LebCalculationMode,
        LebInventoryService,
    };
    use crate::backend::libephemeris::{LebDiscoveryEnv, LebDiscoveryOptions};
    use crate::backend::{DataIdentityService, EphemerisSource};
    use libephemeris_core::api::{FLG_SPEED, FLG_SWIEPH};
    use libephemeris_core::context::ProviderMode;
    use libephemeris_core::context::{NetworkPolicy, Tier};
    use libephemeris_core::horizons::{HorizonsConfig, StateVector};
    use libephemeris_core::positions::{ServingRequest, TierPolicy};
    use std::sync::Mutex;

    /// Construct only the explicit remote setup, with no placeholder LEB image.
    fn backend() -> LibEphemerisBackend {
        LibEphemerisBackend::with_discovered_setup_in(
            LebDiscoveryOptions {
                tier: Some("medium".into()),
                ..Default::default()
            },
            &LebDiscoveryEnv {
                mode: Some("horizons".into()),
                ..Default::default()
            },
        )
        .expect("explicit Horizons must bind its existing native client/context")
    }

    /// Isolate deterministic vector records behind the native sealed gate.
    /// Cache hits are admitted by the public client; unexpected misses cannot HTTP.
    fn context() -> EphemerisContext {
        EphemerisContext::new()
            .with_mode(ProviderMode::HorizonsRemote)
            .with_network_policy(Some(NetworkPolicy::Sealed))
            .with_tier(Tier::Medium)
            .with_horizons_config(HorizonsConfig::default())
            .unwrap()
    }

    /// Preserve the public serving request's configured model and original scale.
    fn request(ctx: &EphemerisContext) -> ServingRequest<'_> {
        ServingRequest {
            ctx,
            delta_t_model: libephemeris_core::time::DeltaTModel::Smh2016,
            iers_enabled: false,
            observer: None,
            tier_policy: TierPolicy::AttachOrder,
            skip_closed: false,
        }
    }

    #[test]
    fn horizons_raw_transport_preserves_seeded_public_ut_tt_without_http() {
        let backend = backend();
        let flags = FLG_SWIEPH
            | libephemeris_core::constants::FLG_TRUEPOS
            | libephemeris_core::constants::FLG_BARYCTR
            | libephemeris_core::constants::FLG_XYZ
            | FLG_SPEED;
        for is_ut in [true, false] {
            let ctx = context();
            let reads = Mutex::new(Vec::new());
            let fetch = |command: &str, day: f64| {
                reads
                    .lock()
                    .unwrap()
                    .push((command.to_owned(), day.to_bits()));
                // Synthetic protocol input only, not an astronomical reference.
                StateVector::new(2.0, 1.0, 0.5, 0.01, 0.02, 0.03)
            };
            let (expected, expected_trace) = libephemeris_core::trace::capture_events(|| {
                crate::backend::libephemeris::horizons_test_input::seeded_position(
                    request(&ctx),
                    2_451_545.0,
                    4,
                    flags,
                    is_ut,
                    &fetch,
                )
            });
            let expected =
                expected.expect("seeded public entry must seed the exact native responses");
            assert!(
                !reads.lock().unwrap().is_empty(),
                "fixture did not acquire real vector records"
            );
            // Install the actual seeded, sealed client before calling the raw
            // owner. A configuration snapshot cannot replace or seal that client.
            *backend.horizons_context.as_ref().unwrap().lock().unwrap() = Some(ctx);
            let (actual, actual_trace) = libephemeris_core::trace::capture_events(|| {
                if is_ut {
                    backend.calc_ut_raw(2_451_545.0, 4, flags).unwrap()
                } else {
                    backend.calc_tt_raw(2_451_545.0, 4, flags).unwrap()
                }
            });
            assert!(
                actual.0.map(f64::to_bits) == expected.0.map(f64::to_bits),
                "remote adapter changed native vector/reduction words"
            );
            assert_eq!(actual.1, expected.1);
            assert!(
                actual_trace == expected_trace,
                "remote source/trace publication changed"
            );
            // A cold client under the exact same sealed policy must not use
            // native fallback to erase the real network-policy refusal.
            *backend.horizons_context.as_ref().unwrap().lock().unwrap() = Some(context());
            let configured = backend.raw_position_context().unwrap();
            let session = configured.primary_session_builder().build().unwrap();
            let error = if is_ut {
                session.calc_ut(2_451_545.0, 4, flags)
            } else {
                session.calc(2_451_545.0, 4, flags)
            }
            .unwrap_err();
            assert!(matches!(
                crate::backend::libephemeris::mapping::native_cause(&error),
                Some(LebError::NetworkSealed { .. })
            ));
        }
    }

    #[test]
    fn horizons_owned_setup_metadata_and_lifecycle_refuse_without_http() {
        let mut backend = backend();
        let identity = backend.data_identity();
        assert_eq!(identity.source, EphemerisSource::Other);
        assert_eq!(identity.requested_source, EphemerisSource::Other);
        assert!(identity.data_path.is_none());
        assert!(identity.requested_data_path.is_none());
        assert!(identity.source_is_requested);
        assert_eq!(
            backend.diagnostics().mode,
            CalculationModeStatus::LibEphemeris {
                mode: LebCalculationMode::Horizons,
                precision_tier: "medium".into(),
                network_policy: "allow".into(),
            }
        );
        let inventory = backend.leb_inventory().unwrap();
        assert!(!inventory.is_ready());
        assert!(inventory.files.is_empty());
        assert!(backend.body_coverage(4, 2_451_545.0).is_none());
        // Seal the real owner as well as using failures that precede fetch.
        *backend.horizons_context.as_ref().unwrap().lock().unwrap() = Some(context());
        // These public raw failures precede every remote acquisition.
        assert!(matches!(
            backend.calc_ut_raw(f64::NAN, 4, 258),
            Err(KerykeionError::InvalidConfiguration(_))
        ));
        assert!(backend.calc_tt_raw(f64::NAN, 4, 258).is_err());
        assert!(matches!(
            backend.calc_ut_raw(
                2_451_545.0,
                4,
                libephemeris_core::constants::FLG_MOSEPH
                    | libephemeris_core::constants::FLG_BARYCTR
            ),
            Err(KerykeionError::UnsupportedCapability { .. })
        ));
        backend.reset_session().unwrap();
        backend.close();
        assert!(!backend.is_serving());
        assert!(backend.calc_ut_raw(2_451_545.0, 4, 258).is_err());
        assert!(backend.calc_tt_raw(2_451_545.0, 4, 258).is_err());
        assert!(!backend.data_identity().source_is_requested);
        backend.reopen().unwrap();
        assert!(backend.is_serving());
        assert_eq!(backend.data_identity(), identity);
    }

    #[test]
    fn horizons_owned_raw_calls_reuse_seeded_client_across_reset() {
        let mut backend = backend();
        assert!(matches!(
            backend.context_for(None),
            Err(KerykeionError::UnsupportedCapability { .. })
        ));
        let ctx = context();
        let flags = FLG_SWIEPH
            | libephemeris_core::constants::FLG_TRUEPOS
            | libephemeris_core::constants::FLG_BARYCTR
            | libephemeris_core::constants::FLG_XYZ
            | FLG_SPEED;
        let reads = Mutex::new(Vec::new());
        let fetch = |command: &str, day: f64| {
            reads
                .lock()
                .unwrap()
                .push((command.to_owned(), day.to_bits()));
            StateVector::new(2.0, 1.0, 0.5, 0.01, 0.02, 0.03)
        };
        let expected: Vec<_> = [true, false]
            .into_iter()
            .map(|is_ut| {
                let (result, events) = libephemeris_core::trace::capture_events(|| {
                    crate::backend::libephemeris::horizons_test_input::seeded_position(
                        request(&ctx),
                        2_451_545.0,
                        4,
                        flags,
                        is_ut,
                        &fetch,
                    )
                });
                (
                    result.expect("seeded public entry must seed both raw clocks"),
                    events,
                )
            })
            .collect();
        assert!(!reads.lock().unwrap().is_empty());
        // Test-only seeding installs the actual client, not a context clone.
        // Every following public raw call uses its owned query/mutex path;
        // sealed cache misses would refuse before any network operation.
        *backend.horizons_context.as_ref().unwrap().lock().unwrap() = Some(ctx);
        for cycle in 0..3 {
            if cycle == 1 {
                backend.reset_session().unwrap();
            }
            for (index, is_ut) in [true, false].into_iter().enumerate() {
                let (actual, events) = libephemeris_core::trace::capture_events(|| {
                    if is_ut {
                        backend.calc_ut_raw(2_451_545.0, 4, flags).unwrap()
                    } else {
                        backend.calc_tt_raw(2_451_545.0, 4, flags).unwrap()
                    }
                });
                assert!(
                    actual.0.map(f64::to_bits) == expected[index].0.0.map(f64::to_bits),
                    "owned raw query changed native public-entry words"
                );
                assert_eq!(actual.1, expected[index].0.1);
                assert!(events == expected[index].1, "owned raw trace changed");
            }
        }
        assert!(
            backend.calc_ut_raw(2_451_546.0, 4, flags).is_err(),
            "unseeded sealed request must retain its real native refusal"
        );
        assert!(backend.calc_ut_raw(2_451_545.0, 4, flags).is_ok());
    }
}

#[cfg(test)]
mod horizons_ayanamsa_tests {
    use super::*;
    use crate::backend::SiderealService;
    use crate::backend::{
        SiderealModeWithParams,
        libephemeris::{LebDiscoveryEnv, LebDiscoveryOptions},
    };
    use crate::foundation::systems::SiderealMode;
    use libephemeris_core::api::{FLG_NONUT, FLG_SPEED, FLG_SWIEPH, SIDM_LAHIRI, SIDM_USER};
    use libephemeris_core::context::NetworkPolicy;
    use libephemeris_core::native::Session;
    use std::sync::atomic::{AtomicU64, Ordering};

    /// Actual remote setup with no mandatory image or transport; seal its owned
    /// client and retain a distinguishable configured USER defining-epoch clock.
    fn backend() -> LibEphemerisBackend {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let absent = std::env::temp_dir().join(format!(
            "kerykeion-horizons-ayanamsa-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        assert!(!absent.exists());
        let mut backend = LibEphemerisBackend::with_discovered_setup_in(
            LebDiscoveryOptions {
                directory: Some(absent),
                tier: Some("medium".into()),
                ..Default::default()
            },
            &LebDiscoveryEnv {
                mode: Some("horizons".into()),
                ..Default::default()
            },
        )
        .unwrap();
        let slot = backend
            .horizons_context
            .as_mut()
            .unwrap()
            .get_mut()
            .unwrap();
        let context = slot.take().unwrap();
        *slot = Some(
            context
                .with_network_policy(Some(NetworkPolicy::Sealed))
                .with_iers_auto_download(Some(false))
                .with_iers_delta_t(Some(false))
                .with_user_delta_t(Some(0.125)),
        );
        backend
    }

    /// A deliberately different named request lets a raw stored mode prove its
    /// existing precedence without changing the public neutral request type.
    fn request() -> SiderealModeWithParams {
        SiderealModeWithParams {
            mode: SiderealMode::FaganBradley,
            custom_t0: None,
            custom_ayan_t0: None,
        }
    }

    /// Compare actual native errors without persisting scalar/anchor values.
    fn same_error(actual: KerykeionError, expected: KerykeionError) {
        assert!(std::mem::discriminant(&actual) == std::mem::discriminant(&expected));
        assert!(actual.kind() == expected.kind());
        assert!(actual.to_string() == expected.to_string());
    }

    #[test]
    fn horizons_ayanamsa_preserves_named_raw_and_plain_session_clocks() {
        let mut backend = backend();
        let context = backend.horizons_context_snapshot().unwrap();
        assert!(context.spk_registry().registered_bodies().is_empty());
        let day = 2_451_545.0;
        let flags = FLG_SWIEPH | FLG_SPEED | FLG_NONUT;
        let named = SiderealModeWithParams {
            mode: SiderealMode::Lahiri,
            custom_t0: None,
            custom_ayan_t0: None,
        };
        let mut selected = context.clone();
        let _ = selected.set_sidereal_mode(SIDM_LAHIRI, 0.0, 0.0);
        let session = Session::from_context(selected);
        for is_ut in [true, false] {
            let expected = session.public_ayanamsha(day, flags, is_ut, true).unwrap();
            let actual = if is_ut {
                backend.ayanamsa_ex_ut(day, named, flags)
            } else {
                backend.ayanamsa_ex_tt(day, named, flags)
            }
            .expect("a named remote scalar must reuse its public Session owner");
            assert_eq!(actual.0, expected.returned_flags);
            assert!(
                actual.1.to_bits() == expected.value.to_bits(),
                "named native clock/offset changed"
            );
        }
        let expected = session.public_ayanamsha(day, 0, true, true).unwrap();
        assert!(backend.ayanamsa(day, named).unwrap().to_bits() == expected.value.to_bits());

        for (raw, epoch, offset) in [
            (SIDM_LAHIRI, 0.0, 0.0),
            (
                SIDM_USER
                    | libephemeris_core::constants::SIDBIT_USER_UT
                    | libephemeris_core::constants::SIDBIT_ECL_DATE,
                day,
                24.0,
            ),
        ] {
            backend.set_sid_mode(raw, epoch, offset);
            let mut selected = context.clone();
            let _ = selected.set_sidereal_mode(raw, epoch, offset);
            let session = Session::from_context(selected);
            for flags in [0, flags] {
                for is_ut in [true, false] {
                    let expected = session.public_ayanamsha(day, flags, is_ut, true).unwrap();
                    let actual = if is_ut {
                        backend.ayanamsa_ex_ut(day, request(), flags)
                    } else {
                        backend.ayanamsa_ex_tt(day, request(), flags)
                    }
                    .expect("retained remote mode must not enter a sealed LEB stack");
                    assert_eq!(actual.0, expected.returned_flags);
                    assert!(
                        actual.1.to_bits() == expected.value.to_bits(),
                        "retained native clock/mode changed"
                    );
                }
            }
            let expected = session.public_ayanamsha(day, 0, false, false).unwrap();
            assert!(
                backend.retained_mean_tt(day).unwrap().to_bits() == expected.value.to_bits(),
                "plain TT must retain its own native clock"
            );
            let expected = session.public_ayanamsha(day, 0, true, true).unwrap();
            assert!(
                backend.ayanamsa(day, request()).unwrap().to_bits() == expected.value.to_bits()
            );
        }
        assert!(
            backend
                .horizons_context_snapshot()
                .unwrap()
                .spk_registry()
                .registered_bodies()
                .is_empty()
        );
    }

    #[test]
    fn horizons_ayanamsa_keeps_preflight_native_failures_and_closed_refusal() {
        let mut backend = backend();
        let day = 2_451_545.0;
        for is_ut in [true, false] {
            let invalid = if is_ut {
                backend.ayanamsa_ex_ut(f64::NAN, request(), 512)
            } else {
                backend.ayanamsa_ex_tt(f64::NAN, request(), 512)
            };
            assert!(
                matches!(invalid, Err(KerykeionError::InvalidConfiguration(_))),
                "date admission must precede mask/owner acquisition"
            );
            let invalid = if is_ut {
                backend.ayanamsa_ex_ut(day, request(), 512)
            } else {
                backend.ayanamsa_ex_tt(day, request(), 512)
            };
            assert!(matches!(
                invalid,
                Err(KerykeionError::UnsupportedCapability { .. })
            ));
        }
        let incomplete = SiderealModeWithParams {
            mode: SiderealMode::User,
            custom_t0: Some(day),
            custom_ayan_t0: None,
        };
        assert!(matches!(
            backend.ayanamsa_ex_ut(day, incomplete, 0),
            Err(KerykeionError::InvalidConfiguration(_))
        ));
        backend.set_sid_mode(
            SIDM_USER | libephemeris_core::constants::SIDBIT_USER_UT,
            f64::NAN,
            24.0,
        );
        let mut selected = backend.horizons_context_snapshot().unwrap();
        let _ = selected.set_sidereal_mode(
            SIDM_USER | libephemeris_core::constants::SIDBIT_USER_UT,
            f64::NAN,
            24.0,
        );
        let session = Session::from_context(selected);
        for is_ut in [true, false] {
            let expected = session.public_ayanamsha(day, 0, is_ut, true).unwrap_err();
            let actual = if is_ut {
                backend.ayanamsa_ex_ut(day, request(), 0)
            } else {
                backend.ayanamsa_ex_tt(day, request(), 0)
            }
            .unwrap_err();
            same_error(actual, map_leb_error("retained ayanamsa", day, expected));
        }
        backend.set_sid_mode(SIDM_LAHIRI, 0.0, 0.0);
        backend.close();
        assert!(matches!(
            backend.ayanamsa_ex_ut(f64::NAN, request(), 512),
            Err(KerykeionError::InvalidConfiguration(_))
        ));
        assert!(matches!(
            backend.ayanamsa_ex_ut(day, request(), 0),
            Err(KerykeionError::BackendFailure(_))
        ));
        assert!(matches!(
            backend.ayanamsa_ex_tt(day, request(), 0),
            Err(KerykeionError::BackendFailure(_))
        ));
        assert!(matches!(
            backend.retained_mean_tt(day),
            Err(KerykeionError::BackendFailure(_))
        ));
        assert!(matches!(
            backend.ayanamsa(day, request()),
            Err(KerykeionError::BackendFailure(_))
        ));
    }
}

#[cfg(test)]
mod equatorial_reuse_tests;
