//! Captured chart options and location at the typed return boundary.

use super::subjects;
use kerykeion_core::backend::{
    EclipticPosition, EngineId, LunarNodeCrossing, PositionRequest, PositionService,
    ReturnCrossingRequest, ReturnCrossingService,
};
use kerykeion_core::configuration::settings::BodyId;
use kerykeion_core::foundation::enums::ZodiacType;
use kerykeion_core::foundation::points::AstrologicalPoint;
use kerykeion_core::foundation::systems::{Perspective, SiderealMode};
use kerykeion_core::subjects::location::{
    CitySearchQuery, GeonamesTransport, TimezoneQuery, TransportError,
};
use kerykeion_core::techniques::returns::{
    ReturnEnrichments, ReturnFactory, ReturnLocation, ReturnLocationInput, ReturnSearch,
    ReturnSubject, ReturnType, resolve_configuration, resolve_location,
};
use kerykeion_core::{KerykeionError, Result};
use serde_json::{Value, json};
use std::cell::RefCell;

#[test]
fn return_configuration_overrides_or_inherits_each_custom_field_independently() {
    let (mut natal, _) = subjects();
    natal.zodiac_type = ZodiacType::Sidereal;
    natal.sidereal_mode = Some(SiderealMode::User);
    natal.custom_ayanamsa_t0 = Some(2_451_545.0);
    natal.custom_ayanamsa_ayan_t0 = Some(20.0);
    let inherited = resolve_configuration(&natal, ReturnEnrichments::default(), None).unwrap();
    assert_eq!(inherited.custom_ayanamsa_t0, Some(2_451_545.0));
    assert_eq!(inherited.custom_ayanamsa_ayan_t0, Some(20.0));
    assert!(!inherited.calculate_gauquelin);

    natal.gauquelin_sector_cusps = Some(vec![0.0; 36]);
    let epoch = resolve_configuration(
        &natal,
        ReturnEnrichments {
            custom_ayanamsa_t0: Some(2_451_546.25),
            ..Default::default()
        },
        None,
    )
    .unwrap();
    assert_eq!(
        epoch.custom_ayanamsa_t0.unwrap().to_bits(),
        2_451_546.25_f64.to_bits()
    );
    assert_eq!(epoch.custom_ayanamsa_ayan_t0, Some(20.0));
    assert!(epoch.calculate_gauquelin);
    natal.gauquelin_sector_cusps = None;
    let offset = resolve_configuration(
        &natal,
        ReturnEnrichments {
            custom_ayanamsa_ayan_t0: Some(-5.25),
            calculate_gauquelin: true,
            ..Default::default()
        },
        None,
    )
    .unwrap();
    assert_eq!(offset.custom_ayanamsa_t0, Some(2_451_545.0));
    assert_eq!(
        offset.custom_ayanamsa_ayan_t0.unwrap().to_bits(),
        (-5.25_f64).to_bits()
    );
    assert!(offset.calculate_gauquelin);

    natal.custom_ayanamsa_ayan_t0 = None;
    let error = resolve_configuration(&natal, ReturnEnrichments::default(), None).unwrap_err();
    assert_eq!(
        error.to_string(),
        "PlanetaryReturnFactory requires both custom_ayanamsa_t0 and custom_ayanamsa_ayan_t0 when sidereal_mode='USER'."
    );
}

#[test]
fn online_return_location_retains_declared_metadata_and_zero_day_cache_policy() {
    #[derive(Default)]
    struct Geonames(RefCell<Vec<&'static str>>);
    impl GeonamesTransport for Geonames {
        fn cache_namespace(&self) -> String {
            format!("rust_api:returns_location:{}", std::process::id())
        }
        fn search_city(
            &self,
            query: &CitySearchQuery,
        ) -> std::result::Result<Value, TransportError> {
            assert_eq!(
                (&*query.city, &*query.nation, &*query.username),
                ("Selected site", "FR", "fixture account")
            );
            self.0.borrow_mut().push("city");
            Ok(
                json!({"geonames": [{"name": "Returned site", "lat":"41.25", "lng":"12.5", "countryCode":"IT"}]}),
            )
        }
        fn timezone_for(
            &self,
            query: &TimezoneQuery,
        ) -> std::result::Result<Value, TransportError> {
            assert_eq!(
                (&*query.lat, &*query.lng, &*query.username),
                ("41.25", "12.5", "fixture account")
            );
            self.0.borrow_mut().push("timezone");
            Ok(json!({"timezoneId": "Etc/UTC"}))
        }
    }
    let transport = Geonames::default();
    let mut selected = None;
    for _ in 0..2 {
        let notes = RefCell::new(Vec::new());
        let resolved = resolve_location(
            ReturnLocationInput {
                city: Some("Selected site".into()),
                nation: Some("FR".into()),
                lng: Some(15.5),
                lat: None,
                tz_str: None,
                online: true,
                username: Some("fixture account".into()),
                cache_days: 0,
                altitude: Some(117.25),
            },
            &transport,
            "unselected default",
            "unused username warning",
            &|level, message| {
                notes
                    .borrow_mut()
                    .push((level.to_owned(), message.to_owned()));
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(
            notes.into_inner(),
            [(
                "info".to_owned(),
                "Fetching timezone/coordinates from geonames".to_owned()
            )]
        );
        assert_eq!(resolved.location.city.as_deref(), Some("Selected site"));
        assert_eq!(resolved.location.nation.as_deref(), Some("FR"));
        assert_eq!(resolved.location.lng, 15.5);
        assert_eq!(resolved.location.lat, 41.25);
        assert_eq!(resolved.location.tz_str, "Etc/UTC");
        assert_eq!(resolved.location.altitude, Some(117.25));
        let fields = resolved.city_data.unwrap();
        assert_eq!(fields[1], ("from_tz_cache".to_owned(), json!(false)));
        assert_eq!(fields[6], ("from_country_cache".to_owned(), json!(false)));
        assert_eq!(fields[5], ("countryCode".to_owned(), json!("IT")));
        selected = Some(resolved.location);
    }
    assert_eq!(
        transport.0.into_inner(),
        ["city", "timezone", "city", "timezone"]
    );

    let mut natal = subjects().0;
    natal.perspective_type = Perspective::Topocentric;
    let configuration = resolve_configuration(
        &natal,
        ReturnEnrichments {
            custom_ayanamsa_t0: Some(2_451_545.0),
            custom_ayanamsa_ayan_t0: Some(22.5),
            calculate_gauquelin: true,
            ..Default::default()
        },
        None,
    )
    .unwrap();
    let factory = ReturnFactory::from_resolved(natal, selected.unwrap(), configuration);
    let crossing = SolarCrossing::default();
    let recast = factory
        .prepare_julian_day(
            &crossing,
            2_451_544.5,
            &ReturnSearch::SolarLunar("Solar".into()),
            false,
            None,
        )
        .unwrap();
    let requests = crossing.0.into_inner();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].observer, Some((15.5, 41.25, 117.25)));
    assert_eq!(requests[0].custom_ayanamsa_t0, Some(2_451_545.0));
    assert_eq!(requests[0].custom_ayanamsa_ayan_t0, Some(22.5));
    assert_eq!(recast.request.birth.altitude, Some(117.25));
    assert_eq!(recast.request.birth.city.as_deref(), Some("Selected site"));
    assert_eq!(recast.request.birth.nation.as_deref(), Some("FR"));
    assert_eq!(recast.request.birth.custom_ayanamsa_t0, Some(2_451_545.0));
    assert_eq!(recast.request.birth.custom_ayanamsa_ayan_t0, Some(22.5));
    assert!(recast.request.birth.calculate_gauquelin);
    assert_eq!(recast.request.iso_utc_time, "2000-01-01T12:00:00+00:00");
}

#[derive(Default)]
struct SolarCrossing(RefCell<Vec<ReturnCrossingRequest>>);
impl PositionService for SolarCrossing {
    fn engine(&self) -> EngineId {
        EngineId::Swiss
    }
    fn position(&self, _: &PositionRequest) -> Result<EclipticPosition> {
        panic!("resolved native solar return does not need position fallback")
    }
}
impl ReturnCrossingService for SolarCrossing {
    fn engine(&self) -> EngineId {
        EngineId::Swiss
    }
    fn solar_crossing(&self, request: &ReturnCrossingRequest) -> Result<f64> {
        self.0.borrow_mut().push(request.clone());
        Ok(2_451_545.0)
    }
    fn lunar_crossing(&self, _: &ReturnCrossingRequest) -> Result<f64> {
        panic!("solar request selected")
    }
    fn lunar_node_crossing(&self, _: &ReturnCrossingRequest) -> Result<LunarNodeCrossing> {
        panic!("solar request selected")
    }
    fn heliocentric_crossing(&self, _: &ReturnCrossingRequest, _: BodyId) -> Result<f64> {
        panic!("solar request selected")
    }
}

#[test]
fn return_model_point_borrows_its_stored_base_and_preserves_absence() {
    let (subject, _) = subjects();
    let chart = ReturnSubject {
        subject: Box::new(subject.into_base()),
        return_type: ReturnType::Lunar,
    };
    let from_base = chart.subject.sun.as_ref().unwrap();
    let from_return = chart.point(AstrologicalPoint::Sun).unwrap();
    assert!(std::ptr::eq(from_base, from_return));
    assert_eq!(from_return.abs_pos.to_bits(), 100.0_f64.to_bits());
    assert!(chart.point(AstrologicalPoint::Mercury).is_none());

    let unlabeled =
        ReturnLocation::offline(Some(0.0), Some(0.0), Some("Etc/UTC"), None, None, None).unwrap();
    assert_eq!(unlabeled.city, None);
    assert_eq!(unlabeled.nation, None);
    assert!(matches!(
        ReturnLocation::offline(Some(0.0), Some(0.0), Some(""), None, None, None),
        Err(KerykeionError::InvalidConfiguration(_))
    ));
}
