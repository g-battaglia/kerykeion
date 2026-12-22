//! Checked calls to the host account and civil-time APIs.
#![allow(unsafe_code)]

pub mod home;
pub(crate) mod local_time;

#[cfg(unix)]
use super::{CivilFields, FormatError};

#[cfg(unix)]
unsafe extern "C" {
    /// Host libc wide-character formatter: capacity includes the NUL slot.
    /// SAFETY: output is writable for capacity wchar elements, format is NUL
    /// terminated, and the live tm pointer contains checked civil fields.
    fn wcsftime(
        out: *mut libc::wchar_t,
        capacity: usize,
        format: *const libc::wchar_t,
        fields: *const libc::tm,
    ) -> usize;
}

/// Format one NUL-free chunk; C pointer ownership stays inside this function.
/// Initialized vectors outlive the call, size arithmetic is checked, and only
/// the reported initialized output prefix is decoded as Unicode scalars.
#[cfg(unix)]
pub(super) fn unix_format(fields: CivilFields, format: &str) -> Result<String, FormatError> {
    // SAFETY: all-zero bits are valid for libc tm's integer/pointer members.
    // Checked fields replace civil components; zone pointers remain null and
    // are never used as supplied strings by this tuple primitive.
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    tm.tm_year = fields.year - 1900;
    tm.tm_mon = fields.month as i32 - 1;
    tm.tm_mday = fields.day as i32;
    tm.tm_hour = fields.hour as i32;
    tm.tm_min = fields.minute as i32;
    tm.tm_sec = fields.second as i32;
    tm.tm_wday = fields.weekday as i32;
    tm.tm_yday = fields.ordinal as i32;
    tm.tm_isdst = -1;
    let mut wide: Vec<libc::wchar_t> = format.chars().map(|c| c as libc::wchar_t).collect();
    let threshold = wide.len().checked_mul(256).ok_or(FormatError::Allocation)?;
    wide.push(0);
    let mut capacity = 1024usize;
    loop {
        let mut buffer = Vec::new();
        buffer
            .try_reserve_exact(capacity)
            .map_err(|_| FormatError::Allocation)?;
        buffer.resize(capacity, 0);
        // SAFETY: initialized writable buffer has capacity elements; format is
        // NUL terminated and every pointer/checked tm remains live for the call.
        let length = unsafe { wcsftime(buffer.as_mut_ptr(), capacity, wide.as_ptr(), &tm) };
        if length == 0 && capacity < threshold {
            capacity = capacity.checked_mul(2).ok_or(FormatError::Allocation)?;
            continue;
        }
        if length >= capacity {
            return Err(FormatError::InvalidUnicode);
        }
        return buffer[..length]
            .iter()
            .map(|c| {
                u32::try_from(*c)
                    .ok()
                    .and_then(char::from_u32)
                    .ok_or(FormatError::InvalidUnicode)
            })
            .collect();
    }
}
