//! Typed canonical-model invariants shared by bindings and document consumers.
//!
//! Field admission belongs to the canonical model or checked document reader.
//! These rules compare admitted strings, optional values and degree cutoffs;
//! they never read host objects or perform astronomical calculations.

/// Schema-directed admission for canonical JSON model documents.
pub mod document;

/// Legacy defaults and coincident-cusp invariants over typed values.
pub mod inputs;

use crate::sky::void_of_course::VocAspect;

/// The fields consumed by one after-model invariant, borrowed for this call.
#[derive(Debug, Clone, Copy)]
pub enum ModelFields<'a> {
    /// Zodiac and USER reference parameters; epochs are Julian days, angles degrees.
    Ayanamsa {
        /// Canonical `"Tropical"` or `"Sidereal"` chart-frame spelling.
        zodiac_type: &'a str,
        /// Named sidereal model; a sidereal chart must supply one.
        sidereal_mode: Option<&'a str>,
        /// Optional USER reference epoch in Julian days, paired with its offset.
        custom_ayanamsa_t0: Option<f64>,
        /// Optional USER reference offset in degrees, paired with its epoch.
        custom_ayanamsa_ayan_t0: Option<f64>,
    },
    /// Supplied composite provenance, with canonical public literal spellings.
    CompositeFrame {
        /// `"Midpoint"` or `"Davison"`; Davison forbids midpoint house provenance.
        composite_chart_type: &'a str,
        /// Optional requested midpoint-house anchor, paired with `house_frame`.
        house_anchor: Option<&'a str>,
        /// Optional resulting cusp-frame classification, paired with `house_anchor`.
        house_frame: Option<&'a str>,
    },
    /// Half-widths of the three solar visibility bands, in degrees.
    SolarThresholds {
        /// Inner cazimi limit in degrees; must be below the combust limit.
        cazimi_deg: f64,
        /// Combust limit in degrees; strictly between cazimi and under-beams limits.
        combust_deg: f64,
        /// Outer under-beams limit in degrees; must exceed the combust limit.
        under_beams_deg: f64,
    },
    /// A named Ptolemaic aspect and its supplied exact angle, in degrees.
    VoidAspect {
        /// Canonical void-of-course aspect whose exact angle is required.
        aspect: VocAspect,
        /// Supplied angle in degrees, compared exactly with the aspect's angle.
        aspect_degrees: f64,
    },
    /// Whether an optional event time exists and carries a timezone.
    AwareSunTime {
        /// Whether the optional sunrise, sunset or transit time is supplied.
        present: bool,
        /// Whether the supplied event time carries timezone information.
        aware: bool,
    },
}

/// An invariant refusal with only the typed operands needed by its diagnostic.
#[derive(Debug, Clone, PartialEq)]
pub enum ModelViolation {
    /// A sidereal chart omitted its required sidereal model.
    MissingSiderealMode,
    /// A USER model omitted one or both custom reference parameters.
    MissingUserParameters,
    /// Exactly one custom reference parameter was supplied outside the USER check.
    UserParameterPair,
    /// A Davison chart supplied house provenance reserved for midpoint composites.
    DavisonFrame {
        /// Unexpected midpoint-house anchor, retaining its admitted spelling.
        anchor: Option<String>,
        /// Unexpected cusp-frame classification, retaining its admitted spelling.
        frame: Option<String>,
    },
    /// Only one member of the optional midpoint house-provenance pair was supplied.
    CompositeFramePair {
        /// Supplied anchor, or `None` when only the frame was provided.
        anchor: Option<String>,
        /// Supplied frame, or `None` when only the anchor was provided.
        frame: Option<String>,
    },
    /// Solar bands fail the strict ordering cazimi < combust < under beams.
    SolarThresholdOrder {
        /// Supplied inner cazimi limit in degrees.
        cazimi: f64,
        /// Supplied intermediate combust limit in degrees.
        combust: f64,
        /// Supplied outer under-beams limit in degrees.
        under_beams: f64,
    },
    /// The supplied angle differs from this aspect's exact angle in degrees.
    VoidAspectDegrees(VocAspect),
    /// An event time was supplied without timezone information.
    NaiveSunTime,
}

impl std::fmt::Display for ModelViolation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let optional = |value: &Option<String>| {
            value.as_deref().map_or_else(
                || "None".into(),
                crate::foundation::utilities::python_repr_str,
            )
        };
        match self {
            Self::MissingSiderealMode => f.write_str("sidereal_mode is required when zodiac_type='Sidereal'."),
            Self::MissingUserParameters => f.write_str("custom_ayanamsa_t0 and custom_ayanamsa_ayan_t0 are both required when sidereal_mode is 'USER'."),
            Self::UserParameterPair => f.write_str("custom_ayanamsa_t0 and custom_ayanamsa_ayan_t0 must be both set or both None."),
            Self::DavisonFrame { anchor, frame } => write!(f,
                "A Davison composite has no house frame to record: it is cast as an ordinary chart. Got house_anchor={}, house_frame={}.", optional(anchor), optional(frame)),
            Self::CompositeFramePair { anchor, frame } => write!(f,
                "A midpoint composite records both its house anchor and what became of it, or neither — an a86 payload carries neither and still validates. Got house_anchor={}, house_frame={}.", optional(anchor), optional(frame)),
            Self::SolarThresholdOrder { cazimi, combust, under_beams } => write!(f,
                "Solar-phase thresholds must widen outwards: cazimi_deg ({}) < combust_deg ({}) < under_beams_deg ({}).",
                crate::reports::report::python_float(*cazimi), crate::reports::report::python_float(*combust), crate::reports::report::python_float(*under_beams)),
            Self::VoidAspectDegrees(aspect) => write!(f, "aspect_degrees must be {} for '{}'.", aspect.degrees() as i32, aspect.name()),
            Self::NaiveSunTime => f.write_str("sun times must be timezone-aware datetimes"),
        }
    }
}
impl std::error::Error for ModelViolation {}

/// Validate one admitted canonical-model invariant without changing its fields.
///
/// Missing sidereal modes never default here. Composite provenance is optional
/// only as a pair, and Davison has neither. Solar thresholds must strictly widen;
/// positivity remains the scalar field owner's separate responsibility.
///
/// # Errors
/// Returns the first Kerykeion invariant refusal. No clock, backend, mutation or
/// secondary model admission occurs.
pub fn validate_model(fields: ModelFields<'_>) -> Result<(), ModelViolation> {
    match fields {
        ModelFields::Ayanamsa {
            zodiac_type,
            sidereal_mode,
            custom_ayanamsa_t0,
            custom_ayanamsa_ayan_t0,
        } => {
            if zodiac_type == "Sidereal" && sidereal_mode.is_none() {
                return Err(ModelViolation::MissingSiderealMode);
            }
            if sidereal_mode == Some("USER")
                && (custom_ayanamsa_t0.is_none() || custom_ayanamsa_ayan_t0.is_none())
            {
                return Err(ModelViolation::MissingUserParameters);
            }
            if custom_ayanamsa_t0.is_none() != custom_ayanamsa_ayan_t0.is_none() {
                return Err(ModelViolation::UserParameterPair);
            }
        }
        ModelFields::CompositeFrame {
            composite_chart_type,
            house_anchor,
            house_frame,
        } => {
            let values = || {
                (
                    house_anchor.map(str::to_owned),
                    house_frame.map(str::to_owned),
                )
            };
            if composite_chart_type == "Davison"
                && (house_anchor.is_some() || house_frame.is_some())
            {
                let (anchor, frame) = values();
                return Err(ModelViolation::DavisonFrame { anchor, frame });
            }
            if composite_chart_type != "Davison" && house_anchor.is_none() != house_frame.is_none()
            {
                let (anchor, frame) = values();
                return Err(ModelViolation::CompositeFramePair { anchor, frame });
            }
        }
        ModelFields::SolarThresholds {
            cazimi_deg,
            combust_deg,
            under_beams_deg,
        } => {
            if !(cazimi_deg < combust_deg && combust_deg < under_beams_deg) {
                return Err(ModelViolation::SolarThresholdOrder {
                    cazimi: cazimi_deg,
                    combust: combust_deg,
                    under_beams: under_beams_deg,
                });
            }
        }
        ModelFields::VoidAspect {
            aspect,
            aspect_degrees,
        } => {
            if aspect_degrees != aspect.degrees() {
                return Err(ModelViolation::VoidAspectDegrees(aspect));
            }
        }
        ModelFields::AwareSunTime {
            present: true,
            aware: false,
        } => return Err(ModelViolation::NaiveSunTime),
        ModelFields::AwareSunTime { .. } => {}
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sidereal_presence_precedes_user_pair_admission() {
        assert_eq!(
            validate_model(ModelFields::Ayanamsa {
                zodiac_type: "Sidereal",
                sidereal_mode: None,
                custom_ayanamsa_t0: Some(1.0),
                custom_ayanamsa_ayan_t0: None,
            }),
            Err(ModelViolation::MissingSiderealMode)
        );
        assert_eq!(
            validate_model(ModelFields::Ayanamsa {
                zodiac_type: "Tropical",
                sidereal_mode: None,
                custom_ayanamsa_t0: Some(1.0),
                custom_ayanamsa_ayan_t0: None,
            }),
            Err(ModelViolation::UserParameterPair)
        );
    }

    #[test]
    fn composite_legacy_pair_and_davison_refusal_remain_distinct() {
        let midpoint = |anchor, frame| {
            validate_model(ModelFields::CompositeFrame {
                composite_chart_type: "Midpoint",
                house_anchor: anchor,
                house_frame: frame,
            })
        };
        assert!(midpoint(None, None).is_ok());
        assert!(midpoint(Some("auto"), Some("anchored")).is_ok());
        for (anchor, frame, rendered) in [
            (Some("auto"), None, "house_anchor='auto', house_frame=None."),
            (
                None,
                Some("anchored"),
                "house_anchor=None, house_frame='anchored'.",
            ),
        ] {
            let error = midpoint(anchor, frame).unwrap_err();
            assert_eq!(
                error.to_string(),
                format!(
                    "A midpoint composite records both its house anchor and what became of it, or neither — an a86 payload carries neither and still validates. Got {rendered}"
                )
            );
            assert_eq!(
                error,
                ModelViolation::CompositeFramePair {
                    anchor: anchor.map(str::to_owned),
                    frame: frame.map(str::to_owned),
                }
            );
        }
        assert_eq!(
            validate_model(ModelFields::CompositeFrame {
                composite_chart_type: "Davison",
                house_anchor: Some("auto"),
                house_frame: None,
            })
            .unwrap_err()
            .to_string(),
            "A Davison composite has no house frame to record: it is cast as an ordinary chart. Got house_anchor='auto', house_frame=None."
        );
    }

    #[test]
    fn solar_order_checks_no_additional_positivity_policy() {
        assert!(
            validate_model(ModelFields::SolarThresholds {
                cazimi_deg: -3.0,
                combust_deg: -2.0,
                under_beams_deg: -1.0,
            })
            .is_ok()
        );
        assert!(
            validate_model(ModelFields::SolarThresholds {
                cazimi_deg: 1.0,
                combust_deg: 1.0,
                under_beams_deg: 2.0,
            })
            .is_err()
        );
    }
}
