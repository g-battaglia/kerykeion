//! Per-point motion-state classification.
//!
//! Port of `kerykeion.motion.state` (re-exported by `kerykeion.motion`) at
//! the pinned source: a body's instantaneous ecliptic speed is classified
//! against its mean daily motion as stationary (inside a band around zero
//! speed), retrograde (negative), slow (below 80%), fast (above 120%), or
//! average. The thresholds are the common convention used by chart tables
//! that flag "fast" / "slow" / "station" planets.
//!
//! A station is reported as one of two distinct events whenever the caller
//! can supply a second speed sample: `stationary_retrograde` (the body
//! slows, stops and turns backwards) and `stationary_direct` (it slows,
//! stops and resumes forward motion). The two are read very differently,
//! and the sign of the speed alone cannot tell them apart — both stations
//! are approached from one side and left on the other. What separates them
//! is the *trend*: speed falling through the band means the retrograde
//! phase is opening, speed rising through it means the retrograde phase is
//! closing. Without a second sample the generic `stationary` is returned
//! rather than a guess.
//!
//! Mean motions are geocentric values, so the classification is only
//! meaningful for Earth-centred perspectives — a heliocentric speed measured
//! against a geocentric mean would be meaningless (and nothing is ever
//! retrograde there). Attaching the verdict to a chart point is the subject
//! factory's job; this module only computes it.
//!
//! Python-to-Rust mapping: `MEAN_DAILY_MOTION_DEGREES`,
//! `STATIONARY_FRACTION`, `SLOW_FRACTION`, `FAST_FRACTION`,
//! `STATION_TREND_DELTA_DAYS` and `classify_motion_state` map one-to-one.
//! Export-surface note: the pin `motion/__init__.py` `__all__` re-exports the
//! mean table, `classify_motion_state`, the three band fractions and the
//! `MotionState` literal, but not `STATION_TREND_DELTA_DAYS` (a
//! `state.py`-only export); Rust exposes all five constants at this module's
//! top level instead. `speed_sampler` (a callable taking a day offset and
//! returning the body's speed there) becomes
//! `Option<&dyn Fn(f64) -> Option<f64>>`. The source `MotionState` literal
//! (`schemas/literals.py`, re-exported by `kerykeion.motion`) is the existing
//! [`crate::foundation::points::MotionState`] enum; `None` (unknown body or unknown
//! speed — absence of a claim, never a guess) is Rust `None`.

use std::collections::HashMap;
use std::sync::OnceLock;

use crate::foundation::points::MotionState;

/// Keep the public table and the native scalar lookup on the same immutable data.
macro_rules! mean_daily_motions {
    ($($name:literal => $speed:literal),+ $(,)?) => {
        /// Native mean geocentric speeds, in degrees per day, without hashing.
        const DEFAULT_MOTIONS: &[(&str, f64)] = &[$(($name, $speed)),+];

        /// Select the exact case-sensitive native default, in degrees per day.
        /// Unknown point names have no tabulated mean and return `None`.
        #[inline]
        fn default_mean_daily_motion(point_name: &str) -> Option<f64> {
            match point_name {
                $($name => Some($speed),)+
                _ => None,
            }
        }
    };
}

mean_daily_motions! {
    "Sun" => 0.9856,
    "Moon" => 13.176,
    "Mercury" => 1.383,
    "Venus" => 1.2,
    "Mars" => 0.524,
    "Jupiter" => 0.083,
    "Saturn" => 0.033,
    "Uranus" => 0.012,
    "Neptune" => 0.006,
    "Pluto" => 0.004,
}

/// Mean geocentric daily motion in degrees per day in public declaration order.
pub const fn daily_motion_references() -> &'static [(&'static str, f64)] {
    DEFAULT_MOTIONS
}

/// Mean geocentric daily motion in degrees/day, keyed by point name.
///
/// Port of `MEAN_DAILY_MOTION_DEGREES`. Bodies without a tabulated mean
/// motion (nodes, asteroids, fixed stars, house cusps) classify as `None`.
pub fn mean_daily_motion_degrees() -> &'static HashMap<&'static str, f64> {
    static TABLE: OnceLock<HashMap<&'static str, f64>> = OnceLock::new();
    TABLE.get_or_init(|| DEFAULT_MOTIONS.iter().copied().collect())
}

/// Fraction of the mean daily motion bounding the stationary band.
///
/// A body whose `|speed|` is below `mean * STATIONARY_FRACTION` is standing
/// still in every sense an astrologer means by the word. Tested first, so a
/// body creeping backwards at a hundredth of its mean motion reports a
/// station rather than plain `retrograde`.
pub const STATIONARY_FRACTION: f64 = 0.05;

/// Fraction of the mean daily motion below which forward motion is `slow`.
///
/// Tested after the stationary band and the negative-speed check, with strict
/// `<` so a speed exactly on the boundary falls through to `average` (see
/// [`classify_motion_state`]).
pub const SLOW_FRACTION: f64 = 0.8;

/// Fraction of the mean daily motion above which forward motion is `fast`.
///
/// Tested before the slow check, with strict `>` so a speed exactly on the
/// boundary falls through (see [`classify_motion_state`]).
pub const FAST_FRACTION: f64 = 1.2;

/// Day offset of the second speed sample used to tell the two stations
/// apart.
///
/// A station is a simple zero crossing of the velocity, so the sign of the
/// change over a day is unambiguous for every body that stations at all —
/// from Mercury (days) to Pluto (months).
pub const STATION_TREND_DELTA_DAYS: f64 = 1.0;

/// Motion state of `point_name` moving at `speed` degrees/day.
///
/// Returns `None` for bodies without a tabulated mean motion (nodes,
/// asteroids, fixed stars, house cusps) or when the speed is unknown —
/// absence of a claim, never a guess.
///
/// `speed_sampler` is called with a day offset and returns the body's speed
/// there. It is consulted only for a body already inside the stationary
/// band, so the extra ephemeris call costs nothing on the overwhelming
/// majority of charts. When it is absent, returns `None`, or reports an
/// unchanged speed, the station is reported as the generic [`MotionState::Stationary`].
///
/// The comparison operators mirror the source exactly (`<` throughout, so a
/// speed sitting exactly on a boundary falls through to the next class, and
/// a `NaN` speed — for which every comparison is false — answers `average`,
/// just like the source).
///
/// # Examples
///
/// ```rust
/// use kerykeion_core::techniques::motion::classify_motion_state;
/// use kerykeion_core::foundation::points::MotionState;
///
/// assert_eq!(classify_motion_state("Mercury", Some(-0.5), None), Some(MotionState::Retrograde));
/// assert_eq!(classify_motion_state("Mercury", Some(0.05), None), Some(MotionState::Stationary));
/// assert_eq!(
///     classify_motion_state("Mercury", Some(0.05), Some(&|_| Some(-0.1))),
///     Some(MotionState::StationaryRetrograde)
/// );
/// assert_eq!(
///     classify_motion_state("Mercury", Some(-0.05), Some(&|_| Some(0.1))),
///     Some(MotionState::StationaryDirect)
/// );
/// assert_eq!(classify_motion_state("Moon", Some(14.5), None), Some(MotionState::Average));
/// ```
pub fn classify_motion_state(
    point_name: &str,
    speed: Option<f64>,
    speed_sampler: Option<&dyn Fn(f64) -> Option<f64>>,
) -> Option<MotionState> {
    let sampler =
        |offset| Ok::<_, std::convert::Infallible>(speed_sampler.and_then(|sample| sample(offset)));
    classify_motion_with_settings(
        speed,
        MotionSettings::for_point(point_name),
        speed_sampler.map(|_| &sampler as &dyn Fn(f64) -> _),
    )
    .unwrap_or_else(|never| match never {})
}

/// Typed snapshot of the mean speed and classification thresholds for one call.
///
/// Speeds are degrees per day, fractions are dimensionless and the sampler
/// offset is in days. Bindings may snapshot public mutable settings at entry;
/// the classification never rereads caller state during computation.
#[derive(Clone, Copy, Debug)]
pub struct MotionSettings {
    /// Mean speed for the selected body, or no tabulated mean for unknown bodies.
    pub mean_daily_motion: Option<f64>,
    /// Strict stationary-band boundary as a fraction of the mean speed.
    pub stationary_fraction: f64,
    /// Strict lower boundary of average forward motion.
    pub slow_fraction: f64,
    /// Strict upper boundary of average forward motion.
    pub fast_fraction: f64,
    /// Day offset passed to the optional station-direction sampler.
    pub trend_delta_days: f64,
}

impl MotionSettings {
    /// Select the native immutable defaults for a point name.
    pub fn for_point(point_name: &str) -> Self {
        Self {
            mean_daily_motion: default_mean_daily_motion(point_name),
            stationary_fraction: STATIONARY_FRACTION,
            slow_fraction: SLOW_FRACTION,
            fast_fraction: FAST_FRACTION,
            trend_delta_days: STATION_TREND_DELTA_DAYS,
        }
    }
}

/// Classify an owned numeric speed with a typed optional sampling callback.
///
/// The stationary band is tested before direction, then fast and slow bands.
/// Exact thresholds remain outside their strict bands. The sampler runs only
/// inside the stationary band, at the configured offset; missing or unchanged
/// samples retain the generic stationary result. Unknown speed or mean makes
/// no classification. No astronomical calculation is performed here.
///
/// # Errors
///
/// A sampler error propagates unchanged; no replacement sample is requested.
pub fn classify_motion_with_settings<E>(
    speed: Option<f64>,
    settings: MotionSettings,
    speed_sampler: Option<&dyn Fn(f64) -> Result<Option<f64>, E>>,
) -> Result<Option<MotionState>, E> {
    classify_motion_with_deferred_settings(
        speed,
        settings.mean_daily_motion,
        settings.stationary_fraction,
        || Ok(settings),
        speed_sampler,
    )
}

/// Classify a speed with the required mean/band and a deferred typed remainder.
///
/// Mean and stationary fraction are read before the stationary-band test, even
/// for negative speeds. The provider is called at most once: a sampled station
/// needs its day offset, and positive motion needs the slow/fast fractions.
/// Unknown speed/mean, an unsampled station and ordinary retrograde motion need
/// no remainder. The provider's mean and stationary fields are ignored because
/// those inputs are already fixed by the explicit head arguments.
///
/// Speeds are degrees per day, fractions dimensionless and sample offsets days.
/// This is the same decision kernel used by [`classify_motion_with_settings`].
///
/// # Errors
///
/// A required configuration or sampler failure propagates unchanged. No second
/// provider invocation or replacement sample is requested.
pub fn classify_motion_with_deferred_settings<E>(
    speed: Option<f64>,
    mean_daily_motion: Option<f64>,
    stationary_fraction: f64,
    settings: impl FnOnce() -> Result<MotionSettings, E>,
    speed_sampler: Option<&dyn Fn(f64) -> Result<Option<f64>, E>>,
) -> Result<Option<MotionState>, E> {
    let (Some(speed), Some(mean)) = (speed, mean_daily_motion) else {
        return Ok(None);
    };
    if speed.abs() < mean * stationary_fraction {
        if let Some(sample) = speed_sampler {
            let settings = settings()?;
            if let Some(later) = sample(settings.trend_delta_days)? {
                if later < speed {
                    return Ok(Some(MotionState::StationaryRetrograde));
                }
                if later > speed {
                    return Ok(Some(MotionState::StationaryDirect));
                }
            }
        }
        return Ok(Some(MotionState::Stationary));
    }
    if speed < 0.0 {
        return Ok(Some(MotionState::Retrograde));
    }
    let settings = settings()?;
    if speed > mean * settings.fast_fraction {
        return Ok(Some(MotionState::Fast));
    }
    if speed < mean * settings.slow_fraction {
        return Ok(Some(MotionState::Slow));
    }
    Ok(Some(MotionState::Average))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn configured_sampler_error_propagates_only_inside_stationary_band() {
        let sample = |_| Err::<Option<f64>, _>("sample failed");
        let settings = MotionSettings::for_point("Mercury");
        assert_eq!(
            classify_motion_with_settings(Some(0.05), settings, Some(&sample)),
            Err("sample failed")
        );
        assert_eq!(
            classify_motion_with_settings(Some(-0.5), settings, Some(&sample)),
            Ok(Some(MotionState::Retrograde))
        );
        assert_eq!(
            classify_motion_with_settings(None, settings, Some(&sample)),
            Ok(None)
        );
    }

    #[test]
    fn configured_motion_uses_owned_thresholds_and_typed_sample_offset() {
        let settings = MotionSettings {
            mean_daily_motion: Some(2.0),
            stationary_fraction: 0.25,
            slow_fraction: 0.75,
            fast_fraction: 1.5,
            trend_delta_days: 2.5,
        };
        let sample = |offset| {
            assert_eq!(offset, 2.5);
            Ok::<_, ()>(Some(-0.1))
        };
        assert_eq!(
            classify_motion_with_settings(Some(0.4), settings, Some(&sample)),
            Ok(Some(MotionState::StationaryRetrograde))
        );
        assert_eq!(
            classify_motion_with_settings::<()>(Some(3.0), settings, None),
            Ok(Some(MotionState::Average))
        );
    }

    #[test]
    fn mean_table_covers_ten_bodies() {
        let table = mean_daily_motion_degrees();
        assert_eq!(table.len(), 10);
        assert_eq!(table["Sun"], 0.9856);
        assert_eq!(table["Moon"], 13.176);
        assert_eq!(table["Pluto"], 0.004);
        for (&name, &mean) in table {
            assert_eq!(
                MotionSettings::for_point(name).mean_daily_motion,
                Some(mean)
            );
        }
        for name in ["", "mercury", "Mercury ", "☿", "Ｍｅｒｃｕｒｙ"] {
            assert!(!table.contains_key(name));
            assert_eq!(MotionSettings::for_point(name).mean_daily_motion, None);
        }
    }

    #[test]
    fn unknown_body_or_speed_is_none() {
        assert_eq!(classify_motion_state("Mercury", None, None), None);
        assert_eq!(
            classify_motion_state("True_North_Lunar_Node", Some(0.05), None),
            None
        );
        assert_eq!(classify_motion_state("Regulus", Some(0.0), None), None);
        assert_eq!(classify_motion_state("First_House", Some(1.0), None), None);
    }

    #[test]
    fn stationary_band_wins_over_sign() {
        // Mercury mean 1.383: band is |speed| < 0.06915. A small negative
        // speed is a station, not a retrograde.
        assert_eq!(
            classify_motion_state("Mercury", Some(-0.05), None),
            Some(MotionState::Stationary)
        );
        assert_eq!(
            classify_motion_state("Mercury", Some(-0.5), None),
            Some(MotionState::Retrograde)
        );
    }

    #[test]
    fn trend_resolves_the_two_stations() {
        let falling = |_: f64| Some(-0.1);
        let rising = |_: f64| Some(0.1);
        let same = |_: f64| Some(0.05);
        assert_eq!(
            classify_motion_state("Mercury", Some(0.05), Some(&falling)),
            Some(MotionState::StationaryRetrograde)
        );
        assert_eq!(
            classify_motion_state("Mercury", Some(-0.05), Some(&rising)),
            Some(MotionState::StationaryDirect)
        );
        // Unchanged speed or a failed sample: generic stationary, not a guess.
        assert_eq!(
            classify_motion_state("Mercury", Some(0.05), Some(&same)),
            Some(MotionState::Stationary)
        );
        assert_eq!(
            classify_motion_state("Mercury", Some(0.05), Some(&|_| None)),
            Some(MotionState::Stationary)
        );
        assert_eq!(
            classify_motion_state("Mercury", Some(0.05), None),
            Some(MotionState::Stationary)
        );
    }

    #[test]
    fn slow_average_fast_thresholds() {
        // Venus mean 1.2: slow below 0.96, fast above 1.44.
        assert_eq!(
            classify_motion_state("Venus", Some(0.5), None),
            Some(MotionState::Slow)
        );
        assert_eq!(
            classify_motion_state("Venus", Some(1.0), None),
            Some(MotionState::Average)
        );
        assert_eq!(
            classify_motion_state("Venus", Some(1.5), None),
            Some(MotionState::Fast)
        );
        // `1.2 * 0.8` is exactly the `0.96` double, so the strict `<`
        // falls through to average — verified against the source
        // expression, which computes the identical product.
        assert_eq!(
            classify_motion_state("Venus", Some(0.96), None),
            Some(MotionState::Average)
        );
        assert_eq!(
            classify_motion_state("Venus", Some(0.95), None),
            Some(MotionState::Slow)
        );
        assert_eq!(
            classify_motion_state("Venus", Some(1.44), None),
            Some(MotionState::Average)
        );
        // Exact band edge is not stationary (it is slow: far below 80%
        // of the mean — the assertion pins the strict `<`, not the class).
        assert_eq!(
            classify_motion_state("Mercury", Some(1.383 * 0.05), None),
            Some(MotionState::Slow)
        );
    }

    #[test]
    fn sun_never_retrograde_moon_average_band() {
        assert_eq!(
            classify_motion_state("Sun", Some(0.9856), None),
            Some(MotionState::Average)
        );
        assert_eq!(
            classify_motion_state("Sun", Some(1.3), None),
            Some(MotionState::Fast)
        );
        assert_eq!(
            classify_motion_state("Moon", Some(14.5), None),
            Some(MotionState::Average)
        );
    }
}

#[cfg(test)]
mod deferred_configuration_tests {
    use super::*;
    use std::cell::Cell;
    #[test]
    fn negative_motion_keeps_stationary_priority_without_unused_settings() {
        let settings = MotionSettings::for_point("Mercury");
        for (speed, expected) in [
            (Some(-0.05), Some(MotionState::Stationary)),
            (Some(-0.5), Some(MotionState::Retrograde)),
            (None, None),
        ] {
            let calls = Cell::new(0);
            let result = classify_motion_with_deferred_settings::<&str>(
                speed,
                settings.mean_daily_motion,
                settings.stationary_fraction,
                || {
                    calls.set(calls.get() + 1);
                    Err("unused settings must not be requested")
                },
                None,
            );
            assert_eq!(result, Ok(expected));
            assert_eq!(calls.get(), 0);
        }
        let calls = Cell::new(0);
        let result = classify_motion_with_deferred_settings::<&str>(
            Some(-0.5),
            None,
            settings.stationary_fraction,
            || {
                calls.set(calls.get() + 1);
                Err("unknown body needs no remainder")
            },
            None,
        );
        assert_eq!(result, Ok(None));
        assert_eq!(calls.get(), 0);
    }
    #[test]
    fn required_settings_and_sampler_are_each_requested_once_with_original_errors() {
        let mut settings = MotionSettings::for_point("Mercury");
        settings.trend_delta_days = 2.5;
        let configuration_calls = Cell::new(0);
        let sample_calls = Cell::new(0);
        let sample = |offset| {
            sample_calls.set(sample_calls.get() + 1);
            assert_eq!(offset, 2.5);
            Err::<Option<f64>, _>("original sample failure")
        };
        let result = classify_motion_with_deferred_settings(
            Some(-0.05),
            settings.mean_daily_motion,
            settings.stationary_fraction,
            || {
                configuration_calls.set(configuration_calls.get() + 1);
                Ok(settings)
            },
            Some(&sample),
        );
        assert_eq!(result, Err("original sample failure"));
        assert_eq!(configuration_calls.get(), 1);
        assert_eq!(sample_calls.get(), 1);
        let result = classify_motion_with_deferred_settings::<&str>(
            Some(1.0),
            settings.mean_daily_motion,
            settings.stationary_fraction,
            || Err("original settings failure"),
            None,
        );
        assert_eq!(result, Err("original settings failure"));
    }
}
