//! Typed admission for optional catalog, eclipse-maximum and duration services.

/// Public optional services provided only by an explicitly selected LEB owner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channel {
    /// Pure catalog lookup, independent of an open image.
    Saros,
    /// Existing global/local maximum refinement.
    Maximum,
    /// Existing central-contact duration in minutes.
    Duration,
}
impl Channel {
    /// Public callable spelling used for a missing-channel diagnostic.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Saros => "get_saros_number",
            Self::Maximum => "sol_eclipse_max_time",
            Self::Duration => "calc_solar_eclipse_duration",
        }
    }
}

/// Refuse an unavailable channel without opening or substituting an engine.
pub fn require_leb(engine: &str, channel: Channel) -> Result<(), String> {
    if engine == "leb" {
        Ok(())
    } else {
        Err(format!(
            "module 'swisseph' has no attribute '{}'",
            channel.name()
        ))
    }
}

/// Normalize the declared catalog kind using the same solar/lunar vocabulary.
pub fn saros_kind(value: &str) -> Result<&'static str, String> {
    match value.to_lowercase().as_str() {
        "solar" => Ok("solar"),
        "lunar" => Ok("lunar"),
        _ => Err(saros_kind_error(
            &crate::foundation::utilities::python_repr_str(value),
        )),
    }
}

/// Format the public rejection using the boundary's representation of the value.
pub fn saros_kind_error(value_repr: &str) -> String {
    format!("eclipse_type must be 'solar' or 'lunar', got {value_repr}")
}

/// Check that both observer operands are supplied together, before scalar conversion.
///
/// # Errors
/// Reports an incomplete site if only one coordinate is present.
pub fn validate_maximum_observer_pair(latitude: bool, longitude: bool) -> Result<(), String> {
    if latitude == longitude {
        Ok(())
    } else {
        Err("geopos: Both lat and lon must be provided, or neither for a global maximum".into())
    }
}

/// Admit the declared optional north/east observer pair for one maximum read.
/// The existing native service owns coordinate, date and search-range validity.
pub fn maximum_observer(
    latitude: Option<f64>,
    longitude: Option<f64>,
    altitude: f64,
) -> Result<Option<(f64, f64, f64)>, String> {
    validate_maximum_observer_pair(latitude.is_some(), longitude.is_some())?;
    Ok(longitude
        .zip(latitude)
        .map(|(lon, lat)| (lon, lat, altitude)))
}

/// Retain only native ephemeris-selection bits for the existing duration call.
/// ONE_TRY and chart/frame bits do not steer this optional contact composition.
pub const fn duration_flags(flags: i32) -> i32 {
    flags & 7
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn optional_capability_is_explicit_and_preserves_leb() {
        for channel in [Channel::Saros, Channel::Maximum, Channel::Duration] {
            assert!(require_leb("leb", channel).is_ok());
            for engine in ["swisseph", "analytical"] {
                assert_eq!(
                    require_leb(engine, channel).unwrap_err(),
                    format!("module 'swisseph' has no attribute '{}'", channel.name()),
                );
            }
        }
    }
    /// An incomplete site must not silently request a global maximum.
    #[test]
    fn maximum_site_keeps_longitude_first_and_requires_a_pair() {
        assert_eq!(maximum_observer(None, None, 3.0).unwrap(), None);
        assert_eq!(
            maximum_observer(Some(41.9), Some(12.5), 100.0).unwrap(),
            Some((12.5, 41.9, 100.0))
        );
        assert_eq!(
            maximum_observer(Some(41.9), None, 0.0).unwrap_err(),
            "geopos: Both lat and lon must be provided, or neither for a global maximum"
        );
        assert!(maximum_observer(None, Some(12.5), 0.0).is_err());
    }
    #[test]
    fn duration_mask_uses_only_the_existing_source_bits() {
        for (flags, expected) in [
            (0, 0),
            (1, 1),
            (2, 2),
            (4, 4),
            (7, 7),
            (32770, 2),
            (65538, 2),
            (-1, 7),
        ] {
            assert_eq!(duration_flags(flags), expected);
        }
    }
}
