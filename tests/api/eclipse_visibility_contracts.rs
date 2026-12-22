//! Public eclipse/visibility search contracts over typed, synthetic acquisitions.

use kerykeion_core::backend::{
    EngineId, HeliacalAtmosphere, HeliacalEventKind, HeliacalObserver, HeliacalService,
    HeliacalViewer, LunarEclipseKind, OccultationHit, OccultationKind, OccultationService,
    SolarEclipseKind,
};
use kerykeion_core::configuration::settings::BodyId;
use kerykeion_core::foundation::enums::ZodiacType;
use kerykeion_core::foundation::systems::SiderealMode;
use kerykeion_core::sky::eclipses::{
    EclipseEphemeris, LunarScanHit, SolarScanHit, search_from_location,
    search_global as search_eclipses, search_with_calendar, validate_search,
};
use kerykeion_core::sky::heliacal::{
    BackendHeliacal, EventCode, EventSelection, HeliacalDiagnostic, HeliacalEphemeris,
    HeliacalFailureKind, HeliacalRequest, HeliacalSearchQuery, HeliacalSettings, PlanetName,
    prepare_search, search_prepared,
};
use kerykeion_core::sky::occultations::{
    BackendOccultations, OccultedBody, occultable_names_list, resolve_occulted_body_with_planets,
    search_failure, search_with_context,
};
use kerykeion_core::{KerykeionError, Result};
use std::cell::RefCell;

const EPOCH: f64 = 2_451_545.0;

struct EclipseProbe;

impl EclipseEphemeris for EclipseProbe {
    fn next_solar_global(&self, _: f64) -> Result<Option<SolarScanHit>> {
        Ok(Some(SolarScanHit {
            kind: SolarEclipseKind::Total,
            time_maximum_jd: EPOCH,
            magnitude: Some(0.75),
            obscuration: Some(0.5),
            sun_altitude: Some(30.0),
            saros: Some(135),
            gamma: Some(-0.125),
            duration_minutes: Some(7.125),
        }))
    }

    fn next_lunar_global(&self, _: f64) -> Result<Option<LunarScanHit>> {
        Ok(Some(LunarScanHit {
            kind: LunarEclipseKind::Total,
            time_maximum_jd: EPOCH + 10.0,
            magnitude_umbral: Some(1.25),
            magnitude_penumbral: Some(2.25),
            saros: Some(142),
        }))
    }

    fn next_solar_local(&self, jd: f64, _: f64, _: f64) -> Result<Option<SolarScanHit>> {
        self.next_solar_global(jd)
    }

    fn next_lunar_local(&self, jd: f64, _: f64, _: f64) -> Result<Option<LunarScanHit>> {
        self.next_lunar_global(jd)
    }

    fn lunar_magnitudes(&self, _: f64) -> Result<(f64, f64)> {
        Ok((1.0, 2.0))
    }

    fn sun_longitude(&self, _: f64) -> Result<f64> {
        Ok(140.0)
    }

    fn moon_longitude(&self, _: f64) -> Result<f64> {
        Ok(320.0)
    }
}

#[test]
fn eclipse_hits_preserve_saros_and_only_publish_global_central_geometry() {
    let probe = EclipseProbe;
    assert_eq!(
        probe
            .solar_duration(EPOCH, Some(-0.0))
            .unwrap()
            .unwrap()
            .to_bits(),
        (-0.0_f64).to_bits()
    );
    assert_eq!(probe.solar_duration(EPOCH, None).unwrap(), None);
    let global = search_eclipses(&probe, Some(2000), 1, ZodiacType::Tropical, None).unwrap();
    let solar = &global.solar_eclipses[0];
    assert_eq!(solar.saros, Some(135));
    assert_eq!(solar.gamma, Some(-0.125));
    assert_eq!(solar.duration_minutes, Some(7.125));
    assert_eq!(solar.magnitude, None);
    assert_eq!(global.lunar_eclipses[0].saros, Some(142));

    let local = search_from_location(
        &probe,
        41.9,
        12.5,
        Some(2000),
        1,
        ZodiacType::Tropical,
        None,
    )
    .unwrap();
    let solar = &local.solar_eclipses[0];
    assert_eq!(solar.saros, Some(135));
    assert_eq!(solar.gamma, None);
    assert_eq!(solar.duration_minutes, None);
    assert_eq!(solar.magnitude, Some(0.75));
    assert_eq!(local.lunar_eclipses[0].saros, Some(142));
}

#[test]
fn eclipse_zodiac_resolution_exposes_selected_mode_only_for_sidereal() {
    let captured = RefCell::new(Vec::new());
    for zodiac in [ZodiacType::Tropical, ZodiacType::Sidereal] {
        let search = validate_search(0, zodiac, Some(SiderealMode::Lahiri), None).unwrap();
        search_with_calendar(
            &EclipseProbe,
            Some(2000),
            search,
            &kerykeion_core::techniques::progressions::NativeProgressionCalendar,
            Some(&|frame| {
                captured.borrow_mut().push((frame.zodiac, frame.sidereal));
                Ok(())
            }),
        )
        .unwrap();
    }
    assert_eq!(
        captured.into_inner(),
        [
            (ZodiacType::Tropical, None),
            (ZodiacType::Sidereal, Some(SiderealMode::Lahiri))
        ]
    );
}

struct HeliacalProbe {
    codes: RefCell<Vec<(String, i32)>>,
    kind: HeliacalFailureKind,
}

impl HeliacalEphemeris for HeliacalProbe {
    fn find_event(
        &self,
        _: f64,
        _: &str,
        _: HeliacalEventKind,
        _: [f64; 3],
        _: [f64; 4],
        _: [f64; 6],
    ) -> Result<Option<f64>> {
        panic!("the configured public code must go through find_event_code")
    }

    fn find_event_code(
        &self,
        jd: f64,
        body: &str,
        code: i32,
        _: [f64; 3],
        _: [f64; 4],
        _: [f64; 6],
    ) -> Result<Option<f64>> {
        assert_eq!(jd, EPOCH);
        self.codes.borrow_mut().push((body.to_owned(), code));
        Err(KerykeionError::BackendFailure(
            "empty synthetic window".into(),
        ))
    }

    fn classify_error(&self, _: &KerykeionError) -> HeliacalFailureKind {
        self.kind
    }
}

#[test]
fn heliacal_selection_uses_configured_morning_last_and_reports_only_benign_diagnostics() {
    let mut settings = HeliacalSettings::default();
    assert_eq!(settings.morning_last, 4);
    settings.morning_last = 73;
    settings.labels.push((73, "custom morning-last".to_owned()));
    let request = HeliacalRequest {
        julian_day: EPOCH,
        geopos: [12.5, 41.9, 10.0],
        atmosphere: settings.atmosphere,
        viewer: settings.viewer,
    };
    let planets = [
        PlanetName {
            text: "mercury".into(),
            representation: "'mercury'".into(),
        },
        PlanetName {
            text: "Jupiter".into(),
            representation: "'Jupiter'".into(),
        },
    ];
    let error = prepare_search(0, Some(&planets), &EventSelection::String, &settings).unwrap_err();
    assert!(
        matches!(error, KerykeionError::InvalidConfiguration(message)
        if message == "event_types must be a sequence of heliacal event constants, not a string.")
    );
    let selected = EventSelection::Values(vec![EventCode {
        value: Some(73),
        representation: "73".into(),
    }]);
    let probe = HeliacalProbe {
        codes: RefCell::default(),
        kind: HeliacalFailureKind::NoEvent,
    };
    let diagnostics = RefCell::new(Vec::new());
    let result = search_prepared(
        &probe,
        &request,
        HeliacalSearchQuery {
            count: 1,
            planets: Some(&planets),
            event_types: &selected,
        },
        &settings,
        None,
        Some(&|record: &HeliacalDiagnostic| {
            diagnostics.borrow_mut().push((
                record.planet.clone(),
                record.event_type.clone(),
                record.message.clone(),
            ));
            Ok(())
        }),
    )
    .unwrap();
    assert!(result.is_empty());
    assert_eq!(probe.codes.into_inner(), [("Mercury".to_owned(), 73)]);
    assert_eq!(
        diagnostics.into_inner(),
        [(
            "Mercury".to_owned(),
            "custom morning-last".to_owned(),
            "Ephemeris backend failure: empty synthetic window".to_owned(),
        )]
    );

    let probe = HeliacalProbe {
        codes: RefCell::default(),
        kind: HeliacalFailureKind::Original,
    };
    let failure = search_prepared(
        &probe,
        &request,
        HeliacalSearchQuery {
            count: 1,
            planets: Some(&planets),
            event_types: &selected,
        },
        &settings,
        None,
        Some(&|_| panic!("an original error must propagate without a benign diagnostic")),
    )
    .unwrap_err();
    assert!(matches!(failure, KerykeionError::BackendFailure(message)
        if message == "empty synthetic window"));
    assert_eq!(probe.codes.into_inner(), [("Mercury".to_owned(), 73)]);
}

#[test]
fn occulted_body_resolution_keeps_wide_id_and_boundary_type_diagnostics() {
    let planets = [
        ("Venus".into(), 103),
        ("Venus".into(), 3),
        ("Moon".into(), 1),
    ];
    assert_eq!(
        resolve_occulted_body_with_planets(&OccultedBody::from("Venus"), &planets).unwrap(),
        (103, "Venus".to_owned())
    );
    assert_eq!(
        resolve_occulted_body_with_planets(&OccultedBody::Id(3), &planets).unwrap(),
        (3, "Venus".to_owned())
    );
    assert!(
        resolve_occulted_body_with_planets(&OccultedBody::from("venus"), &planets)
            .unwrap_err()
            .to_string()
            .starts_with("Unknown planet name")
    );
    assert!(
        resolve_occulted_body_with_planets(&OccultedBody::from("Moon"), &planets)
            .unwrap_err()
            .to_string()
            .contains("not a physically occultable body")
    );
    let wide_id = 4_294_967_299;
    let error = resolve_occulted_body_with_planets(&OccultedBody::InvalidId(wide_id), &planets)
        .unwrap_err();
    assert!(
        matches!(error, KerykeionError::InvalidConfiguration(message) if message == format!(
            "Swiss Ephemeris body ID {wide_id} is not a physically occultable body. Occultation search accepts IDs for: {}.",
            occultable_names_list(),
        ))
    );
    let error =
        resolve_occulted_body_with_planets(&OccultedBody::InvalidType("bool".into()), &planets)
            .unwrap_err();
    assert!(matches!(error, KerykeionError::InvalidType(message)
        if message == "planet_id must be a Swiss Ephemeris body number (int) or a planet name (str), got bool."));
}

struct VisibilityBackend {
    calls: RefCell<Vec<&'static str>>,
}

impl HeliacalService for VisibilityBackend {
    fn engine(&self) -> EngineId {
        EngineId::Swiss
    }

    fn next_heliacal_event(
        &self,
        jd: f64,
        body: &str,
        kind: HeliacalEventKind,
        observer: HeliacalObserver,
        atmosphere: HeliacalAtmosphere,
        viewer: HeliacalViewer,
    ) -> Result<Option<f64>> {
        self.calls.borrow_mut().push("heliacal");
        assert_eq!(
            (jd, body, kind),
            (EPOCH, "Venus", HeliacalEventKind::Rising)
        );
        assert_eq!(
            (observer.longitude, observer.latitude, observer.altitude_m),
            (12.5, 41.9, 10.0)
        );
        assert_eq!(atmosphere.extinction, 0.25);
        assert_eq!(viewer.transmission, 0.85);
        Ok(Some(EPOCH + 1.0))
    }
}

impl OccultationService for VisibilityBackend {
    fn engine(&self) -> EngineId {
        EngineId::Swiss
    }

    fn next_occultation_global(&self, _: f64, _: BodyId) -> Result<Option<OccultationHit>> {
        panic!("the local context must stay local")
    }

    fn next_occultation_local(
        &self,
        jd: f64,
        body: BodyId,
        latitude: f64,
        longitude: f64,
    ) -> Result<Option<OccultationHit>> {
        self.calls.borrow_mut().push("occultation");
        assert_eq!(
            (jd, body, latitude, longitude),
            (EPOCH, BodyId(3), 41.9, 12.5)
        );
        Ok(Some(OccultationHit {
            time_maximum_jd: EPOCH,
            kind: OccultationKind::Total,
        }))
    }
}

#[test]
fn visibility_adapters_keep_the_borrowed_engine_and_context_order() {
    let engine = VisibilityBackend {
        calls: RefCell::default(),
    };
    let heliacal = BackendHeliacal::new(&engine);
    assert!(std::ptr::eq(heliacal.backend, &engine));
    assert_eq!(
        heliacal
            .find_event(
                EPOCH,
                "Venus",
                HeliacalEventKind::Rising,
                [12.5, 41.9, 10.0],
                [1013.0, 15.0, 50.0, 0.25],
                [30.0, 1.0, 1.0, 0.0, 0.0, 0.85],
            )
            .unwrap(),
        Some(EPOCH + 1.0)
    );

    let occultations = BackendOccultations::new(&engine);
    assert!(std::ptr::eq(occultations.backend, &engine));
    let configure = || {
        engine.calls.borrow_mut().push("configure");
        Ok(())
    };
    let site = Some((41.9, 12.5));
    let target = OccultedBody::Id(3);
    assert!(search_with_context(&occultations, EPOCH, &target, -1, site, &configure).is_err());
    assert_eq!(*engine.calls.borrow(), ["heliacal"]);
    assert!(
        search_with_context(&occultations, EPOCH, &target, 0, site, &configure)
            .unwrap()
            .is_empty()
    );
    assert_eq!(*engine.calls.borrow(), ["heliacal", "configure"]);
    let failure = search_with_context(&occultations, EPOCH, &target, 1, site, &|| {
        Err(KerykeionError::BackendFailure("setup refused".into()))
    })
    .unwrap_err();
    assert!(
        matches!(failure, KerykeionError::BackendFailure(message) if message == "setup refused")
    );
    assert_eq!(*engine.calls.borrow(), ["heliacal", "configure"]);

    let found = search_with_context(&occultations, EPOCH, &target, 1, site, &configure).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].planet_name, "Venus");
    assert_eq!(found[0].maximum_jd.to_bits(), EPOCH.to_bits());
    assert_eq!(
        *engine.calls.borrow(),
        ["heliacal", "configure", "configure", "occultation"]
    );
}

#[test]
fn occultation_failure_helper_preserves_unprefixed_detail_and_original_cause() {
    let error = search_failure(
        "Local",
        EPOCH,
        "range detail",
        KerykeionError::BackendFailure("original".into()),
    );
    let KerykeionError::ApplicationWithCause { message, cause } = error else {
        panic!("the original cause must remain attached");
    };
    assert_eq!(
        message,
        "Local occultation search failed at JD 2451545.00000: range detail. This usually means the search reached a date outside the available ephemeris range; use a julian_day/count combination covered by the installed ephemeris data."
    );
    assert!(matches!(*cause, KerykeionError::BackendFailure(message) if message == "original"));
}
