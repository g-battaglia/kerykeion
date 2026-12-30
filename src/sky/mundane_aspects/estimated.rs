//! Mundane scan that reads only the instants at which an aspect may be exact.
//!
//! The complete scan samples every body four times a day, although almost every
//! cell of the grid holds no aspect. Here each body is read at sparse grid
//! instants and interpolated between them. A cell is skipped when the largest
//! interpolation error cannot bring any target inside it. A cell with a certain
//! crossing starts the usual bisection; a doubtful one reads its two real samples
//! and runs the original test. Events keep their order, instants and names.
use super::search::{AspectPair, AspectSample, residual_side, segment};
use super::{BISECTION_ITERS, MundaneAspectEvent, MundaneEphemeris, Result, STEP_DAYS};
use crate::analysis::aspects::difdeg2n;
use crate::configuration::settings::BodyId;
use crate::sky::smooth_motion::{
    Estimate, MotionBounds, MotionSample, SmoothReads, SolarRegion, between, motion_bounds,
};
use std::collections::HashSet;

/// Interpolation error accepted between sparse reads, as a part of the motion in
/// one cell. Larger values save reads and leave more cells in doubt.
const ERROR_PER_CELL_MOTION: f64 = 0.01;

/// Longest interval between two sparse reads, in grid cells.
const MAX_CELLS_BETWEEN_READS: usize = 32;

/// Native identifiers of the planets that bend the light of farther ones.
const JUPITER: i32 = 5;
const SATURN: i32 = 6;

/// Angles of the ordinary aspects, in degrees. The rounding of larger ones is not
/// covered by the noise of the motion bounds.
const ORDINARY_DEGREES: std::ops::RangeInclusive<f64> = -360.0..=360.0;

/// Longitude and speed of a grid instant that was not read yet.
const UNREAD: (f64, f64) = (f64::NAN, f64::NAN);

/// Real and interpolated samples of one body on the grid.
struct Track<'a, E: ?Sized> {
    ephemeris: &'a E,
    grid: &'a [f64],
    body: i32,
    bounds: MotionBounds,
    solar: SolarRegion,
    /// Grid cells between two sparse reads.
    spacing: usize,
    /// Reads at the multiples of `spacing`, then at the last grid instant.
    ///
    /// The other reads are not kept: a track never holds more than the two
    /// numbers for each instant that the complete scan stores.
    reads: Vec<(f64, f64)>,
    /// Latest reads between two multiples, by grid index: both ends of one cell.
    cell_reads: [(usize, (f64, f64)); 2],
}

impl<'a, E: MundaneEphemeris + ?Sized> Track<'a, E> {
    fn new(
        ephemeris: &'a E,
        grid: &'a [f64],
        body: i32,
        bounds: MotionBounds,
        solar: SolarRegion,
    ) -> Self {
        let fastest = bounds.speed[0].abs().max(bounds.speed[1].abs());
        let accepted_error = ERROR_PER_CELL_MOTION * fastest * STEP_DAYS;
        let gap_days = (20.0 * accepted_error / bounds.jerk).cbrt();
        let spacing = ((gap_days / STEP_DAYS) as usize).clamp(1, MAX_CELLS_BETWEEN_READS);
        let last = grid.len() - 1;
        Self {
            ephemeris,
            grid,
            body,
            bounds,
            solar,
            spacing,
            reads: vec![UNREAD; last.div_ceil(spacing) + 1],
            cell_reads: [(usize::MAX, UNREAD); 2],
        }
    }

    fn read(&mut self, index: usize) -> Result<MotionSample> {
        let julian_day = self.grid[index];
        let is_sparse = index.is_multiple_of(self.spacing) || index == self.grid.len() - 1;
        let slot = index.div_ceil(self.spacing);
        let known = if is_sparse {
            Some(self.reads[slot])
        } else {
            self.cell_reads
                .iter()
                .find(|(known, _)| *known == index)
                .map(|(_, read)| *read)
        };
        let (longitude, speed) = match known {
            Some(read) if !read.0.is_nan() => read,
            _ => {
                let read = self.ephemeris.lon_speed_id(julian_day, self.body)?;
                if is_sparse {
                    self.reads[slot] = read;
                } else {
                    self.cell_reads = [self.cell_reads[1], (index, read)];
                }
                read
            }
        };
        Ok(MotionSample {
            julian_day,
            longitude,
            speed,
        })
    }

    /// Longitude and speed at `julian_day`, inside the cell that starts at `cell`.
    /// Near the Sun the angle is only approximate and the speed is unknown.
    fn estimate(
        &mut self,
        bounds: MotionBounds,
        cell: usize,
        julian_day: f64,
    ) -> Result<(Estimate, Estimate)> {
        let left = cell / self.spacing * self.spacing;
        let right = (left + self.spacing).min(self.grid.len() - 1);
        let (left, right) = (self.read(left)?, self.read(right)?);
        let (mut longitude, mut speed) = between(bounds, left, right, julian_day);
        let may_be_bent = [
            (left.julian_day, left.longitude, 0.0),
            (right.julian_day, right.longitude, 0.0),
            (julian_day, longitude.value, longitude.error),
        ]
        .into_iter()
        .any(|(day, value, error)| self.solar.may_contain(bounds, day, value, error));
        if may_be_bent {
            longitude.error += SolarRegion::ERROR;
            speed.error = f64::INFINITY;
        }
        Ok((longitude, speed))
    }
}

/// Separation of two bodies and its rate, with their largest errors.
#[derive(Clone, Copy)]
struct Separation {
    angle: Estimate,
    speed: Estimate,
}

fn separation<E: MundaneEphemeris + ?Sized>(
    first: &mut Track<'_, E>,
    second: &mut Track<'_, E>,
    bounds: [MotionBounds; 2],
    cell: usize,
    julian_day: f64,
) -> Result<Separation> {
    let (first_angle, first_speed) = first.estimate(bounds[0], cell, julian_day)?;
    let (second_angle, second_speed) = second.estimate(bounds[1], cell, julian_day)?;
    Ok(Separation {
        angle: Estimate {
            value: difdeg2n(
                first_angle.value.rem_euclid(360.0),
                second_angle.value.rem_euclid(360.0),
            ),
            error: first_angle.error + second_angle.error,
        },
        speed: Estimate {
            value: first_speed.value - second_speed.value,
            error: first_speed.error + second_speed.error,
        },
    })
}

/// What the original cell test would find.
enum CellContent<'a> {
    /// No target can be reached.
    Empty,
    /// Certain crossings, in the order of the original test.
    Crossings(Vec<(&'a str, f64, f64)>),
    /// The interpolation error may hide or invent a crossing.
    Doubtful,
}

/// Aspect name, exact degrees and signed separation to reach.
type Target<'a> = (&'a str, f64, f64);

fn classify<'a>(
    left: Separation,
    right: Separation,
    turning: f64,
    targets: &[Target<'a>],
) -> CellContent<'a> {
    let mut crossings = Vec::new();
    for &(name, degrees, target) in targets {
        let before = difdeg2n(left.angle.value, target);
        let after = difdeg2n(right.angle.value, target);
        // The motion inside a cell is far smaller than a quarter turn, so the
        // sign change on the opposite side of the circle is not a crossing.
        if before.abs() > 90.0 && after.abs() > 90.0 {
            continue;
        }
        let certain =
            before.abs() > left.angle.error + turning && after.abs() > right.angle.error + turning;
        if !certain {
            return CellContent::Doubtful;
        }
        if (before < 0.0) != (after < 0.0) {
            crossings.push((name, degrees, target));
        }
    }
    if crossings.is_empty() {
        return CellContent::Empty;
    }
    // The original test halves a cell first when the relative motion reverses.
    let steady = left.speed.value.abs() > left.speed.error
        && right.speed.value.abs() > right.speed.error
        && (left.speed.value < 0.0) == (right.speed.value < 0.0);
    if steady {
        CellContent::Crossings(crossings)
    } else {
        CellContent::Doubtful
    }
}

/// Bounds without the light bent by Jupiter and Saturn, when both are distant.
///
/// One degree away the bending is below a ten-millionth of a degree.
fn clear_of_giants<E: MundaneEphemeris + ?Sized>(
    ephemeris: &E,
    julian_day: f64,
    bodies: [i32; 2],
    bounds: [MotionBounds; 2],
) -> Result<[MotionBounds; 2]> {
    let mut clear = bounds;
    for (body, bounds) in bodies.into_iter().zip(&mut clear) {
        if body <= JUPITER {
            continue;
        }
        let (longitude, _) = ephemeris.lon_speed_id(julian_day, body)?;
        let mut distant = true;
        for giant in (JUPITER..=SATURN).filter(|giant| *giant < body) {
            let (giant, _) = ephemeris.lon_speed_id(julian_day, giant)?;
            distant &= difdeg2n(giant, longitude).abs() > 2.0;
        }
        if distant {
            *bounds = bounds.without_giants();
        }
    }
    Ok(clear)
}

/// Bisect one certain crossing of the cell `[left, right]`.
fn bisect<E: MundaneEphemeris + ?Sized>(
    first: &mut Track<'_, E>,
    second: &mut Track<'_, E>,
    bounds: [MotionBounds; 2],
    cell: usize,
    target: f64,
    starts_before: bool,
) -> Result<f64> {
    let ephemeris = first.ephemeris;
    let (mut left, mut right) = (first.grid[cell], first.grid[cell + 1]);
    let [one, two] = clear_of_giants(
        ephemeris,
        first.grid[cell],
        [first.body, second.body],
        bounds,
    )?;
    let mut reads = SmoothReads::separations(one, two);
    // Certain crossings lie outside the solar region, whose speeds are unknown.
    for _ in 0..BISECTION_ITERS {
        let middle = (left + right) / 2.0;
        let mut angle = separation(first, second, bounds, cell, middle)?.angle;
        angle.value -= target;
        let residual = residual_side(
            ephemeris,
            middle,
            [first.body, second.body],
            target,
            Some(&mut reads),
            Some(angle),
        )?;
        if residual == 0.0 {
            return Ok(middle);
        }
        if starts_before != (residual < 0.0) {
            right = middle;
        } else {
            left = middle;
        }
    }
    Ok((left + right) / 2.0)
}

/// Every event of the complete grid scan, in its order, before deduplication.
///
/// `None` when the provider, a body, repeated names or an unusual angle need the
/// complete scan.
pub(super) fn scan<E: MundaneEphemeris + ?Sized>(
    ephemeris: &E,
    grid: &[f64],
    bodies: &[(String, i32)],
    aspects: &[(String, f64)],
) -> Option<Result<Vec<MundaneAspectEvent>>> {
    let names = bodies.iter().map(|(name, _)| name).collect::<HashSet<_>>();
    if names.len() != bodies.len()
        || grid.len() < 2
        || !aspects
            .iter()
            .all(|(_, degrees)| ORDINARY_DEGREES.contains(degrees))
    {
        return None;
    }
    let motion = ephemeris.continuous_motion(
        [grid[0], grid[grid.len() - 1]],
        grid.len().saturating_mul(bodies.len()),
    )?;
    let bounds = bodies
        .iter()
        .map(|(_, body)| motion_bounds(BodyId(*body), motion))
        .collect::<Option<Vec<_>>>()?;
    if bounds.len() < 2 {
        return None;
    }
    Some(scan_tracks(ephemeris, grid, bodies, &bounds, aspects))
}

fn scan_tracks<E: MundaneEphemeris + ?Sized>(
    ephemeris: &E,
    grid: &[f64],
    bodies: &[(String, i32)],
    bounds: &[MotionBounds],
    aspects: &[(String, f64)],
) -> Result<Vec<MundaneAspectEvent>> {
    let targets = aspects
        .iter()
        .flat_map(|(name, degrees)| {
            let opposite = (*degrees != 0.0 && *degrees != 180.0).then_some((
                name.as_str(),
                *degrees,
                -*degrees,
            ));
            std::iter::once((name.as_str(), *degrees, *degrees)).chain(opposite)
        })
        .collect::<Vec<Target<'_>>>();
    let (sun, _) = ephemeris.lon_speed_id(grid[0], 0)?;
    let solar = SolarRegion::from_sun(grid[0], sun);
    let mut tracks = bodies
        .iter()
        .zip(bounds)
        .map(|((_, body), bounds)| Track::new(ephemeris, grid, *body, *bounds, solar))
        .collect::<Vec<_>>();
    let mut events = Vec::new();
    for first_index in 0..bodies.len() - 1 {
        let (earlier, later) = tracks.split_at_mut(first_index + 1);
        let first = &mut earlier[first_index];
        for (second, second_index) in later.iter_mut().zip(first_index + 1..) {
            let names = [
                bodies[first_index].0.as_str(),
                bodies[second_index].0.as_str(),
            ];
            scan_pair(first, second, names, aspects, &targets, &mut events)?;
        }
    }
    Ok(events)
}

/// Apply the original test to the real samples of one cell.
fn scan_cell<E: MundaneEphemeris + ?Sized>(
    first: &mut Track<'_, E>,
    second: &mut Track<'_, E>,
    names: [&str; 2],
    aspects: &[(String, f64)],
    smooth: Option<[MotionBounds; 2]>,
    cell: usize,
    events: &mut Vec<MundaneAspectEvent>,
) -> Result<()> {
    let mut sample = |index: usize| -> Result<AspectSample> {
        let (one, two) = (first.read(index)?, second.read(index)?);
        Ok(AspectSample {
            day: first.grid[index],
            separation: first.ephemeris.difference(one.longitude, two.longitude)?,
            relative_speed: one.speed - two.speed,
        })
    };
    let (left, right) = (sample(cell)?, sample(cell + 1)?);
    let pair = AspectPair {
        names,
        ids: [first.body, second.body],
        smooth,
    };
    segment(first.ephemeris, pair, left, right, aspects, events, 0)
}

fn scan_pair<E: MundaneEphemeris + ?Sized>(
    first: &mut Track<'_, E>,
    second: &mut Track<'_, E>,
    names: [&str; 2],
    aspects: &[(String, f64)],
    targets: &[Target<'_>],
    events: &mut Vec<MundaneAspectEvent>,
) -> Result<()> {
    let grid = first.grid;
    let bounds @ [one, two] = [first.bounds, second.bounds];
    let fastest_change = (one.speed[1] - two.speed[0]).max(two.speed[1] - one.speed[0]) * STEP_DAYS;
    // Largest departure from a chord inside one cell.
    let turning = 0.125 * (one.acceleration + two.acceleration) * STEP_DAYS * STEP_DAYS;
    let mut cell = 0;
    while cell + 1 < grid.len() {
        let left = separation(first, second, bounds, cell, grid[cell])?;
        let nearest = targets
            .iter()
            .map(|(_, _, target)| difdeg2n(left.angle.value, *target).abs())
            .fold(f64::INFINITY, f64::min);
        // Whole cells crossed before the fastest relative motion reaches a target.
        let distant_cells = ((nearest - left.angle.error) / fastest_change) as usize;
        if distant_cells > 0 {
            cell = cell.saturating_add(distant_cells);
            continue;
        }
        let right = separation(first, second, bounds, cell, grid[cell + 1])?;
        match classify(left, right, turning, targets) {
            CellContent::Empty => {}
            CellContent::Crossings(crossings) => {
                for (aspect, degrees, target) in crossings {
                    let starts_before = difdeg2n(left.angle.value, target) < 0.0;
                    let julian_day = bisect(first, second, bounds, cell, target, starts_before)?;
                    events.push(MundaneAspectEvent {
                        point_a: names[0].into(),
                        point_b: names[1].into(),
                        aspect: aspect.into(),
                        degrees,
                        julian_day,
                    });
                }
            }
            CellContent::Doubtful => {
                let smooth = (left.speed.error + right.speed.error)
                    .is_finite()
                    .then_some(bounds);
                scan_cell(first, second, names, aspects, smooth, cell, events)?;
            }
        }
        cell += 1;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::ContinuousMotion;
    use crate::sky::mundane_aspects::MundaneBody;

    /// Steady bodies, one degree and one hundredth of a degree a day.
    struct Steady;
    impl MundaneEphemeris for Steady {
        fn continuous_motion(&self, range: [f64; 2], _: usize) -> Option<ContinuousMotion> {
            Some(ContinuousMotion::over(range))
        }
        fn lon_speed(&self, _: f64, _: MundaneBody) -> Result<(f64, f64)> {
            unreachable!("the scan reads raw identifiers")
        }
        fn lon_speed_id(&self, julian_day: f64, body: i32) -> Result<(f64, f64)> {
            let speed = if body == 0 { 1.0 } else { 0.01 };
            Ok((
                (speed * (julian_day - 2_451_545.0)).rem_euclid(360.0),
                speed,
            ))
        }
    }

    fn grid(cells: usize) -> Vec<f64> {
        (0..=cells)
            .map(|cell| 2_451_545.0 + cell as f64 * STEP_DAYS)
            .collect()
    }

    #[test]
    fn a_track_keeps_no_more_than_the_complete_samples() {
        for cells in [1, 2, 31, 32, 33, 1461, 40_000] {
            let grid = grid(cells);
            let motion = ContinuousMotion::over([grid[0], grid[cells]]);
            for body in 0..=9 {
                let bounds = motion_bounds(BodyId(body), motion).unwrap();
                let solar = SolarRegion::from_sun(grid[0], 0.0);
                let mut track = Track::new(&Steady, &grid, body, bounds, solar);
                assert!(track.reads.capacity() <= grid.len());
                for index in [0, 1, cells / 2, cells - 1, cells] {
                    let sample = track.read(index).unwrap();
                    assert_eq!(sample.julian_day, grid[index]);
                    assert_eq!(
                        (sample.longitude, sample.speed),
                        Steady.lon_speed_id(grid[index], body).unwrap()
                    );
                }
            }
        }
    }

    #[test]
    fn unusual_angles_keep_the_complete_scan() {
        let grid = grid(400);
        let bodies = [("Sun".to_owned(), 0), ("Pluto".to_owned(), 9)];
        for (degrees, estimated) in [
            (0.0, true),
            (360.0, true),
            (-90.0, true),
            (720.0, false),
            (360.0 * 2f64.powi(48), false),
            (f64::NAN, false),
        ] {
            let aspects = [("angle".to_owned(), degrees)];
            assert_eq!(scan(&Steady, &grid, &bodies, &aspects).is_some(), estimated);
        }
    }
}
