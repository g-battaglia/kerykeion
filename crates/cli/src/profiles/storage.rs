//! Profile names, path resolution, strict reads and atomic store writes.
//!
//! Store discovery remains read-only; directory creation and protection belong
//! exclusively to the save path. Dispatch continues to select the store itself.

use crate::{CliBackend, KerykeionError, Path, PathBuf, SavedProfileMeta, close_matches, py_repr};

/// The pinned `profile_path` charset guard, with the verbatim error texts.
///
/// Names are ASCII letters, digits, spaces, `_`, `-` and `.` with no leading
/// or trailing spaces or dots (so a name can never escape the store). An
/// empty name keeps the pin's dedicated text (`profile name must not be
/// empty`), which `profile_path` raises before the charset check. This is the
/// pin's `re.fullmatch(r"[A-Za-z0-9_.\- ]+")` + `name.strip(" .")` +
/// `{".", ".."}` triple (`profiles.py:52-56`); the `{name!r}` rendering is
/// [`py_repr`], the CPython-`repr` helper.
pub(crate) fn check_profile_name(name: &str) -> Result<(), KerykeionError> {
    if name.is_empty() {
        return Err(KerykeionError::InvalidConfiguration(
            "profile name must not be empty".to_owned(),
        ));
    }
    let charset = name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-' | ' '));
    let stripped = name.trim_matches([' ', '.']);
    if !charset || stripped != name || name == "." || name == ".." {
        return Err(KerykeionError::InvalidConfiguration(format!(
            "invalid profile name {}: use only ASCII letters, digits, spaces, '_', '-' and '.', with no leading or trailing spaces or dots",
            py_repr(name)
        )));
    }
    Ok(())
}

/// Profile names already saved in `dir` (stems of `*.json`); a missing store
/// is simply empty, like the pinned `list_profiles` (`profiles.py:161-164`,
/// read-only there and here). Byte `sort` and the pin's `sorted` agree
/// (UTF-8 byte order is codepoint order). Non-UTF-8 stems are skipped
/// (`Path::to_str`); the pin's `pathlib` stems would surface them escaped —
/// unpinned, no suite covers it.
pub(crate) fn list_store_names(dir: &Path) -> Vec<String> {
    let mut names = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return names;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().is_some_and(|ext| ext == "json")
            && let Some(stem) = path.file_stem().and_then(|stem| stem.to_str())
        {
            names.push(stem.to_owned());
        }
    }
    names.sort();
    names
}

/// Resolve a `-s`/`-S` spec the pinned `profiles.resolve_path` way.
///
/// An existing file path wins; a path-shaped spec that is not a file is a
/// missing file; otherwise the spec is a store name (charset-guarded) and a
/// miss is `ProfileNotFound` with up to five close matches at the pinned 0.4
/// cutoff. `-` and `/dev/stdin` never resolve, matching the pinned explicit
/// refusal. Every arm is invalid input (exit 4), mirroring the pinned
/// `FileNotFoundError`/`ValueError` classification. A bad-charset spec fails
/// in [`check_profile_name`]: the pin's `profile_path` `ValueError` likewise
/// propagates out of `resolve_path` unconverted (`profiles.py:176`), never
/// as `ProfileNotFound`. `~` expansion reuses the checked host account/path service, including named
/// accounts and absent HOME. Unknown account resolution is an unexpected
/// runtime error; ordinary missing-file text uses the expanded path. Full
/// standalone traceback frames remain a separate console requirement.
pub(crate) fn resolve_profile_path(dir: &Path, spec: &str) -> Result<PathBuf, KerykeionError> {
    if spec == "-" || spec == "/dev/stdin" {
        return Err(KerykeionError::InvalidConfiguration(format!(
            "No profile named {} and no such file.",
            py_repr(spec)
        )));
    }
    let candidate =
        crate::render_options::path_settings::expand(spec).map_err(|error| match error {
            crate::render_options::path_settings::PathError::UnknownHome => {
                KerykeionError::InternalError(error.to_string())
            }
            _ => KerykeionError::InvalidConfiguration(error.to_string()),
        })?;
    if candidate.is_file() {
        return Ok(candidate);
    }
    if spec.starts_with('/')
        || spec.starts_with('~')
        || spec.contains('/')
        || spec.ends_with(".json")
    {
        return Err(KerykeionError::InvalidConfiguration(format!(
            "No such profile file: {}",
            candidate.display()
        )));
    }
    check_profile_name(spec)?;
    let in_store = dir.join(format!("{spec}.json"));
    if in_store.is_file() {
        return Ok(in_store);
    }
    let suggestions = close_matches(spec, &list_store_names(dir), 5, 0.4);
    // Pinned shape: `... and no such file.` bare, or `... and no such
    // file. Did you mean: ...?` with no trailing dot after the `?`.
    if suggestions.is_empty() {
        Err(KerykeionError::InvalidConfiguration(format!(
            "No profile named {} and no such file.",
            py_repr(spec)
        )))
    } else {
        Err(KerykeionError::InvalidConfiguration(format!(
            "No profile named {} and no such file. Did you mean: {}?",
            py_repr(spec),
            suggestions.join(", ")
        )))
    }
}

/// The pinned `PROFILE_FORMAT_VERSION` default for files that omit it.
pub(crate) fn default_profile_version() -> i64 {
    1
}

/// Capture the existing provenance fields at the current metadata stage.
/// Timestamp is UTC text at whole-second resolution; backend/version describe
/// the actual selected native build without creating a profile or touching IO.
pub(super) fn profile_metadata() -> SavedProfileMeta {
    SavedProfileMeta {
        kerykeion_version: env!("CARGO_PKG_VERSION").to_owned(),
        backend: CliBackend::active_backend_label(),
        created_at: crate::emission::utc_seconds(),
    }
}

/// Format the existing file diagnostic from structured errno and selected path.
/// Only the exact suffix supplied by Rust's OS-error Display is removed; class
/// and errno never come from parsed text. Errors without errno keep their own
/// complete diagnostic. No file, locale, environment or error state is reread.
pub(super) fn profile_io_message(path: &Path, error: &std::io::Error) -> String {
    let description = error.to_string();
    match error.raw_os_error() {
        Some(errno) => {
            let suffix = format!(" (os error {errno})");
            let description = description.strip_suffix(&suffix).unwrap_or(&description);
            format!(
                "[Errno {errno}] {description}: {}",
                py_repr(&path.to_string_lossy())
            )
        }
        None => description,
    }
}

/// Read a stored recipe as strict UTF-8 through the shared native decoder.
/// File access preserves real errno, host message and original path repr;
/// invalid byte sequences use the original codec error before JSON/schema parsing or any subject work.
/// No file, profile, cache or source data is modified by this read boundary.
pub(crate) fn read_profile_text(path: &Path) -> Result<String, KerykeionError> {
    let bytes = crate::invocation_io::read_file(path)
        .map_err(|error| KerykeionError::InvalidConfiguration(profile_io_message(path, &error)))?;
    crate::render_options::path_settings::decode_utf8(&bytes)
        .map(str::to_owned)
        .map_err(KerykeionError::InvalidConfiguration)
}

/// Create the profile store with the pinned 0700 mode (write path only, so
/// a lookup miss has no side effects like `ensure_profile_store`).
///
/// The pinned helper chmods both the app directory and the store to 0700;
/// `app_dir` carries the app directory when the caller resolved the real XDG
/// store (`None` for a test override, whose parent is unrelated scratch —
/// chmodding it would touch directories outside the store). Like the pin's
/// `except OSError: pass`, chmod failures are ignored (non-POSIX
/// filesystems); a `create_dir_all` failure is invalid input, like the pin's
/// `OSError`→4 arm.
pub(super) fn ensure_store_dir(store: &Path, app_dir: Option<&Path>) -> Result<(), KerykeionError> {
    std::fs::create_dir_all(store).map_err(|error| {
        KerykeionError::InvalidConfiguration(format!(
            "cannot create the profile store at {}: {error}",
            store.display()
        ))
    })?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let _ = std::fs::set_permissions(store, std::fs::Permissions::from_mode(0o700));
        if let Some(app_dir) = app_dir {
            let _ = std::fs::set_permissions(app_dir, std::fs::Permissions::from_mode(0o700));
        }
    }
    Ok(())
}

/// Operations performed after the caller creates a sibling temporary file.
trait AtomicProfile {
    type Error;

    fn write_sync_close(&mut self) -> Result<(), Self::Error>;
    fn protect(&mut self) -> Result<(), Self::Error>;
    fn replace(&mut self) -> Result<(), Self::Error>;
    fn fail(&mut self, error: Self::Error) -> Self::Error;
}

/// Finish the write in order, cleaning up the temporary on any propagated error.
fn finish_atomic<I: AtomicProfile>(io: &mut I) -> Result<(), I::Error> {
    let result = (|| {
        io.write_sync_close()?;
        io.protect()?;
        io.replace()
    })();
    result.map_err(|error| io.fail(error))
}

/// Native file primitives for atomic profile completion.
struct AtomicFile<'a> {
    path: &'a Path,
    temporary: std::path::PathBuf,
    file: Option<std::fs::File>,
    body: &'a str,
}
/// The shared owner orders serialization, durable close, protection and replace.
impl AtomicProfile for AtomicFile<'_> {
    type Error = std::io::Error;
    fn write_sync_close(&mut self) -> std::io::Result<()> {
        use std::io::Write as _;
        let file = self
            .file
            .as_mut()
            .expect("created descriptor is owned until close");
        file.write_all(self.body.as_bytes())?;
        file.flush()?;
        file.sync_all()?;
        self.file.take();
        Ok(())
    }
    fn protect(&mut self) -> std::io::Result<()> {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let _ =
                std::fs::set_permissions(&self.temporary, std::fs::Permissions::from_mode(0o600));
        }
        Ok(())
    }
    fn replace(&mut self) -> std::io::Result<()> {
        std::fs::rename(&self.temporary, self.path)
    }
    fn fail(&mut self, error: std::io::Error) -> std::io::Error {
        self.file.take();
        match std::fs::remove_file(&self.temporary) {
            Ok(()) => error,
            Err(cleanup) if cleanup.kind() == std::io::ErrorKind::NotFound => error,
            Err(cleanup) => cleanup,
        }
    }
}
/// Write UTF8/LF profile bytes using an exclusively created hidden sibling.
/// Flush and fsync complete before close, mode0600 and atomic replacement.
/// Creation and cleanup errors propagate as invalid configuration; mode errors
/// are ignored, matching Source on filesystems without POSIX permissions.
pub(crate) fn write_profile_atomic(path: &Path, body: &str) -> Result<(), KerykeionError> {
    let failed = |error: std::io::Error| {
        KerykeionError::InvalidConfiguration(format!("cannot write {}: {error}", path.display()))
    };
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    for nonce in 1..=1000 {
        let temporary = path.with_file_name(format!(".{name}.{}.{nonce}.tmp", std::process::id()));
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt as _;
            options.mode(0o600);
        }
        match options.open(&temporary) {
            Ok(file) => {
                return finish_atomic(&mut AtomicFile {
                    path,
                    temporary,
                    file: Some(file),
                    body,
                })
                .map_err(failed);
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(failed(error)),
        }
    }
    Err(KerykeionError::InvalidConfiguration(format!(
        "cannot write {}: no temporary name available",
        path.display()
    )))
}

#[cfg(test)]
mod tests {
    use super::{AtomicProfile, finish_atomic};

    /// Scalar IO trace makes stage and cleanup order independent of the filesystem.
    struct Trace {
        calls: Vec<&'static str>,
        failure: Option<&'static str>,
    }

    impl AtomicProfile for Trace {
        type Error = &'static str;
        fn write_sync_close(&mut self) -> Result<(), Self::Error> {
            self.step("write_sync_close")
        }
        fn protect(&mut self) -> Result<(), Self::Error> {
            self.step("protect")
        }
        fn replace(&mut self) -> Result<(), Self::Error> {
            self.step("replace")
        }
        fn fail(&mut self, error: Self::Error) -> Self::Error {
            self.calls.push("cleanup");
            error
        }
    }

    impl Trace {
        /// Record before failure so attempted operations remain observable.
        fn step(&mut self, name: &'static str) -> Result<(), &'static str> {
            self.calls.push(name);
            if self.failure == Some(name) {
                Err(name)
            } else {
                Ok(())
            }
        }
    }

    #[test]
    fn atomic_profile_order_and_failure_cleanup() {
        for (failure, expected) in [
            (None, vec!["write_sync_close", "protect", "replace"]),
            (
                Some("write_sync_close"),
                vec!["write_sync_close", "cleanup"],
            ),
            (
                Some("protect"),
                vec!["write_sync_close", "protect", "cleanup"],
            ),
            (
                Some("replace"),
                vec!["write_sync_close", "protect", "replace", "cleanup"],
            ),
        ] {
            let mut io = Trace {
                calls: vec![],
                failure,
            };
            assert_eq!(finish_atomic(&mut io), failure.map_or(Ok(()), Err));
            assert_eq!(io.calls, expected);
        }
    }
}
