//! Stars, observer geometry, phenomena and crossings through owned SDK sessions.
//!
//! Portable calculations use the common primary API. Native batch and backward
//! crossing operations remain explicit because the primary interface has no
//! corresponding operation. The producer owns all clocks, frames and numerical
//! kernels. Public projection preserves complete arrays, error roles and actual
//! trace records; it does not substitute a provider or infer provenance.

use crate::backend::events::gauquelin::Request as GauquelinRequest;
use libephemeris_core::constants::{
    FLG_EQUATORIAL, FLG_HELCTR, FLG_SIDEREAL, FLG_SPEED, FLG_SWIEPH, FLG_TOPOCTR, FLG_TRUEPOS,
    NODBIT_MEAN, NODBIT_OSCU, SUN,
};
use libephemeris_core::errors::Error as LebError;
use libephemeris_core::events::{ECL2HOR, EQU2HOR, SearchDirection};
use libephemeris_core::photometry::{
    SLOT_DIAMETER, SLOT_ELONGATION, SLOT_MAGNITUDE, SLOT_PHASE, SLOT_PHASE_ANGLE,
};
use libephemeris_core::stars::{StarResolveError, fixstar_mag, fixstar2_mag, resolve_star_ref};

/// Owned raw-star failures, retaining catalog search metadata separately.
///
/// Lookup precedes native epoch/frame calculation. A miss keeps the native
/// public error Display for the original query and the resolver's search form.
/// Calculation failures retain the consumer backend taxonomy. No failed lookup
/// receives a successful trace record.
#[derive(Debug)]
pub enum RawStarError {
    /// The native catalog resolved no entry for the original query.
    NotFound {
        /// Complete native public error Display for the original query.
        message: String,
        /// Native search form: empty, name, nomenclature, sequential or v2 wildcard.
        search_type: &'static str,
    },
    /// Digits rejected by the native resolver's decimal-integer grammar.
    InvalidQuery(String),
    /// TOP was requested without an owned observer site.
    MissingObserver,
    /// The native stellar observation sampled a channel outside its coverage.
    Range(Box<super::EphemerisRange>),
    /// Native clock, provider, configuration, frame or coordinate failure.
    Calculation(KerykeionError),
}

/// Convert a data-free catalog lookup failure without acquiring an epoch.
///
/// A miss retains the original query and the resolver's search form; invalid
/// integer grammar remains distinct. Other native refusals keep their public
/// display text. Position lookup deliberately uses its separate epoch-aware
/// mapper, whose operation label and error category must not be flattened here.
fn catalog_lookup_error(query: &str, error: StarResolveError) -> RawStarError {
    catalog_error(match error {
        StarResolveError::Miss(failure) => failure.to_error(query),
        StarResolveError::Refused(error) => error,
    })
}

/// Preserve resolver metadata independently of epoch-dependent failures.
fn catalog_error(error: LebError) -> RawStarError {
    match error {
        LebError::StarNotFound {
            search_type: Some(search_type),
            ..
        } => RawStarError::NotFound {
            message: error.to_string(),
            search_type,
        },
        LebError::InvalidStarSearch { input } => RawStarError::InvalidQuery(input),
        error => RawStarError::Calculation(KerykeionError::BackendFailure(error.to_string())),
    }
}

/// Preserve catalog admission separately from genuine primary calculation failures.
fn raw_star_error<E: std::error::Error + 'static>(
    operation: &'static str,
    day: f64,
    error: E,
) -> RawStarError {
    if let Some(range) = super::EphemerisRange::from_star_error(operation, day, &error) {
        return RawStarError::Range(range);
    }
    if matches!(
        crate::backend::libephemeris::mapping::native_cause(&error),
        Some(LebError::ConfigurationMissing {
            missing_config: "observer_location",
            ..
        })
    ) {
        RawStarError::MissingObserver
    } else {
        RawStarError::Calculation(map_leb_error(operation, day, error))
    }
}

/// Which failures may leave an empty slot in the ordinary native batch.
#[derive(Clone, Copy)]
pub(super) enum StarBatchPolicy {
    /// Stop at the first failure.
    Strict,
    /// The raw API skips unresolved names only, never serving failures.
    SkipMissing,
    /// Let the SDK skip eligible per-star failures, not shared clock errors.
    SkipErrors,
}

/// Version and time scale of the native raw fixed-star entry.
///
/// Lookup/echo behavior belongs to the selected native function; the supplied
/// Julian Day keeps its declared scale and is never converted by the consumer.
#[derive(Clone, Copy)]
enum RawStarEntry {
    /// V1 name lookup at UT1, with native implied flag echo.
    V1Ut,
    /// V2 flexible lookup at UT1, with native implied flag echo.
    V2Ut,
    /// V1 name lookup at TT, with native verbatim flag echo.
    V1Tt,
    /// V2 flexible lookup at TT, with native verbatim flag echo.
    V2Tt,
}

/// Full native fixed-star place: six frame/format words, canonical name, flags.
///
/// Spherical defaults are degrees/AU and daily rates. Selected equatorial,
/// radians or XYZ formats retain their native units; no scalar is recomputed.
pub type RawStarPlace = ([f64; 6], String, i32);

impl LibEphemerisBackend {
    /// Read the native fixed physical-phenomena layout for a degenerate body.
    ///
    /// Body is the raw integer identifier. Return the existing native twenty
    /// words for Earth/ECL_NUT, otherwise None; no date, flags, image, clock
    /// or owner are acquired. Angles use degrees, illumination is a fraction
    /// and magnitude is dimensionless; native NaNs/padding remain unchanged.
    /// This metadata operation has no calculation errors or general-body
    /// photometry support and does not supply returned source flags.
    pub fn degenerate_phenomena(body: i32) -> Option<[f64; 20]> {
        libephemeris_core::photometry::degenerate_pheno(body)
    }

    /// Read native fixed-star identifier/name membership without an epoch/image.
    ///
    /// Each tuple retains the published FIXSTAR_OFFSET identifier and canonical
    /// traditional name in native table order. This is metadata only, for source
    /// integer-key dispatch, never proof of position support. No lookup grammar,
    /// clock, observer, I/O or calculation is performed; strings are owned copies.
    pub fn fixed_star_id_names() -> Vec<(i32, String)> {
        libephemeris_core::stars::list_fixed_stars()
            .iter()
            .map(|entry| (entry.id(), entry.name().to_owned()))
            .collect()
    }

    /// Resolve a v1 catalog query without acquiring a clock or image.
    ///
    /// Native names/aliases, implicit prefixes, name-before-comma, comma
    /// nomenclature and sequential grammar return the actual identifier/name.
    /// Catalog misses and invalid integer grammar keep typed metadata. This is
    /// lookup only: an identifier does not establish position/data support.
    pub fn fixed_star_query_v1(query: &str) -> std::result::Result<(i32, String), RawStarError> {
        resolve_star_ref(query)
            .map(|star| (star.star_id, star.canonical))
            .map_err(|error| catalog_lookup_error(query, error))
    }

    /// Execute the native fast batch leg with lookup before UT clock acquisition.
    ///
    /// Resolve every v1 query in input order before binding the owned provider.
    /// With `skip_missing`, native catalog misses keep None slots; invalid integer
    /// grammar always aborts. Empty/all-missing inputs return without a clock.
    /// Resolved stars use the published batch entry with retained mode, native
    /// UT-to-TT clock and east/north degree/metre site. Full places use the units
    /// of [`RawStarPlace`]; actual names/flags remain unchanged. Publish actual
    /// successful star records only after the entire native batch completes.
    ///
    /// # Errors
    ///
    /// Clock, site, provider and frame errors propagate even with `skip_missing`.
    /// Source delegated per-star callback/error policy is a separate caller leg;
    /// this method does not implement dynamic public-single replacements or
    /// substitute another engine when native serving refuses.
    pub fn batch_fixstars_ut_raw_fast(
        &self,
        queries: &[&str],
        julian_day: f64,
        flags: i32,
        skip_missing: bool,
    ) -> std::result::Result<Vec<Option<RawStarPlace>>, RawStarError> {
        let policy = if skip_missing {
            StarBatchPolicy::SkipMissing
        } else {
            StarBatchPolicy::Strict
        };
        self.star_batch(queries, julian_day, flags, policy)
    }

    /// Acquire one native UT batch, preserving skipped slots and real trace records.
    ///
    /// # Errors
    ///
    /// Propagates malformed queries, unskipped misses and terminal SDK failures.
    pub(super) fn star_batch(
        &self,
        queries: &[&str],
        julian_day: f64,
        flags: i32,
        policy: StarBatchPolicy,
    ) -> std::result::Result<Vec<Option<RawStarPlace>>, RawStarError> {
        let mut results = vec![None; queries.len()];
        let mut resolved = Vec::with_capacity(queries.len());
        for (index, query) in queries.iter().enumerate() {
            match Self::fixed_star_query_v1(query) {
                Ok((star_id, _)) => resolved.push((index, star_id, *query)),
                Err(RawStarError::NotFound { .. })
                    if !matches!(policy, StarBatchPolicy::Strict) => {}
                Err(error) => return Err(error),
            }
        }
        if resolved.is_empty() {
            return Ok(results);
        }
        let keys: Vec<_> = resolved.iter().map(|(_, _, query)| *query).collect();
        let ctx = self.context_for(None).map_err(RawStarError::Calculation)?;
        let ids: Vec<_> = resolved.iter().map(|(_, id, _)| *id).collect();
        let skip_errors = matches!(policy, StarBatchPolicy::SkipErrors);
        let places = crate::backend::libephemeris::metadata::with_star_records(&ids, || {
            libephemeris_core::native::Session::from_context(ctx).batch_fixstars_ut(
                &keys,
                julian_day,
                flags,
                skip_errors,
            )
        })
        .map_err(|error| raw_star_error("raw star batch", julian_day, error))?;
        if places.len() != resolved.len() {
            return Err(RawStarError::Calculation(KerykeionError::InternalError(
                "native fixed-star batch returned a different slot count".into(),
            )));
        }
        for ((index, _, _), place) in resolved.iter().zip(places) {
            results[*index] =
                place.map(|place| (place.values, place.canonical_name, place.returned_flags));
        }
        Ok(results)
    }

    /// Read owned catalog metadata in the published native entry order.
    ///
    /// Copy only traditional name, nomenclature, Hipparcos identifier and visual
    /// magnitude from the public static catalog. No astrometric states, epoch,
    /// position, file, observer or selected calculation backend is involved.
    /// Output tuples use that field order; identifiers are catalog numbers and
    /// visual magnitude is unitless/lower brighter, with the native passband/
    /// epoch limits. Metadata names do not establish numerical serving support
    /// or scientific accuracy. The catalog is immutable; owned strings/rows let
    /// callers build their canonical model/cache policy without vendor types.
    pub fn fixed_star_catalog_metadata() -> Vec<(String, String, i32, f64)> {
        libephemeris_core::stars::list_fixed_stars()
            .iter()
            .map(|entry| {
                (
                    entry.name().to_owned(),
                    entry.nomenclature().to_owned(),
                    entry.hip_number(),
                    entry.magnitude(),
                )
            })
            .collect()
    }

    /// Test a canonical catalog name or slug without acquiring an owner.
    ///
    /// Uses the same immutable pinned inventory as [`Self::fixed_star_catalog_metadata`].
    /// Case and separator normalization belong to Core's public catalog rules.
    pub fn fixed_star_catalog_contains(name: &str) -> bool {
        use crate::sky::fixed_stars::{
            catalog_lookup_sets_from_names, is_known_star_name_with_lookup,
        };
        use std::collections::HashSet;
        use std::sync::OnceLock;

        static LOOKUP: OnceLock<(HashSet<String>, HashSet<String>)> = OnceLock::new();
        let lookup = LOOKUP.get_or_init(|| {
            catalog_lookup_sets_from_names(
                libephemeris_core::stars::list_fixed_stars()
                    .iter()
                    .map(|entry| entry.name()),
            )
        });
        is_known_star_name_with_lookup(lookup, name)
    }

    /// Read catalog visual magnitude and canonical name with v1 search semantics.
    ///
    /// Resolve native names/aliases, implicit prefixes, name-before-comma,
    /// exact comma nomenclature or one-based sequential numbers, then read the
    /// published magnitude entry. Return the actual unitless visual magnitude
    /// (lower brighter) and canonical name, not instantaneous photometry. No
    /// epoch, position, image, mode, site or open owner is needed. Typed lookup/
    /// integer errors and magnitude-unavailable failures refuse without a guessed
    /// value, v2 search replacement or alternate catalog.
    ///
    /// ```
    /// use kerykeion_core::backend::libephemeris::LibEphemerisBackend;
    /// let named = LibEphemerisBackend::fixed_star_magnitude_v1("Sirius").unwrap();
    /// let prefix = LibEphemerisBackend::fixed_star_magnitude_v1("Siri").unwrap();
    /// assert_eq!(named, prefix);
    /// ```
    pub fn fixed_star_magnitude_v1(
        query: &str,
    ) -> std::result::Result<(f64, String), RawStarError> {
        fixstar_mag(query).map_err(catalog_error)
    }

    /// Read catalog visual magnitude and canonical name with v2 search semantics.
    ///
    /// Resolve exact names/aliases, comma nomenclature, nomenclature-sorted
    /// numbers or trailing-percent wildcard using the native catalog, then read
    /// its published magnitude entry. No JD, position, observer, mode, LEB image
    /// or open owner is needed; this static metadata remains available after
    /// close/reset. Magnitude is the unitless astronomical visual scale, lower
    /// brighter, not a calculated instantaneous photometric value. Return the
    /// actual float/name, typed native miss metadata or invalid integer grammar;
    /// magnitude-unavailable/native failures refuse without a guessed value.
    pub fn fixed_star_magnitude_v2(
        query: &str,
    ) -> std::result::Result<(f64, String), RawStarError> {
        fixstar2_mag(query).map_err(catalog_error)
    }

    /// Read one raw fixed-star place at a UT1 Julian Day using v1 lookup.
    ///
    /// Resolve the original name/alias/comma/prefix/sequential query, bind the
    /// owned LEB provider and retained sidereal selection, and acquire TT with
    /// the native bundled clock. Native wrapped serving applies center priority,
    /// corrections, fixed epochs/SIDBIT projections and output flags. TOP uses
    /// the owned global site in east/north degrees and metres; absence refuses.
    /// Return six words, the actual canonical catalog name and actual native
    /// flags. Default spherical units are degrees/AU and matching daily rates;
    /// EQUATORIAL selects RA/declination, RADIANS changes angular units, XYZ
    /// selects AU/AU-day Cartesian words, and omitted SPEED yields native zeros.
    /// Lookup, time/data/frame/site failures propagate without another engine.
    /// Only completed servings record LEB provenance. Custom live time tables
    /// and nonfinite observer geometry are not supplied by this fixed-data path.
    pub fn fixstar_ut_raw(
        &self,
        query: &str,
        julian_day: f64,
        flags: i32,
    ) -> std::result::Result<([f64; 6], String, i32), RawStarError> {
        self.raw_star_place(query, julian_day, flags, RawStarEntry::V1Ut)
    }

    /// Read a raw fixed-star UT1 place with native v2 lookup and flag echo.
    ///
    /// Exact names/aliases, comma nomenclature, nomenclature-sorted numbers and
    /// trailing-percent wildcards use the published v2 resolver. The native v2
    /// wrapped entry owns clock/corrections/center/SIDBIT/format behavior. Return
    /// full six degree/AU/daily-rate (or selected radians/XYZ) words, actual
    /// canonical name/flags and real LEB trace. Mode/USER and TOP site use this
    /// owner; lookup/time/data/frame/site failures propagate without fallback.
    /// Custom live time tables/nonfinite geometry remain provider limitations.
    pub fn fixstar2_ut_raw(
        &self,
        query: &str,
        julian_day: f64,
        flags: i32,
    ) -> std::result::Result<([f64; 6], String, i32), RawStarError> {
        self.raw_star_place(query, julian_day, flags, RawStarEntry::V2Ut)
    }

    /// Read a v2 fixed-star place directly at a TT Julian Day.
    ///
    /// Use native exact/comma/sorted-number/wildcard lookup and the TT wrapped
    /// entry, without passing the instant through a UT getter or inverting
    /// Delta-T. Return full degree/AU/daily-rate or selected radians/XYZ words,
    /// actual canonical name and native verbatim flags. Owned mode/USER/site,
    /// fixed epochs/corrections and trace remain native. Lookup/time/data/site/
    /// frame failures propagate; no fallback engine or live-table guarantee.
    pub fn fixstar2_raw(
        &self,
        query: &str,
        julian_day: f64,
        flags: i32,
    ) -> std::result::Result<([f64; 6], String, i32), RawStarError> {
        self.raw_star_place(query, julian_day, flags, RawStarEntry::V2Tt)
    }

    /// Read a v1 fixed-star place directly at a TT Julian Day.
    ///
    /// Native v1 alias/prefix/comma/sequential lookup supplies the real canonical
    /// identity; the TT wrapped entry supplies six degree/AU/daily-rate or
    /// selected radians/XYZ words and verbatim flags. TT is unchanged, not passed
    /// through a UT getter or inverted Delta-T. Owned mode/site/trace and native
    /// query/time/data/frame errors remain; no alternate engine or value guess.
    pub fn fixstar_raw(
        &self,
        query: &str,
        julian_day: f64,
        flags: i32,
    ) -> std::result::Result<([f64; 6], String, i32), RawStarError> {
        self.raw_star_place(query, julian_day, flags, RawStarEntry::V1Tt)
    }

    /// Acquire a raw star using its native version/time-scale entry protocol.
    ///
    /// Resolve first, bind the owned provider/retained mode and bundled clock,
    /// validate site after a UT clock acquisition only for UT entries, then
    /// call the corresponding wrapped entry. TT reaches the TT function
    /// unchanged; its flags echo verbatim. UT retains native implied echo.
    /// Full native words/name/flags and typed errors are transported unchanged;
    /// only a completed LEB serving records provenance. Units/domains are those
    /// of the public raw methods; no Python calculation or source inference.
    fn raw_star_place(
        &self,
        query: &str,
        julian_day: f64,
        flags: i32,
        entry: RawStarEntry,
    ) -> std::result::Result<([f64; 6], String, i32), RawStarError> {
        use libephemeris_core::native::{SessionBuilder, prepare_fixed_star};

        let v2 = matches!(entry, RawStarEntry::V2Ut | RawStarEntry::V2Tt);
        let is_ut = matches!(entry, RawStarEntry::V1Ut | RawStarEntry::V2Ut);
        let star = prepare_fixed_star(query, v2)
            .into_catalog_result()
            .map_err(|error| match error {
                LebError::StarNotFound {
                    search_type: Some(search_type),
                    ..
                } => RawStarError::NotFound {
                    message: error.to_string(),
                    search_type,
                },
                LebError::InvalidStarSearch { input } => RawStarError::InvalidQuery(input),
                error => RawStarError::Calculation(map_leb_error(
                    "raw fixed-star query",
                    julian_day,
                    error,
                )),
            })?;
        let star_id = star.star_id();
        let ctx = self.context_for(None).map_err(RawStarError::Calculation)?;
        let session = SessionBuilder::from_context(ctx)
            .build()
            .map_err(|error| raw_star_error("raw fixed star", julian_day, error))?;
        crate::backend::libephemeris::metadata::with_star_records(&[star_id], || {
            session
                .fixed_star_prepared_captured(star, julian_day, flags, is_ut)
                .into_catalog_result()
                .map(|place| (place.values, place.canonical_name, place.returned_flags))
        })
        .map_err(|error| raw_star_error("raw fixed star", julian_day, error))
    }
}

use crate::backend::SiderealModeWithParams;
use crate::backend::{
    EngineId, GauquelinRing, GauquelinRingRequest, GauquelinSectorRequest, HorizontalPosition,
    HorizontalRequest, LunarNodeCrossing, NodesApsidesData, NodesMethod, NodesService,
    ObserverService, PhenomenaData, PhenomenaService, PositionRequest, ReturnCrossingRequest,
    ReturnCrossingService, StarPosition, StarService, SunAltitude,
};
use crate::configuration::settings::BodyId;
use crate::foundation::enums::ZodiacType;
use crate::foundation::error::{KerykeionError, Result};
use crate::foundation::points::AstrologicalPoint;

use crate::backend::libephemeris::mapping::diagnostic_body;
use crate::foundation::systems::Perspective;

use super::{LibEphemerisBackend, map_body, map_leb_error, normalize, unknown_body};

/// Carry the domain error and the optional original SDK public message.
pub(super) struct PhenomenaError {
    cause: KerykeionError,
    projection: PhenomenaErrorProjection,
}

enum PhenomenaErrorProjection {
    Calculation,
    MissingObserver,
    UncuratedAsteroid(i32),
    Public(String),
}

/// Display the SDK's unknown-body error for a rejected asteroid identifier.
pub fn phenomena_unknown_body_error(body_id: i32) -> String {
    LebError::UnknownBody { body_id }.to_string()
}

/// Native configuration record for a TOP request without a site.
///
/// The adapter recognizes this case before opening the calculation session.
/// Use the SDK's structured error and display for the public projection.
pub fn phenomena_observer_error() -> (String, &'static str) {
    let suggestion = "FLG_TOPOCTR requires a configured observer site";
    let error = LebError::ConfigurationMissing {
        missing_config: "observer_location",
        suggestion,
    };
    (error.to_string(), suggestion)
}

impl PhenomenaError {
    fn calculation(cause: KerykeionError) -> Self {
        Self {
            cause,
            projection: PhenomenaErrorProjection::Calculation,
        }
    }

    pub(super) fn into_public(self) -> crate::backend::libephemeris::RawPositionError {
        match self.projection {
            PhenomenaErrorProjection::Public(message) => {
                crate::backend::libephemeris::RawPositionError::Public {
                    message,
                    cause: self.cause,
                }
            }
            PhenomenaErrorProjection::MissingObserver => {
                crate::backend::libephemeris::RawPositionError::MissingObserver
            }
            PhenomenaErrorProjection::UncuratedAsteroid(body) => {
                crate::backend::libephemeris::RawPositionError::UncuratedAsteroid(body)
            }
            PhenomenaErrorProjection::Calculation => {
                crate::backend::libephemeris::RawPositionError::Calculation(self.cause)
            }
        }
    }
}

impl LibEphemerisBackend {
    /// Use the same owner frame as position reads for built-in LEB events.
    /// Other modes still build their original operation-owned primary session.
    pub(super) fn with_event_session<T>(
        &self,
        read: impl FnOnce(&libephemeris_core::api::Session) -> Result<T>,
    ) -> Result<T> {
        if let Some(session) = self.retained_position_session(None) {
            let session = session.map_err(super::runtime::ContextAdmissionError::into_domain)?;
            return read(&session);
        }
        read(&crate::backend::libephemeris::primary_session(
            self.context_for(None)?,
        )?)
    }

    /// Bind explicit sidereal and observer settings without calculating a place.
    fn phenomena_context(
        &self,
        mode: Option<SiderealModeWithParams>,
        topo: Option<(f64, f64, f64)>,
        flags: i32,
        day: f64,
    ) -> std::result::Result<libephemeris_core::context::EphemerisContext, PhenomenaError> {
        let selection = mode
            .map(|mode| {
                Self::sidereal_selection(
                    ZodiacType::Sidereal,
                    Some(mode.mode),
                    mode.custom_t0,
                    mode.custom_ayan_t0,
                )
            })
            .transpose()
            .map_err(PhenomenaError::calculation)?
            .flatten();
        let mut context = self
            .context_for(selection)
            .map_err(PhenomenaError::calculation)?;
        if flags & FLG_TOPOCTR != 0 {
            let (lon, lat, height) = self.effective_topo(topo).ok_or_else(|| PhenomenaError {
                cause: KerykeionError::InvalidConfiguration(
                    "topocentric pheno requires an explicit observer".into(),
                ),
                projection: PhenomenaErrorProjection::MissingObserver,
            })?;
            context.set_observer(
                libephemeris_core::context::Observer::new(lon, lat, height).map_err(|error| {
                    PhenomenaError::calculation(map_leb_error("phenomena observer", day, error))
                })?,
            );
        }
        Ok(context)
    }

    /// Read all twenty physical-phenomena words at a TT Julian day.
    ///
    /// # Arguments
    ///
    /// * `julian_day_tt` - Terrestrial Time Julian day.
    /// * `body`, `flags` - Native integer identifier and calculation bitmask.
    /// * `mode` - Optional named sidereal mode with TT epoch and degree offset.
    /// * `topo` - Optional east/north degree and metre observer for TOP.
    ///
    /// # Returns
    ///
    /// The complete native array: phase angle in degrees, illumination fraction,
    /// elongation and apparent diameter in degrees, magnitude, lunar parallax
    /// in degrees and the remaining native slots. No scalar is recomputed.
    ///
    /// # Errors
    ///
    /// Native degenerate-body metadata precedes context admission. Missing TOP
    /// observers and uncurated asteroids keep their public typed roles; other
    /// clock, provider, flag and model failures propagate from the primary API.
    pub fn pheno_tt_raw(
        &self,
        julian_day_tt: f64,
        body: i32,
        flags: i32,
        mode: Option<SiderealModeWithParams>,
        topo: Option<(f64, f64, f64)>,
    ) -> std::result::Result<[f64; 20], crate::backend::libephemeris::RawPositionError> {
        use crate::backend::libephemeris::RawPositionError;
        if let Some(values) = libephemeris_core::photometry::degenerate_pheno(body) {
            return Ok(values);
        }
        if flags
            & (libephemeris_core::constants::FLG_NOABERR
                | libephemeris_core::constants::FLG_NOGDEFL)
            == 0
            || body == SUN
        {
            if flags & FLG_TOPOCTR != 0 && self.effective_topo(topo).is_none() {
                return Err(RawPositionError::MissingObserver);
            }
            let id = libephemeris_core::positions::remap_ast_offset(body);
            if id > libephemeris_core::constants::AST_OFFSET
                && id < libephemeris_core::constants::FIXSTAR_OFFSET
                && libephemeris_core::minor_bodies::minor_body_elements(id).is_none()
            {
                return Err(RawPositionError::UncuratedAsteroid(id));
            }
        }
        self.read_phenomena(julian_day_tt, body, flags, mode, topo, true)
            .map(|(_, values)| values)
            .map_err(PhenomenaError::into_public)
    }

    /// Retain the SDK result and public error while selecting the native clock.
    pub(super) fn read_phenomena(
        &self,
        julian_day: f64,
        body: i32,
        flags: i32,
        mode: Option<SiderealModeWithParams>,
        topo: Option<(f64, f64, f64)>,
        tt: bool,
    ) -> std::result::Result<(i32, [f64; 20]), PhenomenaError> {
        let (operation, advisory) = if tt {
            ("raw TT phenomena", "raw TT phenomena advisory")
        } else {
            ("raw UT phenomena", "raw UT phenomena advisory")
        };
        let calculate = |session: &libephemeris_core::api::Session| {
            if tt {
                session.pheno(julian_day, body, flags)
            } else {
                session.pheno_ut(julian_day, body, flags)
            }
        };
        // With no operation-specific site or sidereal mode, raw and typed
        // events can use the same validated LEB session and owner settings.
        let native_result = if mode.is_none() && flags & FLG_TOPOCTR == 0 {
            self.with_event_session(|session| Ok(calculate(session)))
                .map_err(PhenomenaError::calculation)?
        } else {
            let context = self.phenomena_context(mode, topo, flags, julian_day)?;
            let session = crate::backend::libephemeris::primary_session(context)
                .map_err(PhenomenaError::calculation)?;
            calculate(&session)
        };
        let result = native_result.map_err(|error| {
            let projection = match crate::backend::libephemeris::mapping::native_cause(&error) {
                Some(
                    cause @ LebError::ConfigurationMissing {
                        missing_config: "jpl_source_access",
                        ..
                    },
                ) => PhenomenaErrorProjection::Public(cause.to_string()),
                Some(LebError::UnknownBody { body_id })
                    if *body_id > libephemeris_core::constants::AST_OFFSET
                        && *body_id < libephemeris_core::constants::FIXSTAR_OFFSET =>
                {
                    PhenomenaErrorProjection::UncuratedAsteroid(*body_id)
                }
                _ => PhenomenaErrorProjection::Calculation,
            };
            PhenomenaError {
                projection,
                cause: map_leb_error(operation, julian_day, error),
            }
        })?;
        if !result.diagnostic.is_empty() {
            return Err(PhenomenaError::calculation(
                KerykeionError::UnsupportedCapability {
                    operation: advisory.into(),
                    reason: result.diagnostic,
                },
            ));
        }
        Ok(crate::backend::libephemeris::mapping::phenomena_with_flags(
            result,
        ))
    }

    /// Read the complete primary physical-phenomena record at UT1.
    ///
    /// The body identifier and flags pass unchanged to the configured session.
    /// `mode` retains its TT epoch/degree offset; TOP uses the explicit `topo`
    /// east/north degree and metre site, or this owner's captured observer.
    ///
    /// # Returns
    ///
    /// Actual returned flags and all twenty native words: angular degrees,
    /// illumination fraction, magnitude and native reserved/NaN slots.
    ///
    /// # Errors
    ///
    /// Observer, configuration, clock, data, flag and physical-model failures
    /// retain their native cause. A nonempty advisory follows the existing
    /// public unsupported-error policy. No consumer photometry or retry runs.
    pub fn pheno_ut_raw(
        &self,
        julian_day: f64,
        body: i32,
        flags: i32,
        mode: Option<SiderealModeWithParams>,
        topo: Option<(f64, f64, f64)>,
    ) -> Result<(i32, [f64; 20])> {
        self.read_phenomena(julian_day, body, flags, mode, topo, false)
            .map_err(|error| error.cause)
    }

    /// Calculate a fractional Gauquelin sector through the primary session.
    ///
    /// # Arguments
    ///
    /// * `julian_day` - UT1 Julian day.
    /// * `body`, `star_name` - Native body identifier or explicit catalog-star key.
    /// * `method` - Native geometric or rise/set method selector, 0 through 5.
    /// * `geopos` - East longitude, north latitude in degrees, height in metres.
    /// * `pressure`, `temperature` - mbar and Celsius; zeros retain SDK defaults.
    /// * `flags`, `mode` - Native flags and optional sidereal epoch/degree offset.
    ///
    /// # Returns
    ///
    /// The native clockwise sector in [1,37). The SDK owns frames, body/star
    /// places, rise/set searches and atmosphere; the consumer projects one value.
    ///
    /// # Errors
    ///
    /// Native name, observer, date, flag, coverage and absent-event failures
    /// propagate without constructing replacement geometry or another provider.
    pub fn gauquelin_sector_raw(
        &self,
        body: i32,
        star_name: Option<&str>,
        request: GauquelinRequest,
        mode: Option<SiderealModeWithParams>,
    ) -> Result<f64> {
        let GauquelinRequest {
            day: julian_day,
            method,
            observer: geopos,
            pressure,
            temperature,
            flags,
        } = request;
        let sidereal = mode
            .map(|mode| {
                Self::sidereal_selection(
                    ZodiacType::Sidereal,
                    Some(mode.mode),
                    mode.custom_t0,
                    mode.custom_ayan_t0,
                )
            })
            .transpose()?
            .flatten();
        let request_site = if flags & FLG_TOPOCTR != 0 {
            // An unavailable owner is reported before an invalid site.
            self.context_for(sidereal)?;
            libephemeris_core::context::Observer::new(geopos[0], geopos[1], geopos[2])
                .map_err(|error| map_leb_error("Gauquelin observer", julian_day, error))?;
            Some((geopos[0], geopos[1], geopos[2]))
        } else {
            None
        };
        let target = match star_name {
            Some(name) => libephemeris_core::api::Target::Star(name.to_owned()),
            None => libephemeris_core::api::Target::Body(body),
        };
        let open_session = || self.service_session(sidereal, request_site);
        // The site above already opened the data, and reported what it met.
        let session = if request_site.is_some() {
            libephemeris_core::config::inspect_available_data(open_session)
        } else {
            open_session()
        }?;
        session
            .gauquelin_sector(
                julian_day,
                &target,
                method,
                geopos,
                pressure,
                temperature,
                flags,
            )
            .map(|result| result.value)
            .map_err(|error| map_leb_error("raw Gauquelin sector", julian_day, error))
    }
}

/// Map a neutral body id or refuse it before any engine call.
///
/// Unknown ids surface as `UnsupportedCapability` (the factory's explicit
/// warn-and-skip arm), never as an engine failure.
fn leb_body(point: AstrologicalPoint, julian_day: f64, id: i32) -> Result<i32> {
    map_body(id).ok_or_else(|| unknown_body(point, julian_day, id))
}

/// One native scalar request over an already resolved catalog hit.
type ScalarStarRead<'a> = dyn Fn(i32) -> std::result::Result<RawStarPlace, LebError> + 'a;

impl LibEphemerisBackend {
    /// Resolve one catalog hit, then serve it with the configured SDK session.
    /// The operation owns all returned data and publishes a trace only after
    /// every scalar read it requires has completed successfully.
    fn with_star_read<T>(
        &self,
        catalog_name: &str,
        request: &PositionRequest,
        operation: impl FnOnce(i32, i32, &ScalarStarRead<'_>) -> std::result::Result<T, LebError>,
    ) -> Result<T> {
        use crate::backend::diagnostics::TraceService;
        let _star_scope = self.begin_trace_scope();
        let query = catalog_name.replace('_', " ");
        let calculation_error = |error| {
            map_leb_error(
                &format!("fixed star '{catalog_name}'"),
                request.julian_day,
                error,
            )
        };
        let star = libephemeris_core::native::prepare_fixed_star(&query, true)
            .into_catalog_result()
            .map_err(calculation_error)?;
        let star_id = star.star_id();
        let sidereal = Self::sidereal_selection(
            request.zodiac,
            request.sidereal,
            request.custom_ayanamsa_t0,
            request.custom_ayanamsa_ayan_t0,
        )?;
        let observer = request
            .observer
            .filter(|_| request.perspective == Perspective::Topocentric);
        let perspective = match (request.perspective, observer) {
            (Perspective::Topocentric, None) => Perspective::ApparentGeocentric,
            (perspective, _) => perspective,
        };
        let mut flags = FLG_SWIEPH | FLG_SPEED | Self::center_flags(perspective);
        if sidereal.is_some() {
            flags |= FLG_SIDEREAL;
        }
        let session = self.star_session(sidereal, observer)?;
        crate::backend::libephemeris::metadata::with_star_records(&[star_id], || {
            let read = |flags| {
                session
                    .fixed_star_prepared_captured(star.clone(), request.julian_day, flags, true)
                    .into_catalog_result()
                    .map(|place| (place.values, place.canonical_name, place.returned_flags))
            };
            operation(star_id, flags, &read)
        })
        .map_err(calculation_error)
    }

    /// Other provider/perspective/raw-mode owners keep their complete service.
    fn narrow_star_projection(&self, request: &PositionRequest) -> bool {
        self.lifecycle.requested_mode() == crate::backend::diagnostics::LebCalculationMode::Leb
            && self.raw_sidereal.is_none()
            && request.perspective == crate::foundation::systems::Perspective::ApparentGeocentric
            && request.planetocentric_center.is_none()
    }
}

impl StarService for LibEphemerisBackend {
    fn engine(&self) -> EngineId {
        EngineId::LibEphemeris
    }

    /// Complete chart-frame place and separate tropical declination.
    /// Both original scalar operations retain their flags, clocks and order;
    /// magnitude uses the same resolved catalog hit. Both places use the
    /// supplied observer for a topocentric request.
    /// Only successful completed servings receive an actual LEB trace record.
    fn star(&self, catalog_name: &str, request: &PositionRequest) -> Result<StarPosition> {
        self.with_star_read(catalog_name, request, |star_id, flags, read| {
            let (ecl, name, _) = read(flags)?;
            let (equ, _, _) = read((flags & !FLG_SIDEREAL) | FLG_EQUATORIAL)?;
            let magnitude = libephemeris_core::stars::star_magnitude(star_id);
            Ok(StarPosition {
                name,
                longitude: normalize(ecl[0]),
                latitude: ecl[1],
                speed: ecl[3],
                declination: equ[1],
                magnitude,
                source: crate::backend::EphemerisSource::Leb,
                precision_class: crate::backend::PrecisionClass::Ephemeris,
                source_is_requested: true,
            })
        })
    }

    /// Acquire the original ecliptic scalar without requesting declination.
    /// The complete fallback preserves other owners' native routes and failures.
    fn star_ecliptic(
        &self,
        catalog_name: &str,
        request: &PositionRequest,
    ) -> Result<crate::backend::StarEclipticPosition> {
        use crate::backend::{EphemerisSource, PrecisionClass, StarEclipticPosition};
        if !self.narrow_star_projection(request) {
            return self
                .star(catalog_name, request)
                .map(StarEclipticPosition::from);
        }
        self.with_star_read(catalog_name, request, |_, flags, read| {
            let (ecl, _, _) = read(flags)?;
            Ok(StarEclipticPosition {
                longitude: normalize(ecl[0]),
                latitude: ecl[1],
                speed: ecl[3],
                declination: None,
                source: EphemerisSource::Leb,
                precision_class: PrecisionClass::Ephemeris,
                source_is_requested: true,
            })
        })
    }

    /// Acquire only the original tropical equatorial scalar when requested.
    fn star_declination(&self, catalog_name: &str, request: &PositionRequest) -> Result<f64> {
        if !self.narrow_star_projection(request) {
            return self
                .star(catalog_name, request)
                .map(|star| star.declination);
        }
        self.with_star_read(catalog_name, request, |_, flags, read| {
            let (equ, _, _) = read((flags & !FLG_SIDEREAL) | FLG_EQUATORIAL)?;
            Ok(equ[1])
        })
    }
}

impl LibEphemerisBackend {
    /// Project celestial angles to a complete horizontal triple at UT.
    ///
    /// Read this owner's native clock/frame context once. Flag zero selects
    /// ecliptic longitude/latitude, otherwise equatorial RA/declination, all
    /// in degrees. Geographic position is east longitude/north latitude in
    /// degrees and height in metres; pressure is mbar, temperature Celsius.
    /// Nonpositive pressure estimates the standard atmosphere at that height.
    /// Return south-westward azimuth, true altitude and apparent altitude in
    /// degrees, preserving native refraction/dip policy without normalization.
    /// Distance is irrelevant. Native numeric/data/frame failures propagate;
    /// no zodiac/observer setter, alternate source or refraction model is used.
    pub fn azalt(
        &self,
        julian_day: f64,
        flag: i32,
        geopos: [f64; 3],
        pressure: f64,
        temperature: f64,
        angles: [f64; 2],
    ) -> Result<[f64; 3]> {
        self.horizontal_projection(
            julian_day,
            if flag == 0 { ECL2HOR } else { EQU2HOR },
            geopos,
            [pressure, temperature],
            angles,
            "raw horizon projection",
        )
    }

    fn horizontal_projection(
        &self,
        julian_day: f64,
        flag: i32,
        geopos: [f64; 3],
        atmosphere: [f64; 2],
        angles: [f64; 2],
        operation: &str,
    ) -> Result<[f64; 3]> {
        self.service_session(None, None)?
            .azalt(
                julian_day,
                flag,
                geopos,
                atmosphere[0],
                atmosphere[1],
                angles[0],
                angles[1],
            )
            .map(crate::backend::libephemeris::mapping::horizontal_angles)
            .map_err(|error| map_leb_error(operation, julian_day, error))
    }
}

impl LibEphemerisBackend {
    /// The sealed tropical Sun, read through the session of the chart's own Sun.
    ///
    /// Auto first makes the same attempt on the same stored images as a sealed
    /// session. When that attempt served the read, its words are the sealed
    /// ones, and the chart's Sun at this instant reuses the apparent state.
    /// `None` leaves the sealed session to answer, or to fail: near or outside
    /// the ends of the stored span, with registered SPK images, or without the Auto chain.
    ///
    /// # Errors
    ///
    /// Admission failures, which the sealed session reports identically, and the
    /// failure of the only read: it is never repeated through the other session.
    fn stored_sun_longitude(&self, julian_day: f64) -> Result<Option<f64>> {
        /// More than Delta-T, light time and rate sampling move a stored read.
        const MARGIN_DAYS: f64 = 2.0;
        // A record of the reads must show the complete sequence.
        if !julian_day.is_finite()
            || !self.lifecycle.uses_auto_position(SUN)
            || libephemeris_core::trace::records_operations()
        {
            return Ok(None);
        }
        // Without images the sealed session below opens, and reports, them again.
        let session = libephemeris_core::config::inspect_available_data(|| {
            self.planetary_session(None, None)
        })?;
        let context = session.context();
        let well_inside = |file: &libephemeris_core::leb::LebFile| {
            file.body_coverage(SUN).is_ok_and(|span| {
                span.is_some_and(|(start, end)| {
                    start + MARGIN_DAYS <= julian_day && julian_day <= end - MARGIN_DAYS
                })
            })
        };
        if !context.spk_registry().is_empty() || !context.leb_files().iter().any(well_inside) {
            return Ok(None);
        }
        let _scope = self.owned_trace_scope();
        let sun = session
            .calc_ut(julian_day, SUN, FLG_SWIEPH | FLG_SPEED)
            .map_err(|error| map_leb_error("position", julian_day, error))?;
        let served_from_images = super::horizons::successful_source(SUN)
            .is_ok_and(|(_, source, _)| source == crate::backend::EphemerisSource::Leb);
        Ok(served_from_images.then_some(sun.values[0]))
    }
}

impl ObserverService for LibEphemerisBackend {
    fn engine(&self) -> EngineId {
        EngineId::LibEphemeris
    }

    /// True altitude of the Sun above the horizon, in degrees.
    ///
    /// Sect helper: a tropical geocentric Sun from one sealed `calc_ut`
    /// evaluation (ecliptic latitude 0 by construction), projected with
    /// `ECL2HOR` at pressure/temperature `(0, 0)`, independent of chart
    /// settings. The caller turns `altitude >= 0.0` into the diurnal
    /// verdict and maps errors to its own fallback, so this method never
    /// substitutes.
    fn sun_altitude(
        &self,
        julian_day: f64,
        latitude: f64,
        longitude: f64,
        altitude_m: f64,
    ) -> Result<SunAltitude> {
        // Tropical geocentric Sun, independent of chart settings.
        let longitude_of_sun = match self.stored_sun_longitude(julian_day)? {
            Some(longitude) => longitude,
            None => {
                self.service_session(None, None)?
                    .calc_ut(julian_day, SUN, FLG_SWIEPH | FLG_SPEED)
                    .map_err(|error| map_leb_error("position", julian_day, error))?
                    .values[0]
            }
        };
        let [_, altitude, _] = self.horizontal_projection(
            julian_day,
            ECL2HOR,
            [longitude, latitude, altitude_m],
            [0.0, 0.0],
            [longitude_of_sun, 0.0],
            "horizon projection",
        )?;
        Ok(SunAltitude { altitude })
    }

    /// Horizontal position for a tropical geocentric longitude/latitude pair.
    ///
    /// Same `ECL2HOR` mirror as `sun_altitude` (pressure auto-estimated
    /// from observer height, 0 °C). The caller shifts sidereal longitudes
    /// back by the chart ayanamsa, so this method only ever sees tropical
    /// input. Pure geometry: no serving acquisition beyond the frame legs.
    fn horizontal(&self, request: &HorizontalRequest) -> Result<HorizontalPosition> {
        let [azimuth, altitude, _] = self.horizontal_projection(
            request.julian_day,
            ECL2HOR,
            [request.observer.0, request.observer.1, request.observer.2],
            [0.0, 0.0],
            [request.tropical_longitude, request.ecliptic_latitude],
            "horizon projection",
        )?;
        Ok(HorizontalPosition { azimuth, altitude })
    }

    /// Geometric Gauquelin sector using the caller's topocentric observer.
    ///
    /// Map the body, then acquire raw method 0 with the native source and
    /// TOP default. Date is UT day, observer east/north degrees and metre
    /// height; result is the clockwise fractional sector [1,37). Native
    /// frame/position errors propagate for the caller's optional fallback.
    /// Atmosphere is inert here; chart sidereal/perspective settings do not
    /// steer this source-default call. No event method is substituted.
    fn gauquelin_sector(&self, request: &GauquelinSectorRequest) -> Result<f64> {
        let body = leb_body(request.point, request.julian_day, request.body.raw())?;
        self.gauquelin_sector_raw(
            body,
            None,
            GauquelinRequest {
                day: request.julian_day,
                method: 0,
                observer: [request.observer.0, request.observer.1, request.observer.2],
                pressure: 0.0,
                temperature: 0.0,
                flags: FLG_SWIEPH | FLG_TOPOCTR,
            },
            None,
        )
    }

    /// Thirty-six-cusp Gauquelin ring at the request instant.
    ///
    /// Same `'G'` houses entry point the source uses for the sector cusps,
    /// over the sealed providers of the main houses call (sidereal and
    /// topocentric handling mirror it; 36 cusps only, never angles).
    /// Inside the polar circle the ring is recomputed just inside the
    /// ±66° rule-of-thumb limit — the 36-sector division has no 12-cusp
    /// substitute — and the record carries the verbatim fallback message.
    fn gauquelin_ring(&self, request: &GauquelinRingRequest) -> Result<GauquelinRing> {
        let sidereal = Self::sidereal_selection(
            request.zodiac,
            request.sidereal,
            request.custom_ayanamsa_t0,
            request.custom_ayanamsa_ayan_t0,
        )?;
        let ctx = self.context_for(sidereal)?;
        let topo_observer = (request.perspective == Perspective::Topocentric)
            .then_some(request.observer)
            .flatten();

        let mut flags = FLG_SWIEPH | FLG_SPEED;
        if sidereal.is_some() {
            flags |= FLG_SIDEREAL;
        }
        if request.perspective == Perspective::Topocentric {
            flags |= FLG_TOPOCTR;
        }
        if request.perspective == Perspective::TrueGeocentric {
            flags |= FLG_TRUEPOS;
        }

        // The retry latitude is not a failure threshold. In particular a
        // valid 66.1° ring must not be silently replaced by the 66° ring.
        let resolved = super::polar_houses::read_with_policy(
            self,
            &ctx,
            topo_observer,
            super::HouseRates::Unread,
            crate::backend::houses::polar::Request {
                day: request.julian_day,
                latitude: request.latitude,
                longitude: request.longitude,
                system: b'G',
                flags,
                context: &request.context,
                strategy: "clamp_latitude",
            },
        )?;
        let [cusps, _, _, _] = resolved.arrays;
        let cusps: [f64; 36] = cusps.try_into().map_err(|values: Vec<f64>| {
            KerykeionError::InternalError(format!(
                "libephemeris backend: expected 36 Gauquelin sectors, got {}",
                values.len()
            ))
        })?;
        Ok(GauquelinRing {
            cusps: cusps.map(normalize),
            polar_fallback: resolved.fallback,
            source: crate::backend::EphemerisSource::Leb,
            source_is_requested: true,
        })
    }
}

impl PhenomenaService for LibEphemerisBackend {
    fn engine(&self) -> EngineId {
        EngineId::LibEphemeris
    }

    /// Observational phenomena of `body` at `julian_day` (UT).
    ///
    /// Same default session as the native `pheno_ut` read (tropical,
    /// geocentric, no sidereal or observer flags): phase angle,
    /// illuminated fraction, elongation, apparent diameter and apparent
    /// magnitude, in that order. Per-body failures are the factory's
    /// warn-and-skip input.
    fn phenomena(&self, julian_day: f64, body: BodyId) -> Result<PhenomenaData> {
        let point = diagnostic_body(body);
        let native = leb_body(point, julian_day, body.raw())?;
        self.with_event_session(|session| {
            session
                .pheno_ut(julian_day, native, FLG_SWIEPH | FLG_SPEED)
                .map(|p| PhenomenaData {
                    phase_angle: p.values[SLOT_PHASE_ANGLE],
                    phase: p.values[SLOT_PHASE],
                    elongation: p.values[SLOT_ELONGATION],
                    apparent_diameter: p.values[SLOT_DIAMETER],
                    apparent_magnitude: p.values[SLOT_MAGNITUDE],
                })
                .map_err(|e| map_leb_error("planetary phenomena", julian_day, e))
        })
    }

    /// Tropical geocentric Sun longitude at `julian_day` (UT), degrees.
    ///
    /// Same-session read the source pairs with the planet longitude for
    /// the geometric east/west-of-Sun (morning/evening-star) comparison.
    fn sun_longitude(&self, julian_day: f64) -> Result<f64> {
        self.planet_longitude(julian_day, BodyId(0))
    }

    /// Tropical geocentric longitude of `body` at `julian_day` (UT), degrees.
    ///
    /// Same-session read the source pairs with the Sun longitude for the
    /// geometric east/west-of-Sun (morning/evening-star) comparison.
    fn planet_longitude(&self, julian_day: f64, body: BodyId) -> Result<f64> {
        let point = diagnostic_body(body);
        let native = leb_body(point, julian_day, body.raw())?;
        self.with_event_session(|session| {
            session
                .calc_ut(julian_day, native, FLG_SWIEPH | FLG_SPEED)
                .map(|position| normalize(position.values[0]))
                .map_err(|error| map_leb_error("position", julian_day, error))
        })
    }
}

impl NodesService for LibEphemerisBackend {
    fn engine(&self) -> EngineId {
        EngineId::LibEphemeris
    }

    /// Tropical nodes/apsides of `body` at `julian_day` (UT) under `method`.
    ///
    /// Always the tropical serving: the source masks the sidereal flag out
    /// of the `nod_aps_ut` call on every backend and rotates by the
    /// session ayanamsa instead, which the factory owns. The public SDK UT
    /// operation owns the independent observation clock, configured model
    /// support, node/apse acquisition and frame reduction for both methods.
    /// Per-body failures are the factory's warn-and-skip input.
    fn nodes_apsides(
        &self,
        julian_day: f64,
        body: BodyId,
        method: NodesMethod,
    ) -> Result<NodesApsidesData> {
        let point = diagnostic_body(body);
        let native = leb_body(point, julian_day, body.raw())?;
        let native_method = match method {
            NodesMethod::Mean => NODBIT_MEAN,
            NodesMethod::Osculating => NODBIT_OSCU,
        };
        /// Positions read for the rates of one request.
        const RATE_READS: usize = 8;
        // Only the four longitudes are returned. Rates cost four more epochs, left
        // out only where those can neither fail nor be recorded.
        let is_stored = (SUN..=libephemeris_core::constants::PLUTO).contains(&native);
        let day = [julian_day; 2];
        let rates_cannot_fail =
            is_stored && super::continuous_motion::prove(self, day, RATE_READS).is_some();
        let rates = if rates_cannot_fail { 0 } else { FLG_SPEED };
        let nodes = self.with_event_session(|session| {
            session
                .nod_aps_ut(julian_day, native, native_method, FLG_SWIEPH | rates)
                .map_err(|error| map_leb_error("nodes/apsides", julian_day, error))
        })?;
        Ok(NodesApsidesData {
            ascending_longitude: normalize(nodes.ascending[0]),
            descending_longitude: normalize(nodes.descending[0]),
            perihelion_longitude: normalize(nodes.perihelion[0]),
            aphelion_longitude: normalize(nodes.aphelion[0]),
        })
    }
}

impl ReturnCrossingService for LibEphemerisBackend {
    fn engine(&self) -> EngineId {
        EngineId::LibEphemeris
    }

    /// Next solar-longitude crossing of the target after the seed (UT), either direction.
    ///
    /// Sealed `solcross_ut` over the tropical Earth-centred serving under
    /// the request center flags. The release entry spells the direction
    /// `backwards` (strictly-past backward arm); a sidereal or
    /// topocentric request reports unsupported so the factory serves it
    /// from its session-frame bisection instead.
    fn solar_crossing(&self, request: &ReturnCrossingRequest) -> Result<f64> {
        let (ctx, flags) = self.crossing_serving(request)?;
        let direction = crossing_direction(request.backwards);
        libephemeris_core::native::Session::from_context(ctx)
            .solcross_ut_direction(
                request.target_longitude,
                request.julian_day,
                flags,
                direction,
            )
            .map(|hit| hit.time)
            .map_err(|e| map_leb_error("solar crossing", request.julian_day, e))
    }

    /// Next lunar-longitude crossing of the target after the seed (UT), either direction.
    ///
    /// Sealed `mooncross_ut` over the tropical Earth-centred serving under
    /// the request center flags. The release entry spells the direction
    /// `backwards` (strictly-past backward arm); a sidereal or
    /// topocentric request reports unsupported so the factory serves it
    /// from its session-frame bisection instead.
    fn lunar_crossing(&self, request: &ReturnCrossingRequest) -> Result<f64> {
        let (ctx, flags) = self.crossing_serving(request)?;
        let direction = crossing_direction(request.backwards);
        libephemeris_core::native::Session::from_context(ctx)
            .mooncross_ut_direction(
                request.target_longitude,
                request.julian_day,
                flags,
                direction,
            )
            .map(|hit| hit.time)
            .map_err(|e| map_leb_error("lunar crossing", request.julian_day, e))
    }

    /// Next lunar-node crossing (Moon latitude zero) after the seed (UT), either direction.
    ///
    /// Sealed `mooncross_node_ut` in the default tropical geocentric
    /// serving, like the source. The release entry spells the direction
    /// `backwards` (strictly-past backward arm); a sidereal or
    /// topocentric request reports unsupported so the factory serves it
    /// from its session-frame bisection instead.
    fn lunar_node_crossing(&self, request: &ReturnCrossingRequest) -> Result<LunarNodeCrossing> {
        // Node crossings are zodiac-independent: the source searches in the
        // default (tropical, geocentric) session, like the neutral latitude
        // reads behind the bisection fallback.
        if !matches!(request.zodiac, ZodiacType::Tropical) || is_topocentric(request) {
            return Err(nondefault_frame_unsupported("lunar node"));
        }
        let ctx = self.context_for(None)?;
        let flags = crossing_center_flags(request);
        let direction = crossing_direction(request.backwards);
        libephemeris_core::native::Session::from_context(ctx)
            .mooncross_node_ut_direction(request.julian_day, flags, direction)
            .map(|hit| LunarNodeCrossing {
                julian_day: hit.time,
                longitude: normalize(hit.longitude),
                latitude: hit.latitude,
            })
            .map_err(|e| map_leb_error("lunar-node crossing", request.julian_day, e))
    }

    /// Next heliocentric-longitude crossing of `body` over the target (UT), either direction.
    ///
    /// Sealed `helio_crossing` over the tropical heliocentric serving:
    /// the only crossing solver with a native backward search. Sidereal
    /// or topocentric requests report unsupported so the factory serves
    /// them from its session-frame bisection instead.
    fn heliocentric_crossing(&self, request: &ReturnCrossingRequest, body: BodyId) -> Result<f64> {
        let point = diagnostic_body(body);
        let native = leb_body(point, request.julian_day, body.raw())?;
        if !matches!(request.zodiac, ZodiacType::Tropical) || is_topocentric(request) {
            return Err(nondefault_frame_unsupported("heliocentric"));
        }
        let ctx = self.context_for(None)?;
        let flags = FLG_SWIEPH | FLG_HELCTR;
        let direction = if request.backwards { -1 } else { 1 };
        libephemeris_core::native::Session::from_context(ctx)
            .helio_cross_ut(
                native,
                request.target_longitude,
                request.julian_day,
                flags,
                direction,
            )
            .map(|hit| hit.time)
            .map_err(|e| map_leb_error("heliocentric crossing", request.julian_day, e))
    }
}

/// Whether the request needs a topocentric observer.
fn is_topocentric(request: &ReturnCrossingRequest) -> bool {
    request.perspective == Perspective::Topocentric && request.observer.is_some()
}

/// Typed solar search verdict, separate from configuration/data failures.
#[derive(Debug)]
pub enum RawSolarCrossingError {
    /// The native search diverged; no candidate instant is a successful result.
    Diverged,
    /// Native failure whose public wrapper selects the generic `Error` class.
    /// The message is the SDK's Display text, without an adapter prefix.
    Public(String),
    /// The SDK requires an observer and supplies a configuration diagnostic.
    MissingObserver {
        /// Original SDK display message.
        message: String,
        /// Original SDK suggestion.
        suggestion: &'static str,
    },
    /// Other native context, domain, frame or coverage failure.
    Calculation(KerykeionError),
}

/// Typed lunar search verdict, separate from configuration/data failures.
#[derive(Debug)]
pub enum RawLunarCrossingError {
    /// The native search diverged; no candidate instant is a successful result.
    Diverged,
    /// Native failure whose public wrapper selects the generic `Error` class.
    /// The message is the SDK's Display text, without an adapter prefix.
    Public(String),
    /// The SDK requires an observer and supplies a configuration diagnostic.
    MissingObserver {
        /// Original SDK display message.
        message: String,
        /// Original SDK suggestion.
        suggestion: &'static str,
    },
    /// Other native context, domain, frame or coverage failure.
    Calculation(KerykeionError),
}

/// Typed lunar-node search verdict, separate from configuration/data failures.
#[derive(Debug)]
pub enum RawNodeCrossingError {
    /// The native search diverged; no candidate instant is a successful result.
    Diverged,
    /// Native failure whose public wrapper selects the generic `Error` class.
    /// The message is the SDK's Display text, without an adapter prefix.
    Public(String),
    /// The SDK requires an observer and supplies a configuration diagnostic.
    MissingObserver {
        /// Original SDK display message.
        message: String,
        /// Original SDK suggestion.
        suggestion: &'static str,
    },
    /// Other native context, domain, frame or coverage failure.
    Calculation(KerykeionError),
}

/// Typed heliocentric search verdict, separate from configuration/data failures.
#[derive(Debug)]
pub enum RawHelioCrossingError {
    /// Actual native divergence; no candidate instant is returned.
    Diverged,
    /// Native failure whose public wrapper selects the generic `Error` class.
    /// The message is the SDK's Display text, without an adapter prefix.
    Public(String),
    /// The SDK requires an observer and supplies a configuration diagnostic.
    MissingObserver {
        /// Original SDK display message.
        message: String,
        /// Original SDK suggestion.
        suggestion: &'static str,
    },
    /// Other native context, domain, frame or coverage failure.
    Calculation(KerykeionError),
}

// The four public error types carry the same SDK categories. Keep the
// projection in one place while preserving each operation's public type.
macro_rules! impl_crossing_error_projection {
    ($error:ident) => {
        impl $error {
            fn from_sdk(error: LebError, operation: &str, day: f64) -> Self {
                match error {
                    LebError::CrossingDiverged { .. } => Self::Diverged,
                    error @ LebError::ConfigurationMissing {
                        missing_config: "observer_location",
                        suggestion,
                    } => Self::MissingObserver {
                        message: error.to_string(),
                        suggestion,
                    },
                    error @ (LebError::UnsupportedFlagCombination { .. }
                    | LebError::PublicCrossing { .. }) => Self::Public(error.to_string()),
                    error => Self::Calculation(map_leb_error(operation, day, error)),
                }
            }
        }
    };
}

impl_crossing_error_projection!(RawSolarCrossingError);
impl_crossing_error_projection!(RawLunarCrossingError);
impl_crossing_error_projection!(RawNodeCrossingError);
impl_crossing_error_projection!(RawHelioCrossingError);

impl LibEphemerisBackend {
    /// Search a raw solar crossing in UT1 through the configured native Session.
    ///
    /// Target units follow `flags`; seed and result retain their input clock.
    /// The SDK owns normalization, frame/shape admission, sampling and search
    /// arithmetic. Observer, sidereal selection and resources remain in the
    /// retained native context; no consumer solver or conversion is applied.
    /// Configuration advisories are not a scalar return, matching the public
    /// native wrapper. Actual context or search failures propagate.
    ///
    /// # Errors
    /// Native context, date, data, body, frame and convergence failures retain
    /// the adapter's existing typed error mapping, without another provider.
    pub fn solcross_ut_raw(
        &self,
        target_longitude: f64,
        julian_day: f64,
        flags: i32,
        backwards: bool,
    ) -> std::result::Result<f64, RawSolarCrossingError> {
        self.solar_crossing_raw(target_longitude, julian_day, flags, backwards, false)
    }

    /// Search a raw solar crossing in TT through the configured native Session.
    ///
    /// Target units follow `flags`; seed and result retain their input clock.
    /// The SDK owns normalization, frame/shape admission, sampling and search
    /// arithmetic. Observer, sidereal selection and resources remain in the
    /// retained native context; no consumer solver or conversion is applied.
    /// Configuration advisories are not a scalar return, matching the public
    /// native wrapper. Actual context or search failures propagate.
    ///
    /// # Errors
    /// Native context, date, data, body, frame and convergence failures retain
    /// the adapter's existing typed error mapping, without another provider.
    pub fn solcross_tt_raw(
        &self,
        target: f64,
        jd_tt: f64,
        flags: i32,
        backwards: bool,
    ) -> std::result::Result<f64, RawSolarCrossingError> {
        self.solar_crossing_raw(target, jd_tt, flags, backwards, true)
    }

    /// Search a raw heliocentric crossing in TT through the configured native Session.
    ///
    /// Target units follow `flags`; seed and result retain their input clock.
    /// The SDK owns normalization, frame/shape admission, sampling and search
    /// arithmetic. Observer, sidereal selection and resources remain in the
    /// retained native context; no consumer solver or conversion is applied.
    /// Configuration advisories are not a scalar return, matching the public
    /// native wrapper. Actual context or search failures propagate.
    ///
    /// # Errors
    /// Native context, date, data, body, frame and convergence failures retain
    /// the adapter's existing typed error mapping, without another provider.
    pub fn helio_cross_tt_raw(
        &self,
        planet: i32,
        target: f64,
        jd_tt: f64,
        flags: i32,
        backwards: bool,
    ) -> std::result::Result<f64, RawHelioCrossingError> {
        self.heliocentric_crossing_raw(planet, target, jd_tt, flags, backwards, true)
    }

    /// Search a raw lunar crossing in TT through the configured native Session.
    ///
    /// Target units follow `flags`; seed and result retain their input clock.
    /// The SDK owns normalization, frame/shape admission, sampling and search
    /// arithmetic. Observer, sidereal selection and resources remain in the
    /// retained native context; no consumer solver or conversion is applied.
    /// Configuration advisories are not a scalar return, matching the public
    /// native wrapper. Actual context or search failures propagate.
    ///
    /// # Errors
    /// Native context, date, data, body, frame and convergence failures retain
    /// the adapter's existing typed error mapping, without another provider.
    pub fn mooncross_tt_raw(
        &self,
        target: f64,
        jd_tt: f64,
        flags: i32,
        backwards: bool,
    ) -> std::result::Result<f64, RawLunarCrossingError> {
        self.lunar_crossing_raw(target, jd_tt, flags, backwards, true)
    }

    /// Search a raw lunar crossing in UT1 through the configured native Session.
    ///
    /// Target units follow `flags`; seed and result retain their input clock.
    /// The SDK owns normalization, frame/shape admission, sampling and search
    /// arithmetic. Observer, sidereal selection and resources remain in the
    /// retained native context; no consumer solver or conversion is applied.
    /// Configuration advisories are not a scalar return, matching the public
    /// native wrapper. Actual context or search failures propagate.
    ///
    /// # Errors
    /// Native context, date, data, body, frame and convergence failures retain
    /// the adapter's existing typed error mapping, without another provider.
    pub fn mooncross_ut_raw(
        &self,
        target_longitude: f64,
        julian_day: f64,
        flags: i32,
        backwards: bool,
    ) -> std::result::Result<f64, RawLunarCrossingError> {
        self.lunar_crossing_raw(target_longitude, julian_day, flags, backwards, false)
    }

    /// Search a raw lunar-node crossing in TT through the configured native Session.
    ///
    /// The seed and returned epoch retain their input clock. The SDK owns
    /// sampling, clock conversions, frame/shape admission and convergence;
    /// longitude and latitude are its unchanged returned components.
    /// Configuration advisories are not a scalar return, matching the public
    /// native wrapper. Actual context or search failures propagate.
    ///
    /// # Errors
    /// Native context, date, data, body, frame and convergence failures retain
    /// the adapter's existing typed error mapping, without another provider.
    pub fn mooncross_node_tt_raw(
        &self,
        jd_tt: f64,
        flags: i32,
        backwards: bool,
    ) -> std::result::Result<(f64, f64, f64), RawNodeCrossingError> {
        self.node_crossing_raw(jd_tt, flags, backwards, true)
    }

    /// Search a raw lunar-node crossing in UT1 through the configured native Session.
    ///
    /// The seed and returned epoch retain their input clock. The SDK owns
    /// sampling, clock conversions, frame/shape admission and convergence;
    /// longitude and latitude are its unchanged returned components.
    /// Configuration advisories are not a scalar return, matching the public
    /// native wrapper. Actual context or search failures propagate.
    ///
    /// # Errors
    /// Native context, date, data, body, frame and convergence failures retain
    /// the adapter's existing typed error mapping, without another provider.
    pub fn mooncross_node_ut_raw(
        &self,
        julian_day: f64,
        flags: i32,
        backwards: bool,
    ) -> std::result::Result<(f64, f64, f64), RawNodeCrossingError> {
        self.node_crossing_raw(julian_day, flags, backwards, false)
    }

    /// Search a raw heliocentric crossing in UT1 through the configured native Session.
    ///
    /// Target units follow `flags`; seed and result retain their input clock.
    /// The SDK owns normalization, frame/shape admission, sampling and search
    /// arithmetic. Observer, sidereal selection and resources remain in the
    /// retained native context; no consumer solver or conversion is applied.
    /// Configuration advisories are not a scalar return, matching the public
    /// native wrapper. Actual context or search failures propagate.
    ///
    /// # Errors
    /// Native context, date, data, body, frame and convergence failures retain
    /// the adapter's existing typed error mapping, without another provider.
    pub fn helio_cross_ut_raw(
        &self,
        planet: i32,
        target: f64,
        julian_day: f64,
        flags: i32,
        backwards: bool,
    ) -> std::result::Result<f64, RawHelioCrossingError> {
        self.heliocentric_crossing_raw(planet, target, julian_day, flags, backwards, false)
    }

    fn solar_crossing_raw(
        &self,
        target: f64,
        day: f64,
        flags: i32,
        backwards: bool,
        tt: bool,
    ) -> std::result::Result<f64, RawSolarCrossingError> {
        let session = libephemeris_core::native::Session::from_context(
            self.raw_position_context()
                .map_err(RawSolarCrossingError::Calculation)?,
        );
        let direction = crossing_direction(backwards);
        let (hit, operation) = if tt {
            (
                session.solcross_direction(target, day, flags, direction),
                "raw solar TT crossing",
            )
        } else {
            (
                session.solcross_ut_direction(target, day, flags, direction),
                "raw solar crossing",
            )
        };
        hit.map(|hit| hit.time)
            .map_err(|error| RawSolarCrossingError::from_sdk(error, operation, day))
    }

    fn lunar_crossing_raw(
        &self,
        target: f64,
        day: f64,
        flags: i32,
        backwards: bool,
        tt: bool,
    ) -> std::result::Result<f64, RawLunarCrossingError> {
        let session = libephemeris_core::native::Session::from_context(
            self.raw_position_context()
                .map_err(RawLunarCrossingError::Calculation)?,
        );
        let direction = crossing_direction(backwards);
        let (hit, operation) = if tt {
            (
                session.mooncross_direction(target, day, flags, direction),
                "raw lunar TT crossing",
            )
        } else {
            (
                session.mooncross_ut_direction(target, day, flags, direction),
                "raw lunar crossing",
            )
        };
        hit.map(|hit| hit.time)
            .map_err(|error| RawLunarCrossingError::from_sdk(error, operation, day))
    }

    fn node_crossing_raw(
        &self,
        day: f64,
        flags: i32,
        backwards: bool,
        tt: bool,
    ) -> std::result::Result<(f64, f64, f64), RawNodeCrossingError> {
        let session = libephemeris_core::native::Session::from_context(
            self.raw_position_context()
                .map_err(RawNodeCrossingError::Calculation)?,
        );
        let direction = crossing_direction(backwards);
        let (hit, operation) = if tt {
            (
                session.mooncross_node_direction(day, flags, direction),
                "raw lunar-node TT crossing",
            )
        } else {
            (
                session.mooncross_node_ut_direction(day, flags, direction),
                "raw lunar-node crossing",
            )
        };
        hit.map(|hit| (hit.time, hit.longitude, hit.latitude))
            .map_err(|error| RawNodeCrossingError::from_sdk(error, operation, day))
    }

    fn heliocentric_crossing_raw(
        &self,
        planet: i32,
        target: f64,
        day: f64,
        flags: i32,
        backwards: bool,
        tt: bool,
    ) -> std::result::Result<f64, RawHelioCrossingError> {
        let session = libephemeris_core::native::Session::from_context(
            self.raw_position_context()
                .map_err(RawHelioCrossingError::Calculation)?,
        );
        let direction = if backwards { -1 } else { 1 };
        let (hit, operation) = if tt {
            (
                session.helio_cross(planet, target, day, flags, direction),
                "raw heliocentric TT crossing",
            )
        } else {
            (
                session.helio_cross_ut(planet, target, day, flags, direction),
                "raw heliocentric crossing",
            )
        };
        hit.map(|hit| hit.time)
            .map_err(|error| RawHelioCrossingError::from_sdk(error, operation, day))
    }

    /// Sealed serving context plus center flags for a solar/lunar crossing.
    ///
    /// Tropical Earth-centred frames only: sidereal searches need the
    /// caller-side ayanamsha tracking (which the serving pipeline does not
    /// apply) and topocentric searches need a bound observer (which the
    /// serving pipeline refuses) — both report `UnsupportedCapability` so the
    /// factory serves them from its neutral session-frame bisection over the
    /// sidereal/topocentric-correct position reads.
    fn crossing_serving(
        &self,
        request: &ReturnCrossingRequest,
    ) -> Result<(libephemeris_core::context::EphemerisContext, i32)> {
        if !matches!(request.zodiac, ZodiacType::Tropical) || is_topocentric(request) {
            return Err(nondefault_frame_unsupported("return"));
        }
        // A topocentric perspective without an observer is geocentric-shaped;
        // the observer arm above already refused a bound one.
        let ctx = self.context_for(None)?;
        Ok((ctx, crossing_center_flags(request)))
    }
}

/// Center flags for a crossing search: true-position for
/// true-geocentric sessions, nothing else (heliocentric searches set
/// their own center bit at the call site).
fn crossing_center_flags(request: &ReturnCrossingRequest) -> i32 {
    let mut flags = FLG_SWIEPH;
    if request.perspective == Perspective::TrueGeocentric {
        flags |= FLG_TRUEPOS;
    }
    flags
}

/// Search direction for the sealed solar/lunar/node/heliocentric solvers.
///
/// The release spells this `backwards` (bool/int/str via `_coerce_backwards`);
/// the sealed entries take the enum instead. Backward is strictly-past:
/// an on-target seed jumps a full cycle back, never answers itself.
fn crossing_direction(backwards: bool) -> SearchDirection {
    if backwards {
        SearchDirection::Backward
    } else {
        SearchDirection::Forward
    }
}

/// Sidereal/topocentric searches the sealed serving cannot frame.
///
/// The serving pipeline is tropical and Earth-centred; the factory falls
/// back to its session-frame bisection on this error, which serves every
/// frame on every backend.
fn nondefault_frame_unsupported(kind: &str) -> KerykeionError {
    KerykeionError::UnsupportedCapability {
        operation: format!("{kind} return crossing"),
        reason: "the LibEphemeris sealed serving is tropical Earth-centred; sidereal/topocentric searches run through the factory session-frame bisection".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::foundation::systems::Perspective;

    #[test]
    fn retained_event_reads_match_independent_primary_sdk_sessions() {
        let backend = LibEphemerisBackend::with_default_leb_file().unwrap();
        let context = backend.context_for(None).unwrap();
        let flags = FLG_SWIEPH | FLG_SPEED;
        for day in [2451545.0, 2460111.25, 2451545.0] {
            for body in [1, 4] {
                let direct =
                    crate::backend::libephemeris::primary_session(context.clone()).unwrap();
                let expected = direct.pheno_ut(day, body, flags).unwrap().values;
                let actual = backend.phenomena(day, BodyId(body)).unwrap();
                assert_eq!(
                    [
                        actual.phase_angle,
                        actual.phase,
                        actual.elongation,
                        actual.apparent_diameter,
                        actual.apparent_magnitude,
                    ]
                    .map(f64::to_bits),
                    [
                        expected[SLOT_PHASE_ANGLE],
                        expected[SLOT_PHASE],
                        expected[SLOT_ELONGATION],
                        expected[SLOT_DIAMETER],
                        expected[SLOT_MAGNITUDE],
                    ]
                    .map(f64::to_bits),
                );
                assert_eq!(
                    backend
                        .planet_longitude(day, BodyId(body))
                        .unwrap()
                        .to_bits(),
                    normalize(direct.calc_ut(day, body, flags).unwrap().values[0]).to_bits(),
                );
                for (method, native) in [
                    (NodesMethod::Mean, NODBIT_MEAN),
                    (NodesMethod::Osculating, NODBIT_OSCU),
                ] {
                    let actual = backend.nodes_apsides(day, BodyId(body), method).unwrap();
                    let expected = direct.nod_aps_ut(day, body, native, flags).unwrap();
                    assert_eq!(
                        [
                            actual.ascending_longitude,
                            actual.descending_longitude,
                            actual.perihelion_longitude,
                            actual.aphelion_longitude,
                        ]
                        .map(f64::to_bits),
                        [
                            expected.ascending[0],
                            expected.descending[0],
                            expected.perihelion[0],
                            expected.aphelion[0],
                        ]
                        .map(|longitude| normalize(longitude).to_bits()),
                    );
                }
            }
        }
    }

    /// The sect Sun shares the chart's session but keeps the sealed words,
    /// errors and trace, inside, at the ends of and outside the stored span.
    #[test]
    fn sect_sun_altitude_keeps_the_sealed_result_and_trace() {
        let backend = LibEphemerisBackend::with_native_sources(
            libephemeris_core::config::ConfigurationSources::load(
                std::collections::BTreeMap::new(),
                None,
                None,
            ),
            "auto",
        )
        .unwrap();
        let context = backend.context_for(None).unwrap();
        let coverage = libephemeris_core::config::data::stored_body_coverage(
            context.leb_files(),
            SUN,
            Some(2_451_545.0),
        )
        .unwrap()
        .unwrap();
        let mut days = vec![
            2_451_545.0,
            2_460_111.25,
            2_415_020.75,
            1_000_000.5,
            f64::NAN,
        ];
        for end in [coverage.jd_start, coverage.jd_end] {
            days.extend([-400.0, -3.0, -1.0, -0.01, 0.0, 0.01, 1.0, 3.0, 400.0].map(|d| end + d));
        }
        let traced = |read: &dyn Fn() -> Result<f64>| {
            let _scope = backend.owned_trace_scope();
            let value = read().map(f64::to_bits).map_err(|error| error.to_string());
            (value, libephemeris_core::trace::get_trace_results())
        };
        for day in days {
            for (latitude, longitude, height) in [(41.9, 12.5, 50.0), (-78.0, -170.25, 0.0)] {
                let sealed = traced(&|| {
                    let session = crate::backend::libephemeris::primary_session(context.clone())?;
                    let sun = session
                        .calc_ut(day, SUN, FLG_SWIEPH | FLG_SPEED)
                        .map_err(|error| map_leb_error("position", day, error))?;
                    session
                        .azalt(
                            day,
                            ECL2HOR,
                            [longitude, latitude, height],
                            0.0,
                            0.0,
                            sun.values[0],
                            0.0,
                        )
                        .map(crate::backend::libephemeris::mapping::horizontal_angles)
                        .map(|angles| angles[1])
                        .map_err(|error| map_leb_error("horizon projection", day, error))
                });
                let actual = traced(&|| {
                    backend
                        .sun_altitude(day, latitude, longitude, height)
                        .map(|sun| sun.altitude)
                });
                assert_eq!(actual, sealed, "day {day}");
            }
            let inside = coverage.jd_start + 2.0 <= day && day <= coverage.jd_end - 2.0;
            let shared = backend.stored_sun_longitude(day).unwrap().is_some();
            assert_eq!(shared, inside, "day {day}");
        }
    }

    #[test]
    fn raw_phenomena_keep_native_arrays_and_order_when_the_position_frame_is_warm() {
        use libephemeris_core::trace::capture_events;

        let mut backend = LibEphemerisBackend::with_default_leb_file().unwrap();
        let flags = FLG_SWIEPH | FLG_SPEED;
        let day = 2_460_111.25;
        let compare_warmed_frame = |backend: &LibEphemerisBackend| {
            backend.calc_ut_raw(day, 1, flags).unwrap();
            let direct =
                crate::backend::libephemeris::primary_session(backend.context_for(None).unwrap())
                    .unwrap();
            for tt in [false, true] {
                let (expected, expected_events) = capture_events(|| {
                    if tt {
                        direct.pheno(day, 1, flags)
                    } else {
                        direct.pheno_ut(day, 1, flags)
                    }
                    .unwrap()
                });
                let (actual, actual_events) = capture_events(|| {
                    backend
                        .read_phenomena(day, 1, flags, None, None, tt)
                        .unwrap_or_else(|error| panic!("raw phenomena failed: {}", error.cause))
                });
                assert!(expected.diagnostic.is_empty());
                assert_eq!(actual.0, expected.returned_flags);
                assert_eq!(
                    actual.1.map(f64::to_bits),
                    expected.values.map(f64::to_bits)
                );
                assert_eq!(actual_events, expected_events);
            }
        };

        compare_warmed_frame(&backend);
        backend.reset_session().unwrap();
        compare_warmed_frame(&backend);
        backend.close();
        backend.reopen().unwrap();
        compare_warmed_frame(&backend);
    }

    fn test_request(backwards: bool) -> ReturnCrossingRequest {
        ReturnCrossingRequest {
            julian_day: 2460000.5,
            target_longitude: 200.0,
            zodiac: ZodiacType::Tropical,
            sidereal: None,
            custom_ayanamsa_t0: None,
            custom_ayanamsa_ayan_t0: None,
            perspective: Perspective::ApparentGeocentric,
            observer: None,
            backwards,
        }
    }

    #[test]
    fn crossing_direction_maps_the_release_backwards_spelling() {
        // The adapter's only direction wiring: the pin's `backwards=True`
        // reaches the sealed entries as strictly-past `Backward`.
        assert_eq!(crossing_direction(false), SearchDirection::Forward);
        assert_eq!(crossing_direction(true), SearchDirection::Backward);
    }

    #[test]
    fn topocentric_needs_a_bound_observer() {
        // A topocentric perspective without an observer is
        // geocentric-shaped (served); with one it needs the bound
        // observer the serving pipeline refuses (fallback arm).
        let plain = test_request(false);
        assert!(!is_topocentric(&plain));
        let mut bound = test_request(false);
        bound.perspective = Perspective::Topocentric;
        assert!(!is_topocentric(&bound));
        bound.observer = Some((12.5, 41.9, 0.0));
        assert!(is_topocentric(&bound));
    }

    #[test]
    fn center_flags_carry_truepos_only_for_true_geocentric() {
        let mut request = test_request(false);
        assert_eq!(crossing_center_flags(&request), FLG_SWIEPH);
        request.perspective = Perspective::TrueGeocentric;
        assert_eq!(crossing_center_flags(&request), FLG_SWIEPH | FLG_TRUEPOS);
    }

    /// Linear stub longitude source: `lon0 + rate * (jd - jd0)`.
    fn linear_lon(
        lon0: f64,
        rate: f64,
        jd0: f64,
    ) -> impl FnMut(f64) -> std::result::Result<(f64, f64), LebError> {
        move |jd| Ok((lon0 + rate * (jd - jd0), rate))
    }

    #[test]
    fn sealed_sun_core_searches_strictly_past_backward() {
        // Producer entry contract, data-free: backward is strictly-past —
        // an on-target seed jumps a full solar cycle back, never itself.
        use libephemeris_core::events::{SUN_MEAN_RATE_DEG_DAY, sun_crossing};
        let jd0 = 2460000.5;
        let mut forward = linear_lon(100.0, SUN_MEAN_RATE_DEG_DAY, jd0);
        let hit = sun_crossing(&mut forward, 110.0, jd0, SearchDirection::Forward)
            .expect("forward serves");
        assert!((hit - (jd0 + 10.0 / SUN_MEAN_RATE_DEG_DAY)).abs() < 1e-6);
        let mut backward = linear_lon(100.0, SUN_MEAN_RATE_DEG_DAY, jd0);
        let hit = sun_crossing(&mut backward, 100.0, jd0, SearchDirection::Backward)
            .expect("backward serves");
        assert!((hit - (jd0 - 360.0 / SUN_MEAN_RATE_DEG_DAY)).abs() < 1e-6);
        assert!(hit < jd0, "backward answers strictly in the past");
    }

    #[test]
    fn sealed_moon_core_searches_strictly_past_backward() {
        // Same strictly-past contract for the faster lunar core.
        use libephemeris_core::events::{MOON_MEAN_RATE_DEG_DAY, moon_crossing};
        let jd0 = 2460000.5;
        let mut backward = linear_lon(100.0, MOON_MEAN_RATE_DEG_DAY, jd0);
        let hit = moon_crossing(&mut backward, 100.0, jd0, SearchDirection::Backward)
            .expect("backward serves");
        assert!((hit - (jd0 - 360.0 / MOON_MEAN_RATE_DEG_DAY)).abs() < 1e-6);
        assert!(hit < jd0, "backward answers strictly in the past");
    }

    #[test]
    fn sealed_node_core_searches_strictly_past_backward() {
        // Node core over a linear-latitude stub (5°/day through zero at
        // jd0): backward from jd0 + 1 answers jd0 itself.
        use libephemeris_core::events::moon_node_crossing;
        let jd0 = 2460000.5;
        let mut get_moon = |jd: f64| -> std::result::Result<(f64, f64, f64), LebError> {
            Ok((0.0, 5.0 * (jd - jd0), 5.0))
        };
        let hit = moon_node_crossing(&mut get_moon, jd0 + 1.0, SearchDirection::Backward)
            .expect("backward serves");
        assert!((hit.jd - jd0).abs() < 1e-9, "got {}", hit.jd);
        let mut get_moon = |jd: f64| -> std::result::Result<(f64, f64, f64), LebError> {
            Ok((0.0, 5.0 * (jd - jd0), 5.0))
        };
        let hit = moon_node_crossing(&mut get_moon, jd0 - 1.0, SearchDirection::Forward)
            .expect("forward serves");
        assert!((hit.jd - jd0).abs() < 1e-9, "got {}", hit.jd);
    }

    #[test]
    fn nondefault_frame_refusal_names_the_solver_kind() {
        // Sidereal/topocentric searches stay on the sanctioned fallback:
        // the refusal is `UnsupportedCapability` (never a backend
        // failure), naming the solver the factory reroutes.
        let error = nondefault_frame_unsupported("solar");
        match error {
            KerykeionError::UnsupportedCapability { operation, .. } => {
                assert!(operation.contains("solar"), "got {operation}");
            }
            other => panic!("wrong taxonomy: {other:?}"),
        }
    }
}

#[cfg(test)]
mod raw_crossing_tests {
    use super::*;
    use libephemeris_core::constants::{FLG_RADIANS, MERCURY, SIDM_LAHIRI, SIDM_USER};
    use libephemeris_core::native::{LongitudeCrossing, NodeCrossing, Session};

    #[test]
    fn sdk_divergence_preserves_each_public_crossing_variant() {
        let start = 2_451_545.0;
        let mean_speed = 360.0 / 27.321_661;
        let mut position = |day| {
            if day == start {
                Ok((80.0, mean_speed))
            } else {
                Ok((80.0 + 0.05 * (day - start), 0.05))
            }
        };
        let diverged = libephemeris_core::events::moon_crossing(
            &mut position,
            90.0,
            start,
            SearchDirection::Forward,
        )
        .unwrap_err();
        assert!(matches!(diverged, LebError::CrossingDiverged { .. }));
        assert!(matches!(
            RawSolarCrossingError::from_sdk(diverged.clone(), "raw solar crossing", start),
            RawSolarCrossingError::Diverged
        ));
        assert!(matches!(
            RawLunarCrossingError::from_sdk(diverged.clone(), "raw lunar crossing", start),
            RawLunarCrossingError::Diverged
        ));
        assert!(matches!(
            RawNodeCrossingError::from_sdk(diverged.clone(), "raw lunar-node crossing", start),
            RawNodeCrossingError::Diverged
        ));
        assert!(matches!(
            RawHelioCrossingError::from_sdk(diverged, "raw heliocentric crossing", start),
            RawHelioCrossingError::Diverged
        ));
    }

    fn backend() -> LibEphemerisBackend {
        LibEphemerisBackend::with_default_leb_file_in(
            None,
            Some("leb"),
            crate::backend::libephemeris::dirs_home(),
        )
        .expect("the provisioned native LEB configuration must bind")
    }

    // Compare in RAM, including signed zero. Native failures are admitted by
    // their actual Session rather than a consumer list of unsupported frames.
    fn same_scalar<E>(
        actual: std::result::Result<f64, E>,
        expected: std::result::Result<LongitudeCrossing, LebError>,
    ) {
        match (actual, expected) {
            (Ok(actual), Ok(expected)) => assert!(
                actual.to_bits() == expected.time.to_bits(),
                "the scalar crossing differs from the configured native Session"
            ),
            (Err(_), Err(_)) => {}
            _ => panic!("the scalar crossing changed native success/failure admission"),
        }
    }

    fn same_node<E>(
        actual: std::result::Result<(f64, f64, f64), E>,
        expected: std::result::Result<NodeCrossing, LebError>,
    ) {
        match (actual, expected) {
            (Ok(actual), Ok(expected)) => assert!(
                actual.0.to_bits() == expected.time.to_bits()
                    && actual.1.to_bits() == expected.longitude.to_bits()
                    && actual.2.to_bits() == expected.latitude.to_bits(),
                "the node crossing differs from the configured native Session"
            ),
            (Err(_), Err(_)) => {}
            _ => panic!("the node crossing changed native success/failure admission"),
        }
    }

    #[test]
    fn raw_longitude_crossings_keep_native_clock_frame_and_direction() {
        let mut backend = backend();
        backend.set_sid_mode(SIDM_LAHIRI, 0.0, 0.0);
        backend.set_topo(12.5, 41.9, 100.0);
        let native = Session::from_context(backend.raw_position_context().unwrap());
        let day = 2_451_545.0;
        for flags in [
            FLG_SWIEPH,
            FLG_SWIEPH | FLG_SIDEREAL,
            FLG_SWIEPH | FLG_TOPOCTR,
            FLG_SWIEPH | FLG_RADIANS,
        ] {
            let target = if flags & FLG_RADIANS != 0 {
                std::f64::consts::FRAC_PI_2
            } else {
                90.0
            };
            for backwards in [false, true] {
                let direction = crossing_direction(backwards);
                same_scalar(
                    backend.solcross_ut_raw(target, day, flags, backwards),
                    native.solcross_ut_direction(target, day, flags, direction),
                );
                same_scalar(
                    backend.solcross_tt_raw(target, day, flags, backwards),
                    native.solcross_direction(target, day, flags, direction),
                );
                same_scalar(
                    backend.mooncross_ut_raw(target, day, flags, backwards),
                    native.mooncross_ut_direction(target, day, flags, direction),
                );
                same_scalar(
                    backend.mooncross_tt_raw(target, day, flags, backwards),
                    native.mooncross_direction(target, day, flags, direction),
                );
                let direction = if backwards { -1 } else { 1 };
                same_scalar(
                    backend.helio_cross_ut_raw(MERCURY, target, day, flags, backwards),
                    native.helio_cross_ut(MERCURY, target, day, flags, direction),
                );
                same_scalar(
                    backend.helio_cross_tt_raw(MERCURY, target, day, flags, backwards),
                    native.helio_cross(MERCURY, target, day, flags, direction),
                );
            }
        }
    }

    #[test]
    fn raw_node_crossings_keep_native_ut_tt_clock_and_all_components() {
        let mut backend = backend();
        backend.set_sid_mode(SIDM_USER, 2_451_545.0, 23.5);
        backend.set_topo(12.5, 41.9, 100.0);
        let native = Session::from_context(backend.raw_position_context().unwrap());
        for day in [2_451_545.0, 2_460_310.5] {
            for flags in [
                FLG_SWIEPH,
                FLG_SWIEPH | FLG_SIDEREAL,
                FLG_SWIEPH | FLG_TOPOCTR,
                FLG_SWIEPH | FLG_RADIANS,
            ] {
                for backwards in [false, true] {
                    let direction = crossing_direction(backwards);
                    same_node(
                        backend.mooncross_node_ut_raw(day, flags, backwards),
                        native.mooncross_node_ut_direction(day, flags, direction),
                    );
                    same_node(
                        backend.mooncross_node_tt_raw(day, flags, backwards),
                        native.mooncross_node_direction(day, flags, direction),
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod typed_star_projection_tests {
    use super::*;
    use crate::backend::libephemeris::external_test_data;
    use crate::backend::{EphemerisSource, PrecisionClass};
    use crate::foundation::systems::{Perspective, SiderealMode};
    use libephemeris_core::trace::{self, TraceEvent};

    fn backend() -> Option<LibEphemerisBackend> {
        let path = external_test_data::base_core()?;
        Some(LibEphemerisBackend::with_leb_file(path).unwrap())
    }

    fn request() -> PositionRequest {
        PositionRequest {
            julian_day: 2_451_545.0,
            body: BodyId(-1),
            point: AstrologicalPoint::Regulus,
            zodiac: ZodiacType::Tropical,
            sidereal: None,
            custom_ayanamsa_t0: None,
            custom_ayanamsa_ayan_t0: None,
            perspective: Perspective::ApparentGeocentric,
            observer: None,
            planetocentric_center: None,
        }
    }

    /// Independent direct producer scalar, retaining the existing serving clock.
    fn native_words(
        backend: &LibEphemerisBackend,
        name: &str,
        request: &PositionRequest,
        equatorial: bool,
    ) -> [f64; 6] {
        let selection = LibEphemerisBackend::sidereal_selection(
            request.zodiac,
            request.sidereal,
            request.custom_ayanamsa_t0,
            request.custom_ayanamsa_ayan_t0,
        )
        .unwrap();
        let context = backend.context_for(selection).unwrap();
        let mut flags = FLG_SWIEPH | FLG_SPEED;
        if equatorial {
            flags |= FLG_EQUATORIAL;
        } else if selection.is_some() {
            flags |= FLG_SIDEREAL;
        }
        libephemeris_core::native::Session::from_context(context)
            .fixstar2_ut(name, request.julian_day, flags)
            .unwrap()
            .values
    }

    fn records(events: &[TraceEvent]) -> Vec<(i32, String)> {
        events
            .iter()
            .filter_map(|event| match event {
                TraceEvent::Record { body, source } => Some((*body, source.clone())),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn star_perspectives_match_direct_sdk_in_both_frames() {
        const NAME: &str = "Sirius";
        let Some(backend) = backend() else {
            return;
        };
        let geocentric = backend.star(NAME, &request()).unwrap();
        let (longitude, latitude, altitude) = (12.4964, 41.9028, 0.0);
        let reference_day = 2_451_545.0;
        let offset = 23.5;
        let sidereal = PositionRequest {
            julian_day: 2_448_058.0208333335,
            zodiac: ZodiacType::Sidereal,
            sidereal: Some(SiderealMode::User),
            custom_ayanamsa_t0: Some(reference_day),
            custom_ayanamsa_ayan_t0: Some(offset),
            ..request()
        };
        let mut builder = libephemeris_core::native::SessionBuilder::from_context(
            backend.context_for(None).unwrap(),
        );
        builder
            .sid_mode(
                libephemeris_core::constants::SIDM_USER,
                reference_day,
                offset,
            )
            .topo(longitude, latitude, altitude);
        let native = builder.build().unwrap();
        for (perspective, mask) in [
            (Perspective::ApparentGeocentric, 0),
            (Perspective::TrueGeocentric, FLG_TRUEPOS),
            (Perspective::Heliocentric, FLG_HELCTR),
            (
                Perspective::Barycentric,
                libephemeris_core::constants::FLG_BARYCTR,
            ),
            (Perspective::Topocentric, FLG_TOPOCTR),
        ] {
            let request = PositionRequest {
                perspective,
                observer: (perspective == Perspective::Topocentric)
                    .then_some((longitude, latitude, altitude)),
                ..sidereal.clone()
            };
            let flags = FLG_SWIEPH | FLG_SPEED | mask;
            let ecliptic = native
                .fixstar2_ut(NAME, request.julian_day, flags | FLG_SIDEREAL)
                .unwrap();
            let equatorial = native
                .fixstar2_ut(NAME, request.julian_day, flags | FLG_EQUATORIAL)
                .unwrap();
            let actual = backend.star(NAME, &request).unwrap();
            assert_eq!(
                [
                    actual.longitude,
                    actual.latitude,
                    actual.speed,
                    actual.declination
                ]
                .map(f64::to_bits),
                [
                    ecliptic.values[0],
                    ecliptic.values[1],
                    ecliptic.values[3],
                    equatorial.values[1]
                ]
                .map(f64::to_bits),
                "{perspective:?}"
            );
        }
        assert_eq!(
            backend.star(NAME, &request()).unwrap().longitude.to_bits(),
            geocentric.longitude.to_bits()
        );
    }

    #[test]
    fn prepared_star_matches_primary_scalar_words_names_flags_and_errors() {
        let Some(backend) = backend() else {
            return;
        };
        for day in [2_451_545.125, 9_999_999.0] {
            let mut request = request();
            request.julian_day = day;
            let session =
                crate::backend::libephemeris::primary_session(backend.context_for(None).unwrap())
                    .unwrap();
            for name in [
                "Regulus",
                "Deneb_Algedi",
                ",alLeo",
                "Reg%",
                "no-such-native-star-projection-control",
                "999999999999999999999999999",
            ] {
                let query = name.replace('_', " ");
                for frame in [0, FLG_EQUATORIAL] {
                    let expected = session.fixstar2_ut(&query, day, FLG_SWIEPH | FLG_SPEED | frame);
                    let actual = backend
                        .with_star_read(name, &request, |_, flags, read| read(flags | frame));
                    match (expected, actual) {
                        (Ok(expected), Ok((words, name, flags))) => {
                            assert_eq!(words.map(f64::to_bits), expected.values.map(f64::to_bits));
                            assert_eq!(name, expected.canonical_name);
                            assert_eq!(flags, expected.returned_flags);
                        }
                        (Err(expected), Err(actual)) => {
                            let expected =
                                map_leb_error(&format!("fixed star '{name}'"), day, expected);
                            assert_eq!(expected.kind(), actual.kind());
                            assert_eq!(expected.to_string(), actual.to_string());
                        }
                        other => {
                            panic!("changed fixed-star outcome for {name} at {day}: {other:?}")
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn full_and_narrow_stars_keep_direct_native_words_metadata_and_traces() {
        let Some(backend) = backend() else {
            return;
        };
        for name in ["Regulus", "Spica"] {
            for mode in [None, Some(SiderealMode::Lahiri)] {
                let mut request = request();
                if let Some(mode) = mode {
                    request.zodiac = ZodiacType::Sidereal;
                    request.sidereal = Some(mode);
                }
                let ecliptic = native_words(&backend, name, &request, false);
                let equatorial = native_words(&backend, name, &request, true);
                let (full, full_events) =
                    trace::capture_events(|| backend.star(name, &request).unwrap());
                let (narrow, narrow_events) =
                    trace::capture_events(|| backend.star_ecliptic(name, &request).unwrap());
                let (declination, declination_events) =
                    trace::capture_events(|| backend.star_declination(name, &request).unwrap());
                assert!(
                    full.longitude.to_bits() == normalize(ecliptic[0]).to_bits()
                        && full.latitude.to_bits() == ecliptic[1].to_bits()
                        && full.speed.to_bits() == ecliptic[3].to_bits()
                        && full.declination.to_bits() == equatorial[1].to_bits(),
                    "complete star changed the original producer scalar words"
                );
                assert!(
                    narrow.longitude.to_bits() == full.longitude.to_bits()
                        && narrow.latitude.to_bits() == full.latitude.to_bits()
                        && narrow.speed.to_bits() == full.speed.to_bits()
                        && declination.to_bits() == full.declination.to_bits(),
                    "narrow star changed the requested producer scalar words"
                );
                assert!(narrow.declination.is_none());
                assert_eq!(narrow.source, EphemerisSource::Leb);
                assert_eq!(narrow.source, full.source);
                assert_eq!(narrow.precision_class, PrecisionClass::Ephemeris);
                assert_eq!(narrow.precision_class, full.precision_class);
                assert_eq!(narrow.source_is_requested, full.source_is_requested);
                let records = records(&full_events);
                assert!(!records.is_empty(), "actual star trace was not observed");
                assert_eq!(records, self::records(&narrow_events));
                assert_eq!(records, self::records(&declination_events));
            }
        }
    }

    #[test]
    fn raw_star_reuses_the_hit_without_changing_the_primary_scalar_contract() {
        use libephemeris_core::constants::{FLG_HELCTR, FLG_RADIANS, FLG_XYZ};

        let Some(backend) = backend() else {
            return;
        };
        let session =
            crate::backend::libephemeris::primary_session(backend.context_for(None).unwrap())
                .unwrap();
        for entry in [
            RawStarEntry::V1Ut,
            RawStarEntry::V1Tt,
            RawStarEntry::V2Ut,
            RawStarEntry::V2Tt,
        ] {
            for day in [2_451_545.125, 9_999_999.0, f64::NAN] {
                for query in [
                    "Sirius",
                    "Deneb Algedi",
                    "Reg",
                    "Reg%",
                    ",alLeo",
                    "1abc",
                    "",
                    "no-such-native-star-raw-control",
                    "999999999999999999999999999",
                ] {
                    for mask in [
                        FLG_SWIEPH | FLG_SPEED,
                        FLG_SWIEPH | FLG_SPEED | FLG_EQUATORIAL | FLG_RADIANS,
                        FLG_SWIEPH | FLG_HELCTR | FLG_XYZ,
                        FLG_SWIEPH | FLG_TOPOCTR,
                    ] {
                        let original = match entry {
                            RawStarEntry::V1Ut | RawStarEntry::V1Tt => resolve_star_ref(query),
                            RawStarEntry::V2Ut | RawStarEntry::V2Tt => {
                                libephemeris_core::stars::resolve_star2(query)
                            }
                        };
                        let (expected, expected_trace) = trace::capture_events(|| {
                            let sdk_read = || match entry {
                                RawStarEntry::V1Ut => session.fixstar_ut(query, day, mask),
                                RawStarEntry::V1Tt => session.fixstar(query, day, mask),
                                RawStarEntry::V2Ut => session.fixstar2_ut(query, day, mask),
                                RawStarEntry::V2Tt => session.fixstar2(query, day, mask),
                            };
                            if let Ok(original) = original {
                                crate::backend::libephemeris::metadata::with_star_records(
                                    &[original.star_id],
                                    sdk_read,
                                )
                            } else {
                                sdk_read()
                            }
                        });
                        let (actual, actual_trace) = trace::capture_events(|| {
                            backend.raw_star_place(query, day, mask, entry)
                        });
                        match (expected, actual) {
                            (Ok(expected), Ok((words, name, flags))) => {
                                assert_eq!(
                                    words.map(f64::to_bits),
                                    expected.values.map(f64::to_bits)
                                );
                                assert_eq!(name, expected.canonical_name);
                                assert_eq!(flags, expected.returned_flags);
                                assert!(!records(&expected_trace).is_empty());
                                assert_eq!(records(&actual_trace), records(&expected_trace));
                            }
                            (Err(expected), Err(actual)) => {
                                let expected =
                                    match crate::backend::libephemeris::mapping::native_cause(
                                        &expected,
                                    ) {
                                        Some(
                                            error @ LebError::StarNotFound {
                                                search_type: Some(form),
                                                ..
                                            },
                                        ) => RawStarError::NotFound {
                                            message: error.to_string(),
                                            search_type: form,
                                        },
                                        Some(LebError::InvalidStarSearch { input }) => {
                                            RawStarError::InvalidQuery(input.clone())
                                        }
                                        _ => raw_star_error("raw fixed star", day, expected),
                                    };
                                assert!(records(&actual_trace).is_empty());
                                assert_eq!(format!("{actual:?}"), format!("{expected:?}"));
                            }
                            other => {
                                panic!("raw star result changed for {query:?} at {day}: {other:?}")
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn raw_star_owner_keeps_complete_fallback_and_lookup_errors_stay_untraced() {
        let Some(mut backend) = backend() else {
            return;
        };
        let mut request = request();
        backend.set_sid_mode(libephemeris_core::constants::SIDM_USER, 2_451_545.0, 23.5);
        request.zodiac = ZodiacType::Sidereal;
        request.sidereal = Some(SiderealMode::Lahiri);
        assert!(!backend.narrow_star_projection(&request));
        let full = backend.star("Regulus", &request).unwrap();
        let sample = backend.star_ecliptic("Regulus", &request).unwrap();
        assert!(sample.declination.unwrap().to_bits() == full.declination.to_bits());
        assert!(sample.longitude.to_bits() == full.longitude.to_bits());
        backend.clear_sid_mode();
        let missing = "no-such-native-star-projection-control";
        let expected = backend.star(missing, &request).unwrap_err();
        let (ecliptic, ecliptic_events) =
            trace::capture_events(|| backend.star_ecliptic(missing, &request));
        let (declination, declination_events) =
            trace::capture_events(|| backend.star_declination(missing, &request));
        for actual in [ecliptic.unwrap_err(), declination.unwrap_err()] {
            assert!(
                actual.kind() == expected.kind() && actual.to_string() == expected.to_string(),
                "projection changed the original catalog error"
            );
        }
        assert!(records(&ecliptic_events).is_empty());
        assert!(records(&declination_events).is_empty());
    }
}
/// Decode a public crossing direction string with the pinned SDK.
///
/// # Errors
///
/// Invalid strings return the SDK's direction diagnostic.
pub fn crossing_direction_word(value: &str) -> std::result::Result<bool, String> {
    use libephemeris_core::events::{BackwardsArg, coerce_backwards};
    coerce_backwards(BackwardsArg::Text(value)).map_err(|error| error.to_string())
}
