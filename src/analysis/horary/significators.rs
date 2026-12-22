//! Typed significators, considerations and ordered mutual receptions.
use super::{
    HoraryConsideration, HoraryConsiderationKey as Key, HoraryConsiderationStatus as Status,
    HoraryIndicators, HorarySignificator,
};
use super::{HoraryInput, HoraryPointRef};
use crate::analysis::receptions::{MutualReception, MutualReceptions, ReceptionType};
use crate::foundation::error::{KerykeionError, Result};
use crate::foundation::models::Subject;
use std::collections::HashMap;

/// Public horary tables captured once before a calculation.
#[derive(Debug, Clone)]
pub struct HorarySettings {
    /// Strict lower Ascendant threshold, in in-sign degrees.
    pub early_asc_degree: f64,
    /// Inclusive upper Ascendant threshold, in in-sign degrees.
    pub late_asc_degree: f64,
    /// Ordered field names used by the one-based significator lookup.
    pub cusp_fields: Vec<String>,
    /// Public house-label metadata lookup.
    pub house_numbers: HashMap<String, i64>,
    /// Ordered public fields used to collect reception participants.
    pub classical_fields: Vec<String>,
    /// Public perspective labels admitted as terrestrial.
    pub terrestrial_perspectives: Vec<String>,
}
impl Default for HorarySettings {
    fn default() -> Self {
        Self {
            early_asc_degree: super::EARLY_ASC_DEGREE,
            late_asc_degree: super::LATE_ASC_DEGREE,
            cusp_fields: crate::analysis::dominants::HOUSE_CUSP_FIELDS
                .iter()
                .map(|name| (*name).into())
                .collect(),
            house_numbers: crate::foundation::enums::HouseName::ORDERED
                .into_iter()
                .map(|house| (house.as_str().into(), i64::from(house.number())))
                .collect(),
            terrestrial_perspectives: ["Apparent Geocentric", "True Geocentric", "Topocentric"]
                .into_iter()
                .map(String::from)
                .collect(),
            classical_fields: crate::analysis::receptions::CLASSICAL_PLANET_FIELDS
                .iter()
                .map(|name| (*name).into())
                .collect(),
        }
    }
}

impl HorarySettings {
    /// Public point fields needed to admit one horary input, without unrelated
    /// time, location, provenance or astronomical model metadata.
    pub fn input_fields(&self) -> Vec<String> {
        let mut fields = vec!["ascendant".to_owned(), "first_house".to_owned()];
        fields.extend(
            crate::analysis::receptions::CLASSICAL_PLANET_FIELDS
                .iter()
                .map(|v| (*v).to_owned()),
        );
        fields.extend(self.classical_fields.iter().cloned());
        fields.extend(self.cusp_fields.first().cloned());
        fields.extend(self.cusp_fields.get(6).cloned());
        let mut seen = std::collections::HashSet::new();
        fields.retain(|field| seen.insert(field.clone()));
        fields
    }
}
fn house_number(point: Option<HoraryPointRef<'_>>, settings: &HorarySettings) -> Option<i64> {
    point
        .and_then(|point| point.house)
        .and_then(|house| settings.house_numbers.get(house.as_str()).copied())
}
fn significator<S: HoraryInput + ?Sized>(
    subject: &S,
    house: u8,
    settings: &HorarySettings,
) -> HorarySignificator {
    let cusp = house
        .checked_sub(1)
        .and_then(|index| settings.cusp_fields.get(usize::from(index)))
        .and_then(|field| subject.point(field));
    let ruler =
        cusp.and_then(|cusp| crate::analysis::dignities::get_domicile_ruler(cusp.sign.code()));
    let point = ruler.and_then(|name| subject.point(&name.to_lowercase()));
    HorarySignificator {
        house: i64::from(house),
        sign: cusp.map(|point| point.sign),
        ruler: ruler.map(String::from),
        ruler_sign: point.map(|point| point.sign),
        ruler_house: point.and_then(|point| point.house),
        ruler_house_number: house_number(point, settings),
        ruler_retrograde: point.and_then(|point| point.retrograde),
        essential_dignity: point.and_then(|point| point.essential_dignity.map(str::to_owned)),
    }
}
fn require_frame<S: HoraryInput + ?Sized>(
    subject: &S,
    allowed: &[String],
    prefix: &str,
    suffix: &str,
) -> Result<()> {
    if crate::subjects::chart_data::is_terrestrial_perspective(subject.perspective_type(), allowed)
    {
        return Ok(());
    }
    Err(KerykeionError::InvalidConfiguration(format!(
        "{prefix}{}{suffix}",
        crate::foundation::utilities::python_repr_str(
            subject.perspective_type().unwrap_or("Apparent Geocentric")
        )
    )))
}
pub(crate) fn horary(subject: &Subject, moon_void: Option<bool>) -> Result<HoraryIndicators> {
    horary_with_settings(subject, moon_void, &HorarySettings::default())
}
pub(super) fn horary_with_settings<S: HoraryInput + ?Sized>(
    subject: &S,
    moon_void: Option<bool>,
    settings: &HorarySettings,
) -> Result<HoraryIndicators> {
    require_frame(
        subject,
        &settings.terrestrial_perspectives,
        "Horary indicators are a terrestrial technique: house cusps, angles and rulership placements are read as seen from Earth, but this chart's perspective (",
        ") measures its longitudes from another origin. Cast the question chart geocentrically (or topocentrically).",
    )?;
    if settings.cusp_fields.len() < 7 {
        return Err(KerykeionError::InvalidConfiguration(
            "horary cusp fields must include houses one and seven".into(),
        ));
    }
    let degree = subject
        .point("ascendant")
        .or_else(|| subject.point("first_house"))
        .and_then(|point| point.position);
    let mut considerations = Vec::new();
    if let Some(degree) = degree {
        let (key, status) = if degree < settings.early_asc_degree {
            (Key::AscEarlyDegree, Status::Caution)
        } else if degree >= settings.late_asc_degree {
            (Key::AscLateDegree, Status::Caution)
        } else {
            (Key::AscJudgeable, Status::Favorable)
        };
        considerations.push(HoraryConsideration { key, status });
    }
    if let Some(flag) = moon_void {
        considerations.push(HoraryConsideration {
            key: if flag {
                Key::MoonVoid
            } else {
                Key::MoonNotVoid
            },
            status: if flag {
                Status::Caution
            } else {
                Status::Favorable
            },
        });
    }
    match house_number(subject.point("saturn"), settings) {
        Some(1) => considerations.push(HoraryConsideration {
            key: Key::SaturnInFirst,
            status: Status::Caution,
        }),
        Some(7) => considerations.push(HoraryConsideration {
            key: Key::SaturnInSeventh,
            status: Status::Caution,
        }),
        _ => (),
    }
    let querent = significator(subject, 1, settings);
    let quesited = significator(subject, 7, settings);
    let mutual_receptions = receptions_with_settings(
        subject,
        &settings.classical_fields,
        &settings.terrestrial_perspectives,
    )?
    .receptions;
    Ok(HoraryIndicators {
        querent,
        quesited,
        ascendant_degree: degree,
        considerations,
        mutual_receptions,
    })
}
pub(crate) fn receptions(subject: &Subject) -> Result<MutualReceptions> {
    let settings = HorarySettings::default();
    receptions_with_settings(
        subject,
        &settings.classical_fields,
        &settings.terrestrial_perspectives,
    )
}
pub(crate) fn receptions_with_settings<S: HoraryInput + ?Sized>(
    subject: &S,
    fields: &[String],
    allowed: &[String],
) -> Result<MutualReceptions> {
    require_frame(
        subject,
        allowed,
        "Mutual receptions are a terrestrial dignity technique: sign placements are read as seen from Earth, but this chart's perspective (",
        ") measures its longitudes from another origin. Cast the chart geocentrically (or topocentrically).",
    )?;
    let planets = fields
        .iter()
        .filter_map(|field| subject.point(field))
        .collect::<Vec<_>>();
    let mut receptions = Vec::new();
    for (index, first) in planets.iter().enumerate() {
        for second in planets.iter().skip(index + 1) {
            for (kind, ruler) in [
                (
                    ReceptionType::Domicile,
                    crate::analysis::dignities::get_domicile_ruler
                        as fn(&str) -> Option<&'static str>,
                ),
                (
                    ReceptionType::Exaltation,
                    crate::analysis::dignities::get_exaltation_ruler
                        as fn(&str) -> Option<&'static str>,
                ),
            ] {
                if ruler(first.sign.code()) == Some(second.name)
                    && ruler(second.sign.code()) == Some(first.name)
                {
                    receptions.push(MutualReception {
                        first_planet: first.name.to_owned(),
                        second_planet: second.name.to_owned(),
                        reception_type: kind,
                    });
                }
            }
        }
    }
    Ok(MutualReceptions { receptions })
}
