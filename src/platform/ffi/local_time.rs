// Portions adapted from CPython 3.14.7, commit
// 823f0323ee6ec1402088b73bce1a38473cac36dc, under the original complete
// PSF/historical grants in assets/licenses/CPython-3.14.7-LICENSE.txt.
// Modules/_datetimemodule.c SHA256 28cf0fa897513c70abd050245048d42f8b3c5acec207e6c53fa679000f4e96d1
// Python/pytime.c SHA256 8fff4455b238e8c028e0828973e01804dbdf708e0e7fda6ccaa9e749bfbbaf30

//! Checked system-local timezone primitives for naive datetime conversion.
//!
//! The inverse follows the standard datetime fold/gap selection over the host
//! C localtime service. This is the implicit process-local zone, not a named
//! TZif lookup. No environment, locale, timezone setting or clock is modified.

use std::{fmt, io, sync::Arc};

/// A failure of the checked native system-local datetime primitive.
#[derive(Clone, Debug)]
pub enum LocalTimeError {
    /// A localtime result lies outside the datetime civil year domain.
    YearOutOfRange(i32),
    /// A timestamp cannot be represented by this platform's time_t.
    TimestampRange,
    /// The original localtime failure, retaining its errno and source identity.
    Io(Arc<io::Error>),
    /// This platform has no reviewed localtime/errno ABI capsule yet.
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    UnsupportedPlatform,
}
impl fmt::Display for LocalTimeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::YearOutOfRange(year) => write!(f, "year must be in 1..9999, not {year}"),
            Self::TimestampRange => f.write_str("timestamp out of range for platform time_t"),
            Self::Io(error) => error.fmt(f),
            #[cfg(not(any(target_os = "macos", target_os = "linux")))]
            Self::UnsupportedPlatform => {
                f.write_str("system-local datetime conversion is not implemented on this platform")
            }
        }
    }
}
impl std::error::Error for LocalTimeError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error.as_ref()),
            _ => None,
        }
    }
}

/// A native localtime observation. Wall seconds use the Unix epoch only as a
/// civil coordinate: they do not claim the wall tuple is an aware UTC instant.
#[derive(Clone, Copy)]
struct Observation {
    wall_seconds: i64,
    #[cfg(test)]
    offset_seconds: i64,
}

/// Project one Unix instant to the host's current local civil seconds.
///
/// The result uses 1970-01-01 as a civil coordinate, without claiming the wall
/// tuple is UTC. The caller retains its original fractional second. This reads
/// the host C localtime service, including process-local
/// POSIX or file-based timezone selection; it performs no named-zone lookup,
/// clock read, configuration change or alternate-zone fallback.
///
/// # Errors
///
/// Returns the original localtime failure, an unsupported-platform error, or
/// the checked timestamp/civil-year range error at that native observation.
pub fn local_wall_at(unix_seconds: i64) -> Result<i64, LocalTimeError> {
    Ok(native_observation(unix_seconds)?.wall_seconds)
}

/// Invert one wall tuple using only standard localtime observations. Probe
/// order is retained even when two reads happen to return the same offset.
#[cfg(test)]
fn inverse<F>(wall: i64, fold: bool, local: &mut F) -> Result<i64, LocalTimeError>
where
    F: FnMut(i64) -> Result<Observation, LocalTimeError>,
{
    let a = local(wall)?.wall_seconds - wall;
    let first = wall - a;
    let first_wall = local(first)?.wall_seconds;
    let b = if first_wall == wall {
        let probe = first + if fold { 86_400 } else { -86_400 };
        let b = local(probe)?.wall_seconds - probe;
        if a == b {
            return Ok(first);
        }
        b
    } else {
        first_wall - first
    };
    let second = wall - b;
    if local(second)?.wall_seconds == wall {
        return Ok(second);
    }
    if first_wall == wall {
        return Ok(first);
    }
    Ok(if fold {
        first.min(second)
    } else {
        first.max(second)
    })
}

/// Match datetime's distinct astimezone gap choice after resolving both folds;
/// timestamp() alone intentionally uses only the single inverse above.
#[cfg(test)]
fn offset_with<F>(wall: i64, fold: bool, mut local: F) -> Result<i64, LocalTimeError>
where
    F: FnMut(i64) -> Result<Observation, LocalTimeError>,
{
    // The caller's datetime constructor has already checked these fields.
    // Keep intermediate subtraction/probes safely inside i64 even for invalid
    // direct primitive operands, without ever invoking a native ABI for them.
    if !(-62_135_596_800..=253_402_300_799).contains(&wall) {
        return Err(LocalTimeError::TimestampRange);
    }
    let mut first = inverse(wall, fold, &mut local)?;
    let second = inverse(wall, !fold, &mut local)?;
    if second != first && (second > first) == fold {
        first = second;
    }
    Ok(local(first)?.offset_seconds)
}

/// Check the C timestamp width without assuming time_t equals this host's i64.
fn checked_timestamp<T: TryFrom<i64>>(seconds: i64) -> Result<T, LocalTimeError> {
    T::try_from(seconds).map_err(|_| LocalTimeError::TimestampRange)
}

/// Read one host localtime result and its own offset. tm_yday is the host's
/// Gregorian ordinal, so converting it to a wall scalar does not call another
/// timezone resolver or infer an offset from the current date.
#[cfg(any(target_os = "macos", target_os = "linux"))]
fn native_observation(seconds: i64) -> Result<Observation, LocalTimeError> {
    let timestamp: libc::time_t = checked_timestamp(seconds)?;
    // SAFETY: the zeroed tm is initialized storage; localtime_r fills it before
    // any field is read. errno is the calling thread's native cell and is reset
    // before this one call, matching the host primitive's EINVAL rule.
    let mut output: libc::tm = unsafe { std::mem::zeroed() };
    #[cfg(target_os = "macos")]
    // SAFETY: __error returns the calling thread's errno cell.
    let errno = unsafe { libc::__error() };
    #[cfg(target_os = "linux")]
    // SAFETY: __errno_location returns the calling thread's errno cell.
    let errno = unsafe { libc::__errno_location() };
    // SAFETY: this is the calling thread's writable errno cell.
    unsafe {
        *errno = 0;
    }
    // SAFETY: timestamp and initialized output storage live through the call.
    let result = unsafe { libc::localtime_r(&timestamp, &mut output) };
    if result.is_null() {
        // SAFETY: the calling thread's errno cell remains readable.
        let code = unsafe { *errno };
        return Err(LocalTimeError::Io(Arc::new(io::Error::from_raw_os_error(
            if code == 0 { libc::EINVAL } else { code },
        ))));
    }
    let year = output
        .tm_year
        .checked_add(1900)
        .ok_or(LocalTimeError::TimestampRange)?;
    if !(1..=9999).contains(&year) {
        return Err(LocalTimeError::YearOutOfRange(year));
    }
    let prior = i64::from(year - 1);
    let days =
        365 * prior + prior / 4 - prior / 100 + prior / 400 + i64::from(output.tm_yday) - 719_162;
    let wall_seconds = ((days * 24 + i64::from(output.tm_hour)) * 60 + i64::from(output.tm_min))
        * 60
        + i64::from(output.tm_sec);
    // tm_gmtoff is the platform C long, not a fixed Rust integer width.
    #[cfg(target_pointer_width = "64")]
    #[cfg(test)]
    let offset_seconds = output.tm_gmtoff;
    #[cfg(target_pointer_width = "32")]
    #[cfg(test)]
    let offset_seconds = i64::from(output.tm_gmtoff);
    Ok(Observation {
        wall_seconds,
        #[cfg(test)]
        offset_seconds,
    })
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn native_observation(_: i64) -> Result<Observation, LocalTimeError> {
    Err(LocalTimeError::UnsupportedPlatform)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::error::Error;

    #[test]
    fn forward_local_wall_refuses_an_unrepresentable_native_instant() {
        assert!(local_wall_at(i64::MAX).is_err());
        assert!(local_wall_at(i64::MIN).is_err());
    }

    /// The same primitive handles fixed offsets, both sides of an overlap and
    /// both sides of a gap, without changing a process-global timezone.
    #[test]
    fn injected_localtime_retains_fold_and_gap_selection() {
        for offset in [-18_000, 0, 19_800] {
            assert_eq!(
                offset_with(1_000_000, false, |utc| Ok(Observation {
                    wall_seconds: utc + offset,
                    offset_seconds: offset
                }))
                .unwrap(),
                offset
            );
        }
        for (forward, fold, expected) in [
            (false, false, 3600),
            (false, true, 0),
            (true, false, 0),
            (true, true, 3600),
        ] {
            let actual = offset_with(1800, fold, |utc| {
                let offset = if forward {
                    if utc < 0 { 0 } else { 3600 }
                } else if utc < 0 {
                    3600
                } else {
                    0
                };
                Ok(Observation {
                    wall_seconds: utc + offset,
                    offset_seconds: offset,
                })
            })
            .unwrap();
            assert_eq!(actual, expected);
        }
    }

    /// A failing low-level read is returned immediately with its actual native
    /// cause. An invalid direct scalar cannot enter the native service.
    #[test]
    fn injected_localtime_errors_keep_source_identity_and_order() {
        let original = Arc::new(io::Error::from_raw_os_error(13));
        let mut reads = Vec::new();
        let error = offset_with(1_000_000, false, |utc| {
            reads.push(utc);
            if reads.len() == 2 {
                return Err(LocalTimeError::Io(original.clone()));
            }
            Ok(Observation {
                wall_seconds: utc + 3600,
                offset_seconds: 3600,
            })
        })
        .unwrap_err();
        assert_eq!(reads, [1_000_000, 996_400]);
        let LocalTimeError::Io(cause) = &error else {
            panic!("original localtime error was replaced")
        };
        assert!(Arc::ptr_eq(cause, &original));
        assert_eq!(
            error
                .source()
                .unwrap()
                .downcast_ref::<io::Error>()
                .unwrap()
                .raw_os_error(),
            Some(13)
        );
        let error =
            offset_with(i64::MAX, false, |_| panic!("invalid scalar reached host")).unwrap_err();
        assert!(matches!(error, LocalTimeError::TimestampRange));
    }
}
