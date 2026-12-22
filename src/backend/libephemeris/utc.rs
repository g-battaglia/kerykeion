//! Native UTC/calendar projection with separate observed and model-clock branches.
use super::{KerykeionError, LibEphemerisBackend, Result, map_leb_error};
use crate::backend::libephemeris::mapping::{civil_time, julian_days, raw_utc_calendar};
use crate::backend::session::RawCivilLabel;

/// Owned UTC admission failures, separate from native clock/domain failures.
///
/// Native public calendar failures retain their category and Display text.
/// Argument-only leap-label verdicts remain separate; no failed label receives
/// a substituted instant or a fabricated leap date.
#[derive(Debug)]
pub enum RawUtcError {
    /// The native public calendar/date/time error, with its original Display text.
    Public(String),
    /// The native calendar flag, finite-domain or model value error.
    Value(String),
    /// Native input validation not represented by a standard value error.
    InputValidation(String),
    /// The selected native resources are unavailable.
    DataNotFound(String),
    /// A native clock or resource calculation failed.
    NativeCalculation(String),
    /// The retained native configuration is incomplete or invalid.
    Configuration(String),
    /// A 60.x label is structurally invalid for its original clock/UTC era.
    InvalidTime,
    /// The valid 23:59:60.x shape has no native leap insertion on this date.
    NoLeapSecond,
    /// Native calendar, arithmetic, model or observed-timescale failure.
    Calculation(KerykeionError),
}

impl From<KerykeionError> for RawUtcError {
    /// Retain a checked calendar/domain failure without classifying its text.
    fn from(error: KerykeionError) -> Self {
        Self::Calculation(error)
    }
}

impl LibEphemerisBackend {
    /// Convert signed civil labels and decimal hours using the pinned calendar.
    ///
    /// Years are astronomical and out-of-range month and day labels normalize.
    /// Calendar flags are Julian (0) or Gregorian (1). No session is acquired.
    ///
    /// # Errors
    ///
    /// An invalid flag or nonfinite hour retains the SDK's value diagnostic.
    #[inline]
    pub fn julday_raw(
        year: i32,
        month: i32,
        day: i32,
        hour: f64,
        calendar: i32,
    ) -> std::result::Result<f64, RawUtcError> {
        use libephemeris_core::time::{self, Calendar};

        let calendar = Calendar::from_flag(calendar).map_err(native_calendar_error)?;
        time::julday(year, month, day, hour, calendar).map_err(native_calendar_error)
    }

    /// Return the LibEphemeris proleptic date and decimal hours for a Julian day.
    ///
    /// Calendar flags are Julian (0) and Gregorian (1). The pinned pure
    /// inverse retains the SDK's fractional hour and needs no files or session.
    ///
    /// # Errors
    ///
    /// Propagates invalid flags, nonfinite days and overflowing civil fields.
    pub fn revjul_raw(
        jd: f64,
        calendar: i32,
    ) -> std::result::Result<(i32, i32, i32, f64), RawUtcError> {
        libephemeris_core::api::revjul(jd, native_calendar(calendar)?)
            .map(|date| (date.year, date.month, date.day, date.hour))
            .map_err(
                |error| match crate::backend::libephemeris::mapping::native_cause(&error) {
                    Some(cause @ libephemeris_core::errors::Error::IntegerOverflow) => {
                        KerykeionError::NumericalOverflow(cause.to_string()).into()
                    }
                    _ => native_calendar_error(error),
                },
            )
    }

    /// Validate a public UTC calendar flag without acquiring a selected owner.
    ///
    /// Julian is 0 and Gregorian is 1. This preflight preserves the native
    /// facade's flag-error precedence over Session/resource acquisition.
    ///
    /// # Errors
    /// Any other flag retains the native value-error diagnostic.
    pub fn validate_utc_calendar(calendar: i32) -> std::result::Result<(), RawUtcError> {
        native_calendar(calendar).map(|_| ())
    }

    /// Acquire the same retained Runtime Session as a native public calendar
    /// call. Prebound explicit owners retain their existing context/lifecycle.
    fn public_calendar_session(
        &self,
    ) -> std::result::Result<libephemeris_core::api::Session, RawUtcError> {
        match &self.runtime {
            Some(runtime) => runtime.primary_session().map_err(native_calendar_error),
            None => self
                .time_angle_context()?
                .primary_session_builder()
                .build()
                .map_err(native_calendar_error),
        }
    }

    /// Convert a UTC label through the selected owner's native clock configuration.
    ///
    /// Calendar is Julian (0) or Gregorian (1), years use astronomical numbering,
    /// and seconds may name an actual inserted leap second. The SDK admits all
    /// civil fields and returns TT and UT1 Julian days without consumer arithmetic.
    /// Unlike the argument-only raw helper, this public-facade path acquires the
    /// selected native Session and retains its effective resources/model settings.
    ///
    /// # Errors
    /// Native date/time errors retain their public error class and Display text;
    /// invalid calendar flags and model values retain their value-error category.
    /// Closed-owner and configuration failures propagate before calculation.
    pub fn facade_utc_to_jd(
        &self,
        civil: RawCivilLabel,
        calendar: i32,
    ) -> std::result::Result<(f64, f64), RawUtcError> {
        let RawCivilLabel {
            year,
            month,
            day,
            hour,
            minute,
            second,
        } = civil;
        let calendar = native_calendar(calendar)?;
        self.public_calendar_session()?
            .utc_to_jd(year, month, day, hour, minute, second, calendar)
            .map(julian_days)
            .map_err(native_calendar_error)
    }

    /// Convert TT Julian days to complete UTC fields in the selected calendar.
    ///
    /// The native Session retains the owner's resources and clock/model settings.
    /// Years are astronomical and seconds retain
    /// the native fractional or leap-second label.
    ///
    /// # Errors
    /// Native calendar, finite-domain and model failures preserve their category
    /// and diagnostic; closed-owner/configuration failures propagate unchanged.
    pub fn facade_jdet_to_utc(
        &self,
        day: f64,
        calendar: i32,
    ) -> std::result::Result<(i32, i32, i32, i32, i32, f64), RawUtcError> {
        let calendar = native_calendar(calendar)?;
        self.public_calendar_session()?
            .jdet_to_utc(day, calendar)
            .map(civil_time)
            .map_err(native_calendar_error)
    }

    /// Convert UT1 Julian days to complete UTC fields in the selected calendar.
    ///
    /// The native Session owns the modern observed clock and the treatment of
    /// earlier/later dates. No TT reconstruction or civil rounding is added.
    ///
    /// # Errors
    /// Native calendar, finite-domain and model failures preserve their category
    /// and diagnostic; closed-owner/configuration failures propagate unchanged.
    pub fn facade_jdut1_to_utc(
        &self,
        day: f64,
        calendar: i32,
    ) -> std::result::Result<(i32, i32, i32, i32, i32, f64), RawUtcError> {
        let calendar = native_calendar(calendar)?;
        self.public_calendar_session()?
            .jdut1_to_utc(day, calendar)
            .map(civil_time)
            .map_err(native_calendar_error)
    }

    /// Subtract east-positive offset hours from a Gregorian civil label.
    ///
    /// This argument-only native utility preserves astronomical years and
    /// fractional seconds. It consumes no owner configuration, image or model.
    ///
    /// # Errors
    /// Native invalid date/time and nonfinite-field errors retain their public
    /// class category and diagnostic without consumer clock normalization.
    pub fn facade_utc_time_zone(
        civil: RawCivilLabel,
        offset: f64,
    ) -> std::result::Result<(i32, i32, i32, i32, i32, f64), RawUtcError> {
        let RawCivilLabel {
            year,
            month,
            day,
            hour,
            minute,
            second,
        } = civil;
        libephemeris_core::time::utc_time_zone(year, month, day, hour, minute, second, offset)
            .map(civil_fields)
            .map_err(native_calendar_error)
    }

    /// Shift a typed Gregorian civil label through the existing native clock/date kernels.
    /// The offset is east-positive hours; fractional seconds and leap labels are retained.
    /// Invalid clock/date/overflow inputs propagate with no fabricated date or retry.
    pub fn utc_time_zone_raw(
        year: i32,
        month: i32,
        day: i32,
        hour: i32,
        minute: i32,
        second: f64,
        offset: f64,
    ) -> Result<(i32, i32, i32, i32, i32, f64)> {
        let (shift, hour, minute, second) =
            Self::utc_time_zone_clock_raw(f64::from(hour), f64::from(minute), second, offset)?;
        let (year, month, day) = if shift == 0.0 {
            (year, month, day)
        } else {
            Self::utc_time_zone_date_raw(f64::from(year), f64::from(month), f64::from(day), shift)?
        };
        Ok((year, month, day, hour, minute, second))
    }

    /// Convert TT Julian days to the complete primary UTC civil label.
    ///
    /// `calendar` is Julian 0 or Gregorian 1. Return astronomical year, month,
    /// day, integral hour/minute and native fractional or leap seconds.
    /// The default SDK session owns timescales, leap tables and rounding.
    ///
    /// # Errors
    ///
    /// Invalid calendars and genuine native date/model failures propagate.
    /// No consumer UTC reconstruction or fitted correction is applied.
    pub fn jdet_to_utc_raw(jd_tt: f64, calendar: i32) -> Result<(i32, i32, i32, i32, i32, f64)> {
        let calendar = raw_utc_calendar(calendar)?;
        libephemeris_core::api::SessionBuilder::new()
            .build()
            .and_then(|session| session.jdet_to_utc(jd_tt, calendar))
            .map(civil_time)
            .map_err(|error| map_leb_error("TT to UTC", jd_tt, error))
    }

    /// Convert UT1 Julian days to the complete primary UTC civil label.
    ///
    /// `calendar` is Julian 0 or Gregorian 1. Return astronomical year, month,
    /// day, integral hour/minute and native fractional or leap seconds.
    /// The default SDK session owns observed clocks and era handling.
    ///
    /// # Errors
    ///
    /// Invalid calendars and genuine native date/model failures propagate.
    /// The consumer adds no TT reconstruction or civil rounding.
    pub fn jdut1_to_utc_raw(jd_ut1: f64, calendar: i32) -> Result<(i32, i32, i32, i32, i32, f64)> {
        let calendar = raw_utc_calendar(calendar)?;
        libephemeris_core::api::SessionBuilder::new()
            .build()
            .and_then(|session| session.jdut1_to_utc(jd_ut1, calendar))
            .map(civil_time)
            .map_err(|error| map_leb_error("UT1 to UTC", jd_ut1, error))
    }

    /// Shift a real local clock to UTC and return its day offset and clock fields.
    ///
    /// Inputs are hours, minutes, seconds and offset hours east of Greenwich.
    /// Subtract the offset: round its minute part ties-to-even, apply the
    /// sub-minute residue to seconds, then normalize minutes with Python's
    /// nonnegative divmod convention. A supplied 60.x second survives unless
    /// the residue moves it outside the single leap-label interval. Seconds
    /// retain their binary value for whole-minute offsets; no decimal-hour
    /// calendar round trip or millisecond rounding occurs. Return signed day
    /// shift, integer hour/minute and seconds, without acquiring any date.
    /// This split allows the caller to preserve original date objects when
    /// the day shift is zero, instead of supplying a fabricated civil date.
    /// Nonfinite inputs/intermediates fail explicitly. Very large integer
    /// clocks beyond exact f64 representation require separate admission.
    ///
    /// ```
    /// use kerykeion_core::backend::libephemeris::LibEphemerisBackend;
    /// let shifted = LibEphemerisBackend::utc_time_zone_clock_raw(0.0, 0.0, 0.125, 1.0).unwrap();
    /// assert_eq!(shifted, (-1.0, 23, 0, 0.125));
    /// ```
    pub fn utc_time_zone_clock_raw(
        hour: f64,
        minute: f64,
        second: f64,
        offset: f64,
    ) -> Result<(f64, i32, i32, f64)> {
        if [hour, minute, second, offset]
            .iter()
            .any(|v| !v.is_finite())
        {
            return Err(KerykeionError::InvalidConfiguration(
                "UTC timezone clock fields must be finite".into(),
            ));
        }
        let offset_min_f = offset * 60.0;
        let offset_min = offset_min_f.round_ties_even();
        let offset_sec = (offset_min_f - offset_min) * 60.0;
        let mut out_second = second - offset_sec;
        let mut carry = 0.0;
        if out_second >= 61.0 || (out_second >= 60.0 && second < 60.0) {
            out_second -= 60.0;
            carry = 1.0;
        } else if out_second < 0.0 {
            out_second += 60.0;
            carry = -1.0;
        }
        let total = hour * 60.0 + minute - offset_min + carry;
        if !total.is_finite() || !out_second.is_finite() {
            return Err(KerykeionError::InvalidConfiguration(
                "UTC timezone clock arithmetic overflowed".into(),
            ));
        }
        let remainder = total.rem_euclid(1440.0);
        let quotient = (total - remainder) / 1440.0;
        let mut days = quotient.floor();
        if quotient - days > 0.5 {
            days += 1.0;
        }
        Ok((
            days,
            (remainder / 60.0).floor() as i32,
            remainder.rem_euclid(60.0) as i32,
            out_second,
        ))
    }

    /// Apply a nonzero native clock day shift to an actual Gregorian date.
    ///
    /// Real astronomical year/month/day and signed days enter the existing
    /// checked real-calendar noon kernel, then native Gregorian revjul.
    /// Return integer year/month/day; no clock, ephemeris image or model is
    /// acquired. The caller preserves original date fields for zero shifts
    /// and admits original operand errors before this numeric projection.
    /// Nonfinite or unrepresentable calendar/shift results remain errors.
    ///
    /// ```
    /// use kerykeion_core::backend::libephemeris::LibEphemerisBackend;
    /// let shifted = LibEphemerisBackend::utc_time_zone_date_raw(2000.0, 1.0, 1.0, -1.0).unwrap();
    /// assert!(shifted.0 < 2000);
    /// ```
    pub fn utc_time_zone_date_raw(
        year: f64,
        month: f64,
        day: f64,
        days: f64,
    ) -> Result<(i32, i32, i32)> {
        let noon = crate::foundation::time::julian_day_calendar_real(year, month, day, 12.0, true)?;
        let shifted = libephemeris_core::time::revjul(
            noon + days,
            libephemeris_core::time::Calendar::Gregorian,
        )
        .map_err(|error| map_leb_error("UTC timezone date", noon + days, error))?;
        Ok((shifted.year, shifted.month, shifted.day))
    }

    /// Convert an admitted civil UTC label through the primary clock API.
    ///
    /// Arguments retain the public real-field input contract. Calendar is
    /// Julian 0 or Gregorian 1, years use astronomical numbering, and seconds
    /// can name a genuine leap insertion. Integral labels pass their calendar
    /// fields to the SDK; fractional fields use the existing calendar admission
    /// before the same primary operation. No consumer timescale is constructed.
    ///
    /// # Returns
    ///
    /// The separate TT and UT1 Julian days supplied by the native operation.
    ///
    /// # Errors
    ///
    /// Invalid calendar/domain/leap labels keep their existing public roles.
    /// Clock, model and native resource failures retain their original cause.
    pub fn utc_to_jd_raw(
        year: f64,
        month: f64,
        day: f64,
        hour: f64,
        minute: f64,
        second: f64,
        calendar: i32,
    ) -> std::result::Result<(f64, f64), RawUtcError> {
        let gregorian = match calendar {
            1 => true,
            0 => false,
            _ => {
                return Err(KerykeionError::InvalidConfiguration(
                    "UTC calendar must be 0 or 1".into(),
                )
                .into());
            }
        };
        if [year, month, day, hour, minute, second]
            .iter()
            .any(|v| !v.is_finite())
        {
            return Err(
                KerykeionError::InvalidConfiguration("UTC fields must be finite".into()).into(),
            );
        }
        let noon =
            crate::foundation::time::julian_day_calendar_real(year, month, day, 12.0, gregorian)?;
        let label =
            libephemeris_core::time::revjul(noon, libephemeris_core::time::Calendar::Gregorian)
                .map_err(|e| map_leb_error("UTC calendar", noon, e))?;
        let era_year = if gregorian { year } else { label.year as f64 };
        if second >= 60.0 {
            if second >= 61.0 || hour != 23.0 || minute != 59.0 || era_year < 1972.0 {
                return Err(RawUtcError::InvalidTime);
            }
            if !libephemeris_core::time::is_leap_second_date(label.year, label.month, label.day) {
                return Err(RawUtcError::NoLeapSecond);
            }
        }
        let integral = [year, month, day, hour, minute]
            .iter()
            .all(|value| value.fract() == 0.0);
        let (date, h, m, seconds) = if integral {
            (label, hour as i32, minute as i32, second)
        } else {
            if second >= 60.0 {
                return Err(KerykeionError::UnsupportedCapability {
                    operation: "fractional UTC leap label".into(),
                    reason: "native integer leap labels cannot preserve fractional civil operands"
                        .into(),
                }
                .into());
            }
            let utc = crate::foundation::time::julian_day_calendar_real(
                year,
                month,
                day,
                hour + minute / 60.0 + second / 3600.0,
                gregorian,
            )?;
            let date =
                libephemeris_core::time::revjul(utc, libephemeris_core::time::Calendar::Gregorian)
                    .map_err(|error| map_leb_error("UTC fractional calendar", utc, error))?;
            let h = date.hour.floor() as i32;
            let minutes = (date.hour - f64::from(h)) * 60.0;
            let m = minutes.floor() as i32;
            (date, h, m, (minutes - f64::from(m)) * 60.0)
        };
        libephemeris_core::api::SessionBuilder::new()
            .build()
            .and_then(|session| {
                session.utc_to_jd(
                    date.year,
                    date.month,
                    date.day,
                    h,
                    m,
                    seconds,
                    libephemeris_core::api::Calendar::Gregorian,
                )
            })
            .map(julian_days)
            .map_err(native_calendar_error)
    }
}

/// Keep the native Python facade's calendar admission order before acquisition.
fn native_calendar(
    flag: i32,
) -> std::result::Result<libephemeris_core::api::Calendar, RawUtcError> {
    libephemeris_core::api::Calendar::from_flag(flag).map_err(native_calendar_error)
}

/// Project native scalar fields without a clock, date or rounding conversion.
fn civil_fields(fields: libephemeris_core::time::UtcFields) -> (i32, i32, i32, i32, i32, f64) {
    (
        fields.year,
        fields.month,
        fields.day,
        fields.hour,
        fields.minute,
        fields.second,
    )
}

/// The native Python calendar facade distinguishes public label errors from
/// value errors. Retain those typed verdicts before generic diagnostic mapping.
fn native_calendar_error<E: std::error::Error + 'static>(error: E) -> RawUtcError {
    use libephemeris_core::errors::{Error, ErrorCategory};
    let Some(native) = crate::backend::libephemeris::mapping::native_cause(&error) else {
        return RawUtcError::Calculation(KerykeionError::BackendFailure(error.to_string()));
    };
    let message = native.to_string();
    match native {
        Error::InvalidDate { .. } | Error::InvalidTime { .. } => RawUtcError::Public(message),
        Error::InvalidCalendar { .. }
        | Error::NoLeapSecond { .. }
        | Error::NonFiniteArgument { .. }
        | Error::InvalidDeltaTModel { .. }
        | Error::InvalidCalcMode { .. }
        | Error::InvalidTier { .. }
        | Error::InvalidNetworkPolicy { .. } => RawUtcError::Value(message),
        _ => match native.category() {
            ErrorCategory::InputValidation => RawUtcError::InputValidation(message),
            ErrorCategory::DataNotFound => RawUtcError::DataNotFound(message),
            ErrorCategory::Calculation => RawUtcError::NativeCalculation(message),
            ErrorCategory::Configuration => RawUtcError::Configuration(message),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use libephemeris_core::errors::Error;

    #[test]
    fn calendar_diagnostic_projection_keeps_generic_sdk_categories() {
        let input = Error::InvalidCalendarCode { code: '?' };
        let message = input.to_string();
        let RawUtcError::InputValidation(actual) = native_calendar_error(input) else {
            panic!("expected the SDK input validation category");
        };
        assert_eq!(actual, message);

        let configuration = Error::ConfigurationMissing {
            missing_config: "utc_fixture_configuration",
            suggestion: "provide the selected UTC configuration",
        };
        let message = configuration.to_string();
        let RawUtcError::Configuration(actual) = native_calendar_error(configuration) else {
            panic!("expected the SDK configuration category");
        };
        assert_eq!(actual, message);
    }
}
