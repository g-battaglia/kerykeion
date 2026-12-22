//! Native settings paths and strict UTF-8 diagnostics over checked primitives.

use std::ffi::OsString;
use std::path::{Component, Path, PathBuf};

/// Native account/path failure; missing directories retain the source runtime
/// refusal instead of silently trying the original tilde spelling.
#[derive(Debug)]
pub enum PathError {
    /// No supplied/current account directory can be determined.
    UnknownHome,
    /// The checked native passwd primitive failed explicitly.
    Home(kerykeion_core::platform_home::HomeError),
}
impl std::fmt::Display for PathError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnknownHome => f.write_str("Could not determine home directory."),
            Self::Home(error) => error.fmt(f),
        }
    }
}
impl std::error::Error for PathError {}

/// Resolve a settings path through the current environment and account service.
///
/// Only a relative first tilde component expands. POSIX uses HOME (including
/// an empty value meaning root); Windows uses a nonempty USERPROFILE. Named
/// accounts bypass the environment. Original OS path bytes are retained.
pub fn expand(path: &str) -> Result<PathBuf, PathError> {
    expand_with(
        path,
        || {
            if cfg!(windows) {
                crate::invocation_services::var_os("USERPROFILE").filter(|value| !value.is_empty())
            } else {
                crate::invocation_services::var_os("HOME")
            }
        },
        crate::invocation_services::account_home,
    )
}

/// Shared path decision policy over injectable environment/account primitives.
/// Injection preserves call/error order for unknown names and absent/empty HOME.
fn expand_with(
    path: &str,
    home: impl FnOnce() -> Option<OsString>,
    lookup: impl FnOnce(
        Option<&str>,
    ) -> Result<Option<OsString>, kerykeion_core::platform_home::HomeError>,
) -> Result<PathBuf, PathError> {
    let mut components = Path::new(path)
        .components()
        .filter(|component| *component != Component::CurDir);
    let Some(Component::Normal(first)) = components.next() else {
        return Ok(normalize(Path::new(path)));
    };
    let Some(first) = first.to_str().and_then(|text| text.strip_prefix('~')) else {
        return Ok(normalize(Path::new(path)));
    };
    let directory = if first.is_empty() {
        match home() {
            Some(value) => Some(value),
            None => lookup(None).map_err(PathError::Home)?,
        }
    } else {
        lookup(Some(first)).map_err(PathError::Home)?
    };
    let directory = directory.ok_or(PathError::UnknownHome)?;
    if directory.as_encoded_bytes().starts_with(b"~") {
        return Err(PathError::UnknownHome);
    }
    let mut result = if directory.is_empty() {
        PathBuf::from("/")
    } else {
        PathBuf::from(directory)
    };
    for component in components {
        result.push(component);
    }
    Ok(normalize(&result))
}

/// Expand one Source os.path spelling without pathlib's unknown-home refusal.
///
/// Only an initial tilde is eligible. A named account ignores HOME; otherwise
/// current HOME precedes the checked UID lookup. Missing accounts retain the
/// original spelling. Trailing home slashes are removed before literal suffix
/// concatenation, retaining original OS bytes and the empty-home root behavior.
/// No cwd, environment, account record or filesystem object is changed. Native
/// account failures propagate; unlike `expand`, an unresolved tilde is valid.
pub(crate) fn os_expand_user(
    path: &str,
) -> Result<PathBuf, kerykeion_core::platform_home::HomeError> {
    os_expand_user_with(
        Path::new(path),
        |name| {
            // The original scalar path supplies this exact account substring.
            crate::invocation_services::account_home(
                name.map(|name| name.to_str().expect("scalar account is Unicode")),
            )
        },
        |error| error,
    )
}

/// Expand the same POSIX spelling while retaining an original OS path.
/// Non-Unicode account names use the selected OS-aware account primitive;
/// missing support remains an explicit capability error, never a UID lookup.
/// HOME, suffix bytes, unresolved tilde and checked account errors follow the
/// same expansion stage as scalar settings. No stringification or IO is added.
pub(crate) fn os_expand_user_path(
    path: &Path,
) -> Result<PathBuf, crate::invocation_services::EnvironmentError> {
    os_expand_user_with(
        path,
        crate::invocation_services::account_home_os,
        crate::invocation_services::EnvironmentError::Home,
    )
}

/// Apply the one POSIX home/suffix rule to scalar and original OS paths.
/// Only a leading tilde reads HOME/account. A present empty home becomes root;
/// an unknown account returns the original spelling. Callers retain their own
/// checked lookup-error type. Windows expands the current user through
/// `USERPROFILE` and respects both native path separators.
fn os_expand_user_with<E>(
    path: &Path,
    lookup: impl FnOnce(Option<&std::ffi::OsStr>) -> Result<Option<OsString>, E>,
    home_error: impl FnOnce(kerykeion_core::platform_home::HomeError) -> E,
) -> Result<PathBuf, E> {
    if !path.as_os_str().as_encoded_bytes().starts_with(b"~") {
        return Ok(path.to_path_buf());
    }
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        let bytes = path.as_os_str().as_bytes();
        let end = bytes
            .iter()
            .position(|byte| *byte == b'/')
            .unwrap_or(bytes.len());
        let directory = if end == 1 {
            match crate::invocation_services::var_os("HOME") {
                Some(directory) => Some(directory),
                None => lookup(None)?,
            }
        } else {
            lookup(Some(std::ffi::OsStr::from_bytes(&bytes[1..end])))?
        };
        let Some(directory) = directory else {
            return Ok(path.to_path_buf());
        };
        let stop = directory
            .as_bytes()
            .iter()
            .rposition(|byte| *byte != b'/')
            .map_or(0, |index| index + 1);
        let mut result = os_home_prefix(&directory, stop).map_err(home_error)?;
        result.push(std::ffi::OsStr::from_bytes(&bytes[end..]));
        if result.is_empty() {
            result.push("/");
        }
        Ok(PathBuf::from(result))
    }
    #[cfg(windows)]
    {
        let _ = home_error;
        let mut components = path.components();
        let Some(Component::Normal(first)) = components.next() else {
            return Ok(path.to_path_buf());
        };
        let Some(account) = first.to_str().and_then(|first| first.strip_prefix('~')) else {
            return Ok(path.to_path_buf());
        };
        let directory = if account.is_empty() {
            match crate::invocation_services::var_os("USERPROFILE")
                .filter(|value| !value.is_empty())
            {
                Some(profile) => Some(profile),
                None => lookup(None)?,
            }
        } else {
            lookup(Some(std::ffi::OsStr::new(account)))?
        };
        let Some(directory) = directory else {
            return Ok(path.to_path_buf());
        };
        Ok(Path::new(&directory).join(components.as_path()))
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = lookup;
        Err(home_error(
            kerykeion_core::platform_home::HomeError::UnsupportedPlatform,
        ))
    }
}

/// Copy a checked home prefix through safe POSIX filesystem-byte primitives.
/// The caller's bound removes only trailing slash bytes; no Unicode conversion
/// or replacement occurs.
#[cfg(unix)]
fn os_home_prefix(
    directory: &std::ffi::OsStr,
    stop: usize,
) -> Result<OsString, kerykeion_core::platform_home::HomeError> {
    use std::os::unix::ffi::{OsStrExt, OsStringExt};
    Ok(OsString::from_vec(directory.as_bytes()[..stop].to_vec()))
}

/// Resolve Source os.path.abspath through the invocation's current directory.
///
/// Absolute inputs avoid a cwd read. Normalize lexical dot/parent components
/// and repeated separators without touching symlinks or the filesystem; exactly
/// two leading POSIX slashes survive. The original OS bytes are retained. Cwd
/// errors propagate before native setup and no process directory is changed.
pub(crate) fn os_absolute_path(path: &Path) -> std::io::Result<PathBuf> {
    let path = if path.is_absolute() {
        path.to_path_buf()
    } else {
        crate::invocation_services::current_dir()?.join(path)
    };
    let doubled = cfg!(unix)
        && path.as_os_str().as_encoded_bytes().starts_with(b"//")
        && !path.as_os_str().as_encoded_bytes().starts_with(b"///");
    let rooted = path.is_absolute();
    if cfg!(windows) && !rooted {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "path is relative to a different drive",
        ));
    }
    let mut components = Vec::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                if components
                    .last()
                    .is_some_and(|part| matches!(part, Component::Normal(_)))
                {
                    components.pop();
                } else if !rooted {
                    components.push(component);
                }
            }
            // On Windows a drive prefix and root are separate components.
            // Dropping the root would turn C:\foo into C:foo.
            Component::RootDir if !cfg!(windows) => {}
            component => components.push(component),
        }
    }
    let mut result = if doubled {
        PathBuf::from("//")
    } else if rooted && !cfg!(windows) {
        PathBuf::from("/")
    } else {
        PathBuf::new()
    };
    for component in components {
        result.push(component);
    }
    if result.as_os_str().is_empty() {
        result.push(".");
    }
    Ok(result)
}

/// Normalize only native path components, matching pathlib's omitted dot and
/// repeated separator spelling. Double leading POSIX slashes remain distinct;
/// parent components and original filesystem bytes are not resolved or decoded.
pub(crate) fn normalize(path: &Path) -> PathBuf {
    let doubled = cfg!(unix)
        && path.as_os_str().as_encoded_bytes().starts_with(b"//")
        && !path.as_os_str().as_encoded_bytes().starts_with(b"///");
    let mut result = if doubled {
        PathBuf::from("//")
    } else {
        PathBuf::new()
    };
    for component in path
        .components()
        .filter(|component| *component != Component::CurDir)
    {
        if doubled && component == Component::RootDir {
            continue;
        }
        result.push(component);
    }
    if result.as_os_str().is_empty() {
        PathBuf::from(".")
    } else {
        result
    }
}

/// Decode one original file buffer strictly, preserving the defining codec
/// ValueError message on invalid starts, continuations and truncated tails.
/// Returns a borrowed valid UTF-8 view; no replacement text or unchecked pairing
/// of decoder errors/buffers can enter the native application policy.
pub fn decode_utf8(data: &[u8]) -> Result<&str, String> {
    std::str::from_utf8(data).map_err(|error| utf8_error(data, error))
}

/// Format offsets from this exact buffer's checked decoder failure.
fn utf8_error(data: &[u8], error: std::str::Utf8Error) -> String {
    let start = error.valid_up_to();
    let end = error
        .error_len()
        .map_or(data.len(), |length| start + length);
    let reason = if error.error_len().is_none() {
        "unexpected end of data"
    } else if matches!(data[start], 0x80..=0xc1 | 0xf5..=0xff) {
        "invalid start byte"
    } else {
        "invalid continuation byte"
    };
    if end == start + 1 {
        format!(
            "'utf-8' codec can't decode byte 0x{:02x} in position {start}: {reason}",
            data[start]
        )
    } else {
        format!(
            "'utf-8' codec can't decode bytes in position {start}-{}: {reason}",
            end - 1
        )
    }
}

#[cfg(all(test, windows))]
mod windows_tests {
    use super::*;

    #[test]
    fn expands_profile_paths_without_changing_their_drive() {
        use crate::invocation_services::{CommandEnvironment, CommandServices, with_services};
        use std::sync::Arc;

        struct Environment;
        impl CommandEnvironment for Environment {
            fn var_os(&self, name: &str) -> Option<OsString> {
                (name == "USERPROFILE").then(|| r"D:\Profiles\Renée".into())
            }
        }
        let services = Arc::new(CommandServices {
            environment: Some(Arc::new(Environment)),
            ..Default::default()
        });
        with_services(services, || {
            assert_eq!(
                os_expand_user(r"~\charts").unwrap(),
                Path::new(r"D:\Profiles\Renée\charts")
            );
            assert_eq!(
                expand("~/charts").unwrap(),
                Path::new(r"D:\Profiles\Renée\charts")
            );
        });
        for (raw, expected) in [
            (r"D:\charts\test\..\result.svg", r"D:\charts\result.svg"),
            (
                r"\\server\share\charts\test\..\result.svg",
                r"\\server\share\charts\result.svg",
            ),
        ] {
            let resolved = os_absolute_path(Path::new(raw)).unwrap();
            assert!(resolved.is_absolute());
            assert_eq!(resolved, Path::new(expected));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    #[test]
    fn home_empty_missing_named_and_unknown_observe_exact_order() {
        let trace = RefCell::new(Vec::new());
        assert_eq!(
            expand_with(
                "~/a",
                || {
                    trace.borrow_mut().push("HOME");
                    Some("".into())
                },
                |_| panic!("empty HOME must not query passwd")
            )
            .unwrap(),
            PathBuf::from("/a")
        );
        assert_eq!(*trace.borrow(), vec!["HOME"]);
        trace.borrow_mut().clear();
        assert_eq!(
            expand_with(
                "~account/a",
                || panic!("named account ignores HOME"),
                |user| {
                    assert_eq!(user, Some("account"));
                    Ok(Some("/home/account".into()))
                }
            )
            .unwrap(),
            PathBuf::from("/home/account/a")
        );
        assert_eq!(
            expand_with(
                "~/a",
                || None,
                |user| {
                    assert_eq!(user, None);
                    Ok(Some("/home/current".into()))
                }
            )
            .unwrap(),
            PathBuf::from("/home/current/a")
        );
        assert!(matches!(
            expand_with("~unknown", || panic!("named HOME"), |_| Ok(None)),
            Err(PathError::UnknownHome)
        ));
    }
    #[test]
    fn strict_utf8_start_continuation_and_tail_spelling() {
        for (bytes, message) in [
            (
                &b"a\xff"[..],
                "'utf-8' codec can't decode byte 0xff in position 1: invalid start byte",
            ),
            (
                &b"\xe2\x82"[..],
                "'utf-8' codec can't decode bytes in position 0-1: unexpected end of data",
            ),
            (
                &b"\xe2\x82x"[..],
                "'utf-8' codec can't decode bytes in position 0-1: invalid continuation byte",
            ),
        ] {
            assert_eq!(decode_utf8(bytes).unwrap_err(), message);
        }
    }
}
