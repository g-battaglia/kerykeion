//! Exact applied capability identifiers and observer/result transport.

use super::{SyntheticBackend, input};
use kerykeion_core::backend::diagnostics::{
    CalculationModeStatus, CoverageService, DiagnosticsService, LebInventoryService, TraceService,
    unique_trace_source,
};
use kerykeion_core::backend::libephemeris::LibEphemerisBackend;
use kerykeion_core::backend::{
    EngineId, EphemerisSource, GauquelinRing, GauquelinRingRequest, LocalEclipseService,
    LocalLunarEclipse, LunarEclipseKind,
};
use kerykeion_core::configuration::settings::BodyId;
use kerykeion_core::foundation::enums::ZodiacType;
use kerykeion_core::foundation::points::AstrologicalPoint;
use kerykeion_core::foundation::systems::{Perspective, SiderealMode};
use kerykeion_core::sky::eclipses::{BackendEclipses, EclipseEphemeris};
use kerykeion_core::subjects::subject::{BirthData, PreparedSubject};
use std::cell::Cell;

#[test]
fn gauquelin_ring_keeps_captured_frame_separate_from_body_sector_identity() {
    let cusps = std::array::from_fn(|index| 350.0 - index as f64 * 10.0);
    let backend = SyntheticBackend {
        gauquelin_fixture: Some(GauquelinRing {
            cusps,
            polar_fallback: None,
            source: EphemerisSource::Analytical,
            source_is_requested: true,
        }),
        ..Default::default()
    };
    for (zodiac, sidereal, epoch, offset, perspective, observer) in [
        (
            ZodiacType::Sidereal,
            Some(SiderealMode::User),
            Some(2_451_545.25),
            Some(-2.25),
            Perspective::Topocentric,
            Some((10.25, 45.5, 117.25)),
        ),
        (
            ZodiacType::Tropical,
            None,
            None,
            None,
            Perspective::ApparentGeocentric,
            None,
        ),
    ] {
        let data = BirthData {
            name: "Gauquelin label".into(),
            lat: Some(45.5),
            lng: Some(10.25),
            altitude: Some(117.25),
            zodiac_type: zodiac,
            sidereal_mode: sidereal,
            custom_ayanamsa_t0: epoch,
            custom_ayanamsa_ayan_t0: offset,
            perspective_type: perspective,
            calculate_gauquelin: true,
            ..input()
        };
        let chart = PreparedSubject::from_civil_offset(&data, 0)
            .unwrap()
            .calculate(&backend)
            .result
            .unwrap();
        let rings = backend.gauquelin_ring_requests.take();
        assert_eq!(
            rings,
            [GauquelinRingRequest {
                julian_day: chart.julian_day,
                latitude: 45.5,
                longitude: 10.25,
                zodiac,
                sidereal,
                custom_ayanamsa_t0: epoch,
                custom_ayanamsa_ayan_t0: offset,
                perspective,
                observer,
                context: "Gauquelin label".into(),
            }]
        );
        assert_eq!(
            chart.gauquelin_sector_cusps.as_deref(),
            Some(cusps.as_slice())
        );

        let mut sectors = backend.gauquelin_sector_requests.take();
        sectors.sort_by_key(|request| request.body.raw());
        assert_eq!(sectors.len(), 2);
        for (request, (body, point)) in sectors.iter().zip([
            (BodyId(0), AstrologicalPoint::Sun),
            (BodyId(1), AstrologicalPoint::Moon),
        ]) {
            assert_eq!(request.body, body);
            assert_eq!(request.point, point);
            assert_eq!(request.julian_day.to_bits(), chart.julian_day.to_bits());
            assert_eq!(request.observer, (10.25, 45.5, 117.25));
        }
    }
}

#[test]
fn diagnostics_identify_selected_engine() {
    let lib = LibEphemerisBackend::with_default_leb_file().unwrap();
    let ids = [
        CoverageService::engine(&lib),
        DiagnosticsService::engine(&lib),
        LebInventoryService::engine(&lib),
        TraceService::engine(&lib),
    ];
    assert_eq!(ids, [EngineId::LibEphemeris; 4]);

    let snapshot = lib.diagnostics();
    assert_eq!(snapshot.engine, EngineId::LibEphemeris);
    assert!(matches!(
        snapshot.mode,
        CalculationModeStatus::LibEphemeris { .. }
    ));
    assert!(lib.leb_inventory().unwrap().ready);
    assert!(lib.body_coverage(0, 2_451_545.0).is_some());
    let trace = lib.begin_trace_scope().unwrap();
    assert!(lib.trace_results().unwrap().is_empty());
    drop(trace);
}

#[test]
fn isolated_trace_uses_one_owned_label_and_stops_at_the_first_conflict() {
    assert_eq!(unique_trace_source(std::iter::empty()), None);
    let first = String::from("LEB");
    let pointer = first.as_ptr();
    let unanimous = unique_trace_source([first, "LEB".into(), "LEB".into()].into_iter()).unwrap();
    assert_eq!(unanimous, "LEB");
    assert_eq!(unanimous.as_ptr(), pointer);
    assert_eq!(
        unique_trace_source(["".into()].into_iter()),
        Some(String::new())
    );

    let reads = Cell::new(0);
    let mixed = ["LEB", "SPK", "LEB"].into_iter().map(|label| {
        reads.set(reads.get() + 1);
        label.to_owned()
    });
    assert_eq!(unique_trace_source(mixed), None);
    assert_eq!(reads.get(), 2);
}

#[test]
fn local_lunar_eclipse_keeps_each_native_classification_in_public_projection() {
    fn asserted_kind(status: i32) -> LunarEclipseKind {
        match status & (4 | 16 | 64) {
            4 => LunarEclipseKind::Total,
            16 => LunarEclipseKind::Partial,
            64 => LunarEclipseKind::Penumbral,
            unexpected => panic!("expected an exclusive native lunar classification: {unexpected}"),
        }
    }

    let lib = LibEphemerisBackend::with_default_leb_file().unwrap();
    let seed = 2_460_310.5;
    let (longitude, latitude) = (12.5, 41.9);
    let location = (longitude, latitude, 0.0);
    let (status, times, attributes) = lib
        .lun_eclipse_when_loc_raw(seed, location, 2, false)
        .unwrap();
    check_lunar_eclipse(
        &lib,
        seed,
        latitude,
        longitude,
        asserted_kind(status),
        [times[0], attributes[0], attributes[1]],
    );
}

fn check_lunar_eclipse<
    B: kerykeion_core::backend::EclipseSearchService
        + LocalEclipseService
        + kerykeion_core::backend::PositionService,
>(
    backend: &B,
    seed: f64,
    latitude: f64,
    longitude: f64,
    kind: LunarEclipseKind,
    expected: [f64; 3],
) {
    let [maximum, umbral, penumbral] = expected;
    let LocalLunarEclipse {
        kind: received,
        time_maximum_jd,
        magnitude_umbral,
        magnitude_penumbral,
    } = backend
        .next_lunar_eclipse_local(seed, latitude, longitude)
        .unwrap()
        .unwrap();
    assert_eq!(received, kind);
    assert_eq!(time_maximum_jd.to_bits(), maximum.to_bits());
    assert_eq!(magnitude_umbral.to_bits(), umbral.to_bits());
    assert_eq!(magnitude_penumbral.to_bits(), penumbral.to_bits());

    let service = BackendEclipses::new(backend, ZodiacType::Tropical, None);
    let projection = service
        .next_lunar_local(seed, latitude, longitude)
        .unwrap()
        .unwrap();
    assert_eq!(projection.kind, kind);
    assert_eq!(projection.time_maximum_jd.to_bits(), maximum.to_bits());
    assert_eq!(
        projection.magnitude_umbral.unwrap().to_bits(),
        umbral.to_bits()
    );
    assert_eq!(
        projection.magnitude_penumbral.unwrap().to_bits(),
        penumbral.to_bits()
    );
}
