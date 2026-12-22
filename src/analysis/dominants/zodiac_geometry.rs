//! Typed zodiac geometry, with no host object protocol.
use super::{Sign, Subject, ZodiacPosition, ZodiacType};
use crate::foundation::error::{KerykeionError, Result};
pub(super) fn zodiac_breakdown(degree: f64) -> Result<ZodiacPosition> {
    if !degree.is_finite() {
        return Err(KerykeionError::InvalidConfiguration(
            "cannot convert float NaN to integer".into(),
        ));
    }
    let degree = degree.rem_euclid(360.0);
    let degree = if degree == 0.0 || degree == 360.0 {
        0.0
    } else {
        degree
    };
    let sign_num = (degree / 30.0) as u8;
    let sign = Sign::ORDERED[usize::from(sign_num)];
    Ok(ZodiacPosition {
        sign,
        sign_num,
        position: degree % 30.0,
        element: sign.element(),
        quality: sign.quality(),
    })
}
pub(super) fn part_of_fortune_degree<M>(subject: &Subject<M>) -> Option<f64> {
    if let Some(point) = &subject.pars_fortunae {
        return Some(point.abs_pos);
    }
    let (asc, sun, moon) = (
        subject.ascendant.as_ref()?,
        subject.sun.as_ref()?,
        subject.moon.as_ref()?,
    );
    let degree = if crate::foundation::utilities::resolve_sect_is_diurnal(subject.is_diurnal) {
        asc.abs_pos + moon.abs_pos - sun.abs_pos
    } else {
        asc.abs_pos + sun.abs_pos - moon.abs_pos
    }
    .rem_euclid(360.0);
    Some(if degree == 0.0 { 0.0 } else { degree })
}

/// Project a tropical degree into the requested zodiac and wrap one turn.
/// Sidereal projection subtracts the supplied degree offset; the inherited
/// missing-offset policy is zero, not another ephemeris lookup or an accuracy
/// guarantee. Normalize signed zero for the existing public presentation.
pub(super) fn zodiac_degree(degree: f64, zodiac: ZodiacType, ayanamsa: Option<f64>) -> f64 {
    let value = (if zodiac == ZodiacType::Sidereal {
        degree - ayanamsa.unwrap_or(0.0)
    } else {
        degree
    })
    .rem_euclid(360.0);
    if value == 0.0 { 0.0 } else { value }
}
pub(super) fn to_subject_zodiac(degree: f64, subject: &Subject) -> f64 {
    zodiac_degree(degree, subject.zodiac_type, subject.ayanamsa_value)
}
