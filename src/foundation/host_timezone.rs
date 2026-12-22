//! Host TZif lookup and civil-time policy without an embedded timezone database.
//!
//! Python supplies its live search paths and optional package directory. Native
//! callers use the CPython default order or `PYTHONTZPATH`. TZif parsing includes
//! the 64-bit transition table and POSIX continuation rule; UTC offsets are
//! signed seconds east of Greenwich and civil fields are proleptic Gregorian.

use chrono::{DateTime, Datelike, FixedOffset, NaiveDateTime, Timelike, Utc};
use std::collections::HashMap;
use std::ffi::OsStr;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use tz::TimeZone;
use tz::datetime::FoundDateTimeKind;

use crate::foundation::error::{KerykeionError, Result as ApplicationResult};

/// Generic caller timezone protocols and source-compatible localization policy.
pub mod helpers;

/// CPython's ordered standalone host timezone directories.
pub const DEFAULT_TZPATH: [&str; 4] = [
    "/usr/share/zoneinfo",
    "/usr/lib/zoneinfo",
    "/usr/share/lib/zoneinfo",
    "/etc/zoneinfo",
];

/// A timezone lookup failure, independent of a Python runtime.
#[derive(Debug)]
pub enum HostTimezoneError {
    /// A key is absolute, unnormalized or escapes the configured directory.
    InvalidKey(String),
    /// No regular file is present in any configured directory.
    NotFound(String),
    /// A selected file cannot be read; later paths must not conceal the failure.
    Io {
        /// Original filesystem cause, including its OS error number.
        error: std::io::Error,
        /// Selected path retained for a canonical boundary filename diagnostic.
        path: PathBuf,
    },
    /// TZif parsing failed; bytes remain available for canonical boundary errors.
    InvalidTzif {
        /// Native reader diagnostic; no alternate reader result is adopted.
        message: String,
        /// Exact selected bytes, solely for boundary diagnostic construction.
        bytes: Vec<u8>,
    },
    /// The requested time cannot be resolved by the selected data/rule.
    InvalidData(String),
}

impl fmt::Display for HostTimezoneError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidKey(message) | Self::InvalidData(message) => f.write_str(message),
            Self::NotFound(key) => write!(f, "No time zone found with key {key}"),
            Self::Io { error, .. } => error.fmt(f),
            Self::InvalidTzif { message, .. } => f.write_str(message),
        }
    }
}
impl std::error::Error for HostTimezoneError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { error, .. } => Some(error),
            _ => None,
        }
    }
}

/// Ordered host directories, optional final package fallback and diagnostics.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HostTimezonePaths {
    /// Absolute host directories, searched in order.
    pub directories: Vec<PathBuf>,
    /// Installed `tzdata/zoneinfo` directory, searched only after host paths.
    pub package_fallback: Option<PathBuf>,
    /// Relative environment entries omitted from standalone lookup.
    pub ignored_relative: Vec<PathBuf>,
}

impl HostTimezonePaths {
    /// Build standalone policy from an optional `PYTHONTZPATH` value.
    ///
    /// `None` uses the four default directories; a present empty value searches
    /// none. Platform-separated relative entries are ignored and retained as
    /// diagnostics. No Python package or embedded database is consulted.
    ///
    /// ```
    /// use std::ffi::OsStr;
    /// use kerykeion_core::foundation::host_timezone::HostTimezonePaths;
    /// let defaults = HostTimezonePaths::from_python_tzpath(None);
    /// assert_eq!(defaults.directories.len(), 4);
    /// let empty = HostTimezonePaths::from_python_tzpath(Some(OsStr::new("")));
    /// assert!(empty.directories.is_empty());
    /// ```
    pub fn from_python_tzpath(value: Option<&OsStr>) -> Self {
        match value {
            None => Self {
                directories: DEFAULT_TZPATH.iter().map(PathBuf::from).collect(),
                package_fallback: None,
                ignored_relative: vec![],
            },
            Some(value) => {
                let (directories, ignored_relative) = std::env::split_paths(value)
                    .filter(|path| !path.as_os_str().is_empty())
                    .partition(|path| path.is_absolute());
                Self {
                    directories,
                    package_fallback: None,
                    ignored_relative,
                }
            }
        }
    }

    /// Read standalone environment configuration at this resolution boundary.
    ///
    /// Relative paths remain in `ignored_relative` so CLI callers can emit a
    /// diagnostic; they never become lookup directories.
    pub fn from_environment() -> Self {
        Self::from_python_tzpath(std::env::var_os("PYTHONTZPATH").as_deref())
    }

    /// Resolve a normalized IANA key using host order and the final fallback.
    ///
    /// Host non-files are skipped as CPython's `isfile` search does. The final
    /// package path is opened directly; missing files/directories mean not found,
    /// while permission/other OS errors retain their cause. Once a host regular
    /// file is selected, IO or TZif failures never try later directories.
    /// A result retains the exact bytes and selected path, for boundary objects
    /// and data-identity evidence. Parsed rules are shared while the selected
    /// TZif retains its identity; version metadata is revalidated separately.
    /// Path selection still runs on every call: changed search order, removed
    /// files, replacements and permission changes cannot reuse a stale result.
    pub fn resolve(&self, key: &str) -> Result<HostTimezone, HostTimezoneError> {
        let mut timezone = self.resolve_civil(key)?;
        timezone.data_version = timezone.rules.data_version(&timezone.path);
        Ok(timezone)
    }

    /// Resolve only civil rules, without acquiring unused database metadata.
    ///
    /// Subjects expose the key and civil projection, not `data_version`. Live
    /// path selection and TZif identity/permission checks remain identical.
    /// The public resolver independently observes and validates its version.
    pub(crate) fn resolve_civil(&self, key: &str) -> Result<HostTimezone, HostTimezoneError> {
        validate_key(key)?;
        for directory in &self.directories {
            let path = directory.join(key);
            if let Ok(metadata) = fs::metadata(&path)
                && metadata.is_file()
            {
                return HostTimezone::from_file(key, &path, Some(metadata));
            }
        }
        if let Some(directory) = &self.package_fallback {
            if key.contains('\0') {
                return Err(HostTimezoneError::InvalidData(
                    "embedded null byte".to_owned(),
                ));
            }
            match HostTimezone::from_file(key, &directory.join(key), None) {
                Err(HostTimezoneError::Io { error, .. })
                    if matches!(
                        error.kind(),
                        std::io::ErrorKind::NotFound | std::io::ErrorKind::IsADirectory
                    ) => {}
                result => return result,
            }
        }
        Err(HostTimezoneError::NotFound(key.to_owned()))
    }
}

/// Validate an IANA key with CPython's observable error precedence and messages.
///
/// Absolute keys fail first, changes from path normalization fail second, then
/// leading parent components are rejected. A NUL is permitted at this stage and
/// consequently cannot select a regular host file, matching `ZoneInfo` lookup.
pub fn validate_key(key: &str) -> Result<(), HostTimezoneError> {
    let mut normalized = Vec::new();
    for part in key.split('/') {
        match part {
            "" | "." => {}
            ".." if normalized.last().is_some_and(|part| *part != "..") => {
                normalized.pop();
            }
            part => normalized.push(part),
        }
    }
    let normalized = if normalized.is_empty() {
        ".".to_owned()
    } else {
        normalized.join("/")
    };
    let message = if Path::new(key).is_absolute() {
        Some(format!(
            "ZoneInfo keys may not be absolute paths, got: {key}"
        ))
    } else if normalized.len() != key.len() {
        Some(format!(
            "ZoneInfo keys must be normalized relative paths, got: {key}"
        ))
    } else if normalized == "." || normalized == ".." || normalized.starts_with("../") {
        Some(format!(
            "ZoneInfo keys must refer to subdirectories of TZPATH, got: {key}"
        ))
    } else {
        None
    };
    match message {
        Some(message) => Err(HostTimezoneError::InvalidKey(message)),
        None => Ok(()),
    }
}

/// A parsed native timezone with the selected host file and its identity.
#[derive(Debug)]
pub struct HostTimezone {
    /// IANA key supplied by the caller.
    pub key: String,
    /// Selected TZif location, before symlink resolution.
    pub path: PathBuf,
    /// Host `+VERSION`/`tzdata.zi` version when published by the directory.
    pub data_version: Option<String>,
    rules: Arc<TimezoneFile>,
}

/// Parsed, immutable file contents; each returned handle retains its snapshot.
/// File identity is checked when resolving a new handle, never while using an
/// already captured timezone. Database metadata has its own lazy observation.
#[derive(Debug)]
struct TimezoneFile {
    bytes: Vec<u8>,
    zone: TimeZone,
    identity: Option<FileIdentity>,
    version: Mutex<VersionObservation>,
}

/// Unobserved is distinct from an observed database without a published version.
/// Failed or unstable reads never become a reusable observation.
#[derive(Debug, Default)]
enum VersionObservation {
    #[default]
    Unobserved,
    Observed(Arc<DatabaseVersion>),
}

/// Advisory version value plus every lookup that can change its precedence.
#[derive(Debug)]
struct DatabaseVersion {
    value: Option<String>,
    inputs: Vec<(PathBuf, Option<FileIdentity>)>,
}

/// Unix file identity, including changes that preserve byte count and mtime.
/// Ownership/mode and ctime make replacements, rewrites, ACL and permission
/// changes invalidate a hit. Platforms without these fields read fresh files.
#[derive(Debug, Clone, PartialEq, Eq)]
struct FileIdentity {
    device: u64,
    inode: u64,
    size: u64,
    modified: (i64, i64),
    changed: (i64, i64),
    mode: u32,
    owner: (u32, u32),
}

impl FileIdentity {
    /// Capture metadata without opening or parsing the file.
    fn from_metadata(metadata: &fs::Metadata) -> Option<Self> {
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            Some(Self {
                device: metadata.dev(),
                inode: metadata.ino(),
                size: metadata.len(),
                modified: (metadata.mtime(), metadata.mtime_nsec()),
                changed: (metadata.ctime(), metadata.ctime_nsec()),
                mode: metadata.mode(),
                owner: (metadata.uid(), metadata.gid()),
            })
        }
        #[cfg(not(unix))]
        {
            let _ = metadata;
            None
        }
    }

    /// Missing/uninspectable files are observations, never cached IO errors.
    fn at(path: &Path) -> Option<Self> {
        fs::metadata(path)
            .ok()
            .as_ref()
            .and_then(Self::from_metadata)
    }
}

impl TimezoneFile {
    fn has_identity(&self, identity: &FileIdentity) -> bool {
        self.identity.as_ref() == Some(identity)
    }

    /// Read metadata only for a caller that exposes it. File IO holds neither
    /// the rule-cache lock nor the observation lock; concurrent reads are safe.
    fn data_version(&self, path: &Path) -> Option<String> {
        let previous = match &*self
            .version
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
        {
            VersionObservation::Unobserved => None,
            VersionObservation::Observed(version) => Some(Arc::clone(version)),
        };
        if let Some(version) = previous.filter(|version| version.is_current()) {
            return version.value.clone();
        }
        let (value, inputs) = database_version(path);
        let version = Arc::new(DatabaseVersion { value, inputs });
        let observation = if version.is_current() {
            VersionObservation::Observed(Arc::clone(&version))
        } else {
            VersionObservation::Unobserved
        };
        *self
            .version
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = observation;
        version.value.clone()
    }
}

impl DatabaseVersion {
    /// Include unsuccessful lookups so newly installed nearer metadata wins.
    fn is_current(&self) -> bool {
        self.inputs
            .iter()
            .all(|(path, expected)| FileIdentity::at(path) == *expected)
    }
}

/// Shared successful parses, bounded for callers using arbitrary TZif folders.
/// Eviction only drops reusable ownership; existing timezone handles stay valid.
fn timezone_cache() -> &'static Mutex<HashMap<PathBuf, Arc<TimezoneFile>>> {
    static CACHE: OnceLock<Mutex<HashMap<PathBuf, Arc<TimezoneFile>>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Native offset and abbreviation at a UTC instant.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HostOffset {
    /// Signed whole seconds east of UTC.
    pub seconds: i32,
    /// Civil timezone abbreviation such as LMT, CET or EDT.
    pub abbreviation: String,
}

/// Native civil projection retaining the selected TZif designation.
///
/// The fixed offset describes the same UTC instant, in signed whole seconds
/// east of Greenwich. Its separate designation retains LMT/named records; a
/// chrono fixed offset alone cannot preserve the source zone's abbreviation.
#[derive(Clone, Debug)]
pub struct HostCivilTime {
    /// Aware civil datetime with the exact selected offset and original instant.
    pub datetime: DateTime<FixedOffset>,
    /// Selected native TZif designation, without a fixed-offset name substitute.
    pub abbreviation: String,
}

/// PEP 495 wall-time readings derived from native TZif data.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HostWallOffsets {
    /// Fold zero is the pre-transition reading for both a gap and a fold.
    pub first: HostOffset,
    /// Fold one is the post-transition reading, or the same unique offset.
    pub second: HostOffset,
    /// True only if the wall time was skipped by a forward clock change.
    pub nonexistent: bool,
}

/// Native localization decision independent of timezone object protocols.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WallTimeChoice {
    /// Offsets agree; retain the caller datetime's existing fold value.
    Unchanged,
    /// Select an explicit fold value (0 or 1).
    Fold(u8),
    /// Resolve a pre-1902 civil change to fold zero and emit its source log.
    BeforeDaylightSaving,
    /// Ask the timezone service to classify a nonunique modern wall time.
    RejectNonunique,
}

/// Apply the local-wall-time offset policy without interpreting DST flags.
///
/// Offsets are optional signed microseconds east of UTC, as `tzinfo` permits
/// None. Equal offsets preserve the input fold; a nonunique pre-1902 time with
/// no explicit choice resolves to fold zero. Explicit true selects the larger
/// offset (None compares as zero), false the smaller. Otherwise the caller must
/// classify the wall time as gap or fold and use [`wall_time_error`].
pub fn choose_wall_fold(
    first: Option<i64>,
    second: Option<i64>,
    before_1902: bool,
    is_dst: Option<bool>,
) -> WallTimeChoice {
    if first == second {
        return WallTimeChoice::Unchanged;
    }
    choose_wall_relation(
        first.unwrap_or(0) > second.unwrap_or(0),
        before_1902,
        is_dst,
    )
}

/// Apply localization choice to a nonunique caller-provided offset comparison.
///
/// The boundary supplies its source-observed greater-than result, retaining
/// custom timedelta comparison protocols. `is_dst` remains None/true/false;
/// pre-1902 None selects fold zero, modern None requests gap/fold rejection,
/// and an explicit boolean selects the larger/smaller offset deterministically.
pub fn choose_wall_relation(
    first_larger: bool,
    before_1902: bool,
    is_dst: Option<bool>,
) -> WallTimeChoice {
    match is_dst {
        None if before_1902 => WallTimeChoice::BeforeDaylightSaving,
        None => WallTimeChoice::RejectNonunique,
        Some(larger) => {
            let larger_fold = u8::from(!first_larger);
            WallTimeChoice::Fold(if larger { larger_fold } else { 1 - larger_fold })
        }
    }
}

/// Construct the source error for a nonunique modern local wall time.
///
/// `wall_iso` is the caller datetime's ISO text and `zone_label` its readable
/// key/name. Gaps are diagnosed before folds; neither message guesses whether
/// DST or a change in standard time caused the clock discontinuity.
pub fn wall_time_error(wall_iso: &str, zone_label: &str, nonexistent: bool) -> KerykeionError {
    if nonexistent {
        KerykeionError::NonexistentWallTime(format!(
            "The wall time {wall_iso} never occurred in {zone_label}: the zone's clocks jumped forward across it, either for daylight saving or for a change of standard time. Please specify a valid time, or pass is_dst to choose a reading."
        ))
    } else {
        KerykeionError::AmbiguousWallTime(format!(
            "The wall time {wall_iso} occurred twice in {zone_label}: the zone's clocks moved back across it, either for daylight saving or for a change of standard time. Please specify is_dst=True for the earlier reading (the larger UTC offset) or is_dst=False for the later one (the smaller)."
        ))
    }
}

/// Apply whole-second local mean time rounding to an east-positive longitude.
///
/// Input is degrees; evaluate longitude / 15 * 3600 in that order, with binary
/// f64 arithmetic and exact half-even rounding. Nonfinite values retain source
/// conversion errors, and the boundary timezone constructor validates its
/// less-than-24-hour offset domain. No modulo or latitude rule is applied.
pub fn longitude_mean_seconds(longitude: f64) -> ApplicationResult<i64> {
    round_mean_seconds(longitude / 15.0 * 3600.0)
}

/// Round an already-computed local mean-time offset to whole seconds.
///
/// Input is signed seconds east of UTC, possibly produced by caller numeric
/// protocols. Exact binary half ties select an even integer. Nonfinite and
/// native-integer-overflow values return explicit configuration errors; boundary
/// constructors still enforce the timezone less-than-24-hour domain.
pub fn round_mean_seconds(seconds: f64) -> ApplicationResult<i64> {
    let seconds = seconds.round_ties_even();
    if !seconds.is_finite() {
        return Err(KerykeionError::InvalidConfiguration(
            "nonfinite longitude mean time".to_owned(),
        ));
    }
    if seconds < i64::MIN as f64 || seconds >= i64::MAX as f64 {
        return Err(KerykeionError::InvalidConfiguration(
            "longitude mean time exceeds native integer range".to_owned(),
        ));
    }
    Ok(seconds as i64)
}

impl HostTimezone {
    /// Reuse an unchanged successful parse or read the selected TZif file.
    ///
    /// Parse failures become `InvalidTzif`; filesystem errors retain their OS
    /// cause and are never cached. Leap records and continuation rules are
    /// interpreted by `tz-rs`. No file IO occurs while holding the cache lock.
    fn from_file(
        key: &str,
        path: &Path,
        metadata: Option<fs::Metadata>,
    ) -> Result<Self, HostTimezoneError> {
        let metadata = metadata.or_else(|| fs::metadata(path).ok());
        let identity = metadata.as_ref().and_then(FileIdentity::from_metadata);
        if let Some(identity) = &identity {
            let cached = timezone_cache()
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .get(path)
                .cloned();
            if let Some(rules) = cached.filter(|rules| rules.has_identity(identity)) {
                return Ok(Self::with_rules(key, path, rules));
            }
        }
        let bytes = fs::read(path).map_err(|error| HostTimezoneError::Io {
            error,
            path: path.to_owned(),
        })?;
        let zone = match TimeZone::from_tz_data(&bytes) {
            Ok(zone) => zone,
            Err(error) => {
                return Err(HostTimezoneError::InvalidTzif {
                    message: error.to_string(),
                    bytes,
                });
            }
        };
        let rules = Arc::new(TimezoneFile {
            bytes,
            zone,
            identity,
            version: Mutex::new(VersionObservation::Unobserved),
        });
        // A concurrent replacement may race the read. Return its actual parsed
        // bytes to this caller, but only publish a stable snapshot for reuse.
        if let Some(identity) = &rules.identity
            && FileIdentity::at(path).as_ref() == Some(identity)
        {
            const MAX_CACHED_TIMEZONES: usize = 128;
            let mut cache = timezone_cache()
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if cache.len() >= MAX_CACHED_TIMEZONES {
                cache.clear();
            }
            cache.insert(path.to_owned(), Arc::clone(&rules));
        }
        Ok(Self::with_rules(key, path, rules))
    }

    /// Attach names to civil rules; the public resolver adds its own version.
    fn with_rules(key: &str, path: &Path, rules: Arc<TimezoneFile>) -> Self {
        Self {
            key: key.to_owned(),
            path: path.to_owned(),
            data_version: None,
            rules,
        }
    }

    /// Exact selected TZif bytes for construction of a boundary `ZoneInfo`.
    pub fn tzif_bytes(&self) -> &[u8] {
        &self.rules.bytes
    }

    /// Find both PEP 495 wall-time offsets natively from a proleptic date.
    ///
    /// The reader supplies transition candidates, including POSIX continuation
    /// rules after the final table record. A unique time has equal offsets; a
    /// fold uses the earlier/later UTC candidates; a gap uses the offsets just
    /// before/after its transition. Unsupported dates/rules return InvalidData.
    pub fn wall_offsets(&self, wall: NaiveDateTime) -> Result<HostWallOffsets, HostTimezoneError> {
        let found = tz::DateTime::find(
            wall.year(),
            wall.month() as u8,
            wall.day() as u8,
            wall.hour() as u8,
            wall.minute() as u8,
            wall.second() as u8,
            wall.nanosecond(),
            self.rules.zone.as_ref(),
        )
        .map_err(|error| HostTimezoneError::InvalidData(error.to_string()))?
        .into_inner();
        let (first, second, nonexistent) = match found.as_slice() {
            [FoundDateTimeKind::Normal(value)] => (*value, *value, false),
            [
                FoundDateTimeKind::Normal(first),
                ..,
                FoundDateTimeKind::Normal(last),
            ] => (*first, *last, false),
            [
                FoundDateTimeKind::Skipped {
                    before_transition,
                    after_transition,
                },
            ] => (*before_transition, *after_transition, true),
            _ => {
                return Err(HostTimezoneError::InvalidData(
                    "TZif did not resolve the wall time".to_owned(),
                ));
            }
        };
        let offset = |value: tz::DateTime| HostOffset {
            seconds: value.local_time_type().ut_offset(),
            abbreviation: value.local_time_type().time_zone_designation().to_owned(),
        };
        Ok(HostWallOffsets {
            first: offset(first),
            second: offset(second),
            nonexistent,
        })
    }

    /// Resolve a UTC Unix timestamp to its native offset and abbreviation.
    ///
    /// The timestamp is signed seconds since 1970-01-01 UTC. The TZif 64-bit
    /// table serves historical dates and its POSIX rule serves future dates;
    /// unsupported timestamps or malformed rules return `InvalidData`.
    pub fn offset_at(&self, unix_seconds: i64) -> Result<HostOffset, HostTimezoneError> {
        let local = self
            .rules
            .zone
            .find_local_time_type(unix_seconds)
            .map_err(|error| HostTimezoneError::InvalidData(error.to_string()))?;
        Ok(HostOffset {
            seconds: local.ut_offset(),
            abbreviation: local.time_zone_designation().to_owned(),
        })
    }

    /// Convert a UTC instant using this resolved TZif and a checked fixed offset.
    ///
    /// Subseconds are unchanged. Calendar overflow and offsets outside chrono's
    /// less-than-24-hour fixed-offset domain return InvalidData, never a panic or
    /// another database reading. Application LMT/range policy is separate.
    pub fn civil_at(&self, instant: DateTime<Utc>) -> Result<HostCivilTime, HostTimezoneError> {
        let reading = self.offset_at(instant.timestamp())?;
        let offset = FixedOffset::east_opt(reading.seconds).ok_or_else(|| {
            HostTimezoneError::InvalidData("TZif offset is outside the fixed-offset range".into())
        })?;
        instant
            .naive_utc()
            .checked_add_signed(chrono::Duration::seconds(i64::from(reading.seconds)))
            .ok_or_else(|| HostTimezoneError::InvalidData("local calendar overflow".into()))?;
        Ok(HostCivilTime {
            datetime: instant.with_timezone(&offset),
            abbreviation: reading.abbreviation,
        })
    }
}

/// Find a published database version by walking the selected file's ancestors.
///
/// macOS publishes `+VERSION`; common Unix distributions publish the first
/// `# version` line of `tzdata.zi`. Absence or unreadability is reported as None,
/// rather than inferred from embedded data or used to gate resolution.
fn database_version(path: &Path) -> (Option<String>, Vec<(PathBuf, Option<FileIdentity>)>) {
    let mut observed = Vec::new();
    for directory in path.ancestors().skip(1) {
        let version_file = directory.join("+VERSION");
        let identity = FileIdentity::at(&version_file);
        let version = fs::read_to_string(&version_file);
        // An existing but unreadable file must not turn a transient read error
        // into a reusable absence. Its current identity will differ from None.
        observed.push((version_file, version.as_ref().ok().and(identity)));
        if let Ok(version) = version {
            return (Some(version.trim().to_owned()), observed);
        }
        let version_file = directory.join("tzdata.zi");
        let identity = FileIdentity::at(&version_file);
        let text = fs::read_to_string(&version_file);
        observed.push((version_file, text.as_ref().ok().and(identity)));
        if let Ok(text) = text
            && let Some(version) = text
                .lines()
                .find_map(|line| line.strip_prefix("# version "))
        {
            return (Some(version.trim().to_owned()), observed);
        }
    }
    (None, observed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standalone_paths_and_relative_diagnostics() {
        assert_eq!(
            HostTimezonePaths::from_python_tzpath(None).directories,
            DEFAULT_TZPATH.map(PathBuf::from)
        );
        assert!(
            HostTimezonePaths::from_python_tzpath(Some(OsStr::new("")))
                .directories
                .is_empty()
        );
        let paths = HostTimezonePaths::from_python_tzpath(Some(OsStr::new("relative:/one::/two")));
        assert_eq!(
            paths.directories,
            [PathBuf::from("/one"), PathBuf::from("/two")]
        );
        assert_eq!(paths.ignored_relative, [PathBuf::from("relative")]);
    }

    #[test]
    fn malformed_and_missing_are_distinct() {
        for key in ["", "/UTC", "a/../b", "a/./b", "a//b", "a/", "../UTC", ".."] {
            assert!(matches!(
                validate_key(key),
                Err(HostTimezoneError::InvalidKey(_))
            ));
        }
        assert!(matches!(
            HostTimezonePaths::from_python_tzpath(Some(OsStr::new(""))).resolve("UTC"),
            Err(HostTimezoneError::NotFound(_))
        ));
    }

    #[test]
    fn native_fold_gap_and_explicit_offset_policy() {
        let zone = HostTimezonePaths::from_python_tzpath(None)
            .resolve("Europe/Rome")
            .unwrap();
        for (month, day, gap, first, second) in
            [(3, 29, true, 3600, 7200), (10, 25, false, 7200, 3600)]
        {
            let wall = chrono::NaiveDate::from_ymd_opt(2026, month, day)
                .unwrap()
                .and_hms_opt(2, 30, 0)
                .unwrap();
            let offsets = zone.wall_offsets(wall).unwrap();
            assert_eq!(
                (
                    offsets.nonexistent,
                    offsets.first.seconds,
                    offsets.second.seconds
                ),
                (gap, first, second)
            );
            let first = Some(i64::from(first) * 1_000_000);
            let second = Some(i64::from(second) * 1_000_000);
            assert_eq!(
                choose_wall_fold(first, second, false, None),
                WallTimeChoice::RejectNonunique
            );
            assert_eq!(
                choose_wall_fold(first, second, true, None),
                WallTimeChoice::BeforeDaylightSaving
            );
            assert_eq!(
                choose_wall_fold(first, second, false, Some(true)),
                WallTimeChoice::Fold(u8::from(gap))
            );
        }
        assert_eq!(
            choose_wall_fold(None, None, false, None),
            WallTimeChoice::Unchanged
        );
        assert_eq!(longitude_mean_seconds(10.0 / 240.0), Ok(10));
    }

    #[test]
    fn actual_host_uses_historical_and_future_rules() {
        let zone = HostTimezonePaths::from_python_tzpath(None)
            .resolve("Europe/Rome")
            .unwrap();
        assert_eq!(zone.offset_at(-5364662400).unwrap().abbreviation, "LMT");
        use chrono::TimeZone as _;
        let summer = chrono::Utc
            .with_ymd_and_hms(5000, 7, 1, 0, 0, 0)
            .unwrap()
            .timestamp();
        let winter = chrono::Utc
            .with_ymd_and_hms(5000, 1, 1, 0, 0, 0)
            .unwrap()
            .timestamp();
        assert_eq!(zone.offset_at(summer).unwrap().seconds, 7200);
        assert_eq!(zone.offset_at(winter).unwrap().seconds, 3600);
        assert!(!zone.tzif_bytes().is_empty());
    }

    #[cfg(unix)]
    mod cache {
        use super::*;
        use std::os::unix::fs::{PermissionsExt, symlink};

        /// Independent fixed-offset TZif v1 input: no transitions or leap data.
        fn fixed_tzif(offset: i32) -> Vec<u8> {
            let mut bytes = b"TZif\0".to_vec();
            bytes.extend([0; 15]);
            for count in [0_u32, 0, 0, 0, 1, 4] {
                bytes.extend(count.to_be_bytes());
            }
            bytes.extend(offset.to_be_bytes());
            bytes.extend([0, 0]);
            bytes.extend(b"FIX\0");
            bytes
        }

        /// Per-test files keep mutation checks independent of host TZif data.
        struct Files(PathBuf);

        impl Files {
            fn new(label: &str) -> Self {
                let nonce = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos();
                let root = std::env::temp_dir().join(format!(
                    "kerykeion-tzif-{label}-{}-{nonce}",
                    std::process::id()
                ));
                fs::create_dir(&root).unwrap();
                fs::write(root.join("+VERSION"), "fixture-1\n").unwrap();
                Self(root)
            }

            fn write(&self, key: &str, offset: i32) -> PathBuf {
                let path = self.0.join(key);
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(&path, fixed_tzif(offset)).unwrap();
                path
            }

            fn paths(&self) -> HostTimezonePaths {
                HostTimezonePaths {
                    directories: vec![self.0.clone()],
                    package_fallback: None,
                    ignored_relative: Vec::new(),
                }
            }
        }

        impl Drop for Files {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }

        #[test]
        fn successful_rules_are_shared_but_live_path_selection_is_not_cached() {
            let first = Files::new("first");
            let second = Files::new("second");
            first.write("Group/Zone", 0);
            let selected = second.write("Group/Zone", 3600);
            let original = first.paths().resolve("Group/Zone").unwrap();
            let repeated = first.paths().resolve("Group/Zone").unwrap();
            assert!(Arc::ptr_eq(&original.rules, &repeated.rules));
            assert_eq!(repeated.tzif_bytes(), fixed_tzif(0));

            let mut paths = first.paths();
            paths.directories.insert(0, second.0.clone());
            let reordered = paths.resolve("Group/Zone").unwrap();
            assert_eq!(reordered.offset_at(0).unwrap().seconds, 3600);
            assert_eq!(reordered.path, selected);
            fs::remove_file(selected).unwrap();
            assert_eq!(
                paths
                    .resolve("Group/Zone")
                    .unwrap()
                    .offset_at(0)
                    .unwrap()
                    .seconds,
                0
            );

            paths.directories.clear();
            assert!(matches!(
                paths.resolve("Group/Zone"),
                Err(HostTimezoneError::NotFound(_))
            ));
            paths.package_fallback = Some(first.0.clone());
            assert_eq!(
                paths
                    .resolve("Group/Zone")
                    .unwrap()
                    .offset_at(0)
                    .unwrap()
                    .seconds,
                0
            );
            assert!(matches!(
                paths.resolve("../Group/Zone"),
                Err(HostTimezoneError::InvalidKey(_))
            ));
        }

        #[test]
        fn rewrites_and_replacements_invalidate_even_with_restored_mtime() {
            let files = Files::new("rewrite");
            let path = files.write("Zone", 0);
            let original = files.paths().resolve("Zone").unwrap();
            let metadata = fs::metadata(&path).unwrap();
            fs::write(&path, fixed_tzif(3600)).unwrap();
            fs::File::options()
                .write(true)
                .open(&path)
                .unwrap()
                .set_modified(metadata.modified().unwrap())
                .unwrap();
            let changed = files.paths().resolve("Zone").unwrap();
            assert_eq!(fs::metadata(&path).unwrap().len(), metadata.len());
            assert_eq!(
                fs::metadata(&path).unwrap().modified().unwrap(),
                metadata.modified().unwrap()
            );
            assert_eq!(changed.offset_at(0).unwrap().seconds, 3600);
            assert_eq!(original.offset_at(0).unwrap().seconds, 0);
            assert!(!Arc::ptr_eq(&original.rules, &changed.rules));

            let replacement = files.write("Replacement", 7200);
            fs::rename(replacement, &path).unwrap();
            assert_eq!(
                files
                    .paths()
                    .resolve("Zone")
                    .unwrap()
                    .offset_at(0)
                    .unwrap()
                    .seconds,
                7200
            );
            fs::write(&path, b"invalid TZif").unwrap();
            assert!(matches!(
                files.paths().resolve("Zone"),
                Err(HostTimezoneError::InvalidTzif { .. })
            ));
            files.write("Zone", 0);
            assert_eq!(
                files
                    .paths()
                    .resolve("Zone")
                    .unwrap()
                    .offset_at(0)
                    .unwrap()
                    .seconds,
                0
            );
        }

        #[test]
        fn version_lookups_notice_new_precedence_replacement_and_removal() {
            let files = Files::new("version");
            files.write("Group/Zone", 0);
            assert_eq!(
                files
                    .paths()
                    .resolve("Group/Zone")
                    .unwrap()
                    .data_version
                    .as_deref(),
                Some("fixture-1")
            );
            let nested = files.0.join("Group/+VERSION");
            fs::write(&nested, "nearer\n").unwrap();
            assert_eq!(
                files
                    .paths()
                    .resolve("Group/Zone")
                    .unwrap()
                    .data_version
                    .as_deref(),
                Some("nearer")
            );
            fs::write(&nested, "edited\n").unwrap();
            assert_eq!(
                files
                    .paths()
                    .resolve("Group/Zone")
                    .unwrap()
                    .data_version
                    .as_deref(),
                Some("edited")
            );
            fs::remove_file(nested).unwrap();
            fs::remove_file(files.0.join("+VERSION")).unwrap();
            fs::write(files.0.join("tzdata.zi"), "# version fallback\n").unwrap();
            assert_eq!(
                files
                    .paths()
                    .resolve("Group/Zone")
                    .unwrap()
                    .data_version
                    .as_deref(),
                Some("fallback")
            );
        }

        #[test]
        fn selected_file_permissions_and_symlink_targets_are_revalidated() {
            let files = Files::new("selection");
            let first = files.write("First", 0);
            let second = files.write("Second", 3600);
            let alias = files.0.join("Alias");
            symlink(&first, &alias).unwrap();
            let retained = files.paths().resolve("Alias").unwrap();
            fs::remove_file(&alias).unwrap();
            symlink(&second, &alias).unwrap();
            assert_eq!(
                files
                    .paths()
                    .resolve("Alias")
                    .unwrap()
                    .offset_at(0)
                    .unwrap()
                    .seconds,
                3600
            );
            assert_eq!(retained.offset_at(0).unwrap().seconds, 0);
            fs::set_permissions(&second, fs::Permissions::from_mode(0o0)).unwrap();
            assert!(
                matches!(files.paths().resolve("Alias"), Err(HostTimezoneError::Io { error, .. }) if error.kind() == std::io::ErrorKind::PermissionDenied)
            );
            fs::set_permissions(second, fs::Permissions::from_mode(0o644)).unwrap();
            assert_eq!(
                files
                    .paths()
                    .resolve("Alias")
                    .unwrap()
                    .offset_at(0)
                    .unwrap()
                    .seconds,
                3600
            );
        }

        #[test]
        fn unreadable_version_inputs_never_become_cached_absence() {
            let files = Files::new("version-error");
            files.write("Zone", 0);
            let version = files.0.join("+VERSION");
            fs::set_permissions(&version, fs::Permissions::from_mode(0o0)).unwrap();
            assert!(fs::read_to_string(&version).is_err());
            let first = files.paths().resolve("Zone").unwrap();
            let repeated = files.paths().resolve("Zone").unwrap();
            assert!(Arc::ptr_eq(&first.rules, &repeated.rules));
            assert!(matches!(
                &*repeated.rules.version.lock().unwrap(),
                VersionObservation::Unobserved
            ));
            fs::set_permissions(version, fs::Permissions::from_mode(0o644)).unwrap();
            assert_eq!(
                files
                    .paths()
                    .resolve("Zone")
                    .unwrap()
                    .data_version
                    .as_deref(),
                Some("fixture-1")
            );
        }

        #[test]
        fn civil_rules_do_not_observe_or_mask_public_version_changes() {
            let files = Files::new("civil-version");
            files.write("Group/Zone", 3600);
            let civil = files.paths().resolve_civil("Group/Zone").unwrap();
            assert_eq!(civil.data_version, None);
            assert!(matches!(
                &*civil.rules.version.lock().unwrap(),
                VersionObservation::Unobserved
            ));
            let nested = files.0.join("Group/+VERSION");
            fs::write(&nested, "nearer\n").unwrap();
            let public = files.paths().resolve("Group/Zone").unwrap();
            assert!(Arc::ptr_eq(&civil.rules, &public.rules));
            assert_eq!(public.data_version.as_deref(), Some("nearer"));

            fs::write(&nested, "changed\n").unwrap();
            let civil = files.paths().resolve_civil("Group/Zone").unwrap();
            assert_eq!(civil.offset_at(0).unwrap().seconds, 3600);
            assert_eq!(civil.data_version, None);
            assert_eq!(
                files
                    .paths()
                    .resolve("Group/Zone")
                    .unwrap()
                    .data_version
                    .as_deref(),
                Some("changed")
            );
            // Existing public handles retain the version they observed.
            assert_eq!(public.data_version.as_deref(), Some("nearer"));
            fs::remove_file(nested).unwrap();
            assert_eq!(
                files
                    .paths()
                    .resolve("Group/Zone")
                    .unwrap()
                    .data_version
                    .as_deref(),
                Some("fixture-1")
            );
        }

        #[test]
        fn civil_rules_revalidate_selection_rewrites_and_permissions() {
            let first = Files::new("civil-first");
            let second = Files::new("civil-second");
            let first_path = first.write("Zone", 0);
            let second_path = second.write("Zone", 3600);
            let original = first.paths().resolve_civil("Zone").unwrap();
            let mut paths = first.paths();
            paths.directories.insert(0, second.0.clone());
            let selected = paths.resolve_civil("Zone").unwrap();
            assert_eq!(selected.path, second_path);
            assert_eq!(selected.offset_at(0).unwrap().seconds, 3600);
            fs::set_permissions(&second_path, fs::Permissions::from_mode(0o0)).unwrap();
            assert!(matches!(
                paths.resolve_civil("Zone"),
                Err(HostTimezoneError::Io { error, .. })
                    if error.kind() == std::io::ErrorKind::PermissionDenied
            ));
            fs::remove_file(second_path).unwrap();
            fs::write(&first_path, fixed_tzif(7200)).unwrap();
            let changed = paths.resolve_civil("Zone").unwrap();
            assert_eq!(changed.offset_at(0).unwrap().seconds, 7200);
            assert_eq!(original.offset_at(0).unwrap().seconds, 0);
            assert!(!Arc::ptr_eq(&original.rules, &changed.rules));
            fs::write(first_path, b"invalid TZif").unwrap();
            assert!(matches!(
                paths.resolve_civil("Zone"),
                Err(HostTimezoneError::InvalidTzif { .. })
            ));
        }

        #[test]
        fn concurrent_resolvers_share_an_unchanged_immutable_snapshot() {
            let files = Files::new("threads");
            files.write("Zone", 3600);
            let original = files.paths().resolve("Zone").unwrap();
            let threads = (0..4)
                .map(|_| {
                    let paths = files.paths();
                    std::thread::spawn(move || paths.resolve("Zone").unwrap())
                })
                .collect::<Vec<_>>();
            for thread in threads {
                let zone = thread.join().unwrap();
                assert!(Arc::ptr_eq(&original.rules, &zone.rules));
                assert_eq!(zone.offset_at(0).unwrap().seconds, 3600);
            }
        }
    }
}
