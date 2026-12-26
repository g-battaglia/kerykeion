//! Minimal typed inputs for stored-point aspect calculations.

use serde::Deserialize;

use crate::{
    configuration::chart_settings::CelestialPointSetting,
    foundation::{
        enums::{HouseName, ZodiacType},
        models::{ChartPoint, SubjectRef},
        points::AstrologicalPoint,
        systems::{Perspective, SiderealMode},
    },
};

/// Stored frame configuration consumed by the common aspect compatibility rule.
#[derive(Debug, Clone, Copy, Deserialize)]
pub struct AspectFrame {
    /// Tropical or sidereal longitude frame.
    pub zodiac_type: ZodiacType,
    /// Observer/reference perspective.
    pub perspective_type: Perspective,
    /// Actual optional sidereal definition.
    pub sidereal_mode: Option<SiderealMode>,
    /// USER reference epoch in Julian days.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub custom_ayanamsa_t0: Option<f64>,
    /// USER reference offset in degrees.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub custom_ayanamsa_ayan_t0: Option<f64>,
}

impl From<SubjectRef<'_>> for AspectFrame {
    fn from(subject: SubjectRef<'_>) -> Self {
        Self {
            zodiac_type: subject.zodiac_type(),
            perspective_type: subject.perspective_type(),
            sidereal_mode: subject.sidereal_mode(),
            custom_ayanamsa_t0: subject.custom_ayanamsa_t0(),
            custom_ayanamsa_ayan_t0: subject.custom_ayanamsa_ayan_t0(),
        }
    }
}

/// The stored point values used by longitudinal and declination aspects.
#[derive(Debug, Clone, Deserialize)]
pub struct AspectPointInput {
    /// Original public name; fixed-star names remain unnormalized.
    pub name: String,
    /// Absolute ecliptic longitude, degrees.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub abs_pos: f64,
    /// Optional stored ecliptic speed, degrees per day.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub speed: Option<f64>,
    /// Optional stored equatorial declination, degrees.
    #[serde(
        deserialize_with = "crate::foundation::model_validation::document::deserialize_numeric_field"
    )]
    pub declination: Option<f64>,
}

/// A canonical point/house field referenced by public celestial settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AspectPointField {
    /// Ordinary astrological point slot.
    Point(AstrologicalPoint),
    /// House cusp slot.
    House(HouseName),
}

impl AspectPointField {
    /// Public model attribute spelling, without any model/namespace lookup.
    pub fn key(self) -> String {
        match self {
            Self::Point(point) => point.key(),
            Self::House(house) => house.as_str().to_lowercase(),
        }
    }
}

pub(super) fn setting_field(name: &str) -> Option<AspectPointField> {
    // Catalog names parse directly; only a caller's own spelling is folded.
    if let Ok(point) = name.parse::<AstrologicalPoint>() {
        return Some(AspectPointField::Point(point));
    }
    let lower = name.to_lowercase();
    AstrologicalPoint::ALL_NAMES
        .iter()
        .find(|candidate| candidate.eq_ignore_ascii_case(&lower))
        .and_then(|name| name.parse().ok())
        .map(AspectPointField::Point)
        .or_else(|| {
            HouseName::ORDERED
                .iter()
                .find(|house| house.as_str().eq_ignore_ascii_case(&lower))
                .copied()
                .map(AspectPointField::House)
        })
}

/// Return distinct stored fields referenced by captured celestial settings.
/// Dynamic star settings reuse the canonical builder. Names that also denote
/// an ordinary point or cusp retain that stored-field precedence.
pub fn input_fields(
    settings: &[CelestialPointSetting],
    star_names: &[String],
) -> Vec<AspectPointField> {
    let dynamic = crate::configuration::chart_settings::build_dynamic_fixed_star_settings(
        star_names, settings,
    );
    let mut result = Vec::new();
    for setting in settings.iter().chain(&dynamic) {
        if let Some(field) = setting_field(&setting.name)
            && !matches!(field, AspectPointField::Point(point) if point.is_legacy_star_alias())
            && !result.contains(&field)
        {
            result.push(field);
        }
    }
    result
}

/// One boundary snapshot containing only values consumed by aspect kernels.
/// It is calculation input, not a partial public subject or dated model.
#[derive(Debug, Clone)]
pub struct AspectSubjectInput {
    /// Original owner label attached to resulting aspects.
    pub name: String,
    /// Original tracking order, including repeated canonical points.
    pub active_points: Vec<AstrologicalPoint>,
    /// Stored fields selected by the captured public settings.
    pub points: Vec<(AspectPointField, AspectPointInput)>,
    /// Original star order, including duplicates.
    pub fixed_stars: Vec<AspectPointInput>,
    /// Actual common reference frame.
    pub frame: AspectFrame,
}

#[derive(Clone, Copy)]
pub(super) enum PointRef<'a> {
    Stored(&'a ChartPoint),
    Input(&'a AspectPointInput),
}

impl<'a> PointRef<'a> {
    pub(super) fn name(self) -> &'a str {
        match self {
            Self::Stored(point) => &point.name,
            Self::Input(point) => &point.name,
        }
    }
    pub(super) fn abs_pos(self) -> f64 {
        match self {
            Self::Stored(point) => point.abs_pos,
            Self::Input(point) => point.abs_pos,
        }
    }
    pub(super) fn speed(self) -> Option<f64> {
        match self {
            Self::Stored(point) => point.speed,
            Self::Input(point) => point.speed,
        }
    }
    pub(super) fn declination(self) -> Option<f64> {
        match self {
            Self::Stored(point) => point.declination,
            Self::Input(point) => point.declination,
        }
    }
    pub(super) fn original(self) -> Option<&'a ChartPoint> {
        match self {
            Self::Stored(point) => Some(point),
            Self::Input(_) => None,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) enum SubjectInputRef<'a> {
    Stored(SubjectRef<'a>),
    /// A stored subject whose tracked points are replaced for one calculation.
    Tracking {
        subject: SubjectRef<'a>,
        active_points: &'a [AstrologicalPoint],
    },
    Input(&'a AspectSubjectInput),
}

impl<'a> From<SubjectRef<'a>> for SubjectInputRef<'a> {
    fn from(subject: SubjectRef<'a>) -> Self {
        Self::Stored(subject)
    }
}

impl<'a> From<&'a AspectSubjectInput> for SubjectInputRef<'a> {
    fn from(subject: &'a AspectSubjectInput) -> Self {
        Self::Input(subject)
    }
}

impl<'a> SubjectInputRef<'a> {
    pub(super) fn name(self) -> &'a str {
        match self {
            Self::Stored(subject) | Self::Tracking { subject, .. } => subject.name(),
            Self::Input(subject) => &subject.name,
        }
    }
    pub(super) fn active_points(self) -> &'a [AstrologicalPoint] {
        match self {
            Self::Stored(subject) => subject.active_points(),
            Self::Tracking { active_points, .. } => active_points,
            Self::Input(subject) => &subject.active_points,
        }
    }
    pub(super) fn frame(self) -> AspectFrame {
        match self {
            Self::Stored(subject) | Self::Tracking { subject, .. } => subject.into(),
            Self::Input(subject) => subject.frame,
        }
    }
    pub(super) fn point(self, field: AspectPointField) -> Option<PointRef<'a>> {
        match self {
            Self::Stored(subject) | Self::Tracking { subject, .. } => match field {
                AspectPointField::Point(point) => subject.point(point).map(PointRef::Stored),
                AspectPointField::House(house) => Some(PointRef::Stored(subject.house(house))),
            },
            Self::Input(subject) => subject
                .points
                .iter()
                .find(|(key, _)| *key == field)
                .map(|(_, point)| PointRef::Input(point)),
        }
    }
    pub(super) fn fixed_stars(self) -> impl DoubleEndedIterator<Item = PointRef<'a>> {
        let (stored, input) = match self {
            Self::Stored(subject) | Self::Tracking { subject, .. } => {
                (Some(subject.fixed_stars()), None)
            }
            Self::Input(subject) => (None, Some(subject.fixed_stars.as_slice())),
        };
        stored
            .into_iter()
            .flatten()
            .map(PointRef::Stored)
            .chain(input.into_iter().flatten().map(PointRef::Input))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::aspects::{self, AspectOptions, AspectRuntimeSettings};
    use crate::foundation::models::Subject;

    fn snapshot(subject: &Subject, settings: &AspectRuntimeSettings) -> AspectSubjectInput {
        let subject = SubjectInputRef::Stored(subject.into());
        let point = |point: PointRef<'_>| AspectPointInput {
            name: point.name().into(),
            abs_pos: point.abs_pos(),
            speed: point.speed(),
            declination: point.declination(),
        };
        AspectSubjectInput {
            name: subject.name().into(),
            active_points: subject.active_points().to_vec(),
            points: input_fields(
                &settings.celestial,
                &subject
                    .fixed_stars()
                    .map(|point| point.name().to_owned())
                    .collect::<Vec<_>>(),
            )
            .into_iter()
            .filter_map(|field| subject.point(field).map(|value| (field, point(value))))
            .collect(),
            fixed_stars: subject.fixed_stars().map(point).collect(),
            frame: subject.frame(),
        }
    }

    #[test]
    fn consumed_inputs_share_stored_pair_order_motion_and_declination_results() {
        let first: Subject = serde_json::from_str(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/validation/references/reference-aspects/first_subject.json"
        )))
        .unwrap();
        let mut second = first.clone();
        second.name = "Second".into();
        second.sun.as_mut().unwrap().abs_pos += 1.25;
        let mut settings = AspectRuntimeSettings::default();
        settings.celestial.reverse();
        let one = snapshot(&first, &settings);
        let two = snapshot(&second, &settings);
        let options = AspectOptions::default();
        let geometry = |one, two| Ok(aspects::difdeg2n(one, two));
        let stored = aspects::single_chart_aspects_with_settings(
            (&first).into(),
            &options,
            &settings,
            &geometry,
            None,
        )
        .unwrap();
        let input =
            aspects::single_chart_aspects_from_input(&one, &options, &settings, &geometry, None)
                .unwrap();
        assert_eq!(input.aspects, stored.aspects);
        assert_eq!(input.active_points, stored.active_points);
        assert_eq!(input.active_aspects, stored.active_aspects);
        for (first_fixed, second_fixed) in [(false, false), (true, false), (false, true)] {
            let stored = aspects::dual_chart_aspects_with_settings(
                (&first).into(),
                (&second).into(),
                &options,
                crate::analysis::aspects::FixedAspectSubjects {
                    first: first_fixed,
                    second: second_fixed,
                },
                &settings,
                &geometry,
                None,
            )
            .unwrap();
            let input = aspects::dual_chart_aspects_from_inputs(
                &one,
                &two,
                &options,
                crate::analysis::aspects::FixedAspectSubjects {
                    first: first_fixed,
                    second: second_fixed,
                },
                &settings,
                &geometry,
                None,
            )
            .unwrap();
            assert_eq!(input.aspects, stored.aspects);
            assert_eq!(input.active_points, stored.active_points);
            assert_eq!(input.active_aspects, stored.active_aspects);
        }
        assert_eq!(
            aspects::declination_aspects_from_inputs(&one, Some(&two), None, 1.0, &settings, None)
                .unwrap(),
            aspects::declination_aspects_with_settings(
                (&first).into(),
                Some((&second).into()),
                None,
                1.0,
                &settings,
                None
            )
            .unwrap(),
        );
        let mut incompatible = two;
        incompatible.frame.zodiac_type = ZodiacType::Sidereal;
        let mut stored_incompatible = second;
        stored_incompatible.zodiac_type = ZodiacType::Sidereal;
        assert_eq!(
            aspects::dual_chart_aspects_from_inputs(
                &one,
                &incompatible,
                &options,
                crate::analysis::aspects::FixedAspectSubjects {
                    first: false,
                    second: false
                },
                &settings,
                &geometry,
                None
            )
            .unwrap_err(),
            aspects::dual_chart_aspects_with_settings(
                (&first).into(),
                (&stored_incompatible).into(),
                &options,
                crate::analysis::aspects::FixedAspectSubjects {
                    first: false,
                    second: false
                },
                &settings,
                &geometry,
                None
            )
            .unwrap_err(),
        );
    }
}
