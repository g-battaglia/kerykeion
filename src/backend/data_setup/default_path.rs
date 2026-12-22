//! Native default download-directory selection from checked OS home data.
//!
//! The shared stage owns the application suffix and evaluation order. Native
//! POSIX home expansion reuses the checked account service, without Python,
//! filesystem probes, normalization or process-environment changes.

use std::ffi::OsString;
use std::path::PathBuf;

use crate::platform::home::HomeError;

/// Run the shared capture/home/join stage with a caller's exact suffix arity.
///
/// Capture the outer callable before expanding home, then invoke it with the
/// original expansion result. Callers supply only their literal application
/// suffix and existing path primitives; no parsing, default recapture, path
/// normalization, filesystem work or environment mutation is added here.
/// Any original capture, expansion or join failure stops the stage unchanged.
/// Captured callables and the original home stay owned through the join.
pub fn initialize_with<V, J, E>(
    capture: impl FnOnce() -> Result<J, E>,
    home: impl FnOnce() -> Result<V, E>,
    join: impl FnOnce(&J, &V) -> Result<V, E>,
) -> Result<V, E> {
    let captured = capture()?;
    let home = home()?;
    join(&captured, &home)
}

/// Expand only the bare POSIX tilde using injected environment/account values.
/// Present empty HOME means root; absent HOME queries the current real UID.
/// Missing accounts preserve the original tilde, while host failures propagate.
/// Trailing slashes alone are stripped, with no absolute-path requirement or
/// dot/parent normalization. Original filesystem bytes are retained.
#[cfg(unix)]
fn home_with(
    home: Option<OsString>,
    lookup: impl FnOnce() -> Result<Option<OsString>, HomeError>,
) -> Result<OsString, HomeError> {
    use std::os::unix::ffi::OsStringExt;
    let home = match home {
        Some(home) => home,
        None => match lookup()? {
            Some(home) => home,
            None => return Ok(OsString::from("~")),
        },
    };
    let mut bytes = home.into_vec();
    while bytes.last() == Some(&b'/') {
        bytes.pop();
    }
    if bytes.is_empty() {
        bytes.push(b'/');
    }
    Ok(OsString::from_vec(bytes))
}

/// Append the public download suffix to an already admitted OS home path.
fn default_directory(home: OsString) -> PathBuf {
    PathBuf::from(home).join(".kerykeion").join("sweph")
}

/// Expand the current user's bare tilde through the shared checked OS service.
/// Present empty HOME means root; absent HOME queries the current real UID.
/// Paths retain filesystem bytes and only trailing slash normalization. Missing
/// accounts preserve the tilde and other native lookup failures propagate.
/// Windows uses the current user's profile directory instead of HOME.
pub fn native_home() -> Result<OsString, HomeError> {
    #[cfg(unix)]
    {
        home_with(std::env::var_os("HOME"), || {
            crate::platform::home::directory(None)
        })
    }
    #[cfg(windows)]
    {
        crate::platform::home::directory(None).map(|home| home.unwrap_or_else(|| "~".into()))
    }
    #[cfg(not(any(unix, windows)))]
    {
        Err(HomeError::UnsupportedPlatform)
    }
}

/// Resolve the external data directory beneath the current user's home.
pub fn native() -> Result<PathBuf, HomeError> {
    native_home().map(default_directory)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::os::unix::ffi::OsStringExt;

    #[test]
    fn posix_home_and_host_failures_share_default_directory_policy() {
        for (home, expected) in [
            ("", "/.kerykeion/sweph"),
            ("////", "/.kerykeion/sweph"),
            ("relative/home///", "relative/home/.kerykeion/sweph"),
            ("/tmp/../home///", "/tmp/../home/.kerykeion/sweph"),
        ] {
            let path = home_with(Some(home.into()), || {
                panic!("present HOME must not query passwd")
            })
            .map(default_directory)
            .unwrap();
            assert_eq!(path.as_os_str(), expected);
        }
        let calls = Cell::new(0);
        let account = home_with(None, || {
            calls.set(calls.get() + 1);
            Ok(Some("/account///".into()))
        })
        .unwrap();
        assert_eq!(account, "/account");
        assert_eq!(calls.get(), 1);
        assert_eq!(home_with(None, || Ok(None)).unwrap(), "~");
        assert_eq!(home_with(None, || Ok(Some(OsString::new()))).unwrap(), "/");
        assert!(matches!(
            home_with(None, || Err(HomeError::Io(std::io::Error::from_raw_os_error(5)))),
            Err(HomeError::Io(error)) if error.raw_os_error() == Some(5)
        ));
        let bytes = home_with(Some(OsString::from_vec(b"/raw\xff///".to_vec())), || {
            Ok(None)
        })
        .unwrap();
        assert_eq!(bytes.into_vec(), b"/raw\xff");
    }
}
