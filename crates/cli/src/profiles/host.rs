//! Host-time preparation, invocation context and checked failure presentation.
//!
//! Civil, ISO and current recipes keep their existing preparation stages and
//! executors. This owner retains offsets, paths and round-trip inputs, never
//! calculated positions or an alternative timezone implementation.

use chrono::{Datelike, Timelike};
use kerykeion_core::subjects::subject::HostSubjectError;

use super::recipe::{
    apply_extra_value, finish_recipe_frame, recipe_geonames_fields, recipe_uses_iso,
};
use super::storage::profile_io_message;
use crate::{
    BirthData, CliBackend, EXIT_INVALID_INPUT, EXIT_KERYKEION, IsoWallClock, KerykeionError,
    Outcome, ProfileRecipe, Subject, fail_with, merge_place_inputs, parse_date, parse_time,
    py_repr,
};

#[cfg(test)]
mod host_profile_tests;

/// Original ISO instant/labels retained for the shared post-calculation guard.
/// UTC retains the existing parser's subseconds; the core guard alone truncates
/// to whole seconds and owns its two-second threshold and error policy.
struct IsoRoundTripSource {
    /// Original supplied timestamp, used verbatim in a guard diagnostic.
    raw: String,
    /// Already parsed UTC value; no later parse/clock/zone read occurs.
    utc: chrono::DateTime<chrono::Utc>,
    /// Original target zone key, independent of later subject fields.
    key: String,
}

/// Format one selected native timezone cause without parsing its diagnostic.
/// IO keeps the original ErrorKind/errno/path until this last formatting step;
/// the existing file formatter supplies canonical errno/path text. No Python
/// exception/frame or error classification is inferred from diagnostic strings.
/// Invalid data is a ValueError, missing direct keys a KeyError family failure.
/// Rejected bytes without TZif magic use the canonical magic-error diagnostic.
/// A nul/decimal-digit first-header version truncated before six 32-bit counts
/// retains the count-unpack error class/detail; no data blocks are interpreted.
/// Other invalid-TZif diagnostic forms retain native detail and remain unproved.
/// No alternate parser is called and no rejected file can become accepted.
fn host_timezone_cause(
    cause: &kerykeion_core::foundation::host_timezone::HostTimezoneError,
) -> (&'static str, String) {
    use kerykeion_core::foundation::host_timezone::HostTimezoneError;
    match cause {
        HostTimezoneError::Io { error, path } => {
            let class = match error.kind() {
                std::io::ErrorKind::NotFound => "FileNotFoundError",
                std::io::ErrorKind::PermissionDenied => "PermissionError",
                std::io::ErrorKind::AlreadyExists => "FileExistsError",
                std::io::ErrorKind::IsADirectory => "IsADirectoryError",
                std::io::ErrorKind::NotADirectory => "NotADirectoryError",
                std::io::ErrorKind::BrokenPipe => "BrokenPipeError",
                std::io::ErrorKind::WouldBlock => "BlockingIOError",
                std::io::ErrorKind::ConnectionAborted => "ConnectionAbortedError",
                std::io::ErrorKind::ConnectionRefused => "ConnectionRefusedError",
                std::io::ErrorKind::ConnectionReset => "ConnectionResetError",
                std::io::ErrorKind::Interrupted => "InterruptedError",
                std::io::ErrorKind::TimedOut => "TimeoutError",
                _ => "OSError",
            };
            (class, profile_io_message(path, error))
        }
        HostTimezoneError::NotFound(_) => ("ZoneInfoNotFoundError", py_repr(&cause.to_string())),
        HostTimezoneError::InvalidTzif { bytes, .. } if !bytes.starts_with(b"TZif") => {
            ("ValueError", "Invalid TZif file: magic not found".into())
        }
        HostTimezoneError::InvalidTzif { bytes, .. }
            if (5..44).contains(&bytes.len())
                && bytes.starts_with(b"TZif")
                && (bytes[4] == 0 || bytes[4].is_ascii_digit()) =>
        {
            (
                "struct.error",
                "unpack requires a buffer of 24 bytes".into(),
            )
        }
        HostTimezoneError::InvalidKey(_)
        | HostTimezoneError::InvalidData(_)
        | HostTimezoneError::InvalidTzif { .. } => ("ValueError", cause.to_string()),
    }
}

/// Describe the retained immediate cause without exposing selected TZif bytes.
/// Checked conversion errors keep their native diagnostic. The civil constructor
/// retains its raw ValueError detail rather than its compatibility Display prefix;
/// the range primitive is an OverflowError and explicit classes keep identity.
/// This is exception-only trace metadata, never an invented Python traceback.
fn host_preparation_cause(
    error: &kerykeion_core::foundation::time::iso_local::HostPreparationError,
) -> String {
    use kerykeion_core::foundation::time::iso_local::HostPreparationError;
    let (class, message) = match error {
        HostPreparationError::Lookup { cause, .. } | HostPreparationError::Data { cause, .. } => {
            host_timezone_cause(cause)
        }
        HostPreparationError::Conversion(KerykeionError::InvalidDateTime(detail)) => {
            ("ValueError", detail.clone())
        }
        HostPreparationError::Conversion(error) => (
            if matches!(error, KerykeionError::UnrepresentableInstant(_)) {
                "OverflowError"
            } else {
                crate::error_categories::diagnostic_label(error).unwrap_or("ValueError")
            },
            error.to_string(),
        ),
        HostPreparationError::Application { error, .. } => {
            ("KerykeionException", error.to_string())
        }
    };
    format!("{class}: {message}")
}

/// Present a checked subject failure only after its Source stage is known.
/// Safe-timezone lookup and ISO range wrappers retain application exit 5 and
/// their original cause; raw post-load data/IO retains input exit 4. Ordinary
/// subject/backend errors keep the existing writer and role. No DTO is consumed
/// before this boundary, no cause is inferred from text, and no file is reread.
/// Traces retain exception-only details, not Python frame/cause objects. IO uses
/// the existing errno/path formatter; only its known Rust OS suffix is removed.
pub(crate) fn host_profile_failure(error: HostSubjectError, traceback: bool) -> Outcome {
    use kerykeion_core::foundation::time::iso_local::HostPreparationError;
    let (class, message, cause, code) = match &error {
        HostSubjectError::Subject(error) => return fail_with(error, traceback),
        HostSubjectError::Timezone(HostPreparationError::Conversion(error)) => {
            return fail_with(error, traceback);
        }
        HostSubjectError::Timezone(checked @ HostPreparationError::Lookup { cause, .. }) => {
            let (cause_class, detail) = host_timezone_cause(cause);
            (
                "KerykeionException",
                checked.to_string(),
                Some(format!("{cause_class}: {detail}")),
                EXIT_KERYKEION,
            )
        }
        HostSubjectError::Timezone(HostPreparationError::Application { error, cause }) => (
            "KerykeionException",
            error.to_string(),
            Some(host_preparation_cause(cause)),
            EXIT_KERYKEION,
        ),
        HostSubjectError::Timezone(HostPreparationError::Data { cause, .. }) => {
            let (class, message) = host_timezone_cause(cause);
            (class, message, None, EXIT_INVALID_INPUT)
        }
    };
    let stderr = if traceback {
        let mut text = String::new();
        if let Some(cause) = cause {
            text.push_str(&cause);
            text.push_str(
                "\n\nThe above exception was the direct cause of the following exception:\n\n",
            );
        }
        text.push_str(&format!("{class}: {message}\n"));
        text
    } else {
        format!("kerykeion: error: {message}\n")
    };
    Outcome {
        stdout: String::new(),
        stderr,
        code,
    }
}

/// Value-only host context for one civil/ISO/current invocation.
///
/// Owns checked offsets, selected paths and diagnostic lines without changing
/// public model fields. ISO retains its offset and round-trip input after the
/// existing ISO location prefix. Current captures location/clock/zone before
/// frame validation; civil birth defers location to its checked constructor.
/// Signed Source cache days remain private until a real lookup uses them.
#[derive(Default)]
pub(crate) struct HostProfileContext {
    /// Exact resolved offset from eligible ISO/current preparation.
    prepared_offset: Option<i32>,
    /// Signed Source day count, separate from the legacy typed compatibility view.
    source_cache_days: Option<i64>,
    /// Selected paths for checked birth execution, including captured current input.
    civil_paths: Option<kerykeion_core::foundation::host_timezone::HostTimezonePaths>,
    /// Present only after eligible ISO conversion, absent from current/civil/legacy.
    iso_source: Option<IsoRoundTripSource>,
    /// Runtime path diagnostics, forwarded even on lookup/calculation/render errors.
    /// Only the sibling acquisition owner transfers these lines into its packet.
    pub(super) diagnostics: Vec<String>,
}

impl HostProfileContext {
    /// Capture existing path diagnostics as values for the current outcome.
    /// No lookup or environment read occurs; errors can forward the same lines.
    pub(crate) fn from_paths(
        paths: &kerykeion_core::foundation::host_timezone::HostTimezonePaths,
    ) -> Self {
        Self {
            prepared_offset: None,
            source_cache_days: None,
            civil_paths: None,
            iso_source: None,
            diagnostics: paths
                .ignored_relative
                .iter()
                .map(|path| {
                    format!(
                        "kerykeion: warning: Ignoring relative PYTHONTZPATH entry: {}",
                        path.display()
                    )
                })
                .collect(),
        }
    }

    /// Retain selected paths for complete civil execution in either online mode.
    ///
    /// The caller already parsed the civil fields and validated render options.
    /// No lookup or calendar calculation occurs here. The existing checked
    /// constructor owns configuration/location/point/wall/fold/LMT preparation;
    /// its failures retain the same path diagnostics through `forward`.
    pub(crate) fn civil(
        paths: kerykeion_core::foundation::host_timezone::HostTimezonePaths,
    ) -> Self {
        let mut context = Self::from_paths(&paths);
        context.civil_paths = Some(paths);
        context
    }

    /// Carry signed recipe days without cache construction or environment reads.
    pub(crate) fn with_source_cache_days(mut self, days: Option<i64>) -> Self {
        self.source_cache_days = days;
        self
    }

    /// Prepare ISO coordinates through the existing ISO location owner, then
    /// retain the selected host wall/offset and round-trip guard. Parsing precedes
    /// location; the caller's key (or ISO default) never adopts a fetched key.
    /// Default coordinates and labels belong to the ISO location service. Birth-
    /// only fold/cache inputs are dropped, and no backend or clock is used here.
    pub(crate) fn iso_recipe(
        &mut self,
        raw: &str,
        data: BirthData,
    ) -> Result<BirthData, HostSubjectError> {
        self.iso_recipe_with_warning_output(raw, data, None)
    }

    /// Prepare ISO coordinates through the existing ISO location owner, then
    /// retain the selected host wall/offset and round-trip guard. Parsing precedes
    /// location; the caller's key (or ISO default) never adopts a fetched key.
    /// Default coordinates and labels belong to the ISO location service. Birth-
    /// only fold/cache inputs are dropped, and no backend or clock is used here.
    ///
    /// Run the same preparation with the current synchronous warning writer.
    /// Parsing, location, clock/zone, frame and error ordering stay with the
    /// original owner; the borrowed output is used only by an actual lookup
    /// and cannot be retained in a model or native cache session.
    /// The parser retains civil/offset fields once; UTC capacity is checked in
    /// conversion only after location and zone resolution have completed.
    pub(crate) fn iso_recipe_with_warning_output(
        &mut self,
        raw: &str,
        mut data: BirthData,
        warning_output: Option<&dyn crate::warning_output::WarningOutput>,
    ) -> Result<BirthData, HostSubjectError> {
        let parsed = kerykeion_core::foundation::time::parse_iso_utc_fields(raw)?;
        let key = data
            .tz_str
            .clone()
            .unwrap_or_else(|| kerykeion_core::subjects::location::DEFAULT_TZ_STR.to_owned());
        let transport = crate::geonames::cli_geonames_transport(
            data.geonames_username.as_deref(),
            i64::from(kerykeion_core::subjects::location::DEFAULT_GEONAMES_CACHE_EXPIRE_AFTER_DAYS),
        );
        let request = kerykeion_core::subjects::location::IsoLocationLookup {
            city: data.city.as_deref(),
            nation: data.nation.as_deref(),
            lng: data.lng,
            lat: data.lat,
            online: data.online,
            geonames_username: data.geonames_username.as_deref(),
            suppress_geonames_warning: true,
            cache_name: None,
        };
        let location = transport.with_warning_output(warning_output, |transport| {
            if crate::invocation_services::environment().is_some() {
                kerykeion_core::subjects::location::resolve_iso_online_location_with_environment(
                    request,
                    transport,
                    &|key| crate::invocation_services::var(key).ok(),
                )
            } else {
                kerykeion_core::subjects::location::resolve_iso_online_location(request, transport)
            }
        })?;
        let wall = self.iso_wall_parsed(raw, &parsed, location.lat, location.lng, key)?;
        data.year = Some(wall.year);
        data.month = Some(wall.month);
        data.day = Some(wall.day);
        data.hour = Some(wall.hour);
        data.minute = Some(wall.minute);
        data.seconds = wall.seconds;
        data.lat = Some(wall.lat);
        data.lng = Some(wall.lng);
        data.tz_str = Some(wall.tz_str);
        data.city = Some(location.city);
        data.nation = Some(location.nation);
        data.online = false;
        data.is_dst = None;
        data.cache_expire_after_days = None;
        data.lmt_offset_seconds = wall.lmt_offset_seconds;
        Ok(data)
    }

    /// Select the Source session while acquisition retains all username/default
    /// and actual-lookup decisions. Unused transports read no cache/home state.
    pub(crate) fn source_transport(
        &self,
        data: &BirthData,
    ) -> crate::geonames::CliGeonamesTransport {
        crate::geonames::cli_geonames_transport(
            data.geonames_username.as_deref(),
            self.source_cache_days
                .or(data.cache_expire_after_days.map(i64::from))
                .unwrap_or(i64::from(
                    kerykeion_core::subjects::location::DEFAULT_GEONAMES_CACHE_EXPIRE_AFTER_DAYS,
                )),
        )
    }

    /// Prefix the invocation's diagnostics to its existing stderr value.
    /// Stdout, exit classification and ephemeris-warning policy stay unchanged.
    pub(crate) fn forward(&self, mut outcome: Outcome) -> Outcome {
        if !self.diagnostics.is_empty() {
            outcome.stderr = format!("{}\n{}", self.diagnostics.join("\n"), outcome.stderr);
        }
        outcome
    }

    /// Forward already observed host diagnostic lines into another invocation
    /// owner without repeating path discovery. Sink failures propagate in order.
    pub(crate) fn emit_diagnostics(
        &self,
        diagnostic: &mut dyn FnMut(&str) -> kerykeion_core::Result<()>,
    ) -> kerykeion_core::Result<()> {
        for message in &self.diagnostics {
            diagnostic(message)?;
        }
        Ok(())
    }

    /// Execute the prepared host branches with call-local diagnostics.
    /// Complete civil inputs retain their lazy location environment; resolved
    /// ISO/current inputs reuse the exact offset. Selection warnings precede
    /// houses and point diagnostics, and sink errors stop at the emitting stage.
    pub(crate) fn calculate_with_diagnostics<
        T: kerykeion_core::subjects::location::GeonamesTransport + ?Sized,
    >(
        &self,
        backend: &CliBackend,
        data: &BirthData,
        transport: &T,
        diagnostic: &mut dyn FnMut(&str) -> kerykeion_core::Result<()>,
    ) -> Result<Subject, HostSubjectError> {
        let prepared = if let Some(paths) = &self.civil_paths {
            let getenv = |key: &str| crate::invocation_services::var(key).ok();
            let environment = crate::invocation_services::environment()
                .is_some()
                .then_some(&getenv as &dyn Fn(&str) -> Option<String>);
            kerykeion_core::subjects::subject::prepare_subject_birth_with_environment(
                data,
                transport,
                paths,
                environment,
                diagnostic,
            )?
        } else if let Some(offset) = self.prepared_offset {
            kerykeion_core::subjects::subject::PreparedSubject::from_civil_offset_with_warnings(
                data, offset, diagnostic,
            )?
        } else {
            // Keep the lazy partial-birth owner and its clock/default/error
            // contract, attaching the same synchronous producer before houses.
            // Resolving first or replaying a final model would lose diagnostics
            // on a later failure and could reorder sink errors after astronomy.
            return crate::subject_diagnostics::calculate_partial(
                backend, data, transport, diagnostic,
            )
            .map_err(Into::into);
        };
        let subject = crate::subject_diagnostics::calculate(backend, &prepared, data, diagnostic)?;
        if self.civil_paths.is_some() {
            Ok(subject)
        } else {
            self.check_iso_subject(subject).map_err(Into::into)
        }
    }

    /// Check a successful ISO result and return the same owned subject.
    ///
    /// The public core guard owns expected JD, whole-second truncation, threshold
    /// and diagnostic. This forwarding boundary performs no parsing, lookup,
    /// ephemeris calculation, cloning or field projection. Errors propagate before rendering;
    /// non-ISO context passes the result unchanged.
    fn check_iso_subject(&self, subject: Subject) -> Result<Subject, KerykeionError> {
        if let Some(source) = &self.iso_source {
            kerykeion_core::foundation::time::check_iso_round_trip(
                subject.julian_day,
                &source.utc,
                &source.raw,
                &source.key,
            )?;
        }
        Ok(subject)
    }

    /// Prepare current recipe options through the shared host stage and frame tail.
    ///
    /// The caller already merged place flags and validated render options.
    /// Civil fields/offset are whole seconds, coordinates degrees.
    /// Name-or-Now and accepted current metadata preserve Source defaults;
    /// moment/is_dst/cache-TTL fields are dropped. One selected path/clock/zone
    /// prefix yields its offset before existing frame selection. Missing birth
    /// coordinates stay deferred when a supplied key skipped current prefetch.
    /// Later execution uses that offset, never a second clock/zone lookup. Errors retain diagnostics;
    /// this helper does not implement timezone, calendar or numerical policy.
    pub(crate) fn current_recipe(
        &mut self,
        spec: &str,
        recipe: &ProfileRecipe,
        base: BirthData,
    ) -> Result<BirthData, HostSubjectError> {
        self.current_recipe_with_warning_output(spec, recipe, base, None)
    }

    /// Prepare current recipe options through the shared host stage and frame tail.
    ///
    /// The caller already merged place flags and validated render options.
    /// Civil fields/offset are whole seconds, coordinates degrees.
    /// Name-or-Now and accepted current metadata preserve Source defaults;
    /// moment/is_dst/cache-TTL fields are dropped. One selected path/clock/zone
    /// prefix yields its offset before existing frame selection. Missing birth
    /// coordinates stay deferred when a supplied key skipped current prefetch.
    /// Later execution uses that offset, never a second clock/zone lookup. Errors retain diagnostics;
    /// this helper does not implement timezone, calendar or numerical policy.
    ///
    /// Run the same preparation with the current synchronous warning writer.
    /// Parsing, location, clock/zone, frame and error ordering stay with the
    /// original owner; the borrowed output is used only by an actual lookup
    /// and cannot be retained in a model or native cache session.
    pub(crate) fn current_recipe_with_warning_output(
        &mut self,
        spec: &str,
        recipe: &ProfileRecipe,
        mut base: BirthData,
        warning_output: Option<&dyn crate::warning_output::WarningOutput>,
    ) -> Result<BirthData, HostSubjectError> {
        let paths = crate::invocation_services::timezone_paths();
        *self = Self::from_paths(&paths);
        if base.name.is_empty() {
            base.name = "Now".into();
        }
        base.geonames_username = recipe.geonames_username.clone();
        base.suppress_geonames_warning = true;
        base.altitude = recipe.altitude;
        base.custom_ayanamsa_t0 = recipe.custom_ayanamsa_t0;
        base.custom_ayanamsa_ayan_t0 = recipe.custom_ayanamsa_ayan_t0;
        base.calculate_lunar_phase = recipe.calculate_lunar_phase.unwrap_or(true);
        base.calculate_dignities = recipe.calculate_dignities.unwrap_or(false);
        base.calculate_nakshatra = recipe.calculate_nakshatra.unwrap_or(false);
        let complete_offline = !base.online
            && base.lat.is_some()
            && base.lng.is_some()
            && base.tz_str.as_deref().is_some_and(|key| !key.is_empty());
        let transport = self.source_transport(&base);
        let prepared = transport.with_warning_output(warning_output, |transport| {
            crate::environment_consumers::prepare_current_host(
                &kerykeion_core::subjects::subject::CurrentData {
                    birth: base,
                    now_utc: None,
                },
                transport,
                &paths,
            )
        })?;
        if !complete_offline {
            self.civil_paths = Some(paths);
        }
        self.prepared_offset = prepared.lmt_offset_seconds;
        finish_recipe_frame(spec, recipe, prepared).map_err(HostSubjectError::from)
    }

    /// Parse ISO fields before host-key resolution and checked local conversion.
    /// The shared parser owns syntax/default UTC admission without projecting
    /// capacity early. Coordinates are degrees and configured host data remains
    /// authoritative; no backend, clock or alternative timezone owner is used.
    ///
    /// # Errors
    /// Retains canonical parse, lookup and converter-range failures in that order.
    #[cfg(test)]
    pub(crate) fn iso_wall(
        &mut self,
        iso_raw: &str,
        lat: f64,
        lng: f64,
        key: String,
    ) -> Result<IsoWallClock, HostSubjectError> {
        let parsed = kerykeion_core::foundation::time::parse_iso_utc_fields(iso_raw)?;
        self.iso_wall_parsed(iso_raw, &parsed, lat, lng, key)
    }

    /// Convert the recipe's already-admitted fields through the same host owner.
    /// Location has completed before this call. The shared host service resolves
    /// the key before checking UTC capacity and preserves the original range
    /// handler/cause. Retain UTC for round-trip validation only after successful
    /// conversion. Input spelling, local fields and selected offset are unchanged;
    /// this helper adds no parser, timezone fallback or calendar policy.
    ///
    /// # Errors
    /// Propagates checked lookup/data/conversion errors before storing successful
    /// offset/round-trip metadata. Civil seconds retain the existing checked cast.
    fn iso_wall_parsed(
        &mut self,
        iso_raw: &str,
        parsed: &kerykeion_core::foundation::time::IsoDisplayMoment,
        lat: f64,
        lng: f64,
        key: String,
    ) -> Result<IsoWallClock, HostSubjectError> {
        let paths = crate::invocation_services::timezone_paths();
        self.diagnostics
            .extend(Self::from_paths(&paths).diagnostics);
        let prepared = kerykeion_core::foundation::time::iso_local::host_parsed(
            iso_raw, &key, parsed, lng, &paths,
        )?;
        let wall = prepared.moment;
        self.prepared_offset = prepared.offset;
        self.iso_source = Some(IsoRoundTripSource {
            raw: iso_raw.to_owned(),
            utc: wall.with_timezone(&chrono::Utc),
            key: key.clone(),
        });
        Ok(IsoWallClock {
            year: wall.year(),
            month: wall.month() as i32,
            day: wall.day() as i32,
            hour: wall.hour() as i32,
            minute: wall.minute() as i32,
            seconds: u8::try_from(wall.second()).map_err(|_| {
                KerykeionError::InvalidDateTime(format!(
                    "seconds={} out of range 0-59",
                    wall.second()
                ))
            })?,
            lmt_offset_seconds: prepared.offset,
            tz_str: key,
            lat,
            lng,
        })
    }
}

/// One recipe-preparation failure before the calculation executor is selected.
/// Parser ValueError text stays owned and nominal until the command boundary;
/// existing subject/host errors retain their checked cause and original owner.
/// This private transport adds no parser, validation, fallback or public error API.
#[derive(Debug)]
pub(crate) enum RecipePreparationError {
    /// Date/time parsing raised an ordinary ValueError without an explicit cause.
    ValueError(String),
    /// Existing configuration, location or host preparation failed unchanged.
    Subject(HostSubjectError),
}

impl From<KerykeionError> for RecipePreparationError {
    fn from(error: KerykeionError) -> Self {
        Self::Subject(error.into())
    }
}

impl From<HostSubjectError> for RecipePreparationError {
    fn from(error: HostSubjectError) -> Self {
        Self::Subject(error)
    }
}

impl RecipePreparationError {
    /// Consume the checked preparation failure at the existing command boundary.
    /// Parser text uses the shared nominal writer; all other failures delegate
    /// to their existing checked host projection. No cause/frame is synthesized
    /// and caller-owned diagnostic packets remain outside this value.
    pub(crate) fn into_outcome(self, traceback: bool) -> Outcome {
        match self {
            Self::ValueError(error) => crate::help::fail_value_error(&error, traceback),
            Self::Subject(error) => host_profile_failure(error, traceback),
        }
    }
}

/// Prepare civil, ISO or current recipe fields with their host context.
///
/// Inline online/offline flags override stored choices before place lookup;
/// conflicting flags retain their existing error. ISO instants convert after
/// place/default resolution, ignoring birth-only seconds and retaining the
/// observed whole-second offset and later round-trip guard. Current captures
/// location/clock/zone before frame preparation, including inferred-online input;
/// birth retains its complete civil fields for the checked constructor.
/// Coordinates are degrees and civil seconds are whole.
/// No backend calculation occurs here. Configured GeoNames lookup may use the
/// network through the Source session, including shared username defaults. Parsing,
/// location, frame and selected TZif errors propagate in their existing order.
/// The caller retains and forwards diagnostics on success and on later failure.
pub(crate) fn recipe_to_birth_data_host(
    spec: &str,
    recipe: &mut ProfileRecipe,
    inline_online: Option<bool>,
    inline_offline: bool,
    context: &mut HostProfileContext,
) -> Result<BirthData, RecipePreparationError> {
    recipe_to_birth_data_host_with_warning_output(
        spec,
        recipe,
        inline_online,
        inline_offline,
        context,
        None,
    )
}

/// Prepare civil, ISO or current recipe fields with their host context.
///
/// Inline online/offline flags override stored choices before place lookup;
/// conflicting flags retain their existing error. ISO instants convert after
/// place/default resolution, ignoring birth-only seconds and retaining the
/// observed whole-second offset and later round-trip guard. Current captures
/// location/clock/zone before frame preparation, including inferred-online input;
/// birth retains its complete civil fields for the checked constructor.
/// Coordinates are degrees and civil seconds are whole.
/// No backend calculation occurs here. Configured GeoNames lookup may use the
/// network through the Source session, including shared username defaults. Parsing,
/// location, frame and selected TZif errors propagate in their existing order.
/// The caller retains and forwards diagnostics on success and on later failure.
///
/// Run the same preparation with the current synchronous warning writer.
/// Parsing, location, clock/zone, frame and error ordering stay with the
/// original owner; the borrowed output is used only by an actual lookup
/// and cannot be retained in a model or native cache session.
pub(crate) fn recipe_to_birth_data_host_with_warning_output(
    spec: &str,
    recipe: &mut ProfileRecipe,
    inline_online: Option<bool>,
    inline_offline: bool,
    context: &mut HostProfileContext,
    warning_output: Option<&dyn crate::warning_output::WarningOutput>,
) -> Result<BirthData, RecipePreparationError> {
    recipe_to_birth_data_using(
        spec,
        recipe,
        inline_online,
        inline_offline,
        context,
        warning_output,
    )
}

/// Shared recipe assembly with one invocation-local host context.
/// Existing merge guards precede civil/ISO/current preparation. Current and ISO
/// retain their lookup/clock/host prefixes before frame validation; birth keeps
/// its parsed complete civil fields for the checked Source constructor. The
/// caller owns prior render-option validation. No mode invents location values:
/// its existing location owner supplies the Source defaults or checked failure.
fn recipe_to_birth_data_using(
    spec: &str,
    recipe: &mut ProfileRecipe,
    inline_online: Option<bool>,
    inline_offline: bool,
    host_context: &mut HostProfileContext,
    warning_output: Option<&dyn crate::warning_output::WarningOutput>,
) -> Result<BirthData, RecipePreparationError> {
    if let Some(crate::render_options::raw_settings::RawJson::Object(extra)) = recipe.extra.take() {
        for (key, value) in &extra {
            let projected = value.value().map_err(|error| {
                KerykeionError::InvalidConfiguration(format!(
                    "invalid input at extra.{key}: {error}"
                ))
            })?;
            apply_extra_value(spec, recipe, key, &projected)?;
        }
    }
    // Guard order follows the pinned `merge_inputs`: the all-or-nothing
    // coordinate group first, then the city/online gates, then the mode
    // arms, so a combined recipe reports the same first error. The merge
    // retains the Source inferred-online default for incomplete coordinates.
    // Inline flags win over the stored value, like the pinned merge. The mutual
    // exclusion reads the raw inline pair (a stored `online: true` with an
    // inline `--offline` is a legal override, not a conflict, like the pin
    // reading `flags` rather than the merged recipe).
    if inline_online == Some(true) && inline_offline {
        return Err(KerykeionError::InvalidConfiguration(
            "--online and --offline are mutually exclusive; pass one (or use --no-online, which means the same as --offline).".to_owned(),
        ).into());
    }
    let stated_online = inline_online.or(recipe.online);
    let effective_online = if inline_offline {
        Some(false)
    } else {
        stated_online
    };
    let merged = merge_place_inputs(
        recipe.city.clone(),
        recipe.nation.clone(),
        recipe.lat,
        recipe.lng,
        recipe.tz_str.clone(),
        effective_online,
        inline_offline,
    )?;
    if recipe.mode.as_deref() == Some("current") {
        return host_context
            .current_recipe_with_warning_output(
                spec,
                recipe,
                BirthData {
                    name: recipe.name.clone().unwrap_or_else(|| "Now".into()),
                    lat: merged.lat,
                    lng: merged.lng,
                    tz_str: merged.tz_str,
                    city: merged.city,
                    nation: merged.nation,
                    online: merged.online,
                    ..BirthData::default()
                },
                warning_output,
            )
            .map_err(Into::into);
    }
    // Original optional factory operands stay raw until the selected existing
    // owner consumes them. ISO/current accept no recipe cache TTL or is_dst.
    let source_data = || BirthData {
        name: recipe.name.clone().unwrap_or_else(|| "Now".into()),
        lat: merged.lat,
        lng: merged.lng,
        tz_str: merged.tz_str.clone(),
        city: merged.city.clone(),
        nation: merged.nation.clone(),
        online: merged.online,
        geonames_username: recipe.geonames_username.clone(),
        suppress_geonames_warning: true,
        altitude: recipe.altitude,
        custom_ayanamsa_t0: recipe.custom_ayanamsa_t0,
        custom_ayanamsa_ayan_t0: recipe.custom_ayanamsa_ayan_t0,
        calculate_lunar_phase: recipe.calculate_lunar_phase.unwrap_or(true),
        calculate_dignities: recipe.calculate_dignities.unwrap_or(false),
        calculate_nakshatra: recipe.calculate_nakshatra.unwrap_or(false),
        ..BirthData::default()
    };
    // The pinned `materialize` mode arms: a bare `iso_utc` mode without a
    // nonempty moment is a recipe error (exit 4); a carried moment converts through
    // the ISO-UTC entry point. A birth recipe that happens to carry
    // `iso_utc_time` ignores it, like `_kwargs_for` dropping the keys the
    // birth factory does not accept. A modeless recipe carrying a nonempty
    // ISO instant reads as `iso_utc`, like `merge_inputs` defaulting the
    // mode off the ISO string's truth without a date/time veto.
    let iso_arm = recipe_uses_iso(recipe);
    if recipe.mode.as_deref() == Some("iso_utc")
        && recipe.iso_utc_time.as_deref().is_none_or(str::is_empty)
    {
        return Err(KerykeionError::InvalidConfiguration(
            crate::call::cli_validation::MISSING_ISO_UTC.to_owned(),
        )
        .into());
    }
    if iso_arm {
        let raw = recipe.iso_utc_time.clone().unwrap_or_default();
        let data =
            host_context.iso_recipe_with_warning_output(&raw, source_data(), warning_output)?;
        return finish_recipe_frame(spec, recipe, data).map_err(Into::into);
    }
    let date_raw = recipe
        .date
        .as_deref()
        .filter(|value| !value.is_empty())
        .ok_or_else(|| {
            KerykeionError::InvalidConfiguration(
                crate::call::cli_validation::MISSING_BIRTH_DATE.to_owned(),
            )
        })?;
    let time_raw = recipe
        .time
        .as_deref()
        .filter(|value| !value.is_empty())
        .ok_or_else(|| {
            KerykeionError::InvalidConfiguration(
                crate::call::cli_validation::MISSING_BIRTH_TIME.to_owned(),
            )
        })?;
    let (year, month, day) = parse_date(date_raw).map_err(RecipePreparationError::ValueError)?;
    let (hour, minute, parsed_seconds) =
        parse_time(time_raw).map_err(RecipePreparationError::ValueError)?;
    let seconds: u8 = match recipe.seconds {
        Some(raw) if (0..=59).contains(&raw) => raw as u8,
        Some(raw) => {
            return Err(KerykeionError::InvalidConfiguration(format!(
                "seconds out of range in {raw:?}"
            ))
            .into());
        }
        None => parsed_seconds as u8,
    };

    let (geonames_username, cache_expire_after_days) = recipe_geonames_fields(recipe);
    let data = BirthData {
        name: recipe.name.clone().unwrap_or_else(|| "Now".to_owned()),
        year: Some(year),
        month: Some(month as i32),
        day: Some(day as i32),
        hour: Some(hour as i32),
        minute: Some(minute as i32),
        seconds,
        lat: merged.lat,
        lng: merged.lng,
        tz_str: merged.tz_str,
        is_dst: recipe.is_dst,
        city: merged.city,
        nation: merged.nation,
        online: merged.online,
        geonames_username,
        cache_expire_after_days,
        suppress_geonames_warning: true,
        altitude: recipe.altitude,
        custom_ayanamsa_t0: recipe.custom_ayanamsa_t0,
        custom_ayanamsa_ayan_t0: recipe.custom_ayanamsa_ayan_t0,
        // Unset toggles fall back to the factory defaults
        // (`calculate_lunar_phase=True`, the rest `False`), like the pin's
        // merged recipe omitting them.
        calculate_lunar_phase: recipe.calculate_lunar_phase.unwrap_or(true),
        calculate_dignities: recipe.calculate_dignities.unwrap_or(false),
        calculate_nakshatra: recipe.calculate_nakshatra.unwrap_or(false),
        ..BirthData::default()
    };
    let data = finish_recipe_frame(spec, recipe, data)?;
    *host_context = HostProfileContext::civil(crate::invocation_services::timezone_paths())
        .with_source_cache_days(recipe.cache_expire_after_days);
    Ok(data)
}
