use std::cell::RefCell;

use kerykeion_core::Result;
use kerykeion_core::backend::{
    EngineId, NodesApsidesData, NodesMethod, NodesService, PhenomenaData, PhenomenaService,
    SiderealModeWithParams, SiderealService,
};
use kerykeion_core::configuration::settings::BodyId;
use kerykeion_core::foundation::enums::ZodiacType;
use kerykeion_core::foundation::systems::SiderealMode;
use kerykeion_core::sky::phenomena::{
    PhenomenaPlan, PlanetaryPhenomenaFactory, SolarPhaseThresholds,
};
use kerykeion_core::sky::planetary_nodes::{ApsisKind, NodesPlan, PlanetaryNodesFactory};
use kerykeion_core::subjects::subject::create_subject;

#[derive(Debug, PartialEq)]
enum Request {
    Ayanamsa(u64, SiderealMode, Option<u64>, Option<u64>),
    Nodes(u64, BodyId, NodesMethod),
    Sun(u64),
    Phenomena(u64, BodyId),
}

#[derive(Default)]
struct StoredMomentBackend(RefCell<Vec<Request>>);

impl SiderealService for StoredMomentBackend {
    fn engine(&self) -> EngineId {
        EngineId::LibEphemeris
    }

    fn ayanamsa(&self, day: f64, mode: SiderealModeWithParams) -> Result<f64> {
        self.0.borrow_mut().push(Request::Ayanamsa(
            day.to_bits(),
            mode.mode,
            mode.custom_t0.map(f64::to_bits),
            mode.custom_ayan_t0.map(f64::to_bits),
        ));
        Ok(25.0)
    }
}

impl NodesService for StoredMomentBackend {
    fn engine(&self) -> EngineId {
        EngineId::LibEphemeris
    }

    fn nodes_apsides(
        &self,
        day: f64,
        body: BodyId,
        method: NodesMethod,
    ) -> Result<NodesApsidesData> {
        self.0
            .borrow_mut()
            .push(Request::Nodes(day.to_bits(), body, method));
        Ok(NodesApsidesData {
            ascending_longitude: 10.0,
            descending_longitude: 190.0,
            perihelion_longitude: 85.0,
            aphelion_longitude: 265.0,
        })
    }
}

impl PhenomenaService for StoredMomentBackend {
    fn engine(&self) -> EngineId {
        EngineId::LibEphemeris
    }

    fn phenomena(&self, day: f64, body: BodyId) -> Result<PhenomenaData> {
        self.0
            .borrow_mut()
            .push(Request::Phenomena(day.to_bits(), body));
        Ok(PhenomenaData {
            phase_angle: 6.0,
            phase: 0.75,
            elongation: 12.0,
            apparent_diameter: 0.03125,
            apparent_magnitude: -1.5,
        })
    }

    fn sun_longitude(&self, day: f64) -> Result<f64> {
        self.0.borrow_mut().push(Request::Sun(day.to_bits()));
        Ok(110.0)
    }

    fn planet_longitude(&self, _: f64, _: BodyId) -> Result<f64> {
        panic!("an outer planet does not need an individual longitude");
    }
}

fn stored_subject() -> kerykeion_core::Subject {
    let mut subject = create_subject(&super::SyntheticBackend::default(), &super::input()).unwrap();
    subject.zodiac_type = ZodiacType::Sidereal;
    subject.sidereal_mode = Some(SiderealMode::User);
    subject.custom_ayanamsa_t0 = Some(2_451_545.0);
    subject.custom_ayanamsa_ayan_t0 = Some(-0.0);
    subject
}

#[test]
fn nodes_plan_and_subject_projection_preserve_the_stored_time_and_exact_user_frame() {
    let subject = stored_subject();
    let day = subject.julian_day;
    let iso = &subject.iso_formatted_utc_datetime;
    let plan = NodesPlan::new(day, iso.clone(), "osculating", Some(&["Mars"])).unwrap();
    assert_eq!(plan.julian_day.to_bits(), day.to_bits());
    assert_eq!(&plan.iso_datetime, iso);

    let backend = StoredMomentBackend::default();
    let got =
        PlanetaryNodesFactory::from_subject(&backend, &subject, "osculating", Some(&["Mars"]))
            .unwrap();
    assert_eq!(got.julian_day.to_bits(), day.to_bits());
    assert_eq!(&got.iso_datetime, iso);
    assert_eq!(got.method, "osculating");
    assert_eq!(got.nodes.len(), 1);
    let node = &got.nodes[0];
    assert_eq!(node.planet_name, "Mars");
    assert_eq!(node.ascending_node.abs_pos.to_bits(), 345.0_f64.to_bits());
    assert_eq!(node.apsis_kind.as_str(), "heliocentric");
    assert_eq!(ApsisKind::of_planet("Moon").as_str(), "geocentric");
    assert_eq!(
        backend.0.into_inner(),
        [
            Request::Ayanamsa(
                day.to_bits(),
                SiderealMode::User,
                Some(2_451_545.0_f64.to_bits()),
                Some((-0.0_f64).to_bits())
            ),
            Request::Nodes(day.to_bits(), BodyId(4), NodesMethod::Osculating)
        ]
    );
}

#[test]
fn phenomena_plan_and_subject_projection_use_the_stored_time_and_tropical_service() {
    let subject = stored_subject();
    let day = subject.julian_day;
    let iso = &subject.iso_formatted_utc_datetime;
    let plan = PhenomenaPlan::new(
        day,
        iso.clone(),
        Some(&["Mars"]),
        SolarPhaseThresholds::default(),
    )
    .unwrap();
    assert_eq!(plan.julian_day.to_bits(), day.to_bits());
    assert_eq!(&plan.iso_datetime, iso);

    let backend = StoredMomentBackend::default();
    let result =
        PlanetaryPhenomenaFactory::from_subject(&backend, &subject, Some(&["Mars"]), None).unwrap();
    assert_eq!(result.julian_day.to_bits(), day.to_bits());
    assert_eq!(&result.iso_datetime, iso);
    assert_eq!(result.phenomena.len(), 1);
    let mars = &result.phenomena[0];
    assert_eq!(mars.name, "Mars");
    assert_eq!(mars.phase, 0.75);
    assert_eq!(mars.is_morning_star, None);
    assert_eq!(mars.is_evening_star, None);
    assert_eq!(
        backend.0.into_inner(),
        [
            Request::Sun(day.to_bits()),
            Request::Phenomena(day.to_bits(), BodyId(4))
        ]
    );
}
