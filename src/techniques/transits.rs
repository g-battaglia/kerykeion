//! Transit time-range analysis: aspects of a moving sky to a natal chart.
//!
//! Source at the pinned source: `kerykeion.transits.factory`
//! (`TransitsTimeRangeFactory.get_transit_moments` / `get_transit_events`,
//! including the frame/order/point warnings, the undersampling guard, the
//! per-pass run splitter, the local-orb-minima detector and the ternary
//! exact-moment refinement).
//!
//! [`TransitsFactory`] compares an ephemeris series (typically cast with
//! [`crate::techniques::ephemeris`]) against one natal chart. Every sample is analyzed
//! with the dual-chart longitudinal engine — transit side moving, natal
//! side fixed — and the in-orb tracks are grouped into discrete per-pass
//! events. Cadence and final chronological keys read the actual signed ISO
//! labels through shared metadata stages. Refinement uses checked civil datetime
//! probes and the same shared stage owner with an actual position service.
//!
//! Native consumers share typed construction, warning, snapshot, run/minimum,
//! event and refinement kernels. The binding captures public mutable inputs and
//! supplies only typed geometry, position and diagnostic services.
//! Refinement requires an explicit position service and skips unsupported frames
//! or BCE labels, as the source's datetime primitive does. Source empty ranges
//! remain empty; orbit rounding uses the shared half-even primitive.
//!
//! Use [`TransitsFactory`] for previously calculated subjects or
//! [`TransitSeries`] to calculate moving subjects on demand from a grid.
//! Sampling rule of thumb from the source module docstring:
//! the step should not exceed half the in-orb window of the fastest active
//! point (`orb / speed`) — for the Moon (~13.2°/day) with a 3° orb that
//! means steps of ~5 hours or less.

mod assembly;
mod labels;
mod refinement;
mod series;

pub use series::TransitSeries;

use serde::{Deserialize, Serialize};

use crate::analysis::aspects::{ActiveAspectConfig, Aspect, AspectOptions};
use crate::backend::PositionService;
use crate::foundation::error::Result;
use crate::foundation::models::Subject;
use crate::foundation::points::AstrologicalPoint;

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

/// Typical mean daily motion (degrees/day) of the transiting bodies, for the
/// undersampling guard. Static values are enough for an order-of-magnitude
/// check; the Moon dominates in practice.
///
/// Chart axes are deliberately excluded: driven by diurnal rotation they
/// sweep ~360°/day, so no practical transit step resolves them — including
/// them would fire the warning on every normal daily/hourly series. Aspects
/// to transiting angles are inherently a fine-resolution technique the step
/// warning cannot meaningfully advise on.
const TYPICAL_DAILY_MOTION_DEGREES: [(AstrologicalPoint, f64); 10] = [
    (AstrologicalPoint::Moon, 13.2),
    (AstrologicalPoint::Mercury, 1.4),
    (AstrologicalPoint::Venus, 1.2),
    (AstrologicalPoint::Sun, 1.0),
    (AstrologicalPoint::Mars, 0.52),
    (AstrologicalPoint::Jupiter, 0.083),
    (AstrologicalPoint::Saturn, 0.033),
    (AstrologicalPoint::Uranus, 0.012),
    (AstrologicalPoint::Neptune, 0.006),
    (AstrologicalPoint::Pluto, 0.004),
];

/// Default ternary-search iterations (sub-minute precision on daily steps).
///
/// Each iteration keeps 2/3 of the bracket, so 21 steps shrink it by
/// (2/3)^21 ≈ 1/4988 — at least the precision of 12 exact halvings (source
/// arithmetic, re-proved).
pub const DEFAULT_REFINEMENT_ITERATIONS: usize = 21;

// ---------------------------------------------------------------------------
// Output models
// ---------------------------------------------------------------------------

/// One transit snapshot (`TransitMomentModel` shape: `date`, `aspects`,
/// `subject`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TransitMoment {
    /// Caller-provided date label; factories emit ISO text, with no parsing here.
    pub date: String,
    /// Dual-chart aspects (transit moving, natal fixed) at this moment.
    pub aspects: Vec<Aspect>,
    /// The transiting subject (only with `include_subjects`). Supplied documents
    /// pass the canonical cusp-group and ayanamsa validators before rendering.
    /// Boxed ownership keeps nested Serde parent/child frames thin; the wire
    /// shape and optional/null semantics are unchanged.
    #[serde(
        default,
        deserialize_with = "optional_subject_document",
        skip_serializing_if = "Option::is_none"
    )]
    pub subject: Option<Box<Subject>>,
}

/// A full transit-moment series (`TransitsTimeRangeModel` shape: `transits`,
/// `subject`, `dates`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TransitsRange {
    /// Transit snapshots in the supplied order; admission does not sort them.
    pub transits: Vec<TransitMoment>,
    /// The natal reference chart, boxed through the canonical subject reader.
    #[serde(
        default,
        deserialize_with = "optional_subject_document",
        skip_serializing_if = "Option::is_none"
    )]
    pub subject: Option<Box<Subject>>,
    /// Optional caller labels, retained without date parsing or length checks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dates: Option<Vec<String>>,
}

/// Read one optional embedded subject through its existing model-document owner.
/// Missing/null fields stay None. Present mappings retain legacy cusp derivation
/// and ordered group/ayanamsa validation; errors propagate as Serde admission
/// failures. Present subjects use the same dated-model scalar/sect admission
/// as direct canonical subject documents, without document-wide conversion.
/// The subject model contains no transit parent, so this field hook does not
/// recursively deserialize its containing transit.
/// The decoded model stays boxed through validation and return, avoiding large
/// inline Subject copies in nested transit visitors and Option/Result frames.
fn optional_subject_document<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Option<Box<Subject>>, D::Error> {
    let Some(document) = Option::<serde_json::Value>::deserialize(deserializer)? else {
        return Ok(None);
    };
    let subject = crate::subjects::subject::dated_subject_from_model_document(&document)
        .map_err(serde::de::Error::custom)?;
    Ok(Some(subject))
}

/// One discrete transit event (`TransitEventModel` shape).
///
/// `applying_start` / `separating_end` are `None` when that phase was not
/// sampled: the event was truncated at a range edge, or the step was too
/// coarse to capture that side of a fast pass.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TransitEvent {
    /// Transit point name.
    pub p1_name: String,
    /// Natal point name.
    pub p2_name: String,
    /// Aspect name (e.g. `"conjunction"`).
    pub aspect: String,
    /// ISO label of the first in-orb sample (`None` when unsampled).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub applying_start: Option<String>,
    /// ISO label of closest approach (minimum orb).
    pub exact_moment: String,
    /// ISO label of the last in-orb sample (`None` when unsampled).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub separating_end: Option<String>,
    /// Minimum orb at `exact_moment`, degrees. Stored scalars use the shared
    /// non-strict reader without grouping samples or refining the moment.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub min_orb: f64,
    /// Orb rate of change after exactness, degrees/day (`None` when the
    /// exact sample is the last of its run).
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub orb_rate: Option<f64>,
}

/// A transit-event collection (`TransitEventsTimeRangeModel` shape:
/// `events` sorted by exact moment, `subject`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TransitEventsRange {
    /// Recorded events in caller order; the factory sorts the events it builds.
    pub events: Vec<TransitEvent>,
    /// The natal reference chart, admitted through the same dated-subject owner
    /// as moment/range subjects. Missing/null references retain their defaults.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "optional_unboxed_subject_document"
    )]
    pub subject: Option<Subject>,
}

/// Read the optional dated subject through the existing boxed field owner,
/// then project into the event collection's unchanged inline public storage.
/// Canonical derivation, scalar and model checks run once before unboxing; no
/// chart is calculated. Missing/null values and original errors propagate.
fn optional_unboxed_subject_document<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Option<Subject>, D::Error> {
    optional_subject_document(deserializer).map(|subject| subject.map(|value| *value))
}

// ---------------------------------------------------------------------------
// Factory
// ---------------------------------------------------------------------------

/// Transit calculation parameters.
///
/// `active_points` defaults to [`crate::configuration::settings::DEFAULT_ACTIVE_POINTS`];
/// `active_aspects` defaults to the tight 3° predictive orbs
/// ([`crate::configuration::settings::PREDICTIVE_ACTIVE_ASPECTS`]); `axis_orb_limit` optionally tightens
/// aspects touching a chart axis.
///
/// ```rust
/// use kerykeion_core::techniques::transits::TransitsRequest;
/// let request = TransitsRequest::default();
/// assert!(request.active_points.is_none());
/// assert!(request.active_aspects.is_none());
/// assert!(request.axis_orb_limit.is_none());
/// ```
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TransitsRequest {
    /// Points analyzed on both sides (`None` → defaults).
    pub active_points: Option<Vec<AstrologicalPoint>>,
    /// Aspect types with base orbs (`None` → predictive defaults).
    pub active_aspects: Option<Vec<ActiveAspectConfig>>,
    /// Orb threshold for aspects involving a chart axis (`None` = off).
    pub axis_orb_limit: Option<f64>,
}

/// Validate an `axis_orb_limit` value up front.
///
/// # Errors
///
/// [`crate::foundation::error::KerykeionError::InvalidConfiguration`] when the limit is present but
/// not a positive finite number (the source raises `KerykeionException`
/// there, since failing deep inside the moment loop is undiagnosable).
///
/// ```rust
/// use kerykeion_core::techniques::transits::validate_axis_orb_limit;
/// assert!(validate_axis_orb_limit(None).is_ok());
/// assert!(validate_axis_orb_limit(Some(3.0)).is_ok());
/// assert!(validate_axis_orb_limit(Some(0.0)).is_err());
/// ```
pub fn validate_axis_orb_limit(axis_orb_limit: Option<f64>) -> Result<()> {
    assembly::validate_axis(axis_orb_limit)
}

/// Validate an ordinary captured scalar while preserving its diagnostic kind.
pub fn validate_axis_scalar(
    value: Option<crate::foundation::utilities::DegreeInput>,
) -> Result<()> {
    assembly::validate_scalar(value)
}

/// Transit factory over one natal chart and one ephemeris series.
///
/// Construct with [`TransitsFactory::new`], which validates the axis orb
/// limit and emits the source warnings (frame mismatch, unordered series,
/// one-sided points). [`transit_moments`](TransitsFactory::transit_moments)
/// needs no backend; event refinement does.
///
/// The natal chart is the fixed reference; the ephemeris series supplies
/// the moving positions (typically cast with [`crate::techniques::ephemeris`]).
/// Calculation time scales with samples × active points × active aspects
/// (source performance note); narrow the request for large series. Custom
/// runs pass explicit point/aspect lists through [`TransitsRequest`];
/// otherwise the `DEFAULT_ACTIVE_POINTS` / tight-3° predictive defaults
/// apply.
#[derive(Debug, Clone)]
pub struct TransitsFactory {
    natal: Subject,
    ephemeris: Vec<Subject>,
    active_points: Vec<String>,
    active_aspects: Vec<ActiveAspectConfig>,
    axis_orb_limit: Option<f64>,
}

/// Severity of an already selected transit diagnostic.
#[derive(Debug, Clone, Copy)]
pub enum TransitLogLevel {
    /// Sampling interval may miss or merge events at the selected point speeds and orbs.
    Warning,
    /// Refinement is unavailable in the selected frame, so coarse sample values remain.
    Info,
}

type TransitLog<'a> = dyn Fn(TransitLogLevel, &str) -> Result<()> + 'a;

/// Entry-local public aspect settings, typed geometry and diagnostic services.
/// No model or mutable setting is retained beyond the operation.
pub struct TransitRuntime<'a> {
    /// Aspect/orb settings captured at entry; `None` uses the native defaults.
    pub settings: Option<&'a crate::analysis::aspects::AspectRuntimeSettings>,
    /// Signed shortest separation of two absolute longitudes, all in degrees.
    /// The service's original error aborts the calculation.
    pub geometry: &'a dyn Fn(f64, f64) -> Result<f64>,
    /// Optional sink for aspect diagnostics; sink failures propagate unchanged.
    pub diagnostics: Option<&'a dyn Fn(crate::analysis::aspects::AspectDiagnostic) -> Result<()>>,
    /// Optional sampling/refinement log sink, receiving severity and message.
    /// A sink failure aborts at the diagnostic's original calculation stage.
    pub log: Option<&'a TransitLog<'a>>,
}
fn native_geometry(one: f64, two: f64) -> Result<f64> {
    Ok(crate::analysis::aspects::difdeg2n(one, two))
}
impl Default for TransitRuntime<'_> {
    fn default() -> Self {
        Self {
            settings: None,
            geometry: &native_geometry,
            diagnostics: None,
            log: None,
        }
    }
}
/// Optional exact-moment service over typed names and ISO brackets.
pub use refinement::Refiner as TransitRefiner;

impl TransitsFactory {
    /// Build the factory, validating options and warning on suspect input.
    ///
    /// Pass the series in non-decreasing time order: edge and truncation
    /// detection key off the first/last samples. Orb tolerances come from
    /// `request.active_aspects` (there is no settings-file loader yet — see
    /// the module docs).
    ///
    /// # Errors
    ///
    /// [`crate::foundation::error::KerykeionError::InvalidConfiguration`] when `axis_orb_limit` is
    /// not a positive finite number (the source raises `KerykeionException`
    /// up front for the same reason).
    pub fn new(natal: Subject, ephemeris: Vec<Subject>, request: TransitsRequest) -> Result<Self> {
        assembly::initialize(natal, ephemeris, request)
    }

    /// Build with a call-local sink instead of the process-wide logger.
    ///
    /// Inputs, defaults, validation and warning order are identical to
    /// [`Self::new`]. Each warning borrows its already formatted message for one
    /// synchronous callback; no callback or calculated result is cached. The
    /// caller supplies any severity prefix or trailing newline. This constructor
    /// does not also emit through `log`, so embedding applications see no duplicate.
    ///
    /// # Errors
    /// Invalid configuration fails before warning delivery. A sink error stops
    /// construction immediately, preserving earlier external writes; no aspects
    /// are calculated and no warning is retried.
    pub fn new_with_warnings(
        natal: Subject,
        ephemeris: Vec<Subject>,
        request: TransitsRequest,
        warning: &mut dyn FnMut(&str) -> Result<()>,
    ) -> Result<Self> {
        assembly::initialize_with_warnings(natal, ephemeris, request, warning)
    }

    /// Capture current public values without repeating constructor-only warnings.
    /// This performs no calculation and retains the caller's sample ordering.
    pub fn from_current(
        natal: Subject,
        ephemeris: Vec<Subject>,
        active_points: Vec<String>,
        active_aspects: Vec<ActiveAspectConfig>,
        axis_orb_limit: Option<f64>,
    ) -> Self {
        Self {
            natal,
            ephemeris,
            active_points,
            active_aspects,
            axis_orb_limit,
        }
    }
    /// Emit constructor diagnostics through one typed logging service.
    /// Validation and sink failures propagate before any aspect calculation.
    pub fn configuration_warnings(&self, log: &mut dyn FnMut(&str) -> Result<()>) -> Result<()> {
        assembly::validate_axis(self.axis_orb_limit)?;
        assembly::warnings(self, log)
    }
    /// Snapshot aspects with captured public configuration and callbacks.
    pub fn transit_moments_with(
        &self,
        include: bool,
        runtime: &TransitRuntime<'_>,
    ) -> Result<TransitsRange> {
        refinement::moments_using(self, include, runtime)
    }
    /// Group the same snapshots, optionally invoking a typed exact-moment service.
    pub fn transit_events_with(
        &self,
        runtime: &TransitRuntime<'_>,
        refiner: Option<&mut TransitRefiner<'_>>,
        iterations: usize,
    ) -> Result<TransitEventsRange> {
        refinement::events_using(self, runtime, refiner, iterations)
    }
    /// Refine a checked bracket with typed position and angular-difference services.
    /// Missing ordinary probes retain coarse values; genuine service errors propagate.
    pub fn refine_with(
        &self,
        names: [&str; 3],
        dates: [&str; 2],
        iterations: usize,
        settings: &crate::analysis::aspects::AspectRuntimeSettings,
        geometry: &dyn Fn(f64, f64) -> Result<Option<f64>>,
        position: &mut dyn FnMut(
            f64,
            AstrologicalPoint,
            crate::configuration::settings::BodyId,
        ) -> Result<Option<f64>>,
    ) -> Result<Option<(String, f64)>> {
        refinement::refine_using(
            self,
            names,
            dates,
            iterations,
            &|_, _| None,
            settings,
            geometry,
            &mut |julian_day, point, body, _| position(julian_day, point, body),
        )
    }

    /// Refine like [`Self::refine_with`] over real positions.
    ///
    /// `motion` may prove the motion of `position` only while `geometry` is the
    /// ordinary signed difference. The result is the same; probes that known
    /// positions already decide are not read.
    #[allow(clippy::too_many_arguments)]
    pub fn refine_with_motion(
        &self,
        motion: &refinement::MotionProof<'_>,
        names: [&str; 3],
        dates: [&str; 2],
        iterations: usize,
        settings: &crate::analysis::aspects::AspectRuntimeSettings,
        geometry: &dyn Fn(f64, f64) -> Result<Option<f64>>,
        position: &mut dyn FnMut(
            f64,
            AstrologicalPoint,
            crate::configuration::settings::BodyId,
        ) -> Result<Option<f64>>,
    ) -> Result<Option<(String, f64)>> {
        refinement::refine_using(
            self,
            names,
            dates,
            iterations,
            motion,
            settings,
            geometry,
            &mut |julian_day, point, body, _| position(julian_day, point, body),
        )
    }

    /// Natal reference chart.
    pub fn natal(&self) -> &Subject {
        &self.natal
    }

    /// Ephemeris series under analysis.
    pub fn ephemeris(&self) -> &[Subject] {
        &self.ephemeris
    }

    /// UTC labels in input order for chronology, cadence and diagnostics.
    fn sample_labels(&self) -> impl ExactSizeIterator<Item = &str> {
        self.ephemeris
            .iter()
            .map(|sample| sample.iso_formatted_utc_datetime.as_str())
    }

    /// Positive ISO-label gaps in days through the shared metadata policy.
    /// Malformed labels follow the source's empty-gap handler; native numeric
    /// capacity failures propagate to the existing Result orchestration callers.
    #[cfg(test)]
    fn sampling_gaps_days(&self) -> Result<Vec<f64>> {
        labels::sampling_gaps(self.sample_labels())
    }

    /// Median of the shared current positive-gap policy, in days.
    /// Empty or unparseable series return None; native capacity errors propagate.
    #[cfg(test)]
    fn representative_step_days(&self) -> Result<Option<f64>> {
        labels::representative_step(self.sample_labels())
    }

    /// Dual-chart options shared by every sample analysis.
    fn aspect_options(&self) -> AspectOptions {
        AspectOptions {
            active_points: Some(self.active_points.to_vec()),
            active_aspects: Some(self.active_aspects.clone()),
            axis_orb_limit: self.axis_orb_limit,
            point_orb_adjustments: None,
            orb_strategy: crate::analysis::aspects::OrbAdjustmentStrategy::default(),
            allow_cross_frame: false,
        }
    }

    /// Calculate transit snapshots for every sample (`get_transit_moments`).
    ///
    /// Each ephemeris subject is compared against the natal chart with the
    /// dual-chart engine (transit moving, natal fixed). With
    /// `include_subjects` every moment also carries its transiting subject.
    ///
    /// Calculation time scales with samples × active points × active
    /// aspects (source performance note); narrow the request for large
    /// series. This method emits the undersampling warning; it performs no
    /// edge or truncation detection. Event grouping handles those checks.
    ///
    /// # Errors
    /// Propagates aspect errors and native metadata capacity/overflow failures.
    /// Malformed ISO labels follow the sampling helper's source empty-gap handler.
    pub fn transit_moments(&self, include_subjects: bool) -> Result<TransitsRange> {
        refinement::moments(self, include_subjects)
    }

    /// Group transit moments into discrete per-pass events (`get_transit_events`).
    ///
    /// Tracks each `(transit point, natal point, aspect)` combination,
    /// splits tracks into runs separated by out-of-orb gaps, and emits one
    /// event per local orb minimum (a sub-orb retrograde loop holds several
    /// passes in one run). Needs no backend; use
    /// [`transit_events_with_refinement`](TransitsFactory::transit_events_with_refinement)
    /// for sub-step exact moments.
    ///
    /// # Errors
    ///
    /// Empty series produce empty events. Metadata capacity/overflow and final
    /// chronological key errors propagate instead of substituting Julian-Day labels.
    pub fn transit_events(&self) -> Result<TransitEventsRange> {
        self.events_impl(None)
    }

    /// Group transit moments into events with ternary-refined exact moments.
    ///
    /// Each run minimum is refined between its bracketing samples (21
    /// iterations by default, sub-minute precision on daily steps); only
    /// genuine improvements replace the coarse values. Refinement recomputes
    /// transit longitudes through `backend` in the natal frame, so it runs
    /// only for Apparent/True Geocentric charts (otherwise the coarse values
    /// stand, with an info log).
    ///
    /// # Errors
    /// Propagates snapshot, event-constructor and checked native datetime-capacity
    /// failures. Source-handled invalid dates/provider probe failures retain the
    /// coarse event; no replacement longitude or Julian-Day label is fabricated.
    pub fn transit_events_with_refinement<B: PositionService>(
        &self,
        backend: &B,
        iterations: usize,
    ) -> Result<TransitEventsRange> {
        let backend: &dyn PositionService = backend;
        self.events_impl(Some((backend, iterations)))
    }

    /// Group native events with call-local diagnostic delivery.
    ///
    /// `backend: None` keeps coarse samples; `Some` enables the same native
    /// refinement as [`Self::transit_events_with_refinement`], using `iterations`
    /// per bracket. The usual frame gate and native aspect settings are unchanged.
    /// `log` receives borrowed severity/message pairs synchronously, without a
    /// global logger or duplicate delivery. Earlier callback writes are retained.
    ///
    /// # Errors
    /// Propagates the ordinary event/refinement errors and any diagnostic-sink
    /// failure at its original stage. No failed callback is retried.
    pub fn transit_events_with_log(
        &self,
        backend: Option<&dyn PositionService>,
        iterations: usize,
        log: &TransitLog<'_>,
    ) -> Result<TransitEventsRange> {
        refinement::events_with_log(self, backend, iterations, Some(log))
    }

    /// Shared event grouping over current labels, models and the checked provider.
    fn events_impl(
        &self,
        refine: Option<(&dyn PositionService, usize)>,
    ) -> Result<TransitEventsRange> {
        refinement::events(self, refine.map(|v| v.0), refine.map_or(21, |v| v.1))
    }
}

// ---------------------------------------------------------------------------
// Unit tests (pure event-grouping logic on synthetic tracks)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::aspects::AspectMovement;

    fn movement_track(orbs: &[f64]) -> Vec<(usize, f64, AspectMovement)> {
        orbs.iter()
            .enumerate()
            .map(|(i, orb)| (i, *orb, AspectMovement::Applying))
            .collect()
    }

    #[test]
    fn empty_events_preserve_source_empty_collection() {
        let natal: Subject = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/validation/references/reference-ephemeris-series-transits/natal.json"
        )))
        .unwrap();
        let factory =
            TransitsFactory::new(natal.clone(), vec![], TransitsRequest::default()).unwrap();
        let events = factory.transit_events().unwrap();
        assert!(events.events.is_empty());
        assert_eq!(events.subject, Some(natal));
    }

    #[test]
    fn moments_keep_the_default_aspect_frame_check() {
        let natal: Subject = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/validation/references/reference-ephemeris-series-transits/natal.json"
        )))
        .unwrap();
        let mut sample = natal.clone();
        sample.zodiac_type = crate::foundation::enums::ZodiacType::Sidereal;
        let factory = TransitsFactory::new(natal, vec![sample], Default::default()).unwrap();
        let error = factory.transit_moments(false).unwrap_err();
        assert!(error.to_string().contains("zodiac_type"), "{error}");
        assert!(error.to_string().contains("Sidereal"), "{error}");
        assert!(error.to_string().contains("Tropical"), "{error}");
    }

    #[test]
    fn single_pass_run_yields_one_minimum() {
        let run = movement_track(&[2.5, 1.0, 0.2, 1.5, 2.8]);
        assert_eq!(refinement::minima_indices(&run).unwrap(), vec![2]);
    }

    #[test]
    fn retrograde_loop_yields_one_minimum_per_pass() {
        // Direct hit, station loop back over exactness, direct again —
        // all inside the orb window.
        let run = movement_track(&[2.9, 0.5, 1.8, 0.3, 2.0, 0.4, 2.9]);
        assert_eq!(refinement::minima_indices(&run).unwrap(), vec![1, 3, 5]);
    }

    #[test]
    fn monotone_truncated_run_yields_the_global_minimum() {
        let run = movement_track(&[2.9, 2.0, 1.0, 0.5]);
        assert_eq!(refinement::minima_indices(&run).unwrap(), vec![3]);
        let rising = movement_track(&[0.5, 1.0, 2.0, 2.9]);
        assert_eq!(refinement::minima_indices(&rising).unwrap(), vec![0]);
    }

    #[test]
    fn equal_orb_plateau_reports_once() {
        // A width-4 plateau is one flat pass, not two events.
        let run = movement_track(&[5.0, 2.0, 2.0, 2.0, 5.0]);
        assert_eq!(refinement::minima_indices(&run).unwrap(), vec![1]);
    }

    #[test]
    fn tracks_split_on_out_of_orb_gaps() {
        // Daily sampling with a 3-day hole between samples 2 and 3: two
        // passes, not one merged event.
        let dates = [
            "2000-01-01T00:00:00",
            "2000-01-02T00:00:00",
            "2000-01-03T00:00:00",
            "2000-01-06T00:00:00",
            "2000-01-07T00:00:00",
            "2000-01-08T00:00:00",
        ];
        let track = movement_track(&[1.0, 0.5, 0.8, 0.4, 0.9, 1.2]);
        let rows = track
            .iter()
            .map(|(i, orb, m)| (dates[*i].to_owned(), *orb, *m))
            .collect::<Vec<_>>();
        let runs = refinement::split_rows(&rows, Some(1.0)).unwrap();
        assert_eq!(runs.len(), 2);
        assert_eq!(runs[0].len(), 3);
        assert_eq!(runs[1].len(), 3);
    }

    #[test]
    fn uniform_series_never_splits() {
        let dates = [
            "2000-01-01T00:00:00",
            "2000-01-02T00:00:00",
            "2000-01-03T00:00:00",
            "2000-01-04T00:00:00",
        ];
        let track = movement_track(&[1.0, 0.5, 0.8, 0.4]);
        let rows = track
            .iter()
            .map(|(i, orb, m)| (dates[*i].to_owned(), *orb, *m))
            .collect::<Vec<_>>();
        let runs = refinement::split_rows(&rows, Some(1.0)).unwrap();
        assert_eq!(runs.len(), 1);
    }

    #[test]
    fn invalid_axis_orb_limit_is_rejected() {
        for bad in [0.0, -1.5, f64::INFINITY, f64::NAN] {
            let err = validate_axis_orb_limit(Some(bad)).unwrap_err();
            assert!(
                err.to_string()
                    .contains("axis_orb_limit must be a positive number"),
                "unexpected error for {bad:?}: {err}"
            );
        }
        assert!(validate_axis_orb_limit(None).is_ok());
        assert!(validate_axis_orb_limit(Some(3.0)).is_ok());
    }

    #[test]
    fn unknown_transit_body_skips_refinement() {
        struct Unused;
        impl PositionService for Unused {
            fn engine(&self) -> crate::backend::EngineId {
                crate::backend::EngineId::Swiss
            }
            fn position(
                &self,
                _: &crate::backend::PositionRequest,
            ) -> Result<crate::backend::EclipticPosition> {
                panic!("unknown body must not invoke provider")
            }
        }
        let natal: Subject = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/validation/references/reference-ephemeris-series-transits/natal.json"
        )))
        .unwrap();
        let factory = TransitsFactory::new(natal, vec![], TransitsRequest::default()).unwrap();
        for name in ["Ascendant", "NotAPoint"] {
            assert_eq!(
                refinement::refine(
                    &factory,
                    &Unused,
                    [name, "Sun", "conjunction"],
                    ["2000-01-01T00:00:00", "2000-01-03T00:00:00"],
                    1
                )
                .unwrap(),
                None
            );
        }
    }

    #[test]
    fn refined_moment_labels_render_like_isoformat() {
        let parsed = crate::foundation::time::parse_iso_display_moment(
            "2000-01-01T12:00:00+00:00",
            crate::foundation::time::IsoDisplayProfile::Python312,
        )
        .unwrap();
        assert_eq!(assembly::display_date(parsed), "2000-01-01T12:00:00+00:00");
        assert!(
            crate::foundation::time::parse_iso_display_moment(
                "-0001-01-01",
                crate::foundation::time::IsoDisplayProfile::Python312
            )
            .is_err()
        );
    }

    #[test]
    fn orb_rounding_matches_six_decimals() {
        assert_eq!(
            crate::foundation::numbers::round_half_even(1.23456789, 6),
            1.234568
        );
        assert_eq!(crate::foundation::numbers::round_half_even(0.0, 6), 0.0);
    }
}

/// Stored transit results are supplied declarations. These readers never group
/// tracks, refine a timestamp, compute aspects or invoke an ephemeris provider.
#[cfg(test)]
mod stored_result_admission {
    use super::{TransitEvent, TransitEventsRange};
    use serde_json::{Value, json};

    /// Required event fields with free labels and an unparsed exact-moment string.
    fn event() -> Value {
        json!({"p1_name":"owned transit","p2_name":"00031","aspect":"owned aspect",
               "exact_moment":"00012","min_orb":1.25})
    }

    /// The collection retains the required supplied list in its existing order.
    fn collection(leaf: Value) -> Value {
        json!({"events":[leaf]})
    }

    #[test]
    fn stored_transit_event_orbs_use_shared_scalars_at_leaf_and_collection() {
        for (field, raw, expected) in [
            ("min_orb", json!(" \t1.25\n"), 1.25),
            ("min_orb", json!(true), 1.0),
            ("orb_rate", json!("-2_0.5e-1"), -2.05),
            ("orb_rate", json!(false), 0.0),
        ] {
            let mut supplied = event();
            supplied[field] = raw;
            let direct: TransitEvent = serde_json::from_value(supplied.clone()).unwrap();
            assert_eq!(
                serde_json::to_value(&direct).unwrap()[field],
                json!(expected),
                "{field}"
            );
            let nested: Box<TransitEventsRange> =
                serde_json::from_value(collection(supplied)).unwrap();
            assert_eq!(nested.events, vec![direct], "{field}");
        }
    }

    #[test]
    fn stored_transit_event_strings_defaults_and_order_remain_unmodified() {
        let minimal: TransitEvent = serde_json::from_value(event()).unwrap();
        assert_eq!(minimal.applying_start, None);
        assert_eq!(minimal.separating_end, None);
        assert_eq!(minimal.orb_rate, None);
        for field in ["applying_start", "separating_end", "orb_rate"] {
            let mut supplied = event();
            supplied[field] = Value::Null;
            assert_eq!(
                serde_json::from_value::<TransitEvent>(supplied).unwrap(),
                minimal
            );
        }
        for field in [
            "p1_name",
            "p2_name",
            "aspect",
            "exact_moment",
            "applying_start",
            "separating_end",
        ] {
            for label in ["", "  owned label  ", "00031"] {
                let mut supplied = event();
                supplied[field] = json!(label);
                let direct: TransitEvent = serde_json::from_value(supplied).unwrap();
                assert_eq!(
                    serde_json::to_value(&direct).unwrap()[field],
                    json!(label),
                    "{field}"
                );
            }
        }
        let mut second = event();
        second["exact_moment"] = json!("00001");
        second["min_orb"] = json!(-3.5);
        let supplied = json!({"events":[event(),second,event()],"extra":"ignored"});
        let model: Box<TransitEventsRange> = serde_json::from_value(supplied.clone()).unwrap();
        assert_eq!(
            model
                .events
                .iter()
                .map(|v| v.exact_moment.as_str())
                .collect::<Vec<_>>(),
            ["00012", "00001", "00012"]
        );
        assert_eq!(model.events[1].min_orb, -3.5);
        assert_eq!(
            serde_json::to_value(&model).unwrap()["events"],
            supplied["events"]
        );
        assert_eq!(model.subject, None);
        let omitted: Box<TransitEventsRange> =
            serde_json::from_value(json!({"events":[]})).unwrap();
        let null: Box<TransitEventsRange> =
            serde_json::from_value(json!({"events":[],"subject":null})).unwrap();
        assert_eq!(omitted, null);
        assert!(omitted.events.is_empty());
    }

    #[test]
    fn stored_transit_events_keep_required_null_and_scalar_error_boundaries() {
        let original = event();
        for field in ["p1_name", "p2_name", "aspect", "exact_moment", "min_orb"] {
            let mut missing = original.clone();
            missing.as_object_mut().unwrap().remove(field);
            let mut null = original.clone();
            null[field] = Value::Null;
            for supplied in [missing, null] {
                assert!(
                    serde_json::from_value::<TransitEvent>(supplied.clone()).is_err(),
                    "{field}"
                );
                assert!(
                    serde_json::from_value::<Box<TransitEventsRange>>(collection(supplied))
                        .is_err(),
                    "nested {field}"
                );
            }
        }
        for (field, invalid) in [
            ("p1_name", json!(31)),
            ("p2_name", json!(true)),
            ("aspect", json!([])),
            ("exact_moment", json!(31)),
            ("applying_start", json!(false)),
            ("separating_end", json!([])),
            ("min_orb", json!("not-orb")),
            ("min_orb", json!("NaN")),
            ("orb_rate", json!("not-rate")),
        ] {
            let mut supplied = original.clone();
            supplied[field] = invalid;
            assert!(
                serde_json::from_value::<TransitEvent>(supplied.clone()).is_err(),
                "{field}"
            );
            assert!(
                serde_json::from_value::<Box<TransitEventsRange>>(collection(supplied)).is_err(),
                "nested {field}"
            );
        }
        for invalid in [
            json!({}),
            json!({"events":null}),
            json!({"events":[null]}),
            json!({"events":[],"subject":[]}),
        ] {
            assert!(serde_json::from_value::<Box<TransitEventsRange>>(invalid).is_err());
        }
    }

    #[test]
    fn stored_transit_event_subjects_reuse_the_canonical_dated_reader() {
        let mut subject: Value = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/validation/references/reference-ephemeris-series-transits/natal.json"
        )))
        .unwrap();
        subject["is_diurnal"] = json!(true);
        let expected =
            crate::subjects::subject::dated_subject_from_model_document(&subject).unwrap();
        for raw in [json!("TrUe"), json!(1)] {
            let mut supplied = subject.clone();
            supplied["is_diurnal"] = raw;
            let model: Box<TransitEventsRange> =
                serde_json::from_value(json!({"events":[],"subject":supplied})).unwrap();
            assert_eq!(model.subject.as_ref(), Some(expected.as_ref()));
        }
        for raw in [None, Some(Value::Null)] {
            let mut supplied = subject.clone();
            supplied.as_object_mut().unwrap().remove("is_diurnal");
            if let Some(raw) = raw {
                supplied["is_diurnal"] = raw;
            }
            assert!(
                serde_json::from_value::<Box<TransitEventsRange>>(
                    json!({"events":[],"subject":supplied})
                )
                .is_err()
            );
        }
        let mut malformed = subject;
        malformed["name"] = json!([]);
        assert!(
            serde_json::from_value::<Box<TransitEventsRange>>(
                json!({"events":[],"subject":malformed})
            )
            .is_err()
        );
    }
}
