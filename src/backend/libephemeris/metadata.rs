//! Real bound-image metadata and isolated native trace scopes.
//!
//! Metadata describes the image/context actually serving, not the directory's
//! potential contents. Review means an explicitly requested strict snapshot
//! digest match, never filename recognition or scientific acceptance.
//! Trace labels come from successful native calls;
//! parent maps are restored through public hooks without restarting their
//! generation token. No downloads, synthetic coverage or substitute engines.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::marker::PhantomData;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::backend::diagnostics::{
    BodyCoverage, CalculationModeStatus, CoverageService, DiagnosticsService, EngineDiagnostics,
    LebCalculationMode, LebInventory, LebInventoryService, TraceScope, TraceService,
};
use crate::backend::{DataIdentityService, EngineId, PreparationScope};
use crate::foundation::error::{KerykeionError, Result};
use libephemeris_core::{leb, trace};

use super::{ContextAdmissionError, LEB_MODE_ENV, LibEphemerisBackend, map_body, serving};

/// Native descriptive body-name tables, without a position or data owner.
///
/// Names and identifiers come from the published dispatch and satellite tables.
/// Separate maps preserve Python hash/equality and branch order in the binding;
/// an identifier/name establishes no calculation channel or scientific support.
pub struct PlanetNameMetadata {
    /// Base body identifiers/names in source dictionary insertion order.
    pub base_names: Vec<(i32, &'static str)>,
    /// Six built-in asteroid numbers/names; keys exclude the asteroid offset.
    pub builtin_asteroid_names: Vec<(i32, &'static str)>,
    /// Native legacy moon identifier to NAIF satellite identifier pairs.
    pub moon_naif: &'static [(i32, i32)],
    /// Native legacy moon identifier to descriptive name pairs.
    pub moon_names: &'static [(i32, &'static str)],
    /// Integer base added to a numbered asteroid identifier, with no units.
    pub asteroid_offset: i32,
    /// Integer base added to a canonical NAIF moon identifier, with no units.
    pub moon_offset: i32,
}

impl LibEphemerisBackend {
    /// Read the native descriptive name for a dimensionless body identifier.
    ///
    /// The SDK owns planet, numbered asteroid and satellite alias lookup.
    /// Unknown selectors return empty text. This lookup requires no open
    /// calculation owner, ephemeris file or network access.
    pub fn planet_name(body: i32) -> String {
        libephemeris_core::native::get_planet_name(body)
    }

    /// Read actual native name tables without opening data or calculating places.
    ///
    /// Dispatch names precede six built-in asteroid aliases, then the caller's
    /// exotic/moon branch. Satellite pairs retain native order and identifiers.
    /// There are no epochs, astronomical units, errors or trace records. These
    /// are descriptive tables, independent of an open calculation owner.
    pub fn planet_name_metadata() -> PlanetNameMetadata {
        use libephemeris_core::constants::*;
        let ids = [
            SUN,
            MOON,
            MERCURY,
            VENUS,
            MARS,
            JUPITER,
            SATURN,
            URANUS,
            NEPTUNE,
            PLUTO,
            MEAN_NODE,
            TRUE_NODE,
            MEAN_APOG,
            OSCU_APOG,
            INTP_APOG,
            INTP_PERG,
            EARTH,
            ISIS,
            NIBIRU,
            HARRINGTON,
            NEPTUNE_LEVERRIER,
            NEPTUNE_ADAMS,
            PLUTO_LOWELL,
            PLUTO_PICKERING,
            CUPIDO,
            HADES,
            ZEUS,
            KRONOS,
            APOLLON,
            ADMETOS,
            VULKANUS,
            POSEIDON,
            VULCAN,
            WHITE_MOON,
            PROSERPINA,
            WALDEMATH,
            CHIRON,
            PHOLUS,
            CERES,
            PALLAS,
            JUNO,
            VESTA,
        ];
        let builtins = [
            (1, CERES),
            (2, PALLAS),
            (3, JUNO),
            (4, VESTA),
            (2060, CHIRON),
            (5145, PHOLUS),
        ];
        PlanetNameMetadata {
            base_names: ids
                .into_iter()
                .map(|id| (id, libephemeris_core::positions::planet_name(id)))
                .collect(),
            builtin_asteroid_names: builtins
                .into_iter()
                .map(|(number, id)| (number, libephemeris_core::positions::planet_name(id)))
                .collect(),
            moon_naif: &libephemeris_core::planetary_moons::MOON_NAIF_PAIRS,
            moon_names: &libephemeris_core::planetary_moons::MOON_NAME_PAIRS,
            asteroid_offset: AST_OFFSET,
            moon_offset: PLMOON_OFFSET,
        }
    }

    /// Read a native exotic minor body's public display name, or empty text.
    ///
    /// An i32 body identifier queries the published registry metadata; its
    /// internal asteroid-disambiguation suffix is removed natively. No epoch,
    /// image, clock, position, trace or error applies. A name is descriptive and
    /// does not prove the selected data/model supports calculating that body.
    pub fn exotic_body_name(body: i32) -> &'static str {
        libephemeris_core::hypothetical::exotic_display_name(body)
    }
}

/// Source startup grammar: default LEB, Python whitespace trim then lowercase.
/// Returns the parsed mode: `leb` and `auto` bind their LEB images. Raw and
/// center-free typed Auto positions have a separate lazy local continuation;
/// this constructor does not open that SPK or enable an absent-local remote leg.
/// Invalid names are configuration errors. Modes outside this explicit-file
/// domain (`skyfield`, `horizons`) are capability errors here; their discovery
/// constructors own separate contexts, never a substituted LEB image.
/// Explicit-file construction bypasses environment.
pub(super) fn validate_bound_mode(input: Option<&str>) -> Result<LebCalculationMode> {
    let mode = parse_calculation_mode(input)?;
    match mode {
        LebCalculationMode::Leb | LebCalculationMode::Auto => Ok(mode),
        _ => Err(KerykeionError::UnsupportedCapability {
            operation: format!("LibEphemeris calculation mode '{}'", mode.as_str()),
            reason: "this bound-image adapter has no skyfield/horizons provider composition (non_leb_leg_wiring); requested mode is not substituted".to_owned(),
        }),
    }
}

/// Parse the original startup spelling without choosing or opening a provider.
fn parse_calculation_mode(input: Option<&str>) -> Result<LebCalculationMode> {
    let normalized = input
        .unwrap_or("leb")
        .trim_matches(|c: char| c.is_whitespace() || ('\u{001c}'..='\u{001f}').contains(&c))
        .to_lowercase();
    let mode = LebCalculationMode::parse(&normalized).map_err(|_| KerykeionError::InvalidConfiguration(
        format!("Invalid {LEB_MODE_ENV}={normalized:?}. Must be one of ('leb', 'auto', 'skyfield', 'horizons').")))?;
    Ok(mode)
}

/// Admit setup modes with an owned image, native registry or remote client.
/// Explicit LEB-file constructors keep their original bound-image domain;
/// directory discovery additionally owns NativeJpl and Horizons setup. Each
/// operation still enforces its actual provider capability domain.
pub(super) fn validate_setup_mode(input: Option<&str>) -> Result<LebCalculationMode> {
    // Discovery owns a provider for every parsed mode. Only explicit-image
    // construction needs the narrower domain enforced by validate_bound_mode.
    parse_calculation_mode(input)
}

/// Isolated thread-local trace guard. A nested scope clears only the parent's
/// entries, NOT its active generation; Drop reinstates the exact map through
/// public restore hooks. An outer scope owns a fresh token and resets it.
/// The Rc marker prevents moving a live guard to another thread. Guards must
/// be dropped in stack order, without externally restarting/resetting tracing.
struct NativeTraceScope {
    /// Saved enclosing map when tracing was already active.
    parent: Option<BTreeMap<i32, String>>,
    /// Owned session token only when this scope activated tracing.
    token: Option<u64>,
    /// Restoration is thread-local; a guard must not cross threads.
    thread_bound: PhantomData<Rc<()>>,
}

/// Own same-thread public scopes in stack order, including thread shutdown.
/// Tokens have no units; guards restore only real previously recorded labels.
/// Dropping pops inner guards first. Producer TLS must initialize before this
/// registry so restore hooks remain usable during its destruction.
struct PublicTraceScopes {
    /// Active token/guard pairs, with the innermost scope last.
    stack: Vec<(u64, NativeTraceScope)>,
}

impl Drop for PublicTraceScopes {
    /// Close any abandoned scopes from inner to outer on the opening thread.
    /// No label is synthesized and no scope can cross a thread boundary.
    fn drop(&mut self) {
        while self.stack.pop().is_some() {}
    }
}

/// Opaque tokens must be distinct across threads even though scopes stay local.
/// Allocation conveys identity only, so it does not order trace data.
static PUBLIC_TRACE_GENERATION: AtomicU64 = AtomicU64::new(0);

thread_local! {
    /// Opaque consumer tokens with owned guards, in same-thread scope order.
    static PUBLIC_TRACE_SCOPES: RefCell<PublicTraceScopes> = {
        // Every first access, including a stale reset, initializes the producer
        // channels before this registry can own guards or register its drop.
        let _ = trace::capture_events(|| ());
        let _ = trace::is_active();
        RefCell::new(PublicTraceScopes { stack: Vec::new() })
    };
    /// Pending real star records for same-thread nested batch calculations.
    static DEFERRED_STAR_RECORDS: RefCell<Vec<Vec<(i32, String)>>> = const { RefCell::new(Vec::new()) };
}

/// Defer real fixed-star trace records until a batch or one slot completes.
///
/// Begin before native acquisitions, then publish only after successful output
/// construction. Dropping discards pending star records, leaving public trace
/// scopes/generation and unrelated body records untouched. Nested publications
/// feed the outer pending batch. Records retain actual identifiers/source labels;
/// this guard performs no calculation or provenance inference. It is synchronous,
/// same-thread and stack-ordered; it does not isolate unrelated native clients.
pub struct DeferredStarTrace {
    /// Depth of this owned pending-record scope, cleared after publication.
    depth: Option<usize>,
    /// Producer trace state and pending records belong to the opening thread.
    thread_bound: PhantomData<Rc<()>>,
}

impl DeferredStarTrace {
    /// Open an empty pending-star scope without altering the active public trace.
    /// No epoch/data or source value is needed; the guard must remain on-thread.
    pub fn begin() -> Self {
        let depth = DEFERRED_STAR_RECORDS.with(|records| {
            let mut records = records.borrow_mut();
            records.push(Vec::new());
            records.len()
        });
        Self {
            depth: Some(depth),
            thread_bound: PhantomData,
        }
    }

    /// Publish completed native star records to the parent batch or live trace.
    ///
    /// Pop only the top owned scope, then forward original identifiers/labels in
    /// acquisition order. Inactive tracing stays inactive. Out-of-order use is
    /// an internal error rather than invented provenance; Drop discards errors.
    pub fn publish(mut self) -> Result<()> {
        let pending = self.take_pending()?;
        for (id, source) in pending {
            record_fixed_star_success(id, &source);
        }
        Ok(())
    }

    /// Associate a delegated query with its callback's actual native star source.
    ///
    /// The caller supplies the native resolver's original query identifier.
    /// Preserve the callback result separately; source batch tracing keys that
    /// original query even when a callback acquired another star. Only the last
    /// actual completed native star supplies the label. Without such an
    /// acquisition, publish no fabricated/default source. This is query metadata,
    /// not certification that the callback's place represents that identifier.
    pub fn publish_for_query(mut self, query_id: i32) -> Result<()> {
        let pending = self.take_pending()?;
        if let Some((_, source)) = pending.last() {
            record_fixed_star_success(query_id, source);
        }
        Ok(())
    }

    /// Take only this top owned record buffer before forwarding its real labels.
    /// Clear ownership so Drop cannot pop twice; stack mismatches remain errors.
    fn take_pending(&mut self) -> Result<Vec<(i32, String)>> {
        DEFERRED_STAR_RECORDS.with(|records| {
            let mut records = records.borrow_mut();
            if self.depth != Some(records.len()) {
                return Err(KerykeionError::InternalError(
                    "fixed-star batch trace scopes must publish in stack order".into(),
                ));
            }
            self.depth = None;
            Ok(records.pop().expect("owned pending-star scope exists"))
        })
    }
}

impl Drop for DeferredStarTrace {
    /// Discard an uncommitted top scope after an error, cancellation or unwind.
    /// Existing public traces and non-star records are never cleared or rebuilt.
    fn drop(&mut self) {
        if let Some(depth) = self.depth.take() {
            DEFERRED_STAR_RECORDS.with(|records| {
                let mut records = records.borrow_mut();
                if records.len() == depth {
                    records.pop();
                }
            });
        }
    }
}

/// Forward actual SDK star records only after the entire operation succeeds.
/// The temporary native scope restores the enclosing trace on error/unwind.
/// Labels are read from completed acquisitions, never inferred from the engine.
pub(crate) fn with_star_records<T, E>(
    ids: &[i32],
    operation: impl FnOnce() -> std::result::Result<T, E>,
) -> std::result::Result<T, E> {
    // SDK scalar calls record independently. Their private invocation must not
    // publish partial/duplicate public star callbacks before the group succeeds.
    let ((result, records), _) = trace::capture_events(|| {
        let scope = NativeTraceScope::open();
        let result = operation();
        let records = result.as_ref().ok().map(|_| trace::get_trace_results());
        drop(scope);
        (result, records)
    });
    if let Some(records) = records {
        for id in ids {
            if let Some(source) = records.get(id) {
                record_fixed_star_success(*id, source);
            }
        }
    }
    result
}

/// Record an actual completed star, buffering it only within a native batch.
/// Identifiers and source labels come from serving, not catalog/name inference.
pub(crate) fn record_fixed_star_success(id: i32, source: &str) {
    DEFERRED_STAR_RECORDS.with(|records| {
        if let Some(pending) = records.borrow_mut().last_mut() {
            pending.push((id, source.to_owned()));
        } else {
            trace::record(id, source);
        }
    });
}

impl NativeTraceScope {
    /// Open an empty isolated scope while preserving the enclosing generation.
    /// No source label is recorded here; only successful serving calls do so.
    fn open() -> Self {
        let (parent, token) = if trace::is_active() {
            let parent = trace::get_trace_results();
            for id in parent.keys() {
                trace::restore_record(*id, (false, None));
            }
            (Some(parent), None)
        } else {
            (None, Some(trace::start_tracing()))
        };
        Self {
            parent,
            token,
            thread_bound: PhantomData,
        }
    }
}

impl TraceScope for NativeTraceScope {}

impl Drop for NativeTraceScope {
    /// Restore an enclosing scope or deactivate the owned outer token,
    /// including early errors and unwinding. No successful call is invented.
    fn drop(&mut self) {
        if let Some(parent) = self.parent.take() {
            for id in trace::get_trace_results().keys() {
                trace::restore_record(*id, (false, None));
            }
            for (id, source) in parent {
                trace::restore_record(id, (true, Some(source)));
            }
        } else if let Some(token) = self.token.take() {
            trace::reset_tracing(token);
        }
    }
}

impl DiagnosticsService for LibEphemerisBackend {
    fn engine(&self) -> EngineId {
        EngineId::LibEphemeris
    }

    /// Native instance mode, selected precision tier and effective network gate.
    /// The compiled library version remains available before data acquisition and
    /// after close. Closed identity/tier report the preserved request, never stale
    /// resources as actively serving.
    fn diagnostics(&self) -> EngineDiagnostics {
        let closed = EngineDiagnostics {
            engine: EngineId::LibEphemeris,
            engine_version: Self::library_version().map(str::to_owned),
            identity: self.lifecycle.closed_data_identity(),
            mode: CalculationModeStatus::LibEphemeris {
                mode: self.lifecycle.requested_mode(),
                precision_tier: self.lifecycle.closed_precision_tier().to_owned(),
                network_policy: self.lifecycle.effective_network_policy_name().to_owned(),
            },
        };
        if !self.lifecycle.is_serving() {
            return closed;
        }
        // Serving was just confirmed, so the context binds; if the
        // lifecycle ever disagrees, report the closed state rather than a
        // stale serving snapshot.
        let context = if self.runtime.is_some() {
            self.configured_runtime_context().and_then(|context| {
                context.ok_or_else(|| self.lifecycle.closed_serving_error("native configuration"))
            })
        } else if self.lifecycle.requested_mode() == LebCalculationMode::Horizons {
            self.horizons_context_snapshot()
        } else {
            self.base_context()
        };
        let Ok(ctx) = context else {
            return closed;
        };
        EngineDiagnostics {
            engine: EngineId::LibEphemeris,
            engine_version: Self::library_version().map(str::to_owned),
            identity: self.data_identity(),
            mode: CalculationModeStatus::LibEphemeris {
                mode: self.lifecycle.requested_mode(),
                precision_tier: ctx.tier().as_name().to_owned(),
                network_policy: self.lifecycle.effective_network_policy_name().to_owned(),
            },
        }
    }
}

impl LebInventoryService for LibEphemerisBackend {
    fn engine(&self) -> EngineId {
        EngineId::LibEphemeris
    }

    fn leb_inventory(&self) -> Option<LebInventory> {
        Some(
            self.facade_leb_inventory()
                .unwrap_or_else(|message| LebInventory {
                    ready: false,
                    files: Vec::new(),
                    body_count: None,
                    error: Some(KerykeionError::BackendFailure(message).to_string()),
                }),
        )
    }
}

impl LibEphemerisBackend {
    /// Actual bound containers only, never arbitrary directory contents.
    /// Body count is the unique indexed-id union (duplicate constituents do not
    /// inflate it). A failed present channel is not unsupported absence.
    /// NativeJpl and Horizons owners are not LEB containers and report not ready with
    /// no files. After `close` the closed inventory is reported (not ready,
    /// no files),
    /// never a stale bound set.
    ///
    /// # Errors
    ///
    /// Returns the SDK's message for an unavailable or invalid configured LEB file, which
    /// the Python facade exposes as a public data error.
    pub fn facade_leb_inventory(&self) -> std::result::Result<LebInventory, String> {
        if matches!(
            self.lifecycle.requested_mode(),
            LebCalculationMode::Skyfield | LebCalculationMode::Horizons
        ) {
            return Ok(LebInventory {
                ready: false,
                files: Vec::new(),
                body_count: None,
                error: None,
            });
        }
        if !self.lifecycle.is_serving() {
            return Ok(self.lifecycle.closed_inventory());
        }
        let context = if self.runtime.is_some() {
            match self.base_context_observed() {
                Ok(context) => Some(context),
                Err(ContextAdmissionError::LebDataUnavailable(message)) => return Err(message),
                Err(ContextAdmissionError::Calculation(error)) => {
                    return Ok(LebInventory {
                        ready: false,
                        files: Vec::new(),
                        body_count: None,
                        error: Some(error.to_string()),
                    });
                }
            }
        } else {
            None
        };
        let images: Vec<_> = if let Some(context) = &context {
            context
                .leb_files()
                .iter()
                .map(|image| (image.path(), image, false))
                .collect()
        } else {
            self.bound_images().collect()
        };
        let mut files = Vec::new();
        let mut bodies = BTreeSet::new();
        for (path, image, reviewed) in images {
            let index = match image.index() {
                Ok(index) => index,
                Err(error) => {
                    return Ok(LebInventory {
                        ready: false,
                        files,
                        body_count: None,
                        error: Some(format!("LEB inventory: {error:?}")),
                    });
                }
            };
            let info = leb::inspect_index(path, Some(image.len() as u64), reviewed, index);
            files.push(info.path().to_owned());
            bodies.extend(index.bodies().iter().map(|entry| entry.body_id()));
        }
        Ok(LebInventory {
            ready: true,
            files,
            body_count: Some(bodies.len() as u64),
            error: None,
        })
    }
}

/// Planet-center corrections retain the underlying coefficient row's bounds.
/// Strip only that wrapper for inventory; never widen coverage to the SPK.
fn stored_coverage_index(
    provider: serving::BoundProvider<'_>,
    active: libephemeris_core::context::Tier,
) -> libephemeris_core::errors::Result<libephemeris_core::leb::TieredIndex<'_>> {
    match provider {
        serving::BoundProvider::Tiered(index) => Ok(index),
        serving::BoundProvider::Composite(index) => {
            libephemeris_core::leb::TieredIndex::new(vec![(
                super::lifecycle::leb_tier_of(active),
                index,
            )])
        }
        serving::BoundProvider::WithCenters(inner, _) => stored_coverage_index(*inner, active),
    }
}

/// Owned native dispatch metadata; no body/date coverage outcome is retained.
pub(super) type PreparedCoverage = std::sync::Arc<leb::TieredIndex<'static>>;

impl LibEphemerisBackend {
    /// Reuse immutable cumulative file priority and coefficient directories.
    ///
    /// Acquisition uses the same admitted images, order and active tier as a
    /// fresh native index. Failed preparation remains retryable. The returned
    /// owner releases the mutex before each date lookup and file/review callback.
    fn prepared_coverage_index(
        &self,
        active: libephemeris_core::context::Tier,
    ) -> Option<PreparedCoverage> {
        self.lifecycle.require_bound("native coverage").ok()?;
        // Retaining dispatch must not bypass the original closed-image gate.
        if self.bound_images().any(|(_, image, _)| image.is_closed()) {
            return None;
        }
        let mut prepared = self.coverage_index.lock().ok()?;
        if let Some(index) = prepared.as_ref() {
            return Some(index.clone());
        }
        let provider = serving::provider_from_images(
            self.bound_images().map(|(path, image, _)| (path, image)),
            active,
            false,
        )
        .ok()?;
        let index = std::sync::Arc::new(stored_coverage_index(provider, active).ok()?);
        *prepared = Some(index.clone());
        Some(index)
    }
}

/// Projects the stored interval without attributing a tier's review to an unserved date.
///
/// The SDK can retain the priority file's review flag on a union with no selected
/// image. Its Julian-day bounds still describe the inventory. Only an identified
/// serving file can establish the precision of the requested epoch.
fn serving_coverage(mut window: BodyCoverage, data_file: Option<&str>) -> BodyCoverage {
    if data_file.is_none() {
        window.reviewed = false;
        window.precision_class = leb::PrecisionClass::UnverifiedLocal.as_str().to_owned();
    }
    window
}

impl CoverageService for LibEphemerisBackend {
    fn engine(&self) -> EngineId {
        EngineId::LibEphemeris
    }

    /// Advisory stored coefficient bounds, never a file-global substitute.
    /// Cumulative setups select the source's date-aware per-body tier/file;
    /// outside all intervals they report its unlabeled union. Explicit single-
    /// tier setups retain their own row. Fictitious/missing bodies remain None.
    /// Stored JD (TT physical states) is copied raw: no Delta-T conversion or
    /// apparent-place light-time padding/gating of requested-UT calculations.
    fn body_coverage(&self, body_id: i32, julian_day: f64) -> Option<BodyCoverage> {
        if matches!(
            self.lifecycle.requested_mode(),
            LebCalculationMode::Skyfield | LebCalculationMode::Horizons
        ) {
            return None;
        }
        let native = map_body(body_id)?;
        if self.runtime.is_some() {
            let context = self.base_context().ok()?;
            if context.mode() != libephemeris_core::context::ProviderMode::SealedLeb
                || !self.matches_bound_leb(context.leb_files())
            {
                let coverage = libephemeris_core::config::data::stored_body_coverage(
                    context.leb_files(),
                    native,
                    Some(julian_day),
                )
                .ok()??;
                return Some(serving_coverage(
                    BodyCoverage {
                        jd_start: coverage.jd_start,
                        jd_end: coverage.jd_end,
                        precision_class: coverage.precision_class,
                        reviewed: coverage.reviewed,
                    },
                    coverage.data_file.as_deref(),
                ));
            }
        }
        let coverage = if let Some(active) = self.cumulative_tier {
            use libephemeris_core::leb::{ServingFile, file_tier};
            let tiered = self.prepared_coverage_index(active)?;
            tiered.coverage_record(native, Some(julian_day), |tier, position| {
                self.bound_images()
                    .filter(|(path, _, _)| {
                        file_tier(path.rsplit(['/', '\\']).next().unwrap_or(path)) == Some(tier)
                    })
                    .nth(position)
                    .map(|(path, _, reviewed)| ServingFile {
                        path: Some(path),
                        reviewed,
                    })
            })?
        } else {
            self.bound_images().find_map(|(path, image, reviewed)| {
                image
                    .index()
                    .ok()?
                    .coverage_record(native, Some(path), reviewed)
            })?
        };
        Some(serving_coverage(
            BodyCoverage {
                jd_start: coverage.jd_start(),
                jd_end: coverage.jd_end(),
                precision_class: coverage.precision_class().as_str().to_owned(),
                reviewed: coverage.reviewed(),
            },
            coverage.data_file(),
        ))
    }
}

impl TraceService for LibEphemerisBackend {
    fn engine(&self) -> EngineId {
        EngineId::LibEphemeris
    }

    /// Actual producer trace snapshot. A present but inactive/empty channel
    /// reports `Some(empty)`; it is not the unsupported-channel `None` arm.
    fn trace_results(&self) -> Option<BTreeMap<i32, String>> {
        Some(trace::get_trace_results())
    }

    /// Isolate the trace and restore its parent on Drop without changing a
    /// parent's native token. Thread-bound, synchronous nested-scope lifetime;
    /// not independent async-task context isolation on a shared thread.
    fn begin_trace_scope(&self) -> Option<Box<dyn TraceScope + '_>> {
        self.owned_trace_scope()
    }
}

impl LibEphemerisBackend {
    /// Optional preparation hook retained for public service callers.
    ///
    /// The current primary SDK owns preparation within its calculation entry;
    /// it exposes no external preparation guard. No consumer scope is required.
    pub fn owned_preparation_scope(&self) -> Option<Box<dyn PreparationScope>> {
        None
    }

    /// Own native trace restoration without borrowing the backend across callbacks.
    /// Source labels come only from successful SDK reads. Nested scopes retain
    /// their parent's generation; Drop restores it after success or unwinding.
    pub fn owned_trace_scope(&self) -> Option<Box<dyn TraceScope>> {
        Some(Box::new(NativeTraceScope::open()))
    }

    /// Open a native per-call source-trace scope, returning its generation token.
    ///
    /// Purpose: project the producer's thread-local `{body_id: source}` trace channel to the
    /// Python boundary so direct callers can attribute served positions to their data source
    /// without casting a full subject.
    ///
    /// Method and order: open an empty native scope, preserving an enclosing map and its
    /// producer generation through public restore hooks. Only successful serving calls
    /// record labels. Pass the returned consumer token to [`Self::reset_tracing`] on the
    /// same thread, in stack order, to restore the parent map.
    ///
    /// Units and domain: the token is an opaque process-wide scope identifier.
    ///
    /// Errors: ordinary opening cannot fail. Exhausting all `u64` token identities
    /// panics instead of aliasing a live token; stale/foreign reset reports `false`.
    ///
    /// Limitations: the channel is thread-local and synchronous; a guard must not cross
    /// threads. Reset scopes in stack order; external producer restart/reset during a
    /// live scope is unsupported. Tokens do not confer cross-client isolation.
    pub fn start_tracing(&self) -> u64 {
        let token = PUBLIC_TRACE_GENERATION
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |generation| {
                generation.checked_add(1)
            })
            .expect("trace token space exhausted")
            + 1;
        // The registry initializer admits every producer TLS prerequisite,
        // including when a stale reset accessed the registry before this call.
        let scope = NativeTraceScope::open();
        PUBLIC_TRACE_SCOPES.with(|scopes| {
            scopes.borrow_mut().stack.push((token, scope));
        });
        token
    }

    /// Snapshot the `{body_id: source}` entries collected in the open trace scope.
    ///
    /// Purpose: read back the source labels recorded by successful serving calls since
    /// [`Self::start_tracing`], for per-call provenance without a full subject.
    ///
    /// Method and order: copy the producer's live entries; ascending body-id order. Empty
    /// when no scope is open or no serving call has succeeded yet — an empty map is a
    /// present-but-quiet channel, never an unsupported backend.
    ///
    /// Units and domain: keys are native body ids, values are source labels such as `"LEB"`.
    ///
    /// Errors: reading never fails and never synthesizes entries.
    ///
    /// Limitations: thread-local snapshot of the calling thread only.
    pub fn trace_snapshot(&self) -> BTreeMap<i32, String> {
        trace::get_trace_results()
    }

    /// Close the trace scope opened by [`Self::start_tracing`], reporting success.
    ///
    /// Purpose: restore the enclosing native trace map, or deactivate the channel when
    /// the outer owned scope ends, including early calculation errors.
    ///
    /// Method and order: compare the consumer token against the top scope; dropping its
    /// guard restores native records without recreating labels or restarting the parent
    /// generation. Stale, foreign, out-of-order and repeated tokens return `false`.
    ///
    /// Units and domain: `token` is the generation returned by [`Self::start_tracing`].
    ///
    /// Errors: resetting never fails; mismatch is the `false` return, not an error.
    ///
    /// Limitations: must run on the thread that opened the scope.
    pub fn reset_tracing(&self, token: u64) -> bool {
        PUBLIC_TRACE_SCOPES.with(|scopes| {
            let mut scopes = scopes.borrow_mut();
            if scopes
                .stack
                .last()
                .is_some_and(|(active, _)| *active == token)
            {
                scopes.stack.pop();
                true
            } else {
                false
            }
        })
    }

    /// Precision-tier name of the current native owner.
    ///
    /// Purpose: project the per-file tier the serving context actually uses so the
    /// shared Python boundary can serve `get_precision_tier` without synthesizing
    /// a value. A Horizons owner exposes its configured tier without an image.
    ///
    /// Method and order: build the serving context and read its tier name
    /// (`"base"` / `"medium"` / `"extended"`). The tier follows the image's
    /// release `{tier}_...` path token, the explicit cumulative active tier, or
    /// the producer default for unnamed images; see `base_context`. Horizons
    /// reads its owned configuration snapshot without a remote acquisition.
    ///
    /// Units and domain: tier names only; no coverage dates or file I/O beyond
    /// the in-memory serving state.
    ///
    /// Errors: refuses explicitly after `close` (until `reopen`), and propagates
    /// a busy or poisoned Horizons owner. No fallback tier or calculation path
    /// is introduced by this metadata read.
    ///
    /// Limitations: describes the bound serving image, not a process-wide
    /// configuration; unnamed images report the producer default. A configured
    /// remote tier does not attest coefficient coverage or physical acquisition.
    pub fn precision_tier(&self) -> Result<String> {
        let context = if self.lifecycle.requested_mode() == LebCalculationMode::Horizons {
            self.lifecycle.require_bound("Horizons precision tier")?;
            self.horizons_context_snapshot()?
        } else {
            self.base_context()?
        };
        Ok(context.tier().as_name().to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An unlabeled envelope preserves both limits without claiming a reviewed source.
    #[test]
    fn coverage_requires_a_selected_file_for_the_epoch() {
        let window = BodyCoverage {
            jd_start: -3_100_015.5,
            jd_end: 8_000_016.5,
            precision_class: "ephemeris".to_owned(),
            reviewed: true,
        };
        assert_eq!(
            serving_coverage(window.clone(), Some("extended_core.leb2")),
            window
        );
        let envelope = serving_coverage(window.clone(), None);
        assert_eq!(envelope.jd_start, window.jd_start);
        assert_eq!(envelope.jd_end, window.jd_end);
        assert_eq!(envelope.precision_class, "unverified-local");
        assert!(!envelope.reviewed);
    }

    #[test]
    fn compiled_library_version_is_available_without_open_data() {
        let version = LibEphemerisBackend::library_version().expect("SDK publishes its version");
        assert_eq!(version, "2.0.0");
        assert_eq!(
            crate::backend::libephemeris::BACKEND_ID
                .split_once('@')
                .map(|(name, _)| name),
            Some(libephemeris_core::net::DEFAULT_USER_AGENT),
        );
        assert_eq!(
            format!("libephemeris-core/{version}"),
            libephemeris_core::net::DEFAULT_USER_AGENT,
        );
        let sources = libephemeris_core::config::ConfigurationSources::load(
            std::collections::BTreeMap::from([(
                "LIBEPHEMERIS_LEB".into(),
                "/definitely/missing-library-version-fixture/base_core.leb2".into(),
            )]),
            None,
            None,
        );
        let mut backend = LibEphemerisBackend::with_native_sources(sources, "leb").unwrap();
        for closed in [false, true] {
            if closed {
                backend.close();
            }
            let diagnostics = backend.diagnostics();
            assert_eq!(diagnostics.engine_version.as_deref(), Some(version));
            assert_eq!(backend.memory_usage(), (0, 0, 0));
            if !closed {
                assert!(diagnostics.identity.data_path.is_none());
            }
        }
        backend.reopen().unwrap();
        assert_eq!(
            backend.diagnostics().engine_version.as_deref(),
            Some(version)
        );
        assert!(backend.data_identity().data_path.is_none());
    }

    #[test]
    fn prepared_coverage_matches_fresh_native_queries_after_reset_and_reopen() {
        use crate::backend::libephemeris::{external_test_data, lifecycle::cumulative_group_paths};
        use libephemeris_core::context::Tier;
        use libephemeris_core::leb::{ServingFile, file_tier};
        let Some(root) = external_test_data::root() else {
            eprintln!(
                "Skipping external ephemeris check: no data directory for cumulative LEB groups"
            );
            return;
        };
        let directory = root.join("leb");
        for active in [Tier::Base, Tier::Medium] {
            let paths = cumulative_group_paths(&directory, active);
            let required: Vec<_> = paths.iter().map(|path| path.as_path()).collect();
            if !external_test_data::available(&required) {
                continue;
            }
            let tier = active.as_name();
            let mut backend =
                LibEphemerisBackend::with_cumulative_leb_directory(directory.clone(), tier)
                    .expect("coverage controls require the admitted cumulative images");
            for cycle in 0..3 {
                let active = backend.cumulative_tier.expect("cumulative tier");
                let fresh = stored_coverage_index(
                    serving::provider_from_images(
                        backend.bound_images().map(|(path, image, _)| (path, image)),
                        active,
                        false,
                    )
                    .unwrap(),
                    active,
                )
                .unwrap();
                for body in [0, 1, 2, 15, 40, 999] {
                    for day in [2_460_000.5, 2_350_000.5, 9_999_999.0] {
                        let expected = map_body(body)
                            .and_then(|native| {
                                fresh.coverage_record(native, Some(day), |tier, position| {
                                    backend
                                        .bound_images()
                                        .filter(|(path, _, _)| {
                                            file_tier(
                                                path.rsplit(['/', '\\']).next().unwrap_or(path),
                                            ) == Some(tier)
                                        })
                                        .nth(position)
                                        .map(|(path, _, reviewed)| ServingFile {
                                            path: Some(path),
                                            reviewed,
                                        })
                                })
                            })
                            .map(|coverage| BodyCoverage {
                                jd_start: coverage.jd_start(),
                                jd_end: coverage.jd_end(),
                                precision_class: coverage.precision_class().as_str().to_owned(),
                                reviewed: coverage.reviewed(),
                            });
                        // Alternating bodies/dates must never reuse a coverage result.
                        for _ in 0..2 {
                            assert_eq!(backend.body_coverage(body, day), expected);
                        }
                    }
                }
                if cycle == 0 {
                    backend.reset_session().unwrap();
                } else if cycle == 1 {
                    backend.close();
                    assert!(backend.body_coverage(0, 2_460_000.5).is_none());
                    backend.reopen().unwrap();
                }
            }
        }
    }

    #[test]
    fn startup_mode_default_python_whitespace_and_case() {
        for input in [
            None,
            Some("leb"),
            Some(" LEB\t"),
            Some("\u{001c}Leb\u{001f}"),
        ] {
            assert_eq!(
                validate_bound_mode(input).expect("leb binds"),
                LebCalculationMode::Leb,
                "input {input:?}"
            );
        }
        // `auto` binds too: its Leb leg serves through the bound images.
        for input in [Some("auto"), Some(" AUTO ")] {
            assert_eq!(
                validate_bound_mode(input).expect("auto binds"),
                LebCalculationMode::Auto,
                "input {input:?}"
            );
        }
    }

    #[test]
    fn unsupported_requested_modes_are_not_substituted_or_misclassified() {
        for mode in [" SKYFIELD ", "horizons"] {
            let error = validate_bound_mode(Some(mode)).expect_err("skyfield/horizons refuse");
            assert!(
                matches!(error, KerykeionError::UnsupportedCapability { .. }),
                "wrong taxonomy: {error:?}"
            );
            assert!(
                format!("{error:?}").contains("non_leb_leg_wiring"),
                "must name the missing composition: {error:?}"
            );
        }
        for mode in ["", "invalid", "swisseph", "3"] {
            assert!(matches!(
                validate_bound_mode(Some(mode)),
                Err(KerykeionError::InvalidConfiguration(_))
            ));
        }
    }
}
