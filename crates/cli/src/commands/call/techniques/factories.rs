//! Subject construction and the birth-data dominants convenience factory.
//! Borrow the live warning writer only while invoking the configured transport;
//! existing location, clock and host owners retain all execution policy.

use super::payload::{Model, Product};
use crate::{
    AstrologicalPoint, BirthData, CallArgValue, CliBackend, CoercedValue, DistributionMethod,
    DominantMethod, DominantSelection, DominantsConfig, DominantsFactory, GlobalFlags,
    KerykeionError, Outcome, ZodiacType, call_bool_or, call_int_or, call_kw, call_literal_or,
    call_opt_bool, call_opt_float, call_opt_integer, call_opt_string, call_opt_string_list,
    call_opt_weight_map, call_required_i32, call_required_string, fail_with, resolve_house_system,
    resolve_perspective, resolve_sidereal_mode,
};

/// Bound whole-day expiration for the native Source cached-session constructor.
/// The birth caller selects its transport with this signed value; ISO/current
/// use their declared default. The legacy BirthData field retains its public
/// unsigned domain, while the selected Source session owns actual expiration.
/// No unused duration is narrowed, clamped or rejected before lookup.
#[derive(Debug)]
pub(super) struct CallCacheConfiguration {
    pub(super) expire_after_days: i64,
}

/// Map the three subject factory call signatures onto the existing BirthData.
/// Only supplied values travel; online defaults to true as in the declarations.
/// Credentials/suppression reach the existing location owner and complete
/// coordinates skip its transport. Signed cache configuration remains owned
/// separately for the selected native cached-session constructor. Frame and
/// enrichment validation retain this adapter's existing order. No location or
/// numerical policy executes here.
pub(super) fn call_birth_data(
    spec: &str,
    kwargs: &[(String, CallArgValue)],
) -> Result<(BirthData, CallCacheConfiguration), KerykeionError> {
    let mut data = BirthData {
        name: call_opt_string(spec, kwargs, "name")?.unwrap_or_else(|| "Now".to_owned()),
        online: call_bool_or(spec, kwargs, "online", true)?,
        geonames_username: call_opt_string(spec, kwargs, "geonames_username")?,
        suppress_geonames_warning: call_bool_or(spec, kwargs, "suppress_geonames_warning", false)?,
        year: call_opt_integer(spec, kwargs, "year")?,
        month: call_opt_integer(spec, kwargs, "month")?,
        day: call_opt_integer(spec, kwargs, "day")?,
        hour: call_opt_integer(spec, kwargs, "hour")?,
        minute: call_opt_integer(spec, kwargs, "minute")?,
        city: call_opt_string(spec, kwargs, "city")?,
        nation: call_opt_string(spec, kwargs, "nation")?,
        lng: call_opt_float(spec, kwargs, "lng")?,
        lat: call_opt_float(spec, kwargs, "lat")?,
        tz_str: call_opt_string(spec, kwargs, "tz_str")?,
        is_dst: call_opt_bool(spec, kwargs, "is_dst")?,
        altitude: call_opt_float(spec, kwargs, "altitude")?,
        custom_ayanamsa_t0: call_opt_float(spec, kwargs, "custom_ayanamsa_t0")?,
        custom_ayanamsa_ayan_t0: call_opt_float(spec, kwargs, "custom_ayanamsa_ayan_t0")?,
        calculate_lunar_phase: call_bool_or(spec, kwargs, "calculate_lunar_phase", true)?,
        calculate_dignities: call_bool_or(spec, kwargs, "calculate_dignities", false)?,
        calculate_nakshatra: call_bool_or(spec, kwargs, "calculate_nakshatra", false)?,
        calculate_nutation: call_bool_or(spec, kwargs, "calculate_nutation", false)?,
        calculate_gauquelin: call_bool_or(spec, kwargs, "calculate_gauquelin", false)?,
        calculate_local_space: call_bool_or(spec, kwargs, "calculate_local_space", false)?,
        ..BirthData::default()
    };
    let cache_configuration = CallCacheConfiguration {
        expire_after_days: call_int_or(
            spec,
            kwargs,
            "cache_expire_after_days",
            i64::from(kerykeion_core::subjects::location::DEFAULT_GEONAMES_CACHE_EXPIRE_AFTER_DAYS),
        )?,
    };
    if let Ok(days) = u32::try_from(cache_configuration.expire_after_days) {
        data.cache_expire_after_days = Some(days);
    }
    // Keep the legacy field's domain; the Source session consumes the original
    // signed configuration when its birth caller actually needs a lookup.
    let seconds = call_opt_integer(spec, kwargs, "seconds")?.unwrap_or(0);
    data.seconds = u8::try_from(seconds)
        .ok()
        .filter(|value| *value <= 59)
        .ok_or_else(|| {
            KerykeionError::InvalidDateTime(format!("seconds={seconds} out of range 0-59"))
        })?;
    let zodiac = call_literal_or(spec, kwargs, "zodiac_type", "Tropical")?;
    data.zodiac_type = match zodiac.as_str() {
        "Sidereal" => ZodiacType::Sidereal,
        _ => ZodiacType::Tropical,
    };
    data.sidereal_mode =
        resolve_sidereal_mode(call_opt_string(spec, kwargs, "sidereal_mode")?.as_deref())?;
    if let Some(system) = resolve_house_system(Some(
        call_literal_or(spec, kwargs, "houses_system_identifier", "P")?.as_str(),
    ))? {
        data.houses_system = system;
    }
    if let Some(perspective) = resolve_perspective(Some(
        call_literal_or(spec, kwargs, "perspective_type", "Apparent Geocentric")?.as_str(),
    ))? {
        data.perspective_type = perspective;
    }
    data.active_points = match call_opt_string_list(spec, kwargs, "active_points")? {
        None => None,
        Some(names) => {
            let mut parsed = Vec::with_capacity(names.len());
            for name in &names {
                parsed.push(AstrologicalPoint::parse(name)?);
            }
            Some(parsed)
        }
    };
    data.active_fixed_stars = call_opt_string_list(spec, kwargs, "active_fixed_stars")?;
    // Absent keeps the library default (`Some(LAHIRI)`); only an explicit
    // null opts into the legacy uncorrected behaviour, like the pin.
    match call_kw(kwargs, "nakshatra_ayanamsa") {
        None => {}
        Some(CallArgValue::Param(CoercedValue::Null)) => data.nakshatra_ayanamsa = None,
        Some(CallArgValue::Param(CoercedValue::Str(mode))) => {
            data.nakshatra_ayanamsa = resolve_sidereal_mode(Some(mode.as_str()))?;
        }
        Some(CallArgValue::Subject(_)) => {
            return Err(KerykeionError::InternalError(format!(
                "call target {spec} bound a subject to non-subject parameter \"nakshatra_ayanamsa\""
            )));
        }
        Some(other) => {
            return Err(KerykeionError::InvalidConfiguration(format!(
                "{spec}: parameter \"nakshatra_ayanamsa\" expects a sidereal mode, got {other:?}"
            )));
        }
    }
    match call_kw(kwargs, "_lmt_offset_seconds") {
        None | Some(CallArgValue::Param(CoercedValue::Null)) => {}
        Some(CallArgValue::Subject(_)) => {
            return Err(KerykeionError::InternalError(format!(
                "call target {spec} bound a subject to non-subject parameter \"_lmt_offset_seconds\""
            )));
        }
        Some(_) => {
            return Err(KerykeionError::InvalidConfiguration(format!(
                "{spec} takes no _lmt_offset_seconds: the private LMT test hook has no offline construction path."
            )));
        }
    }
    Ok((data, cache_configuration))
}

/// The built-in dominants school for a `call` dominants target (custom
/// strategies stay json-only and unwired, as in the subject-backed
/// `from_subject` acquisition).
pub(super) fn call_dominant_method(
    spec: &str,
    kwargs: &[(String, CallArgValue)],
) -> Result<DominantMethod, KerykeionError> {
    let strategy = call_literal_or(spec, kwargs, "strategy", "modern")?;
    match strategy.as_str() {
        "modern" => Ok(DominantMethod::Modern),
        "almuten_figuris" => Ok(DominantMethod::AlmutenFiguris),
        "elemental" => Ok(DominantMethod::Elemental),
        _ => Err(KerykeionError::InvalidConfiguration(format!(
            "{spec}: parameter \"strategy\" expects one of modern, almuten_figuris, elemental, got {strategy:?} (custom strategies are json-only and not wired yet)"
        ))),
    }
}

/// The shared dominants tally options for a `call` dominants target.
pub(super) fn call_dominants_config(
    spec: &str,
    kwargs: &[(String, CallArgValue)],
) -> Result<DominantsConfig, KerykeionError> {
    let active_points = call_opt_string_list(spec, kwargs, "active_points")?;
    let distribution = call_literal_or(spec, kwargs, "distribution_method", "weighted")?;
    let distribution = DistributionMethod::parse(&distribution)?;
    let weights = call_opt_weight_map(spec, kwargs, "custom_weights")?;
    let accidental = match call_kw(kwargs, "include_accidental_dignities") {
        None | Some(CallArgValue::Param(CoercedValue::Null)) => false,
        Some(CallArgValue::Param(CoercedValue::Bool(value))) => *value,
        Some(other) => {
            return Err(KerykeionError::InvalidConfiguration(format!(
                "{spec}: parameter \"include_accidental_dignities\" expects a boolean, got {other:?}"
            )));
        }
    };
    let breakdown = match call_kw(kwargs, "include_score_breakdown") {
        None | Some(CallArgValue::Param(CoercedValue::Null)) => false,
        Some(CallArgValue::Param(CoercedValue::Bool(value))) => *value,
        Some(other) => {
            return Err(KerykeionError::InvalidConfiguration(format!(
                "{spec}: parameter \"include_score_breakdown\" expects a boolean, got {other:?}"
            )));
        }
    };
    let mut config = DominantsConfig::new();
    config.active_points = active_points;
    config.distribution_method = distribution;
    config.custom_weights = weights;
    config.include_accidental_dignities = accidental;
    config.include_score_breakdown = breakdown;
    Ok(config)
}

/// Invoke the subject factory with the existing configured GeoNames transport.
/// Complete civil input uses the checked Source constructor; partial civil input
/// keeps its existing clock/default owner. Online completeness is decided only
/// by the location service, never by a blanket CLI refusal.
pub(super) fn run_call_birth_subject(
    profiles: &crate::profiles::StoredProfiles<'_>,
    auto_backend: &CliBackend,
    invoked: &crate::call::cli_call::InvokePlan,
    globals: GlobalFlags,
    warning_output: Option<&dyn crate::warning_output::WarningOutput>,
) -> Result<Product, Outcome> {
    let (data, cache_configuration) = call_birth_data(invoked.spec.as_str(), &invoked.kwargs)
        .map_err(|error| fail_with(&error, globals.traceback))?;
    let transport = crate::geonames::cli_geonames_transport(
        data.geonames_username.as_deref(),
        cache_configuration.expire_after_days,
    );
    transport.with_warning_output(warning_output, |transport| {
        run_call_birth_subject_using(
            profiles,
            auto_backend,
            &data,
            &cache_configuration,
            transport,
            globals,
        )
    })
}

/// Run the same actual birth consumer with a borrowed transport primitive.
/// Configuration/location/civil/host policy remains in the existing core owner.
/// This seam permits owned lookup controls without HTTP or a second executor.
pub(super) fn run_call_birth_subject_using<
    T: kerykeion_core::subjects::location::GeonamesTransport + ?Sized,
>(
    profiles: &crate::profiles::StoredProfiles<'_>,
    backend: &CliBackend,
    data: &BirthData,
    _cache_configuration: &CallCacheConfiguration,
    transport: &T,
    globals: GlobalFlags,
) -> Result<Product, Outcome> {
    let (subject, diagnostics) =
        acquire_call_birth_subject_using(profiles, backend, data, transport, globals)?;
    Ok(Product::diagnostic(Model::Subject(subject), diagnostics))
}

/// Acquire one subject through the existing checked constructor and retain its
/// diagnostic context for a consuming factory. Complete civil inputs use the
/// Source host owner; partial inputs retain their existing clock/default owner.
/// Original lookup, calendar, host and calculation failures reach the same
/// writer, without a second subject execution or model projection.
fn acquire_call_birth_subject_using<
    T: kerykeion_core::subjects::location::GeonamesTransport + ?Sized,
>(
    profiles: &crate::profiles::StoredProfiles<'_>,
    backend: &CliBackend,
    data: &BirthData,
    transport: &T,
    globals: GlobalFlags,
) -> Result<
    (
        kerykeion_core::foundation::models::Subject,
        crate::profiles::HostProfileContext,
    ),
    Outcome,
> {
    let complete = data.year.is_some()
        && data.month.is_some()
        && data.day.is_some()
        && data.hour.is_some()
        && data.minute.is_some();
    let mut diagnostics = complete
        .then(crate::invocation_services::timezone_paths)
        .map(crate::profiles::HostProfileContext::civil)
        .unwrap_or_default();
    // Reuse the same checked complete/legacy owners and ordered command packet
    // as stored subjects. Producer diagnostics must precede later failures and
    // model rendering, not be reconstructed from a successful final subject.
    profiles.retain_host_diagnostics(&mut diagnostics);
    let result = diagnostics.calculate_with_diagnostics(backend, data, transport, &mut |message| {
        profiles.diagnostic(message)
    });
    let subject = result.map_err(|error| {
        diagnostics.forward(crate::profiles::host_profile_failure(
            error,
            globals.traceback,
        ))
    })?;
    Ok((subject, diagnostics))
}

/// Invoke the ISO factory after required binding and its existing parse preflight.
/// The shared parser admits fields without an early UTC capacity projection;
/// this preflight retains precedence over ordinary parameter coercions. The
/// core factory owns location/key/conversion order and the original range
/// handler. Greenwich defaults and round-trip diagnostics stay with those owners.
pub(super) fn run_call_iso_subject(
    profiles: &crate::profiles::StoredProfiles<'_>,
    auto_backend: &CliBackend,
    invoked: &crate::call::cli_call::InvokePlan,
    globals: GlobalFlags,
    warning_output: Option<&dyn crate::warning_output::WarningOutput>,
) -> Result<Product, Outcome> {
    let spec = invoked.spec.as_str();
    let iso_raw = call_required_string(spec, &invoked.kwargs, "iso_utc_time")
        .map_err(|error| fail_with(&error, globals.traceback))?;
    kerykeion_core::foundation::time::parse_iso_utc_fields(&iso_raw)
        .map_err(|error| fail_with(&error, globals.traceback))?;
    let (mut data, cache_configuration) = call_birth_data(spec, &invoked.kwargs)
        .map_err(|error| fail_with(&error, globals.traceback))?;
    data.name = call_required_string(spec, &invoked.kwargs, "name")
        .map_err(|error| fail_with(&error, globals.traceback))?;
    let transport = crate::geonames::cli_geonames_transport(
        data.geonames_username.as_deref(),
        i64::from(kerykeion_core::subjects::location::DEFAULT_GEONAMES_CACHE_EXPIRE_AFTER_DAYS),
    );
    transport.with_warning_output(warning_output, |transport| {
        run_call_iso_subject_using(
            profiles,
            auto_backend,
            &kerykeion_core::subjects::subject::IsoUtcData {
                birth: data,
                iso_utc_time: iso_raw,
            },
            &cache_configuration,
            transport,
            globals,
        )
    })
}

/// Forward the actual ISO consumer to one existing checked location/host owner.
/// No coordinate defaults or timezone/frame policies are reproduced here; only
/// the configured paths, borrowed transport and final error/output roles compose.
pub(super) fn run_call_iso_subject_using<
    T: kerykeion_core::subjects::location::GeonamesTransport + ?Sized,
>(
    profiles: &crate::profiles::StoredProfiles<'_>,
    backend: &CliBackend,
    input: &kerykeion_core::subjects::subject::IsoUtcData,
    _cache_configuration: &CallCacheConfiguration,
    transport: &T,
    globals: GlobalFlags,
) -> Result<Product, Outcome> {
    let paths = crate::invocation_services::timezone_paths();
    let mut diagnostics = crate::profiles::HostProfileContext::from_paths(&paths);
    profiles.retain_host_diagnostics(&mut diagnostics);
    let subject = (|| -> Result<_, kerykeion_core::subjects::subject::HostSubjectError> {
        let birth = crate::environment_consumers::prepare_iso_host(input, transport, &paths)?;
        let mut diagnostic = |message: &str| profiles.diagnostic(message);
        let prepared =
            kerykeion_core::subjects::subject::PreparedSubject::from_civil_offset_with_warnings(
                &birth.birth,
                birth.offset_seconds,
                &mut diagnostic,
            )?;
        let subject = crate::subject_diagnostics::calculate(
            backend,
            &prepared,
            &birth.birth,
            &mut diagnostic,
        )?;
        // Retain the existing guard after the single real calculation. Neither
        // raw UTC text nor its precise parsed instant is reconstructed here.
        kerykeion_core::foundation::time::check_iso_round_trip(
            subject.julian_day,
            &birth.expected_utc,
            &input.iso_utc_time,
            &birth.timezone,
        )?;
        Ok(subject)
    })()
    .map_err(|error| {
        diagnostics.forward(crate::profiles::host_profile_failure(
            error,
            globals.traceback,
        ))
    })?;
    Ok(Product::diagnostic(Model::Subject(subject), diagnostics))
}

/// Invoke the current factory with the existing capture/clock/host services.
/// Explicit zones skip lookup; missing online locations use the configured
/// transport before the selected clock. No complete-online refusal remains.
pub(super) fn run_call_current_subject(
    profiles: &crate::profiles::StoredProfiles<'_>,
    auto_backend: &CliBackend,
    invoked: &crate::call::cli_call::InvokePlan,
    globals: GlobalFlags,
    warning_output: Option<&dyn crate::warning_output::WarningOutput>,
) -> Result<Product, Outcome> {
    let (data, cache_configuration) = call_birth_data(invoked.spec.as_str(), &invoked.kwargs)
        .map_err(|error| fail_with(&error, globals.traceback))?;
    let transport = crate::geonames::cli_geonames_transport(
        data.geonames_username.as_deref(),
        i64::from(kerykeion_core::subjects::location::DEFAULT_GEONAMES_CACHE_EXPIRE_AFTER_DAYS),
    );
    transport.with_warning_output(warning_output, |transport| {
        run_call_current_subject_using(
            profiles,
            auto_backend,
            &kerykeion_core::subjects::subject::CurrentData {
                birth: data,
                now_utc: None,
            },
            &cache_configuration,
            transport,
            globals,
        )
    })
}

/// Forward the actual current consumer to one checked core owner and writer.
/// Real captured fields/offsets reach the same subject executor without a model
/// conversion, repeated location lookup or dropped checked error/cause.
pub(super) fn run_call_current_subject_using<
    T: kerykeion_core::subjects::location::GeonamesTransport + ?Sized,
>(
    profiles: &crate::profiles::StoredProfiles<'_>,
    backend: &CliBackend,
    input: &kerykeion_core::subjects::subject::CurrentData,
    _cache_configuration: &CallCacheConfiguration,
    transport: &T,
    globals: GlobalFlags,
) -> Result<Product, Outcome> {
    let paths = crate::invocation_services::timezone_paths();
    let mut diagnostics = crate::profiles::HostProfileContext::civil(paths.clone());
    profiles.retain_host_diagnostics(&mut diagnostics);
    let subject = crate::environment_consumers::prepare_current_host(input, transport, &paths)
        .and_then(|birth| {
            diagnostics.calculate_with_diagnostics(backend, &birth, transport, &mut |message| {
                profiles.diagnostic(message)
            })
        })
        .map_err(|error| {
            diagnostics.forward(crate::profiles::host_profile_failure(
                error,
                globals.traceback,
            ))
        })?;
    Ok(Product::diagnostic(Model::Subject(subject), diagnostics))
}

/// Bind the birth convenience and compose existing subject/scoring services.
/// Only its six named birth arguments reach the subject constructor; scoring
/// options remain with the dominant factory. Extra subject keys keep their
/// existing CLI addressability/refusal contract. Default online construction
/// uses the configured transport rather than an unconditional input failure.
pub(super) fn run_call_birth_dominants(
    profiles: &crate::profiles::StoredProfiles<'_>,
    backend: &CliBackend,
    invoked: &crate::call::cli_call::InvokePlan,
    globals: GlobalFlags,
    warning_output: Option<&dyn crate::warning_output::WarningOutput>,
) -> Result<Product, Outcome> {
    let spec = invoked.spec.as_str();
    debug_assert_eq!(spec, "DominantsFactory.from_birth_data");
    let method = call_dominant_method(spec, &invoked.kwargs)
        .map_err(|error| fail_with(&error, globals.traceback))?;
    let config = call_dominants_config(spec, &invoked.kwargs)
        .map_err(|error| fail_with(&error, globals.traceback))?;
    match call_kw(&invoked.kwargs, "subject_kwargs") {
        None | Some(CallArgValue::Param(CoercedValue::Null)) => {}
        Some(CallArgValue::Subject(_)) => {
            return Err(fail_with(
                &KerykeionError::InternalError(format!(
                    "call target {spec} bound a subject to non-subject parameter \"subject_kwargs\""
                )),
                globals.traceback,
            ));
        }
        Some(_) => {
            return Err(fail_with(
                &KerykeionError::InvalidConfiguration(format!(
                    "{spec} takes no --param subject_kwargs document: extra subject keywords have no addressable spelling; pass a stored profile to DominantsFactory.from_subject instead."
                )),
                globals.traceback,
            ));
        }
    }
    let data = (|| {
        Ok::<_, KerykeionError>(BirthData {
            name: call_required_string(spec, &invoked.kwargs, "name")?,
            year: Some(call_required_i32(spec, &invoked.kwargs, "year")?),
            month: Some(call_required_i32(spec, &invoked.kwargs, "month")?),
            day: Some(call_required_i32(spec, &invoked.kwargs, "day")?),
            hour: Some(call_opt_integer(spec, &invoked.kwargs, "hour")?.unwrap_or(12)),
            minute: Some(call_opt_integer(spec, &invoked.kwargs, "minute")?.unwrap_or(0)),
            online: true,
            ..BirthData::default()
        })
    })()
    .map_err(|error| fail_with(&error, globals.traceback))?;
    let transport = crate::geonames::cli_geonames_transport(
        None,
        i64::from(kerykeion_core::subjects::location::DEFAULT_GEONAMES_CACHE_EXPIRE_AFTER_DAYS),
    );
    transport.with_warning_output(warning_output, |transport| {
        run_call_birth_dominants_using(
            profiles, backend, &data, method, &config, transport, globals,
        )
    })
}

/// Construct the original subject once, then invoke the existing scoring owner.
/// The borrowed transport is used only by the subject's location service. Its
/// host diagnostics survive both scoring failures and final rendering;
/// no subject fields, aspect rules or scoring algorithms are copied here.
pub(super) fn run_call_birth_dominants_using<
    T: kerykeion_core::subjects::location::GeonamesTransport + ?Sized,
>(
    profiles: &crate::profiles::StoredProfiles<'_>,
    backend: &CliBackend,
    data: &BirthData,
    method: DominantMethod,
    config: &DominantsConfig,
    transport: &T,
    globals: GlobalFlags,
) -> Result<Product, Outcome> {
    let (subject, diagnostics) =
        acquire_call_birth_subject_using(profiles, backend, data, transport, globals)?;
    let model =
        DominantsFactory::from_subject(&subject, DominantSelection::Method(method), config, None)
            .map_err(|error| diagnostics.forward(fail_with(&error, globals.traceback)))?;
    Ok(Product::diagnostic(Model::Dominants(model), diagnostics))
}
