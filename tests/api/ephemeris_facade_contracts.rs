use std::cell::Cell;
use std::path::{Path, PathBuf};

use kerykeion_core::backend::{
    EngineId, HeliacalAtmosphere, HeliacalEventKind, HeliacalObserver, HeliacalService,
    HeliacalViewer, LunarNodeCrossing, ReturnCrossingRequest, ReturnCrossingService,
};
use kerykeion_core::backend::{
    calendar::angles::normalize_ephe_degrees,
    events::{crossings as crossing, heliacal, occultations as occult},
    lunar,
    session::{
        configuration::{
            SessionConfiguration, auto_fallback_context, local_sidereal_hours,
            missing_sidereal_constant, reader_range_message,
        },
        selection::Selection,
    },
};
use kerykeion_core::configuration::settings::BodyId;
use kerykeion_core::foundation::enums::ZodiacType;
use kerykeion_core::foundation::systems::{Perspective, SiderealMode};
use kerykeion_core::{KerykeionError, Result};

#[test]
fn textual_directions_share_spelling_error_and_normalization() {
    for (word, backward) in [
        ("backward", true),
        ("  BACKWARDS\t", true),
        ("bacKward", true),
        ("TrUe", true),
        ("1", true),
        ("forward", false),
        (" FORWARDS ", false),
        ("false", false),
        ("0", false),
        ("", false),
    ] {
        assert_eq!(crossing::direction_word(word), Ok(backward));
        assert_eq!(
            lunar::direction(&lunar::Direction::Word(word.into()), false).unwrap(),
            backward
        );
        assert_eq!(
            occult::direction(&occult::Direction::Word(word.into()), false).unwrap(),
            occult::Search {
                backward,
                one_try: false,
            }
        );
    }
    let word = " side'ways ";
    let message = "invalid backwards value \" side'ways \": expected a bool, an int, or one of 'backward'/'backwards'/'true'/'1' (backward search) or 'forward'/'forwards'/'false'/'0'/'' (forward search)";
    assert_eq!(crossing::direction_word(word), Err(message.into()));

    for (swiss, expected) in [
        (false, message),
        (true, "backwards must be an integer on the Swiss backend"),
    ] {
        for error in [
            lunar::direction(&lunar::Direction::Word(word.into()), swiss).unwrap_err(),
            occult::direction(&occult::Direction::Word(word.into()), swiss).unwrap_err(),
        ] {
            assert!(matches!(error, KerykeionError::InvalidType(detail) if detail == expected));
        }
    }
    for swiss in [false, true] {
        assert!(lunar::direction(&lunar::Direction::Integer(32768), swiss).unwrap());
        assert_eq!(
            occult::direction(&occult::Direction::Bits(32768), swiss).unwrap(),
            occult::Search {
                backward: false,
                one_try: true
            }
        );
        assert_eq!(
            occult::direction(&occult::Direction::Bits(32769), swiss).unwrap(),
            occult::Search {
                backward: true,
                one_try: true
            }
        );
    }
}

#[test]
fn configured_crossings_share_projection_and_preserve_error_order() {
    let active = SessionConfiguration {
        zodiac_type: Some("Sidereal".into()),
        sidereal_mode: Some("USER".into()),
        custom_ayanamsa_t0: Some(2_451_545.0),
        custom_ayanamsa_ayan_t0: Some(-0.0),
        perspective_type: Some("Topocentric".into()),
        topo: Some((12.5, 41.9, 100.0)),
    };
    let options = SessionConfiguration::default();
    let observer = Some((-70.4, 28.0, 800.0));
    let (day, target) = (2_460_310.5_f64, 275.25_f64);
    let (heliocentric, body) = crossing::configured_heliocentric_request(
        day,
        target,
        4,
        &options,
        Some(&active),
        observer,
    )
    .unwrap();
    let longitude =
        crossing::configured_request(day, target, &options, Some(&active), observer).unwrap();
    assert_eq!(heliocentric, longitude);
    assert_eq!(body, BodyId(4));
    assert_eq!(heliocentric.julian_day.to_bits(), day.to_bits());
    assert_eq!(heliocentric.target_longitude.to_bits(), target.to_bits());
    assert_eq!(heliocentric.zodiac, ZodiacType::Sidereal);
    assert_eq!(heliocentric.sidereal, Some(SiderealMode::User));
    assert_eq!(heliocentric.custom_ayanamsa_t0, active.custom_ayanamsa_t0);
    assert_eq!(
        heliocentric.custom_ayanamsa_ayan_t0.map(f64::to_bits),
        Some((-0.0_f64).to_bits())
    );
    assert_eq!(heliocentric.perspective, Perspective::Topocentric);
    assert_eq!(heliocentric.observer, observer);
    assert!(!heliocentric.backwards);

    let invalid_mode = SessionConfiguration {
        sidereal_mode: Some("USER".into()),
        ..options.clone()
    };
    let message = "sidereal_mode='USER' requires custom_ayanamsa_t0 and custom_ayanamsa_ayan_t0";
    assert_eq!(invalid_mode.validate(true), Err(message.into()));
    let failure = crossing::configured_heliocentric_request(
        f64::NAN,
        target,
        -10,
        &invalid_mode,
        Some(&active),
        observer,
    )
    .unwrap_err();
    assert!(matches!(failure, KerykeionError::InvalidValue(_)));
    assert!(failure.to_string().contains(message));
    let failure = crossing::configured_heliocentric_request(
        f64::NAN,
        target,
        -10,
        &options,
        Some(&active),
        observer,
    )
    .unwrap_err();
    assert!(
        matches!(failure, KerykeionError::InvalidConfiguration(message)
        if message == "unknown body id -10: expected a directly-calculable Swiss body number")
    );
    let failure = crossing::configured_heliocentric_request(
        f64::NAN,
        target,
        4,
        &options,
        Some(&active),
        observer,
    )
    .unwrap_err();
    assert!(
        matches!(failure, KerykeionError::InvalidConfiguration(message)
        if message == "julian_day and target_longitude must be finite numbers")
    );

    let explicit = SessionConfiguration {
        sidereal_mode: Some("LAHIRI".into()),
        topo: Some((0.0, -90.0, 10.0)),
        ..options
    };
    let projected =
        crossing::configured_request(day, target, &explicit, Some(&active), observer).unwrap();
    assert_eq!(projected.sidereal, Some(SiderealMode::Lahiri));
    assert_eq!(projected.custom_ayanamsa_t0, None);
    assert_eq!(projected.custom_ayanamsa_ayan_t0, None);
    assert_eq!(projected.observer, explicit.topo);
}

#[test]
fn raw_angle_and_observer_admission_retains_existing_limits() {
    assert_eq!(normalize_ephe_degrees(-0.0).to_bits(), 0.0_f64.to_bits());
    assert_eq!(normalize_ephe_degrees(-5e-14).to_bits(), 0.0_f64.to_bits());
    assert_eq!(
        normalize_ephe_degrees(-725.0).to_bits(),
        355.0_f64.to_bits()
    );
    assert_eq!(
        local_sidereal_hours(1.0, -30.0).unwrap().to_bits(),
        23.0_f64.to_bits()
    );
    assert_eq!(
        local_sidereal_hours(23.0, 15.0).unwrap().to_bits(),
        0.0_f64.to_bits()
    );
    assert!(matches!(local_sidereal_hours(1.0, f64::INFINITY),
        Err(KerykeionError::InvalidConfiguration(text)) if text == "sidereal time and longitude must be finite"));

    let (target, flags) = crossing::experimental_target(-std::f64::consts::FRAC_PI_2, 8192 | 258);
    assert_eq!(target.to_bits(), 270.0_f64.to_bits());
    assert_eq!(flags, 258);
    let (target, flags) = crossing::experimental_target(721.0, 258);
    assert_eq!(target.to_bits(), 1.0_f64.to_bits());
    assert_eq!(flags, 258);
    for (solar, tt, expected) in [
        (
            Some(true),
            false,
            Some("swisseph.solcross_ut: geographic position has not been set"),
        ),
        (
            Some(false),
            false,
            Some("mooncross_ut: geographic position has not been set"),
        ),
        (Some(true), true, None),
        (Some(false), true, None),
        (
            None,
            false,
            Some("mooncross_node: geographic position has not been set"),
        ),
        (
            None,
            true,
            Some("mooncross_node: geographic position has not been set"),
        ),
    ] {
        assert_eq!(
            crossing::missing_observer(solar, tt, 32768 | 2, None),
            expected
        );
        assert_eq!(crossing::missing_observer(solar, tt, 2, None), None);
        assert_eq!(
            crossing::missing_observer(solar, tt, 32768 | 2, Some((0.0, 0.0, 0.0))),
            None
        );
    }
    assert_eq!(
        missing_sidereal_constant(""),
        "Unknown sidereal_mode '': the ephemeris backend has no ayanamsa constant 'SIDM_FAGAN_BRADLEY'."
    );
    assert_eq!(
        missing_sidereal_constant("ZETA"),
        "Unknown sidereal_mode 'ZETA': the ephemeris backend has no ayanamsa constant 'SIDM_ZETA'."
    );
    assert_eq!(
        auto_fallback_context(17, 2_451_545.125),
        "body=17 jd=2451545.1"
    );
    assert_eq!(
        reader_range_message(17, -0.0, 1.0, 2.5),
        "JD -0.0 outside range [1.0, 2.5] for body 17"
    );
}

struct CrossingReader {
    expected: ReturnCrossingRequest,
    calls: Cell<usize>,
}

impl ReturnCrossingService for CrossingReader {
    fn engine(&self) -> EngineId {
        EngineId::LibEphemeris
    }

    fn solar_crossing(&self, request: &ReturnCrossingRequest) -> Result<f64> {
        assert_eq!(request, &self.expected);
        assert_eq!(self.calls.replace(1), 0);
        Ok(2_460_313.5)
    }

    fn lunar_crossing(&self, request: &ReturnCrossingRequest) -> Result<f64> {
        assert_eq!(request, &self.expected);
        assert_eq!(self.calls.replace(2), 1);
        Err(KerykeionError::BackendFailure("lunar refusal".into()))
    }

    fn lunar_node_crossing(&self, request: &ReturnCrossingRequest) -> Result<LunarNodeCrossing> {
        assert_eq!(
            request,
            &ReturnCrossingRequest {
                julian_day: self.expected.julian_day,
                target_longitude: 0.0,
                zodiac: ZodiacType::Tropical,
                sidereal: None,
                custom_ayanamsa_t0: None,
                custom_ayanamsa_ayan_t0: None,
                perspective: Perspective::ApparentGeocentric,
                observer: None,
                backwards: false,
            }
        );
        assert_eq!(self.calls.replace(4), 3);
        Ok(LunarNodeCrossing {
            julian_day: 2_460_315.5,
            longitude: 185.25,
            latitude: -0.0,
        })
    }

    fn heliocentric_crossing(&self, request: &ReturnCrossingRequest, body: BodyId) -> Result<f64> {
        assert_eq!(request, &self.expected);
        assert_eq!(body, BodyId(4));
        assert_eq!(self.calls.replace(3), 2);
        Ok(2_460_314.25)
    }
}

#[test]
fn crossing_readers_keep_one_call_and_original_results() {
    let expected = ReturnCrossingRequest {
        julian_day: 2_460_310.5,
        target_longitude: 265.0,
        zodiac: ZodiacType::Sidereal,
        sidereal: Some(SiderealMode::Lahiri),
        custom_ayanamsa_t0: None,
        custom_ayanamsa_ayan_t0: None,
        perspective: Perspective::Topocentric,
        observer: Some((12.5, 41.9, 100.0)),
        backwards: false,
    };
    let reader = CrossingReader {
        expected,
        calls: Cell::new(0),
    };
    assert_eq!(
        crossing::longitude(&reader, &reader.expected, true)
            .unwrap()
            .to_bits(),
        2_460_313.5_f64.to_bits()
    );
    assert!(
        matches!(crossing::longitude(&reader, &reader.expected, false),
        Err(KerykeionError::BackendFailure(text)) if text == "lunar refusal")
    );
    assert_eq!(
        crossing::heliocentric(&reader, &reader.expected, BodyId(4))
            .unwrap()
            .to_bits(),
        2_460_314.25_f64.to_bits()
    );
    assert!(matches!(crossing::lunar_node(&reader, f64::INFINITY),
        Err(KerykeionError::InvalidConfiguration(text)) if text == "julian_day must be a finite number"));
    assert_eq!(reader.calls.get(), 3);
    let node = crossing::lunar_node(&reader, reader.expected.julian_day).unwrap();
    assert_eq!(reader.calls.get(), 4);
    assert_eq!(
        [node.julian_day, node.longitude, node.latitude].map(f64::to_bits),
        [2_460_315.5, 185.25, -0.0].map(f64::to_bits)
    );
}

struct HeliacalReader<'a> {
    expected: &'a heliacal::Convenience,
    calls: Cell<usize>,
}

impl HeliacalService for HeliacalReader<'_> {
    fn engine(&self) -> EngineId {
        EngineId::LibEphemeris
    }

    fn next_heliacal_event(
        &self,
        day: f64,
        name: &str,
        event: HeliacalEventKind,
        site: HeliacalObserver,
        atmosphere: HeliacalAtmosphere,
        viewer: HeliacalViewer,
    ) -> Result<Option<f64>> {
        assert_eq!(day.to_bits(), self.expected.day.to_bits());
        assert_eq!(name, self.expected.name);
        assert_eq!(event, self.expected.event);
        assert_eq!(site, self.expected.site);
        assert_eq!(atmosphere, self.expected.atmosphere);
        assert_eq!(viewer, self.expected.observer);
        let calls = self.calls.get();
        self.calls.set(calls + 1);
        match calls {
            0 => Ok(Some(2_460_311.0)),
            1 => Ok(None),
            2 => Err(KerykeionError::BackendFailure("outside coverage".into())),
            _ => panic!("unexpected retry of the native service"),
        }
    }
}

#[test]
fn heliacal_convenience_preserves_observer_roles_and_native_outcomes() {
    use heliacal::Parameters::{Defaults, Invalid, Values};
    let day = 2_460_310.5_f64;
    let name = " Regulus ";
    let atmosphere = [1013.25, 13.5, 61.0, 0.2];
    let observer = [42.0, 1.25, 1.0, 7.0, 21.0, 0.85];
    let prepared = heliacal::convenience(
        day,
        name.into(),
        1,
        heliacal::HeliacalConditions {
            site: HeliacalObserver {
                latitude: 41.9,
                longitude: 12.5,
                altitude_m: 100.0,
            },
            atmosphere: Values(&atmosphere),
            viewer: Values(&observer),
        },
    )
    .unwrap();
    assert_eq!(prepared.day.to_bits(), day.to_bits());
    assert_eq!(prepared.name, name);
    assert_eq!(prepared.event, HeliacalEventKind::Rising);
    assert_eq!(
        prepared.site,
        HeliacalObserver {
            longitude: 12.5,
            latitude: 41.9,
            altitude_m: 100.0
        }
    );
    assert_eq!(
        prepared.atmosphere,
        HeliacalAtmosphere {
            pressure_mbar: 1013.25,
            temperature_c: 13.5,
            humidity_pct: 61.0,
            extinction: 0.2
        }
    );
    assert_eq!(
        prepared.observer,
        HeliacalViewer {
            age_years: 42.0,
            snellen_ratio: 1.25,
            binocular: 1.0,
            magnification: 7.0,
            aperture_mm: 21.0,
            transmission: 0.85
        }
    );
    let reader = HeliacalReader {
        expected: &prepared,
        calls: Cell::new(0),
    };
    assert_eq!(
        heliacal::next(&reader, &prepared)
            .unwrap()
            .map(f64::to_bits),
        Some(2_460_311.0_f64.to_bits())
    );
    assert_eq!(heliacal::next(&reader, &prepared).unwrap(), None);
    assert!(matches!(heliacal::next(&reader, &prepared),
        Err(KerykeionError::BackendFailure(text)) if text == "outside coverage"));
    assert_eq!(reader.calls.get(), 3);
    for (atmo, viewer, message) in [
        (
            Invalid,
            Defaults,
            "atmo must contain exactly 4 finite numeric values.",
        ),
        (
            Values(&atmosphere[..3]),
            Defaults,
            "atmo must contain exactly 4 finite numeric values.",
        ),
        (
            Defaults,
            Invalid,
            "observer must contain exactly 6 finite numeric values.",
        ),
        (
            Defaults,
            Values(&[0.0, 1.0, f64::NAN, 0.0, 0.0, 0.0]),
            "observer must contain exactly 6 finite numeric values.",
        ),
    ] {
        assert!(
            matches!(heliacal::convenience(day, name.into(), 1, heliacal::HeliacalConditions {
                site: HeliacalObserver { latitude: 0.0, longitude: 0.0, altitude_m: 0.0 },
                atmosphere: atmo, viewer,
            }),
            Err(KerykeionError::InvalidConfiguration(text)) if text == message)
        );
    }
}

#[test]
fn selection_preserves_file_directory_setup_and_import_parameters() {
    let Selection::Import { path, cache, mode } = Selection::default() else {
        panic!("default selection must retain the lazy import request");
    };
    assert_eq!(path, PathBuf::new());
    assert_eq!(cache, None);
    assert_eq!(mode, None);

    let import = Selection::Import {
        path: "pending/import.leb".into(),
        cache: Some(8_192),
        mode: Some("leb".into()),
    };
    let file = Selection::File {
        path: "data/image.leb".into(),
        cache: Some(2_048),
    };
    let directory = Selection::Directory {
        path: "data/tier".into(),
        tier: "extended".into(),
        cache: None,
    };
    let setup = Selection::Setup {
        directory: Some("configured/root".into()),
        tier: Some("medium".into()),
        toml: Some("explicit/settings.toml".into()),
        cache: Some(4_096),
        cumulative: false,
        mode: "auto".into(),
        resolved_path: Some("resolved/path.leb".into()),
    };
    for (value, expected_path, budget) in [
        (&import, "pending/import.leb", Some(8_192)),
        (&file, "data/image.leb", Some(2_048)),
        (&directory, "data/tier", None),
        (&setup, "resolved/path.leb", Some(4_096)),
    ] {
        assert_eq!(value.engine(), "leb");
        assert_eq!(value.path(), Some(Path::new(expected_path)));
        assert_eq!(value.cache(), budget);
    }
    let Selection::Import { path, cache, mode } = import else {
        panic!("expected explicit import")
    };
    assert_eq!(path, Path::new("pending/import.leb"));
    assert_eq!(cache, Some(8_192));
    assert_eq!(mode.as_deref(), Some("leb"));
    let Selection::Directory { tier, .. } = directory else {
        panic!("expected tier directory")
    };
    assert_eq!(tier, "extended");
    let Selection::Setup {
        directory,
        tier,
        toml,
        cache,
        cumulative,
        mode,
        resolved_path,
    } = setup
    else {
        panic!("expected configured selection")
    };
    assert_eq!(directory.as_deref(), Some(Path::new("configured/root")));
    assert_eq!(tier.as_deref(), Some("medium"));
    assert_eq!(toml.as_deref(), Some(Path::new("explicit/settings.toml")));
    assert_eq!(cache, Some(4_096));
    assert!(!cumulative);
    assert_eq!(mode, "auto");
    assert_eq!(
        resolved_path.as_deref(),
        Some(Path::new("resolved/path.leb"))
    );
}
