//! Backend-independent angular geometry, zodiac points, houses and lunar phase.
//!
//! Angular inputs use degrees unless an item explicitly states otherwise. These
//! helpers do not acquire ephemeris resources or calculate astronomical positions.
//! Checked constructors reject invalid domains; lower-level floating-point
//! helpers can propagate non-finite values as documented on each operation.
//!
//! # Examples
//!
//! A longitude can wrap through the zodiac origin without making two nearby
//! points far apart:
//!
//! ```
//! use kerykeion_core::foundation::angles::{angular_separation, normalize_degree};
//!
//! assert_eq!(normalize_degree(-30.0), 330.0);
//! assert_eq!(angular_separation(350.0, 10.0), 20.0);
//! ```
//!
//! # Modulo and rounding
//!
//! Python's floating-point `%` uses the positive divisor's sign, whereas Rust's
//! `%` keeps the dividend's sign. Each helper preserves its declared wrap rule;
//! replacing one with a different modulo primitive can change negative inputs.
//! [`normalize_degree`] folds a full turn produced by rounding back to zero;
//! [`modulo_degrees`] deliberately retains that rounded boundary value.

use crate::configuration::settings::{HOUSE_WINDING_TOLERANCE_DEGREES, ON_CUSP_TOLERANCE_DEGREES};
use crate::foundation::enums::{HouseName, Sign};
use crate::foundation::error::{KerykeionError, Result};
use crate::foundation::models::{ChartPoint, LunarPhase};
use crate::foundation::points::{
    LunarPhaseEmoji, LunarPhaseName, LunarPhaseStage, MotionState, PointType,
};

// ---------------------------------------------------------------------------
// Normalization
// ---------------------------------------------------------------------------

/// Normalize a degree angle to a single turn, folding the upper boundary to zero.
///
/// Folding a rounded full turn prevents nearly coincident house cusps from
/// acquiring a full-circle span instead of a degenerate sector.
///
/// # Arguments
///
/// * `angle` — Angle in degrees; finite values may lie outside a single turn.
///
/// # Returns
///
/// The wrapped value in `[0, 360)` for finite input, with either signed zero
/// represented as positive zero. NaN and infinite input yield NaN, not a plausible
/// zero-degree position. Adding a full turn to a tiny negative remainder can
/// round to exactly 360 degrees; that boundary is folded back to zero.
///
/// See the [module example](crate::foundation::angles) for normalization and wrapped distance.
pub fn normalize_degree(angle: f64) -> f64 {
    let mut result = angle % 360.0;
    if result.is_nan() {
        return result;
    }
    if result < 0.0 {
        result += 360.0;
    }
    // Adding 360.0 to a tiny negative remainder can round to a full turn:
    // -1e-14 + 360.0 == 360.0. Fold that boundary back to zero.
    if result >= 360.0 || result == 0.0 {
        result = 0.0;
    }
    result
}

/// Apply degree modulo while retaining a rounded full-turn result.
///
/// # Arguments
///
/// * `value` — Angle in degrees, with no single-turn restriction.
///
/// # Returns
///
/// The floating-point Euclidean remainder modulo 360 degrees, with negative
/// zero replaced by positive zero. Tiny negative values may round to 360 rather
/// than zero; unlike [`normalize_degree`], this primitive retains that boundary.
/// NaN and infinite input yield NaN. Use this variant only when that boundary
/// distinction is required, rather than substituting it for normalization.
/// Ordinary wrapping is illustrated in the [module example](crate::foundation::angles).
pub fn modulo_degrees(value: f64) -> f64 {
    let result = value.rem_euclid(360.0);
    if result == 0.0 { 0.0 } else { result }
}

/// Measure the shortest unsigned angular distance between two longitudes.
///
/// # Arguments
///
/// * `first` — First longitude in degrees; wrapping outside one turn is allowed.
/// * `second` — Second longitude in the same frame and degree convention.
///
/// # Returns
///
/// The separation in `[0, 180]` degrees when the intermediate arithmetic remains
/// finite. Non-finite inputs or intermediates propagate NaN. This is geometry,
/// not a conversion between coordinate frames or an astronomical position call.
///
/// Euclidean modulo keeps negative differences wrapped as Python's positive-
/// divisor `%` does; Rust's signed remainder is not interchangeable here. The
/// same sign distinction matters for [`normalize_longitude`]. See the
/// [module example](crate::foundation::angles) for a pair straddling the zodiac origin.
pub fn angular_separation(first: f64, second: f64) -> f64 {
    ((first - second + 180.0).rem_euclid(360.0) - 180.0).abs()
}

// ---------------------------------------------------------------------------
// Point construction
// ---------------------------------------------------------------------------

/// Checked geometry of a freshly computed point, not an external mutable DTO.
///
/// The finite normalized longitude and its sign are constructed together. No
/// caller can independently set either field, and later public model mutation
/// does not retroactively revalidate or repair the user's data.
#[derive(Debug, Clone, Copy)]
pub struct PointGeometry {
    /// Finite ecliptic longitude in [0, 360), retaining modulo operation order.
    longitude: f64,
    /// Zodiac sign derived from exactly this longitude.
    sign: Sign,
}

impl PointGeometry {
    /// Check finite input, then normalize and derive its sign once.
    ///
    /// Non-finite values retain the point constructor's existing backend error
    /// and message. Other real values, including signed zero and wrapped angles,
    /// retain the existing normalize_degree semantics without extra rounding.
    pub fn from_longitude(longitude: f64) -> Result<Self> {
        if !longitude.is_finite() {
            return Err(KerykeionError::BackendFailure(format!(
                "Error in calculating positions! Degrees: {longitude}"
            )));
        }
        let longitude = normalize_degree(longitude);
        Ok(Self {
            longitude,
            sign: Sign::from_longitude(longitude),
        })
    }
    /// Normalized absolute ecliptic longitude in degrees.
    pub fn longitude(self) -> f64 {
        self.longitude
    }

    /// Position within the selected thirty-degree sign, in degrees.
    pub fn position(self) -> f64 {
        self.longitude % 30.0
    }

    /// Sign derived from the same checked normalized longitude.
    pub fn sign(self) -> Sign {
        self.sign
    }
}

/// Build a [`ChartPoint`] from an absolute ecliptic longitude.
///
/// Any finite longitude wraps into `[0, 360)`; non-finite input fails
/// loudly — a `NaN` position must never become a plausible point — with
/// [`KerykeionError::BackendFailure`] carrying the source's
/// `Error in calculating positions! Degrees: {longitude}` text.
/// Sign, position-in-sign, quality, element and glyph derive from the
/// normalized longitude. House placement, retrograde flag and provenance
/// are applied separately by the caller.
pub fn point_from_degree(longitude: f64, name: &str, point_type: PointType) -> Result<ChartPoint> {
    let geometry = PointGeometry::from_longitude(longitude)?;
    let abs_pos = geometry.longitude;
    let zodiac = geometry.sign.zodiac_sign();
    Ok(ChartPoint {
        name: name.to_owned(),
        quality: zodiac.quality,
        element: zodiac.element,
        sign: zodiac.sign,
        sign_num: zodiac.sign_num,
        position: abs_pos % 30.0,
        abs_pos,
        emoji: zodiac.emoji,
        point_type,
        house: None,
        retrograde: None,
        speed: None,
        motion_state: None,
        declination: None,
        ecliptic_latitude: None,
        magnitude: None,
        source: None,
        precision_class: None,
        ephemeris_coverage_start_jd: None,
        ephemeris_coverage_end_jd: None,
        source_reviewed: None,
        gauquelin_sector: None,
        azimuth: None,
        altitude_above_horizon: None,
        is_out_of_bounds: None,
        decan_number: None,
        decan_ruler: None,
        term_ruler: None,
        essential_dignity: None,
        dignity_score: None,
        nakshatra: None,
        nakshatra_number: None,
        nakshatra_pada: None,
        nakshatra_lord: None,
        near_point: None,
        orb: None,
        aspect: None,
        longitude: None,
        latitude: None,
        degree: None,
    })
}

// ---------------------------------------------------------------------------
// House geometry
// ---------------------------------------------------------------------------

/// The twelve house widths and, for each, whether it was measured against
/// the direction of the frame it was given.
///
/// Twelve widths cover the circle exactly once in whichever direction the
/// houses run, so the total tells a genuinely reversed ring (Campanus,
/// Horizon, Sunshine, ... above ~67°) from a degenerate one (Polich/Page
/// inside the polar circle, where houses overlap and each wedge is held to
/// its shorter arc).
pub fn house_spans(cusps: &[f64; 12]) -> ([f64; 12], [bool; 12]) {
    house_spans_with_tolerance(cusps, HOUSE_WINDING_TOLERANCE_DEGREES)
}

/// Twelve house widths with a captured winding tolerance in degrees.
/// The ring, reverse-ring and shortest-wedge selection are shared with the
/// default house owner; this variant only supplies explicit configuration.
pub fn house_spans_with_tolerance(cusps: &[f64; 12], winding: f64) -> ([f64; 12], [bool; 12]) {
    let mut forward = [0.0; 12];
    for (i, slot) in forward.iter_mut().enumerate() {
        // A tiny negative gap can round to 360° under bare modulo. It is
        // a coincident boundary, not another turn of the entire ring.
        *slot = normalize_degree(cusps[(i + 1) % 12] - cusps[i]);
    }
    let total: f64 = crate::foundation::utilities::sum_floats(forward);
    if (total - 360.0).abs() <= winding {
        return (forward, [false; 12]);
    }
    let mut backward = [0.0; 12];
    for (i, slot) in backward.iter_mut().enumerate() {
        *slot = normalize_degree(cusps[i] - cusps[(i + 1) % 12]);
    }
    let total_back: f64 = crate::foundation::utilities::sum_floats(backward);
    if (total_back - 360.0).abs() <= winding {
        return (backward, [true; 12]);
    }
    let mut spans = [0.0; 12];
    let mut reversed = [false; 12];
    for i in 0..12 {
        if forward[i] <= backward[i] {
            spans[i] = forward[i];
            reversed[i] = false;
        } else {
            spans[i] = backward[i];
            reversed[i] = true;
        }
    }
    (spans, reversed)
}

/// Whether the twelve arcs tile the circle into twelve houses.
///
/// Covering the circle is necessary but not sufficient: a zero-width house
/// adds nothing to the total, so twelve arcs can sum to 360° with two cusps
/// on the same longitude, and no point can ever be in a widthless house.
pub fn cusps_are_a_house_division(cusps: &[f64; 12]) -> bool {
    cusps_are_a_house_division_with_tolerances(
        cusps,
        HOUSE_WINDING_TOLERANCE_DEGREES,
        ON_CUSP_TOLERANCE_DEGREES,
    )
}

/// House-division decision with captured winding and cusp tolerances, in degrees.
/// The twelve widths must cover one circle in one direction and all be positive
/// beyond the cusp tolerance. No ephemeris or caller code is invoked.
pub fn cusps_are_a_house_division_with_tolerances(
    cusps: &[f64; 12],
    winding: f64,
    cusp: f64,
) -> bool {
    let (spans, reversed) = house_spans_with_tolerance(cusps, winding);
    let total: f64 = crate::foundation::utilities::sum_floats(spans);
    if (total - 360.0).abs() > winding {
        return false;
    }
    if reversed.iter().any(|&r| r != reversed[0]) {
        return false;
    }
    spans.iter().all(|&s| s > cusp)
}

/// Groups of one-based house numbers whose cusps share a longitude.
///
/// Empty for every chart whose twelve cusps are twelve distinct points.
/// Grouping is by single linkage at [`ON_CUSP_TOLERANCE_DEGREES`].
pub fn coincident_cusp_groups(cusps: &[f64; 12]) -> Vec<Vec<u8>> {
    coincident_longitude_groups(cusps)
        .into_iter()
        .map(|group| {
            group
                .into_iter()
                .map(|index| u8::try_from(index).expect("twelve house indices fit u8"))
                .collect()
        })
        .collect()
}

/// Single-linkage groups of coincident longitudes in an arbitrary collection.
///
/// Input longitudes are degrees; membership uses the same circular separation
/// and strict [`ON_CUSP_TOLERANCE_DEGREES`] as house grouping. Results contain
/// one-based input indices, sorted within each group and by first index; singleton
/// groups are omitted. No normalization of the caller's values or requirement of
/// twelve entries is added. NaN separations never join a pair. Complexity is
/// O(n²) comparisons and O(n) union/find storage, with path compression.
///
/// ```
/// use kerykeion_core::foundation::angles::coincident_longitude_groups;
/// assert_eq!(coincident_longitude_groups(&[0.0, 360.0, 45.0]), vec![vec![1, 2]]);
/// assert!(coincident_longitude_groups(&[]).is_empty());
/// ```
pub fn coincident_longitude_groups(cusps: &[f64]) -> Vec<Vec<usize>> {
    coincident_longitude_groups_with_tolerance(cusps, ON_CUSP_TOLERANCE_DEGREES)
}

/// Single-linkage longitude groups with a captured strict tolerance in degrees.
/// Output is sorted one-based indices with singleton groups omitted, using the
/// same native union/find owner as the default house grouping.
pub fn coincident_longitude_groups_with_tolerance(
    cusps: &[f64],
    tolerance: f64,
) -> Vec<Vec<usize>> {
    coincident_groups_by(cusps.len(), |first, second| {
        Ok::<bool, std::convert::Infallible>(
            angular_separation(cusps[first], cusps[second]) < tolerance,
        )
    })
    .expect("typed comparisons are infallible")
}

/// Ordered single-linkage groups from a fallible pair-coincidence predicate.
///
/// Compare pairs in increasing first/second index order, then merge roots with
/// path halving. Emit sorted one-based groups and omit singletons. The predicate
/// owns units/tolerance and numeric domains; its first error stops immediately.
/// Complexity is O(n²) predicate calls and O(n) native union/find storage.
pub fn coincident_groups_by<E>(
    count: usize,
    mut coincides: impl FnMut(usize, usize) -> std::result::Result<bool, E>,
) -> std::result::Result<Vec<Vec<usize>>, E> {
    let mut group_of: Vec<usize> = (0..count).collect();
    /// Find a union/forest root with path halving. Parents are valid input
    /// indices; merges link roots only, so traversal cannot form a cycle.
    fn resolve(group_of: &mut [usize], mut index: usize) -> usize {
        while group_of[index] != index {
            group_of[index] = group_of[group_of[index]];
            index = group_of[index];
        }
        index
    }
    for first in 0..count {
        for second in (first + 1)..count {
            if coincides(first, second)? {
                let root = resolve(&mut group_of, first);
                let other = resolve(&mut group_of, second);
                group_of[other] = root;
            }
        }
    }
    // Collect members per root in first-appearance order.
    let mut by_root: Vec<(usize, Vec<usize>)> = Vec::new();
    for index in 0..count {
        let root = resolve(&mut group_of, index);
        match by_root.iter_mut().find(|(r, _)| *r == root) {
            Some((_, members)) => members.push(index + 1),
            None => by_root.push((root, vec![index + 1])),
        }
    }
    let mut groups: Vec<Vec<usize>> = by_root
        .into_iter()
        .map(|(_, mut members)| {
            members.sort_unstable();
            members
        })
        .filter(|members| members.len() > 1)
        .collect();
    groups.sort_by_key(|members| members[0]);
    Ok(groups)
}

/// Whether the chart puts `angle` exactly on its own cusp (zero-based index).
///
/// `cusp_index` is the cusp's own index — 0 for the Ascendant, 3 for the Imum
/// Coeli, 6 for the Descendant, 9 for the Midheaven — exactly as the source's
/// `ANGLE_CUSP_INDEX` gives them. Asked of the chart's own numbers rather than
/// of a house-system table: a system either lands the angle on that cusp or it
/// does not, and the two longitudes say which.
pub fn angle_is_its_cusp(angle: f64, cusps: &[f64; 12], cusp_index: usize) -> bool {
    angle_is_its_cusp_with_tolerance(angle, cusps, cusp_index, ON_CUSP_TOLERANCE_DEGREES)
}

/// Angle-on-cusp decision with a captured strict tolerance in degrees.
/// The caller supplies a valid index into its admitted cusp collection.
pub fn angle_is_its_cusp_with_tolerance(
    angle: f64,
    cusps: &[f64],
    cusp_index: usize,
    tolerance: f64,
) -> bool {
    angular_separation(angle, cusps[cusp_index]) < tolerance
}

/// Which house each angle opens, for the angles the chart puts on a cusp.
///
/// Decided where the cusps and the angles come out of the same ephemeris
/// call: on a ring with several cusps on one longitude a later scan cannot
/// tell which house a crowded angle opens. Whole-sign, equal, Morinus and
/// meridian charts put one or both pairs off their numbered cusps and yield
/// no identity for those — the shared reader answers there instead.
///
/// The Descendant and the Imum Coeli are derived as the antipodes of the
/// Ascendant and the Midheaven (each + 180°), the same way every factory
/// derives them, so the identity is decided on the value the chart will
/// actually carry.
///
/// Emission order is Ascendant, Descendant, Medium Coeli, Imum Coeli (the
/// fixed scan order above). The source returns a dict keyed in its
/// `ANGLE_CUSP_INDEX` insertion order (ascendant, imum_coeli, descendant,
/// medium_coeli), so a chart with several identities serializes them in a
/// different order. The subject conformance suite checks the serialized order.
pub fn angle_house_identities(
    cusps: &[f64; 12],
    ascendant: f64,
    medium_coeli: f64,
) -> Vec<(AngleField, HouseName)> {
    let angles = [
        (AngleField::Ascendant, normalize_degree(ascendant), 0),
        (
            AngleField::Descendant,
            normalize_degree(ascendant + 180.0),
            6,
        ),
        (AngleField::MediumCoeli, normalize_degree(medium_coeli), 9),
        (
            AngleField::ImumCoeli,
            normalize_degree(medium_coeli + 180.0),
            3,
        ),
    ];
    angles
        .into_iter()
        .filter(|(_, longitude, cusp_index)| angle_is_its_cusp(*longitude, cusps, *cusp_index))
        .map(|(field, _, cusp_index)| (field, HouseName::ORDERED[cusp_index]))
        .collect()
}

/// Angle identities in the captured public declaration's insertion order.
///
/// Coordinates and tolerance are degrees. Indices must name one of the twelve
/// houses; invalid indices return an explicit configuration error. Default
/// consumers retain their existing fixed projection through angle_house_identities.
pub fn configured_angle_house_identities(
    cusps: &[f64; 12],
    ascendant: f64,
    medium_coeli: f64,
    indices: &[(AngleField, usize)],
    tolerance: f64,
) -> Result<Vec<(AngleField, HouseName)>> {
    indices
        .iter()
        .filter_map(|(field, index)| {
            if *index >= 12 {
                return Some(Err(KerykeionError::InvalidConfiguration(
                    "angle cusp index must be between 0 and 11".into(),
                )));
            }
            let longitude = match field {
                AngleField::Ascendant => modulo_degrees(ascendant),
                AngleField::Descendant => modulo_degrees(ascendant + 180.0),
                AngleField::MediumCoeli => modulo_degrees(medium_coeli),
                AngleField::ImumCoeli => modulo_degrees(medium_coeli + 180.0),
            };
            angle_is_its_cusp_with_tolerance(longitude, cusps, *index, tolerance)
                .then_some(Ok((*field, HouseName::ORDERED[*index])))
        })
        .collect()
}

/// The four angles, addressed the way the source's identity map keys them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AngleField {
    /// Ascendant.
    Ascendant,
    /// Descendant.
    Descendant,
    /// Medium Coeli.
    MediumCoeli,
    /// Imum Coeli.
    ImumCoeli,
}

impl AngleField {
    /// Source identity-map key (`"ascendant"`, ...).
    pub fn key(self) -> &'static str {
        match self {
            AngleField::Ascendant => "ascendant",
            AngleField::Descendant => "descendant",
            AngleField::MediumCoeli => "medium_coeli",
            AngleField::ImumCoeli => "imum_coeli",
        }
    }
}

/// Which house contains a longitude.
///
/// Longitudes and cusps are absolute ecliptic degrees. A cusp nearer than
/// the tolerance opens its house; exact distance ties use the lowest number.
/// A consistently directed 360° ring uses its complete cusp-to-next-cusp
/// windows, including arcs wider than 180°. Otherwise the narrowest
/// containing shortest arc wins, with the lowest number on equal widths.
/// Horizon/Polich-Page and polar rings may run backward or non-monotonically.
/// An uncovered longitude returns the existing calculation error.
pub fn planet_house(longitude: f64, cusps: &[f64; 12]) -> Result<HouseName> {
    planet_house_from_cusps(longitude, cusps)
}

/// House containing a longitude in a current variable-length cusp collection.
///
/// The twelve named house windows use the first twelve coordinates, exactly as
/// the house reader does; extra entries do not introduce additional house names.
/// Ordinary nearest-cusp, directed-ring and narrowest-arc operations retain the
/// fixed-view order and tolerances. Coordinates are absolute ecliptic degrees.
/// Fewer than twelve entries return an explicit configuration error; failure to
/// locate a house retains the existing calculation error. No values are padded,
/// normalized into a model snapshot or silently replaced.
pub fn planet_house_from_cusps(longitude: f64, cusps: &[f64]) -> Result<HouseName> {
    planet_house_with_tolerances(
        longitude,
        cusps,
        HOUSE_WINDING_TOLERANCE_DEGREES,
        ON_CUSP_TOLERANCE_DEGREES,
    )
}

/// Locate a house using captured winding and on-cusp tolerances in degrees.
/// The first twelve cusp coordinates define the same nearest/ring/short-arc
/// policy as planet_house. Short input or an uncovered longitude returns the
/// existing native admission/calculation error; no coordinates are fabricated.
pub fn planet_house_with_tolerances(
    longitude: f64,
    cusps: &[f64],
    winding: f64,
    tolerance: f64,
) -> Result<HouseName> {
    let cusps: &[f64; 12] = cusps
        .get(..12)
        .and_then(|values| values.try_into().ok())
        .ok_or_else(|| {
            KerykeionError::InvalidConfiguration(
                "house cusp collection must contain at least twelve values".into(),
            )
        })?;
    HouseRingPreparation::default().locate_with_tolerances(longitude, cusps, winding, tolerance)
}

/// Lazy cusp-only geometry for one request's captured twelve-house ring.
///
/// Longitudes and tolerances are degrees. The owner must call [`Self::clear`]
/// before replacing the cusp array; point longitudes and house results are
/// never stored here. Preparation occurs only after the nearest-cusp early
/// return fails, retaining the public kernel's original arithmetic order.
#[derive(Debug, Default)]
pub(crate) struct HouseRingPreparation {
    ring: std::cell::OnceCell<HouseRing>,
}

/// Original cusp spans, directions and ordered sum, without point placement.
#[derive(Debug)]
struct HouseRing {
    spans: [f64; 12],
    reversed: [bool; 12],
    total: f64,
}

impl HouseRingPreparation {
    /// Forget the previous ring before its captured cusp values are replaced.
    /// No point results or public models are retained or changed.
    pub(crate) fn clear(&mut self) {
        let _ = self.ring.take();
    }

    /// Place a longitude using the same ring and original default tolerances.
    ///
    /// The owner keeps `cusps` unchanged until [`Self::clear`]. Repeated calls
    /// share only cusp geometry; nearest-cusp checks, directed windows and the
    /// narrowest-arc fallback run for every longitude. An uncovered longitude
    /// retains the original calculation error and its unmodified cusp values.
    pub(crate) fn locate(&self, longitude: f64, cusps: &[f64; 12]) -> Result<HouseName> {
        self.locate_with_tolerances(
            longitude,
            cusps,
            HOUSE_WINDING_TOLERANCE_DEGREES,
            ON_CUSP_TOLERANCE_DEGREES,
        )
    }

    /// Shared house kernel. Custom tolerances enter only through a fresh
    /// public-call preparation; request-local reuse always uses the defaults.
    fn locate_with_tolerances(
        &self,
        longitude: f64,
        cusps: &[f64; 12],
        winding: f64,
        tolerance: f64,
    ) -> Result<HouseName> {
        // Nearest cusp within tolerance opens its house.
        let mut closest = f64::INFINITY;
        let mut closest_index = 0;
        for (i, cusp) in cusps.iter().enumerate() {
            let distance = angular_separation(longitude, *cusp);
            if distance < closest {
                closest = distance;
                closest_index = i;
            }
        }
        if closest < tolerance {
            return Ok(HouseName::ORDERED[closest_index]);
        }

        // Where the twelve ARE a house division, read that division.
        let ring = self.ring.get_or_init(|| {
            let (spans, reversed) = house_spans_with_tolerance(cusps, winding);
            let total: f64 = crate::foundation::utilities::sum_floats(spans);
            HouseRing {
                spans,
                reversed,
                total,
            }
        });
        let spans = &ring.spans;
        let reversed = &ring.reversed;
        let total = ring.total;
        if reversed.iter().all(|&r| r == reversed[0]) && (total - 360.0).abs() <= winding {
            for i in 0..12 {
                if spans[i] <= 0.0 {
                    continue;
                }
                let start = cusps[i];
                let offset = if reversed[i] {
                    (start - longitude) % 360.0
                } else {
                    (longitude - start) % 360.0
                };
                let offset = if offset < 0.0 { offset + 360.0 } else { offset };
                if offset < spans[i] {
                    return Ok(HouseName::ORDERED[i]);
                }
            }
        }

        // Otherwise hold each wedge to its shorter arc, narrowest match wins.
        let mut best: Option<(usize, f64)> = None;
        for i in 0..12 {
            let start = cusps[i];
            let end = cusps[(i + 1) % 12];
            let fwd = modulo_degrees(end - start);
            if fwd == 0.0 {
                continue;
            }
            let (inside, span) = if fwd <= 180.0 {
                (modulo_degrees(longitude - start) < fwd, fwd)
            } else {
                let back = 360.0 - fwd;
                (modulo_degrees(start - longitude) < back, back)
            };
            if inside && best.is_none_or(|(_, best_span)| span < best_span) {
                best = Some((i, span));
            }
        }
        best.map(|(i, _)| HouseName::ORDERED[i]).ok_or_else(|| {
            KerykeionError::BackendFailure(format!(
                "Error in house calculation, planet: {longitude}, houses: {cusps:?}"
            ))
        })
    }
}

// ---------------------------------------------------------------------------
// Lunar phase
// ---------------------------------------------------------------------------

/// Width of one lunation bin: 360/28 degrees.
const LUNAR_BIN_WIDTH: f64 = 360.0 / 28.0;
/// Half-width of the New/Full windows (half a bin).
pub const SYZYGY_HALF_WIDTH: f64 = LUNAR_BIN_WIDTH / 2.0;
/// Half-width of the quarter windows (one and a half bins).
pub const QUARTER_HALF_WIDTH: f64 = 3.0 * LUNAR_BIN_WIDTH / 2.0;

/// Upper bound (exclusive) of each name's window, in phase order; past the
/// last bound the separation has wrapped into the New Moon window at 0°.
pub const PHASE_WINDOW_UPPER_BOUNDS: [f64; 8] = [
    SYZYGY_HALF_WIDTH,
    90.0 - QUARTER_HALF_WIDTH,
    90.0 + QUARTER_HALF_WIDTH,
    180.0 - SYZYGY_HALF_WIDTH,
    180.0 + SYZYGY_HALF_WIDTH,
    270.0 - QUARTER_HALF_WIDTH,
    270.0 + QUARTER_HALF_WIDTH,
    360.0 - SYZYGY_HALF_WIDTH,
];

const PHASE_NAMES: [LunarPhaseName; 8] = [
    LunarPhaseName::NewMoon,
    LunarPhaseName::WaxingCrescent,
    LunarPhaseName::FirstQuarter,
    LunarPhaseName::WaxingGibbous,
    LunarPhaseName::FullMoon,
    LunarPhaseName::WaningGibbous,
    LunarPhaseName::LastQuarter,
    LunarPhaseName::WaningCrescent,
];

const PHASE_EMOJIS: [LunarPhaseEmoji; 8] = [
    LunarPhaseEmoji::New,
    LunarPhaseEmoji::WaxingCrescent,
    LunarPhaseEmoji::FirstQuarter,
    LunarPhaseEmoji::WaxingGibbous,
    LunarPhaseEmoji::Full,
    LunarPhaseEmoji::WaningGibbous,
    LunarPhaseEmoji::LastQuarter,
    LunarPhaseEmoji::WaningCrescent,
];

/// The four major phases and the separation each happens at.
///
/// Order matters: an exactly equidistant separation resolves to the first
/// of the two it ties between.
const MAJOR_PHASES: [(f64, LunarPhaseName); 4] = [
    (0.0, LunarPhaseName::NewMoon),
    (90.0, LunarPhaseName::FirstQuarter),
    (180.0, LunarPhaseName::FullMoon),
    (270.0, LunarPhaseName::LastQuarter),
];

/// Name and glyph for a Sun–Moon separation through event-centered windows.
///
/// The eight windows are centred on the events they name: a separation within
/// half a bin of 0° or 180° is a New or Full Moon, one within one and a half
/// bins of 90° or 270° is a quarter, and the four intermediate names hold the
/// rest — so a minute either side of an exact syzygy reads the same, which is
/// what an ephemeris, an almanac and the illumination percentage all say.
/// Any real input is reduced modulo 360° first; past the last upper bound the
/// separation has wrapped into the upper half of the New Moon window that
/// straddles 0°.
pub fn lunar_phase_name_from_degrees(degrees: f64) -> (LunarPhaseName, LunarPhaseEmoji) {
    let angle = modulo_degrees(degrees);
    for (index, upper) in PHASE_WINDOW_UPPER_BOUNDS.iter().enumerate() {
        if angle < *upper {
            return (PHASE_NAMES[index], PHASE_EMOJIS[index]);
        }
    }
    (PHASE_NAMES[0], PHASE_EMOJIS[0])
}

/// Nearest of the four major phases to a separation.
///
/// Unlike [`lunar_phase_name_from_degrees`], which can answer with any of the
/// eight names, this always answers New Moon, First Quarter, Full Moon or Last
/// Quarter — the quarter of the cycle the moment belongs to. An exactly
/// equidistant separation (45°, 135°, 225°, 315°) resolves to the first of the
/// two it ties between, following `MAJOR_PHASES` order.
pub fn lunar_major_phase_from_degrees(degrees: f64) -> LunarPhaseName {
    let angle = modulo_degrees(degrees);
    let distance = |event: f64| {
        let diff = modulo_degrees(angle - event);
        diff.min(360.0 - diff)
    };
    MAJOR_PHASES
        .iter()
        .min_by(|a, b| {
            distance(a.0)
                .partial_cmp(&distance(b.0))
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .map(|(_, name)| *name)
        .unwrap_or(LunarPhaseName::NewMoon)
}

/// Waxing on [0°, 180°), waning on [180°, 360°).
///
/// The input is the anti-clockwise Moon − Sun separation, reduced modulo 360°
/// first; the light is growing on the first half of the cycle, shrinking on
/// the second.
pub fn lunar_stage_from_degrees(degrees: f64) -> LunarPhaseStage {
    let angle = modulo_degrees(degrees);
    if (0.0..180.0).contains(&angle) {
        LunarPhaseStage::Waxing
    } else {
        LunarPhaseStage::Waning
    }
}

/// Lunar-phase summary from absolute Sun and Moon longitudes.
///
/// Arguments are Moon first, Sun second; the separation is the anti-clockwise
/// Moon − Sun arc. The lunation day (1–28) is the bin index and keeps its
/// historical meaning; name, glyph, major phase and stage all come from the
/// separation itself through the event-centred windows, never from the bin.
pub fn calculate_moon_phase(moon_abs_pos: f64, sun_abs_pos: f64) -> LunarPhase {
    let between = modulo_degrees(moon_abs_pos - sun_abs_pos);
    let (name, emoji) = lunar_phase_name_from_degrees(between);
    LunarPhase {
        degrees_between_s_m: between,
        moon_phase: crate::foundation::numbers::float_floor_divide(between, LUNAR_BIN_WIDTH) as i64
            + 1,
        moon_emoji: emoji,
        moon_phase_name: name,
        major_phase: lunar_major_phase_from_degrees(between),
        stage: lunar_stage_from_degrees(between),
    }
}

// ---------------------------------------------------------------------------
// Motion classification
// ---------------------------------------------------------------------------

/// Motion state of a point moving at `speed` degrees/day.
///
/// Returns `None` for bodies without a tabulated mean motion (nodes,
/// asteroids, fixed stars, house cusps) or unknown speed — absence of a
/// claim, never a guess. `speed_sampler` is consulted only inside the
/// stationary band, with a +1 day offset: falling speed opens the retrograde
/// phase (`StationaryRetrograde`), rising speed closes it
/// (`StationaryDirect`); without a sampler (or an unchanged sample) the
/// generic `Stationary` is returned.
///
/// The comparison operators mirror the source exactly (`<` throughout, so a
/// speed sitting exactly on a boundary falls through to the next class, and
/// a `NaN` speed — for which every comparison is false — answers `Average`,
/// just like the source).
///
/// The subject factory and the public motion service share the same typed
/// classification and immutable native defaults.
pub fn classify_motion_state(
    point_name: &str,
    speed: Option<f64>,
    speed_sampler: Option<&dyn Fn(f64) -> Option<f64>>,
) -> Option<MotionState> {
    crate::techniques::motion::classify_motion_state(point_name, speed, speed_sampler)
}

// ---------------------------------------------------------------------------
// Geographic validation
// ---------------------------------------------------------------------------

fn validate_coordinate(value: f64, bound: i32, label: &str) -> Result<f64> {
    let edge = f64::from(bound);
    if (-edge..=edge).contains(&value) {
        return Ok(value);
    }
    Err(KerykeionError::InvalidCoordinates(format!(
        "{label} {value} is out of range; it must be between -{bound} and {bound} degrees."
    )))
}

/// Validate latitude in degrees in the inclusive range -90 to 90.
///
/// Both poles are accepted and the input is returned unchanged. A non-finite
/// or out-of-range value yields [`KerykeionError::InvalidCoordinates`].
pub fn validate_latitude(latitude: f64) -> Result<f64> {
    validate_coordinate(latitude, 90, "Latitude")
}

/// Validate longitude in degrees east in the inclusive range -180 to 180.
///
/// The result is not wrapped. A non-finite or out-of-range value yields
/// [`KerykeionError::InvalidCoordinates`].
pub fn validate_longitude_strict(longitude: f64) -> Result<f64> {
    validate_coordinate(longitude, 180, "Longitude")
}

/// Normalize a longitude into `[-180, 180)`.
///
/// Values already in range are returned unchanged (no modulo round-off).
/// Out-of-range values wrap with Euclidean modulo, matching Python's `%`:
/// Rust's `%` remainder keeps the dividend's sign, so e.g. `-200.0` must
/// yield `160.0`, not `-200.0`.
pub fn normalize_longitude(longitude: f64) -> f64 {
    if (-180.0..180.0).contains(&longitude) {
        longitude
    } else {
        (longitude + 180.0).rem_euclid(360.0) - 180.0
    }
}

// ---------------------------------------------------------------------------
// Julian Day (pure calendar arithmetic)
// ---------------------------------------------------------------------------

/// Julian Day for a UTC civil moment in the proleptic Gregorian calendar.
///
/// Civil correction terms truncate toward zero as in `datetime_to_julian`.
/// Time fractions preserve the source's left-to-right hour + minute/60 +
/// second/3600 + microsecond/3600000000 order before division by 24; regrouping
/// seconds can change the rounded Julian Day. The nanosecond field extends
/// datetime's integer-microsecond domain, with microseconds = nanos/1000.
///
/// Inputs are UTC civil fields; aware moments must already be converted to UTC.
/// The result is days on the proleptic-Gregorian Julian-Day axis, with noon at
/// integer values. No field validation, timezone conversion or ephemeris
/// timescale correction is performed. Caller date admission and i32 correction
/// arithmetic bounds remain prerequisites; ordinary datetime years are 1..9999.
pub fn julian_day_from_utc(
    year: i32,
    month: u8,
    day: u8,
    hour: u8,
    minute: u8,
    second: u8,
    nanos: u32,
) -> f64 {
    let (mut y, mut m) = (year, month as i32);
    if m <= 2 {
        y -= 1;
        m += 12;
    }
    let a = y.div_euclid(100);
    let b = 2 - a + a.div_euclid(4);
    // Source uses int() truncation; all terms are non-negative here
    // (y + 4716 > 0 for every representable year), so truncation == floor.
    let jd = (365.25 * f64::from(y + 4716)) as i64
        + (30.6001 * f64::from(m + 1)) as i64
        + i64::from(day)
        + i64::from(b)
        - 1524;
    let microseconds = f64::from(nanos) / 1000.0;
    let day_fraction = (f64::from(hour)
        + f64::from(minute) / 60.0
        + f64::from(second) / 3600.0
        + microseconds / 3_600_000_000.0)
        / 24.0;
    jd as f64 - 0.5 + day_fraction
}

/// Julian Day for a local-mean-time civil moment in the proleptic Julian
/// calendar (astronomical year numbering: 0 = 1 BCE).
///
/// Port of the BCE branch's `ephe.julday(..., JUL_CAL)`: no Gregorian
/// correction term, Julian leap rule. Used only for years < 1, which no
/// platform calendar represents.
pub fn julian_day_julian_calendar(year: i32, month: u8, day: u8, decimal_hour: f64) -> f64 {
    let (mut y, mut m) = (year, month as i32);
    if m <= 2 {
        y -= 1;
        m += 12;
    }
    let jd = (365.25 * f64::from(y + 4716)).floor() as i64
        + (30.6001 * f64::from(m + 1)).floor() as i64
        + i64::from(day)
        - 1524;
    jd as f64 - 0.5 + decimal_hour / 24.0
}

/// Days in a proleptic-Julian month (leap when `year % 4 == 0`,
/// astronomical numbering).
///
/// `month` must be 1–12; anything else yields 0 (the source indexes a 12-list
/// and panics there instead — callers validate the month upstream).
pub fn days_in_proleptic_julian_month(year: i32, month: u8) -> u8 {
    let leap = year.rem_euclid(4) == 0;
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => 0,
    }
}

/// Format a possibly-BCE moment as an ISO 8601 extended-year string.
///
/// Produces e.g. `"-0500-03-21T12:00:00+01:35"`. Decimal hours round to the
/// nearest second (exact half ties choose the even integer), with midnight
/// carry into the next proleptic-Julian day. Year 0 renders unsigned
/// (`"0000"`, never `"-0000"`); east-positive offsets render at whole-second
/// resolution (`+HH:MM`, or `+HH:MM:SS` with seconds), using the same
/// ties-to-even rule on their absolute second counts.
///
/// Calendar fields must form a valid proleptic-Julian date. Decimal hours
/// and offsets must be finite; normal clock inputs have hours in `[0, 24)`.
/// A small negative hour is defensively carried into the previous day.
///
/// ```rust
/// use kerykeion_core::foundation::angles::format_ancient_iso;
/// assert_eq!(format_ancient_iso(0, 1, 1, 0.5 / 3600.0, 0.0),
///            "0000-01-01T00:00:00+00:00");
/// assert_eq!(format_ancient_iso(-1, 12, 31, 86399.5 / 3600.0, 0.0),
///            "0000-01-01T00:00:00+00:00");
/// ```
pub fn format_ancient_iso(
    year: i32,
    month: u8,
    day: u8,
    decimal_hour: f64,
    utc_offset_hours: f64,
) -> String {
    ancient_iso(year, month, day, decimal_hour, utc_offset_hours, true)
}

/// Format the public astronomical ISO utility with forward midnight carry only.
/// Finite negative hours retain signed floor-division labels rather than being
/// normalized to the preceding date. All other formatting shares the same owner.
pub fn format_ancient_iso_source(
    year: i32,
    month: u8,
    day: u8,
    decimal_hour: f64,
    utc_offset_hours: f64,
) -> String {
    ancient_iso(year, month, day, decimal_hour, utc_offset_hours, false)
}

fn ancient_iso(
    year: i32,
    month: u8,
    day: u8,
    decimal_hour: f64,
    utc_offset_hours: f64,
    carry_negative: bool,
) -> String {
    let mut total_seconds = (decimal_hour * 3600.0).round_ties_even() as i64;
    let (mut y, mut m, mut d) = (year, month, day);
    if total_seconds >= 86_400 {
        total_seconds -= 86_400;
        (y, m, d) = next_proleptic_julian_day(y, m, d);
    }
    if carry_negative && total_seconds < 0 {
        total_seconds += 86_400;
        (y, m, d) = previous_proleptic_julian_day(y, m, d);
    }
    let hour = total_seconds.div_euclid(3600);
    let minute = total_seconds.rem_euclid(3600) / 60;
    let second = total_seconds.rem_euclid(60);
    let year_str = if y >= 0 {
        format!("{y:04}")
    } else {
        format!("-{:04}", y.unsigned_abs())
    };
    let offset_str = if utc_offset_hours == 0.0 {
        "+00:00".to_owned()
    } else {
        let sign = if utc_offset_hours >= 0.0 { "+" } else { "-" };
        let total = (utc_offset_hours.abs() * 3600.0).round_ties_even() as i64;
        let oh = total / 3600;
        let om = (total % 3600) / 60;
        let osec = total % 60;
        if osec == 0 {
            format!("{sign}{oh:02}:{om:02}")
        } else {
            format!("{sign}{oh:02}:{om:02}:{osec:02}")
        }
    };
    format!("{year_str}-{m:02}-{d:02}T{hour:02}:{minute:02}:{second:02}{offset_str}")
}

/// Calendar date one day after `(year, month, day)` under proleptic-Julian
/// rules (leap when `year % 4 == 0`, astronomical numbering, where year 0 is
/// 1 BCE). Crossing year 0 → 1 is the correct 1 BCE → 1 CE transition.
/// Mirrors the source's `_next_proleptic_julian_day`.
fn next_proleptic_julian_day(year: i32, month: u8, day: u8) -> (i32, u8, u8) {
    let mut d = day + 1;
    let mut m = month;
    let mut y = year;
    if d > days_in_proleptic_julian_month(y, m) {
        d = 1;
        m += 1;
        if m > 12 {
            m = 1;
            y += 1;
        }
    }
    (y, m, d)
}

/// Calendar date one day before `(year, month, day)` under proleptic-Julian
/// rules. No source counterpart: the source's decimal-hour splitter carries
/// only forward past midnight, while [`format_ancient_iso`] also rounds a
/// small negative hour back past midnight and needs the mirror step.
/// Defensive only — unreachable from pinned inputs, whose hours are
/// non-negative — and symmetric with [`next_proleptic_julian_day`].
fn previous_proleptic_julian_day(year: i32, month: u8, day: u8) -> (i32, u8, u8) {
    if day > 1 {
        return (year, month, day - 1);
    }
    let (y, m) = if month > 1 {
        (year, month - 1)
    } else {
        (year - 1, 12)
    };
    (y, m, days_in_proleptic_julian_month(y, m))
}

/// Stable English weekday names, Monday = 0 (never locale-dependent).
pub const WEEKDAY_NAMES: [&str; 7] = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn angular_separation_uses_euclidean_modulo() {
        // Regression: Rust `%` keeps the dividend sign, so a naive port of
        // `abs((a - b + 180) % 360 - 180)` returned the long way around
        // whenever `a - b < -180` (proven: sep(0, 350) == 350). Python's
        // float `%` is Euclidean for positive divisors; `rem_euclid` matches
        // it exactly, including for negative and large inputs.
        assert!((angular_separation(0.0, 350.0) - 10.0).abs() < 1e-12);
        assert!((angular_separation(1.0, 359.0) - 2.0).abs() < 1e-12);
        assert!((angular_separation(350.0, 0.0) - 10.0).abs() < 1e-12);
        assert!((angular_separation(10.0, 350.0) - 20.0).abs() < 1e-12);
        assert!((angular_separation(0.0, 180.0) - 180.0).abs() < 1e-12);
        assert!((angular_separation(90.0, 90.0) - 0.0).abs() < 1e-12);
        assert!((angular_separation(-190.0, 190.0) - 20.0).abs() < 1e-12);
        assert!((angular_separation(720.5, 0.5) - 0.0).abs() < 1e-12);
    }

    #[test]
    fn normalize_longitude_wraps_negative_inputs() {
        assert!((normalize_longitude(-200.0) - 160.0).abs() < 1e-12);
        assert!((normalize_longitude(200.0) + 160.0).abs() < 1e-12);
        assert!((normalize_longitude(-180.0) + 180.0).abs() < 1e-12);
        assert_eq!(normalize_longitude(45.0), 45.0);
    }

    #[test]
    fn normalize_handles_tiny_negatives() {
        assert_eq!(normalize_degree(-1e-14), 0.0);
        assert!((normalize_degree(-1.0) - 359.0).abs() < 1e-12);
        assert_eq!(normalize_degree(360.0), 0.0);
        assert!(normalize_degree(f64::NAN).is_nan());
    }

    #[test]
    fn coordinate_validators_render_like_the_source() {
        // `float("nan")`/`float("inf")` parse, then fail the range gate: the
        // refusal keeps the source spelling (`nan`/`inf`, not Rust `NaN`).
        // Whole finite values keep one decimal, like the source (`91.0`).
        assert_eq!(
            validate_latitude(f64::NAN).unwrap_err().to_string(),
            "Latitude NaN is out of range; it must be between -90 and 90 degrees."
        );
        assert_eq!(
            validate_latitude(91.0).unwrap_err().to_string(),
            "Latitude 91 is out of range; it must be between -90 and 90 degrees."
        );
        assert_eq!(
            validate_latitude(139.69).unwrap_err().to_string(),
            "Latitude 139.69 is out of range; it must be between -90 and 90 degrees."
        );
        assert_eq!(
            validate_longitude_strict(f64::NAN).unwrap_err().to_string(),
            "Longitude NaN is out of range; it must be between -180 and 180 degrees."
        );
        assert_eq!(
            validate_longitude_strict(f64::INFINITY)
                .unwrap_err()
                .to_string(),
            "Longitude inf is out of range; it must be between -180 and 180 degrees."
        );
        assert_eq!(
            validate_longitude_strict(f64::NEG_INFINITY)
                .unwrap_err()
                .to_string(),
            "Longitude -inf is out of range; it must be between -180 and 180 degrees."
        );
        assert_eq!(
            validate_longitude_strict(200.0).unwrap_err().to_string(),
            "Longitude 200 is out of range; it must be between -180 and 180 degrees."
        );
    }

    #[test]
    fn point_from_degree_wraps_and_signs() {
        let point = point_from_degree(-0.5, "Sun", PointType::AstrologicalPoint).unwrap();
        assert_eq!(point.sign, Sign::Pis);
        assert!((point.abs_pos - 359.5).abs() < 1e-12);
        assert!(point_from_degree(f64::INFINITY, "Sun", PointType::AstrologicalPoint).is_err());
    }

    #[test]
    fn moon_phase_windows() {
        let new = calculate_moon_phase(10.0, 10.0);
        assert_eq!(new.moon_phase_name, LunarPhaseName::NewMoon);
        assert_eq!(new.moon_phase, 1);
        let full = calculate_moon_phase(190.0, 10.0);
        assert_eq!(full.moon_phase_name, LunarPhaseName::FullMoon);
        assert_eq!(full.stage, LunarPhaseStage::Waning);
    }

    #[test]
    fn motion_states() {
        assert_eq!(
            classify_motion_state("Mercury", Some(-0.5), None),
            Some(MotionState::Retrograde)
        );
        assert_eq!(
            classify_motion_state("Mercury", Some(0.05), None),
            Some(MotionState::Stationary)
        );
        assert_eq!(
            classify_motion_state("Moon", Some(14.5), None),
            Some(MotionState::Average)
        );
        assert_eq!(classify_motion_state("Ceres", Some(0.1), None), None);
        let sampler = |_: f64| Some(-0.1);
        assert_eq!(
            classify_motion_state("Mercury", Some(0.05), Some(&sampler)),
            Some(MotionState::StationaryRetrograde)
        );
    }

    #[test]
    fn julian_day_known_value() {
        // 2000-01-01 12:00 UTC = JD 2451545.0.
        let jd = julian_day_from_utc(2000, 1, 1, 12, 0, 0, 0);
        assert!((jd - 2451545.0).abs() < 1e-9);
    }

    #[test]
    fn current_cusp_views_keep_named_windows_and_checked_short_input() {
        let fixed = std::array::from_fn(|index| index as f64 * 30.0);
        let mut extended = fixed.to_vec();
        extended.extend([0.0, 15.0]);
        for longitude in [-0.0, 0.0, 1e-8, 15.0, 29.999, 30.0, 350.0] {
            assert_eq!(
                planet_house_from_cusps(longitude, &extended).unwrap(),
                planet_house(longitude, &fixed).unwrap()
            );
        }
        for length in [0, 3, 11] {
            assert!(
                planet_house_from_cusps(0.0, &extended[..length])
                    .unwrap_err()
                    .to_string()
                    .contains("at least twelve")
            );
        }
    }

    #[test]
    fn house_preparation_defers_geometry_and_reuses_the_captured_ring() {
        let cusps = std::array::from_fn(|index| index as f64 * 30.0);
        let preparation = HouseRingPreparation::default();
        for (index, cusp) in cusps.iter().enumerate() {
            assert_eq!(
                preparation.locate(*cusp, &cusps).unwrap(),
                HouseName::ORDERED[index]
            );
        }
        assert!(preparation.ring.get().is_none());
        for (index, cusp) in cusps.iter().enumerate() {
            assert_eq!(
                preparation.locate(*cusp + 15.0, &cusps).unwrap(),
                HouseName::ORDERED[index]
            );
        }
        assert!(preparation.ring.get().is_some());
    }

    #[test]
    fn house_preparation_clear_adopts_a_reversed_ring_lazily() {
        let forward = std::array::from_fn(|index| index as f64 * 30.0);
        let reverse = std::array::from_fn(|index| modulo_degrees(-(index as f64 * 30.0)));
        let mut preparation = HouseRingPreparation::default();
        assert_eq!(
            preparation.locate(15.0, &forward).unwrap(),
            HouseName::FirstHouse
        );
        preparation.clear();
        assert!(preparation.ring.get().is_none());
        assert_eq!(
            preparation.locate(0.0, &reverse).unwrap(),
            HouseName::FirstHouse
        );
        assert!(preparation.ring.get().is_none());
        assert_eq!(
            preparation.locate(15.0, &reverse).unwrap(),
            HouseName::TwelfthHouse
        );
    }

    #[test]
    fn public_house_calls_keep_fresh_tolerances_and_narrowest_ties() {
        let ordinary: [f64; 12] = std::array::from_fn(|index| index as f64 * 30.0);
        for (tolerance, expected) in [
            (0.1, HouseName::SecondHouse),
            (0.0, HouseName::FirstHouse),
            (0.1, HouseName::SecondHouse),
        ] {
            assert_eq!(
                planet_house_with_tolerances(29.95, &ordinary, 0.0, tolerance).unwrap(),
                expected
            );
        }
        // A large winding tolerance admits the overlapping forward ring;
        // ordinary winding uses the narrower third wedge instead.
        let overlapping = [
            0.0, 120.0, 30.0, 60.0, 90.0, 150.0, 180.0, 210.0, 240.0, 270.0, 300.0, 330.0,
        ];
        for (winding, expected) in [
            (0.0, HouseName::ThirdHouse),
            (360.0, HouseName::FirstHouse),
            (0.0, HouseName::ThirdHouse),
        ] {
            assert_eq!(
                planet_house_with_tolerances(45.0, &overlapping, winding, 0.0).unwrap(),
                expected
            );
        }
        let tied = [
            0.0, 30.0, 0.0, 30.0, 60.0, 90.0, 120.0, 150.0, 180.0, 210.0, 240.0, 270.0,
        ];
        let preparation = HouseRingPreparation::default();
        assert_eq!(
            preparation.locate(15.0, &tied).unwrap(),
            HouseName::FirstHouse
        );
        assert_eq!(
            preparation.locate(45.0, &tied).unwrap(),
            HouseName::FourthHouse
        );
    }

    /// A rounded turn must not force the shortest-wedge fallback in either direction.
    #[test]
    fn coincident_boundary_preserves_ring_direction() {
        let mut ring = std::array::from_fn(|i| i as f64 * 30.0);
        ring[5] = ring[4].next_down();
        for reversed in [false, true] {
            let (widths, directions) = house_spans(&ring);
            assert_eq!(directions, [reversed; 12]);
            assert_eq!(widths[if reversed { 6 } else { 4 }], 0.0);
            assert!(!cusps_are_a_house_division(&ring));
            ring.reverse();
        }
    }

    #[test]
    fn houses_division_and_membership() {
        let cusps = [
            0.0, 30.0, 60.0, 90.0, 120.0, 150.0, 180.0, 210.0, 240.0, 270.0, 300.0, 330.0,
        ];
        assert!(cusps_are_a_house_division(&cusps));
        assert_eq!(planet_house(45.0, &cusps).unwrap(), HouseName::SecondHouse);
        assert_eq!(planet_house(0.0, &cusps).unwrap(), HouseName::FirstHouse);
        assert!(coincident_cusp_groups(&cusps).is_empty());
    }

    #[test]
    fn angle_house_identities_emit_scan_order_with_pin_key_set() {
        // The pin returns a dict keyed in ANGLE_CUSP_INDEX insertion
        // order (ascendant, imum_coeli, descendant, medium_coeli) while Rust
        // scans Asc/Desc/MC/IC; the pair set is identical. Synthetic chart
        // with all four angles exactly on their own cusps.
        let cusps = [
            100.0, 110.0, 140.0, 20.0, 170.0, 230.0, 280.0, 250.0, 320.0, 200.0, 350.0, 290.0,
        ];
        let identities = angle_house_identities(&cusps, 100.0, 200.0);
        assert_eq!(
            identities,
            vec![
                (AngleField::Ascendant, HouseName::FirstHouse),
                (AngleField::Descendant, HouseName::SeventhHouse),
                (AngleField::MediumCoeli, HouseName::TenthHouse),
                (AngleField::ImumCoeli, HouseName::FourthHouse),
            ]
        );
        let keys: std::collections::BTreeSet<&str> =
            identities.iter().map(|(field, _)| field.key()).collect();
        assert_eq!(
            keys,
            std::collections::BTreeSet::from([
                "ascendant",
                "descendant",
                "imum_coeli",
                "medium_coeli"
            ])
        );
        // Real-chart arm: Rome 1990-01-01 12:00 Europe/Rome, Placidus, Swiss
        // both sides (ephemeral live-vs-live 2026-10-03: the pin dict holds
        // exactly these four pairs in its own key order; counts only, no
        // vectors stored). Full-precision cusps round-trip the 1e-9 on-cusp
        // gate on both sides.
        let rome = [
            43.84238755469357,
            72.6748936240906,
            98.77812466956676,
            125.38041304011188,
            155.19785256860018,
            189.00141337116992,
            223.84238755469357,
            252.6748936240906,
            278.77812466956675,
            305.3804130401119,
            335.1978525686002,
            9.00141337116991,
        ];
        let rome_ids = angle_house_identities(&rome, 43.84238755469357, 305.3804130401119);
        let mut rome_pairs: Vec<(&str, &str)> = rome_ids
            .iter()
            .map(|(field, house)| (field.key(), house.as_str()))
            .collect();
        rome_pairs.sort_unstable();
        assert_eq!(
            rome_pairs,
            vec![
                ("ascendant", "First_House"),
                ("descendant", "Seventh_House"),
                ("imum_coeli", "Fourth_House"),
                ("medium_coeli", "Tenth_House"),
            ]
        );
    }
}
