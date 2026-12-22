//! `auto` calculation mode serves its Leb leg (blocked battery).
//!
//! A recorded `auto` request binds the configured LEB image and serves
//! the producer's accepted auto-routing first leg (`[Leb]` when
//! provisioned): in-coverage places are bit-identical to the `leb`-mode
//! backend over the same file, diagnostics reports the requested `auto`
//! mode with actual LEB identity, and close/reopen preserves the
//! request. The Horizons/native-JPL fall-through legs stay unbound, so a
//! Leb-leg miss under `auto` fails explicitly instead of falling
//! through (accepted limitation, recorded in `doc-coverage-mig02.md`).
//!
//! Blocked battery: needs the real reviewed `base_core.leb2` (the local
//! installation currently drifts from the pinned manifest, so this fails
//! loudly here and runs once the owner restores/re-pins).

use std::path::PathBuf;

use kerykeion_backend_libephemeris::LibEphemerisBackend;
use kerykeion_core::backend::diagnostics::{
    CalculationModeStatus, DiagnosticsService, LebCalculationMode,
};
use kerykeion_core::backend::{
    DataIdentityService, EngineId, EphemerisSource, PositionRequest, PositionService,
};
use kerykeion_core::configuration::settings::BodyId;
use kerykeion_core::foundation::enums::ZodiacType;
use kerykeion_core::foundation::points::AstrologicalPoint;
use kerykeion_core::foundation::systems::Perspective;

/// Fixed UT Julian Day inside the sealed LEB coverage (2023-02-25 00:00
/// UT, shared with the `offline_positions` suite).
const JD: f64 = 2460000.5;

fn home() -> PathBuf {
    PathBuf::from(std::env::var("HOME").expect("HOME is set"))
}

fn auto_backend() -> LibEphemerisBackend {
    LibEphemerisBackend::with_default_leb_file_in(None, Some("auto"), home())
        .expect("This ephemeris test needs a bound LEB image (~/.libephemeris/leb/base_core.leb2)")
}

fn leb_backend() -> LibEphemerisBackend {
    LibEphemerisBackend::with_default_leb_file_in(None, Some("leb"), home())
        .expect("This ephemeris test needs a bound LEB image (~/.libephemeris/leb/base_core.leb2)")
}

fn sun_request() -> PositionRequest {
    PositionRequest {
        julian_day: JD,
        body: BodyId(0),
        point: AstrologicalPoint::Sun,
        zodiac: ZodiacType::Tropical,
        sidereal: None,
        custom_ayanamsa_t0: None,
        custom_ayanamsa_ayan_t0: None,
        perspective: Perspective::ApparentGeocentric,
        observer: None,
        planetocentric_center: None,
    }
}

#[test]
fn auto_reports_the_request_with_actual_leb_identity() {
    let backend = auto_backend();
    let diagnostics = backend.diagnostics();
    assert_eq!(diagnostics.engine, EngineId::LibEphemeris);
    match diagnostics.mode {
        CalculationModeStatus::LibEphemeris { mode, .. } => {
            assert_eq!(mode, LebCalculationMode::Auto);
        }
        other => panic!("expected the LibEphemeris regime, got {other:?}"),
    }
    let identity = backend.data_identity();
    assert_eq!(identity.source, EphemerisSource::Leb);
    assert!(identity.source_is_requested);
    assert_eq!(identity.requested_source, EphemerisSource::Leb);
}

#[test]
fn auto_serves_its_leb_leg_bit_identical_to_leb_mode() {
    let auto = auto_backend();
    let leb = leb_backend();
    let request = sun_request();
    let auto_place = auto
        .position(&request)
        .expect("auto serves in-coverage Sun");
    let leb_place = leb.position(&request).expect("leb serves in-coverage Sun");
    assert_eq!(
        auto_place.longitude, leb_place.longitude,
        "auto Leb leg must match leb mode exactly"
    );
    assert_eq!(
        auto_place.latitude, leb_place.latitude,
        "auto Leb leg must match leb mode exactly"
    );
    assert_eq!(auto_place.source, EphemerisSource::Leb);
}

#[test]
fn auto_reset_and_reopen_preserve_the_request() {
    let mut backend = auto_backend();
    backend.reset_session().expect("auto re-pins like leb");
    backend.close();
    assert!(!backend.is_serving());
    backend
        .reopen()
        .expect("reopen re-binds the preserved auto request");
    assert!(backend.is_serving());
    match backend.diagnostics().mode {
        CalculationModeStatus::LibEphemeris { mode, .. } => {
            assert_eq!(mode, LebCalculationMode::Auto);
        }
        other => panic!("reopen must preserve auto, got {other:?}"),
    }
    // Serving resumes on the same leg after reopen.
    backend
        .position(&sun_request())
        .expect("reopened auto backend serves in-coverage Sun");
}
