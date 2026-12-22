//! Native model-only house transport over an explicit sealed remote setup.
//! Ordinary models require no positions; Sunshine preserves the native sealed
//! network refusal. Tests use no HTTP or source-oracle process and retain no
//! astronomical reference arrays. The same public Session owns expectations.

use super::*;
use crate::backend::diagnostics::TraceService;
use crate::backend::{HouseCalculation, HouseCalculationRequest, HouseDivision, PolarStrategy};
use crate::foundation::systems::HouseSystem;
use libephemeris_core::context::NetworkPolicy;
use libephemeris_core::horizons::HorizonsConfig;

/// Construct a real remote owner with no optional local main image and no HTTP.
/// The sidereal case also retains the original raw setter state, so its existing
/// shared configuration must reach the public house entry without an LEB gate.
fn setup(zodiac: ZodiacType) -> (LibEphemerisBackend, EphemerisContext) {
    let mut backend = LibEphemerisBackend::with_discovered_setup_in(
        LebDiscoveryOptions {
            directory: Some("/definitely/absent-horizons-house-spk".into()),
            tier: Some("medium".into()),
            ..Default::default()
        },
        &LebDiscoveryEnv {
            mode: Some("horizons".into()),
            ..Default::default()
        },
    )
    .unwrap();
    let mut context = EphemerisContext::new()
        .with_mode(ProviderMode::HorizonsRemote)
        .with_tier(libephemeris_core::context::Tier::Medium)
        .with_network_policy(Some(NetworkPolicy::Sealed))
        .with_horizons_config(HorizonsConfig::default())
        .unwrap();
    if zodiac == ZodiacType::Sidereal {
        let mode = libephemeris_core::constants::SIDM_LAHIRI;
        let _ = context.set_sidereal_mode(mode, 0.0, 0.0);
        backend.raw_sidereal = Some((mode, 0.0, 0.0));
    }
    *backend.horizons_context.as_ref().unwrap().lock().unwrap() = Some(context.clone());
    (backend, context)
}

/// One existing ordinary UT/site request in degrees, without chart substitution.
fn full_request(zodiac: ZodiacType) -> HouseCalculationRequest {
    HouseCalculationRequest {
        julian_day: 2_451_545.0,
        latitude: 41.9,
        longitude: 12.5,
        division: HouseDivision::Houses(HouseSystem::Placidus),
        zodiac,
        sidereal: Some(SiderealMode::Lahiri),
        custom_ayanamsa_t0: None,
        custom_ayanamsa_ayan_t0: None,
    }
}

/// The same site/config with the existing chart-level polar fallback request.
fn ring_request(zodiac: ZodiacType) -> HouseRequest {
    HouseRequest {
        julian_day: 2_451_545.0,
        latitude: 41.9,
        longitude: 12.5,
        system: HouseSystem::Placidus,
        zodiac,
        sidereal: Some(SiderealMode::Lahiri),
        custom_ayanamsa_t0: None,
        custom_ayanamsa_ayan_t0: None,
        perspective: Perspective::ApparentGeocentric,
        observer: None,
        context: "Horizons house consumer".into(),
        polar_strategy: PolarStrategy::SubstituteSystem,
    }
}

/// Compare all supplied native words without persisting or printing vectors.
fn same_words(actual: &[f64], expected: &[f64]) {
    assert!(
        actual
            .iter()
            .map(|word| word.to_bits())
            .eq(expected.iter().map(|word| word.to_bits())),
        "native house words/layout changed"
    );
}

#[test]
fn raw_facade_preserves_the_sdk_tropical_and_extended_house_arrays() {
    use crate::backend::session::configuration::PositionConfiguration;
    use libephemeris_core::constants::FLG_RADIANS;

    let (mut backend, context) = setup(ZodiacType::Sidereal);
    let native = libephemeris_core::native::Session::from_context(context);
    let configuration = PositionConfiguration {
        flags: None,
        zodiac: None,
        perspective: None,
        sidereal: None,
        observer: None,
    };
    let day = 2_460_111.020_833_333_5;
    for system in *b"PGgZ" {
        let native_selector = char::from(system);
        for flags in [0, FLG_SIDEREAL | FLG_RADIANS] {
            let tropical = backend
                .facade_houses(day, 41.9, 12.5, system, flags, &configuration)
                .unwrap();
            let native_tropical = native
                .public_houses(day, 41.9, 12.5, native_selector, flags)
                .unwrap();
            same_words(&tropical.0, &native_tropical.0);
            same_words(&tropical.1, &native_tropical.1);

            let extended = backend
                .facade_houses_ex(day, 41.9, 12.5, system, flags, &configuration)
                .unwrap();
            let native_extended = native
                .public_houses_ex(day, 41.9, 12.5, native_selector, flags)
                .unwrap();
            same_words(&extended.0, &native_extended.0);
            same_words(&extended.1, &native_extended.1);
        }
    }
}

#[test]
fn raw_facade_uses_the_sdk_public_house_rates_and_selector_layout() {
    use crate::backend::session::configuration::PositionConfiguration;
    use libephemeris_core::constants::FLG_RADIANS;

    let (mut backend, context) = setup(ZodiacType::Sidereal);
    let native = libephemeris_core::native::Session::from_context(context);
    let configuration = PositionConfiguration {
        flags: None,
        zodiac: None,
        perspective: None,
        sidereal: None,
        observer: None,
    };
    let day = 2_460_111.020_833_333_5;
    for system in [b'P', b'E', b'G', b'g', b'Z', 0] {
        for flags in [0, FLG_SIDEREAL, FLG_RADIANS, FLG_SIDEREAL | FLG_RADIANS] {
            let actual = backend
                .facade_houses_ex2(day, 41.9, 12.5, system, flags, &configuration)
                .unwrap();
            let expected = native
                .public_houses_ex2(day, 41.9, 12.5, char::from(system), flags)
                .unwrap();
            same_words(&actual.0, &expected.0);
            same_words(&actual.1, &expected.1);
            same_words(&actual.2, &expected.2);
            same_words(&actual.3, &expected.3);
        }
    }
}

/// Compare the complete raw result, including all eight auxiliary rates.
fn same_full(
    actual: &HouseCalculation,
    cusps: &[f64],
    angles: &[f64],
    speeds: &[f64],
    angle_speeds: &[f64],
) {
    same_words(&actual.cusps, cusps);
    same_words(&actual.angles, angles);
    same_words(&actual.cusp_speeds, speeds);
    same_words(&actual.angle_speeds, angle_speeds);
}

#[test]
fn horizons_houses_ordinary_and_sector_arrays_use_native_models_without_positions() {
    for zodiac in [ZodiacType::Tropical, ZodiacType::Sidereal] {
        let (backend, context) = setup(zodiac);
        let session = libephemeris_core::native::Session::from_context(context);
        let flags = FLG_SWIEPH
            | FLG_SPEED
            | if zodiac == ZodiacType::Sidereal {
                FLG_SIDEREAL
            } else {
                0
            };
        let mut full = full_request(zodiac);
        let expected = session
            .houses_ex2(full.julian_day, flags, full.latitude, full.longitude, b'P')
            .unwrap();
        let sectors = session
            .houses_gauquelin(full.julian_day, flags, full.latitude, full.longitude)
            .unwrap();
        let mut ring = ring_request(zodiac);
        ring.perspective = Perspective::Topocentric;
        ring.observer = Some((12.5, 41.9, 0.0));
        let expected_ring = session
            .houses_ex2(
                full.julian_day,
                flags | FLG_TOPOCTR,
                full.latitude,
                full.longitude,
                b'P',
            )
            .unwrap();
        let token = backend.start_tracing();
        libephemeris_core::trace::try_record(900, "parent marker").unwrap();
        let before = backend.trace_results().unwrap();
        let actual = backend.houses_full(&full);
        full.division = HouseDivision::Gauquelin;
        let actual_sectors = backend.houses_full(&full);
        let actual_ring = backend.houses(&ring);
        let after = backend.trace_results().unwrap();
        let reset = backend.reset_tracing(token);
        assert!(reset);
        assert_eq!(
            before, after,
            "model-only houses acquired a body or changed parent tracing"
        );
        let actual = actual.expect("ordinary native house models must not require an LEB image");
        same_full(
            &actual,
            &expected.cusps,
            &expected.angles,
            &expected.cusp_speeds,
            &expected.angle_speeds,
        );
        let actual_sectors = actual_sectors.unwrap();
        same_full(
            &actual_sectors,
            &sectors.sectors,
            &sectors.angles,
            &sectors.sector_speeds,
            &sectors.angle_speeds,
        );
        let actual_ring = actual_ring.unwrap();
        same_words(&actual_ring.cusps, &expected_ring.cusps);
        same_words(&actual_ring.cusp_speeds, &expected_ring.cusp_speeds);
        same_words(
            &[
                actual_ring.ascendant,
                actual_ring.medium_coeli,
                actual_ring.vertex,
            ],
            &[
                expected_ring.angles[0],
                expected_ring.angles[1],
                expected_ring.angles[3],
            ],
        );
        assert_eq!(actual_ring.effective_system, HouseSystem::Placidus);
        assert!(actual_ring.polar_fallback.is_none());
        assert_eq!(actual_ring.source, crate::backend::EphemerisSource::Other);
        assert!(
            !actual_ring.source_is_requested,
            "house arrays do not publish an acquired physical source"
        );
    }
}

#[test]
fn horizons_houses_keep_raw_polar_error_and_existing_real_latitude_substitution() {
    let (backend, context) = setup(ZodiacType::Tropical);
    let session = libephemeris_core::native::Session::from_context(context);
    let mut full = full_request(ZodiacType::Tropical);
    full.latitude = 78.0;
    let native_error = session
        .houses_ex2(
            full.julian_day,
            FLG_SWIEPH | FLG_SPEED,
            full.latitude,
            full.longitude,
            b'P',
        )
        .unwrap_err();
    let LebError::PolarCircle {
        threshold,
        obliquity,
        ..
    } = native_error
    else {
        panic!("native house call did not return its typed polar failure");
    };
    let actual = backend.houses_full(&full).unwrap_err();
    assert!(
        matches!(actual, KerykeionError::BackendFailure(ref message) if message == "libephemeris backend: polar-circle failure on the requested house system")
    );
    let mut ring = ring_request(ZodiacType::Tropical);
    ring.latitude = full.latitude;
    let expected = session
        .houses_ex2(
            full.julian_day,
            FLG_SWIEPH | FLG_SPEED,
            full.latitude,
            full.longitude,
            b'O',
        )
        .unwrap();
    let actual = backend.houses(&ring).unwrap();
    same_words(&actual.cusps, &expected.cusps);
    same_words(
        &[actual.ascendant, actual.medium_coeli, actual.vertex],
        &[expected.angles[0], expected.angles[1], expected.angles[3]],
    );
    assert_eq!(actual.effective_system, HouseSystem::Porphyry);
    let fallback = actual.polar_fallback.unwrap();
    assert_eq!(fallback.strategy, "substitute_system");
    assert_eq!(fallback.latitude.to_bits(), full.latitude.to_bits());
    assert_eq!(fallback.used_latitude.to_bits(), full.latitude.to_bits());
    assert_eq!(fallback.requested_house_system_identifier, "P");
    assert_eq!(fallback.used_house_system_identifier, "O");
    assert!(
        fallback.threshold.map(f64::to_bits) == Some(threshold.to_bits())
            && fallback.obliquity.map(f64::to_bits) == Some(obliquity.to_bits()),
        "public fallback must retain the native polar error metadata"
    );
    assert_eq!(
        fallback.message,
        "House system 'P' is undefined inside the polar circle at latitude 78.0000° for Horizons house consumer; the house cusps were computed with 'O' (Porphyry) at the REAL latitude instead. The Ascendant, MC, Descendant, IC and Vertex are unaffected: they are intersections of the ecliptic with the horizon and the meridian, independent of any house system."
    );
    ring.polar_strategy = PolarStrategy::ClampLatitude;
    same_clamped_native_ring(&backend, &session, &ring);
}

/// The application chooses only the retry inputs; the same native Session
/// supplies every expected cusp, angle and rate at those admitted inputs.
fn same_clamped_native_ring(
    backend: &LibEphemerisBackend,
    session: &libephemeris_core::native::Session,
    request: &HouseRequest,
) {
    let flags = LibEphemerisBackend::house_flags(
        request.perspective,
        request.zodiac == ZodiacType::Sidereal,
    );
    let error = session
        .houses_ex2(
            request.julian_day,
            flags,
            request.latitude,
            request.longitude,
            request.system.code() as u8,
        )
        .unwrap_err();
    let LebError::PolarCircle {
        threshold,
        obliquity,
        ..
    } = error
    else {
        panic!("native request did not produce a typed polar failure");
    };
    let actual = backend.houses(request).unwrap();
    let fallback = actual.polar_fallback.as_ref().unwrap();
    assert_eq!(fallback.strategy, "clamp_latitude");
    assert_eq!(actual.effective_system, request.system);
    assert_eq!(
        fallback.requested_house_system_identifier,
        request.system.code().to_string()
    );
    assert_eq!(
        fallback.used_house_system_identifier,
        request.system.code().to_string()
    );
    assert!(fallback.latitude.to_bits() == request.latitude.to_bits());
    assert_eq!(fallback.affects, ["house_cusps", "angles"]);
    assert!(
        fallback.threshold.map(f64::to_bits) == Some(threshold.to_bits())
            && fallback.obliquity.map(f64::to_bits) == Some(obliquity.to_bits()),
        "clamp discarded the actual native polar metadata"
    );
    assert!(
        fallback.used_latitude.abs() < threshold.abs()
            && fallback.used_latitude.is_sign_negative() == request.latitude.is_sign_negative(),
        "clamp must retry inside the native threshold in the same hemisphere"
    );
    let expected = session
        .houses_ex2(
            request.julian_day,
            flags,
            fallback.used_latitude,
            request.longitude,
            request.system.code() as u8,
        )
        .unwrap();
    same_words(&actual.cusps, &expected.cusps);
    same_words(&actual.cusp_speeds, &expected.cusp_speeds);
    same_words(
        &[
            actual.ascendant,
            actual.medium_coeli,
            actual.vertex,
            actual.ascendant_speed,
            actual.medium_coeli_speed,
        ],
        &[
            expected.angles[ASCMC_ASC],
            expected.angles[ASCMC_MC],
            expected.angles[ASCMC_VERTEX],
            expected.angle_speeds[ASCMC_ASC],
            expected.angle_speeds[ASCMC_MC],
        ],
    );
}

#[test]
fn horizons_houses_clamp_native_models_in_both_hemispheres_and_zodiacs() {
    for zodiac in [ZodiacType::Tropical, ZodiacType::Sidereal] {
        let (backend, context) = setup(zodiac);
        let session = libephemeris_core::native::Session::from_context(context);
        for system in [HouseSystem::Placidus, HouseSystem::Koch] {
            for latitude in [78.0, -78.0] {
                let mut request = ring_request(zodiac);
                request.system = system;
                request.latitude = latitude;
                request.polar_strategy = PolarStrategy::ClampLatitude;
                same_clamped_native_ring(&backend, &session, &request);
            }
        }
    }
}

#[test]
fn horizons_houses_preserve_native_sunshine_refusal_and_configuration_errors() {
    let (backend, context) = setup(ZodiacType::Tropical);
    let session = libephemeris_core::native::Session::from_context(context);
    for system in [HouseSystem::Sunshine, HouseSystem::SunshineAlt] {
        let mut full = full_request(ZodiacType::Tropical);
        full.division = HouseDivision::Houses(system);
        let native = session
            .houses_ex2(
                full.julian_day,
                FLG_SWIEPH | FLG_SPEED,
                full.latitude,
                full.longitude,
                system.code() as u8,
            )
            .unwrap_err();
        // Sunshine needs a physical Sun position. The native provider now
        // reaches its sealed-network refusal instead of the retired wiring gate.
        assert!(matches!(native, LebError::NetworkSealed { .. }));
        let expected = map_leb_error("houses", full.julian_day, native);
        let actual = backend.houses_full(&full).unwrap_err();
        assert_eq!(format!("{actual:?}"), format!("{expected:?}"));
        let mut ring = ring_request(ZodiacType::Tropical);
        ring.system = system;
        let actual = backend.houses(&ring).unwrap_err();
        assert_eq!(format!("{actual:?}"), format!("{expected:?}"));
    }
    let mut full = full_request(ZodiacType::Tropical);
    full.longitude = 361.0;
    let native = session
        .houses_ex2(
            full.julian_day,
            FLG_SWIEPH | FLG_SPEED,
            full.latitude,
            full.longitude,
            b'P',
        )
        .unwrap_err();
    let actual = backend.houses_full(&full).unwrap_err();
    assert_eq!(
        format!("{actual:?}"),
        format!("{:?}", map_leb_error("houses", full.julian_day, native))
    );
    full.longitude = 12.5;
    full.latitude = 91.0;
    assert!(
        matches!(backend.houses_full(&full), Err(KerykeionError::InvalidConfiguration(ref message)) if message == "raw houses require finite UT/coordinates and latitude within ±90 degrees")
    );
    full.latitude = 41.9;
    full.julian_day = f64::NAN;
    assert!(matches!(
        backend.houses_full(&full),
        Err(KerykeionError::InvalidConfiguration(_))
    ));
    full.julian_day = 2_451_545.0;
    full.zodiac = ZodiacType::Sidereal;
    full.sidereal = Some(SiderealMode::User);
    assert!(
        matches!(backend.houses_full(&full), Err(KerykeionError::InvalidConfiguration(ref message)) if message == "sidereal_mode='USER' requires finite custom_ayanamsa_t0 and custom_ayanamsa_ayan_t0")
    );
}
