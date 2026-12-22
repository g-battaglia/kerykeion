//! Typed public polar-house retries over the selected raw house service.
//!
//! The provider owns raw astronomy, optional failure metadata and advisory names.
//! This kernel owns the retry decision and the resulting public fallback record.
use crate::{KerykeionError, Result, foundation::models::PolarHouseFallback};

/// The four raw arrays: cusps, angles, cusp rates and angle rates.
/// Longitudes retain the unit selected by the raw flags; rates are unmodified.
pub type Arrays = [Vec<f64>; 4];

/// Metadata supplied by an admitted polar-circle failure.
#[derive(Clone, Copy, Debug, Default)]
pub struct PolarMetadata {
    /// Absolute latitude threshold in geographic degrees, when supplied.
    pub threshold: Option<f64>,
    /// Obliquity used by the provider, in degrees, when supplied.
    pub obliquity: Option<f64>,
}

/// Raw numerical and documented extension services for one captured provider.
pub trait Backend {
    /// Read the four raw arrays without a chart-level polar substitution.
    fn read(
        &self,
        day: f64,
        latitude: f64,
        longitude: f64,
        system: u8,
        flags: i32,
    ) -> Result<Arrays>;
    /// Return metadata only for a failure admitted by this provider's public
    /// polar exception declaration. Other failures remain unchanged.
    fn polar_metadata(&self, error: &KerykeionError) -> Result<Option<PolarMetadata>>;
    /// Read an advisory public name. Ordinary callback errors mean no name;
    /// cancellation remains an error.
    fn house_name(&self, system: u8) -> Result<Option<String>>;
    /// Preserve an ordinary retry failure as the original failure's cause.
    /// A cancellation during retry propagates instead of the original failure.
    fn retry_failure(&self, original: KerykeionError, retry: KerykeionError) -> KerykeionError;
    /// Emit the utility's informational latitude-cap record.
    fn latitude_notice(&self, message: &str) -> Result<()>;
    /// Emit the public backend warning after a successful fallback.
    fn fallback_warning(&self, message: &str) -> Result<()>;
}

/// Already converted public inputs for one raw house call.
#[derive(Clone, Copy, Debug)]
pub struct Request<'a> {
    /// UT Julian Day.
    pub day: f64,
    /// Original geographic latitude in degrees north.
    pub latitude: f64,
    /// Geographic longitude in degrees east.
    pub longitude: f64,
    /// One-byte house identifier.
    pub system: u8,
    /// Original raw house flags.
    pub flags: i32,
    /// Optional public warning label.
    pub context: &'a str,
    /// `substitute_system` or `clamp_latitude`.
    pub strategy: &'a str,
}

/// Successful raw arrays and the optional complete public fallback record.
#[derive(Clone, Debug)]
pub struct Resolved {
    /// Unmodified raw provider arrays.
    pub arrays: Arrays,
    /// Present only when a polar retry succeeded.
    pub fallback: Option<PolarHouseFallback>,
}

/// Execute the public raw retry policy once.
///
/// Invalid strategies fail before astronomy. Unrelated provider failures are
/// returned unchanged; failed ordinary retries retain the original error with
/// the retry as its cause. Only Gauquelin's uppercase identifier forces clamping.
pub fn extended(backend: &impl Backend, request: Request<'_>) -> Result<Resolved> {
    if !matches!(request.strategy, "substitute_system" | "clamp_latitude") {
        return Err(KerykeionError::value_error(format!(
            "polar_strategy must be one of ('substitute_system', 'clamp_latitude'), got {}",
            crate::foundation::utilities::python_repr_str(request.strategy)
        )));
    }
    let original = match backend.read(
        request.day,
        request.latitude,
        request.longitude,
        request.system,
        request.flags,
    ) {
        Ok(arrays) => {
            return Ok(Resolved {
                arrays,
                fallback: None,
            });
        }
        Err(error) => error,
    };
    let Some(metadata) = backend.polar_metadata(&original)? else {
        return Err(original);
    };
    let clamped = request.latitude.clamp(
        -crate::configuration::settings::POLAR_LATITUDE_LIMIT,
        crate::configuration::settings::POLAR_LATITUDE_LIMIT,
    );
    if metadata.threshold.is_none() && clamped == request.latitude {
        return Err(original);
    }
    let strategy = if request.system == b'G' {
        "clamp_latitude"
    } else {
        request.strategy
    };
    let (used_system, used_latitude, affects) = if strategy == "substitute_system" {
        (b'O', request.latitude, vec!["house_cusps".into()])
    } else {
        let (adjusted, notice) = crate::foundation::utilities::polar_latitude_input(
            crate::foundation::utilities::DegreeInput::Float(request.latitude),
        )?;
        if let Some(message) = notice {
            backend.latitude_notice(&message)?;
        }
        let latitude = match metadata.threshold {
            Some(threshold) if adjusted.abs() > threshold.abs() => {
                (threshold.abs() - 1e-6).copysign(request.latitude)
            }
            _ => adjusted,
        };
        (
            request.system,
            latitude,
            vec!["house_cusps".into(), "angles".into()],
        )
    };
    let arrays = backend
        .read(
            request.day,
            used_latitude,
            request.longitude,
            used_system,
            request.flags,
        )
        .map_err(|retry| backend.retry_failure(original, retry))?;
    let requested_name = backend.house_name(request.system)?;
    let used_name = backend.house_name(used_system)?;
    let requested = char::from(request.system).to_string();
    let used = char::from(used_system).to_string();
    let message = fallback_message(
        &requested,
        request.latitude,
        request.context,
        strategy,
        &used,
        used_latitude,
        used_name.as_deref(),
    );
    backend.fallback_warning(&message)?;
    Ok(Resolved {
        arrays,
        fallback: Some(PolarHouseFallback {
            strategy: strategy.into(),
            requested_house_system_identifier: requested,
            requested_house_system_name: requested_name,
            used_house_system_identifier: used,
            used_house_system_name: used_name,
            latitude: request.latitude,
            used_latitude,
            threshold: metadata.threshold,
            obliquity: metadata.obliquity,
            affects,
            message,
        }),
    })
}

/// Format the public explanation for an already resolved polar-house retry.
///
/// Identifiers are the already decoded house-system characters; latitudes
/// are geographic degrees and the context/name are optional advisory labels.
/// The caller supplies the resolved strategy and successful retry latitude.
/// This performs no astronomy or retry validation and cannot fail: the house
/// policy must have resolved those choices before formatting its record or
/// warning. Native providers and documented callbacks receive the same text.
pub fn fallback_message(
    requested: &str,
    latitude: f64,
    context: &str,
    strategy: &str,
    used: &str,
    used_latitude: f64,
    used_name: Option<&str>,
) -> String {
    let where_ = if context.is_empty() {
        String::new()
    } else {
        format!(" for {context}")
    };
    if strategy == "substitute_system" {
        let name = used_name
            .filter(|name| !name.is_empty())
            .unwrap_or("Porphyry");
        format!(
            "House system {} is undefined inside the polar circle at latitude {:.4}°{}; the house cusps were computed with {} ({}) at the REAL latitude instead. The Ascendant, MC, Descendant, IC and Vertex are unaffected: they are intersections of the ecliptic with the horizon and the meridian, independent of any house system.",
            crate::foundation::utilities::python_repr_str(requested),
            latitude,
            where_,
            crate::foundation::utilities::python_repr_str(used),
            name,
        )
    } else {
        format!(
            "House system {} is undefined inside the polar circle at latitude {:.4}°{}; it has no equivalent at every latitude, so its division was computed at {:.4}°, just inside the polar limit. The cusps and the angles derived from this call are approximate; planetary positions and the persisted latitude keep the real value.",
            crate::foundation::utilities::python_repr_str(requested),
            latitude,
            where_,
            used_latitude,
        )
    }
}

/// Compute ring identities and coincident cusp groups from the same raw call.
/// The first twelve cusps form the named houses; all cusps participate in
/// coincident groups, including a Gauquelin sector ring.
///
/// Returns a clear error for incomplete arrays or invalid configured indices.
#[allow(
    clippy::type_complexity,
    reason = "The public return tuple preserves named ring identities and ordered coincidence groups."
)]
pub fn ring_geometry(
    arrays: &Arrays,
    indices: &[(crate::foundation::angles::AngleField, usize)],
    tolerance: f64,
) -> Result<(
    Vec<(
        crate::foundation::angles::AngleField,
        crate::foundation::enums::HouseName,
    )>,
    Vec<Vec<usize>>,
)> {
    let cusps: &[f64; 12] = arrays[0]
        .get(..12)
        .and_then(|values| values.try_into().ok())
        .ok_or_else(|| {
            KerykeionError::value_error("house cusp collection must contain at least twelve values")
        })?;
    let ascendant = arrays[1].first().copied().ok_or_else(|| {
        KerykeionError::value_error("house angle collection must contain at least two values")
    })?;
    let medium_coeli = arrays[1].get(1).copied().ok_or_else(|| {
        KerykeionError::value_error("house angle collection must contain at least two values")
    })?;
    let identities = crate::foundation::angles::configured_angle_house_identities(
        cusps,
        ascendant,
        medium_coeli,
        indices,
        tolerance,
    )
    .map_err(|error| {
        KerykeionError::value_error(match error {
            KerykeionError::InvalidConfiguration(message) => message,
            other => other.to_string(),
        })
    })?;
    Ok((
        identities,
        crate::foundation::angles::coincident_longitude_groups_with_tolerance(
            &arrays[0], tolerance,
        ),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    struct Service {
        calls: RefCell<Vec<(f64, u8)>>,
        admitted: bool,
        threshold: Option<f64>,
    }
    impl Backend for Service {
        fn read(&self, _: f64, latitude: f64, _: f64, system: u8, _: i32) -> Result<Arrays> {
            let mut calls = self.calls.borrow_mut();
            calls.push((latitude, system));
            if calls.len() == 1 {
                Err(KerykeionError::BackendFailure("polar".into()))
            } else {
                Ok([vec![0.; 12], vec![0., 270.], vec![0.; 12], vec![0.; 8]])
            }
        }
        fn polar_metadata(&self, _: &KerykeionError) -> Result<Option<PolarMetadata>> {
            Ok(self.admitted.then_some(PolarMetadata {
                threshold: self.threshold,
                obliquity: Some(24.5),
            }))
        }
        fn house_name(&self, _: u8) -> Result<Option<String>> {
            Ok(None)
        }
        fn retry_failure(&self, original: KerykeionError, _: KerykeionError) -> KerykeionError {
            original
        }
        fn latitude_notice(&self, _: &str) -> Result<()> {
            Ok(())
        }
        fn fallback_warning(&self, _: &str) -> Result<()> {
            Ok(())
        }
    }
    fn request(system: u8) -> Request<'static> {
        Request {
            day: 1.,
            latitude: 70.,
            longitude: 2.,
            system,
            flags: 3,
            context: "owned",
            strategy: "substitute_system",
        }
    }
    #[test]
    fn substitution_preserves_real_latitude_and_gauquelin_preserves_shape() {
        for system in *b"PG" {
            let service = Service {
                calls: RefCell::new(vec![]),
                admitted: true,
                threshold: Some(65.5),
            };
            let result = extended(&service, request(system)).unwrap();
            let fallback = result.fallback.unwrap();
            if system == b'P' {
                assert_eq!(*service.calls.borrow(), vec![(70., b'P'), (70., b'O')]);
                assert_eq!(fallback.affects, ["house_cusps"]);
            } else {
                assert_eq!(
                    *service.calls.borrow(),
                    vec![(70., b'G'), (65.5 - 1e-6, b'G')]
                );
                assert_eq!(fallback.affects, ["house_cusps", "angles"]);
            }
        }
    }
    #[test]
    fn unrelated_failure_and_invalid_strategy_never_retry() {
        let service = Service {
            calls: RefCell::new(vec![]),
            admitted: false,
            threshold: None,
        };
        assert!(extended(&service, request(b'P')).is_err());
        assert_eq!(service.calls.borrow().len(), 1);
        let mut invalid = request(b'P');
        invalid.strategy = "unknown";
        assert!(extended(&service, invalid).is_err());
        assert_eq!(service.calls.borrow().len(), 1);
    }
}
