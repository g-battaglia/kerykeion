//! Explicit CLI technique dispatch and acquisition order.
//!
//! Cohesive child owners bind and execute the selected factory over one backend;
//! native products and their diagnostics cross the existing late output boundary.

mod factories;
pub(crate) mod payload;
mod progressions;
mod subject_backed;
mod timing;

use crate::call_charts::call_required_arguments;
use factories::{
    run_call_birth_dominants, run_call_birth_subject, run_call_current_subject,
    run_call_iso_subject,
};
use payload::{Acquired, Model, Product};
use progressions::{run_call_ephemeris, run_call_progressions};
use subject_backed::local_subject_result;
use timing::{run_call_hours, run_call_sun_times, run_call_voc};

use crate::{
    CallArgValue, CliBackend, DominantsFactory, GlobalFlags, KerykeionError, Outcome, Path,
    current_backend, fail_with, resolve_store,
};

// The inline transport tests borrow the factory seams through test-only imports;
// their visibility stays confined to this module and its children.
#[cfg(test)]
use crate::{BirthData, CoercedValue, DominantMethod, DominantsConfig};
#[cfg(test)]
use factories::{
    CallCacheConfiguration, call_birth_data, run_call_birth_dominants_using,
    run_call_birth_subject_using, run_call_current_subject_using, run_call_iso_subject_using,
};

/// Retain the CPython TypeError for one or more required callable parameters.
/// The qualified callable name is supplied by the acquisition owner, including
/// `Owner.__init__` for a constructor. Names keep signature order, singular/
/// plural wording and the Oxford comma past two names. `kind` selects the
/// positional or keyword-only group returned by the shared requiredness owner.
/// This formatter runs at
/// invocation when `plan_call` leaves required parameters unfilled; it adds no
/// argument defaults or binding policy. `missing` must be nonempty.
/// An empty list violates that internal caller invariant and panics.
pub(crate) fn missing_method_args(
    spec: &str,
    missing: &[&str],
    kind: crate::call::cli_targets::ParamKind,
) -> KerykeionError {
    let quoted: Vec<String> = missing.iter().map(|name| format!("'{name}'")).collect();
    let (count, noun, names) = match quoted.as_slice() {
        [single] => (1_usize, "argument", single.clone()),
        [first, second] => (2_usize, "arguments", format!("{first} and {second}")),
        _ => {
            let (tail, head) = quoted.split_last().expect("at least three names");
            (
                quoted.len(),
                "arguments",
                format!("{}, and {tail}", head.join(", ")),
            )
        }
    };
    let kind = if kind == crate::call::cli_targets::ParamKind::KeywordOnly {
        "keyword-only"
    } else {
        "positional"
    };
    KerykeionError::InvalidType(format!(
        "{spec}() missing {count} required {kind} {noun}: {names}"
    ))
}

/// Exact local result family; external event/chart/subject-file delegates remain separate.
pub(crate) fn owns(spec: &str) -> bool {
    matches!(
        spec,
        "DominantsFactory.available_methods"
            | "SunTimesFactory.from_date"
            | "PlanetaryHoursFactory.from_datetime"
            | "VoidOfCourseMoonFactory.from_datetime"
            | "VoidOfCourseMoonFactory.from_iso_range"
            | "SecondaryProgressionFactory.compute"
            | "SecondaryProgressionFactory.compute_full"
            | "EphemerisDataFactory.get_ephemeris_data"
            | "EphemerisDataFactory.get_ephemeris_data_as_astrological_subjects"
            | "EphemerisDataFactory.iter_ephemeris_data"
            | "AstrologicalSubjectFactory.from_birth_data"
            | "AstrologicalSubjectFactory.from_iso_utc_time"
            | "AstrologicalSubjectFactory.from_current_time"
            | "DominantsFactory.from_birth_data"
            | "ZodiacalReleasingFactory.from_subject"
            | "DominantsFactory.from_subject"
            | "MidpointFactory.compute"
            | "MidpointFactory.compute_active_midpoint_points"
            | "PrimaryDirectionsFactory.compute"
            | "PrimaryDirectionsFactory.compute_speculum"
            | "AstroCartographyFactory.compute"
            | "PlanetaryNodesFactory.from_subject"
            | "RelocatedChartFactory.relocate"
            | "SolarArcFactory.compute"
            | "SolarArcFactory.compute_directed_subject"
            | "FixedStarDiscoveryFactory.find_prominent_stars"
    )
}
/// Select the existing local acquisition owner before creating body services.
///
/// The subject-backed fallback without supplied profiles binds its static/class
/// method before store/backend admission. Supplied profiles still resolve in the
/// selected owner before remaining binding failures; all other owners retain
/// their existing constructor/profile ordering. No output policy runs here.
pub(crate) fn acquire(
    profiles: &crate::profiles::StoredProfiles<'_>,
    invoked: &crate::call::cli_call::InvokePlan,
    globals: GlobalFlags,
    store_override: Option<&Path>,
) -> Result<Acquired, Outcome> {
    acquire_with_warning_output(profiles, invoked, globals, store_override, None)
}

/// Select the existing local acquisition owner before creating body services.
///
/// The subject-backed fallback without supplied profiles binds its static/class
/// method before store/backend admission. Supplied profiles still resolve in the
/// selected owner before remaining binding failures; all other owners retain
/// their existing constructor/profile ordering. No output policy runs here.
///
/// Preserve the selected acquisition/binding order while forwarding a live
/// warning writer only to the four source-cache subject creation consumers.
/// The writer is never retained by returned models or profile diagnostics.
pub(crate) fn acquire_with_warning_output(
    profiles: &crate::profiles::StoredProfiles<'_>,
    invoked: &crate::call::cli_call::InvokePlan,
    globals: GlobalFlags,
    store_override: Option<&Path>,
    warning_output: Option<&dyn crate::warning_output::WarningOutput>,
) -> Result<Acquired, Outcome> {
    let spec = invoked.spec.as_str();
    if spec == "DominantsFactory.available_methods" {
        if !invoked.kwargs.is_empty() {
            return Err(fail_with(
                &KerykeionError::InternalError(format!(
                    "call target {spec} takes no parameters but planned {:?}",
                    invoked.kwargs
                )),
                globals.traceback,
            ));
        }
        return Ok(Acquired::without_backend(Product::plain(Model::Methods(
            DominantsFactory::available_methods().to_vec(),
        ))));
    }
    // The selected non-instance owner binds before its body services unless
    // a supplied profile must resolve first. Existing local and ephemeris
    // owners keep their separately staged entry checks.
    let mut bind_before_services = true;
    /// The selected technique's existing profile/backend/output call signature.
    type TechniqueCall = fn(
        &crate::profiles::StoredProfiles<'_>,
        &CliBackend,
        &Path,
        &crate::call::cli_call::InvokePlan,
        GlobalFlags,
        Option<&dyn crate::warning_output::WarningOutput>,
    ) -> Result<Product, Outcome>;
    let invoke: TechniqueCall = match spec {
        "SunTimesFactory.from_date" => {
            |_, backend, _, invoked, globals, _| run_call_sun_times(backend, invoked, globals)
        }
        "PlanetaryHoursFactory.from_datetime" => {
            |_, backend, _, invoked, globals, _| run_call_hours(backend, invoked, globals)
        }
        "VoidOfCourseMoonFactory.from_datetime" | "VoidOfCourseMoonFactory.from_iso_range" => {
            |_, backend, _, invoked, globals, _| run_call_voc(backend, invoked, globals)
        }
        "SecondaryProgressionFactory.compute" | "SecondaryProgressionFactory.compute_full" => {
            |profiles, backend, store, invoked, globals, _| {
                run_call_progressions(profiles, backend, store, invoked, globals)
            }
        }
        "EphemerisDataFactory.get_ephemeris_data"
        | "EphemerisDataFactory.get_ephemeris_data_as_astrological_subjects"
        | "EphemerisDataFactory.iter_ephemeris_data" => {
            bind_before_services = false;
            |_, backend, _, invoked, globals, _| run_call_ephemeris(backend, invoked, globals)
        }
        "AstrologicalSubjectFactory.from_birth_data" => {
            |profiles, backend, _, invoked, globals, warning_output| {
                run_call_birth_subject(profiles, backend, invoked, globals, warning_output)
            }
        }
        "AstrologicalSubjectFactory.from_iso_utc_time" => {
            |profiles, backend, _, invoked, globals, warning_output| {
                run_call_iso_subject(profiles, backend, invoked, globals, warning_output)
            }
        }
        "AstrologicalSubjectFactory.from_current_time" => {
            |profiles, backend, _, invoked, globals, warning_output| {
                run_call_current_subject(profiles, backend, invoked, globals, warning_output)
            }
        }
        "DominantsFactory.from_birth_data" => {
            |profiles, backend, _, invoked, globals, warning_output| {
                run_call_birth_dominants(profiles, backend, invoked, globals, warning_output)
            }
        }
        _ => {
            bind_before_services = false;
            if !invoked
                .kwargs
                .iter()
                .any(|(_, value)| matches!(value, CallArgValue::Subject(_)))
            {
                call_required_arguments(invoked, false)
                    .map_err(|error| fail_with(&error, globals.traceback))?;
            }
            |profiles, backend, store, invoked, globals, _| {
                local_subject_result(profiles, backend, store, invoked, globals)
            }
        }
    };
    if bind_before_services
        && !invoked
            .kwargs
            .iter()
            .any(|(_, value)| matches!(value, CallArgValue::Subject(_)))
    {
        call_required_arguments(invoked, false)
            .map_err(|error| fail_with(&error, globals.traceback))?;
    }
    let store = resolve_store(store_override, globals.traceback)?;
    let backend = current_backend(globals.traceback)?;
    let product = invoke(profiles, &backend, &store, invoked, globals, warning_output)?;
    Ok(Acquired::new(product, backend))
}

#[cfg(test)]
mod subject_online_service_tests {
    use super::*;
    use chrono::TimeZone;
    use std::{
        ffi::OsString,
        path::PathBuf,
        sync::{
            Arc,
            atomic::{AtomicUsize, Ordering},
        },
    };

    /// Owned environment for selected data/GeoNames cache; no real credentials
    /// or user cache can be observed, even if the enclosing process supplies them.
    struct Environment(PathBuf);
    impl crate::invocation_services::CommandEnvironment for Environment {
        fn var_os(&self, key: &str) -> Option<OsString> {
            match key {
                "PYTHONTZPATH" => Some(OsString::new()),
                "KERYKEION_EPHE_PATH" => Some(self.0.clone().into_os_string()),
                "KERYKEION_GEONAMES_CACHE_NAME" => {
                    Some(self.0.join("owned-cache").into_os_string())
                }
                "KERYKEION_BACKEND" => Some("libephemeris".into()),
                _ => None,
            }
        }
    }
    struct Clock(Arc<AtomicUsize>);
    impl crate::invocation_services::CommandClock for Clock {
        fn now_utc(&self) -> chrono::DateTime<chrono::Utc> {
            self.0.fetch_add(1, Ordering::Relaxed);
            chrono::Utc.with_ymd_and_hms(2023, 6, 15, 12, 0, 0).unwrap()
        }
    }
    /// Local endpoints return only synthetic place metadata, never astronomy.
    /// A selected failure is returned at the first endpoint before any clock.
    struct Transport {
        fail: bool,
        search: AtomicUsize,
        zone: AtomicUsize,
    }
    impl kerykeion_core::subjects::location::GeonamesTransport for Transport {
        fn search_city(
            &self,
            query: &kerykeion_core::subjects::location::CitySearchQuery,
        ) -> Result<serde_json::Value, kerykeion_core::subjects::location::TransportError> {
            self.search.fetch_add(1, Ordering::Relaxed);
            assert_eq!(query.username, "owned-user");
            if self.fail {
                return Err(kerykeion_core::subjects::location::TransportError::new(
                    "owned lookup failure",
                ));
            }
            Ok(
                serde_json::json!({"geonames":[{"name":"Scope", "lat":"41.9", "lng":"12.5", "countryCode":"IT"}]}),
            )
        }
        fn timezone_for(
            &self,
            query: &kerykeion_core::subjects::location::TimezoneQuery,
        ) -> Result<serde_json::Value, kerykeion_core::subjects::location::TransportError> {
            self.zone.fetch_add(1, Ordering::Relaxed);
            assert_eq!(query.username, "owned-user");
            Ok(serde_json::json!({"timezoneId":"Scope/CallFactory"}))
        }
    }
    struct Files(PathBuf);
    impl Drop for Files {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// The call binder retains signed whole days independently of the legacy
    /// optional u32 field; only the selected session consumes the raw duration.
    #[test]
    fn call_birth_cache_configuration_keeps_signed_expiration() {
        for days in [
            i64::MIN,
            -2,
            -1,
            0,
            30,
            i64::from(u32::MAX),
            i64::from(u32::MAX) + 1,
            i64::MAX,
        ] {
            let (data, configuration) = call_birth_data(
                "AstrologicalSubjectFactory.from_birth_data",
                &[(
                    "cache_expire_after_days".into(),
                    CallArgValue::Param(CoercedValue::Int(days)),
                )],
            )
            .unwrap();
            assert_eq!(configuration.expire_after_days, days);
            assert_eq!(data.cache_expire_after_days, u32::try_from(days).ok());
        }
    }

    #[test]
    fn actual_subject_consumers_resolve_incomplete_online_locations_once() {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        for kind in ["birth", "iso", "current", "dominants"] {
            for fail in [true, false] {
                let path = std::env::temp_dir().join(format!(
                    "kerykeion-call-location-{}-{}",
                    std::process::id(),
                    NEXT.fetch_add(1, Ordering::Relaxed)
                ));
                std::fs::create_dir_all(&path).unwrap();
                let files = Files(path);
                let clock_reads = Arc::new(AtomicUsize::new(0));
                let services = Arc::new(crate::invocation_services::CommandServices {
                    environment: Some(Arc::new(Environment(files.0.clone()))),
                    clock: Some(Arc::new(Clock(clock_reads.clone()))),
                    ..Default::default()
                });
                crate::invocation_services::with_services(services, || {
                    let backend = crate::current_backend(false).unwrap();
                    let data = BirthData {
                        online: true,
                        city: Some("Scope".into()),
                        nation: Some("IT".into()),
                        year: Some(2023),
                        month: Some(6),
                        day: Some(15),
                        hour: Some(12),
                        minute: Some(0),
                        geonames_username: Some("owned-user".into()),
                        suppress_geonames_warning: true,
                        cache_expire_after_days: Some(0),
                        ..BirthData::default()
                    };
                    let cache_configuration = CallCacheConfiguration {
                        expire_after_days: 0,
                    };
                    let transport = Transport {
                        fail,
                        search: AtomicUsize::new(0),
                        zone: AtomicUsize::new(0),
                    };
                    let profiles = crate::profiles::StoredProfiles::default();
                    let result = match kind {
                        "birth" => run_call_birth_subject_using(
                            &profiles,
                            &backend,
                            &data,
                            &cache_configuration,
                            &transport,
                            GlobalFlags::default(),
                        ),
                        "iso" => run_call_iso_subject_using(
                            &profiles,
                            &backend,
                            &kerykeion_core::subjects::subject::IsoUtcData {
                                birth: data,
                                iso_utc_time: "2023-06-15T12:00:00Z".into(),
                            },
                            &cache_configuration,
                            &transport,
                            GlobalFlags::default(),
                        ),
                        "current" => run_call_current_subject_using(
                            &profiles,
                            &backend,
                            &kerykeion_core::subjects::subject::CurrentData {
                                birth: data,
                                now_utc: None,
                            },
                            &cache_configuration,
                            &transport,
                            GlobalFlags::default(),
                        ),
                        "dominants" => run_call_birth_dominants_using(
                            &profiles,
                            &backend,
                            &data,
                            DominantMethod::Modern,
                            &DominantsConfig::new(),
                            &transport,
                            GlobalFlags::default(),
                        ),
                        _ => unreachable!(),
                    };
                    let outcome = match result {
                        Err(outcome) => outcome,
                        Ok(_) => panic!("owned missing zone must prevent astronomy"),
                    };
                    assert!(outcome.stdout.is_empty());
                    assert_eq!(transport.search.load(Ordering::Relaxed), 1);
                    assert_eq!(transport.zone.load(Ordering::Relaxed), usize::from(!fail));
                    assert_eq!(
                        clock_reads.load(Ordering::Relaxed),
                        usize::from(!fail && kind == "current")
                    );
                    if fail {
                        assert_eq!(
                            outcome.code,
                            crate::EXIT_NETWORK,
                            "{kind}: {}",
                            outcome.stderr
                        );
                        assert!(outcome.stderr.contains("owned lookup failure"));
                        assert!(!outcome.stderr.contains("Unknown timezone"));
                    } else {
                        assert_eq!(
                            outcome.code,
                            crate::EXIT_KERYKEION,
                            "{kind}: {}",
                            outcome.stderr
                        );
                        // ISO resolves missing coordinates but retains its
                        // default target timezone rather than adopting the
                        // fetched timezone. Current capture does adopt it.
                        let key = if kind == "iso" {
                            "Etc/GMT"
                        } else {
                            "Scope/CallFactory"
                        };
                        assert_eq!(
                            outcome.stderr,
                            format!(
                                "kerykeion: error: Unknown timezone: '{key}'. Use a valid IANA timezone name (e.g. 'Europe/Rome', 'America/New_York').\n"
                            ),
                            "{kind}"
                        );
                    }
                });
            }
        }
    }
}
