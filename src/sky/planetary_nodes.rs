//! Planetary nodes and apsides: orbit-plane crossings and extreme points.
//!
//! Sources at the pinned source: `kerykeion.planetary_nodes.factory`
//! (`PlanetaryNodesFactory`, `PlanetaryNodeModel`,
//! `PlanetaryNodesCollectionModel`) and `kerykeion.utilities.core`
//! (`get_kerykeion_point_from_degree`).
//!
//! For each planet the factory computes the ascending node (northward
//! ecliptic crossing), the descending node (southward crossing), the
//! periapsis (closest orbital point) and the apoapsis (farthest point)
//! out of a neutral [`NodesService`]
//! (source `ephe.nod_aps_ut`), in `mean` (VSOP mean elements) or
//! `osculating` (instantaneous two-body ellipse) mode.
//!
//! * The backend always serves tropical longitudes: the source masks
//!   `FLG_SIDEREAL` out of the call on every backend and rotates the
//!   result into the sidereal frame by subtracting the session ayanamsa,
//!   which is deterministic on both engines. The rotation lives here, via
//!   [`SiderealService`], so a sidereal
//!   subject gets sidereal node longitudes consistent with its chart.
//! * The apsides appear under two pairs of names holding the same two
//!   points: `periapsis`/`apoapsis` are generic and always right,
//!   `perihelion`/`aphelion` are the deprecated Sun-naming pair, kept
//!   populated so old readers keep working. For the eight planets both
//!   pairs name the same heliocentric points; for the Moon — the only
//!   body here that orbits the Earth, not the Sun — they are the perigee
//!   and apogee (the far one being the Black Moon Lilith to the decimal).
//!   [`ApsisKind`] says which reading applies (`"geocentric"` for the Moon
//!   alone). The four apsis fields hold shared mutable point handles: factory
//!   aliases reference the same storage, so mutation through either name remains
//!   visible through the other. Reads and writes use nonblocking guards. The two
//!   node fields remain ordinary owned points.
//! * The Moon's far apsis is to the decimal the point the tradition calls
//!   the Black Moon Lilith: `mean_lilith` with `method == "mean"`,
//!   `true_lilith` with `method == "osculating"`.
//! * The Sun is unsupported: it has no geocentric orbital nodes or
//!   apsides (the ephemeris returns all-zero placeholders), so it is
//!   absent from the defaults and an explicit request fails loudly.
//! * `method`/`planets` stay raw strings (not parsed enums) so bad values
//!   reproduce the source texts (`Invalid nodes method 'Mean' ...`,
//!   `Unknown planets: ...`, the Sun refusal). All factory failures
//!   surface as [`KerykeionError::InvalidConfiguration`] carrying the
//!   source text verbatim (same convention as the phenomena port: the
//!   source raises `KerykeionException` for contract failures and bare
//!   `ValueError` for bad names).
//! * Per-planet backend failures are warn-and-skip inputs; only the
//!   all-failed case aborts with the source "backend may have changed"
//!   text. An explicit empty list scans nothing and returns empty nodes.
//! * The source `from_subject` refuses composite subjects (`julian_day`
//!   `None`). Rust [`Subject`] always carries a
//!   Julian Day (composites are the separate
//!   [`CompositeSubject`](crate::subjects::composite::CompositeSubject) type), so
//!   there is no `None` to guard — see the phenomena module for the same
//!   documented adaptation.

/// Typed selection, rotation and result projection shared by native callers.
mod computation;
mod model;
/// Shared mutable point access, with explicit checked guard ownership.
mod shared_point;
pub use computation::{NodesPlan, NodesSource};
pub use shared_point::{PointBorrowError, SharedChartPoint};

use serde::{Deserialize, Serialize};

use crate::backend::{NodesMethod, NodesService, SiderealModeWithParams, SiderealService};
use crate::configuration::settings::BodyId;
use crate::foundation::angles::point_from_degree;
use crate::foundation::error::{KerykeionError, Result};
use crate::foundation::models::{ChartPoint, Subject};
use crate::foundation::points::PointType;

// ---------------------------------------------------------------------------
// Vocabulary
// ---------------------------------------------------------------------------

/// The bodies nodes and apsides are supported for, in source order.
///
/// The Sun is deliberately absent (all-zero placeholders, no geocentric
/// orbit to cross or extreme of).
pub const NODE_PLANETS: [(&str, i32); 9] = [
    ("Moon", 1),
    ("Mercury", 2),
    ("Venus", 3),
    ("Mars", 4),
    ("Jupiter", 5),
    ("Saturn", 6),
    ("Uranus", 7),
    ("Neptune", 8),
    ("Pluto", 9),
];

/// Bodies whose apsides are not about the Sun: exactly the Moon, whose
/// apsides are geocentric (perigee and apogee).
pub const GEOCENTRIC_APSIDES: [&str; 1] = ["Moon"];

/// Which body the apsides of an orbit are measured against.
///
/// ```rust
/// use kerykeion_core::sky::planetary_nodes::ApsisKind;
///
/// assert_eq!(ApsisKind::of_planet("Moon"), ApsisKind::Geocentric);
/// assert_eq!(ApsisKind::of_planet("Mars"), ApsisKind::Heliocentric);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ApsisKind {
    /// Apsides about the Sun (every supported body except the Moon).
    Heliocentric,
    /// Apsides about the Earth: perigee and apogee (the Moon alone).
    Geocentric,
}

impl ApsisKind {
    /// The apsis reading in force for `planet_name`.
    pub fn of_planet(planet_name: &str) -> Self {
        if GEOCENTRIC_APSIDES.contains(&planet_name) {
            ApsisKind::Geocentric
        } else {
            ApsisKind::Heliocentric
        }
    }

    /// Source literal spelling (`"heliocentric"` / `"geocentric"`).
    pub fn as_str(self) -> &'static str {
        match self {
            ApsisKind::Heliocentric => "heliocentric",
            ApsisKind::Geocentric => "geocentric",
        }
    }
}

// ---------------------------------------------------------------------------
// Models (source field order)
// ---------------------------------------------------------------------------

/// Nodes and apsides for a single planet.
///
/// `perihelion`/`aphelion` are deprecated aliases of
/// `periapsis`/`apoapsis` (same two points, Sun-naming kept for
/// compatibility); read [`ApsisKind`] to know whether the points are
/// heliocentric or the Moon's geocentric perigee/apogee.
///
/// Factory-produced apsis aliases share their point storage. Clone shares the
/// four apsis handles while cloning the name and two ordinary node points.
/// Direct construction can share aliases by cloning handles, or retain explicit
/// fields independently. Replacing one handle rebinds only that field.
/// Serialized point documents construct independent fields, including omitted
/// generic fields derived from a legacy value. JSON carries no canonical object
/// reference. Serialization snapshots one apsis at a time
/// before serializer callbacks and is not atomic across fields or rows. Active
/// writes yield checked errors. Use try_eq for fallible current-value equality.
#[derive(Debug, Clone, Serialize)]
pub struct PlanetaryNode {
    /// Planet name.
    pub planet_name: String,
    /// Northward ecliptic crossing.
    pub ascending_node: ChartPoint,
    /// Southward ecliptic crossing.
    pub descending_node: ChartPoint,
    /// Deprecated: closest orbital point, named for the Sun.
    pub perihelion: SharedChartPoint,
    /// Deprecated: farthest orbital point, named for the Sun.
    pub aphelion: SharedChartPoint,
    /// Closest point of the orbit to the body it goes round.
    pub periapsis: SharedChartPoint,
    /// Farthest point of the orbit from the body it goes round.
    pub apoapsis: SharedChartPoint,
    /// Which body the apsides are measured against.
    pub apsis_kind: ApsisKind,
}

/// Collection of planetary nodes for a specific moment.
///
/// Clone retains shared apsis handles and copies ordinary node fields.
/// Serialization visits fields/rows in order with one point snapshot at a time;
/// use try_eq for checked current-value equality.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlanetaryNodesCollection {
    /// ISO 8601 datetime (empty for bare Julian-Day requests).
    pub iso_datetime: String,
    /// Julian Day number (UT).
    pub julian_day: f64,
    /// Calculation method: `"mean"` or `"osculating"`.
    pub method: String,
    /// Nodes in the requested (canonical) planet order.
    pub nodes: Vec<PlanetaryNode>,
}

// ---------------------------------------------------------------------------
// Factory
// ---------------------------------------------------------------------------

/// Calculate planetary nodes and apsides for any planet (except the Sun).
pub struct PlanetaryNodesFactory;

impl PlanetaryNodesFactory {
    /// Calculate nodes from an existing astrological subject.
    ///
    /// The node/apsis longitudes (and the sign metadata derived from them)
    /// are computed in the subject's own zodiac frame: a sidereal subject
    /// gets sidereal node longitudes, consistent with the rest of its
    /// chart. Custom `USER` ayanamsa parameters travel with the subject.
    ///
    /// # Errors
    ///
    /// Non-finite UT days, invalid method/name selections, ayanamsa failures and
    /// an entirely failed nonempty selection return the existing native error.
    /// Individual provider/point failures warn and skip only that planet.
    pub fn from_subject<B: NodesService + SiderealService + ?Sized>(
        backend: &B,
        subject: &Subject,
        method: &str,
        planets: Option<&[&str]>,
    ) -> Result<PlanetaryNodesCollection> {
        computation::from_subject(backend, subject, method, planets)
    }

    /// Calculate nodes from a Julian Day number (tropical zodiac).
    ///
    /// Days use UT and the ISO field is empty. Optional selections preserve the
    /// canonical table order; an explicit empty list returns an empty collection.
    ///
    /// # Errors
    ///
    /// Non-finite days, invalid methods, Sun/unknown requests and an entirely
    /// failed nonempty selection return the existing native configuration error.
    pub fn from_julian_day<B: NodesService + SiderealService + ?Sized>(
        backend: &B,
        julian_day: f64,
        method: &str,
        planets: Option<&[&str]>,
    ) -> Result<PlanetaryNodesCollection> {
        computation::from_julian_day(backend, julian_day, method, planets)
    }

    /// Compute nodes/apsides for all requested planets at one Julian Day.
    ///
    /// Longitudes arrive tropically from the backend and rotate into the
    /// sidereal frame by subtracting the ayanamsa when `sidereal` is set
    /// (source: tropical `nod_aps_ut` call, deterministic rotation).
    #[cfg(test)]
    fn calculate<B: NodesService + SiderealService + ?Sized>(
        backend: &B,
        julian_day: f64,
        iso_datetime: String,
        method: &str,
        planets: Option<&[&str]>,
        sidereal: Option<SiderealModeWithParams>,
    ) -> Result<PlanetaryNodesCollection> {
        computation::calculate(backend, julian_day, iso_datetime, method, planets, sidereal)
    }
}

// ---------------------------------------------------------------------------
// Tests (closed-form stub proofs; production runs go through SwissBackend)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::{EngineId, NodesApsidesData};
    use crate::foundation::systems::SiderealMode;

    /// Deterministic stub: ascending/descending rails at fixed longitudes,
    /// apsides offset per body, scripted failures.
    struct Stub {
        ayanamsa: f64,
        fail_planets: Vec<i32>,
        fail_all: bool,
        nan_mars: bool,
        zero_mars: bool,
    }

    impl NodesService for Stub {
        fn engine(&self) -> EngineId {
            EngineId::LibEphemeris
        }

        fn nodes_apsides(
            &self,
            _julian_day: f64,
            body: BodyId,
            _method: NodesMethod,
        ) -> Result<NodesApsidesData> {
            if self.fail_all || self.fail_planets.contains(&body.raw()) {
                return Err(KerykeionError::BackendFailure("stub outage".to_owned()));
            }
            let base = if self.zero_mars && body.raw() == 4 {
                -0.
            } else {
                f64::from(body.raw()) * 10.0
            };
            Ok(NodesApsidesData {
                ascending_longitude: if self.nan_mars && body.raw() == 4 {
                    f64::NAN
                } else {
                    base
                },
                descending_longitude: (base + 180.0) % 360.0,
                perihelion_longitude: (base + 40.0) % 360.0,
                aphelion_longitude: (base + 220.0) % 360.0,
            })
        }
    }

    impl SiderealService for Stub {
        fn engine(&self) -> EngineId {
            EngineId::LibEphemeris
        }

        fn ayanamsa(&self, _julian_day: f64, _mode: SiderealModeWithParams) -> Result<f64> {
            Ok(self.ayanamsa)
        }
    }

    fn stub() -> Stub {
        Stub {
            ayanamsa: 0.0,
            fail_planets: Vec::new(),
            fail_all: false,
            nan_mars: false,
            zero_mars: false,
        }
    }

    #[test]
    fn invalid_method_names_no_branch_silently() {
        for bad in ["Mean", "MEAN", "true", ""] {
            let err =
                PlanetaryNodesFactory::from_julian_day(&stub(), 2460000.5, bad, None).unwrap_err();
            assert_eq!(
                err.to_string(),
                format!("Invalid nodes method '{bad}': expected 'mean' or 'osculating'.")
            );
        }
    }

    #[test]
    fn sun_request_fails_with_the_dedicated_refusal() {
        let err = PlanetaryNodesFactory::from_julian_day(
            &stub(),
            2460000.5,
            "mean",
            Some(&["Moon", "Sun"]),
        )
        .unwrap_err();
        assert_eq!(
            err.to_string(),
            "The Sun has no geocentric orbital nodes or apsides (the ephemeris returns all-zero placeholders for it). Remove 'Sun' from the requested planets."
        );
    }

    #[test]
    fn sun_refusal_wins_over_unknown_names() {
        let err = PlanetaryNodesFactory::from_julian_day(
            &stub(),
            2460000.5,
            "mean",
            Some(&["Sun", "Pluot"]),
        )
        .unwrap_err();
        assert!(err.to_string().starts_with("The Sun has no geocentric"));
    }

    #[test]
    fn unknown_planets_text_lists_sorted_names_and_valid_set() {
        let err = PlanetaryNodesFactory::from_julian_day(
            &stub(),
            2460000.5,
            "mean",
            Some(&["Pluot", "Mars", "pluto"]),
        )
        .unwrap_err();
        assert_eq!(
            err.to_string(),
            "Unknown planets: Pluot, pluto. Valid: Moon, Mercury, Venus, Mars, Jupiter, Saturn, Uranus, Neptune, Pluto"
        );
    }

    #[test]
    fn tropical_points_follow_the_backend_rails() {
        let collection =
            PlanetaryNodesFactory::from_julian_day(&stub(), 2460000.5, "mean", Some(&["Mars"]))
                .unwrap();
        assert_eq!(collection.method, "mean");
        let node = &collection.nodes[0];
        // Mars id 4: ascending rail at 40°, descending opposite.
        assert!((node.ascending_node.abs_pos - 40.0).abs() < 1e-12);
        assert!((node.descending_node.abs_pos - 220.0).abs() < 1e-12);
        assert_eq!(node.ascending_node.point_type, PointType::AstrologicalPoint);
        assert_eq!(node.apsis_kind, ApsisKind::Heliocentric);
    }

    #[test]
    fn generic_and_deprecated_apsides_agree_by_construction() {
        let collection =
            PlanetaryNodesFactory::from_julian_day(&stub(), 2460000.5, "osculating", None).unwrap();
        assert_eq!(collection.method, "osculating");
        assert_eq!(collection.nodes.len(), 9);
        for node in &collection.nodes {
            assert!(node.periapsis.shares_storage(&node.perihelion));
            assert!(node.apoapsis.shares_storage(&node.aphelion));
        }
        let moon = &collection.nodes[0];
        assert_eq!(moon.planet_name, "Moon");
        assert_eq!(moon.apsis_kind, ApsisKind::Geocentric);
    }

    #[test]
    fn sidereal_rotation_subtracts_the_ayanamsa_with_wrap() {
        let backend = Stub {
            ayanamsa: 50.0,
            ..stub()
        };
        // Mars ascending rail at 40° tropical -> 350° sidereal (wrap).
        let collection = PlanetaryNodesFactory::calculate(
            &backend,
            2460000.5,
            String::new(),
            "mean",
            Some(&["Mars"]),
            Some(SiderealModeWithParams {
                mode: SiderealMode::Lahiri,
                custom_t0: None,
                custom_ayan_t0: None,
            }),
        )
        .unwrap();
        assert!((collection.nodes[0].ascending_node.abs_pos - 350.0).abs() < 1e-12);
        assert_eq!(collection.nodes[0].ascending_node.sign_num, 11);
    }

    #[test]
    fn per_planet_failure_skips_while_rest_compute() {
        let backend = Stub {
            fail_planets: vec![4],
            ..stub()
        };
        let collection = PlanetaryNodesFactory::from_julian_day(
            &backend,
            2460000.5,
            "mean",
            Some(&["Mars", "Venus"]),
        )
        .unwrap();
        assert_eq!(collection.nodes.len(), 1);
        assert_eq!(collection.nodes[0].planet_name, "Venus");
    }

    #[test]
    fn point_projection_failure_skips_only_its_planet() {
        let backend = Stub {
            nan_mars: true,
            ..stub()
        };
        let result = PlanetaryNodesFactory::from_julian_day(
            &backend,
            2460000.5,
            "mean",
            Some(&["Mars", "Venus"]),
        )
        .unwrap();
        assert_eq!(result.nodes.len(), 1);
        assert_eq!(result.nodes[0].planet_name, "Venus");
    }

    #[test]
    fn negative_zero_rotation_has_source_positive_zero() {
        let backend = Stub {
            zero_mars: true,
            ..stub()
        };
        let result =
            PlanetaryNodesFactory::from_julian_day(&backend, 2460000.5, "mean", Some(&["Mars"]))
                .unwrap();
        assert_eq!(
            result.nodes[0].ascending_node.abs_pos.to_bits(),
            0.0_f64.to_bits()
        );
    }

    #[test]
    fn apsis_aliases_preserve_mutation_through_either_name() {
        fn send_sync<T: Send + Sync>() {}
        send_sync::<PlanetaryNode>();
        send_sync::<PlanetaryNodesCollection>();
        let result =
            PlanetaryNodesFactory::from_julian_day(&stub(), 2460000.5, "mean", Some(&["Moon"]))
                .unwrap();
        let node = &result.nodes[0];
        assert!(node.periapsis.shares_storage(&node.perihelion));
        assert!(node.apoapsis.shares_storage(&node.aphelion));
        assert_ne!(node.ascending_node, *node.periapsis.try_read().unwrap());
        assert_ne!(node.descending_node, *node.apoapsis.try_read().unwrap());
        node.periapsis.try_write().unwrap().abs_pos = 123.;
        assert_eq!(node.perihelion.try_read().unwrap().abs_pos, 123.);
        node.aphelion.try_write().unwrap().name = "Shared far apsis".into();
        assert_eq!(node.apoapsis.try_read().unwrap().name, "Shared far apsis");
        let mut cloned = result.clone();
        assert!(cloned.nodes[0].periapsis.shares_storage(&node.perihelion));
        cloned.nodes[0].perihelion.try_write().unwrap().name = "Cloned handle".into();
        assert_eq!(node.periapsis.try_read().unwrap().name, "Cloned handle");
        assert!(result.try_eq(&cloned).unwrap());
        cloned.nodes[0].ascending_node.name = "Independent node".into();
        assert_ne!(
            cloned.nodes[0].ascending_node.name,
            node.ascending_node.name
        );
        let original = node.periapsis.clone();
        cloned.nodes[0].periapsis = SharedChartPoint::new(
            point_from_degree(45.0, "Rebound", PointType::AstrologicalPoint).unwrap(),
        );
        assert!(!cloned.nodes[0].periapsis.shares_storage(&original));
        assert!(cloned.nodes[0].perihelion.shares_storage(&original));
        assert_eq!(original.try_read().unwrap().name, "Cloned handle");
    }

    #[test]
    fn serde_preserves_values_without_inventing_point_identity() {
        let result =
            PlanetaryNodesFactory::from_julian_day(&stub(), 2460000.5, "mean", Some(&["Moon"]))
                .unwrap();
        let node = &result.nodes[0];
        node.periapsis.try_write().unwrap().name = "Shared serialization".into();
        let encoded = serde_json::to_string(node).unwrap();
        let positions = [
            "planet_name",
            "ascending_node",
            "descending_node",
            "perihelion",
            "aphelion",
            "periapsis",
            "apoapsis",
            "apsis_kind",
        ]
        .map(|name| encoded.find(&format!("\"{name}\":")).unwrap());
        assert!(positions.windows(2).all(|pair| pair[0] < pair[1]));
        let full = serde_json::to_value(node).unwrap();
        assert_eq!(full["periapsis"], full["perihelion"]);
        let explicit: PlanetaryNode = serde_json::from_value(full.clone()).unwrap();
        assert!(!explicit.periapsis.shares_storage(&explicit.perihelion));
        assert!(node.try_eq(&explicit).unwrap());
        let mut legacy = full.clone();
        let fields = legacy.as_object_mut().unwrap();
        fields.remove("periapsis");
        fields.remove("apoapsis");
        fields.remove("apsis_kind");
        let derived: PlanetaryNode = serde_json::from_value(legacy).unwrap();
        assert!(!derived.periapsis.shares_storage(&derived.perihelion));
        assert!(!derived.apoapsis.shares_storage(&derived.aphelion));
        assert!(node.try_eq(&derived).unwrap());
        derived.periapsis.try_write().unwrap().name = "Independent input model".into();
        assert_eq!(
            derived.perihelion.try_read().unwrap().name,
            "Shared serialization"
        );
        assert_eq!(derived.apsis_kind, ApsisKind::Geocentric);
        let mut null = full;
        null["periapsis"] = serde_json::Value::Null;
        assert!(serde_json::from_value::<PlanetaryNode>(null).is_err());
    }

    #[test]
    fn all_failed_raises_with_the_source_text() {
        let backend = Stub {
            fail_all: true,
            ..stub()
        };
        let err =
            PlanetaryNodesFactory::from_julian_day(&backend, 2460000.5, "mean", None).unwrap_err();
        assert_eq!(
            err.to_string(),
            "Failed to calculate planetary nodes for all requested planets (Moon, Mercury, Venus, Mars, Jupiter, Saturn, Uranus, Neptune, Pluto); the ephemeris backend may have changed or be unavailable. See logs for per-planet errors."
        );
    }

    #[test]
    fn empty_planet_list_returns_empty_nodes() {
        let collection =
            PlanetaryNodesFactory::from_julian_day(&stub(), 2460000.5, "mean", Some(&[])).unwrap();
        assert!(collection.nodes.is_empty());
    }

    #[test]
    fn non_finite_julian_day_fails_with_the_source_text() {
        let err = PlanetaryNodesFactory::from_julian_day(&stub(), f64::INFINITY, "mean", None)
            .unwrap_err();
        assert_eq!(err.to_string(), "julian_day must be a finite number");
    }
}
