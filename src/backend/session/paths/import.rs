//! Typed backend and data-path selection for public import configuration.
//!
//! Inputs are captured once by the binding. Selection acquires no provider or
//! ephemeris image and performs no astronomy. Only blank file-provider paths inspect
//! the declared default directory; unreadable or absent directories mean no data.

use std::{ffi::OsStr, path::Path};

fn python_whitespace(word: char) -> bool {
    word.is_whitespace() || matches!(word, '\u{1c}'..='\u{1f}')
}

fn stripped(value: &str) -> &str {
    value.trim_matches(python_whitespace)
}

fn stripped_path(value: &OsStr) -> &OsStr {
    if let Some(text) = value.to_str() {
        return OsStr::new(stripped(text));
    }
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;

        let bytes = value.as_bytes();
        let mut chunks = bytes.utf8_chunks();
        let first = chunks.next().expect("undecodable value is nonempty");
        let start = first.valid().len() - first.valid().trim_start_matches(python_whitespace).len();
        let last = chunks.last().unwrap_or(first);
        let trailing = if last.invalid().is_empty() {
            last.valid().len() - last.valid().trim_end_matches(python_whitespace).len()
        } else {
            0
        };
        OsStr::from_bytes(&bytes[start..bytes.len() - trailing])
    }
    #[cfg(not(unix))]
    value
}

fn normalized_environment_repr(raw: &OsStr) -> String {
    let raw = stripped_path(raw);
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;

        let mut normalized = Vec::with_capacity(raw.len());
        for chunk in raw.as_bytes().utf8_chunks() {
            normalized.extend_from_slice(chunk.valid().to_lowercase().as_bytes());
            normalized.extend_from_slice(chunk.invalid());
        }
        crate::foundation::utilities::python_repr_os_str(OsStr::from_bytes(&normalized))
    }
    #[cfg(not(unix))]
    crate::foundation::utilities::python_repr_str(&stripped(&raw.to_string_lossy()).to_lowercase())
}

fn unknown_backend(name_repr: &str) -> String {
    format!("KERYKEION_BACKEND={name_repr} is not valid. Choose one of: libephemeris, swisseph")
}

/// Resolve the public Python backend vocabulary from one environment value.
/// Blank input selects the native LibEphemeris default. Only the two declared Python
/// names are admitted; CLI aliases do not widen this import contract. Invalid
/// requests return the public ValueError message after strip/lower normalization.
pub fn backend_name(raw: &str) -> Result<&'static str, String> {
    let name = stripped(raw).to_lowercase();
    if name.is_empty() {
        return Ok("libephemeris");
    }
    crate::backend::engine_selection::PYTHON_IMPORT_ENGINES
        .iter()
        .find(|(candidate, _)| *candidate == name)
        .map(|(name, _)| *name)
        .ok_or_else(|| unknown_backend(&crate::foundation::utilities::python_repr_str(&name)))
}

/// Resolve the POSIX environment request, including Python surrogateescape
/// diagnostics for undecodable bytes. Only an absent or blank value defaults.
pub fn backend_name_from_environment(raw: &OsStr) -> Result<&'static str, String> {
    raw.to_str().map_or_else(
        || Err(unknown_backend(&normalized_environment_repr(raw))),
        backend_name,
    )
}

/// Whether one directory contains a name ending in `.se1`, case-insensitively.
/// This discovery rule reads names only. It neither opens a data file nor
/// certifies a file's contents. Any directory/read failure returns false.
pub fn directory(path: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(path) else {
        return false;
    };
    let Ok(entries) = entries.collect::<std::io::Result<Vec<_>>>() else {
        return false;
    };
    for entry in entries {
        if entry
            .file_name()
            .to_string_lossy()
            .to_lowercase()
            .ends_with(".se1")
        {
            return true;
        }
    }
    false
}

/// Choose the public ephemeris path from one captured request and default.
/// A nonblank request wins verbatim after stripping. Blank file-provider requests use
/// the supplied public default only when a `.se1` name is present; all other
/// cases return empty text. No home recapture, normalization or download occurs.
pub fn import_path(backend: &str, raw: &str, default: &Path) -> String {
    import_path_from_environment(backend, OsStr::new(raw), default)
        .to_string_lossy()
        .into_owned()
}

/// Choose the Python import path while preserving actual filesystem bytes.
/// Trimming and default discovery follow [`import_path`].
pub fn import_path_from_environment<'a>(
    backend: &str,
    raw: &'a OsStr,
    default: &'a Path,
) -> &'a OsStr {
    let requested = stripped_path(raw);
    if !requested.is_empty() {
        requested
    } else if backend == "swisseph" && directory(default) {
        default.as_os_str()
    } else {
        OsStr::new("")
    }
}

fn unknown_mode(mode_repr: &str) -> String {
    format!(
        "Invalid KERYKEION_LEB_MODE={mode_repr}. Must be one of ('leb', 'auto', 'skyfield', 'horizons')."
    )
}

/// Admit the backend-specific calculation-mode import value without an owner.
/// Only LibEphemeris captures a mode. It keeps its
/// existing four labels and public invalid-value diagnostic; no engine, file,
/// network service, SDK metadata or alternate calculation is acquired here.
pub fn import_mode(backend: &str, raw: &str) -> Result<Option<String>, String> {
    if backend != "libephemeris" {
        return Ok(None);
    }
    let mode = stripped(raw).to_lowercase();
    if ["leb", "auto", "skyfield", "horizons"].contains(&mode.as_str()) {
        Ok(Some(mode))
    } else {
        Err(unknown_mode(
            &crate::foundation::utilities::python_repr_str(&mode),
        ))
    }
}

/// Apply [`import_mode`] to an actual environment value. Invalid POSIX
/// bytes remain distinguishable in the escaped LibEphemeris diagnostic.
pub fn import_mode_from_environment(backend: &str, raw: &OsStr) -> Result<Option<String>, String> {
    if backend != "libephemeris" {
        return Ok(None);
    }
    raw.to_str().map_or_else(
        || Err(unknown_mode(&normalized_environment_repr(raw))),
        |text| import_mode(backend, text),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn python_backend_vocabulary_excludes_cli_aliases() {
        for (raw, expected) in [
            ("", "libephemeris"),
            (" \t", "libephemeris"),
            (" SWISSEPH ", "swisseph"),
            ("\u{1c}libephemeris\u{1f}", "libephemeris"),
        ] {
            assert_eq!(backend_name(raw), Ok(expected));
        }
        assert_eq!(
            backend_name(" native "),
            Err(
                "KERYKEION_BACKEND='native' is not valid. Choose one of: libephemeris, swisseph"
                    .into()
            )
        );
    }

    #[cfg(unix)]
    #[test]
    fn undecodable_python_backend_request_cannot_select_the_default() {
        use std::os::unix::ffi::OsStrExt;

        assert_eq!(
            backend_name_from_environment(std::ffi::OsStr::from_bytes(
                b"\t LIB\xffEPHEMERIS \xc2\xa0"
            )),
            Err("KERYKEION_BACKEND='lib\\udcffephemeris' is not valid. Choose one of: libephemeris, swisseph".into())
        );
    }

    #[cfg(unix)]
    #[test]
    fn undecodable_mode_is_rejected_and_paths_preserve_filesystem_bytes() {
        use std::os::unix::ffi::OsStrExt;

        let mode = OsStr::from_bytes(b"  L\xffEB \xc2\xa0");
        assert_eq!(import_mode_from_environment("swisseph", mode), Ok(None));
        assert_eq!(
            import_mode_from_environment("libephemeris", mode),
            Err(unknown_mode("'l\\udcffeb'"))
        );
        let raw = OsStr::from_bytes(b" \t./data-\xff/ \xc2\xa0");
        let expected = OsStr::from_bytes(b"./data-\xff/");
        for backend in ["libephemeris", "swisseph"] {
            assert_eq!(
                import_path_from_environment(backend, raw, Path::new("")),
                expected
            );
        }
    }

    #[test]
    fn explicit_paths_and_default_discovery_keep_their_public_spelling() {
        let root = std::env::temp_dir().join(format!(
            "kerykeion-import-path-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&root).unwrap();
        {
            assert_eq!(
                import_path("swisseph", "  ./manual/../path/  ", &root),
                "./manual/../path/"
            );
            assert_eq!(import_path("swisseph", "", &root), "");
            std::fs::write(root.join("unrelated.se1.tmp"), b"").unwrap();
            assert_eq!(import_path("swisseph", "", &root), "");
            std::fs::write(root.join("manual.SE1"), b"").unwrap();
            assert_eq!(
                import_path("swisseph", "\u{1c} ", &root),
                root.to_string_lossy()
            );
            assert_eq!(import_path("libephemeris", "", &root), "");
            assert!(!directory(&root.join("missing")));
            assert!(!directory(&root.join("manual.SE1")));
        }
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn mode_capture_is_exclusive_to_libephemeris() {
        assert_eq!(import_mode("swisseph", "invalid"), Ok(None));
        assert_eq!(import_mode("libephemeris", " LEB "), Ok(Some("leb".into())));
        assert_eq!(import_mode("libephemeris", " "), Err(
            "Invalid KERYKEION_LEB_MODE=''. Must be one of ('leb', 'auto', 'skyfield', 'horizons').".into()));
    }
}
