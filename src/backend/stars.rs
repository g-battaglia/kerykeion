//! Typed fixed-star convenience requests, ordered batches and visibility admission.
//! Native services own every catalog lookup, clock, frame and position.
use crate::backend::events::heliacal::RawHeliacalWords;
use crate::{
    backend::{
        PositionRequest, StarPosition, StarService, session::configuration::SessionConfiguration,
    },
    configuration::settings::{BodyId, DEFAULT_SIDEREAL_MODE},
    foundation::{
        enums::ZodiacType,
        error::{KerykeionError, Result},
        points::AstrologicalPoint,
        systems::{Perspective, SiderealMode},
    },
};

/// Inherit only the declared public star options, preserving explicit overrides.
/// Blank names and public session validation return their existing ValueError
/// message before acquiring a native owner. No mutable configuration is changed.
pub fn inherit_star_options(
    catalog_name: &str,
    options: &SessionConfiguration,
    active: Option<&SessionConfiguration>,
) -> std::result::Result<SessionConfiguration, String> {
    if catalog_name.trim().is_empty() {
        return Err("catalog_name must be a non-empty fixed-star name".into());
    }
    let mut effective = options.clone();
    if let Some(active) = active {
        if effective.zodiac_type.is_none() {
            effective.zodiac_type.clone_from(&active.zodiac_type);
        }
        if effective.sidereal_mode.is_none() {
            effective.sidereal_mode.clone_from(&active.sidereal_mode);
            if effective.custom_ayanamsa_t0.is_none() {
                effective.custom_ayanamsa_t0 = active.custom_ayanamsa_t0;
            }
            if effective.custom_ayanamsa_ayan_t0.is_none() {
                effective.custom_ayanamsa_ayan_t0 = active.custom_ayanamsa_ayan_t0;
            }
        }
        if effective.perspective_type.is_none() {
            effective
                .perspective_type
                .clone_from(&active.perspective_type);
        }
    }
    effective.validate(false)?;
    Ok(effective)
}

/// Read one catalog direction through the existing typed star service.
/// An empty sidereal mode selects the default when the zodiac is sidereal.
/// UT days, ecliptic/declination degrees, degree/day speed and optional visual
/// magnitude retain the service's real source/precision metadata. No observer
/// is attached to this direction-only request. Invalid date/name/frame/USER
/// parameters, absent catalogs and native failures remain errors; no retry,
/// synthesized direction or alternate catalog is supplied.
pub fn read_star(
    backend: &(impl StarService + ?Sized),
    julian_day: f64,
    catalog_name: &str,
    options: &SessionConfiguration,
) -> Result<StarPosition> {
    if !julian_day.is_finite() {
        return Err(KerykeionError::InvalidConfiguration(
            "julian_day must be a finite number".into(),
        ));
    }
    if catalog_name.trim().is_empty() {
        return Err(KerykeionError::InvalidConfiguration(
            "catalog_name must be a non-empty fixed-star name".into(),
        ));
    }
    let zodiac = ZodiacType::parse(options.zodiac_type.as_deref().unwrap_or("Tropical"))?;
    let perspective = Perspective::parse(
        options
            .perspective_type
            .as_deref()
            .unwrap_or("Apparent Geocentric"),
    )?;
    let sidereal = match options
        .sidereal_mode
        .as_deref()
        .filter(|mode| !mode.is_empty() || zodiac != ZodiacType::Sidereal)
    {
        Some(mode) => Some(SiderealMode::parse(mode)?),
        None => (zodiac == ZodiacType::Sidereal).then_some(DEFAULT_SIDEREAL_MODE),
    };
    if sidereal == Some(SiderealMode::User)
        && !matches!((options.custom_ayanamsa_t0, options.custom_ayanamsa_ayan_t0),
            (Some(epoch), Some(offset)) if epoch.is_finite() && offset.is_finite())
    {
        return Err(KerykeionError::InvalidConfiguration(
            "sidereal_mode='USER' requires finite custom_ayanamsa_t0 and custom_ayanamsa_ayan_t0"
                .into(),
        ));
    }
    backend.star(
        catalog_name,
        &PositionRequest {
            julian_day,
            body: BodyId(-1),
            point: AstrologicalPoint::Regulus,
            zodiac,
            sidereal,
            custom_ayanamsa_t0: options.custom_ayanamsa_t0,
            custom_ayanamsa_ayan_t0: options.custom_ayanamsa_ayan_t0,
            perspective,
            observer: None,
            planetocentric_center: None,
        },
    )
}

/// Complete native star slot: six frame/format words, canonical name and flags.
/// Angles/AU/daily-rate units and the selected native alternative formats are
/// unchanged. This is transport, not a second fixed-star model.
pub type StarBatchPlace = ([f64; 6], String, i32);

/// Backend capabilities used by ordered native batch orchestration.
/// Associated errors are actual backend failures; no host policy value enters.
pub trait StarBatchBackend {
    /// Typed catalog/configuration/calculation failure of this native service.
    type Error;
    /// Whether this native frame requires the existing per-star entry.
    fn delegated(&self, flags: i32) -> bool;
    /// Resolve one v1 query before the fast batch's clock acquisition.
    fn lookup(&self, query: &str) -> std::result::Result<(), Self::Error>;
    /// True only for actual catalog misses admitted by skip_errors.
    fn missing(&self, error: &Self::Error) -> bool;
    /// True only for the existing public Error outcomes of a single read.
    fn skip_single(&self, error: &Self::Error) -> bool;
    /// Read resolved keys at the UT Julian day, preserving the SDK's skip policy.
    ///
    /// # Errors
    ///
    /// Shared failures remain terminal even when `skip_errors` is enabled.
    fn fast(
        &self,
        queries: &[&str],
        day: f64,
        flags: i32,
        skip_errors: bool,
    ) -> std::result::Result<Vec<Option<StarBatchPlace>>, Self::Error>;
    /// Read the existing internal v1 entry with its actual tracing semantics.
    fn single(
        &self,
        query: &str,
        day: f64,
        flags: i32,
    ) -> std::result::Result<StarBatchPlace, Self::Error>;
    /// Report a native batch whose slot count differs from its admitted inputs.
    fn wrong_count(&self) -> Self::Error;
}

/// Retain the failing slot's public query separately from its native cause.
#[derive(Debug)]
pub struct StarBatchFailure<E> {
    /// Original query, when the error belongs to one input slot.
    pub query: Option<String>,
    /// Original typed backend error.
    pub error: E,
}

/// Typed admission outcome before any batch clock or position acquisition.
#[derive(Debug)]
pub enum StarBatchPlan {
    /// Empty/all-missing results need no open calculation owner.
    Empty(Vec<Option<StarBatchPlace>>),
    /// Existing internal single-entry frame, in supplied query order.
    Single {
        /// Original star queries in supplied order, including repetitions.
        queries: Vec<String>,
        /// Preserve a missing result slot for errors admitted by the single-read backend.
        skip_errors: bool,
    },
    /// Already resolved native fast keys and their original result slots.
    Fast {
        /// Successfully resolved queries in their original encounter order.
        queries: Vec<String>,
        /// Original zero-based output slot for each resolved query.
        indexes: Vec<usize>,
        /// Total supplied query count, including skipped slots restored as `None`.
        length: usize,
        /// Let the SDK retain empty slots for skippable per-star serving errors.
        skip_errors: bool,
    },
}

/// Resolve only the native batch query/branch metadata before opening a clock.
/// Actual catalog misses may keep None slots; malformed queries and other
/// failures retain their original query. This performs no position calculation.
///
/// # Errors
///
/// Returns the first malformed or unskipped unresolved query on the fast path.
pub fn prepare_star_batch<B: StarBatchBackend>(
    backend: &B,
    queries: &[String],
    flags: i32,
    skip_errors: bool,
) -> std::result::Result<StarBatchPlan, StarBatchFailure<B::Error>> {
    if queries.is_empty() {
        return Ok(StarBatchPlan::Empty(Vec::new()));
    }
    if backend.delegated(flags) {
        return Ok(StarBatchPlan::Single {
            queries: queries.to_vec(),
            skip_errors,
        });
    }
    let mut keys = Vec::new();
    let mut indexes = Vec::new();
    for (index, query) in queries.iter().enumerate() {
        match backend.lookup(query) {
            Ok(()) => {
                keys.push(query.clone());
                indexes.push(index);
            }
            Err(error) if skip_errors && backend.missing(&error) => {}
            Err(error) => {
                return Err(StarBatchFailure {
                    query: Some(query.clone()),
                    error,
                });
            }
        }
    }
    if keys.is_empty() {
        return Ok(StarBatchPlan::Empty(vec![None; queries.len()]));
    }
    Ok(StarBatchPlan::Fast {
        queries: keys,
        indexes,
        length: queries.len(),
        skip_errors,
    })
}

/// Execute an admitted v1 batch with the existing native services.
/// UT days and raw flags retain their original meaning. Output order and
/// skipped slots survive; delegated frames use the internal v1 entry, never a
/// mutable alias. Empty plans read no clock.
///
/// # Errors
///
/// Unskipped failures and count errors propagate without fallback, numerical
/// reconstruction or inferred identity. Only the backend decides which
/// individual failures may produce empty slots.
pub fn execute_star_batch<B: StarBatchBackend>(
    backend: &B,
    plan: StarBatchPlan,
    day: f64,
    flags: i32,
) -> std::result::Result<Vec<Option<StarBatchPlace>>, StarBatchFailure<B::Error>> {
    match plan {
        StarBatchPlan::Empty(results) => Ok(results),
        StarBatchPlan::Single {
            queries,
            skip_errors,
        } => {
            let mut results = Vec::with_capacity(queries.len());
            for query in queries {
                match backend.single(&query, day, flags) {
                    Ok(place) => results.push(Some(place)),
                    Err(error) if skip_errors && backend.skip_single(&error) => results.push(None),
                    Err(error) => {
                        return Err(StarBatchFailure {
                            query: Some(query),
                            error,
                        });
                    }
                }
            }
            Ok(results)
        }
        StarBatchPlan::Fast {
            queries,
            indexes,
            length,
            skip_errors,
        } => {
            let keys: Vec<_> = queries.iter().map(String::as_str).collect();
            let places = backend
                .fast(&keys, day, flags, skip_errors)
                .map_err(|error| StarBatchFailure { query: None, error })?;
            if places.len() != indexes.len() {
                return Err(StarBatchFailure {
                    query: None,
                    error: backend.wrong_count(),
                });
            }
            let mut results = vec![None; length];
            for (index, place) in indexes.into_iter().zip(places) {
                results[index] = place;
            }
            Ok(results)
        }
    }
}

/// One visibility call after boundary conversion, without a host object policy.
#[derive(Clone, Debug, PartialEq)]
pub struct VisibilityRequest {
    /// Instant in UT Julian days.
    pub day: f64,
    /// Original star spelling or descriptive planet name supplied at entry.
    pub name: String,
    /// Admitted planet number, or None for a native fixed-star query.
    pub body: Option<i32>,
    /// Longitude east, latitude north (degrees), then altitude (metres).
    pub site: [f64; 3],
    /// Pressure mbar, Celsius, humidity percent and extinction/range control.
    pub atmosphere: [f64; 4],
    /// Age/Snellen and, when requested, the four optical controls.
    pub observer: Vec<f64>,
    /// Native control word after the existing nonnegative mask.
    pub flags: i32,
}

/// Supply the existing missing-word defaults and admit the public object once.
/// No horizon, photometry, atmosphere model or ephemeris call is implemented.
/// Empty names, the Sun and invalid planet numbers retain their public errors;
/// numeric/domain errors in otherwise declared inputs belong to the backend.
pub fn prepare_visibility(
    day: f64,
    name: String,
    number: Option<i32>,
    observation: RawHeliacalWords<'_>,
    flags: i32,
    optical_mask: i32,
) -> std::result::Result<VisibilityRequest, String> {
    let RawHeliacalWords {
        site,
        atmosphere,
        observer,
    } = observation;
    if name.is_empty() {
        return Err("objname cannot be empty".into());
    }
    let mut position = [0.0; 3];
    for (slot, word) in position.iter_mut().zip(site) {
        *slot = *word;
    }
    let mut air = [1013.25, 15.0, 50.0, 0.0];
    for (slot, word) in air.iter_mut().zip(atmosphere) {
        *slot = *word;
    }
    let mut viewer = vec![
        observer.first().copied().unwrap_or(36.0),
        observer.get(1).copied().unwrap_or(1.0),
    ];
    if flags & optical_mask != 0 {
        viewer.push(if observer.get(2).is_some_and(|value| *value != 0.0) {
            1.0
        } else {
            0.0
        });
        for (index, default) in [(3, 0.0), (4, 0.0), (5, 1.0)] {
            viewer.push(observer.get(index).copied().unwrap_or(default));
        }
    }
    let body =
        number
            .or_else(|| name.trim().parse().ok())
            .or_else(|| match name.to_uppercase().trim() {
                "SUN" => Some(0),
                "MOON" => Some(1),
                "MERCURY" => Some(2),
                "VENUS" => Some(3),
                "MARS" => Some(4),
                "JUPITER" => Some(5),
                "SATURN" => Some(6),
                "URANUS" => Some(7),
                "NEPTUNE" => Some(8),
                "PLUTO" => Some(9),
                _ => None,
            });
    if body == Some(0) {
        return Err("it makes no sense to call vis_limit_mag() for the Sun".into());
    }
    if let Some(body) = body
        && !(0..10).contains(&body)
        && body != 14
    {
        return Err(format!("illegal planet number {body}."));
    }
    Ok(VisibilityRequest {
        day,
        name,
        body,
        site: position,
        atmosphere: air,
        observer: viewer,
        flags: flags & i32::MAX,
    })
}

#[cfg(test)]
mod typed_visibility_tests {
    use super::{RawHeliacalWords, prepare_visibility};

    #[test]
    fn typed_visibility_defaults_and_optical_controls_use_the_same_words() {
        let value = prepare_visibility(
            2460310.5,
            "Venus".into(),
            None,
            RawHeliacalWords {
                site: &[],
                atmosphere: &[],
                observer: &[],
            },
            2,
            512,
        )
        .unwrap();
        assert_eq!(value.body, Some(3));
        assert_eq!(value.site, [0.0; 3]);
        assert_eq!(value.atmosphere, [1013.25, 15.0, 50.0, 0.0]);
        assert_eq!(value.observer, [36.0, 1.0]);
        let value = prepare_visibility(
            2460310.5,
            "Sirius".into(),
            None,
            RawHeliacalWords {
                site: &[12.5, 41.9, 100.0, 99.0],
                atmosphere: &[1010.0, 20.0],
                observer: &[30.0, 1.2, -2.0, 1.5, 7.0, 0.8, 99.0],
            },
            -1,
            512,
        )
        .unwrap();
        assert_eq!(value.body, None);
        assert_eq!(value.site, [12.5, 41.9, 100.0]);
        assert_eq!(value.atmosphere, [1010.0, 20.0, 50.0, 0.0]);
        assert_eq!(value.observer, [30.0, 1.2, 1.0, 1.5, 7.0, 0.8]);
        assert_eq!(value.flags, i32::MAX);
        assert_eq!(
            prepare_visibility(
                0.0,
                "Moon".into(),
                None,
                RawHeliacalWords {
                    site: &[],
                    atmosphere: &[],
                    observer: &[]
                },
                512,
                512
            )
            .unwrap()
            .observer,
            [36.0, 1.0, 0.0, 0.0, 0.0, 1.0]
        );
    }

    #[test]
    fn typed_visibility_keeps_public_empty_sun_and_planet_errors() {
        for (name, body, expected) in [
            ("", None, "objname cannot be empty"),
            (
                "SUN",
                None,
                "it makes no sense to call vis_limit_mag() for the Sun",
            ),
            (
                "0",
                Some(0),
                "it makes no sense to call vis_limit_mag() for the Sun",
            ),
            ("15", Some(15), "illegal planet number 15."),
        ] {
            assert_eq!(
                prepare_visibility(
                    0.0,
                    name.into(),
                    body,
                    RawHeliacalWords {
                        site: &[],
                        atmosphere: &[],
                        observer: &[]
                    },
                    2,
                    512
                )
                .unwrap_err(),
                expected
            );
        }
        assert_eq!(
            prepare_visibility(
                0.0,
                "14".into(),
                Some(14),
                RawHeliacalWords {
                    site: &[],
                    atmosphere: &[],
                    observer: &[]
                },
                2,
                512
            )
            .unwrap()
            .body,
            Some(14)
        );
    }
}

#[cfg(test)]
mod typed_star_batch_tests {
    use super::*;
    use std::cell::RefCell;

    #[test]
    fn typed_star_options_inherit_only_unsupplied_public_fields() {
        let active = SessionConfiguration {
            zodiac_type: Some("Sidereal".into()),
            sidereal_mode: Some("USER".into()),
            custom_ayanamsa_t0: Some(2451545.0),
            custom_ayanamsa_ayan_t0: Some(23.0),
            perspective_type: Some("Topocentric".into()),
            topo: Some((12.0, 41.0, 100.0)),
        };
        let value = inherit_star_options("Sirius", &SessionConfiguration::default(), Some(&active))
            .unwrap();
        assert_eq!(value.zodiac_type, active.zodiac_type);
        assert_eq!(value.sidereal_mode, active.sidereal_mode);
        assert_eq!(value.custom_ayanamsa_t0, active.custom_ayanamsa_t0);
        assert_eq!(
            value.custom_ayanamsa_ayan_t0,
            active.custom_ayanamsa_ayan_t0
        );
        assert_eq!(value.perspective_type, active.perspective_type);
        assert_eq!(value.topo, None);
        let explicit = SessionConfiguration {
            sidereal_mode: Some("LAHIRI".into()),
            perspective_type: Some("True Geocentric".into()),
            ..SessionConfiguration::default()
        };
        let value = inherit_star_options("Sirius", &explicit, Some(&active)).unwrap();
        assert_eq!(value.sidereal_mode.as_deref(), Some("LAHIRI"));
        assert_eq!(value.custom_ayanamsa_t0, None);
        assert_eq!(value.custom_ayanamsa_ayan_t0, None);
        assert_eq!(value.perspective_type, explicit.perspective_type);
        assert_eq!(
            inherit_star_options(" ", &explicit, Some(&active)).unwrap_err(),
            "catalog_name must be a non-empty fixed-star name"
        );
    }

    #[derive(Debug, PartialEq)]
    enum Fault {
        Missing,
        Invalid,
        Calculation,
        Count,
    }
    struct Batch {
        delegated: bool,
        wrong_count: bool,
        calls: RefCell<Vec<String>>,
    }
    impl Batch {
        fn new(delegated: bool) -> Self {
            Self {
                delegated,
                wrong_count: false,
                calls: RefCell::new(Vec::new()),
            }
        }
    }
    impl StarBatchBackend for Batch {
        type Error = Fault;
        fn delegated(&self, _flags: i32) -> bool {
            self.delegated
        }
        fn lookup(&self, query: &str) -> std::result::Result<(), Fault> {
            self.calls.borrow_mut().push(format!("lookup:{query}"));
            match query {
                "missing" => Err(Fault::Missing),
                "invalid" => Err(Fault::Invalid),
                _ => Ok(()),
            }
        }
        fn missing(&self, error: &Fault) -> bool {
            *error == Fault::Missing
        }
        fn skip_single(&self, error: &Fault) -> bool {
            *error == Fault::Missing
        }
        /// Record whether the plan forwards the caller's serving policy.
        fn fast(
            &self,
            queries: &[&str],
            day: f64,
            flags: i32,
            skip_errors: bool,
        ) -> std::result::Result<Vec<Option<StarBatchPlace>>, Fault> {
            self.calls.borrow_mut().push(format!("fast:{skip_errors}"));
            assert!(day.is_finite());
            if self.wrong_count {
                return Ok(Vec::new());
            }
            Ok(queries
                .iter()
                .map(|query| Some(([0.0; 6], (*query).to_owned(), flags)))
                .collect())
        }
        fn single(
            &self,
            query: &str,
            _day: f64,
            flags: i32,
        ) -> std::result::Result<StarBatchPlace, Fault> {
            self.calls.borrow_mut().push(format!("single:{query}"));
            match query {
                "missing" => Err(Fault::Missing),
                "invalid" => Err(Fault::Invalid),
                "calculation" => Err(Fault::Calculation),
                _ => Ok(([0.0; 6], query.to_owned(), flags)),
            }
        }
        fn wrong_count(&self) -> Fault {
            Fault::Count
        }
    }

    /// Admission preserves slots and passes the skip policy through to serving.
    #[test]
    fn typed_star_batch_fast_admission_preserves_order_and_missing_slots() {
        let backend = Batch::new(false);
        let names = ["first", "missing", "first", "last"].map(str::to_owned);
        let plan = prepare_star_batch(&backend, &names, 258, true).unwrap();
        assert_eq!(
            &*backend.calls.borrow(),
            &[
                "lookup:first",
                "lookup:missing",
                "lookup:first",
                "lookup:last"
            ]
        );
        let value = execute_star_batch(&backend, plan, 2451545.0, 258).unwrap();
        let names: Vec<_> = value
            .iter()
            .map(|value| value.as_ref().map(|value| value.1.as_str()))
            .collect();
        assert_eq!(names, [Some("first"), None, Some("first"), Some("last")]);
        assert_eq!(
            backend.calls.borrow().last().map(String::as_str),
            Some("fast:true")
        );
        let backend = Batch::new(false);
        let plan = prepare_star_batch(&backend, &["missing".into()], 2, true).unwrap();
        assert!(matches!(&plan, StarBatchPlan::Empty(_)));
        assert_eq!(
            execute_star_batch(&backend, plan, f64::NAN, 2)
                .unwrap()
                .len(),
            1
        );
        assert_eq!(&*backend.calls.borrow(), &["lookup:missing"]);
        let plan = prepare_star_batch(&backend, &[], 2, false).unwrap();
        assert!(
            execute_star_batch(&backend, plan, f64::NAN, 2)
                .unwrap()
                .is_empty()
        );
        let error = prepare_star_batch(&backend, &["invalid".into()], 2, true).unwrap_err();
        assert_eq!(error.query.as_deref(), Some("invalid"));
        assert_eq!(error.error, Fault::Invalid);
    }

    /// The skip policy cannot hide terminal errors or incomplete transports.
    #[test]
    fn typed_star_batch_single_errors_and_wrong_counts_stay_failures() {
        let backend = Batch::new(true);
        let plan = prepare_star_batch(
            &backend,
            &["first".into(), "missing".into(), "last".into()],
            2,
            true,
        )
        .unwrap();
        let value = execute_star_batch(&backend, plan, 2451545.0, 2).unwrap();
        assert_eq!(value.len(), 3);
        assert!(value[1].is_none());
        assert_eq!(
            &*backend.calls.borrow(),
            &["single:first", "single:missing", "single:last"]
        );
        let plan = prepare_star_batch(&backend, &["calculation".into()], 2, true).unwrap();
        let error = execute_star_batch(&backend, plan, 2451545.0, 2).unwrap_err();
        assert_eq!(error.error, Fault::Calculation);
        assert_eq!(error.query.as_deref(), Some("calculation"));
        let backend = Batch {
            wrong_count: true,
            ..Batch::new(false)
        };
        let plan = prepare_star_batch(&backend, &["first".into()], 2, false).unwrap();
        assert_eq!(
            execute_star_batch(&backend, plan, 2451545.0, 2)
                .unwrap_err()
                .error,
            Fault::Count
        );
        assert_eq!(
            backend.calls.borrow().last().map(String::as_str),
            Some("fast:false")
        );
    }
}
