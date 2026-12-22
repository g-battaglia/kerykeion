//! Typed presentation inputs for Python datetime and timedelta model fields.

use chrono::Timelike;

/// Civil components of an offset-aware context timestamp.
#[derive(Clone, Copy, Debug)]
pub struct ContextCivilLabel {
    /// Civil year in 1 through 9999.
    pub year: i32,
    /// Month in 1 through 12.
    pub month: u32,
    /// Day within the selected month.
    pub day: u32,
    /// Local hour in 0 through 23.
    pub hour: u32,
    /// Minute in 0 through 59.
    pub minute: u32,
    /// Whole second in 0 through 59.
    pub second: u32,
    /// Subsecond field in microseconds.
    pub microsecond: u32,
}

/// A civil instant retaining the supplied UTC offset down to microseconds.
/// It contains no timezone service; the boundary supplies its resolved offset.
#[derive(Clone, Copy, Debug)]
pub struct ContextDateTime {
    local: chrono::NaiveDateTime,
    offset_microseconds: i64,
}
impl ContextDateTime {
    /// Validate public datetime components without executing a serializer.
    /// Years are 1..=9999, microseconds 0..=999999, and offsets strictly inside
    /// one day. Returns an invalid-datetime error for an impossible component.
    pub fn from_components(
        label: ContextCivilLabel,
        utc_offset: ContextDuration,
    ) -> crate::Result<Self> {
        let ContextCivilLabel {
            year,
            month,
            day,
            hour,
            minute,
            second,
            microsecond,
        } = label;
        let offset_microseconds = utc_offset.native().num_microseconds().ok_or_else(|| {
            crate::KerykeionError::InvalidDateTime(
                "context UTC offset exceeds native capacity".into(),
            )
        })?;
        let local = chrono::NaiveDate::from_ymd_opt(year, month, day)
            .filter(|_| (1..=9999).contains(&year))
            .and_then(|date| date.and_hms_micro_opt(hour, minute, second, microsecond))
            .filter(|_| offset_microseconds.unsigned_abs() < 86_400_000_000)
            .ok_or_else(|| {
                crate::KerykeionError::InvalidDateTime("invalid context datetime components".into())
            })?;
        Ok(Self {
            local,
            offset_microseconds,
        })
    }

    pub(super) fn from_native(moment: &chrono::DateTime<chrono::FixedOffset>) -> Self {
        Self {
            local: moment.naive_local(),
            offset_microseconds: i64::from(moment.offset().local_minus_utc()) * 1_000_000,
        }
    }

    /// ISO representation shared by canonical model inputs and native instants.
    /// Integral microseconds use six places; richer native nanoseconds use nine.
    pub(crate) fn isoformat(self) -> String {
        let local = self.local;
        let nanos = local.nanosecond();
        let format = if nanos == 0 {
            "%H:%M:%S"
        } else if nanos.is_multiple_of(1000) {
            "%H:%M:%S%.6f"
        } else {
            "%H:%M:%S%.9f"
        };
        let mut result = format!("{}T{}", local.date(), local.format(format));
        let offset = self.offset_microseconds.unsigned_abs();
        let seconds = offset / 1_000_000;
        let micros = offset % 1_000_000;
        result.push(if self.offset_microseconds < 0 {
            '-'
        } else {
            '+'
        });
        result.push_str(&format!("{:02}:{:02}", seconds / 3600, (seconds / 60) % 60));
        if !seconds.is_multiple_of(60) || micros != 0 {
            result.push_str(&format!(":{:02}", seconds % 60));
        }
        if micros != 0 {
            result.push_str(&format!(".{micros:06}"));
        }
        result
    }
}

/// A checked duration built from the three normalized timedelta components.
#[derive(Clone, Copy, Debug)]
pub struct ContextDuration(chrono::Duration);
impl ContextDuration {
    /// Convert days, seconds and microseconds to the existing native duration.
    /// Returns an overflow error outside chrono's checked duration capacity.
    pub fn from_components(days: i64, seconds: i64, microseconds: i64) -> crate::Result<Self> {
        chrono::Duration::try_days(days)
            .and_then(|duration| {
                chrono::Duration::try_seconds(seconds)
                    .and_then(|seconds| duration.checked_add(&seconds))
            })
            .and_then(|duration| {
                duration.checked_add(&chrono::Duration::microseconds(microseconds))
            })
            .map(Self)
            .ok_or_else(|| {
                crate::KerykeionError::NumericalOverflow(
                    "context duration exceeds native capacity".into(),
                )
            })
    }
    /// Return the checked native duration without recalculating its components.
    pub fn native(self) -> chrono::Duration {
        self.0
    }
}

/// Borrowed Sun metadata with already converted temporal primitives.
/// All selection and XML formatting remain in the shared predictive renderer.
#[derive(Clone, Copy)]
pub struct SunContext<'a> {
    /// Local aware sunrise.
    pub sunrise: Option<ContextDateTime>,
    /// Local aware sunset.
    pub sunset: Option<ContextDateTime>,
    /// Local aware solar noon.
    pub solar_noon: Option<ContextDateTime>,
    /// Duration of daylight.
    pub day_length: Option<ContextDuration>,
    /// Supplied apparent position.
    pub position: Option<&'a crate::sky::moon_phase::MoonPhaseSunPosition>,
    /// Supplied upcoming eclipse metadata.
    pub next_solar_eclipse: Option<&'a crate::sky::moon_phase::MoonPhaseSolarEclipse>,
}

/// Borrowed overview fields for a caller-owned canonical Moon model.
/// This view does not calculate or construct a replacement overview model.
#[derive(Clone, Copy)]
pub struct MoonContext<'a> {
    /// Supplied Unix seconds.
    pub timestamp: i64,
    /// Supplied display date.
    pub datestamp: &'a str,
    /// Optional Sun metadata and temporal values.
    pub sun: Option<SunContext<'a>>,
    /// Supplied Moon metadata.
    pub moon: &'a crate::sky::moon_phase::MoonPhaseMoonSummary,
    /// Optional supplied observer metadata.
    pub location: Option<&'a crate::sky::moon_phase::MoonPhaseLocation>,
}

/// Borrow only the declared point fields consumed by semantic XML.
/// No glyph, calculation or ancillary point metadata is manufactured.
#[derive(Clone, Copy)]
pub struct PointContext<'a> {
    /// Point display name.
    pub name: &'a str,
    /// Position inside its zodiac sign, degrees.
    pub position: f64,
    /// Hosting zodiac sign.
    pub sign: crate::foundation::enums::Sign,
    /// Absolute ecliptic longitude, degrees.
    pub abs_pos: f64,
    /// Modal quality.
    pub quality: crate::foundation::enums::Quality,
    /// Element.
    pub element: crate::foundation::enums::Element,
    /// Optional placed house.
    pub house: Option<crate::foundation::enums::HouseName>,
    /// Optional motion direction.
    pub retrograde: Option<bool>,
    /// Optional degrees per day.
    pub speed: Option<f64>,
    /// Optional equatorial declination, degrees.
    pub declination: Option<f64>,
    /// Optional supplied source label.
    pub source: Option<&'a str>,
    /// Optional supplied precision label.
    pub precision_class: Option<&'a str>,
}
impl<'a> From<&'a crate::foundation::models::ChartPoint> for PointContext<'a> {
    fn from(point: &'a crate::foundation::models::ChartPoint) -> Self {
        Self {
            name: &point.name,
            position: point.position,
            sign: point.sign,
            abs_pos: point.abs_pos,
            quality: point.quality,
            element: point.element,
            house: point.house,
            retrograde: point.retrograde,
            speed: point.speed,
            declination: point.declination,
            source: point.source.as_deref(),
            precision_class: point.precision_class.as_deref(),
        }
    }
}

/// Borrow the four lunar summary fields consumed by semantic XML.
#[derive(Clone, Copy)]
pub struct LunarContext<'a> {
    /// Supplied phase name.
    pub name: &'a str,
    /// Supplied lunation day.
    pub phase: i64,
    /// Sun-Moon separation in degrees.
    pub degrees_between: f64,
    /// Supplied phase glyph.
    pub emoji: &'a str,
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn canonical_datetime_conversion_keeps_subsecond_clock_and_offset() {
        let offset = ContextDuration::from_components(-1, 82776, 543211).unwrap();
        let value = ContextDateTime::from_components(
            ContextCivilLabel {
                year: 2000,
                month: 1,
                day: 1,
                hour: 6,
                minute: 7,
                second: 8,
                microsecond: 123456,
            },
            offset,
        )
        .unwrap();
        assert_eq!(
            value.isoformat(),
            "2000-01-01T06:07:08.123456-01:00:23.456789"
        );
        let utc = ContextDuration::from_components(0, 0, 0).unwrap();
        let value = ContextDateTime::from_components(
            ContextCivilLabel {
                year: 2000,
                month: 1,
                day: 1,
                hour: 12,
                minute: 0,
                second: 0,
                microsecond: 0,
            },
            utc,
        )
        .unwrap();
        assert_eq!(value.isoformat(), "2000-01-01T12:00:00+00:00");
    }

    #[test]
    fn native_and_supplied_instants_share_the_same_iso_formatter() {
        let native = chrono::FixedOffset::east_opt(5025)
            .unwrap()
            .with_ymd_and_hms(2000, 1, 1, 6, 7, 8)
            .single()
            .unwrap()
            .with_nanosecond(123_456_000)
            .unwrap();
        let offset = ContextDuration::from_components(0, 5025, 0).unwrap();
        let supplied = ContextDateTime::from_components(
            ContextCivilLabel {
                year: 2000,
                month: 1,
                day: 1,
                hour: 6,
                minute: 7,
                second: 8,
                microsecond: 123456,
            },
            offset,
        )
        .unwrap();
        assert_eq!(
            supplied.isoformat(),
            ContextDateTime::from_native(&native).isoformat()
        );
    }

    #[test]
    fn temporal_capacity_and_calendar_failures_are_explicit() {
        assert!(ContextDuration::from_components(i64::MAX, 0, 0).is_err());
        let utc = ContextDuration::from_components(0, 0, 0).unwrap();
        assert!(
            ContextDateTime::from_components(
                ContextCivilLabel {
                    year: 2001,
                    month: 2,
                    day: 29,
                    hour: 0,
                    minute: 0,
                    second: 0,
                    microsecond: 0
                },
                utc
            )
            .is_err()
        );
        let invalid = ContextDuration::from_components(1, 0, 0).unwrap();
        assert!(
            ContextDateTime::from_components(
                ContextCivilLabel {
                    year: 2000,
                    month: 1,
                    day: 1,
                    hour: 0,
                    minute: 0,
                    second: 0,
                    microsecond: 0
                },
                invalid
            )
            .is_err()
        );
    }
}
