//! Signs proved from bounds on physical motion, without reading the ephemeris.
//!
//! The searches sample a longitude (or a speed) on a grid and halve brackets, but
//! use only the side of a boundary on which each sample falls. For a physical body
//! most of those sides follow from positions already read: a function `f` with
//! `|f''| <= C` differs from the line through its values at `a` and `b` by at most
//! `C / 2 * |x - a| * |x - b|`, between the two samples and beyond them.
//!
//! An estimate replaces a read only when its error cannot change the side. The
//! grid, the midpoints and the returned instants are therefore those of the
//! complete search. Bounds describe apparent geocentric positions, tropical or
//! sidereal, and apply only with a proof of [`ContinuousMotion`].
//!
//! The Sun bends the light of a planet behind it. Close to a conjunction this
//! moves the longitude by some thousandths of a degree within hours, which no
//! useful bound of the second derivative allows. [`SolarRegion`] marks those
//! days: nothing is estimated from their reads, and estimates of them carry an
//! error far larger than the bending.

use crate::backend::ContinuousMotion;
use crate::configuration::settings::BodyId;

/// Largest rates of one body's apparent geocentric ecliptic longitude.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct MotionBounds {
    /// Slowest and fastest speed in degrees/day; negative values are retrograde.
    pub(crate) speed: [f64; 2],
    /// Acceleration in degrees/day².
    pub(crate) acceleration: f64,
    /// Rate of the acceleration in degrees/day³.
    pub(crate) jerk: f64,
    /// Rounding, joins between ephemeris segments and light bent by Jupiter or
    /// Saturn, in degrees.
    longitude_noise: f64,
    /// The same irregularities of served speeds, in degrees/day.
    speed_noise: f64,
    /// Those irregularities around the stations, which never happen near the Sun.
    station_speed_noise: f64,
    /// Whether the body can pass behind the Sun.
    pub(crate) bent_by_sun: bool,
}

/// Julian days over which the bounds were measured, from 1858 to 2132.
const MEASURED_DAYS: std::ops::RangeInclusive<f64> = 2_400_002.0..=2_499_998.0;

/// Largest rounding and joins of served longitudes, in degrees.
const PLAIN_LONGITUDE_NOISE: f64 = 1e-7;

/// Bounds over the range of `motion`, for the bodies whose motion was measured.
///
/// They exceed the largest values found four times a day over [`MEASURED_DAYS`],
/// away from the solar region. Other bodies and epochs return `None` and keep the
/// complete search.
pub(crate) fn motion_bounds(body: BodyId, motion: ContinuousMotion) -> Option<MotionBounds> {
    if !motion.range().iter().all(|day| MEASURED_DAYS.contains(day)) {
        return None;
    }
    let (speed, acceleration, jerk) = match body.raw() {
        0 => ([0.9, 1.1], 0.002, 0.0002),
        1 => ([11.0, 16.2], 0.8, 0.35),
        2 => ([-1.8, 2.6], 0.25, 0.08),
        3 => ([-0.9, 1.5], 0.08, 0.009),
        4 => ([-0.6, 1.0], 0.035, 0.0025),
        5 => ([-0.2, 0.3], 0.006, 0.0003),
        6 => ([-0.13, 0.18], 0.004, 0.0002),
        7 => ([-0.07, 0.09], 0.002, 0.0002),
        8 => ([-0.05, 0.06], 0.001, 0.0002),
        9 => ([-0.05, 0.07], 0.001, 0.0002),
        _ => return None,
    };
    let (longitude_noise, speed_noise) = match body.raw() {
        1 => (2.5e-7, 4e-6),
        // Farther than Jupiter, which bends light by up to 5e-6 degrees.
        6..=9 => (1.5e-5, 1e-3),
        _ => (PLAIN_LONGITUDE_NOISE, 1e-6),
    };
    // Uranus will be slow while it passes Jupiter at one minute of arc in 2038.
    // The other approaches of slow planets to Jupiter and Saturn are too distant.
    let station_speed_noise = if body.raw() == 7 { 5e-5 } else { 2e-7 };
    Some(MotionBounds {
        speed,
        acceleration,
        jerk,
        longitude_noise,
        speed_noise,
        station_speed_noise,
        bent_by_sun: body.raw() > 1,
    })
}

/// Largest change by the solar bending of the speed of Mercury and Venus, then
/// of a farther planet, in degrees/day.
///
/// The engine caps the bending within 0.08 degrees of the solar center. Every
/// planet behind the Sun moves forward faster than its change, so its served
/// speed is positive there too.
const SOLAR_SPEED_CHANGES: [f64; 2] = [0.05, 0.022];

impl MotionBounds {
    /// Longest useful gap between two speeds whose interpolation may still prove
    /// the direction at a usual speed.
    pub(crate) fn days_between_speeds(self) -> f64 {
        (2.8 * self.speed[1] / self.jerk).sqrt()
    }

    /// Speed between two reads, when its direction is certain.
    pub(crate) fn certain_direction(
        self,
        [first, second]: [(f64, f64); 2],
        julian_day: f64,
    ) -> Option<f64> {
        let (before, after) = (julian_day - first.0, second.0 - julian_day);
        let speed = (first.1 * after + second.1 * before) / (before + after);
        // Speeds are never this small or negative behind the Sun.
        let bent = first.1.max(second.1) > 0.002;
        let noise = match bent {
            true => SOLAR_SPEED_CHANGES[usize::from(self.speed[1] <= 1.0)],
            false => self.station_speed_noise,
        };
        let error = 0.5 * self.jerk * before * after + noise;
        (speed.abs() > error).then_some(speed)
    }

    /// Bounds of a planet at least a degree from Jupiter and Saturn.
    pub(crate) fn without_giants(self) -> Self {
        Self {
            longitude_noise: self.longitude_noise.min(PLAIN_LONGITUDE_NOISE),
            ..self
        }
    }
}

/// Longitudes at which the light of a planet may be bent by the Sun.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SolarRegion {
    /// Julian day of the real solar read.
    day: f64,
    /// Real solar longitude minus [`low_precision_sun`], due to the zodiac.
    offset: f64,
}

/// Tropical solar longitude, well within a tenth of a degree in this era.
fn low_precision_sun(julian_day: f64) -> f64 {
    let days = julian_day - 2_451_545.0;
    let anomaly = (357.528 + 0.985_600_3 * days).to_radians();
    280.46 + 0.985_647_4 * days + 1.915 * anomaly.sin() + 0.02 * (2.0 * anomaly).sin()
}

impl SolarRegion {
    /// Error of an estimate inside the region, in degrees. The light is bent by
    /// less than a hundredth of a degree.
    pub(crate) const ERROR: f64 = 0.1;

    /// Region around the Sun, whose longitude was read at `day` in the same zodiac.
    pub(crate) fn from_sun(day: f64, longitude: f64) -> Self {
        Self {
            day,
            offset: longitude - low_precision_sun(day),
        }
    }

    /// Whether a body of `bounds` at `longitude`, known within `error`, may be
    /// inside. The bending is as smooth as the orbits from three degrees on. One
    /// more degree covers the solar formula, and the rest the change of the
    /// zodiacal origin, which moves by one degree in seventy years.
    pub(crate) fn may_contain(
        self,
        bounds: MotionBounds,
        julian_day: f64,
        longitude: f64,
        error: f64,
    ) -> bool {
        let sun = low_precision_sun(julian_day) + self.offset;
        let reach = 4.0 + (julian_day - self.day).abs() / 25_000.0;
        bounds.bent_by_sun
            && crate::foundation::utilities::wrap_180(longitude - sun).abs() <= reach + error
    }
}

/// A value and the largest distance at which the true one can lie.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Estimate {
    /// Estimated value.
    pub(crate) value: f64,
    /// Largest absolute error.
    pub(crate) error: f64,
}

/// Number of recent reads kept as the basis of later estimates.
const RETAINED_READS: usize = 4;

/// Recent reads of one smooth quantity.
#[derive(Debug, Clone)]
pub(crate) struct SmoothReads {
    /// Reads as (Julian day, value); the oldest one is replaced first.
    reads: [(f64, f64); RETAINED_READS],
    /// Number of occupied entries.
    count: usize,
    /// Entry to replace next.
    next: usize,
    /// Middle of the range of the first derivative.
    middle_slope: f64,
    /// Largest distance of the first derivative from its middle.
    slope_spread: f64,
    /// Bound of the second derivative.
    curvature: f64,
    /// Bound of the irregularities of a single read.
    noise: f64,
    /// Where longitudes of these bounds are not smooth.
    solar: Option<(SolarRegion, MotionBounds)>,
    /// Whether values are angles modulo 360 degrees.
    circular: bool,
}

impl SmoothReads {
    /// Longitudes in degrees, modulo a full circle. A body that can pass behind
    /// the Sun must have its `solar` region.
    pub(crate) fn longitudes(bounds: MotionBounds, solar: Option<SolarRegion>) -> Self {
        debug_assert!(solar.is_some() || !bounds.bent_by_sun);
        Self {
            solar: solar.map(|region| (region, bounds)),
            ..Self::new(
                bounds.speed,
                bounds.acceleration,
                bounds.longitude_noise,
                true,
            )
        }
    }

    /// Longitudes of `first` minus those of `second`, modulo a full circle.
    /// Neither body may be inside a [`SolarRegion`].
    pub(crate) fn separations(first: MotionBounds, second: MotionBounds) -> Self {
        Self::new(
            [
                first.speed[0] - second.speed[1],
                first.speed[1] - second.speed[0],
            ],
            first.acceleration + second.acceleration,
            first.longitude_noise + second.longitude_noise,
            true,
        )
    }

    /// Longitude speeds in degrees/day between two speeds of opposite sign.
    ///
    /// `None` without a change of direction, or when it is too large for a
    /// station: one of the speeds then belongs to a planet behind the Sun.
    pub(crate) fn around_station(
        bounds: MotionBounds,
        [first, second]: [(f64, f64); 2],
    ) -> Option<Self> {
        if first.1 * second.1 >= 0.0
            || (second.1 - first.1).abs() > bounds.acceleration * (second.0 - first.0).abs()
        {
            return None;
        }
        let mut reads = Self::new(
            [-bounds.acceleration, bounds.acceleration],
            bounds.jerk,
            bounds.station_speed_noise,
            false,
        );
        reads.record(first.0, first.1);
        reads.record(second.0, second.1);
        Some(reads)
    }

    fn new(slope: [f64; 2], curvature: f64, noise: f64, circular: bool) -> Self {
        Self {
            reads: [(0.0, 0.0); RETAINED_READS],
            count: 0,
            next: 0,
            middle_slope: 0.5 * (slope[0] + slope[1]),
            slope_spread: 0.5 * (slope[1] - slope[0]),
            curvature,
            noise,
            solar: None,
            circular,
        }
    }

    /// Keep one real read, unless the Sun may have moved it.
    pub(crate) fn record(&mut self, julian_day: f64, value: f64) {
        let known = &self.reads[..self.count];
        if !julian_day.is_finite()
            || !value.is_finite()
            || known.iter().any(|(day, _)| *day == julian_day)
            || self
                .solar
                .is_some_and(|(region, bounds)| region.may_contain(bounds, julian_day, value, 0.0))
        {
            return;
        }
        self.reads[self.next] = (julian_day, value);
        self.next = (self.next + 1) % RETAINED_READS;
        self.count = (self.count + 1).min(RETAINED_READS);
    }

    /// Value already read at exactly this instant.
    pub(crate) fn known(&self, julian_day: f64) -> Option<f64> {
        self.reads[..self.count]
            .iter()
            .find(|(day, _)| *day == julian_day)
            .map(|(_, value)| *value)
    }

    /// Best estimate at `julian_day`, once at least one value was read.
    pub(crate) fn estimate(&self, julian_day: f64) -> Option<Estimate> {
        let noise = self.noise;
        let mut best: Option<Estimate> = None;
        let mut consider = |value: f64, error: f64| {
            if best.is_none_or(|known| error < known.error) {
                best = Some(Estimate { value, error });
            }
        };
        for (index, &(first_day, first)) in self.reads[..self.count].iter().enumerate() {
            let from_first = julian_day - first_day;
            consider(
                first + self.middle_slope * from_first,
                self.slope_spread * from_first.abs() + noise,
            );
            for &(second_day, second) in &self.reads[index + 1..self.count] {
                let gap = second_day - first_day;
                let mut change = second - first;
                if self.circular {
                    // Longer gaps leave the number of whole turns unknown.
                    if self.slope_spread * gap.abs() >= 170.0 {
                        continue;
                    }
                    let expected = self.middle_slope * gap;
                    change = expected + crate::foundation::utilities::wrap_180(change - expected);
                }
                let from_second = julian_day - second_day;
                let amplification = (from_first.abs() + from_second.abs()) / gap.abs();
                consider(
                    first + change * (from_first / gap),
                    0.5 * self.curvature * from_first.abs() * from_second.abs()
                        + noise * amplification,
                );
            }
        }
        let mut best = best?;
        if self.solar.is_some_and(|(region, bounds)| {
            region.may_contain(bounds, julian_day, best.value, best.error)
        }) {
            best.error += SolarRegion::ERROR;
        }
        Some(best)
    }
}

/// One longitude in degrees and its speed in degrees/day.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct MotionSample {
    /// Julian day (UT) of the read.
    pub(crate) julian_day: f64,
    /// Longitude modulo 360 degrees.
    pub(crate) longitude: f64,
    /// Longitude speed.
    pub(crate) speed: f64,
}

/// Longitude and speed between two reads, by cubic Hermite interpolation.
///
/// The cubic matches both values and both speeds, and its constant third
/// derivative is an average of the true one. The third derivative of the error is
/// then at most twice the jerk bound `J`, which limits the longitude error to
/// `8 / 162 * J * h³` and the speed error to `J * h² / 4` over a gap of `h` days.
/// Neither read nor the result may be inside a [`SolarRegion`].
pub(crate) fn between(
    bounds: MotionBounds,
    left: MotionSample,
    right: MotionSample,
    julian_day: f64,
) -> (Estimate, Estimate) {
    let gap = right.julian_day - left.julian_day;
    let part = (julian_day - left.julian_day) / gap;
    let expected = 0.5 * (bounds.speed[0] + bounds.speed[1]) * gap;
    let change = expected
        + crate::foundation::utilities::wrap_180(right.longitude - left.longitude - expected);
    let (noise, speed_noise) = (bounds.longitude_noise, bounds.speed_noise);
    let square = part * part;
    let cube = square * part;
    let longitude = left.longitude
        + gap * left.speed * (cube - 2.0 * square + part)
        + change * (3.0 * square - 2.0 * cube)
        + gap * right.speed * (cube - square);
    let speed = left.speed * (3.0 * square - 4.0 * part + 1.0)
        + change / gap * 6.0 * (part - square)
        + right.speed * (3.0 * square - 2.0 * part);
    (
        Estimate {
            value: longitude,
            error: 0.05 * bounds.jerk * gap * gap * gap + noise + 0.3 * gap * speed_noise,
        },
        Estimate {
            value: speed,
            error: 0.25 * bounds.jerk * gap * gap + 2.0 * speed_noise + 3.0 * noise / gap,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::{
        EclipticPosition, EngineId, EphemerisSource, PositionRequest, PositionService,
        PrecisionClass,
    };
    use crate::foundation::enums::ZodiacType;
    use crate::foundation::error::{KerykeionError, Result};
    use crate::sky::{ingresses, lunations, mundane_aspects, stations};
    use std::cell::Cell;

    /// Mean longitude, mean speed, then amplitude and period of one oscillation.
    const ORBITS: [(f64, f64, f64, f64); 10] = [
        (280.0, 0.9856, 1.9, 365.25),
        (218.0, 13.1764, 6.3, 27.55),
        (250.0, 0.9856, 23.0, 115.9),
        (180.0, 0.9856, 46.0, 583.9),
        (355.0, 0.5240, 38.0, 779.9),
        (34.0, 0.0831, 11.0, 398.9),
        (50.0, 0.0334, 6.0, 378.1),
        (314.0, 0.0117, 3.0, 369.7),
        (304.0, 0.0060, 2.0, 367.5),
        (251.0, 0.0040, 1.7, 366.7),
    ];
    const EPOCH: f64 = 2_451_545.0;

    /// Smooth sky whose bodies respect [`motion_bounds`].
    struct Sky {
        physical: bool,
        reads: Cell<usize>,
        /// Last served Julian day.
        end: f64,
    }
    impl PositionService for Sky {
        fn engine(&self) -> EngineId {
            EngineId::External("smooth sky")
        }
        fn continuous_motion(&self, range: [f64; 2], _: usize) -> Option<ContinuousMotion> {
            (self.physical && range[1] <= self.end).then(|| ContinuousMotion::over(range))
        }
        fn position(&self, request: &PositionRequest) -> Result<EclipticPosition> {
            self.reads.set(self.reads.get() + 1);
            if request.julian_day > self.end {
                return Err(KerykeionError::BackendFailure(format!(
                    "no data at {}",
                    request.julian_day
                )));
            }
            let days = request.julian_day - EPOCH;
            let orbit = |body: usize| {
                let (mean, rate, amplitude, period) = ORBITS[body];
                let frequency = std::f64::consts::TAU / period;
                let (sine, cosine) = (frequency * days).sin_cos();
                (
                    mean + rate * days + amplitude * sine,
                    rate + amplitude * frequency * cosine,
                )
            };
            let body = request.body.raw() as usize;
            let (mut longitude, mut speed) = orbit(body);
            if body > 1 {
                // Light bent by the Sun, as strong as for a planet behind it.
                let (sun, solar_speed) = orbit(0);
                let half = (0.5 * (longitude - sun)).to_radians();
                // Close to the angular distance, and infinite at the opposition.
                let distance = 2.0 * half.tan().to_degrees();
                let square = distance * distance + 0.0064;
                longitude += 1.3e-4 * distance / square;
                speed += 1.3e-4 * (0.0128 - square) / (square * square) / half.cos().powi(2)
                    * (speed - solar_speed);
            }
            Ok(EclipticPosition {
                longitude: longitude.rem_euclid(360.0),
                latitude: 0.0,
                distance: 1.0,
                longitude_speed: speed,
                latitude_speed: 0.0,
                distance_speed: 0.0,
                declination: 0.0,
                source: EphemerisSource::Other,
                precision_class: PrecisionClass::Ephemeris,
                source_is_requested: true,
            })
        }
    }

    /// Same outcome with and without estimates, and the reads of both searches.
    fn compared<T: std::fmt::Debug>(end: f64, search: impl Fn(&Sky) -> Result<T>) -> [usize; 2] {
        let sky = [false, true].map(|physical| Sky {
            physical,
            reads: Cell::new(0),
            end,
        });
        let outcomes = [0, 1].map(|index| format!("{:?}", search(&sky[index])));
        assert_eq!(outcomes[0], outcomes[1]);
        sky.map(|sky| sky.reads.get())
    }

    #[test]
    fn synthetic_orbits_respect_the_published_bounds() {
        for (index, (_, rate, amplitude, period)) in ORBITS.into_iter().enumerate() {
            let bounds =
                motion_bounds(BodyId(index as i32), ContinuousMotion::over([EPOCH; 2])).unwrap();
            let frequency = std::f64::consts::TAU / period;
            let swing = amplitude * frequency;
            assert!(rate - swing > bounds.speed[0] && rate + swing < bounds.speed[1]);
            assert!(swing * frequency < bounds.acceleration);
            assert!(swing * frequency * frequency < bounds.jerk);
        }
        assert!(motion_bounds(BodyId(15), ContinuousMotion::over([EPOCH; 2])).is_none());
        assert!(motion_bounds(BodyId(0), ContinuousMotion::over([EPOCH, 2_600_000.0])).is_none());
    }

    #[test]
    fn estimates_contain_the_true_value() {
        let bounds = motion_bounds(BodyId(2), ContinuousMotion::over([EPOCH; 2])).unwrap();
        let sky = |day: f64| {
            let (mean, rate, amplitude, period) = ORBITS[2];
            let angle = std::f64::consts::TAU / period * day;
            MotionSample {
                julian_day: EPOCH + day,
                longitude: (mean + rate * day + amplitude * angle.sin()).rem_euclid(360.0),
                speed: rate + amplitude * std::f64::consts::TAU / period * angle.cos(),
            }
        };
        let wrap = crate::foundation::utilities::wrap_180;
        let mut longitudes =
            SmoothReads::longitudes(bounds, Some(SolarRegion::from_sun(EPOCH, 280.0)));
        assert!(longitudes.estimate(EPOCH).is_none());
        for step in 0..400 {
            let truth = sky(f64::from(step) * 1.7);
            if let Some(estimate) = longitudes.estimate(truth.julian_day) {
                assert!(wrap(estimate.value - truth.longitude).abs() <= estimate.error);
            }
            if step % 3 == 0 {
                longitudes.record(truth.julian_day, truth.longitude);
                let kept = longitudes.known(truth.julian_day);
                assert!(kept.is_none_or(|longitude| longitude == truth.longitude));
            }
            let (left, right) = (sky(f64::from(step)), sky(f64::from(step) + 2.0));
            let inside = sky(f64::from(step) + 0.7);
            let (longitude, speed) = between(bounds, left, right, inside.julian_day);
            assert!(wrap(longitude.value - inside.longitude).abs() <= longitude.error);
            assert!((speed.value - inside.speed).abs() <= speed.error);
        }
    }

    #[test]
    fn a_station_needs_opposite_and_near_speeds() {
        let bounds = motion_bounds(BodyId(4), ContinuousMotion::over([EPOCH; 2])).unwrap();
        let around = |second| SmoothReads::around_station(bounds, [(0.0, -0.05), (7.0, second)]);
        assert!(around(0.04).unwrap().estimate(3.0).is_some());
        // The same direction, then the jump of a planet behind the Sun.
        assert!(around(-0.01).is_none());
        assert!(around(0.6).is_none());
    }

    /// A sky that refuses one instant, and only the first time.
    struct RefusesOnce {
        sky: Sky,
        day: f64,
        attempts: Cell<usize>,
    }
    impl PositionService for RefusesOnce {
        fn engine(&self) -> EngineId {
            self.sky.engine()
        }
        fn continuous_motion(&self, range: [f64; 2], reads: usize) -> Option<ContinuousMotion> {
            self.sky.continuous_motion(range, reads)
        }
        fn position(&self, request: &PositionRequest) -> Result<EclipticPosition> {
            if request.julian_day == self.day {
                self.attempts.set(self.attempts.get() + 1);
                if self.attempts.get() == 1 {
                    return Err(KerykeionError::BackendFailure("refused once".into()));
                }
            }
            self.sky.position(request)
        }
    }

    #[test]
    fn a_failed_read_is_reported_and_never_repeated() {
        let frame = ZodiacType::Tropical;
        let end = EPOCH + 30.0;
        for physical in [false, true] {
            let refuse = |search: &dyn Fn(&RefusesOnce) -> Result<usize>| {
                let sky = RefusesOnce {
                    sky: Sky {
                        physical,
                        reads: Cell::new(0),
                        end: f64::INFINITY,
                    },
                    day: EPOCH,
                    attempts: Cell::new(0),
                };
                let error = search(&sky).unwrap_err().to_string();
                assert!(error.contains("refused once"), "{error}");
                assert_eq!(sky.attempts.get(), 1);
            };
            refuse(&|sky| {
                ingresses::SignIngressFactory::from_julian_day(sky, EPOCH, end, None, frame, None)
                    .map(|found| found.ingresses.len())
            });
            refuse(&|sky| {
                let provider = lunations::BackendSunMoon::new(sky, frame, None);
                lunations::try_compute_lunar_phase_jd(&provider, EPOCH, 0.0, true)
                    .map(|found| found.iter().count())
            });
            refuse(&|sky| {
                stations::RetrogradeStationFactory::from_julian_day(
                    sky, EPOCH, end, None, frame, None,
                )
                .map(|found| found.stations.len())
            });
            refuse(&|sky| {
                mundane_aspects::MundaneAspectFactory::from_julian_day_backend(
                    sky,
                    EPOCH,
                    end,
                    mundane_aspects::MundaneSearchOptions::default(),
                )
                .map(|found| found.aspects.len())
            });
        }
    }

    #[test]
    fn estimated_searches_repeat_the_complete_ones_with_fewer_reads() {
        let names = [
            "Sun", "Moon", "Mercury", "Venus", "Mars", "Jupiter", "Saturn", "Uranus", "Neptune",
            "Pluto",
        ];
        let frame = ZodiacType::Tropical;
        for start in [EPOCH, EPOCH + 1234.567, EPOCH + 9000.25] {
            // Complete coverage, then coverage that ends inside the range.
            for (served, saves) in [(f64::INFINITY, true), (start + 100.0, false)] {
                let end = start + 200.0;
                let counts = [
                    compared(served, |sky| {
                        lunations::LunationFinderFactory::from_julian_day(
                            sky, start, end, None, frame, None,
                        )
                    }),
                    compared(served, |sky| {
                        ingresses::SignIngressFactory::from_julian_day(
                            sky,
                            start,
                            end,
                            Some(&names),
                            frame,
                            None,
                        )
                    }),
                    compared(served, |sky| {
                        ingresses::SignIngressFactory::sign_periods_from_julian_day(
                            sky, start, end, None, frame, None,
                        )
                    }),
                    compared(served, |sky| {
                        stations::RetrogradeStationFactory::from_julian_day(
                            sky, start, end, None, frame, None,
                        )
                    }),
                    compared(served, |sky| {
                        stations::RetrogradeStationFactory::retrograde_periods_from_julian_day(
                            sky, start, end, None, frame, None,
                        )
                    }),
                    compared(served, |sky| {
                        mundane_aspects::MundaneAspectFactory::from_julian_day_backend(
                            sky,
                            start,
                            end,
                            mundane_aspects::MundaneSearchOptions::default(),
                        )
                    }),
                ];
                for (index, [complete, estimated]) in counts.into_iter().enumerate() {
                    // Stations read their weekly samples and estimate the rest.
                    let factor = if matches!(index, 3 | 4) { 1 } else { 2 };
                    assert!(
                        !saves || factor * estimated < complete,
                        "{estimated} {complete}"
                    );
                }
            }
        }
    }
}
