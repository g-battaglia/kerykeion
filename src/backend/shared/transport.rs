//! Public position flags and event/result layouts for the native SDK adapters.

use crate::backend::session::configuration::PositionConfiguration;
use crate::foundation::enums::ZodiacType;
use crate::foundation::systems::Perspective;

pub(crate) trait FlagLayout {
    const DEFAULT_POSITION: i32;
    const SIDEREAL: i32;
    const HELIOCENTRIC: i32;
    const TRUE_POSITION: i32;
    const BARYCENTRIC: i32;
    const TOPOCENTRIC: i32;
}

/// Apply the public convenience flags to the captured raw position word.
pub(crate) fn position_flags<Engine: FlagLayout>(configuration: &PositionConfiguration) -> i32 {
    let mut flags = configuration.flags.unwrap_or(Engine::DEFAULT_POSITION);
    if configuration.zodiac == Some(ZodiacType::Sidereal) {
        flags |= Engine::SIDEREAL;
    }
    flags
        | match configuration.perspective {
            Some(Perspective::Heliocentric) => Engine::HELIOCENTRIC,
            Some(Perspective::TrueGeocentric) => Engine::TRUE_POSITION,
            Some(Perspective::Barycentric) => Engine::BARYCENTRIC,
            Some(Perspective::Topocentric) => Engine::TOPOCENTRIC,
            _ => 0,
        }
}

pub(crate) trait NativeTarget {
    fn body(id: i32) -> Self;
    fn star(name: String) -> Self;
}

/// Retain the declared body when the optional star selector is empty.
pub(crate) fn target<Target: NativeTarget>(body: i32, star: Option<&str>) -> Target {
    match star.filter(|name| !name.is_empty()) {
        Some(name) => Target::star(name.to_owned()),
        None => Target::body(body),
    }
}

pub(crate) enum RiseTimeWords {
    Ten([f64; 10]),
    One(f64),
    Absent,
}

/// Populate the public event array with the actual words and reserved zeros.
pub(crate) fn rise_times(times: impl Into<RiseTimeWords>) -> [f64; 10] {
    match times.into() {
        RiseTimeWords::Ten(values) => values,
        RiseTimeWords::One(time) => {
            let mut protocol = [0.0; 10];
            protocol[0] = time;
            protocol
        }
        RiseTimeWords::Absent => [0.0; 10],
    }
}

pub(crate) enum SolarTimeWords {
    Ten([f64; 10]),
    Seven([f64; 7]),
}

/// Retain all solar contact words and leave unused tail positions zero.
pub(crate) fn solar_times(times: impl Into<SolarTimeWords>) -> [f64; 10] {
    match times.into() {
        SolarTimeWords::Ten(values) => values,
        SolarTimeWords::Seven(values) => {
            let mut protocol = [0.0; 10];
            protocol[..7].copy_from_slice(&values);
            protocol
        }
    }
}

pub(crate) trait NativeCalendar: Sized {
    fn decode_flag(flag: i32) -> Option<Self>;
}

/// Decode the native civil calendar flag and report unsupported flags.
pub(crate) fn raw_utc_calendar<Calendar: NativeCalendar>(flag: i32) -> crate::Result<Calendar> {
    Calendar::decode_flag(flag).ok_or_else(|| {
        crate::KerykeionError::InvalidConfiguration("UTC calendar must be 0 or 1".into())
    })
}

pub(crate) trait PublicWords {
    type Output;

    fn into_words(self) -> Self::Output;
}

/// Project the typed SDK result into the transport's original field order.
pub(crate) fn output_words<Result: PublicWords>(result: Result) -> Result::Output {
    result.into_words()
}

macro_rules! bind_transport {
    ($scope:ident, $engine:ident, $module:path) => {
        mod $scope {
            use super::{
                FlagLayout, NativeCalendar, NativeTarget, PublicWords, RiseTimeWords,
                SolarTimeWords,
            };
            use crate::backend::shared::$engine;
            use $module as api;

            impl FlagLayout for $engine {
                const DEFAULT_POSITION: i32 = api::FLG_SWIEPH | api::FLG_SPEED;
                const SIDEREAL: i32 = api::FLG_SIDEREAL;
                const HELIOCENTRIC: i32 = api::FLG_HELCTR;
                const TRUE_POSITION: i32 = api::FLG_TRUEPOS;
                const BARYCENTRIC: i32 = api::FLG_BARYCTR;
                const TOPOCENTRIC: i32 = api::FLG_TOPOCTR;
            }

            impl NativeTarget for api::Target {
                fn body(id: i32) -> Self {
                    Self::Body(id)
                }
                fn star(name: String) -> Self {
                    Self::Star(name)
                }
            }

            impl From<api::RiseTransitTimes> for RiseTimeWords {
                fn from(times: api::RiseTransitTimes) -> Self {
                    match times {
                        api::RiseTransitTimes::Ten(values) => Self::Ten(values),
                        api::RiseTransitTimes::One(values) => Self::One(values[0]),
                        api::RiseTransitTimes::Absent => Self::Absent,
                    }
                }
            }

            impl From<api::LocalSolarTimes> for SolarTimeWords {
                fn from(times: api::LocalSolarTimes) -> Self {
                    match times {
                        api::LocalSolarTimes::Ten(values) => Self::Ten(values),
                        api::LocalSolarTimes::Seven(values) => Self::Seven(values),
                    }
                }
            }

            impl NativeCalendar for api::Calendar {
                fn decode_flag(flag: i32) -> Option<Self> {
                    Self::from_flag(flag).ok()
                }
            }

            impl PublicWords for api::UtcDateTime {
                type Output = (i32, i32, i32, i32, i32, f64);
                fn into_words(self) -> Self::Output {
                    (
                        self.year,
                        self.month,
                        self.day,
                        self.hour,
                        self.minute,
                        self.second,
                    )
                }
            }
            impl PublicWords for api::JulDays {
                type Output = (f64, f64);
                fn into_words(self) -> Self::Output {
                    (self.tt, self.ut1)
                }
            }
            impl PublicWords for api::Ayanamsha {
                type Output = (i32, f64);
                fn into_words(self) -> Self::Output {
                    (self.returned_flags, self.value)
                }
            }
            impl PublicWords for api::NodesApsides {
                type Output = [[f64; 6]; 4];
                fn into_words(self) -> Self::Output {
                    [
                        self.ascending,
                        self.descending,
                        self.perihelion,
                        self.aphelion,
                    ]
                }
            }
            impl PublicWords for api::Phenomena {
                type Output = (i32, [f64; 20]);
                fn into_words(self) -> Self::Output {
                    (self.returned_flags, self.values)
                }
            }
            impl PublicWords for api::Horizontal {
                type Output = [f64; 3];
                fn into_words(self) -> Self::Output {
                    [self.azimuth, self.true_altitude, self.apparent_altitude]
                }
            }
        }
    };
}

#[cfg(feature = "libephemeris")]
bind_transport!(leb, LibApi, libephemeris_core::api);
