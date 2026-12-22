//! Neutral engine data/mode diagnostics.
//!
//! Report the configured calculation mode, data requested and source actually
//! used. [`DataIdentity`] distinguishes a file selection from a served result.
//! LibEphemeris reports a mode (`leb`, `auto`, `skyfield` or `horizons`), precision
//! tier and network policy. The bound LEB image runs with sealed networking.
//!
//! `KERYKEION_LEB_MODE` overrides the offline default. The CLI presents the resolved status.

use std::collections::BTreeMap;

use crate::backend::{DataIdentity, EngineId};
use crate::foundation::error::{KerykeionError, Result};

/// Valid `KERYKEION_LEB_MODE` values at the pin, in source order.
///
/// The tuple lives in `kerykeion.ephemeris_backend.backend` as
/// `VALID_LEB_MODES` (kept unconditional so out-of-tree diagnostic scripts
/// can import it); it is mirrored here so the migration-only vocabulary can
/// be parsed and validated without a LibEphemeris adapter present.
pub const VALID_LEB_MODES: [&str; 4] = ["leb", "auto", "skyfield", "horizons"];

/// A LibEphemeris calculation mode.
///
/// These four values are the complete `KERYKEION_LEB_MODE` domain at the
/// pin. Per-mode semantics below describe the source contract, not blanket
/// adapter support. The bound-image LibEphemeris adapter implements the LEB
/// regime; other modes require explicit provider/data composition.
///
/// * [`LebCalculationMode::Leb`] — mandatory precomputed `.leb` binaries;
///   the backend raises (`RuntimeError`) when no `.leb` file is found
///   rather than substituting a planetary model.
/// * [`LebCalculationMode::Auto`] — offline planetary positions use LEB, then
///   an available local JPL kernel, then the optional `DE441-H1` series.
/// * [`LebCalculationMode::Skyfield`] — always Skyfield/DE440.
/// * [`LebCalculationMode::Horizons`] — accepted by the pinned mode gate
///   and forwarded to `set_calc_mode`; further operational semantics are
///   owned by the LibEphemeris producer and are not restated here.
///
/// ```
/// use kerykeion_core::backend::diagnostics::LebCalculationMode;
///
/// assert_eq!(LebCalculationMode::parse("LEB ")?.as_str(), "leb");
/// let default = if cfg!(feature = "analytical") { "auto" } else { "leb" };
/// assert_eq!(LebCalculationMode::default().as_str(), default);
/// # Ok::<(), kerykeion_core::foundation::error::KerykeionError>(())
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LebCalculationMode {
    /// Mandatory `.leb` binaries for stored planetary states.
    Leb,
    /// Local LEB, then local JPL, then enabled analytical planetary series.
    Auto,
    /// Always Skyfield/DE440.
    Skyfield,
    /// Horizons-backed mode (producer-owned semantics).
    Horizons,
}

impl LebCalculationMode {
    /// Stable mode string (`"leb"`, `"auto"`, `"skyfield"`, `"horizons"`).
    pub fn as_str(self) -> &'static str {
        match self {
            LebCalculationMode::Leb => "leb",
            LebCalculationMode::Auto => "auto",
            LebCalculationMode::Skyfield => "skyfield",
            LebCalculationMode::Horizons => "horizons",
        }
    }

    /// Parse one `KERYKEION_LEB_MODE` value with the source's rules.
    ///
    /// The input is stripped of surrounding whitespace and lowercased
    /// (mirroring `.strip().lower()` at the pin) before the membership
    /// check. Anything outside [`VALID_LEB_MODES`] is an
    /// [`KerykeionError::InvalidConfiguration`] naming the valid set —
    /// the typed analogue of the source `ValueError` (whose tuple renders
    /// with single quotes; Rust renders with double quotes, documented
    /// here rather than byte-matched). The reported value is the raw
    /// input; the pin reports the stripped/lowered form (so `"JPL "` fails
    /// as `'jpl'` there and `"JPL "` here) — same rejection, different echo.
    ///
    /// ```
    /// use kerykeion_core::backend::diagnostics::LebCalculationMode;
    ///
    /// assert!(LebCalculationMode::parse("jpl").is_err());
    /// assert!(LebCalculationMode::parse("").is_err());
    /// # Ok::<(), kerykeion_core::foundation::error::KerykeionError>(())
    /// ```
    pub fn parse(value: &str) -> Result<Self> {
        match value.trim().to_lowercase().as_str() {
            "leb" => Ok(LebCalculationMode::Leb),
            "auto" => Ok(LebCalculationMode::Auto),
            "skyfield" => Ok(LebCalculationMode::Skyfield),
            "horizons" => Ok(LebCalculationMode::Horizons),
            _ => Err(KerykeionError::InvalidConfiguration(format!(
                "Invalid KERYKEION_LEB_MODE={:?}. Must be one of {:?}.",
                value, VALID_LEB_MODES,
            ))),
        }
    }
}

impl Default for LebCalculationMode {
    /// Default to offline Auto only when the embedded planetary series is available.
    fn default() -> Self {
        if cfg!(feature = "analytical") {
            Self::Auto
        } else {
            Self::Leb
        }
    }
}

/// Which calculation regime a diagnostics report belongs to.
///
/// A file-based selection records its source on [`DataIdentity`]. Only
/// LibEphemeris reports a calculation mode, tier and network policy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CalculationModeStatus {
    /// File selection without an LEB calculation mode.
    SwissFileSelection,
    /// LibEphemeris calculation regime.
    ///
    /// `precision_tier` and `network_policy` are opaque engine strings
    /// (read off `get_precision_tier` / `get_network_policy`): at the pin
    /// the only evidenced policy is `"sealed"`, required alongside
    /// `"leb"` mode, and the tier vocabulary is producer-owned, so neither
    /// is narrowed to an enum here. Inventing variants would fabricate
    /// producer capabilities.
    LibEphemeris {
        /// Pinned calculation mode.
        mode: LebCalculationMode,
        /// Engine precision tier, verbatim.
        precision_tier: String,
        /// Engine network policy, verbatim.
        network_policy: String,
    },
}

/// What actually served: engine, version, data and calculation regime.
///
/// `engine_version` is `None` when the engine exposes no runtime version
/// accessor — unavailable metadata stays unavailable (see
/// `docs/backend-contract.md`), never a build-system string relabelled as
/// an engine claim. The `identity` pair always describes what *actually*
/// served alongside what was requested, so file fallbacks stay explicit.
/// Only the LibEphemeris variant carries LEB settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineDiagnostics {
    /// Engine that answered.
    pub engine: EngineId,
    /// Engine version, when the engine reports one (`None` otherwise).
    pub engine_version: Option<String>,
    /// Requested-vs-actual data identity.
    pub identity: DataIdentity,
    /// Calculation regime reported by the provider.
    pub mode: CalculationModeStatus,
}

/// Capability: report neutral engine diagnostics.
///
/// Diagnostic-only surface: no factory consumes this trait (subjects carry
/// their own per-point fallback warnings and house-ring records instead).
/// The CLI can supplement these diagnostics with its own file inventory.
pub trait DiagnosticsService {
    /// Engine answering through this service.
    fn engine(&self) -> EngineId;

    /// Diagnostics snapshot for this backend instance.
    fn diagnostics(&self) -> EngineDiagnostics;
}

// ---------------------------------------------------------------------------
// Per-body coverage, per-call tracing, LEB inventory
// ---------------------------------------------------------------------------

/// Advisory coverage window of one body at one requested instant.
///
/// Port of the `get_body_coverage(body_id, jd)` object (rc14 date-aware form:
/// both arguments are required — a regression to the old one-argument call
/// raises `TypeError` upstream, pinned by
/// `test_inventory_range_does_not_preempt_engine_source_selection`).
/// Observed fields at the pin: `jd_start`, `jd_end`, `precision_class`,
/// `reviewed`, plus the `contains(jd)` predicate consumed by the optional-
/// point warning path (`date_outside_ephemeris_coverage`) and the traced-
/// point provenance path (window + review flag copied onto the point).
///
/// Coverage is advisory metadata only: the factory still calls the engine
/// for the requested date even when the window does not contain it (the
/// engine owns source selection, including any permitted local fallback),
/// so this object must never gate a calculation — it only labels the result
/// and grades omission warnings. There is no coverage inventory for catalog
/// stars or house geometry (angles, cusps): their window and review flag
/// stay unset, exactly like the source.
///
/// Units: the producer's stored Julian-Day bounds (TT for physical LEB
/// coefficient rows). The source compares its requested UT JD directly with
/// those advisory numbers; they are copied unchanged, not silently shifted
/// by Delta-T or padded for apparent-place light time. `precision_class` is
/// the producer's verbatim grade; `reviewed` identifies a manifest artifact,
/// not this consumer's scientific acceptance.
///
/// ```
/// use kerykeion_core::backend::diagnostics::BodyCoverage;
///
/// let chiron = BodyCoverage {
///     jd_start: 2_400_000.0,
///     jd_end: 2_500_000.0,
///     precision_class: "ephemeris".to_owned(),
///     reviewed: true,
/// };
/// assert!(chiron.contains(2_451_545.0));
/// assert!(!chiron.contains(1_000_000.0));
/// ```
#[derive(Debug, Clone, PartialEq)]
pub struct BodyCoverage {
    /// First stored Julian-Day bound of the serving source (see type units).
    pub jd_start: f64,
    /// Last stored Julian-Day bound of the serving source (see type units).
    pub jd_end: f64,
    /// Producer's verbatim precision grade for this body/window.
    pub precision_class: String,
    /// Whether the serving artifact passed the producer review gate.
    pub reviewed: bool,
}

impl BodyCoverage {
    /// Whether `julian_day` (UT) falls inside the window, endpoints included.
    ///
    /// The inclusive-bounds reading is the neutral convention of this port;
    /// the producer owns the exact edge semantics of its own inventory.
    pub fn contains(&self, julian_day: f64) -> bool {
        self.jd_start <= julian_day && julian_day <= self.jd_end
    }
}

/// Map a backend source label to the precision class it honestly supports.
///
/// Port of `_precision_class_for_source` with `_EPHEMERIS_GRADE_SOURCES` at
/// the pin (`kerykeion/astrological_subject/factory.py`). The scale is shared
/// by every traced quantity — planets, minor bodies and fixed stars come out
/// of the same dispatcher, so they are graded by one rule, compared
/// lowercased:
///
/// * labels starting with `"keplerian"` → `"approximate"` (traced local
///   Keplerian fallback, e.g. Chiron outside its LEB range);
/// * labels starting with `"analytical"` or `"de441-h1"` → `"analytical"`;
/// * `"leb"`, `"spk"`, `"skyfield"` (the tabulated-ephemeris reads) →
///   `"ephemeris"`;
/// * anything else — ASSIST (the live n-body integration fallback, which the
///   producer itself classifies as `"numerical-model"`) and any label a
///   future producer adds — → `"numerical-model"`, never promoted to
///   `"ephemeris"`. Defaulting unknown labels to `"ephemeris"` would overstate
///   them.
///
/// `"Derived"` and `"mixed"` are factory-level provenance values (antipodes,
/// Lots), not backend labels, and are never produced here.
///
/// ```
/// use kerykeion_core::backend::diagnostics::precision_class_for_source_label;
///
/// assert_eq!(precision_class_for_source_label("LEB"), "ephemeris");
/// assert_eq!(precision_class_for_source_label("Skyfield"), "ephemeris");
/// assert_eq!(precision_class_for_source_label("Keplerian"), "approximate");
/// assert_eq!(precision_class_for_source_label("Analytical"), "analytical");
/// assert_eq!(precision_class_for_source_label("ASSIST"), "numerical-model");
/// assert_eq!(
///     precision_class_for_source_label("SomeFutureBackend"),
///     "numerical-model"
/// );
/// ```
pub fn precision_class_for_source_label(source: &str) -> &'static str {
    let normalized = source.to_lowercase();
    precision_class_with::<std::convert::Infallible>(|test| {
        Ok(match test {
            PrecisionLabelTest::Prefix(prefix) => normalized.starts_with(prefix),
            PrecisionLabelTest::EphemerisGrade => {
                matches!(
                    normalized.as_str(),
                    "leb" | "spk" | "skyfield" | "nativejpl"
                )
            }
        })
    })
    .expect("infallible string predicates")
}

/// Keep a source label only when every observation in an isolated trace agrees.
pub fn unique_trace_source(mut labels: impl Iterator<Item = String>) -> Option<String> {
    let first = labels.next()?;
    labels.all(|label| label == first).then_some(first)
}

/// Ordered normalized-label predicates, shared by typed and live metadata.
pub enum PrecisionLabelTest {
    /// Apply the original startswith operation and its truth protocol.
    Prefix(&'static str),
    /// Test membership in the declared ephemeris-grade source labels.
    EphemerisGrade,
}

/// Select an honest grade using already-normalized host string predicates.
/// Normalization remains with the existing string owner; predicate failures
/// stop immediately. No engine, observation or accuracy certification occurs.
pub fn precision_class_with<E>(
    mut test: impl FnMut(PrecisionLabelTest) -> std::result::Result<bool, E>,
) -> std::result::Result<&'static str, E> {
    if test(PrecisionLabelTest::Prefix("keplerian"))? {
        return Ok("approximate");
    }
    if test(PrecisionLabelTest::Prefix("analytical"))?
        || test(PrecisionLabelTest::Prefix("de441-h1"))?
    {
        return Ok("analytical");
    }
    if test(PrecisionLabelTest::EphemerisGrade)? {
        return Ok("ephemeris");
    }
    Ok("numerical-model")
}

/// Capability: advisory per-body coverage windows.
///
/// Returns the [`BodyCoverage`] for `body_id` at `julian_day` (UT), or `None`
/// when the backend holds no entry for that body (e.g. house-geometry-only
/// quantities, catalog stars) or exposes no coverage channel at all. `None`
/// is unavailable metadata, never a fabricated window and never an error:
/// the factory degrades to the `ephemeris_calculation_failed` / traced-label
/// arms instead.
///
/// Return `None` if per-body coverage is unavailable. An empty window would
/// misrepresent a provider that exposes no inventory.
pub trait CoverageService {
    /// Engine answering through this service.
    fn engine(&self) -> EngineId;

    /// Coverage window for `body_id` (native backend id) at `julian_day`.
    fn body_coverage(&self, body_id: i32, julian_day: f64) -> Option<BodyCoverage>;
}

/// Capability: read back per-call source tracing.
///
/// Returns the `{native body id: source label}` map of the current trace
/// scope (e.g. `{25: "LEB"}`), or `None` when the backend exposes no tracing
/// channel. `None` and `Some(empty)` are distinct: `None` means the channel
/// does not exist,
/// while `Some` with an empty map means the channel exists but recorded no
/// calls in scope.
///
/// Source scope contract (owned by the future adapter): tracing scopes to one
/// body's — or one fixed star's — calls and is restored after nested scopes
/// (the token reset lives in a `finally`, so an exception on the calculation
/// path cannot leak the scope into later un-scoped calls). The star scope
/// harvests a single label only when the map holds exactly one distinct
/// label; zero labels (untraced path) or several (no single label describes
/// the result) stay unannotated rather than assert an unbacked provenance.
/// The pin reads the single recorded label by construction
/// (`next(iter(trace_map.values()))` — one scope per star admits at most
/// one body, per `_star_source_trace`); the exactly-one rule additionally
/// refuses a multi-label map a future producer might record instead of
/// silently taking the first.
/// The scope-guard mechanics themselves live with the future LibEphemeris
/// adapter; this trait is the diagnostic read end.
pub trait TraceService {
    /// Engine answering through this service.
    fn engine(&self) -> EngineId;

    /// Trace map of the current scope, or `None` without a channel.
    fn trace_results(&self) -> Option<BTreeMap<i32, String>>;

    /// Open an isolated trace scope, when the engine has one.
    ///
    /// Keep the returned guard alive while calculating and harvesting
    /// [`Self::trace_results`]. Its drop restores any enclosing scope,
    /// including on an early error or panic. Backends without trace lifecycle
    /// support return `None`; the default preserves existing implementations.
    /// Guards are intentionally not required to be `Send`: thread-scoped
    /// engines must restore state on the thread that opened it.
    ///
    /// ```
    /// use kerykeion_core::backend::diagnostics::TraceService;
    /// use std::collections::BTreeMap;
    ///
    /// fn traced_call<B: TraceService + ?Sized, T>(
    ///     backend: &B, calculate: impl FnOnce() -> T,
    /// ) -> (T, Option<BTreeMap<i32, String>>) {
    ///     let _scope = backend.begin_trace_scope();
    ///     let result = calculate();
    ///     (result, backend.trace_results()) // harvest before guard drop
    /// }
    /// ```
    fn begin_trace_scope(&self) -> Option<Box<dyn TraceScope + '_>> {
        None
    }
}

/// Opaque lifetime guard for an engine's isolated computation trace.
///
/// The adapter owns its restoration logic through `Drop`; no dependency token
/// or global-state API crosses this boundary. Harvest via [`TraceService`]
/// before dropping the guard. Nested scopes must be dropped in stack order.
/// There is no astronomical computation or fabricated source label here.
pub trait TraceScope {}

/// Owned shape of the `get_leb_inventory()` result.
///
/// Observed keys at the pin (via `cli/kerykeion_cli/diagnostics.py`
/// `_libephemeris_detail`): `ready`, `error`, `files`, `body_count`. The CLI
/// detail pairs them with `data_dir` — but the producer exposes no public
/// accessor for its data directory, so the CLI re-applies the producer rule
/// (`LIBEPHEMERIS_DATA_DIR` or `~/.libephemeris`); that rule belongs to the
/// future adapter / CLI layer and is not restated as a helper here.
///
/// ```
/// use kerykeion_core::backend::diagnostics::LebInventory;
///
/// let inventory = LebInventory {
///     ready: true,
///     files: vec!["a.leb".to_owned(), "b.leb".to_owned()],
///     body_count: Some(2),
///     error: None,
/// };
/// assert_eq!(inventory.file_count(), 2);
/// assert!(inventory.is_ready());
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LebInventory {
    /// Whether the LEB reader is ready to serve.
    pub ready: bool,
    /// Inventory file entries (names/paths as reported by the producer).
    pub files: Vec<String>,
    /// Bodies covered by the inventory, when the producer reports it.
    pub body_count: Option<u64>,
    /// Producer error text, when the inventory itself failed.
    pub error: Option<String>,
}

impl LebInventory {
    /// Number of inventory file entries.
    pub fn file_count(&self) -> usize {
        self.files.len()
    }

    /// Whether the reader is ready and reports no inventory error.
    pub fn is_ready(&self) -> bool {
        self.ready && self.error.is_none()
    }
}

/// Capability: report the LEB file inventory.
///
/// Returns the [`LebInventory`], or `None` on engines without one.
/// An inventory query that failed returns `Some`
/// with `error` set, never `None`: absence of the channel and failure of the
/// channel are distinct outcomes.
pub trait LebInventoryService {
    /// Engine answering through this service.
    fn engine(&self) -> EngineId;

    /// LEB inventory, or `None` on engines without one.
    fn leb_inventory(&self) -> Option<LebInventory>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_modes_parse_case_and_whitespace_insensitive() {
        assert_eq!(
            LebCalculationMode::parse("leb"),
            Ok(LebCalculationMode::Leb)
        );
        assert_eq!(
            LebCalculationMode::parse("LEB "),
            Ok(LebCalculationMode::Leb)
        );
        assert_eq!(
            LebCalculationMode::parse("  Auto"),
            Ok(LebCalculationMode::Auto)
        );
        assert_eq!(
            LebCalculationMode::parse("SKYFIELD"),
            Ok(LebCalculationMode::Skyfield)
        );
        assert_eq!(
            LebCalculationMode::parse("\tHorizons\n"),
            Ok(LebCalculationMode::Horizons)
        );
    }

    #[test]
    fn mode_strings_round_trip() {
        for mode in [
            LebCalculationMode::Leb,
            LebCalculationMode::Auto,
            LebCalculationMode::Skyfield,
            LebCalculationMode::Horizons,
        ] {
            assert_eq!(LebCalculationMode::parse(mode.as_str()), Ok(mode));
        }
        assert_eq!(VALID_LEB_MODES, ["leb", "auto", "skyfield", "horizons"]);
    }

    #[test]
    fn invalid_modes_name_the_valid_set() {
        for bad in ["", "   ", "jpl", "leb2", "sky-field", "sealed"] {
            let err = LebCalculationMode::parse(bad).expect_err("must reject");
            let text = err.to_string();
            assert!(
                text.contains("Invalid KERYKEION_LEB_MODE="),
                "unexpected text: {text}"
            );
            for valid in VALID_LEB_MODES {
                assert!(text.contains(valid), "error must name {valid}: {text}");
            }
        }
    }

    #[test]
    fn unset_mode_matches_the_compiled_planetary_providers() {
        let expected = if cfg!(feature = "analytical") {
            "auto"
        } else {
            "leb"
        };
        assert_eq!(LebCalculationMode::default().as_str(), expected);
    }

    #[test]
    fn shared_precision_predicates_stop_at_first_failure() {
        let mut calls = Vec::new();
        let result = precision_class_with(|test| match test {
            PrecisionLabelTest::Prefix(prefix) => {
                calls.push(prefix);
                if prefix == "analytical" {
                    Err("original error")
                } else {
                    Ok(false)
                }
            }
            PrecisionLabelTest::EphemerisGrade => panic!("must stop before membership"),
        });
        assert_eq!(result, Err("original error"));
        assert_eq!(calls, ["keplerian", "analytical"]);
        let result = precision_class_with::<()>(|test| match test {
            PrecisionLabelTest::Prefix("keplerian") => Ok(true),
            _ => panic!("must short circuit after first prefix"),
        });
        assert_eq!(result, Ok("approximate"));
    }

    #[test]
    fn source_labels_map_to_honest_precision_classes() {
        // Mirrors the pinned `test_trace_label_maps_to_an_honest_precision_class`
        // battery: only tabulated-ephemeris reads earn "ephemeris".
        for label in [
            "LEB",
            "leb",
            "SPK",
            "spk",
            "Skyfield",
            "SKYFIELD",
            "skyfield",
            "nativejpl",
            "NativeJPL",
        ] {
            assert_eq!(
                precision_class_for_source_label(label),
                "ephemeris",
                "{label}"
            );
        }
        for label in ["Keplerian", "keplerian", "KEPLERIAN-XYZ"] {
            assert_eq!(
                precision_class_for_source_label(label),
                "approximate",
                "{label}"
            );
        }
        for label in ["Analytical", "analytical", "analytical-model", "DE441-H1"] {
            assert_eq!(
                precision_class_for_source_label(label),
                "analytical",
                "{label}"
            );
        }
        // ASSIST is live n-body integration; unknown future labels must not
        // be promoted to "ephemeris" either.
        for label in ["ASSIST", "assist", "SomeFutureBackend", "Moshier", ""] {
            assert_eq!(
                precision_class_for_source_label(label),
                "numerical-model",
                "{label}"
            );
        }
    }

    #[test]
    fn body_coverage_contains_endpoints() {
        let coverage = BodyCoverage {
            jd_start: 2_400_000.0,
            jd_end: 2_500_000.0,
            precision_class: "ephemeris".to_owned(),
            reviewed: true,
        };
        assert!(coverage.contains(2_400_000.0));
        assert!(coverage.contains(2_500_000.0));
        assert!(coverage.contains(2_451_545.0));
        assert!(!coverage.contains(2_399_999.999));
        assert!(!coverage.contains(2_500_000.001));
    }

    #[test]
    fn leb_inventory_counts_files_and_gates_readiness() {
        let ready = LebInventory {
            ready: true,
            files: vec!["a.leb".to_owned(), "b.leb".to_owned()],
            body_count: Some(2),
            error: None,
        };
        assert_eq!(ready.file_count(), 2);
        assert!(ready.is_ready());

        let failed = LebInventory {
            ready: true,
            files: vec![],
            body_count: None,
            error: Some("no data dir".to_owned()),
        };
        assert_eq!(failed.file_count(), 0);
        assert!(!failed.is_ready());

        let not_ready = LebInventory {
            ready: false,
            files: vec![],
            body_count: None,
            error: None,
        };
        assert!(!not_ready.is_ready());
    }
}
