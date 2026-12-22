//! External data setup with an injectable transport.
//!
//! The files are separate from the LibEphemeris resources used in Kerykeion.
//! Downloading data cannot enable another engine. The external files are
//! created by Astrodienst AG and distributed under AGPL-3.0, so they must be
//! fetched deliberately after the caller accepts the licence terms. That
//! policy is preserved here: [`LICENSE_WARNING`] carries the source notice
//! verbatim, [`SetupOptions`] defaults to requiring an explicit opt-in, and
//! the asteroid/TNO files are never auto-downloaded (manual mirror only).
//!
//! # Architecture adaptation
//!
//! The source performs network I/O with `urllib` (30 s timeout) and filesystem
//! I/O with `pathlib`/`shutil` directly inside the download loop. This port
//! splits the same behaviour into typed workflow and injectable IO layers:
//!
//! - pure manifest data ([`GITHUB_BASE`], [`MAIN_FILES`], [`ASTEROID_FILES`],
//!   [`asteroid_instructions`], [`LICENSE_WARNING`], [`SetupSummary::render`]);
//! - the [`SetupIo`] trait (directory creation, non-empty-file probe, atomic
//!   write and fetch), with [`NativeSetupIo`] for filesystem and bounded HTTP IO;
//! - [`download_swisseph_data`], which runs the source transcript
//!   (stdout lines, skip/download/fail bookkeeping, `.part` atomic-rename
//!   semantics) against any [`SetupIo`] implementation.
//!
//! The transcript lines (order, wording, spacing) reproduce the source
//! `print` calls exactly, including the `downloading: ... ... ` prefix that
//! the source emits with `end=""` before the outcome suffix. Path rendering
//! uses [`SetupReport`] display strings; the source prints `str(dest)`.
//!
//! # Units, domain and errors
//!
//! - Sizes print as kilobytes with `{size_kb:.0f}` semantics (see
//!   [`format_kilobytes`]); the only other unit is the byte count carried by
//!   the transport.
//! - The default target is `~/.kerykeion/sweph` ([`default_target_dir`]); the
//!   source builds it from `kerykeion.settings.config_constants`, never from
//!   the backend package, so importing this module cannot trigger backend
//!   detection — the same holds here (no adapter dependency; core only).
//! - Admitted transfer failures land in [`SetupReport::failed`]. Checked
//!   metadata, output and cleanup failures propagate instead of claiming success.
//!   The CLI entry point
//!   ([`main`]) only aborts on a declined licence prompt (`exit 1` on
//!   EOF/interrupt, `exit 0` on decline), modelled by [`confirm_license`].
//!
//! # Limitations
//!
//! - [`NativeSetupIo`] uses a 30 s HTTP timeout ([`FETCH_TIMEOUT_SECS`]); callers
//!   can also supply an independent typed [`SetupIo`] service.
//! - `asteroids` in the report is always empty on the download side, exactly
//!   as documented in the source: asteroid files are only *detected*, never
//!   fetched.
//! - The `single-quote`/`print` transcript is byte-exact for ASCII paths;
//!   non-UTF-8 paths fall back to lossy display (documented adaptation).
//!
//! # Example
//!
//! ```
//! use kerykeion_core::backend::data_setup::{SetupIo, download_swisseph_data};
//! use std::collections::HashMap;
//! use std::path::{Path, PathBuf};
//!
//! struct MemoryIo {
//!     files: HashMap<PathBuf, Vec<u8>>,
//!     log: Vec<String>,
//! }
//! impl SetupIo for MemoryIo {
//!     fn create_dir_all(&mut self, _d: &Path) -> Result<(), String> { Ok(()) }
//!     fn file_nonempty(&self, p: &Path) -> bool {
//!         self.files.get(p).is_some_and(|b| !b.is_empty())
//!     }
//!     fn write_atomic(&mut self, dest: &Path, data: &[u8]) -> Result<(), String> {
//!         self.files.insert(dest.to_path_buf(), data.to_vec());
//!         Ok(())
//!     }
//!     fn fetch(&self, url: &str) -> Result<Vec<u8>, String> {
//!         Ok(format!("bytes-of-{url}").into_bytes())
//!     }
//!     fn emit(&mut self, line: &str) { self.log.push(line.to_string()); }
//! }
//!
//! let mut io = MemoryIo { files: HashMap::new(), log: Vec::new() };
//! let report = download_swisseph_data(Path::new("/data"), false, &mut io)
//!     .expect("in-memory I/O never fails");
//! assert_eq!(report.main.len(), 4);
//! assert!(report.failed.is_empty());
//! ```

use std::path::{Path, PathBuf};

/// Shared default-directory selection over current raw or checked native paths.
pub mod default_path;

mod native_io;
pub use native_io::NativeSetupIo;
mod installer;
pub mod workflow;

// ---------------------------------------------------------------------------
// Manifest constants (verbatim source data)
// ---------------------------------------------------------------------------

/// Base URL of the publisher's mirror (Astrodienst AG).
pub const GITHUB_BASE: &str = "https://raw.githubusercontent.com/aloistr/swisseph/master/ephe";

/// Main ephemeris files fetched from [`GITHUB_BASE`].
///
/// Report order follows this manifest.
pub const MAIN_FILES: [&str; 4] = ["seas_18.se1", "semo_18.se1", "sepl_18.se1", "sefstars.txt"];

/// TNO/dwarf-planet files as `(subdirectory, file name)` pairs.
///
/// These files require manual installation from the mirror.
/// they are detected on disk and reported via [`SetupReport::existing`].
pub const ASTEROID_FILES: [(&str, &str); 7] = [
    ("ast136", "s136108s.se1"), // Haumea (136108)
    ("ast136", "s136199s.se1"), // Eris (136199)
    ("ast136", "s136472s.se1"), // Makemake (136472)
    ("ast28", "se28978s.se1"),  // Ixion (28978)
    ("ast50", "se50000s.se1"),  // Quaoar (50000)
    ("ast90", "se90377s.se1"),  // Sedna (90377)
    ("ast90", "se90482s.se1"),  // Orcus (90482)
];

/// Manual-mirror location for the asteroid files.
pub const ASTEROID_DROPBOX_URL: &str = "https://www.dropbox.com/scl/fo/y3naz62gy6f6qfrhquu7u/h\
     ?rlkey=ejltdhb262zglm7eo6yfj2940&dl=0";

/// Default network timeout (seconds) used by the source `urlopen` call.
///
/// [`NativeSetupIo`] applies this bound to its HTTP client. Independent IO
/// providers should retain the same timeout unless explicitly configured.
pub const FETCH_TIMEOUT_SECS: u64 = 30;

/// Licence notice printed before any download (verbatim source text).
///
/// Preserve the publisher's warning before requesting confirmation. The
/// data files are AGPL-3.0 (Astrodienst AG); the notice applies to those
/// files, not to Kerykeion itself.
pub const LICENSE_WARNING: &str = "╔══════════════════════════════════════════════════════════════════════╗\n\
     ║                 Swiss Ephemeris — License Notice                    ║\n\
     ╠══════════════════════════════════════════════════════════════════════╣\n\
     ║                                                                     ║\n\
     ║  The Swiss Ephemeris data files are created and maintained by        ║\n\
     ║  Astrodienst AG (Zurich, Switzerland) and are distributed under     ║\n\
     ║  the AGPL-3.0 license.                                              ║\n\
     ║                                                                     ║\n\
     ║  By downloading these files, you accept the terms of the AGPL-3.0   ║\n\
     ║  license for the Swiss Ephemeris data.                              ║\n\
     ║                                                                     ║\n\
     ║  More info: https://www.astro.com/swisseph                          ║\n\
     ║  License:   https://www.gnu.org/licenses/agpl-3.0.html              ║\n\
     ║                                                                     ║\n\
     ║  NOTE: Kerykeion itself does not require these files.               ║\n\
     ║  The default backend (libephemeris) works without them.             ║\n\
     ║                                                                     ║\n\
     ╚══════════════════════════════════════════════════════════════════════╝\n";

/// `argparse` program name of the source setup CLI.
///
/// The source sets `prog` explicitly because `python -m` would otherwise
/// derive it from `__main__.py`.
pub const SETUP_PROG: &str = "python -m kerykeion.swisseph_setup";

/// Environment variable selecting the downloaded-data directory.
///
/// Retained for compatibility with the explicitly invoked setup utility.
pub const EPHE_PATH_ENV: &str = "KERYKEION_EPHE_PATH";

/// Environment variable forcing the ephemeris backend (`KERYKEION_BACKEND`).
///
/// The setup summary names this variable in its `export` hint.
pub const BACKEND_ENV: &str = "KERYKEION_BACKEND";

// ---------------------------------------------------------------------------
// Pure helpers
// ---------------------------------------------------------------------------

/// Default download target: `~/.kerykeion/sweph`.
///
/// Source: `DEFAULT_SWEPH_DOWNLOAD_DIR` (`os.path.join(os.path.expanduser("~"),
/// ".kerykeion", "sweph")`). This compatibility projection returns `None`
/// only when the checked host service fails. Use [`default_target_dir_checked`]
/// to retain that original error. Empty HOME means root; a missing passwd record
/// preserves the original tilde rather than inventing a home directory.
pub fn default_target_dir() -> Option<PathBuf> {
    default_target_dir_checked().ok()
}

/// Resolve the default directory with explicit native account-service errors.
/// The shared application policy preserves POSIX bare-tilde expansion, relative
/// home values, original filesystem bytes and lexical path spelling. No path
/// existence check, data read, environment mutation or Python dependency runs.
///
/// # Errors
/// Returns the original checked host account error when absent HOME requires a
/// failed lookup; unsupported host targets fail explicitly.
pub fn default_target_dir_checked() -> Result<PathBuf, crate::platform::home::HomeError> {
    default_path::native()
}

/// Download URL of a main ephemeris file.
///
/// Rust-side decomposition of the inline pin expression
/// `f"{_GITHUB_BASE}/{name}"` in `download_swisseph_data` (no standalone
/// pin symbol): splitting it out keeps the transcript loop testable without
/// network access. Behaviour is identical string concatenation.
pub fn main_file_url(name: &str) -> String {
    format!("{GITHUB_BASE}/{name}")
}

/// Destination path of a main ephemeris file under `target`.
///
/// Rust-side decomposition of the inline pin expression `target / name`
/// (no standalone pin symbol); see [`main_file_url`].
pub fn main_file_dest(target: &Path, name: &str) -> PathBuf {
    target.join(name)
}

/// Destination path of an asteroid file under `target`.
///
/// Rust-side decomposition of the inline pin expression
/// `target / subdir / name` in the asteroid-detection loop (no standalone
/// pin symbol); see [`main_file_url`].
pub fn asteroid_file_dest(target: &Path, subdir: &str, name: &str) -> PathBuf {
    target.join(subdir).join(name)
}

/// Manual-download instructions for the missing asteroid files.
///
/// Rendered with the Dropbox URL and the target directory. The utility prints
/// this block only when at least one asteroid file is missing (and asteroids
/// were not skipped).
pub fn asteroid_instructions(target: &Path) -> String {
    let target = display_path(target);
    format!(
        "  TNO/dwarf planet ephemeris files (Eris, Sedna, Haumea, etc.) are not\n\
         \u{20} available from GitHub. To enable full TNO support with swisseph:\n\
         \n\
         \u{20} 1. Download asteroid files from the official Astrodienst Dropbox:\n\
         \u{20}    {ASTEROID_DROPBOX_URL}\n\
         \u{20}    (look in the 'long_ast' folder)\n\
         \n\
         \u{20} 2. Place them in subdirectories under your data path:\n\
         \u{20}    {target}/ast136/s136108s.se1   (Haumea)\n\
         \u{20}    {target}/ast136/s136199s.se1   (Eris)\n\
         \u{20}    {target}/ast136/s136472s.se1   (Makemake)\n\
         \u{20}    {target}/ast28/se28978s.se1    (Ixion)\n\
         \u{20}    {target}/ast50/se50000s.se1    (Quaoar)\n\
         \u{20}    {target}/ast90/se90377s.se1    (Sedna)\n\
         \u{20}    {target}/ast90/se90482s.se1    (Orcus)\n\
         \n\
         \u{20} Without these files, planets and fixed stars work normally;\n\
         \u{20} only TNO/dwarf planet calculations are unavailable."
    )
}

/// Human-readable size for the download transcript: `OK ({size_kb:.0f} KB)`.
///
/// Mirrors the source `f"{size_kb:.0f}"`: Python formats the decimal value
/// with round-half-even on its decimal representation. Rust `{:.0}` rounds
/// half-to-even on the binary value; the two agree except for exact
/// binary-vs-decimal halfway cases, which byte sizes (`n / 1024`) essentially
/// never hit at whole-kilobyte granularity. Documented here rather than
/// hidden in a shared helper because the transcript is user-visible text.
pub fn format_kilobytes(size_bytes: u64) -> String {
    format!("{:.0}", (size_bytes as f64) / 1024.0)
}

/// Whether a licence-prompt answer accepts the AGPL-3.0 terms.
///
/// Accept `y` or `yes` after trimming and lowercasing. An empty or whitespace-only
/// reply declines (`false`). Trimming uses the shared Python whitespace
/// primitive; internal whitespace remains part of the answer. The existing
/// lowercase operation is retained, without case folding or normalization.
/// EOF/interrupt never reaches this function:
/// the caller models it as [`decide_license`] with `answer = None`
/// ([`LicenseDecision::Aborted`]).
pub fn confirm_license(answer: &str) -> bool {
    matches!(
        answer
            .trim_matches(char::is_whitespace)
            .to_lowercase()
            .as_str(),
        "y" | "yes"
    )
}

/// Download outcome, mirroring the source `result` dict.
///
/// Keys match the source exactly: `main` holds files downloaded by this
/// call, `asteroids` is always empty (asteroid files are detected, never
/// fetched), `existing` holds files already on disk (main and asteroid
/// alike), `failed` holds main files that could not be downloaded.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SetupReport {
    /// Main files downloaded by this call (display paths).
    pub main: Vec<String>,
    /// Always empty: asteroid files are never auto-downloaded.
    pub asteroids: Vec<String>,
    /// Files already present (main and asteroid display paths alike).
    pub existing: Vec<String>,
    /// Main file names that could not be downloaded.
    pub failed: Vec<String>,
}

impl SetupReport {
    /// Number of files downloaded by this call.
    ///
    /// The source counts only `result["main"]` (`result["asteroids"]` is
    /// never populated with downloads).
    pub fn downloaded_count(&self) -> usize {
        self.main.len()
    }
}

// ---------------------------------------------------------------------------
// Injectable I/O
// ---------------------------------------------------------------------------

/// Failure admitted by a checked standalone setup service.
///
/// Transfer failures can be recorded per file; service failures (metadata,
/// console or cleanup) must escape the shared graph without fake success.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SetupFailure {
    /// An HTTP or output-file transfer failed inside the handled attempt.
    Download(String),
    /// A required service failed and the run cannot truthfully continue.
    Service(String),
}

impl std::fmt::Display for SetupFailure {
    fn fmt(&self, output: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Download(message) | Self::Service(message) => output.write_str(message),
        }
    }
}

impl std::error::Error for SetupFailure {}

/// Filesystem + network surface needed by the setup transcript.
///
/// Splitting I/O behind this trait keeps the transcript testable without
/// network access and lets the CLI layer enforce the bounded timeout
/// ([`FETCH_TIMEOUT_SECS`]). Atomicity contract mirrors the source: bytes
/// must reach `dest` via a temporary `.part` file renamed into place only
/// on success, so an interrupted download never leaves a truncated file.
pub trait SetupIo {
    /// Create `dir` and parents if missing (`mkdir(parents=True,
    /// exist_ok=True)`).
    fn create_dir_all(&mut self, dir: &Path) -> Result<(), String>;
    /// Whether `path` exists and is non-empty (the source skip condition).
    fn file_nonempty(&self, path: &Path) -> bool;
    /// Atomically store `data` at `dest` (via `.part` + rename).
    fn write_atomic(&mut self, dest: &Path, data: &[u8]) -> Result<(), String>;
    /// Fetch `url` bytes (caller enforces [`FETCH_TIMEOUT_SECS`]).
    fn fetch(&self, url: &str) -> Result<Vec<u8>, String>;
    /// Emit one transcript line (the source `print` calls, in order).
    fn emit(&mut self, line: &str);

    /// Probe metadata without interpreting an IO failure as absence. Legacy
    /// implementations retain their existing boolean service by default.
    fn file_nonempty_checked(&self, path: &Path) -> Result<bool, SetupFailure> {
        Ok(self.file_nonempty(path))
    }
    /// Fetch bytes with the explicit per-file error category. Legacy fetch
    /// failures remain reportable download failures.
    fn fetch_checked(&self, url: &str) -> Result<Vec<u8>, SetupFailure> {
        self.fetch(url).map_err(SetupFailure::Download)
    }
    /// Store transferred bytes, preserving legacy reportable write failures.
    fn write_atomic_checked(&mut self, dest: &Path, data: &[u8]) -> Result<(), SetupFailure> {
        self.write_atomic(dest, data)
            .map_err(SetupFailure::Download)
    }
    /// Transfer one URL into its atomic destination and return the byte count.
    /// The default retains existing buffered fetch/write implementers. Production
    /// adapters may instead open the response, stream into its `.part` sibling,
    /// close output then response, and rename only on success. This stage emits
    /// no transcript and performs no final destination metadata observation.
    ///
    /// # Errors
    /// Fetch/write failures retain their checked categories; a streaming adapter
    /// must return read/write/rename failures before the shared failure notice
    /// and cleanup stage runs. No partial transfer is successful.
    fn transfer_checked(&mut self, url: &str, dest: &Path) -> Result<usize, SetupFailure> {
        let bytes = self.fetch_checked(url)?;
        self.write_atomic_checked(dest, &bytes)?;
        Ok(bytes.len())
    }
    /// Emit one complete line and expose output errors on checked transports.
    /// The legacy infallible callback remains the default implementation.
    fn emit_checked(&mut self, line: &str) -> Result<(), SetupFailure> {
        self.emit(line);
        Ok(())
    }
    /// Emit and flush a prefix without a newline when the transport supports it.
    /// Legacy transcript collectors keep their previous line callback behavior.
    fn emit_progress_checked(&mut self, text: &str) -> Result<(), SetupFailure> {
        self.emit_checked(text)
    }
    /// Observe the completed output's byte length. Legacy buffered services use
    /// the transferred length; filesystem services can expose checked metadata.
    fn downloaded_size(&self, _dest: &Path, transferred: usize) -> Result<u64, SetupFailure> {
        Ok(transferred as u64)
    }
    /// Clean a failed transfer after its failure notice. Legacy atomic writers
    /// already own cleanup, so the default has no additional side effects.
    fn cleanup_failed(&mut self, _dest: &Path) -> Result<(), SetupFailure> {
        Ok(())
    }
}

/// Display rendering of a path for the transcript and report.
///
/// The source prints `str(dest)`; non-UTF-8 paths use a lossy conversion
/// (documented adaptation — the source never faces this on its `str`
/// paths, but Rust paths are not guaranteed UTF-8).
fn display_path(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// Download the external data files to `target`.
///
/// Port of `download_swisseph_data(target, *, skip_asteroids=False)`. The
/// transcript (line order, wording, spacing) and the [`SetupReport`]
/// bookkeeping reproduce the source exactly:
///
/// - `target` is created (`mkdir(parents=True, exist_ok=True)`); unlike the
///   source, a creation failure is returned as `Err` (the source would raise
///   the raw `OSError`; Rust has no exceptions, so the failure is typed).
/// - each main file is skipped when already present and non-empty, else
///   fetched and stored atomically; fetch/write failures land in
///   [`SetupReport::failed`] with a `FAILED ({exc})` transcript line.
/// - asteroid files are only detected; missing ones print
///   [`asteroid_instructions`] (unless `skip_asteroids`, which prints the
///   `--skip-asteroids` line and returns early, exactly like the source).
pub fn download_swisseph_data(
    target: &Path,
    skip_asteroids: bool,
    io: &mut impl SetupIo,
) -> Result<SetupReport, String> {
    installer::download(target, skip_asteroids, io)
}

// ---------------------------------------------------------------------------
// CLI entry point
// ---------------------------------------------------------------------------

/// Options of the setup CLI, mirroring the source `argparse` arguments.
///
/// `--target` defaults to [`default_target_dir`]; `--yes`/`-y` skips the
/// licence confirmation (CI/scripts); `--skip-asteroids` skips the TNO
/// detection block. Help texts reproduce the source descriptions verbatim.
#[derive(Debug, Clone)]
pub struct SetupOptions {
    /// Target directory (`--target`).
    pub target: PathBuf,
    /// Skip the licence confirmation (`--yes`/`-y`).
    pub assume_yes: bool,
    /// Skip the TNO/asteroid block (`--skip-asteroids`).
    pub skip_asteroids: bool,
}

impl SetupOptions {
    /// Help text of the `--target` flag (source wording, target filled in).
    pub fn target_help(default: &Path) -> String {
        format!("Target directory (default: {})", display_path(default))
    }

    /// Help text of the `--yes`/`-y` flag (source wording).
    pub const fn yes_help() -> &'static str {
        "Skip license confirmation (for CI/scripts)"
    }

    /// Help text of the `--skip-asteroids` flag (source wording).
    pub const fn skip_asteroids_help() -> &'static str {
        "Skip TNO/asteroid ephemeris files"
    }

    /// One-line description of the command (source wording).
    pub const fn description() -> &'static str {
        "Download Swiss Ephemeris data files for the swisseph backend."
    }
}

/// Outcome of [`main`]: the report plus whether the default location applies.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetupSummary {
    /// Files downloaded by this call.
    pub downloaded: usize,
    /// Files already present.
    pub existing: usize,
    /// Files that failed.
    pub failed: usize,
    /// Whether `target` equals the default download directory.
    pub is_default_target: bool,
    /// Target directory (display string).
    pub target: String,
}

impl SetupSummary {
    /// Render the closing summary block (source `main` wording, order and
    /// spacing reproduced: separator, counts, location, `export` hints).
    pub fn render(&self) -> String {
        installer::render(self)
    }

    /// Emit the existing summary graph through a fallible line service.
    ///
    /// Lines retain their source order and contain no newline terminator. The
    /// first writer error stops emission; no alternate summary is recomputed.
    pub fn write_lines<E>(&self, line: impl FnMut(&str) -> Result<(), E>) -> Result<(), E> {
        installer::write_lines(self, line)
    }
}

/// Licence-prompt outcome for the CLI entry point.
///
/// The source calls `input()` and exits `1` on EOF/interrupt, `0` on
/// decline; this enum models the three outcomes so binaries map them to
/// process exit codes without reimplementing the transcript.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LicenseDecision {
    /// Proceed with the download (`--yes` or an affirmative answer).
    Proceed,
    /// Abort with exit code 1 (EOF/interrupt while prompting).
    Aborted,
    /// Cancel with exit code 0 (licence declined).
    Cancelled,
}

/// Resolve the licence decision from the flag and an optional prompt answer.
///
/// `Some(answer)` is the stripped user reply; `None` models EOF/interrupt.
pub fn decide_license(assume_yes: bool, answer: Option<&str>) -> LicenseDecision {
    if assume_yes {
        return LicenseDecision::Proceed;
    }
    match answer {
        None => LicenseDecision::Aborted,
        Some(reply) if confirm_license(reply) => LicenseDecision::Proceed,
        Some(_) => LicenseDecision::Cancelled,
    }
}

/// CLI entry point: licence confirmation plus download.
///
/// Prints
/// [`LICENSE_WARNING`], resolves the licence via [`decide_license`], runs
/// [`download_swisseph_data`], and returns the [`SetupSummary`]. The caller
/// owns process exit codes: [`LicenseDecision::Aborted`] → 1,
/// [`LicenseDecision::Cancelled`] → 0 (both print the source message first).
pub fn main(
    options: &SetupOptions,
    license_answer: Option<&str>,
    io: &mut impl SetupIo,
) -> Result<Result<SetupSummary, LicenseDecision>, String> {
    installer::main(options, license_answer, io)
}

/// Run the same entry graph with a live fallible licence-answer service.
///
/// The service is called only after the notice and only without `assume_yes`.
/// `None` models EOF/interrupt; other service failures propagate. Existing
/// [`main`] callers can continue supplying an already captured answer.
pub fn main_with_prompt<I: SetupIo>(
    options: &SetupOptions,
    io: &mut I,
    prompt: impl FnMut(&mut I) -> Result<Option<String>, SetupFailure>,
) -> Result<Result<SetupSummary, LicenseDecision>, String> {
    installer::main_with_prompt(options, io, prompt)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    struct MemoryIo {
        files: HashMap<PathBuf, Vec<u8>>,
        fail_urls: Vec<String>,
        fail_writes: bool,
        fail_mkdir: bool,
        log: Vec<String>,
    }

    impl MemoryIo {
        fn new() -> Self {
            MemoryIo {
                files: HashMap::new(),
                fail_urls: Vec::new(),
                fail_writes: false,
                fail_mkdir: false,
                log: Vec::new(),
            }
        }

        fn transcript(&self) -> String {
            self.log.join("\n")
        }
    }

    impl SetupIo for MemoryIo {
        fn create_dir_all(&mut self, _dir: &Path) -> Result<(), String> {
            if self.fail_mkdir {
                return Err("permission denied".to_string());
            }
            Ok(())
        }

        fn file_nonempty(&self, path: &Path) -> bool {
            self.files.get(path).is_some_and(|bytes| !bytes.is_empty())
        }

        fn write_atomic(&mut self, dest: &Path, data: &[u8]) -> Result<(), String> {
            if self.fail_writes {
                return Err("disk full".to_string());
            }
            self.files.insert(dest.to_path_buf(), data.to_vec());
            Ok(())
        }

        fn fetch(&self, url: &str) -> Result<Vec<u8>, String> {
            if self.fail_urls.iter().any(|prefix| url.starts_with(prefix)) {
                return Err("connection refused".to_string());
            }
            Ok(vec![7u8; 2048])
        }

        fn emit(&mut self, line: &str) {
            self.log.push(line.to_string());
        }
    }

    fn target() -> PathBuf {
        PathBuf::from("/data")
    }

    #[test]
    fn manifest_lists_four_main_files_in_source_order() {
        assert_eq!(
            MAIN_FILES,
            ["seas_18.se1", "semo_18.se1", "sepl_18.se1", "sefstars.txt"]
        );
        assert_eq!(
            GITHUB_BASE,
            "https://raw.githubusercontent.com/aloistr/swisseph/master/ephe"
        );
        assert_eq!(
            main_file_url("seas_18.se1"),
            "https://raw.githubusercontent.com/aloistr/swisseph/master/ephe/seas_18.se1"
        );
        assert_eq!(
            main_file_dest(Path::new("/t"), "seas_18.se1"),
            Path::new("/t/seas_18.se1")
        );
    }

    #[test]
    fn asteroid_table_holds_seven_manual_mirror_entries() {
        assert_eq!(ASTEROID_FILES.len(), 7);
        assert_eq!(ASTEROID_FILES[0], ("ast136", "s136108s.se1"));
        assert_eq!(ASTEROID_FILES[6], ("ast90", "se90482s.se1"));
        assert_eq!(
            asteroid_file_dest(Path::new("/t"), "ast136", "s136108s.se1"),
            Path::new("/t/ast136/s136108s.se1")
        );
        assert!(ASTEROID_DROPBOX_URL.contains("dropbox.com"));
    }

    #[test]
    fn license_warning_matches_source_shape() {
        // Pinned verbatim: 18 box lines, trailing newline, 70-rule divider.
        assert_eq!(LICENSE_WARNING.lines().count(), 18);
        assert!(LICENSE_WARNING.ends_with("╝\n"));
        let divider = LICENSE_WARNING.lines().nth(2).expect("divider");
        assert_eq!(divider.chars().filter(|&c| c == '═').count(), 70);
        assert!(LICENSE_WARNING.contains("AGPL-3.0"));
    }

    #[test]
    fn fresh_download_fetches_four_files_then_prints_asteroid_help() {
        let mut io = MemoryIo::new();
        let report = download_swisseph_data(&target(), false, &mut io).expect("setup runs");
        assert_eq!(report.main.len(), 4);
        assert!(report.asteroids.is_empty());
        assert!(report.existing.is_empty());
        assert!(report.failed.is_empty());

        let text = io.transcript();
        assert!(text.contains("\nTarget directory: /data\n"));
        assert!(text.contains("Main ephemeris files (from GitHub):"));
        assert_eq!(text.matches("  downloading:   ").count(), 4);
        // 2048 bytes print as whole kilobytes.
        assert_eq!(text.matches("OK (2 KB)").count(), 4);
        assert!(text.contains("\nTNO/dwarf planet ephemeris files:"));
        assert!(text.contains("To enable full TNO support with swisseph:"));
        assert!(text.contains("/data/ast136/s136108s.se1   (Haumea)"));
        for (subdir, name) in ASTEROID_FILES {
            assert!(
                text.contains(&format!("/data/{subdir}/{name}")),
                "instructions miss {subdir}/{name}"
            );
        }
        assert!(text.contains(ASTEROID_DROPBOX_URL));
    }

    #[test]
    fn existing_files_skip_and_asteroids_detect() {
        let mut io = MemoryIo::new();
        io.files
            .insert(PathBuf::from("/data/seas_18.se1"), vec![1u8; 8]);
        io.files
            .insert(PathBuf::from("/data/ast90/se90377s.se1"), vec![1u8; 8]);
        let report = download_swisseph_data(&target(), false, &mut io).expect("setup runs");
        assert_eq!(report.main.len(), 3);
        assert_eq!(report.existing.len(), 2);

        let text = io.transcript();
        assert!(text.contains("  skip (exists): seas_18.se1"));
        assert!(text.contains("  found:         ast90/se90377s.se1"));
        // One asteroid present: the manual-mirror help still prints.
        assert!(text.contains("To enable full TNO support with swisseph:"));
    }

    #[test]
    fn complete_asteroid_set_suppresses_mirror_help() {
        let mut io = MemoryIo::new();
        for (subdir, name) in ASTEROID_FILES {
            io.files
                .insert(asteroid_file_dest(&target(), subdir, name), vec![1u8; 8]);
        }
        download_swisseph_data(&target(), false, &mut io).expect("setup runs");
        assert!(!io.transcript().contains("To enable full TNO support"));
    }

    #[test]
    fn skip_asteroids_returns_early_with_verbatim_line() {
        let mut io = MemoryIo::new();
        let report = download_swisseph_data(&target(), true, &mut io).expect("setup runs");
        assert_eq!(report.main.len(), 4);
        let text = io.transcript();
        assert!(text.contains("\nAsteroid files: skipped (--skip-asteroids)"));
        assert!(!text.contains("TNO/dwarf planet"));
    }

    #[test]
    fn failures_land_in_failed_with_verbatim_line() {
        let mut io = MemoryIo::new();
        io.fail_urls.push(GITHUB_BASE.to_string());
        let report = download_swisseph_data(&target(), true, &mut io).expect("setup runs");
        assert!(report.main.is_empty());
        assert_eq!(report.failed.len(), 4);
        assert_eq!(
            io.transcript()
                .matches("FAILED (connection refused)")
                .count(),
            4
        );
    }

    #[test]
    fn write_failures_report_like_fetch_failures() {
        let mut io = MemoryIo::new();
        io.fail_writes = true;
        let report = download_swisseph_data(&target(), true, &mut io).expect("setup runs");
        assert_eq!(report.failed, MAIN_FILES);
        assert_eq!(io.transcript().matches("FAILED (disk full)").count(), 4);
    }

    #[test]
    fn mkdir_failure_is_a_typed_error() {
        let mut io = MemoryIo::new();
        io.fail_mkdir = true;
        let err = download_swisseph_data(&target(), false, &mut io).expect_err("mkdir fails");
        assert_eq!(err, "permission denied");
    }

    #[test]
    fn license_answers_follow_yes_or_y_only() {
        assert!(confirm_license("y"));
        assert!(confirm_license("YES"));
        assert!(confirm_license("  Yes  "));
        assert!(!confirm_license(""));
        assert!(!confirm_license("no"));
        assert!(!confirm_license("yeah"));
        assert_eq!(decide_license(true, None), LicenseDecision::Proceed);
        assert_eq!(decide_license(false, None), LicenseDecision::Aborted);
        assert_eq!(decide_license(false, Some("n")), LicenseDecision::Cancelled);
        assert_eq!(decide_license(false, Some("y")), LicenseDecision::Proceed);
        for answer in ["\tYES\r", " y\n", "\u{2003}yes\u{85}"] {
            assert!(confirm_license(answer));
            assert_eq!(
                decide_license(false, Some(answer)),
                LicenseDecision::Proceed
            );
        }
        for answer in [
            "ye\u{1c}s",
            "\u{1c}YES\u{1d}",
            "\u{200b}yes\u{200b}",
            "ye\u{17f}",
            "\u{ff39}\u{ff25}\u{ff33}",
        ] {
            assert!(!confirm_license(answer));
            assert_eq!(
                decide_license(false, Some(answer)),
                LicenseDecision::Cancelled
            );
        }
    }

    #[test]
    fn kilobyte_formatting_matches_source_template() {
        assert_eq!(format_kilobytes(0), "0");
        assert_eq!(format_kilobytes(2048), "2");
        assert_eq!(format_kilobytes(1536), "2");
        assert_eq!(format_kilobytes(1_048_576), "1024");
    }

    #[test]
    fn summary_renders_source_counts_and_export_hints() {
        let summary = SetupSummary {
            downloaded: 4,
            existing: 1,
            failed: 0,
            is_default_target: false,
            target: "/custom".to_string(),
        };
        let text = summary.render();
        assert!(text.contains("Downloaded:     4 files"));
        assert!(text.contains("Found existing: 1 files"));
        assert!(!text.contains("Failed:"));
        assert!(text.contains("Location:       /custom"));
        assert!(text.contains("export KERYKEION_BACKEND=swisseph"));
        assert!(text.contains("export KERYKEION_EPHE_PATH=/custom"));
        assert!(!text.contains("auto-detected"));

        let failed = SetupSummary {
            downloaded: 0,
            existing: 0,
            failed: 2,
            is_default_target: true,
            target: "/home/u/.kerykeion/sweph".to_string(),
        };
        let failed_text = failed.render();
        assert!(failed_text.contains("Failed:         2 files"));
        assert!(failed_text.contains("auto-detected (default location)"));
    }

    #[test]
    fn entry_point_prints_warning_and_honours_decline() {
        let options = SetupOptions {
            target: target(),
            assume_yes: false,
            skip_asteroids: true,
        };
        let mut io = MemoryIo::new();
        let outcome = main(&options, Some("no"), &mut io).expect("entry runs");
        assert_eq!(outcome, Err(LicenseDecision::Cancelled));
        assert!(io.transcript().contains("Swiss Ephemeris — License Notice"));
        assert!(io.transcript().contains("Download cancelled."));
        assert!(io.files.is_empty());
    }

    #[test]
    fn entry_point_aborts_without_answer() {
        let options = SetupOptions {
            target: target(),
            assume_yes: false,
            skip_asteroids: true,
        };
        let mut io = MemoryIo::new();
        let outcome = main(&options, None, &mut io).expect("entry runs");
        assert_eq!(outcome, Err(LicenseDecision::Aborted));
        assert!(io.transcript().contains("\nAborted."));
    }

    #[test]
    fn entry_point_downloads_with_assume_yes() {
        for (assume_yes, answer) in [(true, None), (false, Some("\u{2003}YeS\t"))] {
            let options = SetupOptions {
                target: target(),
                assume_yes,
                skip_asteroids: true,
            };
            let mut io = MemoryIo::new();
            let outcome = main(&options, answer, &mut io).expect("entry runs");
            let summary = outcome.expect("download proceeds");
            assert_eq!(summary.downloaded, 4);
            assert!(!summary.is_default_target);
        }
    }
}

/// Parsed setup invocation, without invoking a process parser or filesystem IO.
#[derive(Debug)]
pub enum SetupInvocation {
    /// Show public option descriptions without prompting or downloading.
    Help,
    /// Run the shared license/download workflow.
    Run(SetupOptions),
}

/// Read the three setup options from full process argv. Unknown options or
/// missing values fail clearly; argparse's diagnostic layout is not reproduced.
pub fn parse_setup_arguments(argv: &[String], default: &Path) -> Result<SetupInvocation, String> {
    let mut options = SetupOptions {
        target: default.to_owned(),
        assume_yes: false,
        skip_asteroids: false,
    };
    let mut args = argv.iter().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--help" | "-h" => return Ok(SetupInvocation::Help),
            "--yes" | "-y" => options.assume_yes = true,
            "--skip-asteroids" => options.skip_asteroids = true,
            "--target" => {
                let value = args
                    .next()
                    .filter(|value| !value.starts_with('-') || value.as_str() == "-")
                    .ok_or_else(|| "--target requires a directory".to_owned())?;
                options.target = argument_target(value);
            }
            _ if arg.starts_with("--target=") => options.target = argument_target(&arg[9..]),
            _ => return Err(format!("unknown setup argument: {arg}")),
        }
    }
    Ok(SetupInvocation::Run(options))
}

/// Public setup help text. Content and defaults are shared with the option
/// declarations; terminal parser-specific wrapping is not part of this formatter.
pub fn setup_help(default: &Path) -> String {
    format!(
        "usage: {SETUP_PROG} [--target TARGET] [--yes] [--skip-asteroids]\n\n{}\n\noptions:\n  -h, --help       show this help message and exit\n  --target TARGET {}\n  --yes, -y       {}\n  --skip-asteroids {}\n",
        SetupOptions::description(),
        SetupOptions::target_help(default),
        SetupOptions::yes_help(),
        SetupOptions::skip_asteroids_help()
    )
}

/// Run the existing entry workflow with one captured public default directory.
/// Core/CLI callers may keep using `main_with_prompt` with its native default.
pub fn main_with_default_and_prompt<I: SetupIo>(
    options: &SetupOptions,
    default: &Path,
    io: &mut I,
    prompt: impl FnMut(&mut I) -> Result<Option<String>, SetupFailure>,
) -> Result<Result<SetupSummary, LicenseDecision>, String> {
    installer::main_with_default_and_prompt(options, default, io, prompt)
}

/// Public license input prompt, emitted only after the full notice.
pub const LICENSE_PROMPT: &str = "Do you accept the AGPL-3.0 license terms? [y/N] ";

/// Emit a clear native argument error to the process error stream.
pub fn write_argument_error(message: &str) -> std::io::Result<()> {
    use std::io::Write;
    writeln!(std::io::stderr(), "{SETUP_PROG}: {message}")
}

/// Retain ordinary Path-style lexical form without resolving symlinks or `..`.
fn argument_target(value: &str) -> PathBuf {
    let path: PathBuf = Path::new(value)
        .components()
        .filter(|part| !matches!(part, std::path::Component::CurDir))
        .collect();
    if path.as_os_str().is_empty() {
        PathBuf::from(".")
    } else {
        path
    }
}

#[cfg(test)]
mod argument_tests {
    use super::*;
    #[test]
    fn explicit_setup_options_keep_path_and_flags() {
        let args = [
            "setup",
            "--target",
            "./nested//data/",
            "-y",
            "--skip-asteroids",
        ]
        .map(str::to_owned);
        let SetupInvocation::Run(options) =
            parse_setup_arguments(&args, Path::new("default")).unwrap()
        else {
            panic!("expected run");
        };
        assert_eq!(options.target, PathBuf::from("nested/data"));
        assert!(options.assume_yes);
        assert!(options.skip_asteroids);
        assert!(matches!(
            parse_setup_arguments(&["setup".into(), "--help".into()], Path::new("default"))
                .unwrap(),
            SetupInvocation::Help
        ));
    }
    #[test]
    fn invalid_setup_options_never_enter_download_workflow() {
        for values in [
            vec!["setup", "--target"],
            vec!["setup", "--target", "--yes"],
            vec!["setup", "--unknown"],
        ] {
            assert!(
                parse_setup_arguments(
                    &values.into_iter().map(str::to_owned).collect::<Vec<_>>(),
                    Path::new("default")
                )
                .is_err()
            );
        }
    }
}

/// Dotenv configuration for ephemeris data.
pub mod vendor_dotenv;

/// Ephemeris data path and startup diagnostics.
pub mod vendor_logging;
