//! Data-free remote-owner scalar admission against the same public native SDK.

use super::*;
use crate::backend::diagnostics::LebInventoryService;
use libephemeris_core::context::NetworkPolicy;
use libephemeris_core::native::Session;
use std::sync::atomic::{AtomicU64, Ordering};

/// Construct an actual remote owner with no local image, then seal its client.
/// The explicit time override makes configuration loss observable without any
/// ephemeris data. IERS download is disabled; no position/HTTP entry is called.
fn sealed_owner() -> LibEphemerisBackend {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let absent = std::env::temp_dir().join(format!(
        "kerykeion-horizons-time-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    assert!(
        !absent.exists(),
        "the scalar fixture must have no local data"
    );
    let mut backend = LibEphemerisBackend::with_discovered_setup_in(
        LebDiscoveryOptions {
            directory: Some(absent),
            tier: Some("medium".into()),
            ..Default::default()
        },
        &LebDiscoveryEnv {
            mode: Some("horizons".into()),
            ..Default::default()
        },
    )
    .expect("remote metadata construction needs no SPK or LEB");
    seal(&mut backend);
    backend
}

/// Configure only the actual owned context; never install a test provider.
fn seal(backend: &mut LibEphemerisBackend) {
    let slot = backend
        .horizons_context
        .as_mut()
        .expect("remote owner")
        .get_mut()
        .expect("uncontended context");
    let context = slot.take().expect("configured context");
    *slot = Some(
        context
            .with_network_policy(Some(NetworkPolicy::Sealed))
            .with_iers_auto_download(Some(false))
            .with_iers_delta_t(Some(false))
            .with_user_delta_t(Some(0.125)),
    );
}

/// Compare primitive/error identity without printing calculated scalar words.
fn same_error(actual: KerykeionError, expected: KerykeionError) {
    assert!(std::mem::discriminant(&actual) == std::mem::discriminant(&expected));
    assert!(actual.kind() == expected.kind());
    assert!(actual.to_string() == expected.to_string());
}

#[test]
fn horizons_time_angle_services_use_sealed_owned_scalar_configuration() {
    let mut backend = sealed_owner();
    let identity = backend.data_identity();
    backend.set_topo(f64::NAN, f64::INFINITY, f64::NAN);
    backend.set_sid_mode(SIDM_USER, f64::NAN, f64::INFINITY);
    let context = backend.horizons_context_snapshot().unwrap();
    assert!(context.network_policy_override() == Some(NetworkPolicy::Sealed));
    assert!(context.spk_registry().registered_bodies().is_empty());
    let session = Session::from_context(context);
    let jd = 2451545.0;
    let obliquity = session.frame_at(jd).unwrap().1;
    for (longitude, eps, nutation) in [
        (0.0, None, None),
        (12.4964, None, None),
        (-179.5, Some(12.5), None),
        (12.4964, None, Some(0.25)),
        (179.5, Some(12.5), Some(0.25)),
    ] {
        let expected = session.sidtime_with(jd, longitude, eps, nutation).unwrap();
        let actual = backend
            .apparent_sidereal_time_hours(jd, longitude, eps, nutation)
            .unwrap();
        assert_eq!(actual.to_bits(), expected.to_bits());
    }
    let expected = [
        session.deltat(jd).unwrap(),
        obliquity,
        session.sidtime(jd).unwrap(),
        session.sidtime0(jd, 12.5, 0.25).unwrap(),
        session.sidtime0(jd, obliquity, 0.25).unwrap(),
    ];
    let actual = [
        backend.delta_t_days(jd),
        backend.true_obliquity(jd),
        backend.greenwich_sidereal_time_hours(jd),
        backend.greenwich_sidereal_time_custom(jd, Some(12.5), Some(0.25)),
        backend.greenwich_sidereal_time_custom(jd, None, Some(0.25)),
    ];
    for (actual, expected) in actual.into_iter().zip(expected) {
        assert!(actual.is_ok(), "an owned scalar operation was refused");
        assert!(
            actual.unwrap().to_bits() == expected.to_bits(),
            "native scalar configuration differs"
        );
    }
    assert!(backend.data_identity() == identity);
    let inventory = backend.leb_inventory().unwrap();
    assert!(!inventory.is_ready());
    assert!(
        backend
            .horizons_context_snapshot()
            .unwrap()
            .network_policy_override()
            == Some(NetworkPolicy::Sealed)
    );
    backend.reset_session().unwrap();
    assert!(backend.delta_t_days(jd).unwrap().to_bits() == expected[0].to_bits());
    backend.close();
    let closed = [
        backend.delta_t_days(jd),
        backend.true_obliquity(jd),
        backend.greenwich_sidereal_time_hours(jd),
        backend.apparent_sidereal_time_hours(jd, 0.0, None, None),
        backend.greenwich_sidereal_time_custom(jd, Some(12.5), Some(0.25)),
    ];
    assert!(
        closed
            .into_iter()
            .all(|result| matches!(result, Err(KerykeionError::BackendFailure(_))))
    );
    backend.reopen().unwrap();
    seal(&mut backend);
    assert!(backend.data_identity() == identity);
    assert!(backend.delta_t_days(jd).unwrap().to_bits() == expected[0].to_bits());
}

#[test]
fn horizons_time_angle_services_keep_native_errors_and_scalar_preflight() {
    let backend = sealed_owner();
    let session = Session::from_context(backend.horizons_context_snapshot().unwrap());
    let jd = f64::NAN;
    same_error(
        backend.true_obliquity(jd).unwrap_err(),
        map_leb_error("obliquity", jd, session.frame_at(jd).unwrap_err()),
    );
    same_error(
        backend.greenwich_sidereal_time_hours(jd).unwrap_err(),
        map_leb_error("sidereal time", jd, session.sidtime(jd).unwrap_err()),
    );
    same_error(
        backend
            .apparent_sidereal_time_hours(jd, 0.0, None, None)
            .unwrap_err(),
        map_leb_error(
            "sidereal time",
            jd,
            session.sidtime_with(jd, 0.0, None, None).unwrap_err(),
        ),
    );
    same_error(
        backend.delta_t_days(jd).unwrap_err(),
        KerykeionError::InvalidConfiguration("Delta-T requires finite UT Julian Day".into()),
    );
    same_error(
        backend
            .greenwich_sidereal_time_custom(2451545.0, Some(f64::INFINITY), None)
            .unwrap_err(),
        KerykeionError::InvalidConfiguration(
            "sidereal time requires finite UT/obliquity/nutation".into(),
        ),
    );
}

#[test]
fn horizons_ecliptic_nutation_projects_native_words_and_keeps_error_order() {
    let mut backend = sealed_owner();
    let identity = backend.data_identity();
    // Source ECL_NUT owns independent time/frame words. Stored raw USER/site
    // state must not become a body, configured-Delta-T or observer acquisition.
    backend.set_topo(f64::NAN, f64::INFINITY, f64::NAN);
    backend.set_sid_mode(SIDM_USER, f64::NAN, f64::INFINITY);
    let session = Session::from_context(backend.horizons_context_snapshot().unwrap());
    let jd = 2451545.0;
    let flags = FLG_SWIEPH | FLG_SPEED;
    let expected = session
        .calc_ut(jd, libephemeris_core::constants::ECL_NUT, flags)
        .unwrap();
    let actual = backend.ecliptic_nutation(jd);
    assert!(actual.is_ok(), "native data-free ECL_NUT was not exposed");
    let actual = actual.unwrap();
    let words = [
        actual.true_obliquity,
        actual.mean_obliquity,
        actual.nutation_longitude,
        actual.nutation_obliquity,
    ];
    assert!(
        words
            .into_iter()
            .zip(expected.values)
            .all(|(actual, expected)| actual.to_bits() == expected.to_bits()),
        "native nutation word order or units differ"
    );
    same_error(
        backend.ecliptic_nutation(f64::NAN).unwrap_err(),
        map_leb_error(
            "ecliptic nutation",
            f64::NAN,
            session
                .calc_ut(f64::NAN, libephemeris_core::constants::ECL_NUT, flags)
                .unwrap_err(),
        ),
    );
    assert!(backend.data_identity() == identity);
    backend.close();
    assert!(matches!(
        backend.ecliptic_nutation(jd),
        Err(KerykeionError::BackendFailure(_))
    ));
}
