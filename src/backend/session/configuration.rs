//! Typed configuration for the shared public ephemeris facade.
//!
//! Native owners retain their selected engine and data. This module only admits
//! declared session options and resolves per-call flags/configuration; it never
//! opens an engine, reads host objects or computes an astronomical position.

use crate::configuration::settings::DEFAULT_SIDEREAL_MODE;
use crate::foundation::enums::ZodiacType;
use crate::foundation::systems::{Perspective, SiderealMode};

static SESSION_SCOPE: (
    std::sync::Mutex<Option<std::thread::ThreadId>>,
    std::sync::Condvar,
) = (std::sync::Mutex::new(None), std::sync::Condvar::new());

/// One serialized application session on the calling thread.
///
/// A callback cannot start an inner session that would reset the outer
/// calculation's sidereal or observer configuration. Other threads wait for
/// the current calculation to finish. The backend owns its own file lifetime.
pub struct SessionScope {
    thread: std::thread::ThreadId,
}

impl SessionScope {
    /// Refuse same-thread owner mutation while a calculation scope is open.
    /// Other threads wait for that existing scope to finish. No additional
    /// lifecycle counter or Python runtime state is maintained.
    pub fn check_lifecycle_mutation() -> crate::Result<()> {
        Self::enter_lifecycle_mutation().map(drop)
    }

    /// Serialize lifecycle changes with calculation scopes until the owner is
    /// updated. A callback on the active thread receives the lifecycle error.
    ///
    /// # Errors
    /// Returns a runtime error on reentry or unavailable synchronization.
    pub fn enter_lifecycle_mutation() -> crate::Result<Self> {
        Self::acquire("Cannot change ephemeris lifecycle during subject execution.")
    }

    /// Acquire the application session before configuring any backend.
    ///
    /// # Errors
    /// Returns the public runtime error for a nested session on the same
    /// thread, or for unavailable session synchronization.
    pub fn enter() -> crate::Result<Self> {
        Self::acquire(
            "Nested ephemeris_session is not supported: an inner session's cleanup would reset the sidereal/topocentric state configured by the outer session. Exit the outer session before building subjects or calling other factories.",
        )
    }

    /// Serialize a public read with session configuration and cleanup.
    ///
    /// A read on the thread already holding the session uses its existing
    /// lease. Other callers acquire a lease for the duration of the read.
    ///
    /// # Errors
    /// Returns a runtime error when session synchronization is unavailable.
    pub fn enter_read() -> crate::Result<Option<Self>> {
        Self::acquire_scope(None)
    }

    fn acquire(reentry_error: &str) -> crate::Result<Self> {
        Self::acquire_scope(Some(reentry_error))
            .map(|scope| scope.expect("exclusive scope rejects same-thread reentry"))
    }

    fn acquire_scope(reentry_error: Option<&str>) -> crate::Result<Option<Self>> {
        let thread = std::thread::current().id();
        let unavailable = || {
            crate::KerykeionError::OperationFailed(
                "ephemeris session synchronization is unavailable".into(),
            )
        };
        let mut current = SESSION_SCOPE.0.lock().map_err(|_| unavailable())?;
        loop {
            match *current {
                Some(owner) if owner == thread => {
                    return match reentry_error {
                        Some(message) => {
                            Err(crate::KerykeionError::OperationFailed(message.into()))
                        }
                        None => Ok(None),
                    };
                }
                Some(_) => current = SESSION_SCOPE.1.wait(current).map_err(|_| unavailable())?,
                None => {
                    *current = Some(thread);
                    return Ok(Some(Self { thread }));
                }
            }
        }
    }
}

impl Drop for SessionScope {
    fn drop(&mut self) {
        let mut current = SESSION_SCOPE
            .0
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if *current == Some(self.thread) {
            *current = None;
            SESSION_SCOPE.1.notify_one();
        }
    }
}

/// Public session options captured from their declared fields at entry.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SessionConfiguration {
    /// Tropical or Sidereal; absence leaves the native flag choice unchanged.
    pub zodiac_type: Option<String>,
    /// Named sidereal frame; USER uses both explicit reference parameters.
    pub sidereal_mode: Option<String>,
    /// USER reference epoch, in Julian days.
    pub custom_ayanamsa_t0: Option<f64>,
    /// USER offset at the reference epoch, in degrees.
    pub custom_ayanamsa_ayan_t0: Option<f64>,
    /// Public observer/center convention.
    pub perspective_type: Option<String>,
    /// East longitude, north latitude and altitude in metres.
    pub topo: Option<(f64, f64, f64)>,
}

/// Sidereal selection consumed by the existing native adapter.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SiderealSelection {
    /// An explicit native mode and its stored USER reference values.
    Raw(i32, f64, f64),
    /// A public named frame, with optional USER Julian-day/degree parameters.
    Named(SiderealMode, Option<f64>, Option<f64>),
}

/// Typed configuration retained by the same public native owner.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FacadeConfiguration {
    /// The active public session; reset clears it without changing the engine.
    pub active: Option<SessionConfiguration>,
    /// Most recently selected sidereal frame, applied by the same native owner.
    pub sidereal: Option<SiderealSelection>,
    /// Most recently selected observer, in degrees/degrees/metres.
    pub observer: Option<(f64, f64, f64)>,
    sidereal_updated_in_session: bool,
    observer_updated_in_session: bool,
}

/// Complete per-call native configuration after public flag precedence.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PositionConfiguration {
    /// Opaque caller flag word; absence leaves the adapter's public default.
    pub flags: Option<i32>,
    /// A convenience frame override; absent means the raw flags choose it.
    pub zodiac: Option<ZodiacType>,
    /// A convenience center override; absent means the raw flags choose it.
    pub perspective: Option<Perspective>,
    /// Sidereal selection for this call only.
    pub sidereal: Option<SiderealSelection>,
    /// Observer for this call only, in degrees/degrees/metres.
    pub observer: Option<(f64, f64, f64)>,
}

const PERSPECTIVES: &[&str] = &[
    "Apparent Geocentric",
    "True Geocentric",
    "Heliocentric",
    "Topocentric",
    "Barycentric",
    "Selenocentric",
    "Mercurycentric",
    "Venuscentric",
    "Marscentric",
    "Jupitercentric",
    "Saturncentric",
];

impl SessionConfiguration {
    /// Select the built-in ayanamsa if a sidereal session omits its mode.
    ///
    /// Explicit nonempty modes and other zodiac frames retain their values.
    pub fn apply_default_sidereal_mode(&mut self) {
        if self.zodiac_type.as_deref() == Some("Sidereal")
            && self.sidereal_mode.as_deref().is_none_or(str::is_empty)
        {
            self.sidereal_mode = Some(DEFAULT_SIDEREAL_MODE.as_str().to_owned());
        }
    }

    /// Check public names and the required USER/observer data.
    ///
    /// `require_topo` is true for session admission; a per-call query may obtain
    /// its observer from the owning session instead. Invalid names and absent
    /// required fields return the existing public ValueError diagnostic.
    pub fn validate(&self, require_topo: bool) -> Result<(), String> {
        validate_configuration(
            self.zodiac_type.as_deref(),
            self.sidereal_mode.as_deref(),
            self.custom_ayanamsa_t0,
            self.custom_ayanamsa_ayan_t0,
            self.perspective_type.as_deref(),
            self.topo,
            require_topo,
        )
    }
}

/// Validate borrowed declared values without allocating an intermediate model.
fn validate_configuration(
    zodiac: Option<&str>,
    mode: Option<&str>,
    epoch: Option<f64>,
    offset: Option<f64>,
    perspective: Option<&str>,
    topo: Option<(f64, f64, f64)>,
    require_topo: bool,
) -> Result<(), String> {
    if let Some(value) = zodiac
        && !matches!(value, "Tropical" | "Sidereal")
    {
        return Err(format!(
            "Unknown zodiac_type {}: expected 'Tropical', 'Sidereal', or None.",
            crate::foundation::utilities::python_repr_str(value)
        ));
    }
    if let Some(value) = perspective
        && !PERSPECTIVES.contains(&value)
    {
        let expected = PERSPECTIVES
            .iter()
            .map(|value| crate::foundation::utilities::python_repr_str(value))
            .collect::<Vec<_>>()
            .join(", ");
        return Err(format!(
            "Unknown perspective_type {}: expected one of {expected}, or None.",
            crate::foundation::utilities::python_repr_str(value)
        ));
    }
    if mode == Some("USER") {
        let (Some(epoch), Some(offset)) = (epoch, offset) else {
            return Err(
                "sidereal_mode='USER' requires custom_ayanamsa_t0 and custom_ayanamsa_ayan_t0"
                    .into(),
            );
        };
        if !epoch.is_finite() || !offset.is_finite() {
            return Err(
                "sidereal_mode='USER' custom ayanamsa parameters must be finite numbers".into(),
            );
        }
    }
    if require_topo && perspective == Some("Topocentric") {
        let Some((longitude, latitude, altitude)) = topo else {
            return Err(
                "perspective_type='Topocentric' requires the topo=(lng, lat, alt) argument".into(),
            );
        };
        if !longitude.is_finite() || !latitude.is_finite() || !altitude.is_finite() {
            return Err("topo must contain three finite numbers: (lng, lat, altitude_m)".into());
        }
        if !(-180.0..=180.0).contains(&longitude) {
            return Err("topo longitude must be between -180 and 180 degrees".into());
        }
        if !(-90.0..=90.0).contains(&latitude) {
            return Err("topo latitude must be between -90 and 90 degrees".into());
        }
    }
    Ok(())
}

/// Frame and observer selected for a forward crossing or house calculation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RequestOptions {
    /// Sidereal or tropical zodiac.
    pub zodiac: ZodiacType,
    /// Requested sidereal mode, defaulting to Fagan/Bradley in a sidereal frame.
    pub sidereal: Option<SiderealMode>,
    /// Reference epoch in Julian days for a custom ayanamsa.
    pub epoch: Option<f64>,
    /// Ayanamsa in degrees at the custom reference epoch.
    pub offset: Option<f64>,
    /// Position center and correction convention.
    pub perspective: Perspective,
    /// Topocentric site as east longitude, latitude and altitude in metres.
    pub topo: Option<(f64, f64, f64)>,
}

impl Default for RequestOptions {
    fn default() -> Self {
        Self {
            zodiac: ZodiacType::Tropical,
            sidereal: None,
            epoch: None,
            offset: None,
            perspective: Perspective::ApparentGeocentric,
            topo: None,
        }
    }
}

pub(in crate::backend) fn resolve_request_options(
    supplied: &SessionConfiguration,
    active: Option<&SessionConfiguration>,
    observer: Option<(f64, f64, f64)>,
) -> crate::Result<RequestOptions> {
    let zodiac = supplied
        .zodiac_type
        .as_deref()
        .or_else(|| active.and_then(|options| options.zodiac_type.as_deref()));
    let perspective = supplied
        .perspective_type
        .as_deref()
        .or_else(|| active.and_then(|options| options.perspective_type.as_deref()));
    let topo = supplied
        .topo
        .or(observer)
        .or_else(|| active.and_then(|options| options.topo));
    let (sidereal, epoch, offset) = match (supplied.sidereal_mode.as_deref(), active) {
        (None, Some(active)) => (
            active.sidereal_mode.as_deref(),
            supplied.custom_ayanamsa_t0.or(active.custom_ayanamsa_t0),
            supplied
                .custom_ayanamsa_ayan_t0
                .or(active.custom_ayanamsa_ayan_t0),
        ),
        (mode, _) => (
            mode,
            supplied.custom_ayanamsa_t0,
            supplied.custom_ayanamsa_ayan_t0,
        ),
    };
    validate_configuration(zodiac, sidereal, epoch, offset, perspective, topo, true)
        .map_err(crate::KerykeionError::value_error)?;
    let sidereal = sidereal
        .filter(|value| !value.is_empty())
        .map(|mode| {
            SiderealMode::parse(mode)
                .map_err(|_| crate::KerykeionError::value_error(missing_sidereal_constant(mode)))
        })
        .transpose()?;
    Ok(RequestOptions {
        zodiac: zodiac
            .map(ZodiacType::parse)
            .transpose()?
            .unwrap_or(ZodiacType::Tropical),
        sidereal,
        epoch,
        offset,
        perspective: perspective
            .map(Perspective::parse)
            .transpose()?
            .unwrap_or(Perspective::ApparentGeocentric),
        topo,
    })
}

pub(in crate::backend) struct RequestFrame {
    pub(in crate::backend) zodiac: ZodiacType,
    pub(in crate::backend) perspective: Perspective,
    pub(in crate::backend) sidereal: Option<SiderealMode>,
    pub(in crate::backend) observer: Option<(f64, f64, f64)>,
}

/// Admit the common frame on direct crossing and house requests. A raw
/// topocentric request uses the extended east-longitude domain.
pub(in crate::backend) fn admit_request_frame(
    options: RequestOptions,
) -> crate::Result<RequestFrame> {
    use crate::KerykeionError::InvalidConfiguration;

    let RequestOptions {
        zodiac,
        perspective,
        sidereal,
        epoch,
        offset,
        topo,
    } = options;
    let sidereal =
        sidereal.or_else(|| (zodiac == ZodiacType::Sidereal).then_some(DEFAULT_SIDEREAL_MODE));
    if sidereal == Some(SiderealMode::User)
        && !matches!((epoch, offset), (Some(t0), Some(ayan)) if t0.is_finite() && ayan.is_finite())
    {
        return Err(InvalidConfiguration(
            "sidereal_mode='USER' requires finite custom_ayanamsa_t0 and custom_ayanamsa_ayan_t0"
                .into(),
        ));
    }
    let observer = if perspective == Perspective::Topocentric {
        let (lng, lat, alt) = topo.ok_or_else(|| {
            InvalidConfiguration(
                "perspective_type='Topocentric' requires the topo=(lng, lat, alt) argument".into(),
            )
        })?;
        if !lng.is_finite()
            || !lat.is_finite()
            || !alt.is_finite()
            || !(-180.0..=360.0).contains(&lng)
            || !(-90.0..=90.0).contains(&lat)
        {
            return Err(InvalidConfiguration(
                "topo must be finite (lng, lat, altitude_m) within [-180,360]/[-90,90] degrees"
                    .into(),
            ));
        }
        Some((lng, lat, alt))
    } else {
        None
    };
    Ok(RequestFrame {
        zodiac,
        perspective,
        sidereal,
        observer,
    })
}

impl FacadeConfiguration {
    /// Publish an admitted session without changing its public metadata.
    /// Earlier raw settings remain available, but this session's explicit
    /// setup takes precedence until a subsequent public raw setter runs.
    pub fn begin_session(&mut self, options: SessionConfiguration) {
        self.active = Some(options);
        self.sidereal_updated_in_session = false;
        self.observer_updated_in_session = false;
    }

    /// Record a raw sidereal setter in its actual session order.
    pub fn set_raw_sidereal(&mut self, selection: SiderealSelection) {
        self.sidereal = Some(selection);
        self.sidereal_updated_in_session = self.active.is_some();
    }

    /// Record a raw observer setter without rewriting session metadata.
    pub fn set_raw_observer(&mut self, observer: Option<(f64, f64, f64)>) {
        self.observer = observer;
        self.observer_updated_in_session = self.active.is_some();
    }

    /// Resolve a single UT call's explicit/inherited public configuration.
    ///
    /// Omitted flags use the adapter default and inherit active zodiac/perspective. Explicit
    /// flags choose their own frame unless the corresponding public keyword is
    /// present. Mode/reference and observer selection keep their independent
    /// inheritance. The returned configuration never mutates the active owner.
    #[inline]
    pub fn position(
        &self,
        flags: Option<i32>,
        options: &SessionConfiguration,
    ) -> Result<PositionConfiguration, String> {
        // Raw calls with explicit flags and no session/keywords have no names
        // to validate or parse. Keep stored mode/site data unchanged: native
        // validation still belongs to the consuming operation.
        if flags.is_some()
            && self.active.is_none()
            && options.zodiac_type.is_none()
            && options.sidereal_mode.is_none()
            && options.custom_ayanamsa_t0.is_none()
            && options.custom_ayanamsa_ayan_t0.is_none()
            && options.perspective_type.is_none()
            && options.topo.is_none()
        {
            return Ok(PositionConfiguration {
                flags,
                zodiac: None,
                perspective: None,
                sidereal: self.sidereal,
                observer: self.observer,
            });
        }
        self.position_configured(flags, options)
    }

    /// Resolve active-session inheritance and explicit keyword validation.
    fn position_configured(
        &self,
        flags: Option<i32>,
        options: &SessionConfiguration,
    ) -> Result<PositionConfiguration, String> {
        let active = self.active.as_ref();
        let zodiac = options
            .zodiac_type
            .as_deref()
            .or_else(|| {
                flags
                    .is_none()
                    .then(|| active.and_then(|value| value.zodiac_type.as_deref()))
                    .flatten()
            })
            .unwrap_or("Tropical");
        let perspective = options
            .perspective_type
            .as_deref()
            .or_else(|| {
                flags
                    .is_none()
                    .then(|| active.and_then(|value| value.perspective_type.as_deref()))
                    .flatten()
            })
            .unwrap_or("Apparent Geocentric");
        let mode = options.sidereal_mode.as_deref().or_else(|| {
            (!self.sidereal_updated_in_session)
                .then(|| active.and_then(|value| value.sidereal_mode.as_deref()))
                .flatten()
        });
        let epoch = options
            .custom_ayanamsa_t0
            .or_else(|| active.and_then(|value| value.custom_ayanamsa_t0));
        let offset = options
            .custom_ayanamsa_ayan_t0
            .or_else(|| active.and_then(|value| value.custom_ayanamsa_ayan_t0));
        let observer = options.topo.or_else(|| {
            if self.observer_updated_in_session {
                self.observer
            } else {
                active.and_then(|value| value.topo).or(self.observer)
            }
        });
        validate_configuration(
            Some(zodiac),
            mode,
            epoch,
            offset,
            Some(perspective),
            observer,
            false,
        )?;
        let zodiac = (flags.is_none() || options.zodiac_type.is_some()).then(|| {
            if zodiac == "Sidereal" {
                ZodiacType::Sidereal
            } else {
                ZodiacType::Tropical
            }
        });
        let perspective = (flags.is_none() || options.perspective_type.is_some()).then(|| {
            Perspective::parse(perspective).expect("the public perspective was validated")
        });
        let sidereal = if let Some(mode) = mode {
            if options.sidereal_mode.as_deref() == Some("USER") {
                validate_configuration(
                    Some("Sidereal"),
                    Some(mode),
                    options.custom_ayanamsa_t0,
                    options.custom_ayanamsa_ayan_t0,
                    None,
                    None,
                    false,
                )?;
            }
            let effective = if mode.is_empty() {
                "FAGAN_BRADLEY"
            } else {
                mode
            };
            let parsed =
                SiderealMode::parse(effective).map_err(|_| missing_sidereal_constant(mode))?;
            Some(SiderealSelection::Named(parsed, epoch, offset))
        } else {
            self.sidereal
        };
        Ok(PositionConfiguration {
            flags,
            zodiac,
            perspective,
            sidereal,
            observer,
        })
    }
}

/// Describe an unavailable public ayanamsa constant without consulting a backend.
/// An empty mode selects the public Fagan-Bradley default.
pub fn missing_sidereal_constant(mode: &str) -> String {
    let effective = if mode.is_empty() {
        "FAGAN_BRADLEY"
    } else {
        mode
    };
    format!(
        "Unknown sidereal_mode {}: the ephemeris backend has no ayanamsa constant {}.",
        crate::foundation::utilities::python_repr_str(mode),
        crate::foundation::utilities::python_repr_str(&format!("SIDM_{effective}"))
    )
}

/// Format the native Auto diagnostic's public body/JD context.
/// The day is UT Julian days with the Source log's one decimal place.
pub fn auto_fallback_context(body: i32, day: f64) -> String {
    format!("body={body} jd={day:.1}")
}

/// Format an actual native reader range from its owned scalar operands.
/// Days use the shared Python-compatible float presentation, without querying
/// an engine, inventing bounds or parsing the native error's display text.
pub fn reader_range_message(body: i32, day: f64, start: f64, end: f64) -> String {
    let repr = crate::reports::report::python_float;
    format!(
        "JD {} outside range [{}, {}] for body {body}",
        repr(day),
        repr(start),
        repr(end)
    )
}

/// Canonical setup values already validated by the owning configuration loader.
/// This snapshot contains data only; it performs no parser or engine loading.
#[derive(Clone, Debug, Default)]
pub struct CanonicalSetup {
    /// Optional native precision spelling; the adapter resolves tier precedence.
    pub precision: Option<String>,
    /// Optional configured root, expanded only when it wins precedence.
    pub data_directory: Option<String>,
    /// Optional forced-LEB file, preserving an explicitly empty string.
    pub leb_file: Option<String>,
    /// Import-captured default root; absence means no package configuration.
    pub default_directory: Option<String>,
}

impl CanonicalSetup {
    /// Resolve live environment before canonical/default data roots.
    /// Selected paths expand POSIX home notation and become lexically absolute;
    /// no directory/file is opened. Native account/cwd failures propagate.
    pub fn data_directory(&self, environment: Option<&str>) -> std::io::Result<Option<String>> {
        let environment = environment.map(str::trim).filter(|value| !value.is_empty());
        let value = environment
            .or(self
                .data_directory
                .as_deref()
                .filter(|value| !value.is_empty()))
            .or(self.default_directory.as_deref());
        value
            .map(|value| {
                let path = expand_user(value)?;
                let absolute = std::path::absolute(path)?;
                let mut normalized = std::path::PathBuf::new();
                for component in absolute.components() {
                    match component {
                        std::path::Component::CurDir => {}
                        std::path::Component::ParentDir => {
                            normalized.pop();
                        }
                        other => normalized.push(other.as_os_str()),
                    }
                }
                Ok(normalized.to_string_lossy().into_owned())
            })
            .transpose()
    }

    /// Select a forced-LEB path without stripping or making it absolute.
    /// Only absent environment uses the canonical string. Home expansion uses
    /// the existing checked OS account service; missing accounts keep the input.
    pub fn leb_file(
        &self,
        environment: Option<&str>,
    ) -> std::io::Result<Option<std::path::PathBuf>> {
        environment
            .or(self.leb_file.as_deref())
            .map(expand_user)
            .transpose()
    }
}

/// Expand native POSIX tilde syntax through the shared checked account service.
fn expand_user(value: &str) -> std::io::Result<std::path::PathBuf> {
    if !value.starts_with('~') {
        return Ok(value.into());
    }
    let (name, suffix) = value.split_once('/').unwrap_or((value, ""));
    let user = &name[1..];
    let home = if user.is_empty() {
        crate::backend::data_setup::default_path::native_home()
    } else {
        crate::platform::home::directory(Some(user))
            .map(|value| value.unwrap_or_else(|| name.into()))
    };
    let home = home.map_err(|error| match error {
        crate::platform::home::HomeError::Io(error) => error,
        other => std::io::Error::other(other),
    })?;
    if suffix.is_empty() {
        Ok(home.into())
    } else {
        Ok(std::path::PathBuf::from(home).join(suffix))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raw_default_projection_matches_general_resolution_without_losing_owned_settings() {
        let options = SessionConfiguration::default();
        for sidereal in [
            None,
            Some(SiderealSelection::Raw(1, 0.0, 0.0)),
            Some(SiderealSelection::Raw(255, 2451545.0, 23.5)),
            Some(SiderealSelection::Named(
                SiderealMode::User,
                Some(2451545.0),
                None,
            )),
        ] {
            for observer in [None, Some((12.5, 41.9, 100.0))] {
                let state = FacadeConfiguration {
                    sidereal,
                    observer,
                    ..FacadeConfiguration::default()
                };
                let before = state.clone();
                for flags in [0, 65536, i32::MIN, i32::MAX] {
                    let result = state.position(Some(flags), &options).unwrap();
                    assert_eq!(
                        result,
                        state.position_configured(Some(flags), &options).unwrap()
                    );
                    assert_eq!(result.flags, Some(flags));
                    assert_eq!(result.sidereal, sidereal);
                    assert_eq!(result.observer, observer);
                    assert_eq!((result.zodiac, result.perspective), (None, None));
                }
                assert_eq!(state, before);
            }
        }
    }

    #[test]
    fn raw_projection_keeps_every_keyword_and_active_session_on_the_general_path() {
        let state = FacadeConfiguration::default();
        let options = [
            SessionConfiguration {
                zodiac_type: Some("Unknown".into()),
                ..SessionConfiguration::default()
            },
            SessionConfiguration {
                sidereal_mode: Some("USER".into()),
                ..SessionConfiguration::default()
            },
            SessionConfiguration {
                custom_ayanamsa_t0: Some(2451545.0),
                ..SessionConfiguration::default()
            },
            SessionConfiguration {
                custom_ayanamsa_ayan_t0: Some(23.5),
                ..SessionConfiguration::default()
            },
            SessionConfiguration {
                perspective_type: Some("Unknown".into()),
                ..SessionConfiguration::default()
            },
            SessionConfiguration {
                topo: Some((12.5, 41.9, 100.0)),
                ..SessionConfiguration::default()
            },
        ];
        for options in &options {
            for flags in [None, Some(0), Some(65536)] {
                assert_eq!(
                    state.position(flags, options),
                    state.position_configured(flags, options)
                );
            }
            let active = FacadeConfiguration {
                active: Some(options.clone()),
                ..FacadeConfiguration::default()
            };
            assert_eq!(
                active.position(Some(0), &SessionConfiguration::default()),
                active.position_configured(Some(0), &SessionConfiguration::default())
            );
        }
        let inherited = state
            .position(None, &SessionConfiguration::default())
            .unwrap();
        assert_eq!(inherited.zodiac, Some(ZodiacType::Tropical));
        assert_eq!(inherited.perspective, Some(Perspective::ApparentGeocentric));
    }

    #[test]
    fn canonical_setup_roots_keep_live_environment_and_empty_file_precedence() {
        let snapshot = CanonicalSetup {
            data_directory: Some("/configured/./data".into()),
            default_directory: Some("/default/data".into()),
            leb_file: Some("configured.leb2".into()),
            ..CanonicalSetup::default()
        };
        assert_eq!(
            snapshot
                .data_directory(Some("  /explicit/../live  "))
                .unwrap()
                .as_deref(),
            Some("/live")
        );
        assert_eq!(
            snapshot.data_directory(Some("  ")).unwrap().as_deref(),
            Some("/configured/data")
        );
        assert_eq!(
            snapshot.leb_file(Some("")).unwrap(),
            Some(std::path::PathBuf::new())
        );
        assert_eq!(
            snapshot.leb_file(None).unwrap(),
            Some("configured.leb2".into())
        );
    }

    #[test]
    fn explicit_flags_choose_their_frame_without_discarding_the_observer() {
        let state = FacadeConfiguration {
            active: Some(SessionConfiguration {
                zodiac_type: Some("Sidereal".into()),
                perspective_type: Some("Heliocentric".into()),
                topo: Some((12.0, 45.0, 10.0)),
                ..SessionConfiguration::default()
            }),
            sidereal: Some(SiderealSelection::Raw(1, 0.0, 0.0)),
            observer: None,
            ..FacadeConfiguration::default()
        };
        let inherited = state
            .position(None, &SessionConfiguration::default())
            .unwrap();
        assert_eq!(inherited.zodiac, Some(ZodiacType::Sidereal));
        assert_eq!(inherited.perspective, Some(Perspective::Heliocentric));
        let explicit = state
            .position(Some(258), &SessionConfiguration::default())
            .unwrap();
        assert_eq!(explicit.flags, Some(258));
        assert_eq!(explicit.zodiac, None);
        assert_eq!(explicit.perspective, None);
        assert_eq!(explicit.observer, Some((12.0, 45.0, 10.0)));
        assert_eq!(explicit.sidereal, state.sidereal);
    }

    #[test]
    fn explicit_keywords_override_flags_and_do_not_mutate_session_selection() {
        let state = FacadeConfiguration::default();
        let options = SessionConfiguration {
            zodiac_type: Some("Sidereal".into()),
            sidereal_mode: Some("USER".into()),
            custom_ayanamsa_t0: Some(0.0),
            custom_ayanamsa_ayan_t0: Some(0.0),
            perspective_type: Some("Topocentric".into()),
            topo: Some((0.0, 0.0, 0.0)),
        };
        let query = state.position(Some(258), &options).unwrap();
        assert_eq!(query.zodiac, Some(ZodiacType::Sidereal));
        assert_eq!(query.perspective, Some(Perspective::Topocentric));
        assert_eq!(query.observer, options.topo);
        assert_eq!(
            query.sidereal,
            Some(SiderealSelection::Named(
                SiderealMode::User,
                Some(0.0),
                Some(0.0)
            ))
        );
        assert_eq!(state, FacadeConfiguration::default());
    }

    #[test]
    fn explicit_user_parameters_are_not_borrowed_from_an_active_session() {
        let state = FacadeConfiguration {
            active: Some(SessionConfiguration {
                sidereal_mode: Some("USER".into()),
                custom_ayanamsa_t0: Some(2451545.0),
                custom_ayanamsa_ayan_t0: Some(20.0),
                ..SessionConfiguration::default()
            }),
            ..FacadeConfiguration::default()
        };
        let query = SessionConfiguration {
            sidereal_mode: Some("USER".into()),
            ..SessionConfiguration::default()
        };
        assert_eq!(
            state.position(None, &query).unwrap_err(),
            "sidereal_mode='USER' requires custom_ayanamsa_t0 and custom_ayanamsa_ayan_t0"
        );
    }

    #[test]
    fn active_modes_are_inherited_independently_of_explicit_frame_flags() {
        for (name, expected, epoch, offset) in [
            ("LAHIRI", SiderealMode::Lahiri, None, None),
            ("USER", SiderealMode::User, Some(2451545.0), Some(20.0)),
        ] {
            let state = FacadeConfiguration {
                active: Some(SessionConfiguration {
                    zodiac_type: Some("Sidereal".into()),
                    sidereal_mode: Some(name.into()),
                    custom_ayanamsa_t0: epoch,
                    custom_ayanamsa_ayan_t0: offset,
                    ..SessionConfiguration::default()
                }),
                ..FacadeConfiguration::default()
            };
            for flags in [None, Some(258), Some(258 | 65536)] {
                let query = state
                    .position(flags, &SessionConfiguration::default())
                    .unwrap();
                assert_eq!(query.flags, flags);
                assert_eq!(
                    query.zodiac,
                    flags.is_none().then_some(ZodiacType::Sidereal)
                );
                assert_eq!(
                    query.sidereal,
                    Some(SiderealSelection::Named(expected, epoch, offset))
                );
            }
        }
    }

    #[test]
    fn raw_setters_after_entry_override_only_their_own_active_setting() {
        let old_site = (1.0, 2.0, 3.0);
        let active_site = (10.0, 20.0, 30.0);
        let new_site = (40.0, 50.0, 60.0);
        let mut state = FacadeConfiguration::default();
        state.set_raw_observer(Some(old_site));
        state.set_raw_sidereal(SiderealSelection::Raw(0, 0.0, 0.0));
        let active = SessionConfiguration {
            sidereal_mode: Some("LAHIRI".into()),
            topo: Some(active_site),
            ..SessionConfiguration::default()
        };
        state.begin_session(active.clone());
        state.set_raw_sidereal(SiderealSelection::Raw(0, 0.0, 0.0));
        let selected = state
            .position(Some(258 | 65536), &SessionConfiguration::default())
            .unwrap();
        assert_eq!(selected.sidereal, Some(SiderealSelection::Raw(0, 0.0, 0.0)));
        assert_eq!(selected.observer, Some(active_site));
        assert_eq!(state.active.as_ref(), Some(&active));
        state.begin_session(active.clone());
        state.set_raw_observer(Some(new_site));
        let selected = state
            .position(Some(258 | 65536), &SessionConfiguration::default())
            .unwrap();
        assert!(matches!(
            selected.sidereal,
            Some(SiderealSelection::Named(SiderealMode::Lahiri, _, _))
        ));
        assert_eq!(selected.observer, Some(new_site));
        assert_eq!(state.active.as_ref(), Some(&active));
        let explicit = SessionConfiguration {
            sidereal_mode: Some("RAMAN".into()),
            topo: Some(old_site),
            ..Default::default()
        };
        let selected = state.position(Some(258 | 65536), &explicit).unwrap();
        assert!(matches!(
            selected.sidereal,
            Some(SiderealSelection::Named(SiderealMode::Raman, _, _))
        ));
        assert_eq!(selected.observer, Some(old_site));
    }

    #[test]
    fn observer_keywords_then_active_session_precede_the_retained_raw_site() {
        let retained = (0.0, 0.0, 0.0);
        let active = (10.0, 44.0, 20.0);
        let explicit = (12.5, 41.9, 100.0);
        let mut state = FacadeConfiguration {
            active: Some(SessionConfiguration {
                perspective_type: Some("Topocentric".into()),
                topo: Some(active),
                ..SessionConfiguration::default()
            }),
            observer: Some(retained),
            ..FacadeConfiguration::default()
        };
        for flags in [None, Some(258), Some(258 | 32768)] {
            assert_eq!(
                state
                    .position(flags, &SessionConfiguration::default())
                    .unwrap()
                    .observer,
                Some(active)
            );
            let options = SessionConfiguration {
                topo: Some(explicit),
                ..SessionConfiguration::default()
            };
            assert_eq!(
                state.position(flags, &options).unwrap().observer,
                Some(explicit)
            );
        }
        state.active = None;
        assert_eq!(
            state
                .position(Some(258 | 32768), &SessionConfiguration::default())
                .unwrap()
                .observer,
            Some(retained)
        );
    }
}

/// Shift Greenwich apparent sidereal hours to an east-positive longitude.
/// Inputs are hours/degrees; the result uses Python-compatible modulo in [0,24).
/// Nonfinite values fail explicitly; no clock or ephemeris is acquired here.
pub fn local_sidereal_hours(greenwich: f64, longitude: f64) -> crate::Result<f64> {
    if !greenwich.is_finite() || !longitude.is_finite() {
        return Err(crate::KerykeionError::InvalidConfiguration(
            "sidereal time and longitude must be finite".into(),
        ));
    }
    let hours = (greenwich + longitude / 15.0).rem_euclid(24.0);
    Ok(if hours == 0.0 { 0.0 } else { hours })
}

#[cfg(test)]
mod session_scope_tests {
    use super::SessionScope;

    #[test]
    fn nested_scope_is_refused_before_mutation_and_release_allows_the_next_call() {
        let scope = SessionScope::enter().unwrap();
        let error = SessionScope::enter().err().expect("nested scope must fail");
        assert!(matches!(error, crate::KerykeionError::OperationFailed(_)));
        assert!(
            error
                .to_string()
                .starts_with("Nested ephemeris_session is not supported:")
        );
        drop(scope);
        drop(SessionScope::enter().expect("failed nesting must not retain the scope"));
    }

    #[test]
    fn another_thread_enters_only_after_the_scope_is_released() {
        let scope = SessionScope::enter().unwrap();
        let (ready, started) = std::sync::mpsc::channel();
        let (entered, received) = std::sync::mpsc::channel();
        let child = std::thread::spawn(move || {
            ready.send(()).unwrap();
            let _scope = SessionScope::enter().unwrap();
            entered.send(()).unwrap();
        });
        started
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap();
        assert!(received.try_recv().is_err());
        drop(scope);
        received
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap();
        child.join().unwrap();
    }
}

#[cfg(test)]
mod lifecycle_tests {
    use super::SessionScope;
    #[test]
    fn mutation_is_refused_only_while_the_same_scope_is_active() {
        SessionScope::check_lifecycle_mutation().unwrap();
        let scope = SessionScope::enter().unwrap();
        let failed = SessionScope::check_lifecycle_mutation().unwrap_err();
        assert_eq!(
            failed.to_string(),
            "Cannot change ephemeris lifecycle during subject execution."
        );
        drop(scope);
        SessionScope::check_lifecycle_mutation().unwrap();
    }
}
