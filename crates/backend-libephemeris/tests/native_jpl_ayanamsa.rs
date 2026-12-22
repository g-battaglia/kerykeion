//! NativeJpl ayanamsa transport through the configured Session public owner.
//!
//! Expected values are obtained from the same engine/configuration in RAM;
//! this is not a Source astronomical comparison or scientific certification.

use std::path::PathBuf;

use kerykeion_backend_libephemeris::{LebDiscoveryEnv, LebDiscoveryOptions, LibEphemerisBackend};
use kerykeion_core::backend::SiderealModeWithParams;
use kerykeion_core::foundation::error::KerykeionError;
use kerykeion_core::foundation::systems::SiderealMode;
use libephemeris_core::constants::{
    FLG_NONUT, SIDBIT_ECL_DATE, SIDBIT_USER_UT, SIDM_LAHIRI, SIDM_USER,
};
use libephemeris_core::context::{EphemerisContext, NetworkPolicy, ProviderMode, Tier};
use libephemeris_core::native::Session;

/// Bind the same admitted medium SPK independently on the two native owners.
/// No global environment mutation, source oracle, download or fallback is used.
fn native_pair() -> (LibEphemerisBackend, EphemerisContext) {
    let directory =
        PathBuf::from(std::env::var_os("HOME").expect("HOME is set")).join(".libephemeris");
    let path = directory.join("de440.bsp");
    assert_eq!(std::fs::metadata(&path).unwrap().len(), 119_799_808);
    let backend = LibEphemerisBackend::with_discovered_setup_in(
        LebDiscoveryOptions {
            directory: Some(directory),
            tier: Some("medium".into()),
            ..Default::default()
        },
        &LebDiscoveryEnv {
            mode: Some("skyfield".into()),
            ..Default::default()
        },
    )
    .expect("NativeJpl must bind its admitted local SPK");
    let mut context = EphemerisContext::new()
        .with_mode(ProviderMode::NativeJpl)
        .with_tier(Tier::Medium)
        .with_network_policy(Some(NetworkPolicy::Auto));
    let key = context.spk_registry_mut().register_file(&path).unwrap();
    libephemeris_core::spk::register_all_naif_targets(context.spk_registry_mut(), &key).unwrap();
    (backend, context)
}

/// A stored raw mode must override this deliberately different named request.
fn named_mode() -> SiderealModeWithParams {
    SiderealModeWithParams {
        mode: SiderealMode::FaganBradley,
        custom_t0: None,
        custom_ayan_t0: None,
    }
}

#[test]
fn native_jpl_ayanamsa_transports_preserve_session_clocks_and_raw_modes() {
    let (mut backend, context) = native_pair();
    let day = 2_451_545.0;
    for (raw_mode, epoch, offset) in [
        (SIDM_LAHIRI, 0.0, 0.0),
        (SIDM_USER | SIDBIT_USER_UT | SIDBIT_ECL_DATE, day, 24.0),
    ] {
        backend.set_sid_mode(raw_mode, epoch, offset);
        let mut configured = context.clone();
        let _ = configured.set_sidereal_mode(raw_mode, epoch, offset);
        let session = Session::from_context(configured);
        for flags in [0, FLG_NONUT, 2 | FLG_NONUT, 258] {
            for is_ut in [false, true] {
                let expected = session.public_ayanamsha(day, flags, is_ut, true).unwrap();
                let actual = if is_ut {
                    backend.ayanamsa_ex_ut(day, named_mode(), flags)
                } else {
                    backend.ayanamsa_ex_tt(day, named_mode(), flags)
                }
                .expect("NativeJpl extended ayanamsa must not enter the sealed LEB stack");
                assert_eq!(actual.0, expected.returned_flags);
                assert!(
                    actual.1.to_bits() == expected.value.to_bits(),
                    "extended offset changed the selected Session clock or mode"
                );
            }
        }
        let expected = session.public_ayanamsha(day, 0, false, false).unwrap();
        let actual = backend
            .retained_mean_tt(day)
            .expect("NativeJpl plain TT ayanamsa must use its configured Session");
        assert!(
            actual.to_bits() == expected.value.to_bits(),
            "plain TT offset changed the selected Session observation clock"
        );
        // The current public mean-UT facade uses extended NONUT, then takes
        // only its value; preserve that existing transport rather than adding
        // a different plain-UT method or changing its flags.
        let expected = session
            .public_ayanamsha(day, FLG_NONUT, true, true)
            .unwrap();
        let actual = backend
            .ayanamsa_ex_ut(day, named_mode(), FLG_NONUT)
            .unwrap();
        assert!(
            actual.1.to_bits() == expected.value.to_bits(),
            "mean UT transport changed the existing NONUT entry"
        );
    }
}

#[test]
fn native_jpl_ayanamsa_keeps_admission_owned_errors_and_closed_refusal() {
    let (mut backend, mut context) = native_pair();
    let day = 2_451_545.0;
    backend.set_sid_mode(SIDM_LAHIRI, 0.0, 0.0);
    for is_ut in [false, true] {
        let invalid_day = if is_ut {
            backend.ayanamsa_ex_ut(f64::NAN, named_mode(), 0)
        } else {
            backend.ayanamsa_ex_tt(f64::NAN, named_mode(), 0)
        };
        assert!(matches!(
            invalid_day,
            Err(KerykeionError::InvalidConfiguration(_))
        ));
        let invalid_flags = if is_ut {
            backend.ayanamsa_ex_ut(day, named_mode(), 512)
        } else {
            backend.ayanamsa_ex_tt(day, named_mode(), 512)
        };
        assert!(matches!(
            invalid_flags,
            Err(KerykeionError::UnsupportedCapability { .. })
        ));
    }
    let incomplete = SiderealModeWithParams {
        mode: SiderealMode::User,
        custom_t0: Some(day),
        custom_ayan_t0: None,
    };
    assert!(matches!(
        backend.ayanamsa_ex_ut(day, incomplete, 0),
        Err(KerykeionError::InvalidConfiguration(_))
    ));
    // Invalid stored USER_UT epochs remain actual native failures, even
    // though the separately supplied neutral request is complete and valid.
    let raw_mode = SIDM_USER | SIDBIT_USER_UT;
    backend.set_sid_mode(raw_mode, f64::NAN, 24.0);
    let _ = context.set_sidereal_mode(raw_mode, f64::NAN, 24.0);
    let session = Session::from_context(context);
    for is_ut in [false, true] {
        assert!(session.public_ayanamsha(day, 0, is_ut, true).is_err());
        let actual = if is_ut {
            backend.ayanamsa_ex_ut(day, named_mode(), 0)
        } else {
            backend.ayanamsa_ex_tt(day, named_mode(), 0)
        };
        assert!(
            actual.is_err(),
            "invalid stored USER_UT epoch was substituted"
        );
    }
    backend.close();
    assert!(backend.ayanamsa_ex_ut(day, named_mode(), 0).is_err());
    assert!(backend.ayanamsa_ex_tt(day, named_mode(), 0).is_err());
    assert!(backend.retained_mean_tt(day).is_err());
}

#[test]
fn native_jpl_ayanamsa_named_request_uses_public_owner_without_raw_setter() {
    let (backend, mut context) = native_pair();
    let day = 2_451_545.0;
    let _ = context.set_sidereal_mode(SIDM_LAHIRI, 0.0, 0.0);
    let session = Session::from_context(context);
    let request = SiderealModeWithParams {
        mode: SiderealMode::Lahiri,
        custom_t0: None,
        custom_ayan_t0: None,
    };
    for flags in [0, FLG_NONUT] {
        for is_ut in [false, true] {
            let expected = session.public_ayanamsha(day, flags, is_ut, true).unwrap();
            let actual = if is_ut {
                backend.ayanamsa_ex_ut(day, request, flags)
            } else {
                backend.ayanamsa_ex_tt(day, request, flags)
            }
            .expect("a named NativeJpl mode must use the public Session entry");
            assert_eq!(actual.0, expected.returned_flags);
            assert!(
                actual.1.to_bits() == expected.value.to_bits(),
                "the unset raw mode selected a different clock/offset owner"
            );
        }
    }
}

#[test]
fn native_jpl_typed_ayanamsa_preserves_public_anchor_owner_without_raw_setter() {
    use kerykeion_core::backend::SiderealService;

    let (mut backend, context) = native_pair();
    let day = 2_451_545.0;
    for (mode, code) in [
        (
            SiderealMode::TrueCitra,
            libephemeris_core::constants::SIDM_TRUE_CITRA,
        ),
        (SiderealMode::Lahiri, SIDM_LAHIRI),
    ] {
        let mut configured = context.clone();
        let _ = configured.set_sidereal_mode(code, 0.0, 0.0);
        let expected = Session::from_context(configured)
            .public_ayanamsha(day, 0, true, true)
            .expect("the configured NativeJpl Session must serve its actual anchor");
        let request = SiderealModeWithParams {
            mode,
            custom_t0: None,
            custom_ayan_t0: None,
        };
        let actual = backend
            .ayanamsa(day, request)
            .expect("typed NativeJpl ayanamsa must retain its public anchor owner");
        assert!(
            actual.to_bits() == expected.value.to_bits(),
            "typed ayanamsa changed the public Session clock or anchor"
        );
    }
    backend.close();
    let request = SiderealModeWithParams {
        mode: SiderealMode::TrueCitra,
        custom_t0: None,
        custom_ayan_t0: None,
    };
    assert!(
        backend.ayanamsa(day, request).is_err(),
        "the typed read reopened a closed NativeJpl owner"
    );
}
