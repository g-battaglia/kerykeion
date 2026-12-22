// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2025-2026 Giacomo Battaglia
// Adapted from libephemeris/_dotenv.py at
// 37ffb0555b7a9f5083b4f1b6dc1a0f10feeb85fa (AGPL-3.0-only).

//! Typed dotenv configuration for an invocation-owned environment.
//! Only LIBEPHEMERIS_ keys are returned. The caller applies no-override writes
//! to its own environment; this module never changes process state or opens an
//! ephemeris. Text has no interpolation or escape decoding.

use crate::foundation::error::{KerykeionError, Result};
use std::path::{Path, PathBuf};

/// Filesystem operations needed to read one optional dotenv configuration.
/// Paths and text are owned native values; errors retain their original Core
/// classification. No configuration callback or opaque policy value is used.
pub trait DotenvFiles {
    /// Invocation project directory, without changing process cwd.
    fn project_directory(&self) -> Result<PathBuf>;
    /// User directory used for the optional .libephemeris/.env search.
    fn user_directory(&self) -> Result<PathBuf>;
    /// Whether the supplied path names an existing ordinary file.
    fn is_file(&self, path: &Path) -> Result<bool>;
    /// Read one UTF-8 file without altering it.
    fn read_utf8(&self, path: &Path) -> Result<String>;
}

/// Parse the supported namespaced assignments in file order.
/// Blank/comment lines and unrelated keys are ignored. Optional `export `,
/// paired quotes, quoted comments and unquoted space-hash comments retain their
/// existing literal values; no interpolation, escapes or environment lookup runs.
pub fn parse(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter_map(parse_line)
        .filter(|(key, _)| key.starts_with("LIBEPHEMERIS_"))
        .collect()
}

fn parse_line(original: &str) -> Option<(String, String)> {
    let whitespace = char::is_whitespace;
    let mut line = original.trim_matches(whitespace);
    if line.is_empty() || line.starts_with('#') {
        return None;
    }
    if let Some(exported) = line.strip_prefix("export ") {
        line = exported.trim_matches(whitespace);
    }
    let (key, value) = line.split_once('=')?;
    let key = key.trim_matches(whitespace);
    if key.is_empty() {
        return None;
    }
    let mut value = value.trim_matches(whitespace);
    if let Some(quote @ ('\'' | '"')) = value.chars().next() {
        if value.len() >= 2 && value.ends_with(quote) {
            value = &value[1..value.len() - 1];
        } else if let Some(captured) = quoted_comment(value, quote) {
            value = captured;
        }
    } else if let Some(comment) = value.find(" #") {
        value = value[..comment].trim_end_matches(whitespace);
    }
    Some((key.into(), value.into()))
}

/// Select the last matching closing quote followed by whitespace and a hash.
fn quoted_comment(value: &str, quote: char) -> Option<&str> {
    let end = value.find('\n').unwrap_or(value.len());
    for (index, candidate) in value[..end].char_indices().rev() {
        if index == 0 || candidate != quote {
            continue;
        }
        let after = &value[index + quote.len_utf8()..];
        let stripped = after.trim_start_matches(char::is_whitespace);
        if stripped.len() < after.len() && stripped.starts_with('#') {
            return Some(&value[quote.len_utf8()..index]);
        }
    }
    None
}

fn default_search_failure(error: &KerykeionError) -> bool {
    matches!(
        error,
        KerykeionError::IoError { .. } | KerykeionError::OperationFailed(_)
    )
}

fn find_file(files: &impl DotenvFiles, explicit: Option<&Path>) -> Result<Option<PathBuf>> {
    if let Some(path) = explicit {
        return files
            .is_file(path)
            .map(|exists| exists.then(|| path.to_path_buf()));
    }
    for home in [false, true] {
        let candidate = (|| {
            let directory = if home {
                files.user_directory()?.join(".libephemeris")
            } else {
                files.project_directory()?
            };
            let path = directory.join(".env");
            files.is_file(&path).map(|exists| exists.then_some(path))
        })();
        match candidate {
            Ok(Some(path)) => return Ok(Some(path)),
            Ok(None) => {}
            Err(error) if default_search_failure(&error) => {}
            Err(error) => return Err(error),
        }
    }
    Ok(None)
}

/// Read one explicit or project/home dotenv file and return ordered assignments.
/// An explicit missing file stops discovery. Default project/home IO/runtime
/// misses permit the next path; file-read IO/UTF-8 failures yield no assignments.
/// Other failures propagate without retry, process writes or a second parser.
pub fn load(files: &impl DotenvFiles, explicit: Option<&Path>) -> Result<Vec<(String, String)>> {
    let Some(path) = find_file(files, explicit)? else {
        return Ok(Vec::new());
    };
    match files.read_utf8(&path) {
        Ok(text) => Ok(parse(&text)),
        Err(KerykeionError::IoError { .. }) => Ok(Vec::new()),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod typed_dotenv_tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn namespaced_lines_preserve_literals_quotes_comments_and_file_order() {
        let values = parse(concat!(
            "# ignored\nexport LIBEPHEMERIS_PRECISION='extended' # comment\n",
            "LIBEPHEMERIS_PRECISION=base\n",
            "LIBEPHEMERIS_CONFIG=\"nested # literal.toml\"\n",
            "LIBEPHEMERIS_DATA_DIR=relative-owned-data # trailing\n",
            "LIBEPHEMERIS_LITERAL=one#two\n",
            "LIBEPHEMERIS_EMPTY=\nLIBEPHEMERIS_UNCLOSED='literal\n",
            "KERYKEION_BACKEND=swiss\nIGNORED_VENDOR_KEY=not-installed\n",
            "invalid line\n=missing-key\n",
        ));
        assert_eq!(
            values,
            [
                ("LIBEPHEMERIS_PRECISION", "extended"),
                ("LIBEPHEMERIS_PRECISION", "base"),
                ("LIBEPHEMERIS_CONFIG", "nested # literal.toml"),
                ("LIBEPHEMERIS_DATA_DIR", "relative-owned-data"),
                ("LIBEPHEMERIS_LITERAL", "one#two"),
                ("LIBEPHEMERIS_EMPTY", ""),
                ("LIBEPHEMERIS_UNCLOSED", "'literal"),
            ]
            .map(|(key, value)| (key.to_owned(), value.to_owned()))
        );
    }

    #[test]
    fn standard_whitespace_and_line_endings_preserve_quoted_configuration() {
        assert_eq!(
            parse(
                "\u{2003}LIBEPHEMERIS_UNICODE='unicode-value'\t# comment\r\nLIBEPHEMERIS_TAIL=tail\n"
            ),
            [
                (
                    "LIBEPHEMERIS_UNICODE".to_owned(),
                    "unicode-value".to_owned()
                ),
                ("LIBEPHEMERIS_TAIL".to_owned(), "tail".to_owned())
            ]
        );
        assert_eq!(
            parse("LIBEPHEMERIS_QUOTES=\"a\" # first \"b\" # last"),
            [(
                "LIBEPHEMERIS_QUOTES".to_owned(),
                "a\" # first \"b".to_owned()
            )]
        );
    }

    struct Files {
        values: BTreeMap<PathBuf, String>,
        read_error: bool,
    }
    impl DotenvFiles for Files {
        fn project_directory(&self) -> Result<PathBuf> {
            Ok("/project".into())
        }
        fn user_directory(&self) -> Result<PathBuf> {
            Ok("/home/user".into())
        }
        fn is_file(&self, path: &Path) -> Result<bool> {
            Ok(self.values.contains_key(path))
        }
        fn read_utf8(&self, path: &Path) -> Result<String> {
            if self.read_error {
                return Err(KerykeionError::io_diagnostic(
                    path.display().to_string(),
                    "unreadable configuration",
                    std::io::ErrorKind::PermissionDenied,
                ));
            }
            Ok(self
                .values
                .get(path)
                .expect("selected existing file")
                .clone())
        }
    }
    fn files(entries: &[(&str, &str)]) -> Files {
        Files {
            values: entries
                .iter()
                .map(|(path, text)| (PathBuf::from(path), String::from(*text)))
                .collect(),
            read_error: false,
        }
    }

    #[test]
    fn explicit_file_and_project_home_precedence_preserve_missing_override() {
        let mut files = files(&[
            ("/explicit.env", "LIBEPHEMERIS_PRECISION=explicit"),
            ("/project/.env", "LIBEPHEMERIS_PRECISION=project"),
            (
                "/home/user/.libephemeris/.env",
                "LIBEPHEMERIS_PRECISION=home",
            ),
        ]);
        assert_eq!(
            load(&files, Some(Path::new("/explicit.env"))).unwrap()[0].1,
            "explicit"
        );
        assert!(
            load(&files, Some(Path::new("/missing.env")))
                .unwrap()
                .is_empty()
        );
        assert_eq!(load(&files, None).unwrap()[0].1, "project");
        files.values.remove(Path::new("/project/.env"));
        assert_eq!(load(&files, None).unwrap()[0].1, "home");
    }

    #[test]
    fn unreadable_selected_file_produces_no_assignments() {
        let mut files = files(&[("/project/.env", "LIBEPHEMERIS_PRECISION=extended")]);
        files.read_error = true;
        assert!(load(&files, None).unwrap().is_empty());
    }
}
