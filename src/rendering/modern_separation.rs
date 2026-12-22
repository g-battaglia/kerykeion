//! Content-aware planet-cluster separation for the modern wheel.
//!
//! Source at the pin (`f7608a1` in `g-battaglia/kerykeion`, tag
//! `v6.0.3`): `kerykeion/charts/draw_modern.py`
//! (`_pair_required_separation`, `_resolve_planet_collisions`,
//! `FEASIBLE_TOTAL_DEGREES`, `DEFAULT_CLUSTER_CLEARANCE`, the `_WRAP_*` /
//! `_CLEARANCE_*` / `_ORIENTATION_*` iteration bounds).
//!
//! A modern planet cluster is a small upright column of rows — planet glyph,
//! degrees text, sign glyph, minutes text, and an optional marker row — drawn
//! at fixed radii inside its ring. Two neighbouring clusters are therefore two
//! axis-aligned ink boxes, and how much angular separation they need depends on
//! what each one actually draws and on where the pair sits on the wheel: near
//! the top neighbours sit side by side and the ink *widths* must clear, at the
//! sides they stack vertically and the ink *heights* must clear — a much
//! smaller ask for text rows. Clearing either axis suffices, so each row takes
//! the cheaper one; at the diagonal both components shrink and the requirement
//! degrades exactly to the all-orientation worst case,
//! `hypot(widths, heights)`.
//!
//! The row ink reaches come from [`ClusterRowProfile`]
//! (browser-measured tables, same values the renderer draws), the row radii
//! from [`ClusterRowRadii`], and the placement itself is the displacement-optimal
//! least-squares isotonic layout over the PAVA blocks in [`crate::rendering::spreading`]:
//! every cramped run is centred on the true positions of its members, sparse
//! clusters stay exactly where they are, and zodiacal order is preserved.
//!
//! This module is pure geometry: it consumes profiles and angles and returns
//! display angles. It draws nothing itself —
//! [`draw_planet_ring`](crate::rendering::modern_planet_ring::draw_planet_ring) resolves
//! every modern ring through it (single/dual horoscopes, all glyph sizes),
//! so the separations below are live render geometry, not staged data.
//!
//! Numeric fidelity: operation order follows the source line by line, in `f64`.
//! Floating-point sums use compensated accumulation, matching the reference
//! runtime. This includes the convex-search costs: naive summation can choose
//! a different search interval near a flat minimum. Host `sin`/`cos` remain
//! platform-sensitive; the matched macOS reference fixtures require exact
//! display angles rather than concealing differences behind an allowance.

use crate::rendering::charts::MODERN_CENTER;
use crate::rendering::modern_profiles::{
    ClusterRowProfile, MODERN_NATAL_DEGREES_Y, MODERN_NATAL_MINUTES_Y, MODERN_NATAL_PLANET_GLYPH_Y,
    MODERN_NATAL_RX_Y, MODERN_NATAL_SIGN_Y, MODERN_SYN_INNER_DEGREES_Y, MODERN_SYN_INNER_MINUTES_Y,
    MODERN_SYN_INNER_PLANET_GLYPH_Y, MODERN_SYN_INNER_RX_Y, MODERN_SYN_INNER_SIGN_Y,
    MODERN_SYN_OUTER_DEGREES_Y, MODERN_SYN_OUTER_MINUTES_Y, MODERN_SYN_OUTER_PLANET_GLYPH_Y,
    MODERN_SYN_OUTER_RX_Y, MODERN_SYN_OUTER_SIGN_Y,
};

/// Total degrees the resolver may spend on separations around the full circle.
///
/// The 40° of slack keeps the wrap gap comfortably open even at maximum load;
/// with a uniform separation this reproduces the historical `min(sep, 320/n)`
/// cap exactly (scaling `sep` by `320/(n*sep)` IS capping it at `320/n`).
///
/// Port of `draw_modern.FEASIBLE_TOTAL_DEGREES`.
///
/// ```rust
/// use kerykeion_core::rendering::modern_separation::MODERN_FEASIBLE_TOTAL_DEGREES;
/// assert_eq!(MODERN_FEASIBLE_TOTAL_DEGREES, 320.0);
/// ```
pub const MODERN_FEASIBLE_TOTAL_DEGREES: f64 = 320.0;

/// Ink-to-ink air left between neighbouring clusters, in wheel units.
///
/// 0.45 units is ~2.2px in a default 480px chart — visibly apart, not merely
/// non-touching. Calibrated with `scripts/measure_modern_separation.py --mode
/// adversarial`: at 0.35 the worst adversarial pair still came within 0.03
/// units at its worst wheel orientation, 0.45 keeps every measured pair at a
/// quarter unit or more of daylight.
///
/// Port of `draw_modern.DEFAULT_CLUSTER_CLEARANCE`.
///
/// ```rust
/// use kerykeion_core::rendering::modern_separation::MODERN_DEFAULT_CLUSTER_CLEARANCE;
/// assert_eq!(MODERN_DEFAULT_CLUSTER_CLEARANCE, 0.45);
/// ```
pub const MODERN_DEFAULT_CLUSTER_CLEARANCE: f64 = 0.45;

/// Fixed iteration count for the wraparound fallback's 1-D convex search.
///
/// Deterministic and precise far beyond the 1e-6 the placement needs.
///
/// Port of `draw_modern._WRAP_SEARCH_ITERATIONS`.
///
/// ```rust
/// use kerykeion_core::rendering::modern_separation::MODERN_WRAP_SEARCH_ITERATIONS;
/// assert_eq!(MODERN_WRAP_SEARCH_ITERATIONS, 200);
/// ```
pub const MODERN_WRAP_SEARCH_ITERATIONS: usize = 200;

/// Bisection steps for the clearance an over-subscribed wheel can still afford.
///
/// 40 halvings take the interval below a millionth of a wheel unit — far past
/// anything a renderer can draw, and cheap: each step is one pass over the pairs.
///
/// Port of `draw_modern._CLEARANCE_SEARCH_ITERATIONS`.
///
/// ```rust
/// use kerykeion_core::rendering::modern_separation::MODERN_CLEARANCE_SEARCH_ITERATIONS;
/// assert_eq!(MODERN_CLEARANCE_SEARCH_ITERATIONS, 40);
/// ```
pub const MODERN_CLEARANCE_SEARCH_ITERATIONS: usize = 40;

/// Bound on orientation-refinement rounds.
///
/// A pair's separation depends on where it sits on the wheel, which depends on
/// the separations. Requirements only ratchet upward and are capped, so the
/// refinement converges; wide clusters that fan across a quadrant genuinely
/// need several rounds before the orientations stop moving. The bound exists
/// for pathology, not pacing — exiting through it (instead of through
/// convergence) is the failure mode, reported through
/// [`CollisionOutcome::settled`] and the source warning text.
///
/// Port of `draw_modern._ORIENTATION_REFINEMENT_ROUNDS`.
///
/// ```rust
/// use kerykeion_core::rendering::modern_separation::MODERN_ORIENTATION_REFINEMENT_ROUNDS;
/// assert_eq!(MODERN_ORIENTATION_REFINEMENT_ROUNDS, 32);
/// ```
pub const MODERN_ORIENTATION_REFINEMENT_ROUNDS: usize = 32;

/// Radius of each cluster row: `CENTER − y` at the row's anchor.
///
/// The renderer, the content-aware profiles, and these radii must all read the
/// same row positions — which is why the constructors below derive from the
/// same `MODERN_*_Y` constants the profiles and the drawer share, rather than
/// restating the numbers.
///
/// Port of the `row_radii` dict literal in `draw_modern._draw_planet_ring`
/// (`{"glyph": CENTER − glyph_y, ...}`), resolved once per ring.
///
/// ```rust
/// use kerykeion_core::rendering::modern_separation::ClusterRowRadii;
/// let radii = ClusterRowRadii::natal();
/// assert!((radii.glyph - (50.0 - 10.22)).abs() < 1e-12);
/// assert!(radii.glyph > radii.degrees);
/// ```
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClusterRowRadii {
    /// Radius of the planet-glyph row.
    pub glyph: f64,
    /// Radius of the degrees-text row.
    pub degrees: f64,
    /// Radius of the sign-glyph row.
    pub sign: f64,
    /// Radius of the minutes-text row.
    pub minutes: f64,
    /// Radius of the marker row (`"RX"`/`"SR"`/`"SD"`).
    pub rx: f64,
}

impl ClusterRowRadii {
    /// Row radii of the natal (single-wheel) planet ring.
    ///
    /// Port of the natal-ring `row_radii` in `draw_modern._draw_planet_ring`.
    pub fn natal() -> Self {
        Self {
            glyph: MODERN_CENTER - MODERN_NATAL_PLANET_GLYPH_Y,
            degrees: MODERN_CENTER - MODERN_NATAL_DEGREES_Y,
            sign: MODERN_CENTER - MODERN_NATAL_SIGN_Y,
            minutes: MODERN_CENTER - MODERN_NATAL_MINUTES_Y,
            rx: MODERN_CENTER - MODERN_NATAL_RX_Y,
        }
    }

    /// Row radii of the dual-wheel outer ring (second subject).
    ///
    /// Port of the outer-ring `row_radii` in
    /// `draw_modern.draw_modern_dual_horoscope`.
    pub fn dual_outer() -> Self {
        Self {
            glyph: MODERN_CENTER - MODERN_SYN_OUTER_PLANET_GLYPH_Y,
            degrees: MODERN_CENTER - MODERN_SYN_OUTER_DEGREES_Y,
            sign: MODERN_CENTER - MODERN_SYN_OUTER_SIGN_Y,
            minutes: MODERN_CENTER - MODERN_SYN_OUTER_MINUTES_Y,
            rx: MODERN_CENTER - MODERN_SYN_OUTER_RX_Y,
        }
    }

    /// Row radii of the dual-wheel inner ring (first subject).
    ///
    /// Port of the inner-ring `row_radii` in
    /// `draw_modern.draw_modern_dual_horoscope`.
    pub fn dual_inner() -> Self {
        Self {
            glyph: MODERN_CENTER - MODERN_SYN_INNER_PLANET_GLYPH_Y,
            degrees: MODERN_CENTER - MODERN_SYN_INNER_DEGREES_Y,
            sign: MODERN_CENTER - MODERN_SYN_INNER_SIGN_Y,
            minutes: MODERN_CENTER - MODERN_SYN_INNER_MINUTES_Y,
            rx: MODERN_CENTER - MODERN_SYN_INNER_RX_Y,
        }
    }
}

/// One cluster entering the resolver: its true angle plus its drawn ink.
///
/// `profile` is `None` for entries the source never measured — the resolver
/// then falls back to the uniform `min_separation` for every pair touching
/// that entry, exactly like the source entries without a `"row_half_widths"`
/// key. A `None` `row_radii` at the call site has the same effect globally.
///
/// Angles are wheel degrees in `[0, 360)` — the output of
/// [`zodiac_wheel_angle`](crate::rendering::modern_planet_ring::zodiac_wheel_angle) —
/// so the entry normalisation is idempotent. The source sorts the raw
/// angles and normalises at its unwrap/display steps instead, which agrees
/// on in-range inputs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SeparationEntry {
    /// True zodiacal angle of the cluster, in degrees.
    pub angle: f64,
    /// Ink reach of each drawn row, or `None` for the uniform-separation arm.
    pub profile: Option<ClusterRowProfile>,
}

/// One resolved cluster, in ascending true-angle order.
///
/// The source returns the sorted planet dicts (each carrying `display_angle`);
/// the ascending-angle order is therefore part of the contract — it is the
/// order the ring draws the clusters in.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlacedCluster {
    /// Index into the caller's input slice.
    pub source_index: usize,
    /// True angle (normalised to `[0, 360)`), in degrees.
    pub angle: f64,
    /// Display angle after collision resolution, in degrees.
    pub display_angle: f64,
}

/// Outcome of [`resolve_planet_collisions`].
#[derive(Debug, Clone, PartialEq)]
pub struct CollisionOutcome {
    /// Placed clusters in ascending true-angle order.
    pub placed: Vec<PlacedCluster>,
    /// Whether the orientation refinement re-validated its own placement.
    ///
    /// `false` means the last placement was never re-validated against its own
    /// orientations, so some pair may sit tighter than its ink requires — the
    /// failure mode the round bound exists for. The caller owns presentation
    /// of the corresponding convergence warning.
    pub settled: bool,
    /// Clearance the layout was actually solved with, in wheel units.
    ///
    /// Equals the requested clearance unless the wheel was over-subscribed, in
    /// which case the air yields before the positions do: the clearance is
    /// bisected down to the largest value whose total demand still fits in
    /// [`MODERN_FEASIBLE_TOTAL_DEGREES`]. The caller owns presentation of the
    /// corresponding clearance notice.
    pub effective_clearance: f64,
}

/// Degrees a specific pair needs, where it actually sits, so no ink touches.
///
/// Each row contributes the cheaper of its horizontal (`widths`) and vertical
/// (`heights`) separation at `pair_mid_angle`; the pair takes the maximum over
/// rows, capped at `ceiling` (the measured always-safe separation). Rows
/// present in only one profile (e.g. the marker row of a direct neighbour next
/// to a retrograde one) are skipped, like the source.
///
/// Port of `draw_modern._pair_required_separation`.
///
/// # Examples
///
/// ```rust
/// use kerykeion_core::rendering::modern_profiles::ClusterRowProfile;
/// use kerykeion_core::rendering::modern_separation::{ClusterRowRadii, pair_required_separation};
/// let profile = ClusterRowProfile {
///     glyph: (2.0, 2.0),
///     degrees: (1.5, 1.0),
///     sign: (1.0, 1.0),
///     minutes: (1.5, 1.0),
///     rx: None,
/// };
/// let needed = pair_required_separation(&profile, &profile, 0.0, &ClusterRowRadii::natal(), 0.45, 7.75).unwrap();
/// assert!(needed > 0.0 && needed <= 7.75);
/// ```
/// # Errors
///
/// Propagates the shared native numeric, math-domain and indexing errors at
/// the consumed source stage; no saturating conversion or silent clamp is used.
pub fn pair_required_separation(
    first_profile: &ClusterRowProfile,
    second_profile: &ClusterRowProfile,
    pair_mid_angle: f64,
    row_radii: &ClusterRowRadii,
    clearance: f64,
    ceiling: f64,
) -> Result<f64, crate::rendering::aspect_grids::AspectListError> {
    use crate::rendering::aspect_grids::AspectListError as Error;
    let radians = pair_mid_angle.to_radians();
    if radians.is_infinite() {
        return Err(Error::Value("math domain error"));
    }
    let horizontal = radians.sin().abs();
    let vertical = radians.cos().abs();
    let mut required = 0.0;
    for (first, second, radius) in [
        (
            Some(first_profile.glyph),
            Some(second_profile.glyph),
            row_radii.glyph,
        ),
        (
            Some(first_profile.degrees),
            Some(second_profile.degrees),
            row_radii.degrees,
        ),
        (
            Some(first_profile.sign),
            Some(second_profile.sign),
            row_radii.sign,
        ),
        (
            Some(first_profile.minutes),
            Some(second_profile.minutes),
            row_radii.minutes,
        ),
        (first_profile.rx, second_profile.rx, row_radii.rx),
    ] {
        let (Some(first), Some(second)) = (first, second) else {
            continue;
        };
        let width = first.0 + second.0 + clearance;
        let height = first.1 + second.1 + clearance;
        let arc = radius * std::f64::consts::PI / 180.0;
        let mut option = None;
        if horizontal > 1e-9 {
            option = Some(separation_quotient(width, arc * horizontal)?);
        }
        if vertical > 1e-9 {
            let next = separation_quotient(height, arc * vertical)?;
            option = Some(match option {
                Some(first) if next.partial_cmp(&first) != Some(std::cmp::Ordering::Less) => first,
                _ => next,
            });
        }
        let option = option.ok_or(Error::Value("min() arg is an empty sequence"))?;
        if option > required {
            required = option;
        }
    }
    Ok(if required < ceiling {
        required
    } else {
        ceiling
    })
}

/// Resolve collisions between planet clusters by spreading cramped planets.
///
/// When planets are too close together, their display positions are spread
/// apart while maintaining tether lines to their true positions. Each planet
/// lands as close to its true position as the separations allow: cramped runs
/// are centred on their true positions and spread both ways, never smeared
/// forward.
///
/// How much separation a pair needs depends on what the two clusters draw.
/// When `row_radii` is given and both entries carry a profile, each adjacent
/// pair reserves just enough arc for its own ink plus `clearance` — capped at
/// `min_separation`, which the measurement harness proved sufficient for the
/// widest content possible. Entries without profiles, or a `None` `row_radii`,
/// fall back to the uniform `min_separation` everywhere.
///
/// The circle is cut at the largest gap of the *true* angles and the layout is
/// a least-squares isotonic fit; a pair's requirement depends on where it sits
/// but where it sits depends on the requirements, so the fixed point is solved
/// by refinement — place, re-evaluate at the placed positions, repeat — with a
/// ratchet (requirements only grow, capped at `min_separation`) so the loop
/// provably converges. The exit is verification-shaped on purpose: a placement
/// is only accepted after a re-evaluation at its own orientations demanded
/// nothing new, reported through [`CollisionOutcome::settled`].
///
/// `min_separation` is both the fallback separation and the ceiling for
/// content-derived separations; pass
/// [`MODERN_PLANET_MIN_SEPARATION`](crate::rendering::modern_profiles::MODERN_PLANET_MIN_SEPARATION)
/// for the
/// natal ring (or the dual-ring equivalents from
/// [`crate::rendering::modern_profiles`]). The returned clusters are sorted by ascending
/// true angle, like the source.
///
/// Empty input resolves to no clusters (settled, clearance untouched) and a
/// single entry keeps its true angle verbatim, like the source's early
/// returns. Settlement is verified against a `1e-3` degree re-evaluation
/// slack, like the source.
///
/// Port of `draw_modern._resolve_planet_collisions`.
///
/// # Examples
///
/// ```rust
/// use kerykeion_core::rendering::modern_profiles::ClusterRowProfile;
/// use kerykeion_core::rendering::modern_profiles::MODERN_PLANET_MIN_SEPARATION;
/// use kerykeion_core::rendering::modern_separation::{
///     ClusterRowRadii, SeparationEntry, MODERN_DEFAULT_CLUSTER_CLEARANCE,
///     resolve_planet_collisions,
/// };
/// let profile = ClusterRowProfile {
///     glyph: (2.0, 2.0),
///     degrees: (1.5, 1.0),
///     sign: (1.0, 1.0),
///     minutes: (1.5, 1.0),
///     rx: None,
/// };
/// let entries = vec![
///     SeparationEntry { angle: 0.0, profile: Some(profile) },
///     SeparationEntry { angle: 180.0, profile: Some(profile) },
/// ];
/// let outcome = resolve_planet_collisions(
///     &entries,
///     MODERN_PLANET_MIN_SEPARATION,
///     Some(&ClusterRowRadii::natal()),
///     MODERN_DEFAULT_CLUSTER_CLEARANCE,
/// ).unwrap();
/// assert!(outcome.settled);
/// assert_eq!(outcome.effective_clearance, MODERN_DEFAULT_CLUSTER_CLEARANCE);
/// assert_eq!(outcome.placed.len(), 2);
/// ```
/// # Errors
///
/// Propagates the shared native numeric, math-domain and indexing errors at
/// the consumed source stage; no saturating conversion or silent clamp is used.
pub fn resolve_planet_collisions(
    entries: &[SeparationEntry],
    min_separation: f64,
    row_radii: Option<&ClusterRowRadii>,
    clearance: f64,
) -> Result<CollisionOutcome, crate::rendering::aspect_grids::AspectListError> {
    use crate::foundation::angles::normalize_degree;
    use std::cmp::Ordering;
    let count = entries.len();
    let mut sorted = (0..count).collect::<Vec<_>>();
    sorted.sort_by(|first, second| {
        entries[*first]
            .angle
            .partial_cmp(&entries[*second].angle)
            .unwrap_or(Ordering::Equal)
    });
    if count < 2 {
        return Ok(CollisionOutcome {
            placed: sorted
                .into_iter()
                .map(|source_index| PlacedCluster {
                    source_index,
                    angle: entries[source_index].angle,
                    display_angle: entries[source_index].angle,
                })
                .collect(),
            settled: true,
            effective_clearance: clearance,
        });
    }
    let mut best_gap = -1.0;
    let mut best_gap_position = 0;
    for index in 0..count {
        let gap = normalize_degree(
            entries[sorted[(index + 1) % count]].angle - entries[sorted[index]].angle,
        );
        if gap > best_gap {
            best_gap = gap;
            best_gap_position = index;
        }
    }
    let start = (best_gap_position + 1) % count;
    let ordered = (0..count)
        .map(|index| sorted[(start + index) % count])
        .collect::<Vec<_>>();
    let base = entries[ordered[0]].angle;
    let mut unwrapped = Vec::with_capacity(count);
    unwrapped.push(base);
    unwrapped.extend(
        ordered[1..]
            .iter()
            .map(|index| base + normalize_degree(entries[*index].angle - base)),
    );
    let mut mid_angles = pair_mid_angles(&unwrapped);
    let demands = |mid_angles: &[f64],
                   air: f64|
     -> Result<Vec<f64>, crate::rendering::aspect_grids::AspectListError> {
        (0..count)
            .map(|index| {
                match (
                    row_radii,
                    entries[ordered[index]].profile,
                    entries[ordered[(index + 1) % count]].profile,
                ) {
                    (Some(radii), Some(first), Some(second)) => pair_required_separation(
                        &first,
                        &second,
                        mid_angles[index],
                        radii,
                        air,
                        min_separation,
                    ),
                    _ => Ok(min_separation),
                }
            })
            .collect()
    };
    let total_demand = |air: f64| -> Result<f64, crate::rendering::aspect_grids::AspectListError> {
        let values = demands(&mid_angles, air)?;
        Ok(
            crate::rendering::spreading::compensated_sum(values[..count - 1].iter().copied())
                + values[count - 1],
        )
    };
    let mut effective_clearance = clearance;
    if row_radii.is_some() && total_demand(clearance)? > MODERN_FEASIBLE_TOTAL_DEGREES {
        let mut too_much = clearance;
        let mut enough = 0.0;
        for _ in 0..MODERN_CLEARANCE_SEARCH_ITERATIONS {
            let trial = (enough + too_much) / 2.0;
            if total_demand(trial)? > MODERN_FEASIBLE_TOTAL_DEGREES {
                too_much = trial;
            } else {
                enough = trial;
            }
        }
        effective_clearance = enough;
    }
    let mut requirements = demands(&mid_angles, effective_clearance)?;
    let mut settled = false;
    let mut display = Vec::new();
    for _ in 0..MODERN_ORIENTATION_REFINEMENT_ROUNDS {
        display = place_clusters(
            &unwrapped,
            &requirements[..count - 1],
            requirements[count - 1],
        )?;
        mid_angles = pair_mid_angles(&display);
        let refined = demands(&mid_angles, effective_clearance)?
            .into_iter()
            .zip(&requirements)
            .map(|(next, current)| if next > *current { next } else { *current })
            .collect::<Vec<_>>();
        settled = refined[count - 1] <= requirements[count - 1] + 1e-3
            && refined[..count - 1]
                .iter()
                .zip(&requirements[..count - 1])
                .all(|(new, old)| *new <= *old + 1e-3);
        requirements = refined;
        if settled {
            break;
        }
    }
    let mut displays = vec![0.0; count];
    for (index, value) in ordered.iter().zip(display) {
        displays[*index] = normalize_degree(value);
    }
    Ok(CollisionOutcome {
        placed: sorted
            .into_iter()
            .map(|source_index| PlacedCluster {
                source_index,
                angle: entries[source_index].angle,
                display_angle: displays[source_index],
            })
            .collect(),
        settled,
        effective_clearance,
    })
}

/// Checked division keeps the existing zero-radius error owner.
fn separation_quotient(
    value: f64,
    divisor: f64,
) -> Result<f64, crate::rendering::aspect_grids::AspectListError> {
    if divisor == 0.0 {
        return Err(
            crate::rendering::aspect_grids::AspectListError::ZeroDivision("float division by zero"),
        );
    }
    Ok(value / divisor)
}

/// Midpoint of every adjacent pair, with the wrap pair last.
fn pair_mid_angles(positions: &[f64]) -> Vec<f64> {
    let mut result = positions
        .windows(2)
        .map(|pair| (pair[0] + pair[1]) / 2.0)
        .collect::<Vec<_>>();
    let last = positions[positions.len() - 1];
    result.push(last + crate::foundation::angles::normalize_degree(positions[0] - last) / 2.0);
    result
}

/// Place the same isotonic blocks within the original circular window.
fn place_clusters(
    positions: &[f64],
    pair_separations: &[f64],
    mut wrap_separation: f64,
) -> Result<Vec<f64>, crate::rendering::aspect_grids::AspectListError> {
    let mut pair_separations = pair_separations.to_vec();
    let total = crate::rendering::spreading::compensated_sum(pair_separations.iter().copied())
        + wrap_separation;
    if total > MODERN_FEASIBLE_TOTAL_DEGREES {
        let scale = MODERN_FEASIBLE_TOTAL_DEGREES / total;
        for separation in &mut pair_separations {
            *separation *= scale;
        }
        wrap_separation *= scale;
    }
    let mut reserved = Vec::with_capacity(positions.len());
    reserved.push(0.0);
    for separation in &pair_separations {
        reserved.push(reserved[reserved.len() - 1] + separation);
    }
    let deflated = positions
        .iter()
        .zip(&reserved)
        .map(|(position, reserved)| position - reserved)
        .collect::<Vec<_>>();
    let blocks = crate::rendering::spreading::isotonic_blocks(&deflated)?;
    let mut fitted = Vec::with_capacity(positions.len());
    for (mean, size) in &blocks {
        fitted.extend(std::iter::repeat_n(*mean, *size));
    }
    let width = (360.0 - wrap_separation) - reserved[reserved.len() - 1];
    if fitted[fitted.len() - 1] - fitted[0] > width {
        let mut low = deflated
            .iter()
            .copied()
            .reduce(|a, b| if b < a { b } else { a })
            .expect("nonempty positions")
            - width;
        let mut high = deflated
            .iter()
            .copied()
            .reduce(|a, b| if b > a { b } else { a })
            .expect("nonempty positions");
        for _ in 0..MODERN_WRAP_SEARCH_ITERATIONS {
            let step = (high - low) / 3.0;
            if window_cost(&fitted, &deflated, low + step, width)?
                <= window_cost(&fitted, &deflated, high - step, width)?
            {
                high -= step;
            } else {
                low += step;
            }
        }
        let start = (low + high) / 2.0;
        for value in &mut fitted {
            *value = clip_window(*value, start, start + width);
        }
    }
    let mut display = fitted
        .iter()
        .zip(&reserved)
        .map(|(fitted, reserved)| fitted + reserved)
        .collect::<Vec<_>>();
    let mut block_start = 0;
    for (mean, size) in blocks {
        if size == 1 && fitted[block_start] == mean {
            display[block_start] = positions[block_start];
        }
        block_start += size;
    }
    for index in 1..display.len() {
        let minimum = display[index - 1] + pair_separations[index - 1];
        if display[index] < minimum {
            display[index] = minimum;
        }
    }
    Ok(display)
}

fn clip_window(value: f64, start: f64, end: f64) -> f64 {
    let lower = if start > value { start } else { value };
    if end < lower { end } else { lower }
}

fn window_cost(
    fitted: &[f64],
    deflated: &[f64],
    start: f64,
    width: f64,
) -> Result<f64, crate::rendering::aspect_grids::AspectListError> {
    let values = fitted
        .iter()
        .zip(deflated)
        .map(|(fitted, deflated)| {
            crate::rendering::info_rows::fitting::power(
                clip_window(*fitted, start, start + width) - deflated,
                2.0,
            )
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(crate::rendering::spreading::compensated_sum(values))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rendering::modern_profiles::MODERN_PLANET_MIN_SEPARATION;

    fn unit_profile() -> ClusterRowProfile {
        ClusterRowProfile {
            glyph: (2.0, 2.0),
            degrees: (1.5, 1.0),
            sign: (1.0, 1.0),
            minutes: (1.5, 1.0),
            rx: None,
        }
    }

    #[test]
    fn pair_separation_is_capped_by_ceiling() {
        let profile = unit_profile();
        let radii = ClusterRowRadii::natal();
        // Identical wide clusters head-on at the top of the wheel.
        let needed = pair_required_separation(&profile, &profile, 0.0, &radii, 0.45, 7.75).unwrap();
        assert!(needed > 0.0 && needed <= 7.75);
    }

    #[test]
    fn pair_separation_width_axis_asks_more_than_height_axis() {
        // At mid-angle 90° neighbours separate along the screen x-axis and
        // the (wider) ink widths bind; at 0° they separate along the y-axis
        // and the (shorter) ink heights bind. Text rows are wider than tall,
        // so the width axis asks more.
        let profile = unit_profile();
        let radii = ClusterRowRadii::natal();
        let across =
            pair_required_separation(&profile, &profile, 90.0, &radii, 0.45, 7.75).unwrap();
        let along = pair_required_separation(&profile, &profile, 0.0, &radii, 0.45, 7.75).unwrap();
        assert!(across > along);
    }

    #[test]
    fn pair_separation_skips_lonely_marker_row() {
        let plain = unit_profile();
        let retro = ClusterRowProfile {
            rx: Some((1.2, 0.8)),
            ..plain
        };
        let radii = ClusterRowRadii::natal();
        let with_marker =
            pair_required_separation(&retro, &retro, 0.0, &radii, 0.45, 7.75).unwrap();
        let mixed = pair_required_separation(&retro, &plain, 0.0, &radii, 0.45, 7.75).unwrap();
        // The mixed pair cannot reserve a row only one side draws.
        assert!(mixed <= with_marker);
    }

    #[test]
    fn comfortable_wheel_stays_verbatim() {
        let profile = unit_profile();
        let entries = vec![
            SeparationEntry {
                angle: 0.0,
                profile: Some(profile),
            },
            SeparationEntry {
                angle: 120.0,
                profile: Some(profile),
            },
            SeparationEntry {
                angle: 240.0,
                profile: Some(profile),
            },
        ];
        let outcome = resolve_planet_collisions(
            &entries,
            MODERN_PLANET_MIN_SEPARATION,
            Some(&ClusterRowRadii::natal()),
            MODERN_DEFAULT_CLUSTER_CLEARANCE,
        )
        .unwrap();
        assert!(outcome.settled);
        assert_eq!(
            outcome.effective_clearance,
            MODERN_DEFAULT_CLUSTER_CLEARANCE
        );
        for cluster in &outcome.placed {
            assert!((cluster.display_angle - cluster.angle).abs() < 1e-9);
        }
    }

    #[test]
    fn tight_pair_is_centred_not_pushed_forward() {
        let profile = unit_profile();
        let entries = vec![
            SeparationEntry {
                angle: 10.0,
                profile: Some(profile),
            },
            SeparationEntry {
                angle: 12.0,
                profile: Some(profile),
            },
            SeparationEntry {
                angle: 200.0,
                profile: Some(profile),
            },
        ];
        let outcome = resolve_planet_collisions(
            &entries,
            MODERN_PLANET_MIN_SEPARATION,
            Some(&ClusterRowRadii::natal()),
            MODERN_DEFAULT_CLUSTER_CLEARANCE,
        )
        .unwrap();
        assert!(outcome.settled);
        // Ascending-angle order with the far planet untouched.
        assert_eq!(outcome.placed.len(), 3);
        assert!((outcome.placed[2].display_angle - 200.0).abs() < 1e-9);
        // The cramped run is centred: midpoint preserved near 11°.
        let mid = (outcome.placed[0].display_angle + outcome.placed[1].display_angle) / 2.0;
        assert!((mid - 11.0).abs() < 1.0);
        let gap = outcome.placed[1].display_angle - outcome.placed[0].display_angle;
        assert!(gap > 0.0);
    }

    #[test]
    fn empty_and_singleton_are_identity() {
        let outcome = resolve_planet_collisions(
            &[],
            MODERN_PLANET_MIN_SEPARATION,
            Some(&ClusterRowRadii::natal()),
            MODERN_DEFAULT_CLUSTER_CLEARANCE,
        )
        .unwrap();
        assert!(outcome.placed.is_empty() && outcome.settled);
        let entries = vec![SeparationEntry {
            angle: 300.0,
            profile: None,
        }];
        let outcome =
            resolve_planet_collisions(&entries, MODERN_PLANET_MIN_SEPARATION, None, 0.45).unwrap();
        assert_eq!(outcome.placed.len(), 1);
        assert!((outcome.placed[0].display_angle - 300.0).abs() < 1e-12);
    }

    #[test]
    fn row_radii_derive_from_shared_row_constants() {
        let natal = ClusterRowRadii::natal();
        assert!((natal.glyph - (MODERN_CENTER - MODERN_NATAL_PLANET_GLYPH_Y)).abs() < 1e-12);
        assert!(natal.glyph > natal.degrees && natal.degrees > natal.sign);
        let outer = ClusterRowRadii::dual_outer();
        let inner = ClusterRowRadii::dual_inner();
        // Same block, translated between the rings — not mirrored: the inner
        // rows sit 14.0 further in, plus the 0.30 the inner glyph yields to
        // its tether.
        assert!((outer.glyph - inner.glyph - 14.30).abs() < 1e-9);
    }
}
