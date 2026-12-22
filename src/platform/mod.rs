//! Checked host civil-time formatting and account lookup.
//!
//! This module confines native calls to the platform boundary.
//! It selects no dates, calendars, zones, display branches or
//! format directives. Unix uses the host C library; Windows formats local
//! civil fields without changing any locale or timezone setting.
//! The account module reads native home-directory services without owning
//! application path selection or fallback policy.

mod ffi;
pub use ffi::home;
pub(crate) use ffi::local_time;

#[cfg(unix)]
use ffi::unix_format;

use std::fmt;

/// Validated civil tuple fields, in local wall time without UTC conversion.
/// Weekday is Sunday=0, and ordinal is January 1=0. DST is unknown for the
/// fixed-offset/naive datetime primitive; this does not resolve host zones.
#[derive(Clone, Copy, Debug)]
pub struct CivilFields {
    /// Common-era year accepted by the datetime primitive (1..=9999).
    pub year: i32,
    /// Calendar month (1..=12).
    pub month: u32,
    /// Calendar day (1..=31); the caller calendar validates its month membership.
    pub day: u32,
    /// Wall-clock hour (0..=23).
    pub hour: u32,
    /// Wall-clock minute (0..=59).
    pub minute: u32,
    /// Whole wall-clock second (0..=59).
    pub second: u32,
    /// Weekday starting at Sunday (0..=6).
    pub weekday: u32,
    /// Zero-based calendar ordinal (0..=365).
    pub ordinal: u32,
}

/// Checked host primitive failures; no replacement value is fabricated.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FormatError {
    /// A supplied tuple component is outside its C/datetime-safe range.
    InvalidFields,
    /// The host emitted a scalar that Rust UTF-8 cannot represent.
    InvalidUnicode,
    /// Allocation or buffer-size growth could not be represented.
    Allocation,
    /// The portable formatter could not represent a requested directive.
    #[cfg(any(windows, test))]
    UnsupportedDirective,
    /// This target has no supported civil formatter.
    #[cfg(not(any(unix, windows)))]
    UnsupportedPlatform,
}
impl fmt::Display for FormatError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::InvalidFields => "invalid civil strftime tuple",
            Self::InvalidUnicode => "host strftime emitted an invalid Unicode scalar",
            Self::Allocation => "host strftime buffer allocation failed",
            #[cfg(any(windows, test))]
            Self::UnsupportedDirective => "unsupported civil strftime directive",
            #[cfg(not(any(unix, windows)))]
            Self::UnsupportedPlatform => {
                "host wide-character strftime is not implemented on this platform"
            }
        })
    }
}
impl std::error::Error for FormatError {}

/// Format a validated local civil tuple without applying a timezone offset.
///
/// On Unix, ASCII format runs use host `wcsftime` with checked buffer growth;
/// Unicode and NUL literals remain unchanged. On Windows, Chrono formats the
/// same civil fields with locale-independent directives. Unsupported directives
/// on Windows produce an error rather than invoking the CRT's invalid-parameter
/// handler. Other targets return a platform error.
pub fn strftime(fields: CivilFields, format: &str) -> Result<String, FormatError> {
    if !(1..=9999).contains(&fields.year)
        || !(1..=12).contains(&fields.month)
        || !(1..=31).contains(&fields.day)
        || fields.hour > 23
        || fields.minute > 59
        || fields.second > 59
        || fields.weekday > 6
        || fields.ordinal > 365
    {
        return Err(FormatError::InvalidFields);
    }
    #[cfg(unix)]
    {
        let mut result = String::new();
        let mut chars = format.chars().peekable();
        while chars.peek().is_some() {
            let mut ascii = String::new();
            while let Some(character) = chars.next_if(|c| *c != '\0' && c.is_ascii()) {
                ascii.push(character);
            }
            if !ascii.is_empty() {
                result.push_str(&unix_format(fields, &ascii)?);
            }
            // The stdlib text primitive sends only ASCII runs to the host;
            // Unicode/NUL literals remain unchanged until the next directive.
            while let Some(character) = chars.next_if(|c| *c != '%') {
                result.push(character);
            }
        }
        Ok(result)
    }
    #[cfg(windows)]
    {
        portable_format(fields, format)
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = format;
        Err(FormatError::UnsupportedPlatform)
    }
}

/// Use Chrono's checked formatting, not `to_string()`, which would panic when
/// a caller supplies a directive that cannot be rendered from naive fields.
#[cfg(any(windows, test))]
fn portable_format(fields: CivilFields, format: &str) -> Result<String, FormatError> {
    let civil = chrono::NaiveDate::from_ymd_opt(fields.year, fields.month, fields.day)
        .and_then(|date| date.and_hms_opt(fields.hour, fields.minute, fields.second))
        .ok_or(FormatError::InvalidFields)?;
    let mut rendered = String::new();
    fmt::write(&mut rendered, format_args!("{}", civil.format(format)))
        .map_err(|_| FormatError::UnsupportedDirective)?;
    Ok(rendered)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fields() -> CivilFields {
        CivilFields {
            year: 2023,
            month: 6,
            day: 15,
            hour: 14,
            minute: 30,
            second: 12,
            weekday: 4,
            ordinal: 165,
        }
    }
    #[test]
    fn host_directives_unicode_nul_and_growth_use_checked_buffers() {
        assert_eq!(
            strftime(fields(), "%Y-%m-%d %H:%M:%S %%Y").unwrap(),
            "2023-06-15 14:30:12 %Y"
        );
        assert_eq!(
            strftime(fields(), "literal 🌓\0%j").unwrap(),
            "literal 🌓\x00166"
        );
        assert_eq!(strftime(fields(), "").unwrap(), "");
        let repeated = "year:%Y".repeat(1024);
        assert_eq!(
            strftime(fields(), &repeated).unwrap(),
            "year:2023".repeat(1024)
        );
    }
    #[test]
    fn portable_formatter_renders_civil_labels_and_refuses_unknown_directives() {
        assert_eq!(
            portable_format(fields(), "%Y-%m-%d %H:%M").unwrap(),
            "2023-06-15 14:30"
        );
        let mut early = fields();
        early.year = 500;
        assert_eq!(portable_format(early, "%Y").unwrap(), "0500");
        assert_eq!(
            portable_format(fields(), "🌓\0%j %%Y").unwrap(),
            "🌓\x00166 %Y"
        );
        assert_eq!(
            portable_format(fields(), "%Q"),
            Err(FormatError::UnsupportedDirective)
        );
    }
    #[test]
    fn invalid_tuple_never_calls_the_host_primitive() {
        let mut invalid = fields();
        invalid.month = 13;
        assert_eq!(strftime(invalid, "%Y"), Err(FormatError::InvalidFields));
        invalid = fields();
        invalid.second = 60;
        assert_eq!(strftime(invalid, "%S"), Err(FormatError::InvalidFields));
    }
}
