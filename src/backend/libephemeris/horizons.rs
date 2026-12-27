//! Explicit remote context over the producer's public Horizons entries.
//!
//! One native client and vector cache survive raw calls and reset. A query
//! moves that same context through temporary observer/sidereal configuration;
//! the native kernel owns HTTP, scalar clocks, reductions, flags, trace and
//! its declared fallback. Synchronous native trace observers may re-enter the
//! adapter; an occupied owner refuses immediately instead of blocking or
//! constructing a second context. This is not full Horizons or Source
//! IO/scientific parity.

use super::discovery::{LebDiscoveryEnv, LebDiscoveryOptions};
use super::lifecycle::{LebLifecycle, LebSourceSelection};
use super::{LebValidationPolicy, LibEphemerisBackend, StorageMode};
use crate::backend::diagnostics::{LebCalculationMode, precision_class_for_source_label};
use crate::backend::{
    EclipticPosition, EphemerisSource, EquatorialFullPosition, EquatorialRequest, PositionRequest,
    PrecisionClass,
};
use crate::foundation::error::{KerykeionError, Result};
use libephemeris_core::context::{
    EphemerisContext, NetworkPolicy, Observer, ProviderMode, SiderealConfig,
};
use libephemeris_core::errors::Error;
use libephemeris_core::horizons::HorizonsConfig;
use libephemeris_core::positions::{ServingRequest, TierPolicy};
use libephemeris_core::time::DeltaTModel;
use std::sync::{Mutex, MutexGuard, TryLockError};

/// Preserve actual query configuration while the same client/cache stays owned.
/// Moving through public builders restores tropical/unset as well as raw modes;
/// no cloned client or extra default context is constructed during restoration.
struct QueryContext<'a> {
    slot: MutexGuard<'a, Option<EphemerisContext>>,
    context: Option<EphemerisContext>,
    sidereal: SiderealConfig,
    observer: Option<Observer>,
}
impl Drop for QueryContext<'_> {
    fn drop(&mut self) {
        let context = self
            .context
            .take()
            .expect("live query owns its context")
            .with_sidereal(self.sidereal);
        let context = match self.observer {
            Some(observer) => context.with_observer(observer),
            None => context.without_observer(),
        };
        *self.slot = Some(context);
    }
}

/// Enter the existing native remote UT or TT route with unchanged raw operands.
/// Dates are Julian days; the producer retains its distinct entry clocks,
/// six-word units, actual returned flags, source labels and fallback taxonomy.
/// Unsupported remote frames and transport/lookup failures follow only its
/// explicitly registered native fallback. Sealed refusal remains terminal;
/// this adapter adds no retry, download, clock inversion or error catch.
pub(super) fn position(
    context: &EphemerisContext,
    epoch: f64,
    body: i32,
    flags: i32,
    is_ut: bool,
) -> std::result::Result<([f64; 6], i32), Error> {
    let request = ServingRequest {
        ctx: context,
        delta_t_model: context
            .delta_t_model_override()
            .unwrap_or(DeltaTModel::Smh2016),
        iers_enabled: context.effective_iers_delta_t(),
        observer: context.observer(),
        tier_policy: TierPolicy::AttachOrder,
        skip_closed: false,
    };
    if is_ut {
        libephemeris_core::positions::calc_horizons_ut(request, epoch, body, flags)
    } else {
        libephemeris_core::positions::calc_horizons(request, epoch, body, flags)
    }
}

/// Read a successful native body's actual source before any later acquisition.
/// The producer owns trace publication; a missing label is an explicit native
/// configuration failure. Neutral classification uses only that returned label,
/// never configured mode or requested flags, and does not republish the record.
pub(super) fn successful_source(
    body: i32,
) -> std::result::Result<(String, EphemerisSource, bool), Error> {
    let label = libephemeris_core::trace::get_trace_results()
        .get(&body)
        .cloned()
        .ok_or(Error::ConfigurationMissing {
            missing_config: "successful_position_source",
            suggestion: "the successful native position must publish its actual trace source",
        })?;
    let (source, requested) = match label.as_str() {
        "Horizons" => (EphemerisSource::Other, true),
        "Skyfield" | "JPL" => (EphemerisSource::Jpl, false),
        "SPK" => (EphemerisSource::Spk, false),
        "LEB" => (EphemerisSource::Leb, false),
        "Analytical" | "DE441-H1" => (EphemerisSource::Analytical, false),
        _ => (EphemerisSource::Other, false),
    };
    Ok((label, source, requested))
}

/// Convert the existing neutral source-label grade to its typed vocabulary.
/// No provider/mode inference or accuracy policy is added; all label decisions
/// stay in the shared core classifier. Unknown labels retain `PrecisionClass::NumericalModel`.
pub(super) fn native_precision_class(label: &str) -> PrecisionClass {
    match precision_class_for_source_label(label) {
        "ephemeris" => PrecisionClass::Ephemeris,
        "analytical" => PrecisionClass::Analytical,
        "approximate" => PrecisionClass::Approximate,
        "mixed" => PrecisionClass::Mixed,
        "Derived" => PrecisionClass::Derived,
        _ => PrecisionClass::NumericalModel,
    }
}

impl LibEphemerisBackend {
    /// Bind an explicit client/context without requiring any LEB or local BSP.
    /// Shared discovery resolves the tier and candidate local BSP. A present
    /// candidate is structurally admitted once for the public kernel's native
    /// fallback; absence is allowed for remote acquisition. Corrupt-present IO
    /// timing is not Source-proved. No alternate file, download or transport is
    /// attempted by construction. Remote network Auto resolves to Allow.
    /// Only owned storage is supported. Missing fallback targets remain native
    /// errors when that branch is actually consumed; no fake data is supplied.
    pub(super) fn with_horizons_setup(
        options: LebDiscoveryOptions,
        env: &LebDiscoveryEnv,
        validation: LebValidationPolicy,
        storage: StorageMode,
        cumulative: bool,
    ) -> Result<Self> {
        if matches!(storage, StorageMode::ImmutableMapped) {
            return Err(KerykeionError::UnsupportedCapability {
                operation: "Horizons mapped setup".into(),
                reason: "a native remote client is not an LEB mmap owner".into(),
            });
        }
        let (tier, path) = super::native_jpl::setup_path(&options, env)?;
        let mut context = EphemerisContext::new()
            .with_mode(ProviderMode::HorizonsRemote)
            .with_tier(tier)
            .with_network_policy(Some(NetworkPolicy::Auto))
            .with_horizons_config(HorizonsConfig::default())
            .map_err(|error| {
                KerykeionError::BackendFailure(format!(
                    "cannot configure Horizons client: {error:?}"
                ))
            })?;
        let reviewed = match std::fs::metadata(&path) {
            Ok(_) => super::native_jpl::bind_native_spk(&mut context, &path, &validation)?,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => false,
            Err(error) => {
                return Err(KerykeionError::BackendFailure(format!(
                    "cannot inspect optional Horizons fallback {}: {error}",
                    path.display()
                )));
            }
        };
        let source = if cumulative {
            LebSourceSelection::DiscoveredCumulative {
                options,
                env: env.clone(),
            }
        } else {
            LebSourceSelection::Discovered {
                options,
                env: env.clone(),
            }
        };
        let label = "Horizons remote client".to_owned();
        Ok(Self {
            label: label.clone(),
            image: None,
            native_jpl_context: None,
            runtime: None,
            runtime_context: std::sync::Mutex::new(None),
            main_image: Default::default(),
            leb_context: std::sync::Mutex::new(None),
            coverage_index: std::sync::Mutex::new(None),
            horizons_context: Some(Mutex::new(Some(context))),
            reviewed,
            additional_images: Vec::new(),
            dataset_directory: None,
            cumulative_tier: None,
            iers: None,
            lifecycle: LebLifecycle::bound(LebCalculationMode::Horizons, source, label),
            validation,
            decoded_cache_budget: Some(libephemeris_core::leb::DEFAULT_CHUNK_CACHE_BYTES),
            unproved_reads: Default::default(),
            storage,
            raw_sidereal: None,
            raw_topo: None,
        })
    }

    /// Project one typed UT position through the actual owned remote client.
    ///
    /// Shared request admission precedes this opt-in. The existing raw site/mode
    /// policy configures the same persistent client; native UT ecliptic words
    /// are followed by a separate tropical equatorial read for declination.
    /// Angles and angular speeds are degrees and degrees/day; distance and its
    /// speed are AU and AU/day. Planetocentric centers have no operand on this
    /// remote entry and remain explicit capability errors.
    ///
    /// Read the successful ecliptic source before the equatorial tail, using
    /// the native trace and existing precision-label policy. An enclosing trace
    /// keeps its token and genuine event order; an otherwise inactive trace is
    /// scoped locally and restored on every exit. No observer capture, source
    /// re-publication, network retry or broader service admission is added.
    /// Native acquisition/frame errors propagate through the existing mapper.
    pub(super) fn horizons_typed_position(
        &self,
        request: &PositionRequest,
        body: i32,
        lunar: bool,
        sidereal: Option<(i32, f64, f64)>,
    ) -> Result<EclipticPosition> {
        if request.planetocentric_center.is_some() {
            return Err(KerykeionError::UnsupportedCapability {
                operation: format!("{} planetocentric position", request.point.as_str()),
                reason: "the native Horizons position entry has no routing-center operand".into(),
            });
        }
        self.lifecycle.require_bound("Horizons typed position")?;
        let mut context = self.configure_context(self.horizons_context_snapshot()?, sidereal)?;
        if !lunar
            && request.perspective == crate::foundation::systems::Perspective::Topocentric
            && let Some(observer) = Self::topo_observer(self.effective_topo(request.observer))?
        {
            context.set_observer(observer);
        }
        let _scope = if libephemeris_core::trace::is_active() {
            None
        } else {
            self.owned_trace_scope()
        };
        let base = libephemeris_core::constants::FLG_SWIEPH
            | libephemeris_core::constants::FLG_SPEED
            | Self::center_flags(request.perspective);
        let flags = base
            | if sidereal.is_some() {
                libephemeris_core::constants::FLG_SIDEREAL
            } else {
                0
            };
        let (ecliptic, equatorial, source_label, source, source_is_requested) = self
            .with_horizons_query(&context, |owned| {
                let (ecliptic, _) = position(owned, request.julian_day, body, flags, true)?;
                let (source_label, source, requested) = successful_source(body)?;
                let (equatorial, _) = position(
                    owned,
                    request.julian_day,
                    body,
                    base | libephemeris_core::constants::FLG_EQUATORIAL,
                    true,
                )?;
                Ok((ecliptic, equatorial, source_label, source, requested))
            })
            .map_err(|error| super::map_leb_error("position", request.julian_day, error))?;
        let precision_class = native_precision_class(&source_label);
        Ok(EclipticPosition {
            longitude: super::normalize(ecliptic[0]),
            latitude: ecliptic[1],
            distance: ecliptic[2],
            longitude_speed: ecliptic[3],
            latitude_speed: ecliptic[4],
            distance_speed: ecliptic[5],
            declination: equatorial[1],
            source,
            precision_class,
            source_is_requested,
        })
    }

    /// Acquire one full tropical equatorial UT state from the owned remote route.
    ///
    /// Shared body/center admission runs first. The existing raw configuration
    /// and observer policy select the same client/cache, while flags explicitly
    /// request equatorial speeds without sidereal rotation. One native call
    /// supplies degrees, AU and their daily rates; no ecliptic transform,
    /// second acquisition, finite difference or synthesized source is added.
    ///
    /// Successful native trace publication supplies the actual source; active
    /// parent traces keep their event order and token, while a temporary guard
    /// restores otherwise inactive tracing. Planetocentric centers remain
    /// unsupported on this entry; occupied owners and native errors propagate
    /// without retry, HTTP-policy changes or admitting other typed services.
    pub(super) fn horizons_typed_equatorial(
        &self,
        request: &EquatorialRequest,
        body: i32,
        lunar: bool,
    ) -> Result<EquatorialFullPosition> {
        if request.planetocentric_center.is_some() {
            return Err(KerykeionError::UnsupportedCapability {
                operation: format!("{} planetocentric equatorial", request.point.as_str()),
                reason: "the native Horizons position entry has no routing-center operand".into(),
            });
        }
        self.lifecycle.require_bound("Horizons typed equatorial")?;
        let mut context = self.configure_context(self.horizons_context_snapshot()?, None)?;
        if !lunar
            && request.perspective == crate::foundation::systems::Perspective::Topocentric
            && let Some(observer) = Self::topo_observer(self.effective_topo(request.observer))?
        {
            context.set_observer(observer);
        }
        let _scope = if libephemeris_core::trace::is_active() {
            None
        } else {
            self.owned_trace_scope()
        };
        let flags = libephemeris_core::constants::FLG_SWIEPH
            | libephemeris_core::constants::FLG_SPEED
            | libephemeris_core::constants::FLG_EQUATORIAL
            | Self::center_flags(request.perspective);
        let (values, source, source_is_requested) = self
            .with_horizons_query(&context, |owned| {
                let (values, _) = position(owned, request.julian_day, body, flags, true)?;
                let (_, source, requested) = successful_source(body)?;
                Ok((values, source, requested))
            })
            .map_err(|error| super::map_leb_error("equatorial", request.julian_day, error))?;
        Ok(EquatorialFullPosition {
            right_ascension: super::normalize(values[0]),
            declination: values[1],
            distance: values[2],
            ra_speed: values[3],
            dec_speed: values[4],
            distance_speed: values[5],
            source,
            source_is_requested,
        })
    }

    /// Clone current immutable configuration for metadata/request preparation.
    /// The actual raw call uses the persistent owner below; its cache is not
    /// replaced by this snapshot. Closed/missing/poisoned owners fail explicitly.
    /// An owner already in use also fails immediately, so a synchronous native
    /// trace observer cannot deadlock by re-entering a configuration reader.
    pub(super) fn horizons_context_snapshot(&self) -> Result<EphemerisContext> {
        if self.runtime.is_some() {
            return self.base_context();
        }
        let owner = self
            .horizons_context
            .as_ref()
            .ok_or_else(|| self.lifecycle.closed_serving_error("Horizons context"))?;
        let slot = owner.try_lock().map_err(|error| match error {
            TryLockError::WouldBlock => {
                KerykeionError::InvalidConfiguration("Horizons context is already in use".into())
            }
            TryLockError::Poisoned(_) => {
                KerykeionError::BackendFailure("Horizons context lock poisoned".into())
            }
        })?;
        slot.as_ref()
            .cloned()
            .ok_or_else(|| self.lifecycle.closed_serving_error("Horizons context"))
    }

    /// Borrow the actual client/cache through one native raw query, then restore.
    /// Only observer and sidereal configuration come from the admitted request;
    /// provider, registry, network policy and client remain the owned setup.
    /// RAII restores configuration on success, native errors and unwinding.
    /// Native trace observers execute synchronously; re-entering an occupied
    /// owner returns an explicit in-use error instead of waiting on its lock.
    /// Poisoned and missing owners remain distinct configuration failures,
    /// without a second context, retry or fallback.
    pub(crate) fn with_horizons_query<T>(
        &self,
        configured: &EphemerisContext,
        operation: impl FnOnce(&EphemerisContext) -> std::result::Result<T, Error>,
    ) -> std::result::Result<T, Error> {
        if self.runtime.is_some() {
            // The captured Session already owns its client and configuration.
            // No adapter query lock or temporary settings mutation is needed.
            return operation(configured);
        }
        let unavailable = || Error::ConfigurationMissing {
            missing_config: "horizons_context",
            suggestion: "bind or reopen the configured Horizons owner",
        };
        let owner = self.horizons_context.as_ref().ok_or_else(unavailable)?;
        let mut slot = owner.try_lock().map_err(|error| match error {
            TryLockError::WouldBlock => Error::ConfigurationMissing {
                missing_config: "horizons_context_in_use",
                suggestion: "finish the active Horizons query before re-entering this owner",
            },
            TryLockError::Poisoned(_) => Error::ConfigurationMissing {
                missing_config: "horizons_context_poisoned",
                suggestion: "bind or reopen the configured Horizons owner",
            },
        })?;
        let context = slot.take().ok_or_else(unavailable)?;
        let sidereal = context.sidereal();
        let observer = context.observer();
        let context = context.with_sidereal(configured.sidereal());
        let context = match configured.observer() {
            Some(observer) => context.with_observer(observer),
            None => context.without_observer(),
        };
        let query = QueryContext {
            slot,
            context: Some(context),
            sidereal,
            observer,
        };
        let result = operation(query.context.as_ref().expect("query context is installed"));
        drop(query);
        result
    }
}

#[cfg(test)]
mod typed_position_tests {
    use super::*;
    use crate::backend::diagnostics::{TraceService, precision_class_for_source_label};
    use crate::backend::{EphemerisSource, PositionRequest, PositionService};
    use crate::configuration::settings::BodyId;
    use crate::foundation::enums::ZodiacType;
    use crate::foundation::points::AstrologicalPoint;
    use crate::foundation::systems::{Perspective, SiderealMode};
    use libephemeris_core::constants::{
        FLG_EQUATORIAL, FLG_SIDEREAL, FLG_SPEED, FLG_SWIEPH, FLG_TRUEPOS,
    };
    use libephemeris_core::horizons::StateVector;
    use libephemeris_core::trace::{self, TraceEvent};

    /// Bind a real remote owner but never admit HTTP in a calculation fixture.
    fn backend() -> LibEphemerisBackend {
        LibEphemerisBackend::with_discovered_setup_in(
            LebDiscoveryOptions {
                directory: Some("/definitely/absent-horizons-typed-spk".into()),
                tier: Some("medium".into()),
                ..Default::default()
            },
            &LebDiscoveryEnv {
                mode: Some("horizons".into()),
                ..Default::default()
            },
        )
        .unwrap()
    }

    /// Native cache owner shared by cache seeding and actual typed transport.
    fn context() -> EphemerisContext {
        EphemerisContext::new()
            .with_mode(ProviderMode::HorizonsRemote)
            .with_tier(libephemeris_core::context::Tier::Medium)
            .with_network_policy(Some(NetworkPolicy::Sealed))
            .with_horizons_config(HorizonsConfig::default())
            .unwrap()
    }

    fn request(zodiac: ZodiacType) -> PositionRequest {
        PositionRequest {
            julian_day: 2_451_545.0,
            body: BodyId(4),
            point: AstrologicalPoint::Mars,
            zodiac,
            sidereal: Some(SiderealMode::Lahiri),
            custom_ayanamsa_t0: None,
            custom_ayanamsa_ayan_t0: None,
            perspective: Perspective::TrueGeocentric,
            observer: None,
            planetocentric_center: None,
        }
    }

    fn serving(context: &EphemerisContext) -> ServingRequest<'_> {
        ServingRequest {
            ctx: context,
            delta_t_model: DeltaTModel::Smh2016,
            iers_enabled: false,
            observer: context.observer(),
            tier_policy: TierPolicy::AttachOrder,
            skip_closed: false,
        }
    }

    /// Distinct target/Earth linear records are synthetic transport input only.
    fn vector(command: &str, day: f64) -> std::result::Result<StateVector, Error> {
        let d = day - 2_451_545.0;
        let (p, v) = if command == "399" {
            ([1.0, 0.2, -0.1], [0.001, 0.002, 0.003])
        } else {
            ([2.0, 1.0, 0.5], [0.003, 0.001, 0.002])
        };
        StateVector::new(
            p[0] + d * v[0],
            p[1] + d * v[1],
            p[2] + d * v[2],
            v[0],
            v[1],
            v[2],
        )
    }

    #[test]
    fn horizons_typed_position_uses_seeded_native_frames_and_preserves_parent_trace() {
        for zodiac in [ZodiacType::Tropical, ZodiacType::Sidereal] {
            let backend = backend();
            let mut ctx = context();
            if zodiac == ZodiacType::Sidereal {
                let _ = ctx.set_sidereal_mode(libephemeris_core::constants::SIDM_LAHIRI, 0.0, 0.0);
            }
            let request = request(zodiac);
            let base = FLG_SWIEPH | FLG_SPEED | FLG_TRUEPOS;
            let flags = base
                | if zodiac == ZodiacType::Sidereal {
                    FLG_SIDEREAL
                } else {
                    0
                };
            let (expected, expected_events) = trace::capture_events(|| {
                let ecliptic = crate::backend::libephemeris::horizons_test_input::seeded_position(
                    serving(&ctx),
                    request.julian_day,
                    4,
                    flags,
                    true,
                    &vector,
                )
                .unwrap();
                let equatorial =
                    crate::backend::libephemeris::horizons_test_input::seeded_position(
                        serving(&ctx),
                        request.julian_day,
                        4,
                        base | FLG_EQUATORIAL,
                        true,
                        &vector,
                    )
                    .unwrap();
                (ecliptic, equatorial)
            });
            assert!(expected_events.iter().any(|event| matches!(event,
                TraceEvent::Record { body: 4, source } if source == "Horizons")));
            *backend.horizons_context.as_ref().unwrap().lock().unwrap() = Some(ctx);
            let token = backend.start_tracing();
            trace::try_record(900, "parent marker").unwrap();
            let (actual, events) = trace::capture_events(|| backend.position(&request));
            let recorded = backend.trace_results().unwrap();
            let reset = backend.reset_tracing(token);
            let actual = actual.expect("typed Horizons must consume its ready native UT route");
            assert!(reset, "typed query replaced its parent's trace token");
            assert_eq!(
                recorded.get(&900).map(String::as_str),
                Some("parent marker")
            );
            assert_eq!(recorded.get(&4).map(String::as_str), Some("Horizons"));
            assert!(
                events == expected_events,
                "typed transport changed trace operations/order"
            );
            assert!(
                [
                    actual.longitude,
                    actual.latitude,
                    actual.distance,
                    actual.longitude_speed,
                    actual.latitude_speed,
                    actual.distance_speed
                ]
                .map(f64::to_bits)
                    == expected.0.0.map(f64::to_bits),
                "typed ecliptic transport changed native words"
            );
            assert!(
                actual.declination.to_bits() == expected.1.0[1].to_bits(),
                "declination must remain the native tropical equatorial read"
            );
            assert_eq!(actual.source, EphemerisSource::Other);
            assert!(actual.source_is_requested);
            assert_eq!(
                actual.precision_class.as_str(),
                precision_class_for_source_label("Horizons")
            );
            // A direct caller without an active trace still needs actual
            // provenance, without leaking a new trace scope into later work.
            assert!(!trace::is_active());
            let before = trace::get_trace_results();
            let direct = backend.position(&request).unwrap();
            assert!(
                direct == actual,
                "inactive typed query changed the native result"
            );
            assert!(!trace::is_active());
            assert_eq!(trace::get_trace_results(), before);
        }
    }

    #[test]
    fn horizons_typed_position_preserves_sealed_and_unsupported_native_errors() {
        for topocentric in [false, true] {
            let backend = backend();
            let mut ctx = context();
            let mut request = request(ZodiacType::Tropical);
            let flags = if topocentric {
                request.perspective = Perspective::Topocentric;
                request.observer = Some((12.0, 41.0, 0.0));
                ctx = ctx.with_observer(Observer::new(12.0, 41.0, 0.0).unwrap());
                FLG_SWIEPH | FLG_SPEED | libephemeris_core::constants::FLG_TOPOCTR
            } else {
                FLG_SWIEPH | FLG_SPEED | FLG_TRUEPOS
            };
            let fetches = std::sync::atomic::AtomicUsize::new(0);
            let fetch = |command: &str, day: f64| {
                fetches.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                vector(command, day)
            };
            let expected = if topocentric {
                crate::backend::libephemeris::horizons_test_input::seeded_position(
                    serving(&ctx),
                    request.julian_day,
                    4,
                    flags,
                    true,
                    &fetch,
                )
                .expect_err("TOP without native registry must retain its fallback refusal")
            } else {
                libephemeris_core::positions::calc_horizons_ut(
                    serving(&ctx),
                    request.julian_day,
                    4,
                    flags,
                )
                .expect_err("cold sealed cache must refuse before HTTP")
            };
            assert_eq!(fetches.load(std::sync::atomic::Ordering::Relaxed), 0);
            *backend.horizons_context.as_ref().unwrap().lock().unwrap() = Some(ctx);
            let token = backend.start_tracing();
            trace::try_record(4, "previous body source").unwrap();
            trace::try_record(900, "parent marker").unwrap();
            let before = backend.trace_results().unwrap();
            let actual = backend.position(&request);
            let after = backend.trace_results().unwrap();
            let reset = backend.reset_tracing(token);
            assert!(reset);
            assert_eq!(before, after, "failed query changed parent trace records");
            let actual = actual.expect_err("native refusal must remain a failure");
            let expected = super::super::map_leb_error("position", request.julian_day, expected);
            assert_eq!(format!("{actual:?}"), format!("{expected:?}"));
        }
    }

    fn equatorial_request() -> crate::backend::EquatorialRequest {
        crate::backend::EquatorialRequest {
            julian_day: 2_451_545.0,
            body: BodyId(4),
            point: AstrologicalPoint::Mars,
            perspective: Perspective::TrueGeocentric,
            observer: None,
            planetocentric_center: None,
        }
    }

    #[test]
    fn horizons_typed_equatorial_preserves_native_words_source_and_parent_trace() {
        use crate::backend::EquatorialService;

        let backend = backend();
        let mut ctx = context();
        let _ = ctx.set_sidereal_mode(libephemeris_core::constants::SIDM_LAHIRI, 0.0, 0.0);
        let request = equatorial_request();
        // Equatorial coordinates remain tropical even on a sidereal context.
        let flags = FLG_SWIEPH | FLG_SPEED | FLG_TRUEPOS | FLG_EQUATORIAL;
        let (expected, expected_events) = trace::capture_events(|| {
            crate::backend::libephemeris::horizons_test_input::seeded_position(
                serving(&ctx),
                request.julian_day,
                4,
                flags,
                true,
                &vector,
            )
            .unwrap()
        });
        assert!(expected_events.iter().any(|event| matches!(event,
            TraceEvent::Record { body: 4, source } if source == "Horizons")));
        *backend.horizons_context.as_ref().unwrap().lock().unwrap() = Some(ctx);
        let token = backend.start_tracing();
        trace::try_record(900, "parent marker").unwrap();
        let (full, full_events) = trace::capture_events(|| backend.equatorial_full(&request));
        let (simple, simple_events) = trace::capture_events(|| backend.equatorial(&request));
        let recorded = backend.trace_results().unwrap();
        let reset = backend.reset_tracing(token);
        let full = full.expect("typed equatorial must consume the native remote UT entry");
        let simple = simple.unwrap();
        assert!(
            reset,
            "equatorial acquisition replaced its parent trace token"
        );
        assert_eq!(
            recorded.get(&900).map(String::as_str),
            Some("parent marker")
        );
        assert_eq!(recorded.get(&4).map(String::as_str), Some("Horizons"));
        assert!(
            full_events == expected_events,
            "full equatorial changed native trace order"
        );
        assert!(
            simple_events == expected_events,
            "simple projection acquired more than once"
        );
        assert!(
            [
                full.right_ascension,
                full.declination,
                full.distance,
                full.ra_speed,
                full.dec_speed,
                full.distance_speed
            ]
            .map(f64::to_bits)
                == expected.0.map(f64::to_bits),
            "equatorial transport changed native words"
        );
        assert_eq!(full.source, EphemerisSource::Other);
        assert!(full.source_is_requested);
        assert_eq!(
            simple.right_ascension.to_bits(),
            full.right_ascension.to_bits()
        );
        assert_eq!(simple.declination.to_bits(), full.declination.to_bits());
        assert!(!trace::is_active());
        let before = trace::get_trace_results();
        let direct = backend.equatorial_full(&request).unwrap();
        assert!(
            direct == full,
            "direct query did not retain the same native cache"
        );
        assert!(!trace::is_active());
        assert_eq!(trace::get_trace_results(), before);
    }

    #[test]
    fn horizons_typed_equatorial_preserves_sealed_and_native_topocentric_errors() {
        use crate::backend::EquatorialService;

        for topocentric in [false, true] {
            let backend = backend();
            let mut ctx = context();
            let mut request = equatorial_request();
            let flags = if topocentric {
                request.perspective = Perspective::Topocentric;
                request.observer = Some((12.0, 41.0, 0.0));
                ctx = ctx.with_observer(Observer::new(12.0, 41.0, 0.0).unwrap());
                FLG_SWIEPH | FLG_SPEED | FLG_EQUATORIAL | libephemeris_core::constants::FLG_TOPOCTR
            } else {
                FLG_SWIEPH | FLG_SPEED | FLG_EQUATORIAL | FLG_TRUEPOS
            };
            let fetches = std::sync::atomic::AtomicUsize::new(0);
            let fetch = |command: &str, day: f64| {
                fetches.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                vector(command, day)
            };
            let expected = if topocentric {
                crate::backend::libephemeris::horizons_test_input::seeded_position(
                    serving(&ctx),
                    request.julian_day,
                    4,
                    flags,
                    true,
                    &fetch,
                )
                .expect_err("TOP without native registry must preserve its native refusal")
            } else {
                libephemeris_core::positions::calc_horizons_ut(
                    serving(&ctx),
                    request.julian_day,
                    4,
                    flags,
                )
                .expect_err("cold sealed cache must refuse without HTTP")
            };
            assert_eq!(fetches.load(std::sync::atomic::Ordering::Relaxed), 0);
            *backend.horizons_context.as_ref().unwrap().lock().unwrap() = Some(ctx);
            let token = backend.start_tracing();
            trace::try_record(4, "previous body source").unwrap();
            trace::try_record(900, "parent marker").unwrap();
            let before = backend.trace_results().unwrap();
            let full = backend.equatorial_full(&request);
            let simple = backend.equatorial(&request);
            let after = backend.trace_results().unwrap();
            let reset = backend.reset_tracing(token);
            assert!(reset);
            assert_eq!(before, after, "native refusal changed parent trace records");
            let expected = super::super::map_leb_error("equatorial", request.julian_day, expected);
            assert_eq!(
                format!("{:?}", full.expect_err("full query must retain refusal")),
                format!("{expected:?}")
            );
            assert_eq!(
                format!(
                    "{:?}",
                    simple.expect_err("simple query must retain refusal")
                ),
                format!("{expected:?}")
            );
        }
    }
}
