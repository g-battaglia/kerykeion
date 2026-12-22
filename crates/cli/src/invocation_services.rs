//! Invocation-local service selection for the existing native command dispatcher.
//!
//! Providers are owned for one synchronous invocation and are never installed in
//! the process environment. An explicit provider's missing value/error is final.
//! Nested invocations restore the previous frame, including during unwinding;
//! callbacks and provider destruction occur outside the thread-local borrow.

mod integer;

pub use integer::{CommandInteger, CommandIntegerParser, NativeCommandIntegerParser};
pub(crate) use integer::{
    admit as admit_integer, invalid as invalid_integer, parse as parse_integer,
    with_parser as with_integer_parser,
};

use std::{
    cell::RefCell,
    ffi::{OsStr, OsString},
    io,
    path::PathBuf,
    sync::Arc,
};

/// An unavailable OS-domain environment/account primitive.
#[derive(Debug)]
pub enum EnvironmentError {
    /// A scalar-only provider cannot read this OS key.
    EnvironmentKey,
    /// A scalar-only provider cannot resolve this OS account name.
    AccountName,
    /// The native account lookup failed.
    Home(kerykeion_core::platform_home::HomeError),
}
impl std::fmt::Display for EnvironmentError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::EnvironmentKey => f.write_str("environment key is not Unicode"),
            Self::AccountName => f.write_str("account name is not Unicode"),
            Self::Home(error) => error.fmt(f),
        }
    }
}
impl std::error::Error for EnvironmentError {}

/// Environment/account primitives available to one command invocation.
///
/// File reads and native engine internals remain separate services. Providers
/// may change between reads; this interface does not snapshot their values.
pub trait CommandEnvironment: Send + Sync {
    /// Read a current OS environment value. Missing means absent, without a
    /// second process-environment lookup; non-Unicode bytes remain unchanged.
    fn var_os(&self, name: &str) -> Option<OsString>;

    /// Raw string precision from this invocation's captured canonical vendor
    /// TOML section. This is configuration metadata, not an environment value.
    /// Absent support/configuration returns None; callers retain live ENV and
    /// explicit adapter-option precedence before reading this fallback.
    fn libephemeris_canonical_precision(&self) -> Option<String> {
        None
    }

    /// Raw string data root from the same captured canonical TOML document.
    /// This is metadata, never an environment assignment. Source path policy
    /// resolves live ENV before this fallback; unsupported providers return None.
    fn libephemeris_canonical_data_directory(&self) -> Option<String> {
        None
    }

    /// Raw vendor default captured after this invocation's selected import
    /// configuration stage. Filesystem bytes and relative components remain
    /// unchanged until the shared data-root resolver expands/absolutizes them.
    /// Providers without that initialized snapshot retain native setup fallback.
    fn libephemeris_default_data_directory(&self) -> Option<PathBuf> {
        None
    }

    /// Read an original OS key through this same owned environment. The default
    /// delegates scalar names to var_os and rejects unrepresentable names as a
    /// checked capability failure before any callback, never a fabricated miss.
    /// OS-aware providers may override this without changing their scalar API.
    fn var_os_key(
        &self,
        name: &OsStr,
    ) -> Result<Option<OsString>, crate::invocation_services::EnvironmentError> {
        let name = name
            .to_str()
            .ok_or(crate::invocation_services::EnvironmentError::EnvironmentKey)?;
        Ok(self.var_os(name))
    }

    /// Enumerate keys from the same effective mapping as `var_os`.
    /// Providers may be live; no cached snapshot or implicit process fallback is
    /// added. A getter-only provider reports its missing enumeration capability
    /// at the actual proxy-discovery stage; unused services perform no read.
    fn keys_os(&self) -> io::Result<Vec<OsString>> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "command environment has no key enumeration service",
        ))
    }

    /// Resolve an account home at the existing tilde-expansion stage.
    /// A provider that supplies no account service returns missing, so an absent
    /// HOME cannot accidentally consult the real user's passwd record.
    fn account_home(
        &self,
        _name: Option<&str>,
    ) -> Result<Option<OsString>, kerykeion_core::platform_home::HomeError> {
        Ok(None)
    }

    /// Query the same account owner with an original OS name. The default
    /// preserves scalar requests and real HomeError causes; a non-Unicode
    /// Some(name) is rejected before it can become None/current UID.
    fn account_home_os(
        &self,
        name: Option<&OsStr>,
    ) -> Result<Option<OsString>, crate::invocation_services::EnvironmentError> {
        let name = name
            .map(|name| {
                name.to_str()
                    .ok_or(crate::invocation_services::EnvironmentError::AccountName)
            })
            .transpose()?;
        self.account_home(name)
            .map_err(crate::invocation_services::EnvironmentError::Home)
    }

    /// Read the invocation's current directory when a command requests it.
    /// Missing service is an explicit I/O error; no real cwd fallback occurs.
    fn current_dir(&self) -> io::Result<PathBuf> {
        Err(io::Error::new(
            io::ErrorKind::NotFound,
            "command environment has no current directory service",
        ))
    }
}

/// Lazy UTC wall clock used at the existing command sampling stages.
pub trait CommandClock: Send + Sync {
    /// Read the current UTC instant; no read is made merely by installing it.
    fn now_utc(&self) -> chrono::DateTime<chrono::Utc>;
}

/// Optional explicit services for one synchronous command invocation.
///
/// An absent provider retains the existing host service. A supplied provider
/// owns every result, including missing values and failures. Frames do not
/// propagate automatically to independently spawned threads; callbacks may
/// explicitly invoke another command with the same owned service packet.
#[derive(Clone, Default)]
pub struct CommandServices {
    /// Environment/account/cwd provider, or the existing host environment.
    pub environment: Option<Arc<dyn CommandEnvironment>>,
    /// Lazy wall-time provider, or the existing host UTC clock.
    pub clock: Option<Arc<dyn CommandClock>>,
    /// Command file input provider, or the existing host byte reads.
    pub input: Option<Arc<dyn crate::invocation_io::CommandInput>>,
    /// Optional native GeoNames transport for this invocation. An absent owner
    /// uses the public HTTP endpoints; supplied transports own success and error
    /// results. Core retains request parameters, validation and cache policy.
    pub geonames_transport:
        Option<Arc<dyn kerykeion_core::subjects::location::GeonamesTransport + Send + Sync>>,
    /// Runtime integer primitive for the unbounded render slice option. None
    /// captures the valid standalone digit budget once for this invocation.
    pub integer_parser: Option<Arc<dyn CommandIntegerParser>>,
}

thread_local! {
    static CURRENT: RefCell<Option<Arc<CommandServices>>> = const { RefCell::new(None) };
}

/// Clone the service owner without retaining a thread-local borrow.
/// Every consumer invokes providers only after this function returns.
pub(crate) fn current() -> Option<Arc<CommandServices>> {
    CURRENT.with(|frame| frame.borrow().clone())
}

/// Restore the previous invocation before releasing the replaced provider owner.
struct Scope(Option<Arc<CommandServices>>);
impl Drop for Scope {
    fn drop(&mut self) {
        let removed = CURRENT.with(|frame| frame.replace(self.0.take()));
        drop(removed);
    }
}

/// Execute the existing dispatcher/delivery within an owned synchronous frame.
/// No TLS borrow spans the operation, provider callbacks, or frame destruction.
pub(crate) fn with_services<R>(services: Arc<CommandServices>, operation: impl FnOnce() -> R) -> R {
    let prior = CURRENT.with(|frame| frame.replace(Some(services)));
    let _scope = Scope(prior);
    operation()
}

/// Capture the current environment provider before executing any callback.
pub(crate) fn environment() -> Option<Arc<dyn CommandEnvironment>> {
    current().and_then(|frame| frame.environment.clone())
}

/// Read the selected current environment, never retrying an explicit miss.
pub(crate) fn var_os(name: &str) -> Option<OsString> {
    match environment() {
        Some(provider) => provider.var_os(name),
        None => std::env::var_os(name),
    }
}

/// Read one original OS key after cloning the current invocation owner. Only
/// an absent provider selects the process service; an owned capability failure,
/// miss or error is final. No frame borrow spans the callback or nested entry.
#[cfg(test)]
pub(crate) fn var_os_key(
    name: &OsStr,
) -> Result<Option<OsString>, crate::invocation_services::EnvironmentError> {
    match environment() {
        Some(provider) => provider.var_os_key(name),
        None => Ok(std::env::var_os(name)),
    }
}

/// Enumerate the same selected mapping after releasing the frame borrow.
/// An owned missing capability/error is final. Only an absent environment
/// provider selects current process keys; values are read separately by var_os.
#[cfg(test)]
pub(crate) fn keys_os() -> io::Result<Vec<OsString>> {
    match environment() {
        Some(provider) => provider.keys_os(),
        None => Ok(std::env::vars_os().map(|(key, _)| key).collect()),
    }
}

/// Preserve std::env::var's absent/non-Unicode distinction over the provider.
pub(crate) fn var(name: &str) -> Result<String, std::env::VarError> {
    var_os(name)
        .ok_or(std::env::VarError::NotPresent)?
        .into_string()
        .map_err(std::env::VarError::NotUnicode)
}

/// Resolve the selected checked account primitive at its original stage.
pub(crate) fn account_home(
    name: Option<&str>,
) -> Result<Option<OsString>, kerykeion_core::platform_home::HomeError> {
    match environment() {
        Some(provider) => provider.account_home(name),
        None => kerykeion_core::platform_home::directory(name),
    }
}

/// Resolve an original OS account name through the same selected invocation
/// provider, releasing the frame borrow first. Named capability failures remain
/// checked; only an absent provider selects the actual passwd primitive.
pub(crate) fn account_home_os(
    name: Option<&OsStr>,
) -> Result<Option<OsString>, crate::invocation_services::EnvironmentError> {
    match environment() {
        Some(provider) => provider.account_home_os(name),
        None => kerykeion_core::platform_home::directory_os(name)
            .map_err(crate::invocation_services::EnvironmentError::Home),
    }
}

/// Read cwd through the explicit provider or unchanged host primitive.
pub(crate) fn current_dir() -> io::Result<PathBuf> {
    match environment() {
        Some(provider) => provider.current_dir(),
        None => std::env::current_dir(),
    }
}

/// Sample the current clock only at the caller's original sampling position.
pub(crate) fn now_utc() -> chrono::DateTime<chrono::Utc> {
    match current().and_then(|frame| frame.clock.clone()) {
        Some(provider) => provider.now_utc(),
        None => chrono::Utc::now(),
    }
}

/// Capture only the configured timezone-path value through the same provider.
/// Missing means the existing native system path order; no process PYTHONTZPATH
/// is consulted after an explicit miss. TZif bytes remain a filesystem service.
pub(crate) fn timezone_paths() -> kerykeion_core::foundation::host_timezone::HostTimezonePaths {
    kerykeion_core::foundation::host_timezone::HostTimezonePaths::from_python_tzpath(
        var_os("PYTHONTZPATH").as_deref(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        collections::BTreeMap,
        sync::atomic::{AtomicU64, Ordering},
    };

    /// Immutable test environment; no process environment is changed.
    struct Environment(BTreeMap<String, OsString>);
    impl CommandEnvironment for Environment {
        fn var_os(&self, name: &str) -> Option<OsString> {
            self.0.get(name).cloned()
        }
    }

    /// Build a complete explicit provider whose absent entries stay absent.
    fn services(entries: &[(&str, OsString)]) -> Arc<CommandServices> {
        Arc::new(CommandServices {
            environment: Some(Arc::new(Environment(
                entries
                    .iter()
                    .map(|(k, v)| ((*k).to_owned(), v.clone()))
                    .collect(),
            ))),
            ..Default::default()
        })
    }

    /// Temporary directory used only for isolated profile-path lookup.
    struct Temp(PathBuf);
    impl Temp {
        fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let path = std::env::temp_dir().join(format!(
                "kerykeion-invocation-env-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed),
            ));
            std::fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// Actual public command entry uses one provider for format/store/backend.
    #[test]
    fn injected_environment_controls_format_store_and_default_libephemeris() {
        let temp = Temp::new();
        let store = temp.0.join("kerykeion/subjects");
        std::fs::create_dir_all(&store).unwrap();
        let file = store.join("owned.json");
        std::fs::write(&file, b"{}").unwrap();
        let data = temp.0.join("explicit-data.leb2");
        let frame = services(&[
            ("XDG_CONFIG_HOME", temp.0.clone().into_os_string()),
            ("KERYKEION_CLI_FORMAT", "json".into()),
            ("HOME", temp.0.clone().into_os_string()),
            ("KERYKEION_LEB_FILE", data.clone().into_os_string()),
        ]);
        let output = crate::run_command_with_services(
            &["info".into(), "literals".into()],
            true,
            frame.clone(),
        );
        assert_eq!(output.code, 0, "{}", output.stderr);
        serde_json::from_str::<serde_json::Value>(&output.stdout).expect("injected JSON format");
        let output = crate::run_command_with_services(
            &["subject".into(), "path".into(), "owned".into()],
            true,
            frame.clone(),
        );
        assert_eq!(output.code, 0, "{}", output.stderr);
        assert_eq!(output.stdout.trim(), file.to_str().unwrap());
        with_services(frame, || {
            // Metadata-only commands do not open the selected image. A later
            // calculating command must use this exact captured file and retain
            // its native error, rather than substituting a Swiss backend.
            let error = crate::engine_backend::CliBackend::for_current_request()
                .expect_err("the explicitly selected input file is absent");
            let expected =
                kerykeion_core::backend::libephemeris::LibEphemerisBackend::with_leb_file(
                    data.clone(),
                )
                .err()
                .expect("the same explicit native input is absent");
            assert_eq!(error.to_string(), expected.to_string());
            assert_eq!(
                crate::engine_backend::CliBackend::active_backend_label(),
                format!(
                    "{} (libephemeris)",
                    kerykeion_core::backend::libephemeris::BACKEND_ID
                )
            );
        });
        let output = crate::run_command_with_services(
            &["info".into(), "literals".into()],
            true,
            services(&[("KERYKEION_BACKEND", "owned-unknown-engine".into())]),
        );
        assert_eq!(output.code, crate::EXIT_INVALID_INPUT);
        assert!(output.stderr.contains("owned-unknown-engine"));
    }

    /// Explicit misses and nested/panicking callbacks never leak another frame.
    #[test]
    fn explicit_environment_misses_and_reentrant_callbacks_restore_the_frame() {
        struct Reentrant;
        impl CommandEnvironment for Reentrant {
            fn var_os(&self, name: &str) -> Option<OsString> {
                assert!(current().is_some()); // No thread-local borrow spans this callback.
                with_services(services(&[("owned", "inner".into())]), || {
                    assert_eq!(var("owned").unwrap(), "inner");
                });
                (name == "owned").then(|| "outer".into())
            }
        }
        let outer = Arc::new(CommandServices {
            environment: Some(Arc::new(Reentrant)),
            ..Default::default()
        });
        with_services(outer.clone(), || {
            assert_eq!(var("owned").unwrap(), "outer");
            with_services(services(&[]), || {
                assert!(var_os("HOME").is_none());
                assert!(crate::store_dir().is_err());
                assert!(current_dir().is_err());
            });
            let panic = std::panic::catch_unwind(|| {
                with_services(services(&[]), || panic!("owned unwind"));
            });
            assert!(panic.is_err());
            assert!(Arc::ptr_eq(&current().unwrap(), &outer));
            assert_eq!(var("owned").unwrap(), "outer");
        });
        assert!(current().is_none());
    }

    /// Existing default wrappers and parser provenance retain their own contract.
    #[test]
    fn default_command_wrapper_keeps_version_and_parser_outcomes() {
        let args = vec!["--version".to_owned()];
        let original = crate::run_command(&args, true);
        let explicit =
            crate::run_command_with_services(&args, true, Arc::new(CommandServices::default()));
        assert_eq!(
            (original.code, original.stdout, original.stderr),
            (explicit.code, explicit.stdout, explicit.stderr)
        );
        let (outcome, parser_action) = crate::run_console_command_with_services(
            &args,
            true,
            services(&[("KERYKEION_BACKEND", "invalid-but-help-bypasses".into())]),
        );
        assert_eq!(outcome.code, 0);
        assert!(parser_action);

        // This actual location route remains owned/fake-only: no HTTP or cache
        // writes. Failed lookup observes credentials only after configuration.
        struct Sealed(std::sync::Mutex<Option<String>>);
        impl kerykeion_core::subjects::location::GeonamesTransport for Sealed {
            fn search_city(
                &self,
                _: &kerykeion_core::subjects::location::CitySearchQuery,
            ) -> Result<serde_json::Value, kerykeion_core::subjects::location::TransportError>
            {
                panic!("coordinate-only route must not search a city");
            }
            fn timezone_for(
                &self,
                query: &kerykeion_core::subjects::location::TimezoneQuery,
            ) -> Result<serde_json::Value, kerykeion_core::subjects::location::TransportError>
            {
                *self.0.lock().unwrap() = Some(query.username.clone());
                Err(kerykeion_core::subjects::location::TransportError::new(
                    "owned sealed transport",
                ))
            }
        }
        let temp = Temp::new();
        let cache = temp.0.join("cache");
        let transport = Sealed(std::sync::Mutex::new(None));
        with_services(
            services(&[
                ("KERYKEION_GEONAMES_USERNAME", "owned-user".into()),
                (
                    "KERYKEION_GEONAMES_CACHE_NAME",
                    cache.clone().into_os_string(),
                ),
            ]),
            || {
                let client =
                    kerykeion_core::subjects::location::FetchGeonames::new_with_environment(
                        "",
                        "",
                        "owned-user",
                        30,
                        None,
                        &transport,
                        &|key| var(key).ok(),
                    );
                assert_eq!(
                    client.cache_store_name(),
                    kerykeion_core::subjects::location::cache_store_name(&cache, 30).as_path()
                );
                let result = crate::environment_consumers::resolve_online_location(
                    kerykeion_core::subjects::location::LocationLookup {
                        lat: Some(0.),
                        lng: Some(0.),
                        online: true,
                        suppress_geonames_warning: true,
                        ..Default::default()
                    },
                    &transport,
                );
                assert!(result.is_err());
            },
        );
        assert_eq!(transport.0.lock().unwrap().as_deref(), Some("owned-user"));
        assert!(
            !cache.exists(),
            "failed transport must not write the owned cache"
        );
    }
}

#[cfg(all(test, unix))]
mod os_input_tests {
    use super::*;
    use crate::invocation_services::EnvironmentError;
    use std::{
        os::unix::ffi::{OsStrExt, OsStringExt},
        sync::atomic::{AtomicUsize, Ordering},
    };

    struct Owned {
        scalar: Arc<AtomicUsize>,
        raw: Arc<AtomicUsize>,
    }
    impl CommandEnvironment for Owned {
        fn var_os(&self, name: &str) -> Option<OsString> {
            assert_eq!(name, "scalar");
            self.scalar.fetch_add(1, Ordering::Relaxed);
            None
        }
        fn var_os_key(&self, name: &OsStr) -> Result<Option<OsString>, EnvironmentError> {
            assert_eq!(name.as_bytes(), b"key\xff");
            self.raw.fetch_add(1, Ordering::Relaxed);
            with_services(Arc::new(CommandServices::default()), || {
                assert!(environment().is_none())
            });
            Ok(Some(OsString::from_vec(b"value\xfe".to_vec())))
        }
        fn account_home(
            &self,
            name: Option<&str>,
        ) -> Result<Option<OsString>, kerykeion_core::platform_home::HomeError> {
            assert_eq!(name, Some("scalar"));
            self.scalar.fetch_add(1, Ordering::Relaxed);
            Ok(None)
        }
        fn account_home_os(
            &self,
            name: Option<&OsStr>,
        ) -> Result<Option<OsString>, EnvironmentError> {
            assert_eq!(name.unwrap().as_bytes(), b"account\xff");
            self.raw.fetch_add(1, Ordering::Relaxed);
            with_services(Arc::new(CommandServices::default()), || {
                assert!(environment().is_none())
            });
            Err(EnvironmentError::Home(
                kerykeion_core::platform_home::HomeError::Io(io::Error::from_raw_os_error(13)),
            ))
        }
    }

    /// Raw services observe the selected live provider after the frame borrow
    /// ends. Nested invocations restore it, and scalar APIs retain their calls.
    #[test]
    fn raw_os_input_dispatch_preserves_owner_and_reentrancy() {
        let scalar = Arc::new(AtomicUsize::new(0));
        let raw = Arc::new(AtomicUsize::new(0));
        let owner = Arc::new(Owned {
            scalar: scalar.clone(),
            raw: raw.clone(),
        });
        with_services(
            Arc::new(CommandServices {
                environment: Some(owner),
                ..Default::default()
            }),
            || {
                assert_eq!(scalar.load(Ordering::Relaxed), 0);
                assert_eq!(raw.load(Ordering::Relaxed), 0);
                assert_eq!(
                    var_os_key(OsStr::from_bytes(b"key\xff"))
                        .unwrap()
                        .unwrap()
                        .as_bytes(),
                    b"value\xfe"
                );
                let error = account_home_os(Some(OsStr::from_bytes(b"account\xff"))).unwrap_err();
                assert!(
                    matches!(error, EnvironmentError::Home(kerykeion_core::platform_home::HomeError::Io(error)) if error.raw_os_error() == Some(13))
                );
                assert_eq!(var_os("scalar"), None);
                assert_eq!(account_home(Some("scalar")).unwrap(), None);
                assert_eq!(raw.load(Ordering::Relaxed), 2);
                assert_eq!(scalar.load(Ordering::Relaxed), 2);
            },
        );
    }

    struct UnicodeOnly(Arc<AtomicUsize>);
    impl CommandEnvironment for UnicodeOnly {
        fn var_os(&self, _: &str) -> Option<OsString> {
            self.0.fetch_add(1, Ordering::Relaxed);
            None
        }
        fn account_home(
            &self,
            name: Option<&str>,
        ) -> Result<Option<OsString>, kerykeion_core::platform_home::HomeError> {
            assert_eq!(name, Some("scalar"));
            self.0.fetch_add(1, Ordering::Relaxed);
            Ok(None)
        }
    }

    /// An old provider keeps ordinary misses and an explicit unsupported raw
    /// domain. No raw name becomes a missing value or current-UID query.
    #[test]
    fn unicode_only_os_input_keeps_checked_capability() {
        let calls = Arc::new(AtomicUsize::new(0));
        with_services(
            Arc::new(CommandServices {
                environment: Some(Arc::new(UnicodeOnly(calls.clone()))),
                ..Default::default()
            }),
            || {
                assert!(matches!(
                    var_os_key(OsStr::from_bytes(b"key\xff")),
                    Err(EnvironmentError::EnvironmentKey)
                ));
                assert!(matches!(
                    account_home_os(Some(OsStr::from_bytes(b"account\xff"))),
                    Err(EnvironmentError::AccountName)
                ));
                assert_eq!(calls.load(Ordering::Relaxed), 0);
                assert_eq!(var_os_key(OsStr::new("scalar")).unwrap(), None);
                assert_eq!(account_home_os(Some(OsStr::new("scalar"))).unwrap(), None);
                assert_eq!(calls.load(Ordering::Relaxed), 2);
            },
        );
    }
}
