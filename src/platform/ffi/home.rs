//! Checked account-directory primitives; environment/tilde policy stays outside.

use std::ffi::{OsStr, OsString};

/// Native lookup failures, retaining the host errno where available.
#[derive(Debug)]
pub enum HomeError {
    /// An account name contains a NUL and cannot enter the C name service.
    EmbeddedNul,
    /// The passwd service returned an explicit OS error.
    Io(std::io::Error),
    /// Buffer allocation/checked size growth failed.
    Allocation,
    /// This target has no reviewed passwd lookup service.
    UnsupportedPlatform,
}
impl std::fmt::Display for HomeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::EmbeddedNul => f.write_str("embedded null byte"),
            Self::Io(error) => error.fmt(f),
            Self::Allocation => f.write_str("account directory buffer allocation failed"),
            Self::UnsupportedPlatform => {
                f.write_str("host account directories are not implemented on this platform")
            }
        }
    }
}
impl std::error::Error for HomeError {}

/// Query the host passwd service by supplied name or current real UID.
///
/// Returns None only for a missing account; an empty directory is preserved.
/// Reentrant calls own their initialized buffers and copy the NUL-terminated
/// directory before releasing them. ERANGE grows with checked allocation. No
/// environment, process cwd, account record or locale is modified. Windows
/// supports current-user lookup via the Windows profile directory.
pub fn directory(user: Option<&str>) -> Result<Option<OsString>, HomeError> {
    directory_os(user.map(OsStr::new))
}

/// Query the same passwd owner with an original OS account name.
///
/// POSIX names retain filesystem bytes through CString admission and the same
/// reentrant lookup; embedded NUL is rejected before any syscall. None selects
/// the current account. Windows uses the standard library's profile-directory
/// lookup and does not resolve other users' profiles by name.
pub fn directory_os(user: Option<&OsStr>) -> Result<Option<OsString>, HomeError> {
    #[cfg(unix)]
    {
        unix_directory(user)
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;

        match user {
            None => Ok(std::env::home_dir().map(std::path::PathBuf::into_os_string)),
            Some(user) if user.encode_wide().any(|unit| unit == 0) => Err(HomeError::EmbeddedNul),
            Some(_) => Ok(None),
        }
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = user;
        Err(HomeError::UnsupportedPlatform)
    }
}

/// Execute one reentrant passwd lookup and copy only the admitted result.
#[cfg(unix)]
fn unix_directory(user: Option<&OsStr>) -> Result<Option<OsString>, HomeError> {
    use std::os::unix::ffi::{OsStrExt, OsStringExt};
    let name = user
        .map(|name| std::ffi::CString::new(name.as_bytes()))
        .transpose()
        .map_err(|_| HomeError::EmbeddedNul)?;
    let mut capacity = 1024usize;
    loop {
        let mut buffer = Vec::<u8>::new();
        buffer
            .try_reserve_exact(capacity)
            .map_err(|_| HomeError::Allocation)?;
        buffer.resize(capacity, 0);
        // SAFETY: libc passwd members admit zero initialization; every output
        // pointer and initialized buffer remains live until its data is copied.
        let mut record: libc::passwd = unsafe { std::mem::zeroed() };
        let mut result = std::ptr::null_mut();
        // SAFETY: name is NUL-terminated; reentrant APIs write into owned valid
        // record/buffer storage and return a pointer whose lifetime is bounded
        // by those storages. getuid only reads the current real UID.
        let status = unsafe {
            match &name {
                Some(name) => libc::getpwnam_r(
                    name.as_ptr(),
                    &mut record,
                    buffer.as_mut_ptr().cast(),
                    capacity,
                    &mut result,
                ),
                None => libc::getpwuid_r(
                    libc::getuid(),
                    &mut record,
                    buffer.as_mut_ptr().cast(),
                    capacity,
                    &mut result,
                ),
            }
        };
        if status == libc::ERANGE {
            capacity = capacity.checked_mul(2).ok_or(HomeError::Allocation)?;
            continue;
        }
        if status != 0 {
            return Err(HomeError::Io(std::io::Error::from_raw_os_error(status)));
        }
        if result.is_null() {
            return Ok(None);
        }
        if record.pw_dir.is_null() {
            return Err(HomeError::Io(std::io::Error::from_raw_os_error(libc::EIO)));
        }
        // SAFETY: an admitted passwd result supplies a valid NUL-terminated
        // directory inside its live record/buffer. Copy bytes before returning.
        let directory = unsafe { std::ffi::CStr::from_ptr(record.pw_dir) }
            .to_bytes()
            .to_vec();
        return Ok(Some(OsString::from_vec(directory)));
    }
}

#[cfg(all(test, windows))]
mod windows_tests {
    use super::{HomeError, directory};

    #[test]
    fn current_profile_is_available_without_named_account_lookup() {
        let expected = std::env::home_dir().expect("Windows test user has a profile");
        assert_eq!(directory(None).unwrap(), Some(expected.into_os_string()));
        assert!(
            directory(Some("kerykeion-no-such-account-9701"))
                .unwrap()
                .is_none()
        );
        assert!(matches!(
            directory(Some("bad\0name")),
            Err(HomeError::EmbeddedNul)
        ));
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    /// Raw names reach the same admission owner without replacement; a NUL
    /// after a non-UTF8 byte must remain an input error before passwd lookup.
    #[test]
    fn os_account_name_retains_bytes_before_nul_admission() {
        use std::os::unix::ffi::OsStrExt;
        assert!(matches!(
            directory_os(Some(OsStr::from_bytes(b"owned\xff\0name"))),
            Err(HomeError::EmbeddedNul)
        ));
    }

    #[test]
    fn current_account_named_unknown_and_nul_are_checked() {
        assert!(directory(None).unwrap().is_some());
        assert!(
            directory(Some("kerykeion-no-such-account-9701"))
                .unwrap()
                .is_none()
        );
        assert!(matches!(
            directory(Some("bad\0name")),
            Err(HomeError::EmbeddedNul)
        ));
    }
}
