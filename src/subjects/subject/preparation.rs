//! Civil validation and call-local presentation hooks for subject calculation.
//!
//! The numerical pipeline owns its checked geometry. These hooks let an adapter
//! project already computed values or supply typed acquisition services at the
//! documented stages, without retaining host objects as numerical policy.
//! Callbacks are synchronous borrows for one calculation, never stored globally;
//! copy event data if it must outlive a notification. No native backend lock or
//! mutable calculation-workspace borrow spans a callback. External writes are
//! not transactional and remain visible after a later failure.
//!
//! Most callback errors abort their current stage. A
//! [`SubjectProducer`](crate::subjects::subject::preparation::SubjectProducer) that enters
//! its trace protocol can instead suppress or replace a planet-group error through
//! [`trace_finish`](crate::subjects::subject::preparation::SubjectProducer::trace_finish).
//! Civil helpers below only validate labels; they perform no clock, timezone or
//! ephemeris lookup.

pub mod civil_components;
pub mod effect_warnings;
pub mod enrichment_warnings;
pub mod planet_reader;
pub mod sect;

/// Civil-component diagnostic prefix, before the original error/field values.
pub const COMPONENT_PREFIX: &str = "Invalid birth date/time component: ";
/// Civil-component diagnostic tail retained by the application boundary.
pub const COMPONENT_SUFFIX: &str =
    ". Check year/month/day/hour/minute/seconds are within valid ranges.";

/// Calendar branch selected by civil validation, before timezone conversion.
///
/// Years use astronomical numbering: 0 is 1 BCE and -1 is 2 BCE. `N` is the
/// admitted CE civil value, normally [`chrono::NaiveDateTime`]; it is not yet a
/// UTC instant and carries no offset.
pub enum Validated<N> {
    /// Year below 1 with proleptic-Julian month/day/time bounds checked.
    Bce,
    /// Year at least 1 with a validated proleptic-Gregorian civil value.
    Ce(N),
}

/// Civil payload keys in private request order: year through whole seconds.
///
/// This order describes the payload schema, not the order of calculation-stage
/// writes. Years are astronomical, months/days one-based, and time is local civil
/// hour/minute/second; no timezone or calendar flag is encoded in these keys.
pub const REQUEST_CIVIL_FIELDS: [&str; 6] = ["year", "month", "day", "hour", "minute", "seconds"];
/// Optional selection, completion and metadata stages for one calculation.
///
/// Each callback is independently mutably borrowed; no lifetime extends beyond
/// the invoking calculation. The default has no hooks. Errors normally abort
/// with effects retained, subject to [`SubjectProducer::trace_finish`] for the
/// planet group. Hooks later in the sequence do not run after an unsuppressed
/// error. None of these callbacks is an unwind/finally handler.
#[derive(Default)]
pub struct CalculationHooks<'selection, 'completion, 'projection> {
    /// Replace this execution's fixed-star names after houses/sect, before planets.
    /// `None` keeps the prepared names; returned names use the normal catalog
    /// trim/dedup/query rules. The prepared request itself remains unchanged.
    pub star_selector: Option<&'selection mut dyn FnMut() -> crate::Result<Vec<String>>>,
    /// Run after the planet/star group and incomplete-star observer succeed, or
    /// after a producer suppresses that group's error. `None` adds no work.
    /// An earlier unsuppressed error skips this hook; its error stops later hooks.
    pub star_completion: Option<&'completion mut dyn FnMut() -> crate::Result<()>>,
    /// Project external ayanamsa metadata after completion, before enrichment.
    /// `Some` suppresses the later native ayanamsa metadata read even on a
    /// tropical chart; it neither rotates positions nor fills the typed field.
    /// `None` retains native sidereal metadata acquisition when applicable.
    pub ayanamsa: Option<&'projection mut dyn FnMut() -> crate::Result<()>>,
}

/// Already computed Sun/Moon coordinates for a presentation callback.
///
/// Longitude/latitude use the request's ecliptic zodiac and perspective;
/// declination is the corresponding tropical equatorial coordinate. Positive
/// latitude/declination is north and positive speed is increasing longitude.
/// Values come from the selected backend; this record performs no conversion,
/// validation or independent accuracy assessment.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct LuminarySample {
    /// Canonical point name: the producing path emits only `Sun` or `Moon`.
    pub name: String,
    /// UT Julian day of the native request.
    pub julian_day: f64,
    /// Ecliptic longitude in degrees.
    pub longitude: f64,
    /// Longitude speed in degrees/day.
    pub speed: f64,
    /// Equatorial declination in degrees.
    pub declination: f64,
    /// Ecliptic latitude in degrees.
    pub latitude: f64,
}

/// Notifications at house, sect, point and fixed-star production stages.
///
/// Events borrow no workspace and do not authorize replacing its geometry.
/// Availability depends on [`LiveSubjectHooks`] flags; this is not a final
/// subject snapshot. In particular, ordinary model and fixed-star notifications
/// require their respective flags.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(tag = "stage", content = "value")]
pub enum LuminaryEvent {
    /// Twelve cusp longitudes in house order, in the chart zodiac's degrees,
    /// after house/axis production and before sect or its observer.
    Houses([f64; 12]),
    /// Capture the adapter's current house-list reference after late star
    /// selection and before warning initialization/planetary reads.
    Begin,
    /// One successful native Sun/Moon sample, before native store/tracking.
    Point(LuminarySample),
    /// An ordinary model immediately before its native store; emitted when
    /// ordinary-model projection is enabled, except for Sun/Moon's own path.
    Model(Box<crate::foundation::models::ChartPoint>),
    /// Checked sect (`true` = diurnal), including any accepted assumption,
    /// after its observer and before late star selection; ordinary-model mode only.
    Sect(bool),
    /// Initialize the adapter's fixed-star list before reads; requires
    /// [`LiveSubjectHooks::nakshatras`].
    StarsBegin,
    /// A successful fixed-star model before its native store; requires
    /// [`LiveSubjectHooks::nakshatras`].
    Star(Box<crate::foundation::models::ChartPoint>),
    /// Publish the adapter's fixed-star list after the incomplete-star observer;
    /// skipped on an earlier group error, even if that error is later suppressed.
    StarsComplete,
}
impl LuminaryEvent {
    /// Return whether this is the `Begin` stage that captures a house reference.
    ///
    /// This is an adapter dispatch predicate; the event/callback itself does
    /// not return or own a house-list reference.
    pub fn captures_houses(&self) -> bool {
        matches!(self, Self::Begin)
    }
}

/// Synchronous, call-local callback borrowing one [`LuminaryEvent`] at a time.
///
/// `Ok(())` continues; an error leaves prior external writes intact and stops
/// the current stage (subject to producer trace completion for the planet group).
/// Clone any payload that must survive the callback.
pub type LuminaryProjector<'a> = dyn FnMut(&LuminaryEvent) -> crate::Result<()> + 'a;

/// Ordered model keys and their ordered computed enrichment fields.
///
/// Normally contains Sun/Moon; ordinary-model and fixed-star projection can
/// register more keys. Keys are ASCII-lowercased, with fixed stars addressed as
/// `fixed_stars::<index>`. Each inner vector contains field-name/JSON-value
/// pairs, not a raw model or geometry snapshot. Registration fixes model order;
/// a field's first write fixes field order and later writes replace only its value.
pub type LuminaryUpdates = Vec<(String, Vec<(String, serde_json::Value)>)>;

/// Register `name` in `updates` only when it is exactly `Sun` or `Moon`.
///
/// Registration stores an ASCII-lowercase key in first-production order.
/// Existing keys, their positions and recorded enrichment values are retained.
/// Other names are ignored; no point calculation occurs.
pub fn register_luminary(updates: &mut LuminaryUpdates, name: &str) {
    register_model(updates, name, false);
}

/// Register a model before collecting its presentation-copy deltas.
///
/// `updates` is modified only for a new ASCII-lowercase `name`. When `all` is
/// false, only the exact names `Sun` and `Moon` qualify; true admits any key,
/// including fixed-star indices. Duplicate keys keep their order and fields.
///
/// ```
/// use kerykeion_core::subjects::subject::preparation::{register_model, record_luminary_update};
/// let mut updates = Vec::new();
/// register_model(&mut updates, "Mars", true);
/// record_luminary_update(&mut updates, "Mars", "marker", serde_json::json!(1));
/// record_luminary_update(&mut updates, "Mars", "marker", serde_json::json!(2));
/// assert_eq!(updates, vec![("mars".into(), vec![("marker".into(), serde_json::json!(2))])]);
/// ```
pub fn register_model(updates: &mut LuminaryUpdates, name: &str, all: bool) {
    if !all && !matches!(name, "Sun" | "Moon") {
        return;
    }
    // Normalize once per registration, rather than allocating at each existing
    // entry. A duplicate retains its place and any enrichment already recorded.
    let key = name.to_ascii_lowercase();
    if !updates.iter().any(|(existing, _)| existing == &key) {
        updates.push((key, Vec::new()));
    }
}

/// Move a computed `value` into `updates` under model `name` and exact `field`.
///
/// An exact `Sun`/`Moon` name can create its ASCII-lowercase model key; other
/// names must already be registered or the write is ignored. First writes append
/// fields, repeated writes replace the value in place without changing order.
/// JSON units/absence belong to the named field's model contract; this helper
/// neither validates the value nor mutates the underlying chart point.
pub fn record_luminary_update(
    updates: &mut LuminaryUpdates,
    name: &str,
    field: &str,
    value: serde_json::Value,
) {
    let key = name.to_ascii_lowercase();
    if !matches!(name, "Sun" | "Moon") && !updates.iter().any(|(name, _)| name == &key) {
        return;
    }
    let index = updates
        .iter()
        .position(|(name, _)| name == &key)
        .unwrap_or_else(|| {
            updates.push((key, Vec::new()));
            updates.len() - 1
        });
    let entries = &mut updates[index].1;
    if let Some((_, old)) = entries.iter_mut().find(|(name, _)| name == field) {
        *old = value;
    } else {
        entries.push((field.to_owned(), value));
    }
}

/// Synchronous callback borrowing the final ordered [`LuminaryUpdates`].
///
/// This is a presentation-copy stage, not permission to replace native geometry.
/// Errors abort before subsequent native nutation work; prior external copies
/// remain visible. Clone deltas that must outlive the callback.
pub type LuminaryCopier<'a> = dyn FnMut(&LuminaryUpdates) -> crate::Result<()> + 'a;

/// Call-local presentation hooks and explicit native-branch replacement flags.
///
/// Default values disable all hooks/flags. Options and booleans are independent:
/// setting a flag without its corresponding callback can intentionally leave
/// presentation data absent. External writes do not feed back into geometry.
#[derive(Default)]
pub struct LiveSubjectHooks<'points, 'callback, 'lunar, 'copy> {
    /// Borrow production events at the stages described by [`LuminaryEvent`].
    /// `None` disables notifications, not native calculation.
    pub luminaries: Option<&'points mut LuminaryProjector<'callback>>,
    /// Run after completion/ayanamsa hooks, before enrichment. `Some` replaces
    /// the later native lunar-phase branch without filling the typed field;
    /// `None` retains that branch and its option/perspective/point gates.
    pub lunar: Option<&'lunar mut dyn FnMut() -> crate::Result<()>>,
    /// Copy ordered computed deltas after enrichment, before native nutation.
    /// With native motion enabled, classification precedes this callback.
    /// `None` keeps classification at its ordinary final stage instead.
    pub model_copy: Option<&'copy mut LuminaryCopier<'copy>>,
    /// Emit ordinary model/sect events and register ordinary copy keys.
    /// True also skips native dignities; the presentation path owns that work.
    pub ordinary_models: bool,
    /// Delegate nakshatra enrichment to the presentation path and enable
    /// fixed-star begin/point/completion events. True skips native nakshatras.
    pub nakshatras: bool,
    /// Delegate out-of-bounds and nutation work to the presentation path.
    /// Motion classification before model copy is also skipped; without a
    /// `model_copy` callback the final native classification still runs.
    pub raw_motion: bool,
}

/// House and selection stores projected without recomputing geometry.
///
/// Events occur at their actual stage, not as a final snapshot or missing-key
/// repair. Payload order is the house ring's or point finalizer's existing order.
#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub enum SubjectMappingEvent {
    /// Coincident cusp groups of one-based house numbers, before house models.
    /// An empty vector means no groups were reported by the ring.
    HouseRing(Vec<Vec<u8>>),
    /// Capture the adapter's current house-name configuration after twelve
    /// house stores and before axis models; carries no geometry itself.
    HouseNames,
    /// Finalized successful point order after stars, before star completion.
    /// Omitted optional points are absent; this is not the original request list.
    Selection(Vec<crate::foundation::points::AstrologicalPoint>),
}

/// Call-local callback borrowing one [`SubjectMappingEvent`] at its store stage.
///
/// Errors stop that stage; selection errors belong to the planet trace group,
/// whereas house-ring/name errors occur before it. Earlier external stores
/// remain visible and no fallback mapping is emitted.
pub type SubjectMappingProjector<'a> = dyn FnMut(&SubjectMappingEvent) -> crate::Result<()> + 'a;

/// Immediate diagnostic/enrichment notifications from the selected services.
///
/// These are already admitted records, not arbitrary backend words or a final
/// metadata snapshot. They preserve their native provenance and event order;
/// availability depends on enabled stages and [`LiveSubjectHooks::raw_motion`].
#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub enum SubjectProducerEvent {
    /// Initialize the adapter's warning list before planetary reads and trace entry.
    WarningsBegin,
    /// Publish one actual native diagnostic at its producing stage.
    Warning(crate::foundation::models::EphemerisWarning),
    /// Publish one actual polar substitution before dependent product stores.
    Polar(crate::foundation::models::PolarHouseFallback),
    /// Unrounded 36-sector cusp ring for presentation rounding/storage.
    Gauquelin {
        /// Unrounded native sector ring in degrees.
        cusps: Vec<f64>,
        /// Polar substitution for this sector ring, or `None` if not needed.
        polar: Option<crate::foundation::models::PolarHouseFallback>,
    },
    /// Begin optional nutation projection after its gate, before acquisition.
    NutationBegin,
    /// Admitted nutation/obliquity values; may reuse the out-of-bounds acquisition.
    Nutation(crate::foundation::models::NutationObliquity),
    /// Native nutation acquisition error text; the typed optional value remains
    /// absent. A producer may report this without turning it into a required error.
    NutationFailed(String),
}

/// Checked geometry returned by a complete live Arabic-Part (Lot) stage.
///
/// The adapter's canonical models remain external; Core adopts these records
/// into its workspace for subsequent enrichment/provenance. Longitudes use the
/// request's zodiac and perspective in degrees. This type performs no validation.
#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub struct LiveLotProducts {
    /// Newly ensured points with native body identities, in acquisition order.
    /// An unknown native identity fails adoption rather than synthesizing one.
    pub prerequisites: Vec<(
        crate::foundation::points::AstrologicalPoint,
        SubjectPositionSample,
    )>,
    /// Successful `(Lot identity, longitude in degrees, prerequisite identities)`
    /// records, in store order. Prerequisites select inherited provenance.
    pub lots: Vec<(
        crate::foundation::points::AstrologicalPoint,
        f64,
        Vec<crate::foundation::points::AstrologicalPoint>,
    )>,
}

/// Typed acquisition and immediate presentation protocol for one execution.
///
/// The caller lends an implementation to
/// [`super::PreparedSubject::calculate_with_execution`]. No engine or global
/// exchange is created. `None` from optional services retains the documented
/// native branch, whereas a supplied value is adopted without a native retry.
/// Notifications borrow their arguments only during the call; clone retained
/// data. No native backend lock or mutable workspace borrow spans these methods.
///
/// Methods returning errors generally stop the current stage, with explicit
/// exceptions for optional-body/star policies and horizontal enrichment. Errors
/// inside the planet group are offered to [`Self::trace_finish`] only after a
/// successful [`Self::trace_begin`] returning true. External stores and recorded
/// effects are never rolled back. This completion protocol handles returned
/// errors, not panic unwinding; the backend trace guard is a separate resource.
pub trait SubjectProducer {
    /// Whether this presentation exposes the backend's point provenance.
    /// Native Rust callers retain metadata by default. A facade whose captured
    /// backend has no public trace contract can omit labels without changing
    /// positions, precision or any backend calculation.
    fn presents_provenance(&self) -> bool {
        true
    }
    /// Optionally supply the ring for borrowed `_request` at the house stage.
    ///
    /// The request specifies UT Julian day, north/east observer degrees,
    /// altitude in meters where applicable, zodiac, perspective and system.
    /// Returned geometry is degrees with speeds in degrees/day, following
    /// [`crate::backend::HouseRing`] ordering and actual provenance. `Ok(None)`
    /// retains native houses; `Ok(Some(_))` supplies the complete ring.
    ///
    /// # Errors
    ///
    /// Acquisition errors abort before sect/planets without a native retry.
    fn houses(
        &mut self,
        _request: &crate::backend::HouseRequest,
    ) -> crate::Result<Option<crate::backend::HouseRing>> {
        Ok(None)
    }
    /// Optionally classify sect from `_observer = [UT Julian day, latitude,
    /// longitude, altitude]`, in north/east degrees and meters (missing height
    /// becomes zero). `Some(true)` means diurnal; `Some(false)` nocturnal.
    /// `None` uses the native Sun-altitude service and its assumption policy.
    ///
    /// # Errors
    ///
    /// A supplied error aborts before planets; unlike native altitude failure,
    /// it is not converted to an assumed-diurnal effect.
    fn is_diurnal(&mut self, _observer: [f64; 4]) -> crate::Result<Option<bool>> {
        Ok(None)
    }
    /// Optionally supply local-space coordinates for borrowed `_request`.
    ///
    /// Inputs are tropical ecliptic degrees, UT Julian day and observer
    /// `(east longitude, north latitude, meters)`; output follows
    /// [`crate::backend::HorizontalPosition`] (south-through-west azimuth and
    /// true, unrefracted altitude, in degrees). `Ok(None)` uses the native
    /// horizon transform; `Some` supplies this point's result.
    ///
    /// # Errors
    ///
    /// An acquisition error is logged and skips this point's optional horizon
    /// enrichment without native retry; it does not abort the whole subject.
    fn horizontal(
        &mut self,
        _request: &crate::backend::HorizontalRequest,
    ) -> crate::Result<Option<crate::backend::HorizontalPosition>> {
        Ok(None)
    }
    /// Read an already published ayanamsa in degrees for local-space enrichment.
    ///
    /// Used only when sidereal geometry lacks native ayanamsa metadata; the
    /// offset is added to sidereal longitude to recover tropical longitude.
    /// `None` logs/skips local-space enrichment rather than recalculating it.
    ///
    /// # Errors
    ///
    /// Metadata-read errors abort this stage, unlike per-point horizontal errors.
    fn local_space_ayanamsa(&mut self) -> crate::Result<Option<f64>> {
        Ok(None)
    }
    /// Enter an adapter trace manager after warning-list initialization.
    ///
    /// `Ok(true)` pairs this call with [`Self::trace_finish`] after the planet
    /// group (ordinary/derived points, Lots, stars, selection and metadata).
    /// `Ok(false)` uses ordinary error propagation and never calls finish.
    /// The independent native trace guard remains active in both cases only
    /// when the backend supplies one; this return value does not create it.
    ///
    /// # Errors
    ///
    /// Entry failure aborts before the group and does not invoke finish.
    fn trace_begin(&mut self) -> crate::Result<bool> {
        Ok(false)
    }
    /// Finish an entered trace manager and decide the planet group's outcome.
    ///
    /// # Arguments
    ///
    /// - `error`: owned group failure, or `None` on group success. Adapters can
    ///   recover a separately retained host error before their context exit.
    /// - `_effects`: borrowed degradation records accumulated so far, including
    ///   any effect whose observer returned the group failure. This is the same
    ///   evidence returned with the calculation, not an exhaustive warning log.
    ///
    /// # Returns
    ///
    /// `Ok(())` permits execution to continue at star completion, then ayanamsa,
    /// lunar projection and enrichment. With `Some(error)` this suppresses the
    /// failure; it does not resume skipped statements inside the group. Earlier
    /// writes/effects remain. The default propagates `Some(error)` unchanged
    /// and accepts `None`. Called only after `trace_begin` returned true, never
    /// as an unwind handler or after an earlier house/sect/entry failure.
    ///
    /// # Errors
    ///
    /// A returned error (original or replacement) aborts before completion and
    /// later hooks. Adapter-specific host context/cause retention belongs to
    /// that implementation; Core does not reconstruct it.
    fn trace_finish(
        &mut self,
        error: Option<crate::KerykeionError>,
        _effects: &[super::CalculationEffect],
    ) -> crate::Result<()> {
        error.map_or(Ok(()), Err)
    }
    /// Optionally harvest the planetary trace in the producer's traversal order.
    ///
    /// `None` reads the native trace. A supplied empty vector indicates no traced
    /// sources and bypasses the native read. Each row contains a backend body
    /// identifier and its source label. Return at most one row per identifier.
    /// Core applies metadata in row order and presents debug rows in canonical
    /// point order. No native backend borrow spans this call.
    ///
    /// # Errors
    ///
    /// A supplied error stops provenance projection before coverage and logging.
    fn trace_sources(&mut self) -> Option<crate::Result<Vec<(i32, String)>>> {
        None
    }

    /// Optionally supply advisory coverage for a served point traced to `LEB`.
    ///
    /// `_body_id` is the backend body identifier. `_julian_day` is the unchanged
    /// UT Julian day. `None` reads the native coverage. `Some(Ok(None))` leaves
    /// the window absent without a native read. This hook never moves a point
    /// or affects the choice of ephemeris.
    ///
    /// # Errors
    ///
    /// A supplied error stops projection before later coverage or debug rows.
    fn trace_coverage(
        &mut self,
        _body_id: i32,
        _julian_day: f64,
    ) -> Option<crate::Result<Option<crate::backend::diagnostics::BodyCoverage>>> {
        None
    }
    /// Supply ordinary-point acquisition for borrowed `_request` when
    /// [`Self::typed_position`] does not handle it.
    ///
    /// Return `Acquisition::Native` for the native service, `Omitted` to remove
    /// the requested point without retry, or `Sample(sample)` to adopt checked
    /// degree/day scalars in the request's frame/center. Only actual native
    /// metadata belongs on supplied samples. The adapter may store its external
    /// model before returning; that store is not rolled back by later admission.
    ///
    /// # Errors
    ///
    /// A returned error exits the point stage without retry and is subject to
    /// the planet group's trace-completion decision.
    fn position(
        &mut self,
        _request: &crate::backend::PositionRequest,
    ) -> crate::Result<planet_reader::Acquisition<SubjectPositionSample>> {
        Ok(planet_reader::Acquisition::Native)
    }
    /// Optionally handle borrowed `_request` before [`Self::position`].
    ///
    /// `None` leaves native/raw acquisition in place; `Some(Ok(sample))` supplies
    /// an owned sample in the request's zodiac/perspective, in degrees and
    /// degrees/day. `Some(Err(error))` is a calculation failure: Core applies
    /// its required-Sun/Moon or optional-body rule. Optional failures omit the
    /// body and invoke [`Self::optional_position_error`]; a required failure
    /// exits the group. An explicitly classified `BaseException` cancellation
    /// exits unchanged before either error policy or omission diagnostics.
    /// No native retry follows a supplied result.
    fn typed_position(
        &mut self,
        _request: &crate::backend::PositionRequest,
    ) -> Option<crate::Result<SubjectPositionSample>> {
        None
    }
    /// Report failure for borrowed canonical `_point` and `_error` after Core
    /// selects optional-body omission. The default does nothing; adapters may
    /// map the original failure to their public logger.
    ///
    /// # Errors
    ///
    /// A logger/projection error exits the point stage without repeating its read.
    fn optional_position_error(
        &mut self,
        _point: &str,
        _error: &crate::KerykeionError,
    ) -> crate::Result<()> {
        Ok(())
    }
    /// Deliver the ordinary optional-body omission log before its public record.
    ///
    /// `_point` is the canonical name; `_error` is the original calculation or
    /// model-admission failure. This stage runs for native and supplied points.
    /// The default preserves ordinary Core logging. Unlike
    /// [`Self::optional_position_error`], it does not implement the typed-reader
    /// error policy or decide whether a body is omitted.
    ///
    /// # Errors
    /// A supplied sink failure aborts before omission-record construction. Earlier
    /// writes remain; the calculation is never retried for diagnostic delivery.
    fn omission_diagnostic(
        &mut self,
        point: &str,
        error: &crate::KerykeionError,
    ) -> crate::Result<()> {
        log::warn!(target: "kerykeion_core::subjects::subject", "Error calculating {point}: {error}");
        Ok(())
    }

    /// Optionally supply advisory coverage after an optional-body failure.
    ///
    /// `_body_id` is the selected backend's integer body identity and
    /// `_julian_day` is the unchanged UT request day. This runs after
    /// [`Self::omission_diagnostic`] and before the public warning record.
    /// `None` retains the native coverage service; `Some(Ok(None))` deliberately
    /// reports no coverage, without a native lookup. A supplied window only
    /// grades the existing omission: it never preempts or retries a calculation.
    ///
    /// # Errors
    /// A supplied error aborts before warning construction, retaining the earlier
    /// diagnostic. No backend/workspace borrow spans the callback.
    fn omission_coverage(
        &mut self,
        _body_id: i32,
        _julian_day: f64,
    ) -> Option<crate::Result<Option<crate::backend::diagnostics::BodyCoverage>>> {
        None
    }

    /// Whether this producer owns optional-star diagnostics (default false).
    ///
    /// True routes ordinary supplied-reader failures through omission plus
    /// [`Self::fixed_star_warning`] and enables incomplete-star effects. It also
    /// enables the separate magnitude callback for supplied star samples.
    /// False retains native catalog logging and direct supplied-reader errors.
    fn presents_fixed_star_warnings(&self) -> bool {
        false
    }
    /// Deliver borrowed `_message` for an already selected optional-star omission.
    ///
    /// Core retains geometry and ordinary-error policy; the default does nothing.
    ///
    /// # Errors
    ///
    /// A logging error exits the star stage and is subject to group trace completion.
    fn fixed_star_warning(&mut self, _message: &str) -> crate::Result<()> {
        Ok(())
    }
    /// Borrow the request's captured mansion `(name, deity)` table in zodiac order.
    ///
    /// `None` uses the canonical Core table; `Some` uses only the supplied table,
    /// without falling back for missing entries. No configuration read or
    /// ephemeris calculation is performed by the default.
    fn nakshatra_table(&self) -> Option<&[(String, String)]> {
        None
    }
    /// Deliver borrowed `diagnostic` for the selected mansion-rotation policy.
    ///
    /// The default emits it through the ordinary logger; an adapter may use its
    /// public warning/logger boundary without changing the numerical decision.
    ///
    /// # Errors
    ///
    /// A projection failure aborts nakshatra enrichment.
    fn nakshatra_diagnostic(
        &mut self,
        diagnostic: &crate::analysis::vedic::enrichment::Diagnostic,
    ) -> crate::Result<()> {
        diagnostic.emit();
        Ok(())
    }
    /// Borrow public Lot definitions/formulas captured for this request.
    ///
    /// `None` uses Core's default ordered definitions and formulas. A supplied
    /// service provides ordered typed prerequisites and numeric callbacks; Core
    /// still owns their acquisition, day/night choice, normalization and
    /// provenance. A complete [`Self::arabic_parts`] result takes precedence.
    fn arabic_part_formulas(&self) -> Option<&dyn planet_reader::ArabicPartFormulas> {
        None
    }
    /// Optionally supply the complete Lot stage, including prerequisites.
    ///
    /// `_filter` borrows the original active-point selection, before prerequisite
    /// activation; `_julian_day` is the request's UT day. `Some(products)` replaces
    /// the typed Lot branch and is adopted in returned order. `None` retains
    /// that branch, including its Earth-centered gate and default/formula service.
    /// Implementations supplying products own the corresponding policy gates.
    ///
    /// # Errors
    ///
    /// Supplied failures exit the group without retrying typed Lot calculation.
    fn arabic_parts(
        &mut self,
        _filter: &[crate::foundation::points::AstrologicalPoint],
        _julian_day: f64,
    ) -> crate::Result<Option<LiveLotProducts>> {
        Ok(None)
    }
    /// Project borrowed `event` at its immediate store stage.
    ///
    /// The payload is already computed and cannot replace workspace geometry.
    /// Errors stop that stage; only events inside the planet group can have
    /// their failure reconsidered by [`Self::trace_finish`]. Prior stores remain.
    fn event(&mut self, event: &SubjectProducerEvent) -> crate::Result<()>;
    /// Decide whether to attempt Gauquelin enrichment at its normal stage.
    ///
    /// This replaces the captured request flag, not its Earth-centered gate.
    /// A read error aborts before sector acquisition.
    fn gauquelin_requested(&mut self) -> crate::Result<bool>;
    /// Decide whether to attempt native nutation after model copy.
    ///
    /// Called only when native motion/nutation is enabled. False skips the
    /// stage; a read error aborts before `NutationBegin` or acquisition.
    fn nutation_requested(&mut self) -> crate::Result<bool>;
    /// Project borrowed `_records` after successful planets/stars/selection,
    /// before trace finish and star completion, in ordinary-model mode only.
    ///
    /// Records contain existing provenance, not geometry. The default is a
    /// no-op. A projection error becomes the planet group's error; no final
    /// metadata repair runs after a suppressed failure.
    fn metadata_complete(&mut self, _records: &[PointMetadata]) -> crate::Result<()> {
        Ok(())
    }

    /// Present actual traced bodies in canonical order after provenance harvest.
    ///
    /// Each row borrows the point name and native source label and carries its
    /// existing ecliptic longitude in degrees. The default leaves rows unread.
    /// Logger errors propagate from the harvest stage. With ordinary models
    /// this stage is part of the planet group, before producer trace completion.
    fn trace_debug<'trace>(
        &mut self,
        _subject: &str,
        _rows: &mut dyn Iterator<Item = (&'trace str, f64, &'trace str)>,
    ) -> crate::Result<()> {
        Ok(())
    }
}

/// Admitted position scalars from a typed or live ordinary-point producer.
///
/// Ecliptic coordinates use the associated request's zodiac and perspective;
/// declination uses its tropical equatorial frame. Positive latitude/declination
/// is north; positive speed is increasing longitude. This carries no distance
/// or Cartesian vector. Provenance is optional and must not be inferred for a
/// synthetic service. Constructing this record itself performs no validation.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct SubjectPositionSample {
    /// Ecliptic longitude in degrees in the requested chart zodiac.
    pub longitude: f64,
    /// Ecliptic latitude, degrees.
    pub latitude: f64,
    /// Longitude drift in degrees/day; negative values indicate retrograde motion.
    pub speed: f64,
    /// Tropical declination, degrees.
    pub declination: f64,
    /// Actual native source label, absent for a supplied synthetic operation.
    pub source: Option<String>,
    /// Actual native precision class, absent without native metadata.
    pub precision_class: Option<String>,
    /// Requested source label when a real native source substitution occurred;
    /// absent when no such metadata is available, including synthetic samples.
    pub requested_source: Option<String>,
}

/// Existing served-point provenance detached from the numerical workspace.
///
/// Records include only labeled points, in producer-store order where tracked,
/// otherwise calculated-point order. Coverage/review fields are advisory values
/// copied from native records; `None` is unknown, not evidence of failed coverage
/// or review. This record makes no additional accuracy or inventory claim.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct PointMetadata {
    /// Original lowercase producer key, without changing the raw mapping.
    pub key: String,
    /// Actual native/derived source label; geometry without a label is excluded.
    pub source: String,
    /// Existing precision grade, including absence on geometry-derived points.
    pub precision_class: Option<String>,
    /// Advisory coverage-start Julian day copied from the backend, or unknown.
    /// Stored-day units and source-edge semantics follow the selected backend's
    /// [`crate::backend::diagnostics::BodyCoverage`] contract, acquired through
    /// [`crate::backend::diagnostics::CoverageService::body_coverage`]; this field adds no
    /// universal UT conversion, endpoint-inclusion rule or calculation gate.
    pub ephemeris_coverage_start_jd: Option<f64>,
    /// Advisory coverage-end Julian day copied from the backend, or unknown.
    /// Interpret it using the selected backend's [`crate::backend::diagnostics::BodyCoverage`]
    /// contract and [`crate::backend::diagnostics::CoverageService::body_coverage`], not
    /// as a universal inclusive/exclusive bound on requested UT calculations.
    pub ephemeris_coverage_end_jd: Option<f64>,
    /// Existing advisory review flag, or absent when no channel provides it.
    pub source_reviewed: Option<bool>,
}

/// Return whether `first` and `second` have the same structured warning identity.
///
/// Compares exactly code, point name, body id and requested Julian day; message
/// and served-source details are ignored. Julian days use ordinary `f64` equality
/// (so a NaN day does not equal itself). Neither record is changed.
pub fn same_native_warning_identity(
    first: &crate::foundation::models::EphemerisWarning,
    second: &crate::foundation::models::EphemerisWarning,
) -> bool {
    first.code == second.code
        && first.point_name == second.point_name
        && first.body_id == second.body_id
        && first.requested_jd == second.requested_jd
}

/// Deliver owned `event` to the optional borrowed `producer` at this stage.
///
/// Absence is a no-op. A present producer borrows the event only for `event()`;
/// its error propagates without retry or buffering. Any external prior writes
/// remain, and the enclosing planet trace protocol decides group propagation.
pub(super) fn notify_producer(
    producer: &mut Option<&mut dyn SubjectProducer>,
    event: SubjectProducerEvent,
) -> crate::Result<()> {
    if let Some(producer) = producer.as_deref_mut() {
        producer.event(&event)?;
    }
    Ok(())
}

use super::BirthData;
use crate::foundation::error::KerykeionError;
use crate::subjects::location::LocationData;
use chrono::NaiveDateTime;

/// Clone `data` and replace its location fields with resolved `location` values.
///
/// City, nation, north/east latitude/longitude degrees, timezone label and
/// optional altitude in meters are copied exactly; `None` altitude clears the
/// prior value. Civil components and every other option remain unchanged.
/// Neither input is mutated or validated, and no clock/transport/backend runs.
pub(super) fn assemble_typed(data: &BirthData, location: &LocationData) -> BirthData {
    let mut target = data.clone();
    target.city = Some(location.city.clone());
    target.nation = Some(location.nation.clone());
    target.lat = Some(location.lat);
    target.lng = Some(location.lng);
    target.tz_str = Some(location.tz_str.clone());
    target.altitude = location.altitude;
    target
}

/// Admit whole seconds for a public birth request before narrowing to `u8`.
///
/// This is the early seconds gate, before location or clock acquisition. An
/// omitted year follows the current civil calendar without reading the clock.
///
/// # Errors
///
/// Outside 0–59, report the rejected value and bounds. Gregorian conversion
/// has a value error cause; astronomical years below 1 use a direct diagnostic.
pub fn source_birth_seconds(year: Option<i32>, seconds: i64) -> crate::Result<u8> {
    super::checked_birth_seconds(seconds).map_err(|error| {
        let KerykeionError::InvalidDateTime(detail) = error else {
            return error;
        };
        let message = format!("{COMPONENT_PREFIX}{detail}{COMPONENT_SUFFIX}");
        if year.is_some_and(|year| year < 1) {
            KerykeionError::ApplicationError(message)
        } else {
            KerykeionError::ApplicationWithCause {
                message,
                cause: Box::new(KerykeionError::value_error(detail)),
            }
        }
    })
}

/// Validate `fields = [year, month, day, hour, minute, seconds]` as Julian labels.
///
/// Astronomical years, including zero, determine leap days through the shared
/// proleptic-Julian month-length helper. This helper imposes no year bound;
/// ingress owns that bound. Month is 1–12, day must exist in that month, hour
/// is 0–23 and minute/seconds 0–59. No timezone or calendar service is invoked.
///
/// # Errors
///
/// Invalid month/day/time returns `InvalidDateTime` with the component prefix
/// and suffix; validation completes before any native/supplied calendar read.
pub(crate) fn validate_julian_civil(fields: [i32; 6]) -> Result<(), KerykeionError> {
    let [year, month, day, hour, minute, seconds] = fields;
    let valid = (1..=12).contains(&month)
        && day >= 1
        && day
            <= i32::from(crate::foundation::angles::days_in_proleptic_julian_month(
                year,
                month as u8,
            ))
        && (0..=23).contains(&hour)
        && (0..=59).contains(&minute)
        && (0..=59).contains(&seconds);
    if valid {
        Ok(())
    } else {
        Err(KerykeionError::InvalidDateTime(format!(
            "{COMPONENT_PREFIX}month={month}, day={day}, hour={hour}, minute={minute}, seconds={seconds}{COMPONENT_SUFFIX}"
        )))
    }
}

/// Validate complete local civil labels and choose their calendar branch.
///
/// `year` is astronomical: below 1 selects proleptic Julian validation; at least
/// 1 selects proleptic Gregorian validation through chrono. `month`/`day` are
/// one-based, `hour` is 0–23 and `minute`/`seconds` 0–59 (no leap seconds).
/// Ingress has already admitted presence and its year-domain bound. The result
/// is either `Validated::Bce` or an offset-free CE datetime, not a UTC instant.
///
/// # Errors
///
/// Invalid dates/times or unrepresentable CE fields return the shared civil
/// validator's error. No clock, zone or ephemeris operation is attempted.
pub(super) fn validate_typed(
    year: i32,
    month: u8,
    day: u8,
    hour: u8,
    minute: u8,
    seconds: u8,
) -> Result<Validated<NaiveDateTime>, KerykeionError> {
    if year < 1 {
        validate_julian_civil([
            year,
            i32::from(month),
            i32::from(day),
            i32::from(hour),
            i32::from(minute),
            i32::from(seconds),
        ])?;
        Ok(Validated::Bce)
    } else {
        crate::foundation::time::validate_civil_components(year, month, day, hour, minute, seconds)
            .map(Validated::Ce)
    }
}

/// Validate CE `fields = [year, month, day, hour, minute, seconds]` for a
/// language boundary that retains both application message and conversion cause.
///
/// `year` must already be at least 1. The shared Gregorian component check runs
/// on the original integers before narrowing month/day/time to `u8`; valid
/// labels become `Validated::Ce` with no offset or timezone. No clock/backend
/// or alternate calendar is consulted.
///
/// # Errors
///
/// Invalid date/time or type errors are wrapped in `HostPreparationError::Application`
/// with the component prefix/suffix and a boxed original conversion cause.
/// Other conversion errors retain their original category.
///
/// # Panics
///
/// Debug builds assert that the caller supplied `year >= 1`.
pub(super) fn validate_source_ce_typed(
    fields: [i32; 6],
) -> Result<Validated<NaiveDateTime>, crate::foundation::time::iso_local::HostPreparationError> {
    use crate::foundation::time::iso_local::HostPreparationError;
    let [year, month, day, hour, minute, seconds] = fields;
    debug_assert!(year >= 1);
    let civil_detail = crate::foundation::time::source_civil_component_failure(
        year, month, day, hour, minute, seconds,
    );
    let result = if let Some(detail) = civil_detail {
        Err(KerykeionError::InvalidDateTime(detail.to_string()))
    } else {
        crate::foundation::time::validate_civil_components(
            year,
            month as u8,
            day as u8,
            hour as u8,
            minute as u8,
            seconds as u8,
        )
    };
    match result {
        Ok(naive) => Ok(Validated::Ce(naive)),
        Err(error) => {
            let message = match &error {
                KerykeionError::InvalidDateTime(detail) | KerykeionError::InvalidType(detail) => {
                    Some(format!("{COMPONENT_PREFIX}{detail}{COMPONENT_SUFFIX}"))
                }
                _ => None,
            };
            let cause = HostPreparationError::Conversion(error);
            Err(if let Some(message) = message {
                let error = if let Some(detail) = civil_detail {
                    KerykeionError::ApplicationWithCause {
                        message,
                        cause: Box::new(KerykeionError::value_error(detail.to_string())),
                    }
                } else {
                    KerykeionError::ApplicationError(message)
                };
                HostPreparationError::Application {
                    error,
                    cause: Box::new(cause),
                }
            } else {
                cause
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_registration_preserves_selection_order_and_existing_enrichment() {
        let mut updates = Vec::new();
        register_model(&mut updates, "Mars", false);
        assert!(updates.is_empty());
        register_luminary(&mut updates, "Sun");
        record_luminary_update(&mut updates, "Sun", "marker", serde_json::json!(7));
        register_model(&mut updates, "sun", true);
        register_luminary(&mut updates, "Moon");
        register_model(&mut updates, "Mars", true);
        let expected: LuminaryUpdates = vec![
            ("sun".into(), vec![("marker".into(), serde_json::json!(7))]),
            ("moon".into(), Vec::new()),
            ("mars".into(), Vec::new()),
        ];
        assert_eq!(updates, expected);
    }

    #[test]
    fn typed_projection_uses_prepared_location_and_retains_other_inputs() {
        let original = BirthData {
            name: "Input".into(),
            year: Some(2000),
            city: Some("Original".into()),
            lat: Some(1.0),
            lng: Some(2.0),
            altitude: Some(7.0),
            ..BirthData::default()
        };
        let location = LocationData {
            city: "Resolved".into(),
            nation: "IT".into(),
            lat: 45.0,
            lng: 12.0,
            tz_str: "Etc/UTC".into(),
            altitude: Some(123.0),
            city_data: None,
        };
        let projected = assemble_typed(&original, &location);
        assert_eq!(projected.city.as_deref(), Some("Resolved"));
        assert_eq!(
            (projected.lat, projected.lng, projected.altitude),
            (Some(45.0), Some(12.0), Some(123.0))
        );
        assert_eq!(
            (
                projected.name.as_str(),
                projected.year,
                projected.active_points.as_ref()
            ),
            ("Input", Some(2000), original.active_points.as_ref())
        );
        assert_eq!(original.altitude, Some(7.0));
    }

    #[test]
    fn shared_typed_branch_reuses_julian_and_chrono_validation() {
        assert!(matches!(
            validate_typed(0, 2, 29, 3, 4, 5).unwrap(),
            Validated::Bce
        ));
        assert!(validate_typed(-1, 2, 29, 3, 4, 5).is_err());
        assert!(matches!(
            validate_typed(2000, 2, 29, 3, 4, 5).unwrap(),
            Validated::Ce(_)
        ));
        assert!(validate_typed(2001, 2, 29, 3, 4, 5).is_err());
    }
    #[test]
    fn typed_ce_validation_keeps_original_component_diagnostic_and_cause() {
        use crate::foundation::time::iso_local::HostPreparationError;
        for fields in [
            [2000, 256, 1, 0, 0, 0],
            [2000, 1, 1, 256, 0, 0],
            [2000, 1, 1, 0, 0, 60],
        ] {
            let expected = crate::foundation::time::source_civil_component_error(
                fields[0], fields[1], fields[2], fields[3], fields[4], fields[5],
            )
            .expect("invalid declared civil field");
            match validate_source_ce_typed(fields) {
                Err(HostPreparationError::Application { error, cause }) => {
                    let KerykeionError::ApplicationWithCause {
                        message,
                        cause: source,
                    } = error
                    else {
                        panic!(
                            "civil validation must retain its application category and explicit cause"
                        );
                    };
                    assert_eq!(source.to_string(), expected);
                    assert_eq!(
                        message.as_str(),
                        format!("{COMPONENT_PREFIX}{expected}{COMPONENT_SUFFIX}")
                    );
                    assert!(
                        matches!(*cause, HostPreparationError::Conversion(KerykeionError::InvalidDateTime(detail)) if detail == expected)
                    );
                }
                _ => panic!("civil admission must preserve its component failure"),
            }
        }
    }
}
