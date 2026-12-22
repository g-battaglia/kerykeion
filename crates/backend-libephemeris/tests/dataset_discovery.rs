//! Source-precedence discovery setup: resolution, TOML and error taxonomy.
//!
//! The data-free legs are fully exercised here against injected
//! environment values and temporary directories (parallel-safe: no
//! process-global mutation, only environment reads). Successful binds
//! over real reviewed groups and the natal smoke path are recorded as
//! the exact pending battery in the slice record: the local
//! `~/.libephemeris/leb` installation no longer matches the pinned
//! producer manifest (every base/medium group digest-mismatched, verified
//! on the clean tree), so no bind can succeed in this environment.
//! Temporary TOML files and directories are removed afterwards; they are
//! ephemeral inputs, not fixtures.

use std::path::PathBuf;

use kerykeion_backend_libephemeris::discovery::{
    discovered_leb_directory_with, read_toml_precision,
};
use kerykeion_backend_libephemeris::{
    LebDiscoveryEnv, LebDiscoveryOptions, LibEphemerisBackend, discovered_leb_directory,
};
use kerykeion_core::backend::diagnostics::LebInventoryService;
use kerykeion_core::foundation::error::KerykeionError;

/// Injected legs with the real home directory and no overrides.
fn home_env() -> LebDiscoveryEnv {
    LebDiscoveryEnv {
        home: Some(PathBuf::from(std::env::var("HOME").expect("HOME is set"))),
        ..LebDiscoveryEnv::default()
    }
}

/// Unwrap the error leg of a discovery setup (the backend owns no `Debug`).
fn setup_error(options: LebDiscoveryOptions, env: &LebDiscoveryEnv) -> KerykeionError {
    match LibEphemerisBackend::with_discovered_setup_in(options, env) {
        Ok(_) => panic!("expected a discovery failure"),
        Err(error) => error,
    }
}

/// Write an ephemeral TOML file, returning its path.
fn write_toml(name: &str, body: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("mig02b-368-{name}-{}.toml", std::process::id()));
    std::fs::write(&path, body).expect("temp TOML is writable");
    path
}

/// Make an empty `leb/` root at a temporary location.
fn empty_leb_root(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("mig02b-368-{name}-{}", std::process::id()));
    std::fs::create_dir_all(root.join("leb")).expect("temp root is writable");
    root
}

#[test]
fn discovered_setup_error_taxonomy_needs_no_data() {
    // An invalid explicit tier is a loud configuration error.
    let error = setup_error(
        LebDiscoveryOptions {
            tier: Some("ultra".to_owned()),
            ..LebDiscoveryOptions::default()
        },
        &home_env(),
    );
    assert!(matches!(error, KerykeionError::InvalidConfiguration(_)));

    // An explicitly configured but unreadable TOML file is a hard error.
    let error = setup_error(
        LebDiscoveryOptions {
            toml_file: Some(std::env::temp_dir().join("mig02b-368-absent.toml")),
            ..LebDiscoveryOptions::default()
        },
        &home_env(),
    );
    assert!(matches!(error, KerykeionError::IoError { .. }));

    // Horizons owns metadata and data-independent scalar frames without
    // transport. Planetary phenomena remain unclaimed; Skyfield needs its SPK.
    {
        let mode = "horizons";
        let backend = LibEphemerisBackend::with_discovered_setup_in(
            LebDiscoveryOptions::default(),
            &LebDiscoveryEnv {
                mode: Some(mode.to_owned()),
                ..home_env()
            },
        )
        .expect("Horizons setup owns a client without requiring a local SPK");
        assert!(backend.is_serving());
        let diagnostics =
            kerykeion_core::backend::diagnostics::DiagnosticsService::diagnostics(&backend);
        assert_eq!(
            diagnostics.mode,
            kerykeion_core::backend::diagnostics::CalculationModeStatus::LibEphemeris {
                mode: kerykeion_core::backend::diagnostics::LebCalculationMode::Horizons,
                precision_tier: "medium".into(),
                network_policy: "allow".into(),
            }
        );
        let inventory = backend.leb_inventory().expect("remote inventory metadata");
        assert!(!inventory.is_ready());
        assert!(inventory.files.is_empty());
        let delta = kerykeion_core::backend::TimeAngleService::delta_t_days(&backend, 2_451_545.0)
            .expect("native scalar time requires no ephemeris or transport");
        assert!(delta.is_finite());
        let error = kerykeion_core::backend::PhenomenaService::phenomena(
            &backend,
            2_451_545.0,
            kerykeion_core::configuration::settings::BodyId(4),
        )
        .expect_err("unclaimed typed phenomena must refuse before native acquisition");
        assert!(
            matches!(error, KerykeionError::UnsupportedCapability { .. }),
            "mode {mode}: wrong taxonomy: {error:?}"
        );
        assert!(
            format!("{error:?}").contains("non_leb_leg_wiring"),
            "mode {mode}: must name the missing composition: {error:?}"
        );
    }

    let error = setup_error(
        LebDiscoveryOptions {
            directory: Some(PathBuf::from("/definitely/not/here-skyfield")),
            tier: Some("medium".to_owned()),
            ..LebDiscoveryOptions::default()
        },
        &LebDiscoveryEnv {
            mode: Some("skyfield".to_owned()),
            ..home_env()
        },
    );
    assert!(matches!(error, KerykeionError::BackendFailure(_)));
    assert!(format!("{error:?}").contains("SpkFileNotFound"));

    // `auto` passes mode validation and reaches the directory leg: an
    // explicit non-directory fails without consulting later legs (the
    // Leb leg was selected, nothing was substituted).
    let error = setup_error(
        LebDiscoveryOptions {
            directory: Some(PathBuf::from("/definitely/not/here-391")),
            ..LebDiscoveryOptions::default()
        },
        &LebDiscoveryEnv {
            mode: Some("auto".to_owned()),
            ..home_env()
        },
    );
    assert!(
        matches!(error, KerykeionError::InvalidConfiguration(_)),
        "auto must reach the directory leg: {error:?}"
    );

    // An explicit non-directory fails without consulting later legs.
    let error = setup_error(
        LebDiscoveryOptions {
            directory: Some(PathBuf::from("/definitely/not/here-368")),
            ..LebDiscoveryOptions::default()
        },
        &home_env(),
    );
    assert!(matches!(error, KerykeionError::InvalidConfiguration(_)));

    // No directory anywhere is a hard error naming the legs.
    let empty_home = std::env::temp_dir().join(format!("mig02b-368-home-{}", std::process::id()));
    std::fs::create_dir_all(&empty_home).expect("temp home is writable");
    let error = setup_error(
        LebDiscoveryOptions {
            tier: Some("base".to_owned()),
            ..LebDiscoveryOptions::default()
        },
        &LebDiscoveryEnv {
            data_dir: Some("/definitely/not/here-368".to_owned()),
            home: Some(empty_home.clone()),
            ..LebDiscoveryEnv::default()
        },
    );
    match error {
        KerykeionError::InvalidConfiguration(message) => {
            assert!(
                message.contains("LIBEPHEMERIS_DATA_DIR")
                    || message.contains("no LEB data directory"),
                "names the legs: {message}"
            );
        }
        other => panic!("expected InvalidConfiguration, got {other:?}"),
    }
    std::fs::remove_dir_all(&empty_home).ok();
}

#[test]
fn discovered_directory_resolution_needs_no_groups() {
    // An explicit existing directory wins regardless of the live env.
    let root = empty_leb_root("explicit");
    let resolved =
        discovered_leb_directory(Some(root.join("leb"))).expect("explicit dir always wins");
    assert_eq!(resolved, root.join("leb"));
    std::fs::remove_dir_all(&root).ok();

    // Injected legs pin the rest of the precedence without any groups.
    let root = empty_leb_root("override");
    let resolved = discovered_leb_directory_with(
        None,
        root.to_str(),
        Some(PathBuf::from("/definitely/not/home-368")),
    )
    .expect("env override dir");
    assert_eq!(resolved, root.join("leb"));
    std::fs::remove_dir_all(&root).ok();

    // An empty env leg falls through to the injected home default.
    let fake_home =
        std::env::temp_dir().join(format!("mig02b-368-fakehome-{}", std::process::id()));
    std::fs::create_dir_all(fake_home.join(".libephemeris").join("leb"))
        .expect("fake home is writable");
    let resolved = discovered_leb_directory_with(None, Some(""), Some(fake_home.clone()))
        .expect("home default");
    assert_eq!(resolved, fake_home.join(".libephemeris").join("leb"));
    std::fs::remove_dir_all(&fake_home).ok();
}

#[test]
fn toml_precision_roundtrip_through_real_files() {
    let toml = write_toml(
        "roundtrip",
        "# local setup\n  precision = \"base\"  # trailing\n[engine]\nprecision = \"medium\"\n",
    );
    let found = read_toml_precision(&toml).expect("readable toml");
    assert_eq!(found.as_deref(), Some("base"));
    std::fs::remove_file(&toml).ok();

    let toml = write_toml("keyless", "[engine]\nmode = \"leb\"\n");
    let found = read_toml_precision(&toml).expect("readable toml");
    assert_eq!(found, None);
    std::fs::remove_file(&toml).ok();
}

#[test]
fn discovered_cumulative_binds_the_resolved_eligible_set() {
    // Blocked battery: needs the real reviewed distribution (the local
    // installation currently drifts from the pinned manifest, so this
    // fails loudly here and runs once the owner restores/re-pins).
    let env = LebDiscoveryEnv {
        precision: Some("medium".to_owned()),
        home: Some(PathBuf::from(std::env::var("HOME").expect("HOME is set"))),
        ..LebDiscoveryEnv::default()
    };
    let mut backend = LibEphemerisBackend::with_discovered_cumulative_setup_in(
        LebDiscoveryOptions::default(),
        &env,
    )
    .expect("real cumulative discovery needs reviewed Base+Medium groups");
    let inventory = backend.leb_inventory().expect("inventory");
    assert!(inventory.is_ready());
    assert_eq!(inventory.files.len(), 8);
    assert!(
        inventory.files[..4]
            .iter()
            .all(|path| path.contains("base_"))
    );
    assert!(
        inventory.files[4..]
            .iter()
            .all(|path| path.contains("medium_"))
    );
    // Close/reopen replays the preserved discovery selection, not the live
    // process environment.
    backend.close();
    assert!(!backend.is_serving());
    backend
        .reopen()
        .expect("reopen replays DiscoveredCumulative");
    assert!(backend.is_serving());
    assert_eq!(backend.leb_inventory().expect("inventory").files.len(), 8);
}

/// Existing NativeJpl Session words, not an independent astronomical oracle.
#[test]
fn skyfield_setup_owns_spk_without_leb_and_preserves_native_words() {
    use kerykeion_core::backend::diagnostics::{
        CoverageService, DiagnosticsService, LebCalculationMode,
    };
    use kerykeion_core::backend::{
        DataIdentityService, EphemerisSource, PositionRequest, PositionService,
    };
    use libephemeris_core::context::{EphemerisContext, NetworkPolicy, ProviderMode, Tier};
    let directory = home_env().home.unwrap().join(".libephemeris");
    let path = directory.join("de440.bsp");
    assert_eq!(std::fs::metadata(&path).unwrap().len(), 119_799_808);
    let options = LebDiscoveryOptions {
        directory: Some(directory),
        tier: Some("medium".into()),
        ..Default::default()
    };
    let env = LebDiscoveryEnv {
        mode: Some("skyfield".into()),
        ..home_env()
    };
    let mut backend = LibEphemerisBackend::with_discovered_cumulative_setup_in(options, &env)
        .expect("skyfield must bind its real SPK without requiring LEB groups");
    let mut context = EphemerisContext::new()
        .with_mode(ProviderMode::NativeJpl)
        .with_tier(Tier::Medium)
        .with_network_policy(Some(NetworkPolicy::Auto));
    let key = context.spk_registry_mut().register_file(&path).unwrap();
    libephemeris_core::spk::register_all_naif_targets(context.spk_registry_mut(), &key).unwrap();
    let session = libephemeris_core::native::Session::from_context(context);
    for body in [0, 4] {
        for flags in [258, 2306, 4354] {
            let expected = session.calc_ut(2451545.0, body, flags).unwrap();
            let actual = backend.calc_ut_raw(2451545.0, body, flags).unwrap();
            assert_eq!(
                actual.0.map(f64::to_bits),
                expected.values.map(f64::to_bits)
            );
            assert_eq!(actual.1, expected.returned_flags);
            let expected = session.calc(2451545.0, body, flags).unwrap();
            let actual = backend.calc_tt_raw(2451545.0, body, flags).unwrap();
            assert_eq!(
                actual.0.map(f64::to_bits),
                expected.values.map(f64::to_bits)
            );
            assert_eq!(actual.1, expected.returned_flags);
        }
    }
    let request = PositionRequest {
        julian_day: 2451545.0,
        body: kerykeion_core::configuration::settings::BodyId(0),
        point: kerykeion_core::foundation::points::AstrologicalPoint::Sun,
        zodiac: kerykeion_core::foundation::enums::ZodiacType::Tropical,
        sidereal: None,
        custom_ayanamsa_t0: None,
        custom_ayanamsa_ayan_t0: None,
        perspective: kerykeion_core::foundation::systems::Perspective::ApparentGeocentric,
        observer: None,
        planetocentric_center: None,
    };
    let typed = backend.position(&request).unwrap();
    let expected = session.calc_ut(request.julian_day, 0, 258).unwrap();
    assert_eq!(
        [
            typed.longitude,
            typed.latitude,
            typed.distance,
            typed.longitude_speed,
            typed.latitude_speed,
            typed.distance_speed
        ]
        .map(f64::to_bits),
        expected.values.map(f64::to_bits)
    );
    assert_eq!(typed.source, EphemerisSource::Jpl);
    let equatorial = session.calc_ut(request.julian_day, 0, 2306).unwrap();
    assert_eq!(typed.declination.to_bits(), equatorial.values[1].to_bits());
    backend.set_sid_mode(1, 0.0, 0.0);
    let mut configured = session.to_builder();
    configured.sid_mode(1, 0.0, 0.0);
    let sidereal_flags = libephemeris_core::constants::FLG_SWIEPH
        | libephemeris_core::constants::FLG_SPEED
        | libephemeris_core::constants::FLG_SIDEREAL;
    let expected = configured
        .build()
        .unwrap()
        .calc_ut(request.julian_day, 0, sidereal_flags)
        .unwrap();
    let actual = backend
        .calc_ut_raw(request.julian_day, 0, sidereal_flags)
        .unwrap();
    assert_eq!(
        actual.0.map(f64::to_bits),
        expected.values.map(f64::to_bits)
    );
    assert_eq!(actual.1, expected.returned_flags);
    let identity = backend.data_identity();
    assert_eq!(identity.source, EphemerisSource::Jpl);
    assert_eq!(identity.requested_source, EphemerisSource::Jpl);
    assert!(identity.source_is_requested);
    assert_eq!(identity.data_path.as_deref(), path.to_str());
    let inventory = backend.leb_inventory().unwrap();
    assert!(!inventory.is_ready());
    assert!(inventory.files.is_empty());
    assert!(backend.body_coverage(0, 2451545.0).is_none());
    let token = backend.start_tracing();
    backend.calc_ut_raw(2451545.0, 0, 258).unwrap();
    assert_eq!(
        backend.trace_snapshot().get(&0).map(String::as_str),
        Some("Skyfield")
    );
    assert!(backend.reset_tracing(token));
    backend.reset_session().unwrap();
    backend.close();
    assert!(!backend.is_serving());
    assert!(backend.calc_ut_raw(2451545.0, 0, 258).is_err());
    let closed = backend.data_identity();
    assert_eq!(closed.requested_source, EphemerisSource::Jpl);
    assert!(closed.data_path.is_none());
    backend.reopen().unwrap();
    assert!(backend.is_serving());
    assert_eq!(backend.data_identity(), identity);
    assert_eq!(
        backend.diagnostics().mode,
        kerykeion_core::backend::diagnostics::CalculationModeStatus::LibEphemeris {
            mode: LebCalculationMode::Skyfield,
            precision_tier: "medium".into(),
            network_policy: "allow".into(),
        }
    );
    let actual = backend.calc_ut_raw(2451545.0, 0, 258).unwrap();
    let expected = session.calc_ut(2451545.0, 0, 258).unwrap();
    assert_eq!(
        actual.0.map(f64::to_bits),
        expected.values.map(f64::to_bits)
    );
}

#[test]
fn skyfield_setup_missing_and_malformed_spk_are_native_failures() {
    let directory = empty_leb_root("skyfield-spk-errors");
    let options = LebDiscoveryOptions {
        directory: Some(directory.clone()),
        tier: Some("medium".into()),
        ..Default::default()
    };
    let env = LebDiscoveryEnv {
        mode: Some("skyfield".into()),
        ..home_env()
    };
    let missing = setup_error(options.clone(), &env);
    assert!(matches!(missing, KerykeionError::BackendFailure(_)));
    assert!(format!("{missing:?}").contains("SpkFileNotFound"));
    std::fs::write(directory.join("de440.bsp"), b"malformed SPK").unwrap();
    let malformed = setup_error(options, &env);
    std::fs::remove_dir_all(directory).unwrap();
    assert!(matches!(malformed, KerykeionError::BackendFailure(_)));
    assert!(format!("{malformed:?}").contains("Spk"));
}
