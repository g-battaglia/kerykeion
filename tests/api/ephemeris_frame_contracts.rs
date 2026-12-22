use std::cell::RefCell;

use kerykeion_core::backend::PolarStrategy;
use kerykeion_core::backend::{
    events::crossings as crossing,
    houses::{self, polar},
    lunar,
    positions::{nodes, phenomena as pheno},
    session::{
        configuration::{CanonicalSetup, RequestOptions, SessionConfiguration, SessionScope},
        updates as facade_updates,
    },
    stars as star_visibility,
};
use kerykeion_core::foundation::angles::AngleField;
use kerykeion_core::foundation::enums::{HouseName, ZodiacType};
use kerykeion_core::foundation::systems::{HouseSystem, Perspective, SiderealMode};
use kerykeion_core::{KerykeionError, Result};

use super::support::SyntheticBackend;

const DAY: f64 = 2_460_310.5;

#[test]
fn house_and_crossing_frames_retain_raw_and_configured_admission() {
    let raw_site = Some((240.0, -90.0, -0.0_f64));
    let raw_frame = RequestOptions {
        zodiac: ZodiacType::Sidereal,
        perspective: Perspective::Topocentric,
        topo: raw_site,
        ..RequestOptions::default()
    };
    let raw_house = houses::request(
        DAY,
        houses::HouseOptions {
            system: HouseSystem::Placidus,
            location: (41.9, 12.5),
            frame: raw_frame,
            context: "contract",
            polar_strategy: PolarStrategy::SubstituteSystem,
        },
    )
    .unwrap();
    let raw_crossing = crossing::request(DAY, 90.0, raw_frame).unwrap();
    assert_eq!(raw_house.zodiac, ZodiacType::Sidereal);
    assert_eq!(raw_house.sidereal, Some(SiderealMode::FaganBradley));
    assert_eq!(raw_house.sidereal, raw_crossing.sidereal);
    assert_eq!(raw_house.perspective, Perspective::Topocentric);
    for site in [raw_house.observer, raw_crossing.observer] {
        let (longitude, latitude, altitude) = site.unwrap();
        assert_eq!(
            [longitude, latitude, altitude].map(f64::to_bits),
            [240.0, -90.0, -0.0].map(f64::to_bits)
        );
    }
    let active = SessionConfiguration {
        zodiac_type: Some("Sidereal".into()),
        sidereal_mode: Some("USER".into()),
        custom_ayanamsa_t0: Some(2_451_545.0),
        custom_ayanamsa_ayan_t0: Some(23.5),
        perspective_type: Some("Topocentric".into()),
        topo: Some((12.5, 41.9, 100.0)),
    };
    let configured = |options: &SessionConfiguration, observer| {
        houses::configured_request(
            DAY,
            houses::HouseRingArguments {
                location: (41.9, 12.5),
                system: "P",
                context: "contract",
                strategy: "clamp_latitude",
            },
            options,
            Some(&active),
            observer,
        )
    };
    let error = configured(&SessionConfiguration::default(), raw_site).unwrap_err();
    assert!(matches!(error, KerykeionError::InvalidValue(_)));
    assert!(
        error
            .to_string()
            .contains("topo longitude must be between -180 and 180 degrees")
    );
    let site = Some((-180.0, -90.0, -0.0));
    let inherited = configured(&SessionConfiguration::default(), site).unwrap();
    assert_eq!(inherited.sidereal, Some(SiderealMode::User));
    assert_eq!(inherited.custom_ayanamsa_t0, active.custom_ayanamsa_t0);
    assert_eq!(
        inherited.custom_ayanamsa_ayan_t0,
        active.custom_ayanamsa_ayan_t0
    );
    assert_eq!(inherited.observer, site);
    assert_eq!(inherited.polar_strategy, PolarStrategy::ClampLatitude);
    assert_eq!(inherited.context, "contract");

    // An explicitly empty mode uses the request default without borrowing USER operands.
    let options = SessionConfiguration {
        sidereal_mode: Some(String::new()),
        ..Default::default()
    };
    let override_frame = configured(&options, site).unwrap();
    assert_eq!(override_frame.sidereal, Some(SiderealMode::FaganBradley));
    assert!(override_frame.custom_ayanamsa_t0.is_none());
    assert!(override_frame.custom_ayanamsa_ayan_t0.is_none());
    assert_eq!(active.sidereal_mode.as_deref(), Some("USER"));

    let error = houses::request(
        DAY,
        houses::HouseOptions {
            system: HouseSystem::Placidus,
            location: (41.9, 12.5),
            frame: RequestOptions {
                sidereal: Some(SiderealMode::User),
                topo: None,
                ..raw_frame
            },
            context: "",
            polar_strategy: PolarStrategy::SubstituteSystem,
        },
    )
    .unwrap_err();
    assert!(
        matches!(error, KerykeionError::InvalidConfiguration(message)
        if message == "sidereal_mode='USER' requires finite custom_ayanamsa_t0 and custom_ayanamsa_ayan_t0")
    );

    let service = SyntheticBackend::default();
    let ring = houses::read(&service, &override_frame).unwrap();
    assert_eq!(service.calls.get(), 1);
    assert_eq!(ring.effective_system, HouseSystem::Placidus);
    assert_eq!(
        ring.cusps.map(f64::to_bits),
        std::array::from_fn(|i| (10.0 + i as f64 * 30.0).to_bits())
    );
    assert_eq!(ring.cusp_speeds.map(f64::to_bits), [0; 12]);
    assert!(ring.polar_fallback.is_none());
}

#[test]
fn plain_house_flags_only_select_sunshine_ephemerides() {
    for system in *b"Ii" {
        for (flags, expected) in [
            (0, Some(0)),
            (2, Some(2)),
            (7, Some(7)),
            (-1, None),
            (258, None),
        ] {
            assert_eq!(houses::plain_flags(system, flags), expected);
            assert_eq!(houses::plain_flags(b'P', flags), Some(0));
        }
    }
}

#[test]
fn configuration_fields_and_read_scope_keep_their_original_roles() {
    assert_eq!(CanonicalSetup::default().precision, None);
    let setup = CanonicalSetup {
        precision: Some("extended".into()),
        ..Default::default()
    };
    assert_eq!(setup.precision.as_deref(), Some("extended"));
    let latitude =
        facade_updates::observer(true, (361.0, -90.5, 100.0), ["361", "-90.5"]).unwrap_err();
    assert_eq!(latitude.coordinate, "latitude");
    assert_eq!(
        [latitude.value, latitude.minimum, latitude.maximum].map(f64::to_bits),
        [-90.5, -90.0, 90.0].map(f64::to_bits)
    );
    let longitude =
        facade_updates::observer(true, (361.0, -90.0, 100.0), ["361", "-90"]).unwrap_err();
    assert_eq!(longitude.coordinate, "longitude");
    assert_eq!(
        [longitude.value, longitude.minimum, longitude.maximum].map(f64::to_bits),
        [361.0, -180.0, 360.0].map(f64::to_bits)
    );
    assert_eq!(
        facade_updates::observer(false, (361.0, -90.5, 100.0), ["361", "-90.5"]).unwrap(),
        (361.0, -90.5, 100.0)
    );

    let owner = SessionScope::enter().unwrap();
    assert!(SessionScope::enter_read().unwrap().is_none());
    assert!(SessionScope::enter_lifecycle_mutation().is_err());
    drop(owner);
    let read = SessionScope::enter_read()
        .unwrap()
        .expect("a top-level read owns its lease");
    assert!(SessionScope::enter_read().unwrap().is_none());
    assert!(SessionScope::enter().is_err());
    drop(read);
    assert!(SessionScope::enter().is_ok());
}

#[test]
fn diagnostic_labels_follow_the_native_operation_and_catalog_query() {
    use lunar::{Body, Request};
    let site = (12.5, 41.9, 100.0);
    for (body, global, local, how) in [
        (
            Body::Solar,
            "sol_eclipse_when_glob",
            "sol_eclipse_when_loc",
            "sol_eclipse_how",
        ),
        (
            Body::Lunar,
            "lun_eclipse_when",
            "lun_eclipse_when_loc",
            "lun_eclipse_how",
        ),
    ] {
        assert_eq!(
            Request::Global {
                body,
                day: DAY,
                flags: 2,
                eclipse_type: 0,
                backwards: true
            }
            .operation(),
            global
        );
        assert_eq!(
            Request::Local {
                body,
                day: DAY,
                site,
                flags: 2,
                backwards: false
            }
            .operation(),
            local
        );
        assert_eq!(
            Request::How {
                body,
                day: DAY,
                site,
                flags: 2
            }
            .operation(),
            how
        );
    }
    assert_eq!(
        Request::Where { day: DAY, flags: 2 }.operation(),
        "sol_eclipse_where"
    );
    assert_eq!(
        nodes::native_object_message("nod_aps_ut", "unsupported object: 42"),
        "nod_aps_ut: unsupported object: 42"
    );
    assert_eq!(
        pheno::uncurated_body_message(10433),
        "Asteroid 433 (body ID 10433) has no curated local model and online/SPK sources are disabled in calculation mode 'leb'."
    );
    let visibility = star_visibility::prepare_visibility(
        DAY,
        "Sirius,alCMa".into(),
        None,
        kerykeion_core::backend::events::heliacal::RawHeliacalWords {
            site: &[],
            atmosphere: &[],
            observer: &[],
        },
        2,
        512,
    )
    .unwrap();
    assert_eq!(visibility.day.to_bits(), DAY.to_bits());
    assert_eq!(visibility.name, "Sirius,alCMa");
    assert!(visibility.body.is_none());
}

struct PolarReader {
    calls: RefCell<Vec<String>>,
    fail_retry: bool,
}
impl polar::Backend for PolarReader {
    fn read(
        &self,
        day: f64,
        latitude: f64,
        longitude: f64,
        system: u8,
        flags: i32,
    ) -> Result<polar::Arrays> {
        assert_eq!(
            [day, longitude].map(f64::to_bits),
            [DAY, 12.5].map(f64::to_bits)
        );
        assert_eq!((system, flags), (b'G', 258));
        let first = self.calls.borrow().is_empty();
        let expected_latitude = if first { 70.0 } else { 65.5 - 1e-6 };
        assert_eq!(latitude.to_bits(), f64::to_bits(expected_latitude));
        self.calls
            .borrow_mut()
            .push(if first { "first" } else { "retry" }.into());
        if first || self.fail_retry {
            return Err(KerykeionError::BackendFailure(
                if first { "original" } else { "retry failure" }.into(),
            ));
        }
        Ok([
            vec![
                0., 30., 60., 90., 120., 150., 180., 210., 240., 270., 300., 330.,
            ],
            vec![0., 270.],
            vec![-0.; 12],
            vec![0.; 2],
        ])
    }

    fn polar_metadata(&self, error: &KerykeionError) -> Result<Option<polar::PolarMetadata>> {
        assert!(matches!(error, KerykeionError::BackendFailure(text) if text == "original"));
        self.calls.borrow_mut().push("metadata".into());
        Ok(Some(polar::PolarMetadata {
            threshold: Some(65.5),
            obliquity: Some(23.5),
        }))
    }

    fn house_name(&self, system: u8) -> Result<Option<String>> {
        assert_eq!(system, b'G');
        self.calls.borrow_mut().push("name".into());
        Ok(Some("Gauquelin".into()))
    }

    fn retry_failure(&self, original: KerykeionError, retry: KerykeionError) -> KerykeionError {
        assert!(matches!(original, KerykeionError::BackendFailure(text) if text == "original"));
        assert!(matches!(retry, KerykeionError::BackendFailure(text) if text == "retry failure"));
        self.calls.borrow_mut().push("failure".into());
        KerykeionError::BackendFailure("selected retry envelope".into())
    }

    fn latitude_notice(&self, message: &str) -> Result<()> {
        assert_eq!(
            message,
            "Latitude capped at 66° to keep house calculations stable."
        );
        self.calls.borrow_mut().push("latitude".into());
        Ok(())
    }

    fn fallback_warning(&self, message: &str) -> Result<()> {
        self.calls.borrow_mut().push(message.to_owned());
        Ok(())
    }
}

#[test]
fn polar_house_callbacks_keep_array_layout_warning_order_and_retry_errors() {
    let request = polar::Request {
        day: DAY,
        latitude: 70.0,
        longitude: 12.5,
        system: b'G',
        flags: 258,
        context: "bridge contract",
        strategy: "substitute_system",
    };
    let provider = PolarReader {
        calls: RefCell::new(Vec::new()),
        fail_retry: false,
    };
    let resolved = polar::extended(&provider, request).unwrap();
    let fallback = resolved.fallback.unwrap();
    assert_eq!(fallback.strategy, "clamp_latitude");
    assert_eq!(
        fallback.requested_house_system_name.as_deref(),
        Some("Gauquelin")
    );
    assert_eq!(
        fallback.used_house_system_name.as_deref(),
        Some("Gauquelin")
    );
    assert_eq!(fallback.affects, ["house_cusps", "angles"]);
    assert_eq!(
        provider.calls.take(),
        [
            "first",
            "metadata",
            "latitude",
            "retry",
            "name",
            "name",
            &fallback.message
        ]
    );

    let arrays = resolved.arrays;
    assert_eq!(arrays.each_ref().map(Vec::len), [12, 2, 12, 2]);
    assert!(
        arrays[2]
            .iter()
            .all(|word| word.to_bits() == (-0.0_f64).to_bits())
    );
    let (identified, coincident) = polar::ring_geometry(
        &arrays,
        &[
            (AngleField::Ascendant, 0),
            (AngleField::ImumCoeli, 3),
            (AngleField::MediumCoeli, 9),
            (AngleField::Descendant, 7),
        ],
        1e-8,
    )
    .unwrap();
    assert_eq!(
        identified,
        [
            (AngleField::Ascendant, HouseName::FirstHouse),
            (AngleField::ImumCoeli, HouseName::FourthHouse),
            (AngleField::MediumCoeli, HouseName::TenthHouse)
        ]
    );
    assert!(coincident.is_empty());
    let invalid = polar::ring_geometry(&arrays, &[(AngleField::Ascendant, 12)], 1e-8).unwrap_err();
    assert!(
        invalid
            .to_string()
            .contains("angle cusp index must be between 0 and 11")
    );

    let provider = PolarReader {
        calls: RefCell::new(Vec::new()),
        fail_retry: true,
    };
    let error = polar::extended(&provider, request).unwrap_err();
    assert!(
        matches!(error, KerykeionError::BackendFailure(text) if text == "selected retry envelope")
    );
    assert_eq!(
        provider.calls.take(),
        ["first", "metadata", "latitude", "retry", "failure"]
    );
}
