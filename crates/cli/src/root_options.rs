//! Standalone root backend inputs over the existing invocation environment.
//!
//! Parsing is performed by the root scanner before command admission. The
//! resulting environment overlay lasts only through the admitted command and
//! never changes the process.

use crate::invocation_services::{self, CommandEnvironment};
use crate::{Outcome, PresentationProfile};
use std::{ffi::OsString, io, path::PathBuf, sync::Arc};

/// Recognized inputs, including reserved values that produce explicit errors.
pub(crate) const BACKEND_CHOICES: [&str; 3] = ["swiss", "moshier", "libephemeris"];

/// One approved root option declaration shared with standalone help/admission.
pub(crate) struct BackendOption {
    /// Long spelling; its underscore-normalized tail is the default metavar.
    pub name: &'static str,
    /// Original help text, without an inferred platform or data guarantee.
    pub help: &'static str,
}

/// Backend and data inputs in their original parser declaration order.
pub(crate) const BACKEND_OPTIONS: [BackendOption; 3] = [
    BackendOption {
        name: "--backend",
        help: "Select LibEphemeris, the only supported engine.",
    },
    BackendOption {
        name: "--ephe-path",
        help: "Legacy search path. No data is downloaded.",
    },
    BackendOption {
        name: "--leb-file",
        help: "Existing LEB image for an explicit --backend libephemeris selection.",
    },
];

/// Selection action after the original backend/file compatibility checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BackendAction {
    /// Keep the currently configured engine when no explicit mode is selected.
    Unchanged,
    /// Reserved file-based engine selection.
    Swiss,
    /// Reserved analytical engine selection.
    Moshier,
    /// Bind the explicitly supplied native LEB image.
    LibEphemeris,
}

/// Resolve the backend/file branch in order, reading each input only as needed.
/// Path presence and path application remain at their surrounding stages.
/// Errors use the caller's current exception owner and never select a fallback.
fn backend_action<E>(
    is_leb: impl FnOnce() -> Result<bool, E>,
    has_file: impl FnOnce() -> Result<bool, E>,
    is_moshier: impl FnOnce() -> Result<bool, E>,
    is_swiss: impl FnOnce() -> Result<bool, E>,
    invalid: impl Fn(&'static str) -> Result<E, E>,
) -> Result<BackendAction, E> {
    if is_leb()? {
        if !has_file()? {
            return Err(invalid("--backend libephemeris requires --leb-file")?);
        }
        Ok(BackendAction::LibEphemeris)
    } else if has_file()? {
        Err(invalid("--leb-file requires --backend libephemeris")?)
    } else if is_moshier()? {
        Ok(BackendAction::Moshier)
    } else if is_swiss()? {
        Ok(BackendAction::Swiss)
    } else {
        Ok(BackendAction::Unchanged)
    }
}

/// Private channel distinguishing a verbatim CLI path from host env discovery.
/// In particular, an explicit empty string must reach the native setter instead
/// of selecting HOME's conventional directory or a trimmed environment value.
pub(crate) const EXPLICIT_EPHE_PATH: &str = "KERYKEION_CLI_EXPLICIT_EPHE_PATH";

/// Source mode for this CLI invocation, separate from the neutral engine enum.
/// Only LibEphemeris is available in the standard executable.
pub(crate) const EXPLICIT_SOURCE: &str = "KERYKEION_CLI_EXPLICIT_SOURCE";

/// Verbatim file already selected by the root LEB action, excluding discovery.
pub(crate) const EXPLICIT_LEB_FILE: &str = "KERYKEION_CLI_EXPLICIT_LEB_FILE";

/// Read an internal root-option channel only from the retained provider.
/// No frame/provider means absent, even if the real process has a same-named
/// variable. The cloned provider is detached from TLS before its callback runs.
pub(crate) fn private_value(name: &str) -> Option<OsString> {
    invocation_services::environment().and_then(|provider| provider.var_os(name))
}

/// Preserve compatibility refusals separately from an actual native constructor.
/// Both carry their original typed cause; native exception classification must
/// not confuse an adapter's io_error with an ordinary Python OSError.
#[derive(Debug)]
pub(super) enum ConfigurationError {
    /// Original backend/file compatibility refusal before construction.
    Input(kerykeion_core::foundation::error::KerykeionError),
    /// Native constructor or path setter failure before the handler.
    Native(kerykeion_core::foundation::error::KerykeionError),
    /// The selected LEB path needs explicitly unavailable local SPK registration.
    NotImplemented(&'static str),
}
impl std::fmt::Display for ConfigurationError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Input(error) | Self::Native(error) => std::fmt::Display::fmt(error, formatter),
            Self::NotImplemented(message) => formatter.write_str(message),
        }
    }
}
impl ConfigurationError {
    /// Reuse the current diagnostic writer with the correct exception category.
    pub(super) fn outcome(self, traceback: bool) -> Outcome {
        match self {
            Self::Input(error) => crate::help::fail_with(&error, traceback),
            Self::Native(error) => crate::help::fail_native_constructor(&error, traceback),
            error @ Self::NotImplemented(_) => {
                crate::help::fail_with_code(&error, traceback, crate::EXIT_UNEXPECTED)
            }
        }
    }
}

/// Backend request for the command gate after root configuration.
/// A no-op retains the request already read for vendor admission. Configuration
/// and path actions instead require the current overlaid value at the gate;
/// actual backend construction always performs its own later live read.
pub(super) enum BackendGateRequest {
    /// Original request when no preprocessing or root action intervened.
    Retained(Option<String>),
    /// Read the current provider after preprocessing or a root action.
    Current,
}
impl BackendGateRequest {
    /// Obtain the gate operand without repeating an unchanged preflight read.
    /// Current requests preserve the existing Unicode/absence treatment; this
    /// does not cache the separate request used when constructing a backend.
    pub(super) fn read(self) -> Option<String> {
        match self {
            Self::Retained(request) => request,
            Self::Current => invocation_services::var("KERYKEION_BACKEND").ok(),
        }
    }
}

/// Apply a root path before the handler. Preserve native validation for
/// empty paths, NUL bytes and excessive length. LEB keeps its bound
/// image, skips an equal retained path, and shares the live local-SPK decision.
/// Directory enumeration is a host primitive, not a second data loader; missing
/// or unreadable directories and empty paths remain admitted. No files are
/// created/downloaded and paths have no physical units.
#[cfg(test)]
fn apply_path(
    kind: kerykeion_core::backend::engine_selection::EngineKind,
    path: &str,
    previous: impl FnOnce() -> Option<OsString>,
) -> Result<(), ConfigurationError> {
    apply_path_with_owner(kind, path, previous, &mut None)
}

/// Apply the same root path decision before sharing an admitted native owner.
/// A selected Skyfield owner uses the producer's existing best-effort minor-SPK
/// scanner directly in its actual registry. Other modes retain their refusal;
/// the selected main image is never replaced. An environment-only owner is
/// acquired only after the existing unequal/truth/directory/BSP checks pass.
fn apply_path_with_owner(
    kind: kerykeion_core::backend::engine_selection::EngineKind,
    path: &str,
    previous: impl FnOnce() -> Option<OsString>,
    owner: &mut Option<kerykeion_core::backend::libephemeris::LibEphemerisBackend>,
) -> Result<(), ConfigurationError> {
    if kind != kerykeion_core::backend::engine_selection::EngineKind::LibEphemeris {
        return kerykeion_core::backend::engine_selection::require_served_engine(kind)
            .map(|_| ())
            .map_err(ConfigurationError::Input);
    }
    if previous().as_deref() == Some(std::ffi::OsStr::new(path)) {
        return Ok(());
    }
    let found =
        kerykeion_core::backend::session::paths::local_spk_present::<std::convert::Infallible>(
            || Ok(!path.is_empty()),
            || Ok(std::path::Path::new(path).is_dir()),
            || {
                Ok(std::fs::read_dir(path).is_ok_and(|entries| {
                    entries
                        .filter_map(Result::ok)
                        .any(|entry| entry.file_name().as_encoded_bytes().ends_with(b".bsp"))
                }))
            },
        )
        .unwrap_or_else(|never| match never {});
    if found {
        if owner.is_none()
            && private_value(EXPLICIT_LEB_FILE).is_none()
            && let Some(env) = crate::engine_backend::CliBackend::skyfield_setup(
                invocation_services::var(kerykeion_core::backend::libephemeris::LEB_MODE_ENV).ok(),
            )
        {
            *owner = Some(
                kerykeion_core::backend::libephemeris::LibEphemerisBackend::with_discovered_cumulative_setup_in(
                    crate::engine_backend::CliBackend::discovery_options(&env)
                        .map_err(ConfigurationError::Input)?,
                    &env,
                )
                .map_err(ConfigurationError::Native)?,
            );
        }
        if let Some(owner) = owner.as_mut() {
            let mut registry = kerykeion_core::backend::libephemeris::LocalSpkRegistry::default();
            if registry
                .discover_attached(owner, std::path::Path::new(path))
                .map_err(ConfigurationError::Native)?
            {
                return Ok(());
            }
        }
        Err(ConfigurationError::NotImplemented(
            kerykeion_core::backend::session::paths::LOCAL_SPK_UNAVAILABLE,
        ))
    } else {
        Ok(())
    }
}

/// Original optional strings from the three root declarations; no path coercion.
#[derive(Default)]
pub(super) struct BackendOptions {
    backend: Option<String>,
    ephe_path: Option<String>,
    leb_file: Option<String>,
}

impl BackendOptions {
    /// Match only declared value-taking root names or their unique long prefix.
    /// Boolean/actions remain owned by the existing root scanner. Bare `--` and
    /// unknown names do not match; all three declaration prefixes are disjoint.
    pub(super) fn name(token: &str) -> Option<&'static str> {
        let name = token.split_once('=').map_or(token, |(name, _)| name);
        (name.starts_with("--") && name.len() > 2)
            .then(|| {
                BACKEND_OPTIONS
                    .iter()
                    .find(|option| option.name.starts_with(name))
            })
            .flatten()
            .map(|option| option.name)
    }

    /// Consume one original scalar operand, preserving equals/empty/last-wins.
    /// Option-shaped following tokens refuse before a later help/version action;
    /// negative numeric operands use the existing interpreter-specific classifier.
    /// Only backend values have choices, checked before any command is admitted.
    pub(super) fn take(
        &mut self,
        argv: &[String],
        index: &mut usize,
        name: &'static str,
        profile: PresentationProfile,
    ) -> Result<(), Outcome> {
        let value = if let Some((_, value)) = argv[*index].split_once('=') {
            value.to_owned()
        } else {
            let next = argv.get(*index + 1).filter(|value| {
                value.as_str() != "--" && !crate::dispatch::root_optional(value, profile)
            });
            let Some(value) = next else {
                return Err(crate::help::root_parser_error(
                    &format!("argument {name}: expected one argument"),
                    profile,
                ));
            };
            *index += 1;
            value.clone()
        };
        if name == "--backend" && !BACKEND_CHOICES.contains(&value.as_str()) {
            let choices = BACKEND_CHOICES.join(", ");
            return Err(crate::help::root_parser_error(
                &format!(
                    "argument {name}: invalid choice: {} (choose from {choices})",
                    crate::help::py_repr(&value)
                ),
                profile,
            ));
        }
        match name {
            "--backend" => self.backend = Some(value),
            "--ephe-path" => self.ephe_path = Some(value),
            "--leb-file" => self.leb_file = Some(value),
            _ => unreachable!("only declared root options are consumed"),
        }
        Ok(())
    }

    /// Execute the admitted command under the selected environment overlay.
    /// Truthy file selection and None-only path presence retain their app order.
    /// No callback or provider drop runs under an invocation TLS borrow. Nested
    /// commands restore this frame and the outer frame even during unwinding.
    /// Missing required LEB input retains its invalid-configuration text except
    /// for explicit Skyfield/Horizons, which admit their captured native setup.
    /// Explicit LEB files are admitted before the handler and retained through
    /// it; their constructor failures retain native classification and cause.
    /// Apply a present path next, including empty strings, before the handler.
    /// Native setter errors and the LEB SPK refusal keep their original category.
    /// Later calculating commands share this exact native owner only within the
    /// same invocation frame. Nested frames retain their own selection and data
    /// admission; no mutable native borrow spans command callbacks or tracing.
    #[cfg(test)]
    pub(super) fn configured<R>(
        &self,
        command: impl FnOnce() -> R,
    ) -> Result<R, ConfigurationError> {
        self.configured_with_warning_output(None, |_| command())
    }

    /// Preserve the same root action with a borrowed live warning destination.
    /// Canonical malformed configuration warns before construction; configured
    /// warning errors/output failures still prevent entering the command.
    /// A no-file vendor action then captures its raw home default before owner
    /// construction; explicit files and non-vendor actions do not require it.
    /// Pass the gate its preflight request only when no root action or vendor
    /// preprocessing intervenes; configured commands read their current overlay.
    pub(super) fn configured_with_warning_output<R>(
        &self,
        output: Option<&dyn crate::warning_output::WarningOutput>,
        command: impl FnOnce(BackendGateRequest) -> R,
    ) -> Result<R, ConfigurationError> {
        let initial_request = self
            .backend
            .is_none()
            .then(|| invocation_services::var("KERYKEION_BACKEND").ok());
        let selected_leb = self.backend.as_deref() == Some("libephemeris")
            || initial_request.as_ref().is_some_and(|request| {
                matches!(
                    kerykeion_core::backend::engine_selection::resolve_engine(request.as_deref()),
                    Ok(kerykeion_core::backend::engine_selection::EngineKind::LibEphemeris)
                )
            });
        let has_file = self
            .leb_file
            .as_deref()
            .is_some_and(|value| !value.is_empty());
        if selected_leb {
            let configured =
                || self.configured_after_dotenv(has_file, || command(BackendGateRequest::Current));
            return if has_file {
                crate::vendor_config::with_dotenv(output, configured)
            } else {
                crate::vendor_config::with_dotenv_and_default(output, configured)
            }
            .map_err(ConfigurationError::Input)?;
        }
        let gate_request = if self.ephe_path.is_none() && !has_file {
            initial_request.map_or(BackendGateRequest::Current, BackendGateRequest::Retained)
        } else {
            BackendGateRequest::Current
        };
        self.configured_after_dotenv(has_file, || command(gate_request))
    }

    /// Apply the explicit root action after vendor preprocessing. The outer
    /// gate hands the command its retained request when appropriate.
    /// Path and default callbacks run before the setter.
    fn configured_after_dotenv<R>(
        &self,
        has_file: bool,
        command: impl FnOnce() -> R,
    ) -> Result<R, ConfigurationError> {
        if self.backend.is_none() && self.ephe_path.is_none() && !has_file {
            return Ok(command());
        }
        let native_setup = if self.backend.as_deref() == Some("libephemeris") && !has_file {
            crate::engine_backend::CliBackend::setup_without_leb_file(
                invocation_services::var(kerykeion_core::backend::libephemeris::LEB_MODE_ENV).ok(),
            )
        } else {
            None
        };
        let action = backend_action(
            || Ok(self.backend.as_deref() == Some("libephemeris")),
            || Ok(has_file || native_setup.is_some()),
            || Ok(self.backend.as_deref() == Some("moshier")),
            || Ok(self.backend.as_deref() == Some("swiss")),
            |message| {
                Ok(ConfigurationError::Input(
                    kerykeion_core::foundation::error::KerykeionError::InvalidConfiguration(
                        message.into(),
                    ),
                ))
            },
        )?;
        let selected = match action {
            BackendAction::Unchanged => None,
            BackendAction::Swiss => Some("swiss"),
            BackendAction::Moshier => Some("moshier"),
            BackendAction::LibEphemeris => Some("libephemeris"),
        };
        let frame = invocation_services::current();
        let mut services = frame.as_deref().cloned().unwrap_or_default();
        services.environment = Some(Arc::new(Environment {
            prior: services.environment.clone(),
            backend: selected
                .map(|name| OsString::from(if name == "moshier" { "swiss" } else { name })),
            source: selected.map(OsString::from),
            ephe_path: self.ephe_path.as_ref().map(OsString::from),
            leb_file: self
                .leb_file
                .as_ref()
                .filter(|_| action == BackendAction::LibEphemeris && has_file)
                .map(OsString::from),
        }));
        let services = Arc::new(services);
        invocation_services::with_services(services.clone(), || {
            // Admit the actual selected local owner before even an info handler.
            // Retain it through that handler without replacing a failed setup.
            let mut owner = if let Some(env) = native_setup {
                Some(
                    kerykeion_core::backend::libephemeris::LibEphemerisBackend::with_discovered_cumulative_setup_in(
                        crate::engine_backend::CliBackend::discovery_options(&env)
                        .map_err(ConfigurationError::Input)?,
                        &env,
                    )
                    .map_err(ConfigurationError::Native)?,
                )
            } else if action == BackendAction::LibEphemeris {
                Some(
                    kerykeion_core::backend::libephemeris::LibEphemerisBackend::with_leb_file(
                        PathBuf::from(self.leb_file.as_ref().unwrap()),
                    )
                    .map_err(ConfigurationError::Native)?,
                )
            } else {
                None
            };
            if let Some(path) = self.ephe_path.as_deref() {
                let raw = invocation_services::var("KERYKEION_BACKEND").ok();
                let kind =
                    kerykeion_core::backend::engine_selection::resolve_engine(raw.as_deref())
                        .and_then(kerykeion_core::backend::engine_selection::require_served_engine)
                        .map_err(ConfigurationError::Input)?;
                apply_path_with_owner(
                    kind,
                    path,
                    || {
                        frame
                            .as_ref()
                            .and_then(|frame| frame.environment.as_ref())
                            .and_then(|prior| prior.var_os(EXPLICIT_EPHE_PATH))
                    },
                    &mut owner,
                )?;
            }
            Ok(match owner {
                Some(mut owner) => {
                    owner
                        .prepare_shared_configuration()
                        .map_err(ConfigurationError::Native)?;
                    crate::engine_backend::with_libephemeris_owner(&services, owner, command)
                }
                None => command(),
            })
        })
    }
}

/// Override only actual root values; delegate every other host primitive once.
/// A retained explicit provider's missing result stays missing; host fallback is
/// used only when the original invocation had no environment provider.
struct Environment {
    prior: Option<Arc<dyn CommandEnvironment>>,
    backend: Option<OsString>,
    source: Option<OsString>,
    ephe_path: Option<OsString>,
    leb_file: Option<OsString>,
}
impl CommandEnvironment for Environment {
    fn libephemeris_canonical_precision(&self) -> Option<String> {
        self.prior
            .as_ref()
            .and_then(|prior| prior.libephemeris_canonical_precision())
    }
    fn libephemeris_canonical_data_directory(&self) -> Option<String> {
        self.prior
            .as_ref()
            .and_then(|prior| prior.libephemeris_canonical_data_directory())
    }
    fn libephemeris_default_data_directory(&self) -> Option<PathBuf> {
        self.prior
            .as_ref()
            .and_then(|prior| prior.libephemeris_default_data_directory())
    }
    fn var_os(&self, name: &str) -> Option<OsString> {
        if name == EXPLICIT_LEB_FILE
            && self.source.as_deref() == Some(std::ffi::OsStr::new("libephemeris"))
        {
            // An explicit no-file native setup replaces an outer file action.
            return self.leb_file.clone();
        }
        let private = match name {
            EXPLICIT_SOURCE => Some(self.source.as_ref()),
            EXPLICIT_EPHE_PATH => Some(self.ephe_path.as_ref()),
            EXPLICIT_LEB_FILE => Some(self.leb_file.as_ref()),
            _ => None,
        };
        if let Some(selected) = private {
            return selected
                .cloned()
                .or_else(|| self.prior.as_ref().and_then(|prior| prior.var_os(name)));
        }
        let selected = match name {
            "KERYKEION_BACKEND" => self.backend.as_ref(),
            "KERYKEION_EPHE_PATH" => self.ephe_path.as_ref(),
            "KERYKEION_LEB_FILE" => self.leb_file.as_ref(),
            _ => None,
        };
        selected.cloned().or_else(|| match &self.prior {
            Some(prior) => prior.var_os(name),
            None => std::env::var_os(name),
        })
    }
    fn account_home(
        &self,
        name: Option<&str>,
    ) -> Result<Option<OsString>, kerykeion_core::platform_home::HomeError> {
        match &self.prior {
            Some(prior) => prior.account_home(name),
            None => kerykeion_core::platform_home::directory(name),
        }
    }
    fn current_dir(&self) -> io::Result<PathBuf> {
        match &self.prior {
            Some(prior) => prior.current_dir(),
            None => std::env::current_dir(),
        }
    }
}

#[cfg(test)]
mod tests;
