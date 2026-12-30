//! Analytic orbits verify geometry separately from ephemeris data revisions.
use super::*;

/// Start of a synthetic day in the modern ephemeris range.
const T: f64 = 2_460_000.5;
/// Synthetic source motion against a linearly moving second point.
struct Sky(fn(f64) -> (f64, f64));
impl MundaneEphemeris for Sky {
    /// Return degrees and degrees per day without an engine dependency.
    fn lon_speed(&self, jd: f64, body: MundaneBody) -> Result<(f64, f64)> {
        let t = jd - T;
        Ok(if body.name == "Mars" {
            (self.0)(t)
        } else {
            (t, 1.0)
        })
    }
}

/// A short arc across the origin must not include the antipode.
#[test]
fn wrap_and_clipping() -> Result<()> {
    let arc = Condition::Arc {
        start: 358.0,
        end: 2.0,
    };
    let sky = Sky(|t| (357.0 + t, 1.0));
    let result = arc.from_julian_day(&sky, "Mars", T, T + 200.0)?;
    assert_eq!(result.windows.len(), 1);
    assert_eq!(result.windows[0].start.jd, T + 1.0);
    assert_eq!(result.windows[0].end.jd, T + 5.0);
    let cut = arc.from_julian_day(&sky, "Mars", T + 2.0, T + 4.0)?;
    assert!(cut.windows[0].clipped_start && cut.windows[0].clipped_end);
    Ok(())
}

/// Keep three crossings and assign a shared endpoint to the second range only.
#[test]
fn three_passes() -> Result<()> {
    let sky = Sky(|t| {
        let x = t - 2.0;
        (x * x * x - x, 3.0 * x * x - 1.0)
    });
    let query = Condition::Crossing { longitude: 0.0 };
    let hits = query.from_julian_day(&sky, "Mars", T, T + 4.0)?.contacts;
    assert_eq!(
        hits.iter().map(|c| c.speed).collect::<Vec<_>>(),
        [2.0, -1.0, 2.0]
    );
    assert_eq!(
        query
            .from_julian_day(&sky, "Mars", T, T + 2.0)?
            .contacts
            .len(),
        1
    );
    assert_eq!(
        query
            .from_julian_day(&sky, "Mars", T + 2.0, T + 4.0)?
            .contacts
            .len(),
        2
    );
    Ok(())
}

/// A turning pair can stay inside the orb without reaching perfection.
#[test]
fn tangency_and_near_miss() -> Result<()> {
    let sky = Sky(|t| (90.0 + t + (t - 0.12).powi(2), 1.0 + 2.0 * (t - 0.12)));
    for (angle, count) in [(90.0, 1), (89.999, 0), (90.001, 2)] {
        let q = Condition::Aspect {
            target: Target::Moving("Sun".into()),
            angle,
            orb: 0.002,
        };
        let result = q.from_julian_day(&sky, "Mars", T, T + 1.0)?;
        assert_eq!(result.windows.len(), 1);
        assert_eq!(result.contacts.len(), count);
        assert_eq!(result.contacts.iter().any(|c| c.tangent), count == 1);
        assert!(result.windows[0].phases[0].applying);
    }
    Ok(())
}

/// A narrow orb and the nearby search limit are not additional exact hits.
#[test]
fn narrow_orb_has_only_one_contact() -> Result<()> {
    let sky = Sky(|t| (90.0 + t, 1.0));
    let query = Condition::Aspect {
        target: Target::Fixed(0.0),
        angle: 90.0,
        orb: 5e-8,
    };
    let result = query.from_julian_day(&sky, "Mars", T - 8e-8, T + 1.0)?;
    assert_eq!(result.windows.len(), 1);
    assert_eq!(result.contacts.len(), 1);
    assert_eq!(result.contacts[0].at.jd, T);
    assert_eq!(result.windows[0].phases.len(), 2);
    Ok(())
}

/// Even the shortest representable half-open interval includes its lower bound.
#[test]
fn adjacent_days_preserve_the_inclusive_contact() -> Result<()> {
    let sky = Sky(|t| (t, 1.0));
    let query = Condition::Crossing { longitude: 0.0 };
    let result = query.from_julian_day(&sky, "Mars", T, T.next_up())?;
    assert_eq!(result.contacts.len(), 1);
    assert_eq!(result.contacts[0].at.jd, T);
    Ok(())
}

/// Reject ambiguous geometry before reading any samples.
#[test]
fn bad_operands() {
    let sky = Sky(|_| unreachable!());
    let huge = 1e16_f64;
    assert!(
        Condition::Crossing { longitude: 0.0 }
            .from_julian_day(&sky, "Mars", huge, huge.next_up())
            .is_err()
    );
    for q in [
        Condition::Arc {
            start: 0.0,
            end: 0.0,
        },
        Condition::Crossing {
            longitude: f64::NAN,
        },
        Condition::Aspect {
            target: Target::Moving("Mars".into()),
            angle: 90.0,
            orb: 1.0,
        },
    ] {
        assert!(q.from_julian_day(&sky, "Mars", T, T + 1.0).is_err());
    }
}
