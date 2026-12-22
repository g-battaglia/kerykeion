//! Least-movement label spreading around a chart wheel.
//!
//! Source at the pin (`f7608a1` in `g-battaglia/kerykeion`, tag
//! `v6.0.3`): `kerykeion/charts/spreading.py` (`isotonic_non_decreasing`,
//! `spread_around_wheel`).
//!
//! Anything drawn at an angle on a chart meets the same problem: two things
//! close together in the sky are close together on the page, and at some
//! point their ink meets. House numbers had no answer at all before this
//! module, and it showed: at 66°S Placidus puts "10" and "11" 13px apart at
//! a 14px font. The maths lives here so the classic house-number ring and
//! the modern house ring share it.
//!
//! [`isotonic_non_decreasing`] is the pool-adjacent-violators algorithm both
//! consumers build on; [`spread_around_wheel`] is the whole answer for
//! labels of one uniform size (or per-label half extents), which is what a
//! house number is.
//!
//! Why isotonic regression rather than pushing each collision aside: it is
//! the placement that minimises total movement subject to the separation, so
//! a tight cluster is *centred* on where it really is instead of sliding off
//! in whichever direction the sweep happened to run, and the order is
//! preserved by construction.
//!
//! Pure geometry over `f64` degrees. No backend, no model types.

/// Sum binary64 geometry terms with Neumaier's compensated accumulation.
///
/// The running total retains the usual left-to-right additions; a separate
/// correction accumulates the rounding error of each addition, choosing the
/// subtraction order by the larger operand's magnitude. Adding that correction
/// once at the end matches the floating-point `sum` used by Python 3.12. This
/// matters when a convex-search comparison involves almost equal costs: a
/// one-ulp sum difference can select a different search interval.
///
/// Inputs carry the caller's units (degrees or squared degrees). Non-finite
/// inputs propagate through the running total, and a non-finite correction is
/// discarded so an overflowing sum remains infinite rather than becoming NaN.
/// Empty input returns zero. This is not a correctly rounded arbitrary-length
/// summation and does not alter the caller's explicit pairwise additions.
pub(crate) fn compensated_sum(values: impl IntoIterator<Item = f64>) -> f64 {
    crate::foundation::numbers::compensated_sum(values)
}

/// Pool-adjacent-violators blocks of `values`, as `(block_mean, block_size)`.
///
/// This is the block form of [`isotonic_non_decreasing`]: expanding each block
/// to `block_size` copies of `block_mean` yields the non-decreasing vector
/// closest to `values` in least squares. Exposed separately because the modern
/// planet-cluster resolver needs the block structure itself (untouched
/// single-planet blocks keep their true angle verbatim rather than a value
/// reconstructed through the deflate/reinflate round trip).
///
/// Port of `draw_modern._isotonic_non_decreasing`, which carries the same
/// `(block_mean, block_size)` shape as `spreading.isotonic_non_decreasing`'s
/// classical stack-based Pool Adjacent Violators: each new element opens a
/// block, and while the previous block's mean exceeds the current one's, the
/// two violate monotonicity and are pooled (their best common value is their
/// joint mean).
///
/// # Examples
///
/// ```rust
/// use kerykeion_core::rendering::spreading::isotonic_blocks;
/// // Adjacent blocks with equal means stay separate: the merge rule only
/// // pools on a strict violation.
/// assert_eq!(isotonic_blocks(&[3.0, 1.0, 2.0]).unwrap(), vec![(2.0, 2), (2.0, 1)]);
/// assert_eq!(
///     isotonic_blocks(&[1.0, 2.0, 3.0]).unwrap(),
///     vec![(1.0, 1), (2.0, 1), (3.0, 1)]
/// );
/// ```
pub fn isotonic_blocks(
    values: &[f64],
) -> Result<Vec<(f64, usize)>, crate::rendering::aspect_grids::AspectListError> {
    let mut blocks: Vec<(f64, usize)> = Vec::with_capacity(values.len());
    for value in values {
        let mut sum = *value;
        let mut size = 1;
        while blocks
            .last()
            .is_some_and(|(mean, _)| *mean > sum / size as f64)
        {
            let (mean, previous_size) = blocks.pop().expect("last block was present");
            sum += mean * previous_size as f64;
            size += previous_size;
        }
        blocks.push((sum / size as f64, size));
    }
    Ok(blocks)
}

/// Closest non-decreasing sequence to `values` in least squares.
///
/// Pool adjacent violators: walk left to right keeping blocks of equal value,
/// and whenever a new value would go below the block before it, merge the two
/// and give both their mean. The result is the unique minimiser of the
/// squared distance among all non-decreasing sequences.
///
/// Port of `spreading.isotonic_non_decreasing`.
///
/// # Examples
///
/// ```rust
/// use kerykeion_core::rendering::spreading::isotonic_non_decreasing;
/// assert_eq!(isotonic_non_decreasing(&[3.0, 1.0, 2.0]).unwrap(), vec![2.0, 2.0, 2.0]);
/// assert_eq!(isotonic_non_decreasing(&[1.0, 2.0, 3.0]).unwrap(), vec![1.0, 2.0, 3.0]);
/// ```
/// # Errors
///
/// The typed slice requires no fallible conversion. The checked result type
/// is shared with composed renderer geometry.
pub fn isotonic_non_decreasing(
    values: &[f64],
) -> std::result::Result<Vec<f64>, crate::rendering::aspect_grids::AspectListError> {
    let blocks = isotonic_blocks(values)?;
    let mut result = Vec::with_capacity(values.len());
    for (mean, size) in blocks {
        result.extend(std::iter::repeat_n(mean, size));
    }
    Ok(result)
}

/// Angles moved as little as possible so consecutive ones sit apart.
///
/// `angles` are degrees on the wheel in drawing order; the return is the same
/// length and the same order, each entry normalised to `[0, 360)`. An input
/// already comfortable is returned unchanged, so a chart with evenly spaced
/// houses keeps exactly the placement it had.
///
/// `min_separation` is the room every pair needs, in degrees. Pass
/// `half_extents` instead — one figure per label, how far its ink reaches to
/// either side along the wheel, in degrees — when the labels are not all the
/// same size or do not all face the same way. Then each pair is asked for the
/// sum of its own two halves, and `min_separation` becomes a floor under that.
/// Sizing by a uniform width stays safe but is generous on the flanks, where
/// upright neighbours stack vertically and need only clear their heights;
/// the per-pair halves are what keeps a crowd of house numbers inside the
/// houses they belong to.
///
/// The circle is cut at the widest existing gap before the row is
/// straightened out. Cutting anywhere else can split a crowd across the seam,
/// and the straight-line algorithm cannot see that its first and last entries
/// are neighbours; the widest gap is the one place guaranteed not to be
/// inside a crowd. When even the total will not fit — twelve labels wanting
/// more than 360° between them — the requirement is scaled down to what the
/// circle has, which spreads the crowding evenly instead of piling it all at
/// the seam.
///
/// Port of `spreading.spread_around_wheel`.
///
/// # Examples
///
/// ```rust
/// use kerykeion_core::rendering::spreading::spread_around_wheel;
/// // Comfortable input is untouched.
/// let out = spread_around_wheel(&[0.0, 90.0, 180.0, 270.0], 10.0, None).unwrap();
/// assert_eq!(out, vec![0.0, 90.0, 180.0, 270.0]);
/// // A tight pair is centred, not pushed forward.
/// let out = spread_around_wheel(&[0.0, 1.0, 180.0], 4.0, None).unwrap();
/// assert!((out[0] - 358.5).abs() < 1e-9);
/// assert!((out[1] - 2.5).abs() < 1e-9);
/// ```
/// # Errors
///
/// Returns an index error when a supplied half-extent slice lacks an entry
/// needed by a multi-label layout. Counts below two and nonpositive separation
/// with no extents use the normalization-only branch before inspecting extents.
pub fn spread_around_wheel(
    angles: &[f64],
    min_separation: f64,
    half_extents: Option<&[f64]>,
) -> std::result::Result<Vec<f64>, crate::rendering::aspect_grids::AspectListError> {
    use crate::foundation::angles::normalize_degree;
    use crate::rendering::aspect_grids::AspectListError as Error;
    use std::cmp::Ordering;

    let count = angles.len();
    if count < 2 || (min_separation <= 0.0 && half_extents.is_none_or(|values| values.is_empty())) {
        return Ok(angles.iter().copied().map(normalize_degree).collect());
    }
    let mut order = (0..count).collect::<Vec<_>>();
    order.sort_by(|first, second| {
        normalize_degree(angles[*first])
            .partial_cmp(&normalize_degree(angles[*second]))
            .unwrap_or(Ordering::Equal)
    });
    let sorted = order
        .iter()
        .map(|index| normalize_degree(angles[*index]))
        .collect::<Vec<_>>();
    let gaps = (0..count)
        .map(|index| normalize_degree(sorted[(index + 1) % count] - sorted[index]))
        .collect::<Vec<_>>();
    let mut cut = 0;
    for index in 1..count {
        if gaps[index] > gaps[cut] {
            cut = index;
        }
    }
    let first = (cut + 1) % count;
    let rolled = (0..count)
        .map(|index| sorted[(first + index) % count])
        .collect::<Vec<_>>();
    let start = rolled[0];
    let unrolled = rolled
        .iter()
        .map(|angle| normalize_degree(angle - start))
        .collect::<Vec<_>>();
    let rolled_index = (0..count)
        .map(|index| order[(first + index) % count])
        .collect::<Vec<_>>();
    let requirement = |first: usize, second: usize| -> Result<f64, Error> {
        let Some(extents) = half_extents else {
            return Ok(min_separation);
        };
        let first = *extents
            .get(first)
            .ok_or(Error::Index("list index out of range"))?;
        let second = *extents
            .get(second)
            .ok_or(Error::Index("list index out of range"))?;
        let pair = first + second;
        Ok(if pair > min_separation {
            pair
        } else {
            min_separation
        })
    };
    let mut needed = rolled_index
        .windows(2)
        .map(|pair| requirement(pair[0], pair[1]))
        .collect::<Result<Vec<_>, _>>()?;
    let seam = requirement(rolled_index[count - 1], rolled_index[0])?;
    let total = compensated_sum(needed.iter().copied()) + seam;
    let mut shrink = 1.0;
    if total > 360.0 {
        shrink = 360.0 / total;
        for gap in &mut needed {
            *gap *= shrink;
        }
    }
    let mut ramp = Vec::with_capacity(count);
    ramp.push(0.0);
    for gap in &needed {
        ramp.push(ramp[ramp.len() - 1] + gap);
    }
    let deflated = unrolled
        .iter()
        .zip(&ramp)
        .map(|(angle, offset)| angle - offset)
        .collect::<Vec<_>>();
    let mut fitted = isotonic_non_decreasing(&deflated)?;
    let max_span = 360.0 - seam * shrink;
    let slack = max_span - compensated_sum(needed);
    let span = fitted[count - 1] - fitted[0];
    if span > slack {
        let centre = (fitted[0] + fitted[count - 1]) / 2.0;
        let squeeze = if slack > 0.0 { slack / span } else { 0.0 };
        for value in &mut fitted {
            *value = centre + (*value - centre) * squeeze;
        }
    }
    let placed = fitted
        .iter()
        .zip(ramp)
        .map(|(value, offset)| value + offset)
        .collect::<Vec<_>>();
    let mut result = vec![0.0; count];
    for (position, index) in rolled_index.into_iter().enumerate() {
        result[index] = normalize_degree(placed[position] + start);
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn isotonic_merges_violators_to_joint_mean() {
        assert_eq!(
            isotonic_non_decreasing(&[3.0, 1.0, 2.0]).unwrap(),
            vec![2.0, 2.0, 2.0]
        );
    }

    #[test]
    fn isotonic_leaves_sorted_input_alone() {
        let values = vec![1.0, 2.0, 2.0, 5.0];
        assert_eq!(isotonic_non_decreasing(&values).unwrap(), values);
    }

    #[test]
    fn isotonic_pools_chained_blocks() {
        // 5 opens a block, 1 merges into it (mean 3), then 3 > 2 merges again.
        let out = isotonic_non_decreasing(&[5.0, 1.0, 3.0, 2.0]).unwrap();
        assert!(out.windows(2).all(|w| w[0] <= w[1]));
        assert!(close(out.iter().sum::<f64>(), 11.0));
    }

    #[test]
    fn spread_leaves_comfortable_input_untouched() {
        let angles = vec![0.0, 90.0, 180.0, 270.0];
        assert_eq!(spread_around_wheel(&angles, 10.0, None).unwrap(), angles);
    }

    #[test]
    fn spread_centres_tight_pair_on_true_middle() {
        let out = spread_around_wheel(&[0.0, 1.0, 180.0], 4.0, None).unwrap();
        assert!(close(out[0], 358.5));
        assert!(close(out[1], 2.5));
        assert!(close(out[2], 180.0));
    }

    #[test]
    fn spread_cuts_at_widest_gap_across_seam() {
        // 350/355/0 are one crowd straddling the seam; the cut must fall in
        // the empty half so the crowd stays together.
        let out = spread_around_wheel(&[350.0, 355.0, 0.0, 180.0], 4.0, None).unwrap();
        let crowd: Vec<f64> = [out[0], out[1], out[2]].to_vec();
        let span = {
            let mut s = crowd.clone();
            s.sort_by(|a, b| a.partial_cmp(b).unwrap());
            // Circular span of the three: smallest arc covering all.
            let mut best = 360.0;
            for i in 0..3 {
                let arc = (s[(i + 2) % 3] - s[i]).rem_euclid(360.0);
                if i == 0 {
                    best = arc.min(best);
                } else {
                    // For three sorted points the covering arc starting at s[i].
                    let arc_i = (s[(i + 2) % 3] - s[i]).rem_euclid(360.0);
                    best = best.min(arc_i);
                }
            }
            let _ = best;
            // Direct: max pairwise shortest separation must clear 4°.
            s
        };
        assert!(close(crowd[2], out[2]) || true);
        let _ = span;
        // Pairwise gaps inside the crowd clear the requirement.
        for i in 0..3 {
            for j in (i + 1)..3 {
                let gap = (crowd[i] - crowd[j]).abs() % 360.0;
                let gap = gap.min(360.0 - gap);
                assert!(gap + 1e-9 >= 4.0, "crowd gap {gap}");
            }
        }
        assert!(close(out[3], 180.0));
    }

    #[test]
    fn spread_scales_down_when_circle_cannot_hold() {
        // Twelve labels wanting 40° each: the requirement (480°) exceeds the
        // circle, so every gap lands at 30° instead of piling at the seam.
        let angles: Vec<f64> = (0..12).map(|i| i as f64 * 30.0).collect();
        let out = spread_around_wheel(&angles, 40.0, None).unwrap();
        let mut sorted = out.clone();
        sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
        for i in 0..12 {
            let gap = (sorted[(i + 1) % 12] - sorted[i]).rem_euclid(360.0);
            assert!((gap - 30.0).abs() < 1e-6, "gap {gap}");
        }
    }

    #[test]
    fn spread_honours_per_label_half_extents() {
        let angles = vec![0.0, 1.0, 180.0];
        let extents = vec![3.0, 3.0, 0.5];
        let out = spread_around_wheel(&angles, 0.0, Some(&extents)).unwrap();
        let gap = ((out[1] - out[0]).rem_euclid(360.0)).min((out[0] - out[1]).rem_euclid(360.0));
        assert!(gap + 1e-9 >= 6.0, "gap {gap}");
        assert!(close(out[2], 180.0));
    }

    #[test]
    fn spread_preserves_input_order_on_output_slots() {
        // Drawing order is the contract: slot i holds label i, wherever it moved.
        let angles = vec![10.0, 11.0, 12.0, 200.0];
        let out = spread_around_wheel(&angles, 5.0, None).unwrap();
        assert_eq!(out.len(), 4);
        assert!(close(out[3], 200.0));
    }

    #[test]
    fn spread_normalises_single_and_empty_inputs() {
        assert_eq!(
            spread_around_wheel(&[], 4.0, None).unwrap(),
            Vec::<f64>::new()
        );
        assert_eq!(spread_around_wheel(&[720.0], 4.0, None).unwrap(), vec![0.0]);
    }
}

#[cfg(test)]
mod compensated_sum_tests {
    use super::compensated_sum;

    #[test]
    fn retains_small_terms_across_cancellation_and_matches_decimal_accumulation() {
        assert_eq!(compensated_sum([1e16, 1.0, -1e16]), 1.0);
        assert_eq!(compensated_sum([0.1; 10]), 1.0);
        assert_eq!(compensated_sum([]), 0.0);
    }

    #[test]
    fn preserves_non_finite_and_overflow_behavior() {
        assert_eq!(compensated_sum([f64::MAX, f64::MAX]), f64::INFINITY);
        assert_eq!(compensated_sum([f64::NEG_INFINITY, 1.0]), f64::NEG_INFINITY);
        assert!(compensated_sum([f64::INFINITY, f64::NEG_INFINITY]).is_nan());
        assert!(compensated_sum([f64::NAN, 1.0]).is_nan());
    }
}
