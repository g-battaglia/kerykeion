//! Invocation-owned dotenv and canonical TOML configuration for native setup.
//! Typed Core services own dotenv grammar and data-root precedence. Native IO
//! supplies paths/text; additions remain local to the command frame. Existing
//! values win, and no process environment or ephemeris data is changed.

use crate::invocation_services::{self, CommandEnvironment};
use kerykeion_core::{backend::data_setup::vendor_dotenv, foundation::error::KerykeionError};
use std::{
    ffi::{OsStr, OsString},
    io,
    path::PathBuf,
    sync::{Arc, Mutex},
};

type Result<T> = std::result::Result<T, KerykeionError>;

/// Consumed string-only fields from one admitted full document. Publish this
/// snapshot together, after parsing, without rereading files during setup.
#[derive(Default)]
struct CanonicalConfig {
    precision: Option<String>,
    data_directory: Option<String>,
}

/// Keep namespaced additions owned by one command frame. Read the prior provider
/// only after releasing the map lock; provider callbacks and nested commands
/// never run under a native borrow. Existing empty/non-Unicode values win too.
struct Environment {
    prior: Option<Arc<dyn CommandEnvironment>>,
    additions: Mutex<Vec<(String, OsString)>>,
    canonical: Mutex<CanonicalConfig>,
    default_data_directory: Mutex<Option<PathBuf>>,
}
impl CommandEnvironment for Environment {
    fn libephemeris_canonical_precision(&self) -> Option<String> {
        self.canonical
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .precision
            .clone()
    }
    fn libephemeris_canonical_data_directory(&self) -> Option<String> {
        self.canonical
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .data_directory
            .clone()
    }
    fn libephemeris_default_data_directory(&self) -> Option<PathBuf> {
        let captured = self
            .default_data_directory
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        captured.or_else(|| {
            self.prior
                .as_ref()
                .and_then(|prior| prior.libephemeris_default_data_directory())
        })
    }
    fn var_os(&self, name: &str) -> Option<OsString> {
        let added = self
            .additions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.clone());
        added.or_else(|| match &self.prior {
            Some(prior) => prior.var_os(name),
            None => std::env::var_os(name),
        })
    }
    fn var_os_key(
        &self,
        name: &OsStr,
    ) -> std::result::Result<Option<OsString>, crate::invocation_services::EnvironmentError> {
        if let Some(name) = name.to_str() {
            return Ok(self.var_os(name));
        }
        match &self.prior {
            Some(prior) => prior.var_os_key(name),
            None => Ok(std::env::var_os(name)),
        }
    }
    fn keys_os(&self) -> io::Result<Vec<OsString>> {
        let mut keys = match &self.prior {
            Some(prior) => prior.keys_os()?,
            None => std::env::vars_os().map(|(key, _)| key).collect(),
        };
        let additions = self.additions.lock().unwrap_or_else(|e| e.into_inner());
        let extra: Vec<_> = additions
            .iter()
            .map(|(key, _)| OsString::from(key))
            .filter(|key| !keys.contains(key))
            .collect();
        keys.extend(extra);
        Ok(keys)
    }
    fn account_home(
        &self,
        name: Option<&str>,
    ) -> std::result::Result<Option<OsString>, kerykeion_core::platform_home::HomeError> {
        match &self.prior {
            Some(prior) => prior.account_home(name),
            None => kerykeion_core::platform_home::directory(name),
        }
    }
    fn account_home_os(
        &self,
        name: Option<&OsStr>,
    ) -> std::result::Result<Option<OsString>, crate::invocation_services::EnvironmentError> {
        match &self.prior {
            Some(prior) => prior.account_home_os(name),
            None => kerykeion_core::platform_home::directory_os(name)
                .map_err(crate::invocation_services::EnvironmentError::Home),
        }
    }
    fn current_dir(&self) -> io::Result<PathBuf> {
        match &self.prior {
            Some(prior) => prior.current_dir(),
            None => std::env::current_dir(),
        }
    }
}

/// Checked native string/path transport for the same shared policy. There are
/// no dynamic objects, application schemas or independent parsing decisions.
struct Host(Arc<Environment>);

/// Keep an original selected path on an ordinary host I/O failure.
fn io_error(path: &std::path::Path, error: std::io::Error) -> KerykeionError {
    KerykeionError::from_io(path.to_string_lossy(), error.to_string(), error)
}

/// Normalize an ordinary Source tier string, retaining its three existing
/// spellings. Unicode lower and Python whitespace precede producer resolution;
/// unknown/empty text contributes no canonical/programmatic tier.
pub(crate) fn normalized_precision(value: &str) -> Option<String> {
    let normalized = value.to_lowercase();
    let normalized = normalized.trim_matches(char::is_whitespace);
    matches!(normalized, "base" | "medium" | "extended").then(|| normalized.to_owned())
}

/// Native path services for the selected typed data root.
struct DataDirectory;
impl kerykeion_core::backend::data_setup::vendor_logging::DataDirectoryPaths for DataDirectory {
    fn expand_user(&self, value: &std::path::Path) -> Result<PathBuf> {
        crate::render_options::path_settings::os_expand_user_path(value)
            .map_err(data_directory_os_error)
    }
    fn absolute_path(&self, value: &std::path::Path) -> Result<PathBuf> {
        crate::render_options::path_settings::os_absolute_path(value)
            .map_err(crate::invocation_io::io_error)
    }
}

/// Keep malformed account names, lookup resource failures and an unavailable
/// account service distinct from a missing account.
fn data_directory_home_error(cause: kerykeion_core::platform_home::HomeError) -> KerykeionError {
    use kerykeion_core::platform_home::HomeError;
    match cause {
        HomeError::EmbeddedNul => KerykeionError::value_error_with_source(cause.to_string(), cause),
        HomeError::Allocation => KerykeionError::OperationFailed(cause.to_string()),
        HomeError::UnsupportedPlatform => KerykeionError::UnsupportedCapability {
            operation: "native CLI data-directory account expansion".into(),
            reason: cause.to_string(),
        },
        HomeError::Io(error) => crate::invocation_io::io_error(error),
    }
}

/// Preserve the kind of account lookup or environment access failure.
pub(crate) fn data_directory_os_error(
    cause: crate::invocation_services::EnvironmentError,
) -> KerykeionError {
    match cause {
        crate::invocation_services::EnvironmentError::Home(cause) => {
            data_directory_home_error(cause)
        }
        cause => KerykeionError::UnsupportedCapability {
            operation: "native CLI data-directory OS account expansion".into(),
            reason: cause.to_string(),
        },
    }
}

/// Capture the raw default at the selected vendor import stage, before commands.
/// Shared initialization captures join before expanding current HOME/account,
/// then appends the literal application suffix without absolute normalization.
/// Relative/non-Unicode paths and unresolved '~' remain original OS values;
/// later shared data-root resolution applies current expansion and cwd. Account
/// failures stop setup; no directory, backend or network resource is acquired.
fn default_data_directory() -> Result<PathBuf> {
    kerykeion_core::backend::data_setup::default_path::initialize_with(
        || Ok(()),
        || {
            crate::render_options::path_settings::os_expand_user("~")
                .map_err(data_directory_home_error)
        },
        |_, home| Ok(home.join(".libephemeris")),
    )
}

/// Resolve a served setup's live/canonical/default data root through the same
/// shared Source policy. The import-captured raw default enters the existing
/// late path calls; hosts without that snapshot retain native setup fallback.
/// Selected roots remain OS PathBuf values through capture/reopen, without
/// environment assignment, directory creation, kernel read or Python runtime.
pub(crate) fn data_directory(environment: Option<&str>) -> Result<Option<PathBuf>> {
    use kerykeion_core::backend::data_setup::vendor_logging::DataDirectoryRequest;
    let services = invocation_services::environment();
    let cached = services
        .as_ref()
        .and_then(|services| services.libephemeris_canonical_data_directory());
    let default = services
        .as_ref()
        .and_then(|services| services.libephemeris_default_data_directory());
    kerykeion_core::backend::data_setup::vendor_logging::resolve_data_directory(
        &DataDirectory,
        DataDirectoryRequest {
            environment,
            cached: cached.as_deref(),
            default: default.as_deref(),
        },
    )
}

/// A path keeps its original warning spelling separately from the invocation's
/// access path. Relative overrides use the owned cwd without changing process cwd.
struct ConfigPath {
    access: PathBuf,
    display: PathBuf,
}
impl Host {
    /// Find the one canonical file: explicit missing stops, then project/home.
    /// Only the same default-search IO/home failures permit the next candidate.
    fn config_path(&self) -> Result<Option<ConfigPath>> {
        let request = self.environment_request("LIBEPHEMERIS_CONFIG")?;
        let request = request.trim_matches(char::is_whitespace);
        if !request.is_empty() {
            let access = self.path(request)?;
            return Ok(self.is_file(&access)?.then_some(ConfigPath {
                access,
                display: crate::render_options::path_settings::normalize(std::path::Path::new(
                    request,
                )),
            }));
        }
        for home in [false, true] {
            let candidate = (|| {
                let base = self.base(home)?;
                let access = if home {
                    base.join(".libephemeris/config.toml")
                } else {
                    base.join("libephemeris-config.toml")
                };
                Ok(self.is_file(&access)?.then(|| ConfigPath {
                    display: access.clone(),
                    access,
                }))
            })();
            match candidate {
                Ok(Some(path)) => return Ok(Some(path)),
                Ok(None) => {}
                Err(error) if self.caught(&error, false)? => {}
                Err(error) => return Err(error),
            }
        }
        Ok(None)
    }

    /// Capture one complete document before owner construction. IO absence is a
    /// missing configuration; strict UTF-8 failures remain decoding failures.
    /// Malformed TOML warns through the shared policy then continues with no
    /// fallback, unless the selected filter/output itself raises. No numeric
    /// conversion, alternate file, parser retry or config-to-ENV write occurs.
    fn canonical_config(
        &self,
        output: Option<&dyn crate::warning_output::WarningOutput>,
    ) -> Result<CanonicalConfig> {
        let Some(path) = self.config_path()? else {
            return Ok(CanonicalConfig::default());
        };
        let bytes = match crate::invocation_io::read_file(&path.access) {
            Ok(bytes) => bytes,
            Err(_) => return Ok(CanonicalConfig::default()),
        };
        let text = String::from_utf8(bytes).map_err(|error| {
            KerykeionError::InvalidConfiguration(format!("configuration is not UTF-8: {error}"))
        })?;
        let document = match toml::de::DeTable::parse(&text) {
            Ok(document) => document,
            Err(context) => {
                let message = format!(
                    "Ignoring malformed libephemeris config {}: {context}\n",
                    path.display.display(),
                );
                if let Some(output) = output {
                    output.emit(&message)?;
                } else {
                    eprint!("{message}");
                }
                return Ok(CanonicalConfig::default());
            }
        };
        let section = document
            .get_ref()
            .get("libephemeris")
            .and_then(|value| value.get_ref().as_table());
        let string = |name| {
            section
                .and_then(|table| table.get(name))
                .and_then(|value| value.get_ref().as_str())
                .map(str::to_owned)
        };
        Ok(CanonicalConfig {
            precision: string("precision"),
            data_directory: string("data_dir"),
        })
    }
}

impl Host {
    fn environment_request(&self, name: &str) -> Result<String> {
        self.0.var_os(name).map_or_else(
            || Ok(String::new()),
            |value| {
                value
                    .into_string()
                    .map_err(|_| KerykeionError::UnsupportedCapability {
                        operation: "native CLI dotenv override path".into(),
                        reason: "non-Unicode dotenv override text is not representable by the native string service".into(),
                    })
            },
        )
    }
    fn path(&self, text: &str) -> Result<PathBuf> {
        let path = PathBuf::from(text);
        if path.is_absolute() {
            Ok(path)
        } else {
            self.0
                .current_dir()
                .map(|cwd| cwd.join(path))
                .map_err(|e| io_error(std::path::Path::new("."), e))
        }
    }
    fn base(&self, home: bool) -> Result<PathBuf> {
        if !home {
            return self
                .0
                .current_dir()
                .map_err(|e| io_error(std::path::Path::new("."), e));
        }
        let path = crate::render_options::path_settings::expand("~")
            .map_err(|error| KerykeionError::OperationFailed(error.to_string()))?;
        if path.is_absolute() {
            Ok(path)
        } else {
            self.0
                .current_dir()
                .map(|cwd| cwd.join(path))
                .map_err(|error| io_error(std::path::Path::new("."), error))
        }
    }
    fn is_file(&self, path: &std::path::Path) -> Result<bool> {
        match std::fs::metadata(path) {
            Ok(metadata) => Ok(metadata.is_file()),
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
                ) =>
            {
                Ok(false)
            }
            Err(error) => Err(io_error(path, error)),
        }
    }
    fn caught(&self, error: &KerykeionError, read: bool) -> Result<bool> {
        Ok(matches!(error, KerykeionError::IoError { .. })
            || !read && matches!(error, KerykeionError::OperationFailed(_)))
    }
    fn read_text(&self, path: &std::path::Path) -> Result<String> {
        let bytes = crate::invocation_io::read_file(path).map_err(|e| io_error(path, e))?;
        String::from_utf8(bytes).map_err(|error| {
            KerykeionError::io_with_source(
                path.to_string_lossy(),
                error.to_string(),
                std::io::ErrorKind::InvalidData,
                error,
            )
        })
    }
    fn assign(&self, key: &str, value: &str) -> Result<()> {
        for value in [key, value] {
            if let Err(cause) = std::ffi::CString::new(value.as_bytes()) {
                return Err(KerykeionError::value_error_with_source(
                    "The configuration environment key or value contains a null byte",
                    cause,
                ));
            }
        }
        let mut additions = self.0.additions.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((_, current)) = additions.iter_mut().find(|(name, _)| name == key) {
            *current = OsString::from(value);
        } else {
            additions.push((key.to_owned(), OsString::from(value)));
        }
        Ok(())
    }
}

impl vendor_dotenv::DotenvFiles for Host {
    fn project_directory(&self) -> Result<PathBuf> {
        self.base(false)
    }
    fn user_directory(&self) -> Result<PathBuf> {
        self.base(true)
    }
    fn is_file(&self, path: &std::path::Path) -> Result<bool> {
        Host::is_file(self, path)
    }
    fn read_utf8(&self, path: &std::path::Path) -> Result<String> {
        self.read_text(path)
    }
}

/// Preprocess only a selected LEB invocation before its first discovery capture.
/// The effective mapping remains active through the operation, including partial
/// writes visible to nested callbacks. Existing command services restore on all
/// returns/unwinds; no process variables, user files or engine state are changed.
pub(crate) fn with_dotenv<R>(
    output: Option<&dyn crate::warning_output::WarningOutput>,
    operation: impl FnOnce() -> R,
) -> Result<R> {
    with_dotenv_scope(output, false, operation)
}

/// Capture the vendor default after dotenv and canonical warning/config work.
/// This no-file entry retains an inherited initialized snapshot in nested frames;
/// otherwise its one raw home capture precedes native construction/commands.
/// Explicit file actions use the existing preprocessing-only entry instead.
pub(crate) fn with_dotenv_and_default<R>(
    output: Option<&dyn crate::warning_output::WarningOutput>,
    operation: impl FnOnce() -> R,
) -> Result<R> {
    with_dotenv_scope(output, true, operation)
}

/// Own one effective environment and its optional selected-import default.
/// Configuration/warning failure prevents default capture. Capture callbacks
/// execute outside snapshot locks; failures stop before the handler and prior
/// frames restore on every return/unwind without process-global mutation.
fn with_dotenv_scope<R>(
    output: Option<&dyn crate::warning_output::WarningOutput>,
    capture_default: bool,
    operation: impl FnOnce() -> R,
) -> Result<R> {
    let mut services = invocation_services::current()
        .as_deref()
        .cloned()
        .unwrap_or_default();
    let environment = Arc::new(Environment {
        prior: services.environment.clone(),
        additions: Mutex::new(Vec::new()),
        canonical: Mutex::new(CanonicalConfig::default()),
        default_data_directory: Mutex::new(None),
    });
    services.environment = Some(environment.clone());
    invocation_services::with_services(Arc::new(services), || {
        let host = Host(environment.clone());
        let explicit = host.environment_request("LIBEPHEMERIS_ENV_FILE")?;
        let explicit = explicit.trim_matches(char::is_whitespace);
        let explicit = (!explicit.is_empty())
            .then(|| host.path(explicit))
            .transpose()?;
        for (key, value) in vendor_dotenv::load(&host, explicit.as_deref())? {
            if environment.var_os(&key).is_none() {
                host.assign(&key, &value)?;
            }
        }
        let canonical = host.canonical_config(output)?;
        *environment
            .canonical
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = canonical;
        if capture_default && environment.libephemeris_default_data_directory().is_none() {
            let captured = default_data_directory()?;
            *environment
                .default_data_directory
                .lock()
                .unwrap_or_else(|e| e.into_inner()) = Some(captured);
        }
        Ok(operation())
    })
}
