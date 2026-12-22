//! Session and configuration lifecycle over a bound LibEphemeris image.
//!
//! Reset preserves serving (positions stay finite, identity stays the sealed
//! image); close releases serving with an explicit closed refusal on every
//! computation path plus closed-state diagnostics/identity/inventory; reopen
//! re-binds from the preserved selection and restores serving. Reopening an
//! already-serving backend is a no-op.
//!
//! Data identity: the image resolved by
//! [`LibEphemerisBackend::with_default_leb_file`] (the suite fails loudly
//! when no image is configured — a skipped suite would hide a broken data
//! path). Blocked while the local installation drifts from the pinned
//! manifest; runs with the bind battery once the owner restores/re-pins.

use kerykeion_backend_libephemeris::LibEphemerisBackend;
use kerykeion_core::backend::diagnostics::{
    CalculationModeStatus, DiagnosticsService, LebInventoryService,
};
use kerykeion_core::backend::{
    DataIdentityService, EngineId, EphemerisSource, HouseRequest, HouseService, PolarStrategy,
    PositionRequest, PositionService,
};
use kerykeion_core::configuration::settings::BodyId;
use kerykeion_core::foundation::enums::ZodiacType;
use kerykeion_core::foundation::error::KerykeionError;
use kerykeion_core::foundation::points::AstrologicalPoint;
use kerykeion_core::foundation::systems::{HouseSystem, Perspective};

/// Fixed UT Julian Day inside the sealed LEB coverage (2023-02-25 00:00 UT).
const JD: f64 = 2460000.5;

fn backend() -> LibEphemerisBackend {
    LibEphemerisBackend::with_default_leb_file()
        .expect("This ephemeris test needs a bound LEB image (KERYKEION_LEB_FILE or ~/.libephemeris/leb/base_core.leb2)")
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

fn placidus_request() -> HouseRequest {
    HouseRequest {
        julian_day: JD,
        latitude: 41.9,
        longitude: 12.5,
        system: HouseSystem::Placidus,
        zodiac: ZodiacType::Tropical,
        sidereal: None,
        custom_ayanamsa_t0: None,
        custom_ayanamsa_ayan_t0: None,
        perspective: Perspective::ApparentGeocentric,
        observer: None,
        context: "session_lifecycle".to_owned(),
        polar_strategy: PolarStrategy::SubstituteSystem,
    }
}

#[test]
fn reset_preserves_serving_and_identity() {
    let mut backend = backend();
    assert!(backend.is_serving());
    let before = backend.position(&sun_request()).expect("serving Sun");
    assert!(before.longitude.is_finite());
    backend.reset_session().expect("reset re-pins leb mode");
    assert!(backend.is_serving());
    let after = backend
        .position(&sun_request())
        .expect("serving Sun after reset");
    assert_eq!(before.longitude, after.longitude);
    let identity = backend.data_identity();
    assert_eq!(identity.engine, EngineId::LibEphemeris);
    assert_eq!(identity.source, EphemerisSource::Leb);
    assert!(identity.source_is_requested);
    assert!(identity.data_path.is_some());
}

#[test]
fn close_refuses_serving_and_reports_closed_state() {
    let mut backend = backend();
    backend.close();
    assert!(!backend.is_serving());
    // Idempotent: closing twice stays closed without failing.
    backend.close();
    for operation in ["position", "houses"] {
        let error = if operation == "position" {
            backend.position(&sun_request()).map(|_| ()).unwrap_err()
        } else {
            backend.houses(&placidus_request()).map(|_| ()).unwrap_err()
        };
        assert!(
            matches!(error, KerykeionError::BackendFailure(_)),
            "{operation}: wrong taxonomy: {error:?}"
        );
        assert!(
            format!("{error:?}").contains("reopen"),
            "{operation}: must name the recovery: {error:?}"
        );
    }
    let identity = backend.data_identity();
    assert_eq!(identity.data_path, None);
    assert!(!identity.source_is_requested);
    assert!(identity.requested_data_path.is_some());
    let diagnostics = backend.diagnostics();
    assert!(
        matches!(
            diagnostics.mode,
            CalculationModeStatus::LibEphemeris {
                ref precision_tier,
                ..
            } if precision_tier == "closed"
        ),
        "closed tier label: {:?}",
        diagnostics.mode
    );
    let inventory = backend
        .leb_inventory()
        .expect("inventory reports even when closed");
    assert!(!inventory.ready);
    assert!(inventory.files.is_empty());
    assert!(inventory.error.is_some());
}

#[test]
fn reopen_restores_serving_from_the_preserved_selection() {
    let mut backend = backend();
    let label = backend.label().to_owned();
    backend.close();
    assert!(!backend.is_serving());
    backend
        .reopen()
        .expect("reopen replays the preserved selection");
    assert!(backend.is_serving());
    assert_eq!(backend.label(), label);
    let sun = backend
        .position(&sun_request())
        .expect("serving Sun after reopen");
    assert!(sun.longitude.is_finite());
    let identity = backend.data_identity();
    assert!(identity.source_is_requested);
    assert!(identity.data_path.is_some());
    // Reopening an already-serving backend is a no-op.
    backend.reopen().expect("reopen while serving is a no-op");
    assert!(backend.is_serving());
}
