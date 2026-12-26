//! Public ids and flags whose native positions follow measured motion bounds.
//!
//! Searches read ids and flags from the public `ephe` constants, and some
//! accept any flags. An unchanged `calc_ut` alone therefore does not prove that
//! its answers are apparent geocentric longitudes of the expected bodies.

/// Native id of the Sun.
pub(in crate::sky) const SUN: i32 = 0;
/// Native id of the Moon.
pub(in crate::sky) const MOON: i32 = 1;
/// Selection of the ephemeris source.
const FLG_SWIEPH: i32 = 2;
/// Request for speeds along with positions.
const FLG_SPEED: i32 = 256;
/// Sidereal longitudes.
const FLG_SIDEREAL: i32 = 65_536;

/// Whether `flags` request apparent geocentric ecliptic longitudes.
pub(in crate::sky) fn is_geocentric_longitude(flags: i32) -> bool {
    flags & !(FLG_SIDEREAL | FLG_SPEED) == FLG_SWIEPH
}

/// Whether `flags` request those longitudes along with their speeds.
pub(in crate::sky) fn is_geocentric_motion(flags: i32) -> bool {
    is_geocentric_longitude(flags) && flags & FLG_SPEED != 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_measured_frame_is_accepted() {
        assert!(is_geocentric_motion(258) && is_geocentric_motion(258 | FLG_SIDEREAL));
        assert!(is_geocentric_longitude(2) && !is_geocentric_motion(2));
        // Heliocentric, barycentric, equatorial, topocentric and other sources.
        for flags in [266, 258 | 16_384, 258 | 2048, 258 | 32_768, 256, 257] {
            assert!(!is_geocentric_longitude(flags), "{flags}");
        }
    }
}
