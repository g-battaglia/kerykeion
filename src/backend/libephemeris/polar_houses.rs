//! Application polar policy over one captured native house context.
//!
//! The SDK supplies raw arrays and its actual polar threshold/obliquity. Core
//! alone chooses the retry latitude/system and constructs the fallback record.

use super::{HouseError, HouseSpeedRing, LibEphemerisBackend};
use crate::backend::houses::polar;
use crate::backend::{HouseRequest, PolarStrategy};
use crate::foundation::error::{KerykeionError, Result};
use crate::foundation::models::PolarHouseFallback;
use crate::foundation::systems::HouseSystem;
use libephemeris_core::context::EphemerisContext;
use std::cell::Cell;

/// House geometry and provenance after applying the requested polar policy.
pub(super) struct Resolved {
    /// Effective system, including any substitution with Porphyry.
    pub system: HouseSystem,
    /// Retry details, absent when the original calculation succeeded.
    pub fallback: Option<PolarHouseFallback>,
    /// Cusps and angles in degrees, with speeds in degrees per day.
    pub native: HouseSpeedRing,
}

/// Bind all reads for one house request to the same SDK context.
struct Provider<'a> {
    /// Selected native backend.
    backend: &'a LibEphemerisBackend,
    /// Configured ephemeris for both the original calculation and any retry.
    context: &'a EphemerisContext,
    /// Optional topocentric observer passed unchanged to the SDK.
    observer: Option<(f64, f64, f64)>,
    /// Whether the caller reads the daily rates of the ring.
    rates: super::HouseRates,
    /// Threshold and obliquity from the preceding failure, consumed before retry.
    polar: Cell<Option<polar::PolarMetadata>>,
}

/// Gauquelin is a 36-sector division, not a selectable 12-house system.
fn division_name(system: u8) -> Result<&'static str> {
    if system == b'G' {
        return Ok(LibEphemerisBackend::house_name(u32::from(system)));
    }
    Ok(HouseSystem::from_code(char::from(system))?.name())
}

impl polar::Backend for Provider<'_> {
    /// Read native geometry and retain only a typed polar failure for retry.
    fn read(
        &self,
        day: f64,
        latitude: f64,
        longitude: f64,
        system: u8,
        flags: i32,
    ) -> Result<polar::Arrays> {
        self.polar.set(None);
        match self.backend.houses_ex2(
            self.context,
            super::RawHouseGeometry {
                julian_day: day,
                latitude,
                longitude,
                letter: char::from(system),
                flags,
                topo_observer: self.observer,
                rates: self.rates,
            },
        ) {
            Ok((cusps, angles, rates, angle_rates)) => {
                Ok([cusps, angles.to_vec(), rates, angle_rates.to_vec()])
            }
            Err(HouseError::PolarCircle {
                threshold,
                obliquity,
            }) => {
                self.polar.set(Some(polar::PolarMetadata {
                    threshold: Some(threshold),
                    obliquity: Some(obliquity),
                }));
                Err(KerykeionError::BackendFailure(format!(
                    "libephemeris backend: {} houses are undefined inside the polar circle at latitude {:.4}°",
                    division_name(system)?,
                    latitude,
                )))
            }
            Err(HouseError::Other(error)) => Err(error),
        }
    }

    /// Consume the previous failure's metadata at most once.
    fn polar_metadata(&self, _: &KerykeionError) -> Result<Option<polar::PolarMetadata>> {
        Ok(self.polar.take())
    }

    /// Resolve the division label used by the fallback record.
    fn house_name(&self, system: u8) -> Result<Option<String>> {
        Ok(Some(division_name(system)?.to_owned()))
    }

    /// Surface the native retry failure rather than a host callback exception.
    fn retry_failure(&self, _: KerykeionError, retry: KerykeionError) -> KerykeionError {
        retry
    }

    /// Leave reporting of a changed latitude to the consuming frontend.
    fn latitude_notice(&self, _: &str) -> Result<()> {
        Ok(())
    }

    /// Avoid duplicating the warning delivered in the structured fallback.
    fn fallback_warning(&self, _: &str) -> Result<()> {
        Ok(())
    }
}

/// Read at the actual latitude first. Only the SDK's typed polar error
/// authorizes the common policy to retry the requested division.
pub(super) fn read_with_policy(
    backend: &LibEphemerisBackend,
    context: &EphemerisContext,
    observer: Option<(f64, f64, f64)>,
    rates: super::HouseRates,
    request: polar::Request<'_>,
) -> Result<polar::Resolved> {
    let provider = Provider {
        backend,
        context,
        observer,
        rates,
        polar: Cell::new(None),
    };
    polar::extended(&provider, request)
}

/// Resolve a twelve-house request and require eight native angles and speeds.
pub(super) fn resolve(
    backend: &LibEphemerisBackend,
    context: &EphemerisContext,
    request: &HouseRequest,
    flags: i32,
    observer: Option<(f64, f64, f64)>,
) -> Result<Resolved> {
    let resolved = read_with_policy(
        backend,
        context,
        observer,
        super::HouseRates::Read,
        polar::Request {
            day: request.julian_day,
            latitude: request.latitude,
            longitude: request.longitude,
            system: request.system.code() as u8,
            flags,
            context: &request.context,
            strategy: match request.polar_strategy {
                PolarStrategy::SubstituteSystem => "substitute_system",
                PolarStrategy::ClampLatitude => "clamp_latitude",
            },
        },
    )?;
    let system = if resolved
        .fallback
        .as_ref()
        .is_some_and(|fallback| fallback.strategy == "substitute_system")
    {
        HouseSystem::Porphyry
    } else {
        request.system
    };
    let [cusps, angles, rates, angle_rates] = resolved.arrays;
    let angles = angles.try_into().map_err(|values: Vec<f64>| {
        KerykeionError::InternalError(format!(
            "libephemeris backend: expected 8 angles, got {}",
            values.len()
        ))
    })?;
    let angle_rates = angle_rates.try_into().map_err(|values: Vec<f64>| {
        KerykeionError::InternalError(format!(
            "libephemeris backend: expected 8 angle speeds, got {}",
            values.len()
        ))
    })?;
    Ok(Resolved {
        system,
        fallback: resolved.fallback,
        native: (cusps, angles, rates, angle_rates),
    })
}
