//! Typed admission for public house rings over the existing house backend.
use crate::backend::session::configuration::{
    RequestFrame, RequestOptions, SessionConfiguration, admit_request_frame,
    resolve_request_options,
};
use crate::backend::{HouseRequest, HouseRing, HouseService, PolarStrategy};
use crate::foundation::error::{KerykeionError, Result};
use crate::foundation::systems::HouseSystem;

/// House model and fallback selected for one observer and frame.
#[derive(Clone, Copy, Debug)]
pub struct HouseOptions<'a> {
    /// House system to request from the backend.
    pub system: HouseSystem,
    /// Coordinates used to calculate the house ring, north/east degrees.
    pub location: (f64, f64),
    /// Output frame and optional observer for topocentric positions.
    pub frame: RequestOptions,
    /// Label used in the diagnostic when a polar fallback is selected.
    pub context: &'a str,
    /// Whether to change the house system or clamp the observer's latitude.
    pub polar_strategy: PolarStrategy,
}

/// Build one UT house request from the selected options.
///
/// # Errors
/// Refuses non-finite times or location coordinates, incomplete custom
/// sidereal settings and invalid topocentric observers.
pub fn request(julian_day: f64, options: HouseOptions<'_>) -> Result<HouseRequest> {
    let (latitude, longitude) = options.location;
    if !julian_day.is_finite() || !latitude.is_finite() || !longitude.is_finite() {
        return Err(KerykeionError::InvalidConfiguration(
            "julian_day, latitude and longitude must be finite numbers".into(),
        ));
    }
    let RequestFrame {
        zodiac,
        perspective,
        sidereal,
        observer,
    } = admit_request_frame(options.frame)?;
    Ok(HouseRequest {
        julian_day,
        latitude,
        longitude,
        system: options.system,
        zodiac,
        sidereal,
        custom_ayanamsa_t0: options.frame.epoch,
        custom_ayanamsa_ayan_t0: options.frame.offset,
        perspective,
        observer,
        context: options.context.into(),
        polar_strategy: options.polar_strategy,
    })
}

/// House-ring operands before textual system and polar-strategy admission.
#[derive(Clone, Copy, Debug)]
pub struct HouseRingArguments<'a> {
    /// Observer latitude north and longitude east in degrees.
    pub location: (f64, f64),
    /// Supplied house system spelling or identifier.
    pub system: &'a str,
    /// Operation context included in polar fallback diagnostics.
    pub context: &'a str,
    /// Supplied polar strategy spelling.
    pub strategy: &'a str,
}

/// Resolve the public convenience frame and polar policy once at entry.
/// The active session and observer are already owned typed snapshots; neither
/// backend configuration nor another native calculation is read here.
pub fn configured_request(
    day: f64,
    arguments: HouseRingArguments<'_>,
    options: &SessionConfiguration,
    active: Option<&SessionConfiguration>,
    observer: Option<(f64, f64, f64)>,
) -> Result<HouseRequest> {
    let HouseRingArguments {
        location,
        system,
        context,
        strategy,
    } = arguments;
    if !matches!(strategy, "substitute_system" | "clamp_latitude") {
        return Err(KerykeionError::value_error(format!(
            "polar_strategy must be one of ('substitute_system', 'clamp_latitude'), got {}",
            crate::foundation::utilities::python_repr_str(strategy)
        )));
    }
    let frame = resolve_request_options(options, active, observer)?;
    request(
        day,
        HouseOptions {
            system: HouseSystem::parse(system)?,
            location,
            frame,
            context,
            polar_strategy: if strategy == "substitute_system" {
                PolarStrategy::SubstituteSystem
            } else {
                PolarStrategy::ClampLatitude
            },
        },
    )
}

/// Read exactly one house ring from the selected backend's existing typed
/// house and polar-fallback implementation. No alternate engine is acquired.
pub fn read(backend: &(impl HouseService + ?Sized), request: &HouseRequest) -> Result<HouseRing> {
    backend.houses(request)
}

/// Preserve the existing plain-house solar selector for Sunshine I/i.
/// Other systems ignore the optional experimental flag. Unsupported bits
/// select its established explicit zero-solar-declination service.
pub fn plain_flags(system: u8, flags: i32) -> Option<i32> {
    if !matches!(system, b'I' | b'i') {
        Some(0)
    } else if flags < 0 || flags & !7 != 0 {
        None
    } else {
        Some(flags & 7)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::foundation::enums::ZodiacType;
    use crate::foundation::systems::SiderealMode;
    #[test]
    fn house_request_keeps_defaults_and_configured_error_precedence() {
        let request = request(
            2451545.,
            HouseOptions {
                system: HouseSystem::Placidus,
                location: (41.9, 12.5),
                frame: RequestOptions::default(),
                context: "owned",
                polar_strategy: PolarStrategy::SubstituteSystem,
            },
        )
        .unwrap();
        assert_eq!(request.system, HouseSystem::Placidus);
        assert_eq!(request.polar_strategy, PolarStrategy::SubstituteSystem);
        assert_eq!(request.context, "owned");
        assert!(
            configured_request(
                2451545.,
                HouseRingArguments {
                    location: (41.9, 12.5),
                    system: "P",
                    context: "",
                    strategy: "owned"
                },
                &SessionConfiguration::default(),
                None,
                None
            )
            .is_err()
        );
        let options = SessionConfiguration {
            zodiac_type: Some("Sidereal".into()),
            sidereal_mode: Some("LAHIRI".into()),
            ..SessionConfiguration::default()
        };
        let resolved = configured_request(
            2451545.,
            HouseRingArguments {
                location: (41.9, 12.5),
                system: "P",
                context: "",
                strategy: "substitute_system",
            },
            &SessionConfiguration::default(),
            Some(&options),
            None,
        )
        .unwrap();
        assert_eq!(resolved.sidereal, Some(SiderealMode::Lahiri));
        assert_eq!(resolved.zodiac, ZodiacType::Sidereal);
    }
}

/// Polar-house calculation strategies and diagnostics.
pub mod polar;
