//! Common Core capability identities on the actual adapters.

use kerykeion_core::backend::houses;
use kerykeion_core::backend::libephemeris::LibEphemerisBackend;
use kerykeion_core::backend::{
    DataIdentityService, EclipseSearchService, EngineId, EquatorialService, HeliacalService,
    HouseService, LocalEclipseService, NodesService, ObserverService, OccultationService,
    PhenomenaService, ReturnCrossingService, RiseSetService, SiderealService, StarService,
    TimeAngleService, TwilightKind, TwilightService,
};
use kerykeion_core::foundation::enums::HouseName;
use kerykeion_core::foundation::points::AstrologicalPoint;

#[test]
fn capability_ids_follow_the_explicit_adapter() {
    let lib = LibEphemerisBackend::with_default_leb_file().unwrap();

    let capabilities = [
        DataIdentityService::engine(&lib),
        EclipseSearchService::engine(&lib),
        EquatorialService::engine(&lib),
        HeliacalService::engine(&lib),
        HouseService::engine(&lib),
        LocalEclipseService::engine(&lib),
        NodesService::engine(&lib),
        ObserverService::engine(&lib),
        OccultationService::engine(&lib),
        PhenomenaService::engine(&lib),
        ReturnCrossingService::engine(&lib),
        RiseSetService::engine(&lib),
        SiderealService::engine(&lib),
        StarService::engine(&lib),
        TimeAngleService::engine(&lib),
        TwilightService::engine(&lib),
    ];
    assert_eq!(capabilities, [EngineId::LibEphemeris; 16]);
}

#[test]
fn neutral_house_reads_preserve_native_result_metadata() {
    let request = houses::request(
        2_451_545.0,
        houses::HouseOptions {
            system: kerykeion_core::foundation::systems::HouseSystem::Placidus,
            location: (41.9, 12.5),
            frame: Default::default(),
            context: "Core house test",
            polar_strategy: kerykeion_core::backend::PolarStrategy::SubstituteSystem,
        },
    )
    .unwrap();
    let lib = LibEphemerisBackend::with_default_leb_file().unwrap();
    {
        let backend = &lib;
        let result = houses::read(backend, &request).unwrap();
        assert_eq!(result.effective_system_name, "Placidus");
        assert!(result.coincident_cusps.is_empty());
        assert!(
            result
                .angle_houses
                .iter()
                .any(|(name, house)| name == "ascendant" && *house == HouseName::FirstHouse)
        );
        assert!(
            result
                .angle_houses
                .iter()
                .any(|(name, house)| name == "medium_coeli" && *house == HouseName::TenthHouse)
        );
    }
}

#[test]
fn neutral_twilight_and_equatorial_fields_retain_public_units_and_points() {
    for (kind, expected) in [
        (TwilightKind::Civil, 6.0_f64),
        (TwilightKind::Nautical, 12.0),
        (TwilightKind::Astronomical, 18.0),
    ] {
        assert_eq!(kind.depression_degrees().to_bits(), expected.to_bits());
    }
    let request = kerykeion_core::backend::events::horizon::equatorial_request(
        2_451_545.0,
        1,
        "Apparent Geocentric",
        None,
    )
    .unwrap();
    assert_eq!(request.point, AstrologicalPoint::Moon);
}

#[test]
fn spk_native_source_keeps_the_ephemeris_provenance_label() {
    use kerykeion_core::backend::EphemerisSource;
    use kerykeion_core::subjects::subject::preparation::planet_reader::native_identity_labels;
    assert_ne!(EphemerisSource::Spk, EphemerisSource::Jpl);
    assert_eq!(
        native_identity_labels("libephemeris", "spk"),
        Some(("SPK".into(), "ephemeris".into()))
    );
}
