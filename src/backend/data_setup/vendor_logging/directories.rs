//! Typed data-root precedence with native path expansion.
//! Environment text is stripped once, then a nonempty cached root and an
//! optional native default are considered. No process environment, filesystem
//! contents or backend is read here; the caller supplies its captured values.

use crate::foundation::error::Result;
use std::path::{Path, PathBuf};

/// Captured values that may select the invocation's data root.
/// Environment/cached strings are distinct from a default native path so that
/// non-Unicode filesystem bytes are preserved. Empty cached strings are absent;
/// an explicitly supplied default path is used without adding a new default.
#[derive(Clone, Copy, Debug, Default)]
pub struct DataDirectoryRequest<'a> {
    /// Raw environment override; surrounding application whitespace is ignored.
    pub environment: Option<&'a str>,
    /// Validated canonical configuration text, used when environment is empty.
    pub cached: Option<&'a str>,
    /// Existing application default, used only when both text roots are absent.
    pub default: Option<&'a Path>,
}

/// Native user expansion and absolute-path services for one selected root.
/// Implementations preserve OS path bytes and return checked Core IO/configuration
/// failures. They do not evaluate objects or capture dynamically replaced functions.
pub trait DataDirectoryPaths {
    /// Expand the selected native path's home prefix, preserving unknown homes.
    fn expand_user(&self, path: &Path) -> Result<PathBuf>;
    /// Resolve the expanded path against the invocation's current directory.
    fn absolute_path(&self, path: &Path) -> Result<PathBuf>;
}

/// Resolve environment, canonical configuration, then the supplied default.
/// Only environment text is whitespace-normalized. Expansion precedes absolute
/// resolution for the one selected native path; either failure returns unchanged.
/// No root means `None`, leaving an existing caller fallback intact. This does
/// not create directories, acquire data files or invent a home/default value.
pub fn resolve(
    paths: &impl DataDirectoryPaths,
    request: DataDirectoryRequest<'_>,
) -> Result<Option<PathBuf>> {
    let environment = request
        .environment
        .unwrap_or("")
        .trim_matches(char::is_whitespace);
    let selected = if !environment.is_empty() {
        Some(Path::new(environment))
    } else if let Some(cached) = request.cached.filter(|value| !value.is_empty()) {
        Some(Path::new(cached))
    } else {
        request.default
    };
    let Some(selected) = selected else {
        return Ok(None);
    };
    let expanded = paths.expand_user(selected)?;
    paths.absolute_path(&expanded).map(Some)
}

#[cfg(test)]
mod typed_data_directory_tests {
    use super::*;
    use crate::foundation::error::KerykeionError;

    struct Paths;
    impl DataDirectoryPaths for Paths {
        fn expand_user(&self, path: &Path) -> Result<PathBuf> {
            Ok(match path.strip_prefix("~") {
                Ok(suffix) => Path::new("/home/user").join(suffix),
                Err(_) => path.to_path_buf(),
            })
        }
        fn absolute_path(&self, path: &Path) -> Result<PathBuf> {
            Ok(Path::new("/command").join(path))
        }
    }

    #[test]
    fn environment_precedes_cached_and_default_after_whitespace_admission() {
        let selected = resolve(
            &Paths,
            DataDirectoryRequest {
                environment: Some("\u{2003} ~/environment \t"),
                cached: Some("cached"),
                default: Some(Path::new("/default")),
            },
        )
        .unwrap();
        assert_eq!(
            selected.as_deref(),
            Some(Path::new("/home/user/environment"))
        );
    }

    #[test]
    fn blank_environment_selects_exact_cached_text_then_supplied_default() {
        let selected = resolve(
            &Paths,
            DataDirectoryRequest {
                environment: Some(" \t"),
                cached: Some(" cached "),
                default: Some(Path::new("/default")),
            },
        )
        .unwrap();
        assert_eq!(selected.as_deref(), Some(Path::new("/command/ cached ")));
        let selected = resolve(
            &Paths,
            DataDirectoryRequest {
                environment: None,
                cached: Some(""),
                default: Some(Path::new("~/default")),
            },
        )
        .unwrap();
        assert_eq!(selected.as_deref(), Some(Path::new("/home/user/default")));
        assert!(
            resolve(&Paths, DataDirectoryRequest::default())
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn selected_path_failure_is_returned_without_a_fallback() {
        struct Failure;
        impl DataDirectoryPaths for Failure {
            fn expand_user(&self, _path: &Path) -> Result<PathBuf> {
                Err(KerykeionError::OperationFailed(
                    "selected path refused".into(),
                ))
            }
            fn absolute_path(&self, _path: &Path) -> Result<PathBuf> {
                panic!("failed expansion cannot produce an absolute path")
            }
        }
        let result = resolve(
            &Failure,
            DataDirectoryRequest {
                environment: Some("selected"),
                cached: Some("cached"),
                default: Some(Path::new("/default")),
            },
        );
        assert!(
            matches!(result, Err(KerykeionError::OperationFailed(message)) if message == "selected path refused")
        );
    }

    #[cfg(unix)]
    #[test]
    fn native_default_preserves_non_unicode_path_bytes() {
        use std::os::unix::ffi::OsStringExt;
        let default = PathBuf::from(std::ffi::OsString::from_vec(b"/native/\xff".to_vec()));
        let selected = resolve(
            &Paths,
            DataDirectoryRequest {
                default: Some(&default),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(selected, Some(default));
    }
}
