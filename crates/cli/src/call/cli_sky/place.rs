//! Typed sky-place selection with explicit field precedence.
use super::{KerykeionError, ProfilePlace, ResolvedPlace, Result};

/// Resolve inline fields before the supplied, already acquired profile fields.
/// A present empty timezone remains explicit. No coordinate coercion or lookup
/// happens here; profile IO belongs to the caller's existing acquisition service.
pub(super) fn typed_location(
    profile: Option<&ProfilePlace<'_>>,
    lat: Option<f64>,
    lng: Option<f64>,
    tz: Option<&str>,
    cmd: &str,
    require_tz: bool,
) -> Result<ResolvedPlace> {
    if let (Some(lat), Some(lng)) = (lat, lng)
        && (tz.is_some() || !require_tz)
    {
        return Ok(ResolvedPlace {
            lat,
            lng,
            tz: tz.map(str::to_owned),
        });
    }
    let wanted = if require_tz {
        "--lat/--lng/--tz"
    } else {
        "--lat/--lng"
    };
    let Some(profile) = profile else {
        return Err(KerykeionError::InvalidConfiguration(format!(
            "{cmd} needs -s <profile> or {wanted}"
        )));
    };
    let lat = lat.or(profile.lat);
    let lng = lng.or(profile.lng);
    let tz = tz.or(profile.tz);
    match (lat, lng) {
        (Some(lat), Some(lng)) if tz.is_some() || !require_tz => Ok(ResolvedPlace {
            lat,
            lng,
            tz: tz.map(str::to_owned),
        }),
        _ => Err(KerykeionError::InvalidConfiguration(format!(
            "the {cmd} profile has no {} to derive a location from",
            if require_tz { "lat/lng/tz" } else { "lat/lng" }
        ))),
    }
}

/// Prefer an explicit zone, preserving present empty strings on either side.
pub(super) fn typed_zone(profile: Option<&str>, zone: Option<&str>) -> Option<String> {
    zone.or(profile).map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A public typed profile zone is already resolved, so empty text is a
    /// present value; raw CLI profile-name truth must not erase that domain.
    #[test]
    fn typed_fields_preserve_empty_zones_and_inline_values() {
        assert_eq!(typed_zone(Some(""), None).as_deref(), Some(""));
        assert_eq!(typed_zone(Some("UTC"), Some("")).as_deref(), Some(""));
        let profile = ProfilePlace {
            lat: None,
            lng: None,
            tz: Some(""),
        };
        let place = typed_location(
            Some(&profile),
            Some(f64::NAN),
            Some(f64::INFINITY),
            None,
            "cmd",
            true,
        )
        .unwrap();
        assert!(place.lat.is_nan());
        assert!(place.lng.is_infinite());
        assert_eq!(place.tz.as_deref(), Some(""));
        let inline = typed_location(None, Some(0.0), Some(-0.0), Some(""), "cmd", true).unwrap();
        assert_eq!(inline.tz.as_deref(), Some(""));
        assert!(inline.lng.is_sign_negative());
        assert_eq!(
            typed_location(None, None, None, None, "cmd", false)
                .unwrap_err()
                .to_string(),
            "cmd needs -s <profile> or --lat/--lng"
        );
    }
}
