//! Compare specialized Lib adapter results and admission to the pinned SDK.

use std::fs;
use std::path::PathBuf;
use std::process::Command;

use kerykeion_backend_libephemeris::{
    CapturedNativeConfiguration, LEB_MODE_ENV, LEB_PATH_ENV, LibEphemerisBackend, RawStarError,
};
use kerykeion_core::backend::diagnostics::LebInventoryService;
use kerykeion_core::backend::session::configuration::{PositionConfiguration, SiderealSelection};
use kerykeion_core::foundation::error::KerykeionError;
use libephemeris_core::api::{
    FLG_SIDEREAL, FLG_SPEED, FLG_SWIEPH, FLG_TOPOCTR, MOON, SIDM_LAHIRI, SUN,
};
use libephemeris_core::config::ConfigurationSources;
use libephemeris_core::context::Observer;
use libephemeris_core::events::ECL2HOR;
use libephemeris_core::heliacal::parse_observer_optics;
use libephemeris_core::trace::{TraceEvent, capture_events};

#[allow(dead_code)]
mod support;
use support::native_context;

#[test]
fn scoped_phenomena_matches_all_native_words_and_restores_observer() {
    let path = native_context::core_file();
    let mut adapter = LibEphemerisBackend::with_leb_file(path.clone()).unwrap();
    let day = 2_460_111.020_833_333_5;
    let site = (12.5, 41.9, 100.0);
    let flags = FLG_SWIEPH | FLG_SPEED | FLG_SIDEREAL | FLG_TOPOCTR;
    let frame = PositionConfiguration {
        flags: Some(flags),
        zodiac: None,
        perspective: None,
        sidereal: Some(SiderealSelection::Raw(SIDM_LAHIRI, 0.0, 0.0)),
        observer: Some(site),
    };
    let mut builder = native_context::bound_context([path]).primary_session_builder();
    builder
        .sid_mode(SIDM_LAHIRI, 0.0, 0.0)
        .topo(site.0, site.1, site.2);
    let sdk = builder.build().unwrap();
    let expected = sdk.pheno_ut(day, MOON, flags).unwrap();
    assert!(expected.diagnostic.is_empty());
    let actual = adapter.facade_pheno_ut(day, MOON, flags, &frame).unwrap();
    assert_eq!(actual.0, expected.returned_flags);
    assert_eq!(
        actual.1.map(f64::to_bits),
        expected.values.map(f64::to_bits)
    );

    let bad_site = (12.5, 91.0, 100.0);
    let cause = Observer::new(bad_site.0, bad_site.1, bad_site.2).unwrap_err();
    let bad_frame = PositionConfiguration {
        observer: Some(bad_site),
        ..frame
    };
    assert!(matches!(
        adapter.facade_pheno_ut(day, MOON, flags, &bad_frame),
        Err(KerykeionError::InvalidCoordinates(message))
            if message == format!("libephemeris backend: invalid observer: {cause:?}")
    ));
    let omitted = PositionConfiguration {
        observer: None,
        ..frame
    };
    assert!(matches!(
        adapter.facade_pheno_ut(day, MOON, flags, &omitted),
        Err(KerykeionError::InvalidConfiguration(message))
            if message == "topocentric pheno requires an explicit observer"
    ));
    let actual = adapter.facade_pheno_ut(day, MOON, flags, &frame).unwrap();
    assert_eq!(
        actual.1.map(f64::to_bits),
        expected.values.map(f64::to_bits)
    );
}

#[test]
fn visibility_preflight_matches_sdk_sun_moon_admission_and_error_precedence() {
    let path = native_context::core_file();
    let day = 2_460_111.020_833_333_5;
    let site = [12.5, 41.9, 100.0];
    let atmo = [1_013.25, 15.0, 50.0, 0.0];
    let adapter = LibEphemerisBackend::with_leb_file(path.clone()).unwrap();
    let mut context = native_context::bound_context([path]);
    context.set_observer(Observer::new(site[0], site[1], site[2]).unwrap());
    let sdk = context.primary_session_builder().build().unwrap();

    let ((), expected_events) = capture_events(|| {
        for body in [SUN, MOON] {
            let place = sdk.calc_ut(day, body, FLG_TOPOCTR).unwrap();
            sdk.azalt(
                day,
                ECL2HOR,
                site,
                atmo[0],
                atmo[1],
                place.values[0],
                place.values[1],
            )
            .unwrap();
        }
    });
    let successful_bodies: Vec<_> = expected_events
        .iter()
        .filter_map(|event| match event {
            TraceEvent::Record { body, .. } => Some(*body),
            _ => None,
        })
        .collect();
    assert_eq!(successful_bodies, [SUN, MOON]);
    let (result, actual_events) =
        capture_events(|| adapter.vis_limit_mag_preflight(day, site, atmo, &[], FLG_SWIEPH));
    result.unwrap();
    assert_eq!(actual_events, expected_events);

    let viewer = [f64::INFINITY, 1.0];
    let cause = parse_observer_optics(&viewer, FLG_SWIEPH).unwrap_err();
    let day = f64::NAN;
    let (result, events) =
        capture_events(|| adapter.vis_limit_mag_preflight(day, site, atmo, &viewer, FLG_SWIEPH));
    assert!(matches!(
        result,
        Err(RawStarError::Calculation(KerykeionError::InvalidConfiguration(message)))
            if message == format!("libephemeris backend: visual limiting magnitude failed (jd={day}): {cause:?}")
    ));
    assert!(events.is_empty());
}

#[test]
fn captured_configuration_preserves_actual_sdk_malformed_config_warning() {
    const CHILD: &str = "KERYKEION_WARNINGS_CONTRACT_CHILD";
    if let Some(config) = std::env::var_os(CHILD) {
        let config = PathBuf::from(config);
        let home = config.parent().unwrap();
        let environment = std::env::vars_os()
            .filter_map(|(name, value)| Some((name.into_string().ok()?, value.into_string().ok()?)))
            .filter(|(name, _)| name.starts_with("LIBEPHEMERIS_"))
            .collect();
        let cwd = std::env::current_dir().unwrap();
        assert_eq!(cwd, home.canonicalize().unwrap());
        let sources = ConfigurationSources::load(environment, Some(&cwd), Some(home.to_owned()));
        let expected: Vec<_> = sources.warnings().iter().map(ToString::to_string).collect();
        assert_eq!(expected.len(), 1);
        assert!(expected[0].contains(config.to_str().unwrap()));
        let capture = CapturedNativeConfiguration::capture(home.to_owned(), Some("leb")).unwrap();
        assert_eq!(capture.warnings().collect::<Vec<_>>(), expected);
        assert_eq!(
            capture
                .for_mode(Some("auto"))
                .unwrap()
                .warnings()
                .collect::<Vec<_>>(),
            expected
        );
        return;
    }
    let scratch =
        std::env::temp_dir().join(format!("kerykeion-warning-contract-{}", std::process::id()));
    fs::create_dir(&scratch).unwrap();
    let config = scratch.join("malformed.toml");
    fs::write(&config, "[libephemeris]\nprecision = [\n").unwrap();
    let child = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "captured_configuration_preserves_actual_sdk_malformed_config_warning",
            "--nocapture",
        ])
        .current_dir(&scratch)
        .env("LIBEPHEMERIS_CONFIG", &config)
        .env("LIBEPHEMERIS_ENV_FILE", scratch.join("missing.env"))
        .env(CHILD, config)
        .output()
        .unwrap();
    fs::remove_dir_all(scratch).unwrap();
    let stdout = String::from_utf8_lossy(&child.stdout);
    assert!(
        child.status.success() && stdout.contains("1 passed"),
        "{stdout}\n{}",
        String::from_utf8_lossy(&child.stderr)
    );
}

#[allow(
    unsafe_code,
    reason = "The child alone maps a private fixture after all writes have ended."
)]
#[test]
fn explicit_default_mapping_uses_selected_file_and_preserves_generation() {
    const CHILD: &str = "KERYKEION_DEFAULT_MAPPING_CONTRACT_CHILD";
    if let Some(fixture) = std::env::var_os(CHILD) {
        let path = PathBuf::from(fixture);
        // SAFETY: The parent finished copying the private fixture before
        // spawning this test. The child never writes it, and the parent waits
        // for process exit before removing it. No image leaves this child.
        let admission = unsafe { LibEphemerisBackend::with_default_immutable_release() };
        if !path.exists() {
            assert!(
                matches!(admission, Err(KerykeionError::BackendFailure(message))
                if message.starts_with(&format!("cannot map {}:", path.display())))
            );
            return;
        }
        let mut owner = admission.unwrap();
        let bytes = usize::try_from(fs::metadata(&path).unwrap().len()).unwrap();
        assert_eq!(owner.mapped_file_bytes(), bytes);
        assert_eq!(owner.memory_usage().0, 0);
        assert_eq!(
            owner.leb_inventory().unwrap().files,
            [path.display().to_string()]
        );
        let original = owner.calc_ut_raw(2_451_545.0, SUN, FLG_SWIEPH).unwrap();
        owner.close();
        assert_eq!(owner.mapped_file_bytes(), 0);
        owner.reopen().unwrap();
        assert_eq!(owner.mapped_file_bytes(), bytes);
        let reopened = owner.calc_ut_raw(2_451_545.0, SUN, FLG_SWIEPH).unwrap();
        assert_eq!(reopened.0.map(f64::to_bits), original.0.map(f64::to_bits));
        assert_eq!(reopened.1, original.1);
        return;
    }

    let scratch =
        std::env::temp_dir().join(format!("kerykeion-mapping-contract-{}", std::process::id()));
    fs::create_dir(&scratch).unwrap();
    let path = scratch.join("base_core.leb2");
    fs::copy(native_context::core_file(), &path).unwrap();
    let results: Vec<_> = [path, scratch.join("missing.leb2")]
        .into_iter()
        .map(|fixture| {
            Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "explicit_default_mapping_uses_selected_file_and_preserves_generation",
                    "--nocapture",
                ])
                .env("HOME", &scratch)
                .env(LEB_MODE_ENV, "leb")
                .env(LEB_PATH_ENV, format!(" {} ", fixture.display()))
                .env(CHILD, fixture)
                .output()
                .unwrap()
        })
        .collect();
    fs::remove_dir_all(scratch).unwrap();
    for child in results {
        let stdout = String::from_utf8_lossy(&child.stdout);
        assert!(
            child.status.success() && stdout.contains("1 passed"),
            "{stdout}\n{}",
            String::from_utf8_lossy(&child.stderr)
        );
    }
}
