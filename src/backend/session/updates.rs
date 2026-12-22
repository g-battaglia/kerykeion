//! Typed updates of raw public observer and sidereal configuration.
use crate::backend::session::ObserverCoordinate;
use crate::backend::session::configuration::SiderealSelection;

/// A coordinate rejected by the existing optional owner's public domain.
#[derive(Debug)]
pub struct CoordinateFailure {
    /// Public field name.
    pub coordinate: &'static str,
    /// Rejected degrees.
    pub value: f64,
    /// Inclusive lower degree bound.
    pub minimum: f64,
    /// Inclusive upper degree bound.
    pub maximum: f64,
    /// Original Kerykeion diagnostic.
    pub message: String,
}
/// Validate the owner's observer unless the provider handles it at the call site.
/// Coordinates are east/north degrees and altitude metres. No engine is opened.
pub fn observer(
    leb: bool,
    site: (f64, f64, f64),
    displays: [&str; 2],
) -> Result<(f64, f64, f64), CoordinateFailure> {
    if leb {
        for (coordinate, title, axis, value, display) in [
            (
                "latitude",
                "Latitude",
                ObserverCoordinate::Latitude,
                site.1,
                displays[1],
            ),
            (
                "longitude",
                "Longitude",
                ObserverCoordinate::Longitude,
                site.0,
                displays[0],
            ),
        ] {
            let (minimum, maximum) = axis.bounds(true);
            if !value.is_finite() || value < minimum || value > maximum {
                return Err(CoordinateFailure {
                    coordinate,
                    value,
                    minimum,
                    maximum,
                    message: format!(
                        "set_topo: {coordinate} {display} is out of valid range. {title} must be between {} and {} degrees.",
                        minimum as i32, maximum as i32
                    ),
                });
            }
        }
    }
    Ok(site)
}
/// Staged sidereal update, including the existing optional-owner warning.
#[derive(Debug)]
pub struct SiderealUpdate {
    /// State visible if the warning is promoted to an exception.
    pub before_warning: Option<SiderealSelection>,
    /// Accepted raw mode/reference tuple.
    pub selection: SiderealSelection,
    /// Unsupported-bit warning; absence performs no warning operation.
    pub warning: Option<String>,
}
/// Preserve raw triples for providers without a declared bit policy.
/// No ayanamsa calculation, file lookup or mode-support inference is performed.
pub fn sidereal(
    leb: bool,
    previous: Option<SiderealSelection>,
    mode: i32,
    epoch: f64,
    offset: f64,
) -> SiderealUpdate {
    if !leb {
        return SiderealUpdate {
            before_warning: None,
            selection: SiderealSelection::Raw(mode, epoch, offset),
            warning: None,
        };
    }
    let retained = if mode >= 0 { mode & 0x3f00 } else { 0 };
    let mut forwarded = if mode >= 0 { mode & !0x3f00 } else { mode };
    let ignored = if forwarded >= 0 { forwarded & !0xff } else { 0 };
    let warning=(ignored!=0).then(|| format!("SIDBIT projection flags 0x{ignored:04X} are not supported in this version and were ignored; using base ayanamsha mode {}.",forwarded&0xff));
    let before_warning = warning.as_ref().map(|_| {
        let (prior, epoch, offset) = match previous {
            Some(SiderealSelection::Raw(mode, epoch, offset)) => (mode, epoch, offset),
            _ => (0, 0.0, 0.0),
        };
        let base = if prior >= 0 { prior & !0x3f00 } else { prior };
        SiderealSelection::Raw(
            if base >= 0 { base | retained } else { base },
            epoch,
            offset,
        )
    });
    if ignored != 0 {
        forwarded &= 0xff;
    }
    let final_mode = if forwarded >= 0 {
        forwarded | retained
    } else {
        forwarded
    };
    SiderealUpdate {
        before_warning,
        selection: SiderealSelection::Raw(final_mode, epoch, offset),
        warning,
    }
}
/// Read the stored raw mode, stripping only the six supported projection bits.
/// None is the declared never-set default; named-only requests are not raw setter state.
pub fn sidereal_metadata(selection: Option<SiderealSelection>) -> Option<(i32, f64, f64)> {
    let (mode, epoch, offset) = match selection {
        None => (0, 0.0, 0.0),
        Some(SiderealSelection::Raw(mode, epoch, offset)) => (mode, epoch, offset),
        Some(SiderealSelection::Named(..)) => return None,
    };
    Some((if mode >= 0 { mode & !0x3f00 } else { mode }, epoch, offset))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn swiss_preserves_all_raw_bits_and_closed_state_is_not_part_of_admission() {
        let value = sidereal(false, None, 0x7fff, 2451545.0, 23.5);
        assert_eq!(
            value.selection,
            SiderealSelection::Raw(0x7fff, 2451545.0, 23.5)
        );
        assert!(value.warning.is_none());
        assert_eq!(
            observer(false, (400., 95., 100.), ["400.0", "95.0"]).unwrap(),
            (400., 95., 100.)
        );
    }
    #[test]
    fn optional_warning_retains_the_existing_intermediate_selection() {
        let previous = Some(SiderealSelection::Raw(1, 123., 4.));
        let value = sidereal(true, previous, 0x4101, 2451545., 23.5);
        assert_eq!(
            value.before_warning,
            Some(SiderealSelection::Raw(0x101, 123., 4.))
        );
        assert_eq!(
            value.selection,
            SiderealSelection::Raw(0x101, 2451545., 23.5)
        );
        assert_eq!(
            value.warning.as_deref(),
            Some(
                "SIDBIT projection flags 0x4000 are not supported in this version and were ignored; using base ayanamsha mode 1."
            )
        );
    }
    #[test]
    fn metadata_keeps_negative_mode_and_reference_values() {
        assert_eq!(sidereal_metadata(None), Some((0, 0., 0.)));
        assert_eq!(
            sidereal_metadata(Some(SiderealSelection::Raw(-1, 123., 4.))),
            Some((-1, 123., 4.))
        );
        assert_eq!(
            sidereal_metadata(Some(SiderealSelection::Raw(0x3101, 123., 4.))),
            Some((1, 123., 4.))
        );
    }
    #[test]
    fn optional_observer_refuses_latitude_first_with_existing_bounds() {
        let error = observer(true, (400., 95., 0.), ["400", "95"]).unwrap_err();
        assert_eq!(error.coordinate, "latitude");
        assert_eq!(
            error.message,
            "set_topo: latitude 95 is out of valid range. Latitude must be between -90 and 90 degrees."
        );
    }
}
