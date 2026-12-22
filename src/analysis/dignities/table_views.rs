//! Typed dignity table views shared by native calculations and public settings.
use super::{EssentialDignity, Sect, TriplicityLords};
use crate::foundation::error::{KerykeionError, Result};
use std::collections::{HashMap, HashSet};

/// One captured set of public dignity tables. Table insertion order is irrelevant
/// to lookup; term entries and ruler lists retain their declared order.
#[derive(Debug, Default)]
pub struct DignitySettings {
    /// Point names admitted by the public dignity calculation.
    pub planets: HashSet<String>,
    /// Sign to domicile holders, with the traditional holder first.
    pub domiciles: HashMap<String, Vec<String>>,
    /// Sign to detriment holders.
    pub detriments: HashMap<String, Vec<String>>,
    /// Sign to exalted planet and its traditional degree.
    pub exaltations: HashMap<String, (Option<String>, Option<i64>)>,
    /// Sign to planet in fall, or no fall.
    pub falls: HashMap<String, Option<String>>,
    /// Element to day, night and participating lords.
    pub triplicities: HashMap<String, HashMap<String, String>>,
    /// Sign to ordered Egyptian term ruler and half-open integer degree bounds.
    pub terms: HashMap<String, Vec<(String, i64, i64)>>,
    /// Sign to ordered Chaldean decan rulers.
    pub decans: HashMap<String, Vec<String>>,
}

/// The canonical Core tables or a single boundary snapshot of public settings.
#[derive(Clone, Copy)]
pub enum DignityTables<'a> {
    /// Immutable reference data used by Core and CLI calculations.
    Canonical,
    /// Explicit public tables captured for one operation.
    Captured(&'a DignitySettings),
}

/// Borrowed dignity reading; custom ruler names retain their exact text.
#[derive(Debug, PartialEq, Eq)]
pub struct DignityReading<'a> {
    /// One-based decan, absent for non-classical points.
    pub decan_number: Option<u8>,
    /// Chaldean ruler for the decan.
    pub decan_ruler: Option<&'a str>,
    /// Egyptian ruler for the degree.
    pub term_ruler: Option<&'a str>,
    /// Highest-ranked positive dignity or the applicable debility label.
    pub dignity: Option<&'static str>,
    /// Sum of all applicable dignity and debility scores.
    pub score: Option<i8>,
}

/// Typed triplicity lookup failure, before public exception construction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TriplicityLookupError {
    /// No element entry exists.
    Element,
    /// The selected element lacks a required lord.
    Field(&'static str),
}

/// Triplicity lord names ordered by chart sect.
#[derive(Debug, PartialEq, Eq)]
pub struct TriplicityReading<'a> {
    /// Sect selecting the first lord.
    pub sect: Sect,
    /// In-sect lord.
    pub primary: &'a str,
    /// Out-of-sect lord.
    pub secondary: &'a str,
    /// Participating lord.
    pub participating: &'a str,
}

impl<'a> DignityTables<'a> {
    /// Whether the captured classical-point catalog admits this exact name.
    pub fn is_planet(self, name: &str) -> bool {
        match self {
            Self::Canonical => super::is_dignity_planet(name),
            Self::Captured(data) => data.planets.contains(name),
        }
    }

    /// First traditional ruler of a sign, or None for an absent/empty entry.
    pub fn domicile(self, sign: &str) -> Option<&'a str> {
        match self {
            Self::Canonical => super::domicile_rulers(sign).first().copied(),
            Self::Captured(data) => data.domiciles.get(sign)?.first().map(String::as_str),
        }
    }

    /// Exalted planet of a sign, or None for an absent/empty entry.
    pub fn exaltation(self, sign: &str) -> Option<&'a str> {
        match self {
            Self::Canonical => super::exaltation(sign).0,
            Self::Captured(data) => data.exaltations.get(sign)?.0.as_deref(),
        }
    }

    /// Return the requested decan ruler. Invalid decan numbers and absent/empty
    /// rows have no ruler; a nonempty row missing that slot is a shape error.
    pub fn decan_ruler(self, sign: &str, number: u8) -> Result<Option<&'a str>> {
        if !(1..=3).contains(&number) {
            return Ok(None);
        }
        let index = usize::from(number - 1);
        match self {
            Self::Canonical => Ok(super::chaldean_decans(sign).map(|row| row[index])),
            Self::Captured(data) => match data.decans.get(sign) {
                None => Ok(None),
                Some(row) if row.is_empty() => Ok(None),
                Some(row) => row
                    .get(index)
                    .map(|name| Some(name.as_str()))
                    .ok_or_else(|| {
                        KerykeionError::InvalidConfiguration(format!(
                            "Chaldean decan table for {sign:?} has no decan {number}"
                        ))
                    }),
            },
        }
    }

    /// First matching Egyptian bound after flooring the within-sign degree.
    /// Unknown/empty terms return None before checking the numeric value.
    /// Nonfinite positions are rejected; finite positions are not range-clamped.
    pub fn term(self, sign: &str, position: f64) -> Result<Option<&'a str>> {
        match self {
            Self::Canonical => {
                let terms = super::egyptian_terms(sign);
                if terms.is_empty() {
                    return Ok(None);
                }
                let degree = floor_degree(position)?;
                Ok(terms
                    .iter()
                    .find(|term| i128::from(term.start) <= degree && degree < i128::from(term.end))
                    .map(|term| term.ruler))
            }
            Self::Captured(data) => {
                let Some(terms) = data.terms.get(sign).filter(|terms| !terms.is_empty()) else {
                    return Ok(None);
                };
                let degree = floor_degree(position)?;
                Ok(terms
                    .iter()
                    .find(|(_, start, end)| {
                        i128::from(*start) <= degree && degree < i128::from(*end)
                    })
                    .map(|(name, _, _)| name.as_str()))
            }
        }
    }

    /// Select three lords in sect order from the same captured element table.
    /// Missing elements and missing lord slots remain distinct typed failures.
    pub fn triplicity(
        self,
        element: &str,
        diurnal: bool,
    ) -> std::result::Result<TriplicityReading<'a>, TriplicityLookupError> {
        let sect = if diurnal { Sect::Day } else { Sect::Night };
        match self {
            Self::Canonical => {
                let row =
                    super::triplicity_rulers(element).ok_or(TriplicityLookupError::Element)?;
                Ok(TriplicityReading {
                    sect,
                    primary: if diurnal { row.day } else { row.night },
                    secondary: if diurnal { row.night } else { row.day },
                    participating: row.participating,
                })
            }
            Self::Captured(data) => {
                let row = data
                    .triplicities
                    .get(element)
                    .ok_or(TriplicityLookupError::Element)?;
                let (first, second) = if diurnal {
                    ("day", "night")
                } else {
                    ("night", "day")
                };
                let get = |key: &'static str| {
                    row.get(key)
                        .map(String::as_str)
                        .ok_or(TriplicityLookupError::Field(key))
                };
                Ok(TriplicityReading {
                    sect,
                    primary: get(first)?,
                    secondary: get(second)?,
                    participating: get("participating")?,
                })
            }
        }
    }

    /// Kerykeion diagnostic for an absent triplicity element. Key ordering and
    /// string quoting are native and independent of hash-table iteration.
    pub fn invalid_element_message(self, element: Option<&str>) -> String {
        let mut keys = match self {
            Self::Canonical => vec!["Fire", "Earth", "Air", "Water"],
            Self::Captured(data) => data.triplicities.keys().map(String::as_str).collect(),
        };
        keys.sort_unstable();
        let expected = keys
            .into_iter()
            .map(crate::foundation::utilities::python_repr_str)
            .collect::<Vec<_>>()
            .join(", ");
        format!(
            "Invalid triplicity element: {}. Expected one of [{}].",
            element
                .map(crate::foundation::utilities::python_repr_str)
                .unwrap_or_else(|| "None".to_owned()),
            expected
        )
    }

    /// Compute the five ordered dignity fields using the canonical ranking and
    /// score rules. Non-classical points return five absent values immediately.
    pub fn calculate(
        self,
        planet: &str,
        sign: &str,
        element: &str,
        position: f64,
        diurnal: bool,
    ) -> Result<DignityReading<'a>> {
        if !self.is_planet(planet) {
            return Ok(DignityReading {
                decan_number: None,
                decan_ruler: None,
                term_ruler: None,
                dignity: None,
                score: None,
            });
        }
        let number = decan(position);
        let decan_ruler = self.decan_ruler(sign, number)?;
        let term_ruler = self.term(sign, position)?;
        let domicile = match self {
            Self::Canonical => super::domicile_rulers(sign).contains(&planet),
            Self::Captured(data) => data
                .domiciles
                .get(sign)
                .is_some_and(|row| row.iter().any(|name| name == planet)),
        };
        let detriment = match self {
            Self::Canonical => super::detriment_rulers(sign).contains(&planet),
            Self::Captured(data) => data
                .detriments
                .get(sign)
                .is_some_and(|row| row.iter().any(|name| name == planet)),
        };
        let fall = match self {
            Self::Canonical => super::fall_planet(sign),
            Self::Captured(data) => data.falls.get(sign).and_then(|value| value.as_deref()),
        };
        let triplicity = match self {
            Self::Canonical => super::triplicity_rulers(element)
                .map(|row| if diurnal { row.day } else { row.night }),
            Self::Captured(data) => data
                .triplicities
                .get(element)
                .and_then(|row| row.get(if diurnal { "day" } else { "night" }))
                .map(String::as_str),
        };
        let mut score = 0i8;
        let mut rank = 0u8;
        let mut label = "Peregrine";
        for (holds, points, dignity) in [
            (domicile, 5, "Domicile"),
            (self.exaltation(sign) == Some(planet), 4, "Exaltation"),
            (triplicity == Some(planet), 3, "Triplicity"),
            (term_ruler == Some(planet), 2, "Term"),
            (decan_ruler == Some(planet), 1, "Face"),
        ] {
            if holds {
                score += points;
                if points as u8 > rank {
                    rank = points as u8;
                    label = dignity;
                }
            }
        }
        if detriment {
            score -= 5;
        }
        if fall == Some(planet) {
            score -= 4;
        }
        if rank == 0 && score < 0 {
            label = if detriment { "Detriment" } else { "Fall" };
        }
        Ok(DignityReading {
            decan_number: Some(number),
            decan_ruler,
            term_ruler,
            dignity: Some(label),
            score: Some(score),
        })
    }
}

/// Floor finite degrees without narrowing finite input to the term's i64 range.
/// Saturation outside i128 cannot match any supported i64 term endpoint.
fn floor_degree(position: f64) -> Result<i128> {
    if !position.is_finite() {
        return Err(KerykeionError::InvalidConfiguration(
            if position.is_nan() {
                "cannot convert float NaN to integer"
            } else {
                "cannot convert float infinity to integer"
            }
            .to_owned(),
        ));
    }
    Ok(position.floor() as i128)
}

pub(super) fn chaldean(index: usize) -> [&'static str; 3] {
    let base = index * 3;
    [
        super::CHALDEAN_ORDER[base % 7],
        super::CHALDEAN_ORDER[(base + 1) % 7],
        super::CHALDEAN_ORDER[(base + 2) % 7],
    ]
}
pub(super) fn decan(position: f64) -> u8 {
    if position < 10.0 {
        1
    } else if position < 20.0 {
        2
    } else {
        3
    }
}
pub(super) fn decan_ruler(sign: &str, number: u8) -> Option<&'static str> {
    DignityTables::Canonical
        .decan_ruler(sign, number)
        .expect("canonical three-slot decans")
}
pub(super) fn term(sign: &str, position: f64) -> Result<Option<&'static str>> {
    DignityTables::Canonical.term(sign, position)
}
pub(super) fn calculate(
    planet: &str,
    sign: &str,
    element: &str,
    position: f64,
    diurnal: bool,
) -> Result<EssentialDignity> {
    let value = DignityTables::Canonical.calculate(planet, sign, element, position, diurnal)?;
    Ok(EssentialDignity {
        decan_number: value.decan_number,
        decan_ruler: value.decan_ruler,
        term_ruler: value.term_ruler,
        dignity: value.dignity,
        score: value.score,
    })
}
pub(super) fn ruler(sign: &str, exaltation: bool) -> Option<&'static str> {
    if exaltation {
        DignityTables::Canonical.exaltation(sign)
    } else {
        DignityTables::Canonical.domicile(sign)
    }
}
pub(super) fn triplicity(element: &str, diurnal: bool) -> Result<TriplicityLords> {
    let canonical = match element {
        "Fire" => "Fire",
        "Earth" => "Earth",
        "Air" => "Air",
        "Water" => "Water",
        _ => {
            return Err(KerykeionError::UnknownValue {
                setting: "triplicity element",
                value: element.to_owned(),
            });
        }
    };
    let value = DignityTables::Canonical
        .triplicity(element, diurnal)
        .expect("canonical triplicity slots");
    Ok(TriplicityLords {
        element: canonical,
        sect: value.sect,
        primary: value.primary,
        secondary: value.secondary,
        participating: value.participating,
    })
}
