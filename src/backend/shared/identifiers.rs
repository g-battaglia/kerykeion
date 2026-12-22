//! Identifier mapping from the public body and zodiac settings to each installed SDK.
use crate::backend::session::configuration::SiderealSelection;
use crate::configuration::settings::{BodyId, STANDARD_PLANETS_ORDERED};
use crate::foundation::error::KerykeionError;
use crate::foundation::points::AstrologicalPoint;
use crate::foundation::systems::SiderealMode;

/// Label a body in diagnostics using the standard-planet table.
/// Other native identifiers use the existing Sun label for this purpose.
pub(crate) fn diagnostic_body(body: BodyId) -> AstrologicalPoint {
    STANDARD_PLANETS_ORDERED
        .iter()
        .find(|(_, id)| *id == body.raw())
        .map(|(point, _)| *point)
        .unwrap_or(AstrologicalPoint::Sun)
}

/// Report an unmapped identifier before acquiring the selected engine.
pub(crate) fn unknown_body(point: AstrologicalPoint, julian_day: f64, id: i32) -> KerykeionError {
    KerykeionError::UnsupportedCapability {
        operation: format!("{} position", point.as_str()),
        reason: format!("Unknown body number {id} (jd={julian_day})"),
    }
}

#[cfg(feature = "libephemeris")]
use super::LibApi;

pub(crate) trait IdentifierLayout {
    const BODIES: [i32; 23];
    const HYPOTHETICAL_BODIES: [i32; 8];
    const WHITE_MOON: i32;
    const ASTEROID_OFFSET: i32;
    const SIDEREAL_IDS: [i32; SiderealMode::ALL.len()];
}

macro_rules! bind_identifiers {
    ($engine:ty, $module:path) => {
        impl IdentifierLayout for $engine {
            const BODIES: [i32; 23] = {
                use $module as api;
                [
                    api::SUN,
                    api::MOON,
                    api::MERCURY,
                    api::VENUS,
                    api::MARS,
                    api::JUPITER,
                    api::SATURN,
                    api::URANUS,
                    api::NEPTUNE,
                    api::PLUTO,
                    api::MEAN_NODE,
                    api::TRUE_NODE,
                    api::MEAN_APOG,
                    api::OSCU_APOG,
                    api::EARTH,
                    api::CHIRON,
                    api::PHOLUS,
                    api::CERES,
                    api::PALLAS,
                    api::JUNO,
                    api::VESTA,
                    api::INTP_APOG,
                    api::INTP_PERG,
                ]
            };
            const HYPOTHETICAL_BODIES: [i32; 8] = {
                use $module as api;
                [
                    api::CUPIDO,
                    api::HADES,
                    api::ZEUS,
                    api::KRONOS,
                    api::APOLLON,
                    api::ADMETOS,
                    api::VULKANUS,
                    api::POSEIDON,
                ]
            };
            const WHITE_MOON: i32 = {
                use $module as api;
                api::WHITE_MOON
            };
            const ASTEROID_OFFSET: i32 = {
                use $module as api;
                api::AST_OFFSET
            };
            const SIDEREAL_IDS: [i32; SiderealMode::ALL.len()] = {
                use $module as api;
                let mut ids = [0; SiderealMode::ALL.len()];
                ids[SiderealMode::FaganBradley as usize] = api::SIDM_FAGAN_BRADLEY;
                ids[SiderealMode::Lahiri as usize] = api::SIDM_LAHIRI;
                ids[SiderealMode::Deluce as usize] = api::SIDM_DELUCE;
                ids[SiderealMode::Raman as usize] = api::SIDM_RAMAN;
                ids[SiderealMode::Ushashashi as usize] = api::SIDM_USHASHASHI;
                ids[SiderealMode::Krishnamurti as usize] = api::SIDM_KRISHNAMURTI;
                ids[SiderealMode::DjwhalKhul as usize] = api::SIDM_DJWHAL_KHUL;
                ids[SiderealMode::Yukteshwar as usize] = api::SIDM_YUKTESHWAR;
                ids[SiderealMode::JnBhasin as usize] = api::SIDM_JN_BHASIN;
                ids[SiderealMode::BabylKugler1 as usize] = api::SIDM_BABYL_KUGLER1;
                ids[SiderealMode::BabylKugler2 as usize] = api::SIDM_BABYL_KUGLER2;
                ids[SiderealMode::BabylKugler3 as usize] = api::SIDM_BABYL_KUGLER3;
                ids[SiderealMode::BabylHuber as usize] = api::SIDM_BABYL_HUBER;
                ids[SiderealMode::BabylEtpsc as usize] = api::SIDM_BABYL_ETPSC;
                ids[SiderealMode::Aldebaran15Tau as usize] = api::SIDM_ALDEBARAN_15TAU;
                ids[SiderealMode::Hipparchos as usize] = api::SIDM_HIPPARCHOS;
                ids[SiderealMode::Sassanian as usize] = api::SIDM_SASSANIAN;
                ids[SiderealMode::J2000 as usize] = api::SIDM_J2000;
                ids[SiderealMode::J1900 as usize] = api::SIDM_J1900;
                ids[SiderealMode::B1950 as usize] = api::SIDM_B1950;
                ids[SiderealMode::Aryabhata as usize] = api::SIDM_ARYABHATA;
                ids[SiderealMode::Aryabhata522 as usize] = api::SIDM_ARYABHATA_522;
                ids[SiderealMode::AryabhataMsun as usize] = api::SIDM_ARYABHATA_MSUN;
                ids[SiderealMode::Galcent0Sag as usize] = api::SIDM_GALCENT_0SAG;
                ids[SiderealMode::GalcentCochrane as usize] = api::SIDM_GALCENT_COCHRANE;
                ids[SiderealMode::GalcentMulaWilhelm as usize] = api::SIDM_GALCENT_MULA_WILHELM;
                ids[SiderealMode::GalcentRgilbrand as usize] = api::SIDM_GALCENT_RGILBRAND;
                ids[SiderealMode::GalequFiorenza as usize] = api::SIDM_GALEQU_FIORENZA;
                ids[SiderealMode::GalequIau1958 as usize] = api::SIDM_GALEQU_IAU1958;
                ids[SiderealMode::GalequMula as usize] = api::SIDM_GALEQU_MULA;
                ids[SiderealMode::GalequTrue as usize] = api::SIDM_GALEQU_TRUE;
                ids[SiderealMode::GalalignMardyks as usize] = api::SIDM_GALALIGN_MARDYKS;
                ids[SiderealMode::KrishnamurtiVp291 as usize] = api::SIDM_KRISHNAMURTI_VP291;
                ids[SiderealMode::Lahiri1940 as usize] = api::SIDM_LAHIRI_1940;
                ids[SiderealMode::LahiriIcrc as usize] = api::SIDM_LAHIRI_ICRC;
                ids[SiderealMode::LahiriVp285 as usize] = api::SIDM_LAHIRI_VP285;
                ids[SiderealMode::Suryasiddhanta as usize] = api::SIDM_SURYASIDDHANTA;
                ids[SiderealMode::SuryasiddhantaMsun as usize] = api::SIDM_SURYASIDDHANTA_MSUN;
                ids[SiderealMode::SsCitra as usize] = api::SIDM_SS_CITRA;
                ids[SiderealMode::SsRevati as usize] = api::SIDM_SS_REVATI;
                ids[SiderealMode::TrueCitra as usize] = api::SIDM_TRUE_CITRA;
                ids[SiderealMode::TrueMula as usize] = api::SIDM_TRUE_MULA;
                ids[SiderealMode::TruePushya as usize] = api::SIDM_TRUE_PUSHYA;
                ids[SiderealMode::TrueRevati as usize] = api::SIDM_TRUE_REVATI;
                ids[SiderealMode::TrueSheoran as usize] = api::SIDM_TRUE_SHEORAN;
                ids[SiderealMode::BabylBritton as usize] = api::SIDM_BABYL_BRITTON;
                ids[SiderealMode::ValensMoon as usize] = api::SIDM_VALENS_MOON;
                ids[SiderealMode::User as usize] = api::SIDM_USER;
                ids
            };
        }
    };
}

#[cfg(feature = "libephemeris")]
bind_identifiers!(LibApi, libephemeris_core::api);

pub(crate) fn map_body<Engine: IdentifierLayout>(id: i32) -> Option<i32> {
    Some(match id {
        0..=22 => Engine::BODIES[id as usize],
        40..=47 => Engine::HYPOTHETICAL_BODIES[(id - 40) as usize],
        56 => Engine::WHITE_MOON,
        number if number >= 10_000 => Engine::ASTEROID_OFFSET + (number - 10_000),
        _ => return None,
    })
}

pub(crate) fn map_sidereal_mode<Engine: IdentifierLayout>(mode: SiderealMode) -> i32 {
    Engine::SIDEREAL_IDS[mode as usize]
}

/// Convert a named or explicit sidereal setting to the native setter's operands.
pub(crate) fn sidereal_operands<Engine: IdentifierLayout>(
    selection: SiderealSelection,
) -> (i32, f64, f64) {
    match selection {
        SiderealSelection::Raw(code, epoch, offset) => (code, epoch, offset),
        SiderealSelection::Named(mode, epoch, offset) => (
            map_sidereal_mode::<Engine>(mode),
            epoch.unwrap_or(0.0),
            offset.unwrap_or(0.0),
        ),
    }
}
