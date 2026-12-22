//! Typed orchestration over the existing experimental raw fixed-star services.
use super::events::StarBatchPolicy;
use crate::backend::libephemeris::{
    DeferredStarTrace, LibEphemerisBackend, RawStarError, RawStarPlace,
};
use crate::{
    KerykeionError,
    backend::{
        session::configuration::PositionConfiguration,
        stars::{self as policy, StarBatchBackend, StarBatchFailure, StarBatchPlan},
    },
};
use libephemeris_core::constants::{FLG_SIDEREAL, FLG_TOPOCTR, SIDBIT_ECL_T0, SIDBIT_SSY_PLANE};
use libephemeris_core::sidereal::{
    SIDBIT_PROJECTION_SUPPRESS_MODES, SiderealSelection, is_fixed_epoch_request,
};

/// Preserve the native branch and the caller's per-star error policy.
impl StarBatchBackend for LibEphemerisBackend {
    type Error = RawStarError;

    fn delegated(&self, flags: i32) -> bool {
        if flags & FLG_TOPOCTR != 0 {
            return true;
        }
        if flags & FLG_SIDEREAL == 0 {
            return false;
        }
        // Reuse the SDK's stored-mode normalization without admitting a
        // serving context. The raw setter has already delivered its warnings.
        let mut selection = SiderealSelection::unset();
        if let Some((mode, epoch, offset)) = self.raw_sidereal {
            let _ = selection.set_sidereal_mode(mode, epoch, offset);
        }
        is_fixed_epoch_request(flags, selection.mode())
            || (selection.bits() & (SIDBIT_ECL_T0 | SIDBIT_SSY_PLANE) != 0
                && !SIDBIT_PROJECTION_SUPPRESS_MODES.contains(&selection.mode()))
    }

    fn lookup(&self, query: &str) -> std::result::Result<(), RawStarError> {
        Self::fixed_star_query_v1(query).map(|_| ())
    }
    fn missing(&self, error: &RawStarError) -> bool {
        matches!(error, RawStarError::NotFound { .. })
    }
    /// Delegated entries can skip public stellar errors, not transport failures.
    fn skip_single(&self, error: &RawStarError) -> bool {
        matches!(
            error,
            RawStarError::NotFound { .. } | RawStarError::MissingObserver | RawStarError::Range(_)
        )
    }
    /// Delegate per-slot skipping to the SDK without swallowing batch errors.
    fn fast(
        &self,
        queries: &[&str],
        day: f64,
        flags: i32,
        skip_errors: bool,
    ) -> std::result::Result<Vec<Option<RawStarPlace>>, RawStarError> {
        let policy = if skip_errors {
            StarBatchPolicy::SkipErrors
        } else {
            StarBatchPolicy::Strict
        };
        self.star_batch(queries, day, flags, policy)
    }
    fn single(
        &self,
        query: &str,
        day: f64,
        flags: i32,
    ) -> std::result::Result<RawStarPlace, RawStarError> {
        let trace = DeferredStarTrace::begin();
        let place = self.fixstar_ut_raw(query, day, flags)?;
        let (query_id, _) = Self::fixed_star_query_v1(query)?;
        trace
            .publish_for_query(query_id)
            .map_err(RawStarError::Calculation)?;
        Ok(place)
    }
    fn wrong_count(&self) -> RawStarError {
        RawStarError::Calculation(KerykeionError::InternalError(
            "native batch transport returned a different slot count".into(),
        ))
    }
}

impl LibEphemerisBackend {
    /// Admit v1 batch keys in this invocation's captured native frame.
    /// Only immutable lookup/configuration metadata is read: empty/all-missing
    /// plans do not need an open clock/provider. Native miss/grammar failures
    /// retain their original query. No positional read or alternative entry runs.
    pub fn prepare_facade_star_batch(
        &mut self,
        queries: &[String],
        flags: i32,
        skip_errors: bool,
        configuration: &PositionConfiguration,
    ) -> std::result::Result<StarBatchPlan, StarBatchFailure<RawStarError>> {
        self.with_facade_configuration(configuration, |owner| {
            policy::prepare_star_batch(owner, queries, flags, skip_errors)
        })
    }

    /// Execute the existing experimental fast/single services in one captured
    /// frame. UT days and full raw slots keep their native units/flags; complete
    /// success publishes only actual star records. Errors discard pending trace
    /// records. No retry, fallback, new calculation or qualification is added.
    pub fn execute_facade_star_batch(
        &mut self,
        plan: StarBatchPlan,
        day: f64,
        flags: i32,
        configuration: &PositionConfiguration,
    ) -> std::result::Result<Vec<Option<RawStarPlace>>, StarBatchFailure<RawStarError>> {
        self.with_facade_configuration(configuration, |owner| {
            let trace = DeferredStarTrace::begin();
            let result = policy::execute_star_batch(owner, plan, day, flags)?;
            trace.publish().map_err(|error| StarBatchFailure {
                query: None,
                error: RawStarError::Calculation(error),
            })?;
            Ok(result)
        })
    }
}
