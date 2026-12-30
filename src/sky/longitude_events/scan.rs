//! Split at relative stations before finding level crossings. Work locally on
//! the unwrapped branch: a jump at the antipode is not a root.

use super::{
    Condition, Contact, Instant, LongitudeEvents, MundaneBody, MundaneEphemeris, Phase, Result,
    Window, invalid,
};

/// Maximum residual of a refined longitude root in degrees.
const EPS: f64 = 1e-7;
/// Angular roundoff at a stationary touch, not the root refinement tolerance.
const ROUND_OFF: f64 = 1e-12;

/// A real read of both operands, never an interpolation at an output time.
#[derive(Copy, Clone)]
struct Sample {
    /// UT Julian day.
    jd: f64,
    /// Absolute source longitude.
    longitude: f64,
    /// Absolute source speed.
    speed: f64,
    /// Source minus target longitude, normalized to one revolution.
    position: f64,
    /// Rate of change of the difference, not just of the source.
    rate: f64,
    /// A root of the central level, not just an orb edge or a search limit.
    contact: bool,
}

/// Signed shortest difference in degrees.
fn delta(a: f64, b: f64) -> f64 {
    (a - b + 180.0).rem_euclid(360.0) - 180.0
}

/// Refine a known bracket to the closest representable sample.
fn refine(
    read: &impl Fn(f64) -> Result<Sample>,
    mut left: Sample,
    mut right: Sample,
    residual: impl Fn(Sample) -> f64,
) -> Result<Sample> {
    for _ in 0..64 {
        let jd = left.jd.midpoint(right.jd);
        if jd == left.jd || jd == right.jd {
            break;
        }
        let mid = read(jd)?;
        if residual(mid) == 0.0 {
            return Ok(mid);
        }
        if residual(mid).is_sign_negative() == residual(left).is_sign_negative() {
            left = mid;
        } else {
            right = mid;
        }
    }
    Ok(if residual(left).abs() <= residual(right).abs() {
        left
    } else {
        right
    })
}

impl Condition {
    /// Include folds of the unsigned separation as well as both orientations
    /// of each aspect, so an overlapping wide orb still has correct phases.
    fn levels(&self) -> Vec<f64> {
        match *self {
            Self::Crossing { .. } => vec![0.0],
            Self::Arc { start, end } => vec![start, end],
            Self::Aspect { angle, orb, .. } => {
                let mut levels = vec![0.0, 180.0];
                for level in [angle, angle - orb, angle + orb] {
                    if level > 0.0 && level < 180.0 {
                        levels.extend([level, 360.0 - level]);
                    }
                }
                levels.sort_by(f64::total_cmp);
                levels.dedup();
                levels
            }
        }
    }

    /// Only central levels can generate contacts. Orb edges and folds can
    /// be closer than the refinement tolerance to an unrelated central level.
    fn central_level(&self, level: f64) -> bool {
        match *self {
            Self::Crossing { .. } => true,
            Self::Arc { .. } => false,
            Self::Aspect { angle, .. } => level == angle || level == 360.0 - angle,
        }
    }

    /// Absolute distance from the central contact, if one is defined.
    fn distance(&self, sample: Sample) -> Option<f64> {
        let separation = delta(sample.position, 0.0).abs();
        match self {
            Self::Crossing { .. } => Some(separation),
            Self::Arc { .. } => None,
            Self::Aspect { angle, .. } => Some((separation - angle).abs()),
        }
    }

    /// Test an interior point rather than using a rounded boundary value.
    fn active(&self, sample: Sample) -> bool {
        match *self {
            Self::Arc { start, end } => {
                (sample.position - start).rem_euclid(360.0) < (end - start).rem_euclid(360.0)
            }
            Self::Aspect { orb, .. } => {
                orb > 0.0 && self.distance(sample).is_some_and(|d| d <= orb)
            }
            Self::Crossing { .. } => false,
        }
    }

    /// Distinguish a search limit from a real angular edge at the same time.
    fn boundary(&self, sample: Sample) -> bool {
        match *self {
            Self::Arc { start, end } => [start, end]
                .iter()
                .any(|&v| delta(sample.position, v).abs() <= EPS),
            Self::Aspect { orb, .. } => self
                .distance(sample)
                .is_some_and(|d| (d - orb).abs() <= EPS),
            Self::Crossing { .. } => false,
        }
    }
}

/// Collect all cuts on a monotone segment, including a root at either end.
fn segment(
    read: &impl Fn(f64) -> Result<Sample>,
    a: Sample,
    b: Sample,
    levels: &[(f64, bool)],
    cuts: &mut Vec<Sample>,
) -> Result<()> {
    let span = delta(b.position, a.position);
    for &(level, contact) in levels {
        let offset = delta(level, a.position);
        let root = if offset == 0.0 {
            a
        } else if offset == span {
            b
        } else if offset > span.min(0.0) && offset < span.max(0.0) {
            refine(read, a, b, |s| delta(s.position, level))?
        } else {
            continue;
        };
        if delta(root.position, level).abs() > EPS {
            return Err(invalid("Longitude root did not converge"));
        }
        cuts.push(Sample { contact, ..root });
    }
    Ok(())
}

/// Join adjacent pieces but retain a separate list of changes of aspect phase.
fn append(
    windows: &mut Vec<Window>,
    condition: &Condition,
    a: Sample,
    b: Sample,
    start: f64,
    end: f64,
) -> Result<()> {
    if windows.last().is_none_or(|w| w.end.jd != a.jd) {
        windows.push(Window {
            start: Instant::new(a.jd)?,
            end: Instant::new(b.jd)?,
            clipped_start: a.jd == start && !condition.boundary(a),
            clipped_end: false,
            closest: None,
            minimum_orb: None,
            phases: Vec::new(),
        });
    }
    let Some(window) = windows.last_mut() else {
        return Err(invalid("Missing longitude window"));
    };
    window.end = Instant::new(b.jd)?;
    window.clipped_end = b.jd == end && !condition.boundary(b);
    if let (Some(left), Some(right)) = (condition.distance(a), condition.distance(b)) {
        let applying = right < left;
        if let Some(last) = window
            .phases
            .last_mut()
            .filter(|last| last.applying == applying)
        {
            last.end_jd = b.jd;
        } else {
            window.phases.push(Phase {
                start_jd: a.jd,
                end_jd: b.jd,
                applying,
            });
        }
        let minimum = left.min(right);
        if window.minimum_orb.is_none_or(|previous| minimum < previous) {
            window.closest = Some(Instant::new(if applying { b.jd } else { a.jd })?);
            window.minimum_orb = Some(minimum);
        }
    }
    Ok(())
}

/// Search in six-hour cells like the mundane scanner. The cell length is not
/// the resolution of either an orb or an event: both edges are solved even
/// when the complete window falls between two consecutive grid reads.
pub(super) fn search(
    sky: &impl MundaneEphemeris,
    source: MundaneBody,
    target: Option<MundaneBody>,
    fixed: f64,
    condition: &Condition,
    start: f64,
    end: f64,
) -> Result<LongitudeEvents> {
    let read = |jd| {
        let (longitude, speed) = sky.lon_speed(jd, source)?;
        let (other, drift) = match target {
            Some(body) => sky.lon_speed(jd, body)?,
            None => (fixed, 0.0),
        };
        let position = (longitude - other).rem_euclid(360.0);
        let rate = speed - drift;
        if !position.is_finite() || !rate.is_finite() {
            return Err(invalid("Non-finite ephemeris sample"));
        }
        Ok(Sample {
            jd,
            longitude,
            speed,
            position,
            rate,
            contact: false,
        })
    };
    let levels: Vec<_> = condition
        .levels()
        .into_iter()
        .map(|level| (level, condition.central_level(level)))
        .collect();
    // A skip needs a native continuity proof for *both* operands. The speed
    // margins cover solar bending (up to 0.05 degrees/day per body). Keep
    // the full scan for callbacks, unsupported bodies and unmeasured epochs.
    let reads = (((end - start) * 4.0).ceil() as usize + 1) * (1 + usize::from(target.is_some()));
    let limit = sky
        .continuous_motion([start, end], reads)
        .and_then(|motion| {
            let bound = |body: MundaneBody| {
                let [lo, hi] = crate::sky::smooth_motion::motion_bounds(body.id, motion)?.speed;
                Some(lo.abs().max(hi.abs()) + 0.1)
            };
            Some(
                bound(source)?
                    + match target {
                        Some(body) => bound(body)?,
                        None => 0.0,
                    },
            )
        });
    let mut left = read(start)?;
    let mut cuts = vec![left];
    while left.jd < end {
        if let Some(speed) = limit.filter(|_| !condition.active(left)) {
            let gap = levels
                .iter()
                .map(|&(level, _)| delta(left.position, level).abs())
                .fold(180.0, f64::min);
            // Stop before any reachable boundary, on the original grid. No
            // station outside the condition can affect the returned phases.
            let cells = ((gap - 0.001) * 4.0 / speed).floor();
            if cells > 1.0 {
                left = read((left.jd + cells * 0.25).min(end))?;
                continue;
            }
        }
        let right = read((left.jd + 0.25).min(end))?;
        if left.rate * right.rate < 0.0 {
            let turn = refine(&read, left, right, |s| s.rate)?;
            segment(&read, left, turn, &levels, &mut cuts)?;
            cuts.push(turn);
            segment(&read, turn, right, &levels, &mut cuts)?;
        } else {
            if left.rate == 0.0 {
                cuts.push(left);
            }
            segment(&read, left, right, &levels, &mut cuts)?;
        }
        left = right;
    }
    cuts.push(left);
    // Prefer a verified contact when multiple cuts coincide. Two distinct
    // representable dates can be the two limits of a valid half-open range.
    cuts.sort_by(|a, b| a.jd.total_cmp(&b.jd).then(b.contact.cmp(&a.contact)));
    cuts.dedup_by(|a, b| a.jd == b.jd);
    let mut output = LongitudeEvents {
        start_jd: start,
        end_jd: end,
        contacts: vec![],
        windows: vec![],
    };
    for pair in cuts.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        // A stationary touch need not bracket a crossing. Allow only angular
        // roundoff there; never infer a contact from proximity alone.
        if let Some(residual) = condition
            .distance(a)
            .filter(|&v| a.contact || (a.rate.abs() <= EPS && v <= ROUND_OFF))
        {
            output.contacts.push(Contact {
                at: Instant::new(a.jd)?,
                longitude: a.longitude,
                speed: a.speed,
                relative_speed: a.rate,
                tangent: a.rate.abs() <= EPS,
                residual,
            });
        }
        if !matches!(
            condition,
            Condition::Crossing { .. } | Condition::Aspect { orb: 0.0, .. }
        ) && condition.active(read(a.jd.midpoint(b.jd))?)
        {
            append(&mut output.windows, condition, a, b, start, end)?;
        }
    }
    Ok(output)
}
