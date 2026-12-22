//! Borrowed common chart fields of canonical dated and base subject models.
//!
//! This reference preserves the original storage and field lifetimes. It has
//! no location/civil conversion, serialization, model allocation or policy.

use super::{BaseSubject, ChartPoint, EphemerisWarning, LunarPhase, PolarHouseFallback, Subject};
use crate::foundation::enums::{HouseName, ZodiacType};
use crate::foundation::points::AstrologicalPoint;
use crate::foundation::systems::{HouseSystem, Perspective, SiderealMode};

/// A borrow of common chart geometry/configuration without assuming dated data.
///
/// Base subjects can omit every location/instant field. These accessors read
/// only declarations shared by both models and retain the original references;
/// consumers needing dated metadata must select that actual model explicitly.
#[derive(Clone, Copy, Debug)]
pub enum SubjectRef<'a> {
    /// The canonical subject with required location, instant and civil metadata.
    Dated(&'a Subject),
    /// The canonical base subject with optional location/instant metadata.
    Base(&'a BaseSubject),
}

impl<'a> From<&'a Subject> for SubjectRef<'a> {
    fn from(value: &'a Subject) -> Self {
        Self::Dated(value)
    }
}
impl<'a> From<&'a BaseSubject> for SubjectRef<'a> {
    fn from(value: &'a BaseSubject) -> Self {
        Self::Base(value)
    }
}

/// Project the same declared common field from either actual storage owner.
macro_rules! common {
    ($name:ident, $ty:ty, $doc:literal) => {
        #[doc = $doc]
        pub fn $name(self) -> $ty {
            match self {
                Self::Dated(v) => &v.$name,
                Self::Base(v) => &v.$name,
            }
        }
    };
}
/// Copy an already canonical scalar enum/optional value, with no normalization.
macro_rules! scalar {
    ($name:ident, $ty:ty, $doc:literal) => {
        #[doc = $doc]
        pub fn $name(self) -> $ty {
            match self {
                Self::Dated(v) => v.$name,
                Self::Base(v) => v.$name,
            }
        }
    };
}
impl<'a> SubjectRef<'a> {
    common!(
        name,
        &'a str,
        "Borrow the original subject name without coercion."
    );
    common!(
        active_points,
        &'a [AstrologicalPoint],
        "Borrow active point names in stored order."
    );
    common!(
        houses_names_list,
        &'a [HouseName],
        "Borrow stored house names in their original order."
    );
    common!(
        fixed_stars,
        &'a [ChartPoint],
        "Borrow the actual fixed-star point channel."
    );
    common!(
        active_midpoints,
        &'a [ChartPoint],
        "Borrow the actual selected midpoint channel."
    );
    scalar!(zodiac_type, ZodiacType, "Read the canonical zodiac enum.");
    scalar!(
        perspective_type,
        Perspective,
        "Read the canonical reference perspective."
    );
    scalar!(
        sidereal_mode,
        Option<SiderealMode>,
        "Read the optional canonical sidereal mode."
    );
    scalar!(
        custom_ayanamsa_t0,
        Option<f64>,
        "Read the optional user ayanamsa epoch in Julian Days."
    );
    scalar!(
        custom_ayanamsa_ayan_t0,
        Option<f64>,
        "Read the optional user ayanamsa offset in degrees."
    );
    scalar!(
        is_diurnal,
        Option<bool>,
        "Read the original known/unknown sect without inference."
    );

    /// Borrow one stored canonical point; an absent optional slot remains absent.
    pub fn point(self, name: AstrologicalPoint) -> Option<&'a ChartPoint> {
        match self {
            Self::Dated(v) => v.point(name),
            Self::Base(v) => v.point(name),
        }
    }
    /// Borrow house points through the existing ordered collection service.
    pub fn houses(self) -> Vec<&'a ChartPoint> {
        match self {
            Self::Dated(v) => crate::foundation::utilities::houses_list(v),
            Self::Base(v) => crate::foundation::utilities::houses_list(v),
        }
    }
    /// Select an actual dated owner when a service requires its nominal model.
    /// No base-to-dated conversion, inferred field or allocation is performed.
    pub fn dated(self) -> Option<&'a Subject> {
        match self {
            Self::Dated(v) => Some(v),
            Self::Base(_) => None,
        }
    }
}

impl<'a> From<&SubjectRef<'a>> for SubjectRef<'a> {
    /// Copy the same borrowed owner without extracting or cloning its fields.
    fn from(value: &SubjectRef<'a>) -> Self {
        *value
    }
}

/// Borrow optional text from its actual metadata storage without parsing it.
macro_rules! metadata_text {
    ($name:ident, $doc:literal) => {
        #[doc = $doc]
        pub fn $name(self) -> Option<&'a str> {
            match self {
                Self::Dated(v) => Some(&v.$name),
                Self::Base(v) => v.$name.as_deref(),
            }
        }
    };
}
/// Copy an optional stored coordinate/instant scalar without calculating one.
macro_rules! metadata_number {
    ($name:ident, $doc:literal) => {
        #[doc = $doc]
        pub fn $name(self) -> Option<f64> {
            match self {
                Self::Dated(v) => Some(v.$name),
                Self::Base(v) => v.$name,
            }
        }
    };
}
impl<'a> SubjectRef<'a> {
    metadata_text!(
        city,
        "Borrow the optional city name without inferring a place."
    );
    metadata_text!(nation, "Borrow the optional nation code unchanged.");
    metadata_text!(
        tz_str,
        "Borrow the optional timezone key without resolution."
    );
    metadata_text!(
        iso_formatted_local_datetime,
        "Borrow optional local ISO text without parsing it."
    );
    metadata_text!(
        iso_formatted_utc_datetime,
        "Borrow optional UTC ISO text without parsing it."
    );
    metadata_text!(
        day_of_week,
        "Borrow the optional supplied weekday without deriving one."
    );
    metadata_number!(
        lat,
        "Read optional latitude in degrees north without substituting zero."
    );
    metadata_number!(
        lng,
        "Read optional longitude in degrees east without substituting zero."
    );
    metadata_number!(
        julian_day,
        "Read optional UT Julian Day without inferring an instant."
    );
    scalar!(
        ayanamsa_value,
        Option<f64>,
        "Read the stored optional ayanamsa offset in degrees."
    );
    common!(
        ephemeris_warnings,
        &'a [EphemerisWarning],
        "Borrow original ephemeris warnings in order."
    );
    common!(
        polar_house_fallbacks,
        &'a [PolarHouseFallback],
        "Borrow original polar fallback records in order."
    );

    /// Borrow the actual lunar phase; an absent phase remains absent.
    pub fn lunar_phase(self) -> Option<&'a LunarPhase> {
        match self {
            Self::Dated(v) => v.lunar_phase.as_ref(),
            Self::Base(v) => v.lunar_phase.as_ref(),
        }
    }
    /// Borrow supplied Gauquelin sector cusps in degrees without a fallback.
    pub fn gauquelin_sector_cusps(self) -> Option<&'a [f64]> {
        match self {
            Self::Dated(v) => v.gauquelin_sector_cusps.as_deref(),
            Self::Base(v) => v.gauquelin_sector_cusps.as_deref(),
        }
    }
    /// Read the effective house system through the original fallback policy.
    pub fn effective_house_system(self) -> HouseSystem {
        match self {
            Self::Dated(v) => v.effective_house_system(),
            Self::Base(v) => v.effective_house_system(),
        }
    }
    /// Resolve the actual effective house-system name with its existing owner.
    pub fn effective_house_system_name(self) -> String {
        match self {
            Self::Dated(v) => v.effective_house_system_name(),
            Self::Base(v) => v.effective_house_system_name(),
        }
    }
    /// Borrow the actual matching polar fallback without deriving another one.
    pub fn main_house_fallback(self) -> Option<&'a PolarHouseFallback> {
        match self {
            Self::Dated(v) => v.main_house_fallback(),
            Self::Base(v) => v.main_house_fallback(),
        }
    }
    common!(
        first_house,
        &'a ChartPoint,
        "Borrow the required first house point from its actual owner."
    );
    common!(
        second_house,
        &'a ChartPoint,
        "Borrow the required second house point from its actual owner."
    );
    common!(
        third_house,
        &'a ChartPoint,
        "Borrow the required third house point from its actual owner."
    );
    common!(
        fourth_house,
        &'a ChartPoint,
        "Borrow the required fourth house point from its actual owner."
    );
    common!(
        fifth_house,
        &'a ChartPoint,
        "Borrow the required fifth house point from its actual owner."
    );
    common!(
        sixth_house,
        &'a ChartPoint,
        "Borrow the required sixth house point from its actual owner."
    );
    common!(
        seventh_house,
        &'a ChartPoint,
        "Borrow the required seventh house point from its actual owner."
    );
    common!(
        eighth_house,
        &'a ChartPoint,
        "Borrow the required eighth house point from its actual owner."
    );
    common!(
        ninth_house,
        &'a ChartPoint,
        "Borrow the required ninth house point from its actual owner."
    );
    common!(
        tenth_house,
        &'a ChartPoint,
        "Borrow the required tenth house point from its actual owner."
    );
    common!(
        eleventh_house,
        &'a ChartPoint,
        "Borrow the required eleventh house point from its actual owner."
    );
    common!(
        twelfth_house,
        &'a ChartPoint,
        "Borrow the required twelfth house point from its actual owner."
    );

    /// Borrow one required house by its canonical identifier, without allocation.
    pub fn house(self, name: HouseName) -> &'a ChartPoint {
        match name {
            HouseName::FirstHouse => self.first_house(),
            HouseName::SecondHouse => self.second_house(),
            HouseName::ThirdHouse => self.third_house(),
            HouseName::FourthHouse => self.fourth_house(),
            HouseName::FifthHouse => self.fifth_house(),
            HouseName::SixthHouse => self.sixth_house(),
            HouseName::SeventhHouse => self.seventh_house(),
            HouseName::EighthHouse => self.eighth_house(),
            HouseName::NinthHouse => self.ninth_house(),
            HouseName::TenthHouse => self.tenth_house(),
            HouseName::EleventhHouse => self.eleventh_house(),
            HouseName::TwelfthHouse => self.twelfth_house(),
        }
    }
}
