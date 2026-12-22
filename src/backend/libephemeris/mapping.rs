//! Typed body, frame, flag, unit and error mappings at the native boundary.
//!
//! These translations preserve the producer's identifiers and failure taxonomy.
//! They perform no provider acquisition, astronomical compensation or fallback.

use libephemeris_core::api::{
    FLG_BARYCTR, FLG_HELCTR, FLG_SIDEREAL, FLG_SPEED, FLG_SWIEPH, FLG_TOPOCTR, FLG_TRUEPOS,
};
use libephemeris_core::context::ProviderMode;
use libephemeris_core::errors::Error as LebError;

use crate::backend::diagnostics::LebCalculationMode;
use crate::foundation::error::{KerykeionError, Result};
use crate::foundation::points::AstrologicalPoint;
use crate::foundation::systems::Perspective;

use crate::backend::libephemeris::LibEphemerisBackend;

impl LibEphemerisBackend {
    /// Center/frame flag bits for a perspective (planetocentric centers
    /// are refused by the caller before this runs).
    pub(super) fn center_flags(perspective: Perspective) -> i32 {
        match perspective {
            Perspective::ApparentGeocentric => 0,
            Perspective::TrueGeocentric => FLG_TRUEPOS,
            Perspective::Heliocentric => FLG_HELCTR,
            Perspective::Barycentric => FLG_BARYCTR,
            Perspective::Topocentric => FLG_TOPOCTR,
            _ => 0,
        }
    }

    /// Center/frame flag bits for a house request.
    ///
    /// Topocentric requests carry `FLG_TOPOCTR` (the observer lat/lon still
    /// select the ring, and the Sunshine Sun-declination fetch follows the
    /// request observer); true-geocentric requests carry `FLG_TRUEPOS`.
    /// Planetocentric perspectives carry no center bits: like the pinned
    /// source session — which sets no calculation flag for them — they read
    /// the geocentric ring. Heliocentric/barycentric requests likewise read
    /// the geocentric ring on this path (the producer cusp kernels take no
    /// center selection); only the position/equatorial paths serve those
    /// centers.
    pub(crate) fn house_flags(perspective: Perspective, sidereal: bool) -> i32 {
        let mut flags = FLG_SWIEPH | FLG_SPEED;
        if sidereal {
            flags |= FLG_SIDEREAL;
        }
        match perspective {
            Perspective::Topocentric => flags |= FLG_TOPOCTR,
            Perspective::TrueGeocentric => flags |= FLG_TRUEPOS,
            _ => {}
        }
        flags
    }

    /// Whether `perspective` is planetocentric and therefore needs an
    /// explicit routing center before any engine call (served through
    /// the sealed `calc_pctr` entry once the center is provided; a
    /// center-less request refuses as `UnsupportedCapability`, never a
    /// substituted geocentric value). The five other perspectives are served
    /// through [`Self::center_flags`]; an explicit
    /// `planetocentric_center` refuses on top of this, regardless of
    /// perspective.
    pub(crate) fn is_planetocentric_perspective(perspective: Perspective) -> bool {
        matches!(
            perspective,
            Perspective::Selenocentric
                | Perspective::Mercurycentric
                | Perspective::Venuscentric
                | Perspective::Marscentric
                | Perspective::Jupitercentric
                | Perspective::Saturncentric
        )
    }

    /// Refuse lunar nodes/apsides for planetocentric coordinate requests.
    ///
    /// These points are defined only for geocentric/topocentric perspectives.
    /// An explicit routing center or a planetocentric perspective refuses as
    /// `UnsupportedCapability` (the factory's warn-and-skip arm), never a
    /// geocentric substitution and never a `calc_pctr` `UnknownBody` leak.
    /// Heliocentric/barycentric legs keep their own refusal arms below.
    pub(super) fn refuse_planetocentric_lunar(
        perspective: Perspective,
        planetocentric_center: Option<crate::configuration::settings::BodyId>,
        point: AstrologicalPoint,
        operation: &str,
    ) -> Result<()> {
        if planetocentric_center.is_some() || Self::is_planetocentric_perspective(perspective) {
            return Err(KerykeionError::UnsupportedCapability {
                operation: format!("{operation} {}", point.as_str()),
                reason: "libephemeris backend: lunar nodes/apsides have no planetocentric place (geocentric-only; the pin drops these points pre-call)"
                    .to_owned(),
            });
        }
        Ok(())
    }
}

/// Context provider mode for a recorded calculation-mode request.
///
/// `leb` pins sealed LEB; `auto` routes through the producer's accepted
/// auto-routing contract (`Auto` with bound images serves the Leb leg —
/// [`plan_route`](libephemeris_core::positions::plan_route) names `[Leb]`
/// first when provisioned, and the sealed serving stack admits `Auto`
/// contexts with bound images). Explicit `skyfield` discovery uses its
/// already-registered NativeJpl context instead of this LEB constructor.
/// `horizons` maps to its producer label but is refused before serving.
pub(super) fn context_mode_for(requested: LebCalculationMode) -> ProviderMode {
    match requested {
        LebCalculationMode::Leb => ProviderMode::SealedLeb,
        LebCalculationMode::Auto => ProviderMode::Auto,
        LebCalculationMode::Skyfield => ProviderMode::NativeJpl,
        LebCalculationMode::Horizons => ProviderMode::HorizonsRemote,
    }
}

/// Borrow the original structured engine cause from setup or primary failures.
pub(crate) fn native_cause<'a>(
    error: &'a (dyn std::error::Error + 'static),
) -> Option<&'a LebError> {
    let mut current = Some(error);
    while let Some(error) = current {
        if let Some(native) = error.downcast_ref::<LebError>() {
            return Some(native);
        }
        current = error.source();
    }
    None
}

/// Map a LibEphemeris engine failure for `operation` at `julian_day`.
///
/// * Unserved bodies/channels (`LebBodyNotFound`, `UnknownBody`,
///   `InvalidBody`, `SealedChannelNotServed`, star/registry misses, and an
///   explicitly unbound non-LEB operation) are `UnsupportedCapability`
///   (the factory's explicit warn-and-skip arm);
/// * coverage misses (`LebOutOfRange`, `EphemerisRange`, SPK range) are
///   `BackendFailure` (the factory grades them through its advisory
///   coverage rule; without a channel the generic code applies);
/// * bad observer geometry is `InvalidCoordinates`, non-finite input is
///   `InvalidConfiguration`;
/// * everything else is `BackendFailure` with the typed detail.
///   Source/textual error wording stays producer-owned; only the
///   classification is contracted here.
pub(crate) fn map_leb_error<E: std::error::Error + 'static>(
    operation: &str,
    julian_day: f64,
    error: E,
) -> KerykeionError {
    let native = native_cause(&error);
    let Some(error) = native else {
        return KerykeionError::BackendFailure(format!(
            "libephemeris backend: {operation} failed (jd={julian_day}): {error}"
        ));
    };
    map_native_error(operation, julian_day, error)
}

/// Keep the entire native failure in Core diagnostics, including nested causes.
pub(super) fn map_native_error(
    operation: &str,
    julian_day: f64,
    error: &LebError,
) -> KerykeionError {
    let detail = format!("libephemeris backend: {operation} failed (jd={julian_day}): {error:?}");
    match error {
        LebError::LebBodyNotFound { .. }
        | LebError::SealedChannelNotServed { .. }
        | LebError::UnknownBody { .. }
        | LebError::InvalidBody { .. }
        | LebError::LebStarNotFound { .. }
        | LebError::SpkUnregisteredBody { .. }
        | LebError::SpkBodyNotFound { .. }
        | LebError::ConfigurationMissing {
            missing_config: "non_leb_leg_wiring",
            ..
        }
        | LebError::UnsupportedFlagCombination { .. } => KerykeionError::UnsupportedCapability {
            operation: operation.to_owned(),
            reason: detail,
        },
        LebError::InvalidObserver { .. } => KerykeionError::InvalidCoordinates(detail),
        LebError::NonFiniteArgument { .. } => KerykeionError::InvalidConfiguration(detail),
        _ => KerykeionError::BackendFailure(detail),
    }
}

/// Normalize an ecliptic longitude to `[0, 360)`.
pub(crate) fn normalize(degrees: f64) -> f64 {
    degrees.rem_euclid(360.0)
}

use crate::backend::shared::{LibApi, identifiers, transport};
pub(crate) use identifiers::{diagnostic_body, unknown_body};
use libephemeris_core::api as primary_api;

pub(crate) fn map_body(body: i32) -> Option<i32> {
    identifiers::map_body::<LibApi>(body)
}

pub(crate) fn map_sidereal_mode(mode: crate::foundation::systems::SiderealMode) -> i32 {
    identifiers::map_sidereal_mode::<LibApi>(mode)
}

pub(crate) fn sidereal_operands(
    selection: crate::backend::session::configuration::SiderealSelection,
) -> (i32, f64, f64) {
    identifiers::sidereal_operands::<LibApi>(selection)
}

pub(crate) use transport::{
    output_words as ayanamsa_with_flags, output_words as civil_time,
    output_words as horizontal_angles, output_words as julian_days,
    output_words as nodes_and_apsides, output_words as phenomena_with_flags, rise_times,
    solar_times,
};

pub(crate) fn position_flags(
    configuration: &crate::backend::session::configuration::PositionConfiguration,
) -> i32 {
    transport::position_flags::<LibApi>(configuration)
}

pub(crate) fn raw_utc_calendar(flag: i32) -> crate::Result<primary_api::Calendar> {
    transport::raw_utc_calendar(flag)
}

pub(crate) fn target(body: i32, star: Option<&str>) -> primary_api::Target {
    transport::target(body, star)
}
