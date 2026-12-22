//! Chart geometry validation and sidereal request parameters.
use crate::backend::SiderealModeWithParams;
use crate::configuration::settings::{
    DEFAULT_HOUSE_SYSTEM, DEFAULT_NAKSHATRA_AYANAMSA, DEFAULT_PERSPECTIVE, DEFAULT_ZODIAC_TYPE,
};
use crate::foundation::enums::ZodiacType;
use crate::foundation::error::{KerykeionError, Result};
use crate::foundation::systems::{HouseSystem, Perspective, SiderealMode};

/// Normalize a public birth zodiac name with the canonical application error.
/// Accepted names and casing are owned by the shared zodiac parser; invalid
/// names keep the public accepted-values diagnostic, without consulting Python.
pub fn birth_zodiac_name(value: &str) -> Result<ZodiacType> {
    crate::foundation::utilities::normalize_zodiac_type(value).map_err(|_| {
        KerykeionError::InvalidConfiguration(format!("'{value}' is not a valid zodiac type. Accepted values are: Tropical, Sidereal (case-insensitive, 'tropic' also accepted as legacy)."))
    })
}

/// Format a refused geometry name in the public order of the supported values.
///
/// The caller supplies the name of the geometry declaration that refused the
/// input. An unknown declaration returns a configuration error.
pub fn birth_name_error(literal: &str, value: &str) -> KerykeionError {
    let (kind, available, choices) = match literal {
        "SiderealMode" | "NakshatraAyanamsa" => {
            let kind = if literal == "SiderealMode" {
                "sidereal mode"
            } else {
                "nakshatra ayanamsa"
            };
            (
                kind,
                "modes",
                quoted_names(SiderealMode::ALL.map(SiderealMode::as_str)),
            )
        }
        "HousesSystemIdentifier" => (
            "house system",
            "systems",
            quoted_names(HouseSystem::ALL.map(HouseSystem::as_str)),
        ),
        "PerspectiveType" => (
            "chart perspective",
            "perspectives",
            quoted_names(Perspective::ALL.map(Perspective::as_str)),
        ),
        _ => return KerykeionError::InvalidConfiguration("unknown geometry declaration".into()),
    };
    KerykeionError::InvalidConfiguration(format!(
        "'{value}' is not a valid {kind}! Available {available} are: ({choices})"
    ))
}

fn quoted_names<const N: usize>(names: [&str; N]) -> String {
    names
        .into_iter()
        .map(|name| format!("'{name}'"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Public configuration fields before literal admission.
///
/// Epochs are Julian days and ayanamsa values are degrees. Normalization and
/// defaulting update the two name fields even when a later check fails, matching
/// mutable public configuration validation. These fields carry no host objects.
#[derive(Debug, Clone, Copy)]
pub struct ChartConfigurationInput<'a> {
    /// Public zodiac spelling, normalized to its canonical name on success.
    pub zodiac_type: &'a str,
    /// Optional sidereal spelling; a missing/empty sidereal mode gains the default.
    pub sidereal_mode: Option<&'a str>,
    /// Exact one-character house identifier.
    pub houses_system_identifier: &'a str,
    /// Exact canonical perspective name.
    pub perspective_type: &'a str,
    /// Optional reference epoch of a USER definition, in Julian days.
    pub custom_ayanamsa_t0: Option<f64>,
    /// Optional USER ayanamsa at that epoch, in degrees.
    pub custom_ayanamsa_ayan_t0: Option<f64>,
    /// Whether non-sidereal nakshatra computation consults its own ayanamsa.
    pub calculate_nakshatra: bool,
    /// Optional nakshatra ayanamsa spelling.
    pub nakshatra_ayanamsa: Option<&'a str>,
}

impl ChartConfigurationInput<'_> {
    /// Admit public names and compatible combinations in application order.
    ///
    /// Normalization precedes the tropical/sidereal check and default; USER and
    /// nakshatra definitions precede house and perspective admission. Unused
    /// USER numbers remain unchanged. The later birth-model half-definition
    /// constraint is deliberately separate from public dataclass validation.
    ///
    /// # Errors
    ///
    /// Unknown names and incompatible combinations retain the public Kerykeion
    /// diagnostics. Zodiac normalization retains its ordinary ValueError cause;
    /// no ephemeris, clock, timezone or IO service is acquired.
    pub fn validate(&mut self) -> Result<ChartConfiguration> {
        self.validate_with_notice(&mut |message| {
            log::info!(target: "kerykeion_core::subjects::subject", "{message}");
            Ok(())
        })
    }

    /// Apply the same validation while delivering its informational notice.
    ///
    /// The notice follows the sidereal default assignment and precedes later
    /// membership/USER failures. A sink failure propagates unchanged; validation
    /// does not retry the sink or replace the completed default assignment.
    pub fn validate_with_notice(
        &mut self,
        notice: &mut dyn FnMut(&str) -> Result<()>,
    ) -> Result<ChartConfiguration> {
        let zodiac_type = birth_zodiac_name(self.zodiac_type).map_err(|error| {
            let message = error.to_string();
            KerykeionError::ApplicationWithCause {
                message: message.clone(),
                cause: Box::new(KerykeionError::value_error_with_source(message, error)),
            }
        })?;
        self.zodiac_type = zodiac_type.as_str();
        let supplied_mode = self.sidereal_mode.filter(|mode| !mode.is_empty());
        if zodiac_type == ZodiacType::Tropical && supplied_mode.is_some() {
            return Err(KerykeionError::InvalidConfiguration(
                "You can't set a sidereal mode with a Tropical zodiac type!".into(),
            ));
        }
        let sidereal_mode = if zodiac_type == ZodiacType::Sidereal {
            let mode = match supplied_mode {
                Some(value) => value
                    .parse()
                    .map_err(|_| birth_name_error("SiderealMode", value))?,
                None => {
                    let mode = crate::configuration::settings::DEFAULT_SIDEREAL_MODE;
                    self.sidereal_mode = Some(mode.as_str());
                    notice("No sidereal mode set, using default FAGAN_BRADLEY")?;
                    mode
                }
            };
            if mode == SiderealMode::User
                && (self.custom_ayanamsa_t0.is_none() || self.custom_ayanamsa_ayan_t0.is_none())
            {
                return Err(KerykeionError::InvalidConfiguration("Sidereal mode 'USER' requires both custom_ayanamsa_t0 (reference epoch as Julian Day) and custom_ayanamsa_ayan_t0 (ayanamsa value in degrees at t0) to be set.".into()));
            }
            Some(mode)
        } else {
            None
        };
        let nakshatra_ayanamsa = self
            .nakshatra_ayanamsa
            .map(|value| {
                value
                    .parse::<SiderealMode>()
                    .map_err(|_| birth_name_error("NakshatraAyanamsa", value))
            })
            .transpose()?;
        if self.calculate_nakshatra
            && nakshatra_ayanamsa == Some(SiderealMode::User)
            && zodiac_type != ZodiacType::Sidereal
            && (self.custom_ayanamsa_t0.is_none() || self.custom_ayanamsa_ayan_t0.is_none())
        {
            return Err(KerykeionError::InvalidConfiguration("nakshatra_ayanamsa='USER' requires both custom_ayanamsa_t0 (reference epoch as Julian Day) and custom_ayanamsa_ayan_t0 (ayanamsa value in degrees at t0) to be set.".into()));
        }
        let houses_system = HouseSystem::parse(self.houses_system_identifier).map_err(|_| {
            birth_name_error("HousesSystemIdentifier", self.houses_system_identifier)
        })?;
        let perspective = self
            .perspective_type
            .parse()
            .map_err(|_| birth_name_error("PerspectiveType", self.perspective_type))?;
        Ok(ChartConfiguration {
            zodiac_type,
            sidereal_mode,
            houses_system,
            perspective,
            custom_ayanamsa_t0: self.custom_ayanamsa_t0,
            custom_ayanamsa_ayan_t0: self.custom_ayanamsa_ayan_t0,
            nakshatra_ayanamsa,
        })
    }
}

/// Validated chart configuration.
///
/// Mirrors `ChartConfiguration`: zodiac/sidereal compatibility, `USER`
/// epoch parameters, house-system and perspective membership. A sidereal
/// zodiac without an explicit mode defaults to
/// [`crate::configuration::settings::DEFAULT_SIDEREAL_MODE`]; a sidereal mode with a tropical zodiac raises.
///
/// Shape split: the pin's dataclass also carries the enrichment toggles
/// (`calculate_dignities`, `calculate_nakshatra`, `calculate_gauquelin`,
/// `calculate_nutation`, `calculate_local_space`, `nakshatra_ayanamsa`,
/// `active_fixed_stars`); here only the chart geometry lives on the
/// configuration while the toggles ride [`super::BirthData`].
///
/// Literal-membership gates are a parse-time property here: the typed enums
/// refuse unknown spellings in `parse`, so [`ChartConfiguration::validate`]
/// checks combination compatibility only (the pin's `normalize_zodiac_type`
/// casing repair has no counterpart — spellings are exact). The sidereal
/// default and informational log share the source policy.
#[derive(Debug, Clone, PartialEq)]
pub struct ChartConfiguration {
    /// Tropical or sidereal zodiac.
    pub zodiac_type: ZodiacType,
    /// Ayanamsa for sidereal charts (`None` → default on sidereal).
    pub sidereal_mode: Option<SiderealMode>,
    /// Requested house system.
    pub houses_system: HouseSystem,
    /// Observation center / corrections.
    pub perspective: Perspective,
    /// Reference epoch (JD) of a `USER` ayanamsa definition.
    pub custom_ayanamsa_t0: Option<f64>,
    /// Ayanamsa value at a `USER` reference epoch.
    pub custom_ayanamsa_ayan_t0: Option<f64>,
    /// Ayanamsa rotating non-sidereal longitudes for nakshatras.
    pub nakshatra_ayanamsa: Option<SiderealMode>,
}

impl Default for ChartConfiguration {
    fn default() -> Self {
        ChartConfiguration {
            zodiac_type: DEFAULT_ZODIAC_TYPE,
            sidereal_mode: None,
            houses_system: DEFAULT_HOUSE_SYSTEM,
            perspective: DEFAULT_PERSPECTIVE,
            custom_ayanamsa_t0: None,
            custom_ayanamsa_ayan_t0: None,
            nakshatra_ayanamsa: Some(DEFAULT_NAKSHATRA_AYANAMSA),
        }
    }
}

impl ChartConfiguration {
    /// Validate the combination, applying the sidereal default.
    ///
    /// Casting-chart gate: this is the pin's `validate` for a chart that
    /// would actually cast nakshatras (`calculate_nakshatra` on). See
    /// [`ChartConfiguration::validate_with_nakshatra_flag`] for the flag.
    pub fn validate(self) -> Result<Self> {
        self.validate_with_nakshatra_flag(true)
    }

    /// Validate the combination for the given nakshatra toggle.
    ///
    /// Gates run in this order: tropical+zodiac-mode refusal, sidereal
    /// default fill, sidereal-`USER` pair requirement, `nakshatra_ayanamsa`
    /// `USER` pair requirement, half-`USER`-definition refusal. The
    /// `nakshatra_ayanamsa` pair is required only on charts that would
    /// actually cast it, exactly like the pin (`calculate_nakshatra` on
    /// and zodiac not sidereal): an explicit `USER` without a pair and
    /// without `calculate_nakshatra` — or on a sidereal chart, whose own
    /// rotation supplies the division — is accepted here as at the pin
    /// (pin-probed). The parameter mirrors the pin's same-named toggle,
    /// which rides [`super::BirthData`] (`calculate_nakshatra`) here under the
    /// documented shape split. The
    /// half-definition refusal is staging only: the pin's factory accepts
    /// a lone epoch number and its model refuses the built subject, so
    /// both sides refuse.
    pub fn validate_with_nakshatra_flag(mut self, calculate_nakshatra: bool) -> Result<Self> {
        self = crate::subjects::subject_configuration::validate_typed(self, calculate_nakshatra)?;
        // The pin's factory configuration accepts a lone epoch number and
        // the model refuses it when the subject is built
        // (`AstrologicalBaseModel._validate_user_ayanamsa`): a half USER
        // definition can never back a chart, whatever the zodiac.
        if self.custom_ayanamsa_t0.is_none() != self.custom_ayanamsa_ayan_t0.is_none() {
            return Err(KerykeionError::InvalidConfiguration(
                "custom_ayanamsa_t0 and custom_ayanamsa_ayan_t0 must be both set or both None."
                    .to_owned(),
            ));
        }
        Ok(self)
    }

    /// Sidereal parameters for backend requests, if sidereal.
    ///
    /// Subject model-document validation lives in the free
    /// functions below so both the factory configuration above and stored
    /// documents share the pin's verdicts; see [`super::validate_subject_model`]
    /// and [`super::subject_from_model_document`].
    pub(super) fn sidereal_params(&self) -> Option<SiderealModeWithParams> {
        match (self.zodiac_type, self.sidereal_mode) {
            (ZodiacType::Sidereal, Some(mode)) => Some(SiderealModeWithParams {
                mode,
                custom_t0: self.custom_ayanamsa_t0,
                custom_ayan_t0: self.custom_ayanamsa_ayan_t0,
            }),
            _ => None,
        }
    }
}

#[cfg(test)]
mod public_input_tests {
    use super::*;

    fn input() -> ChartConfigurationInput<'static> {
        ChartConfigurationInput {
            zodiac_type: "Tropical",
            sidereal_mode: None,
            houses_system_identifier: "P",
            perspective_type: "Apparent Geocentric",
            custom_ayanamsa_t0: None,
            custom_ayanamsa_ayan_t0: None,
            calculate_nakshatra: false,
            nakshatra_ayanamsa: Some("LAHIRI"),
        }
    }

    #[test]
    fn mutable_defaults_survive_a_later_name_failure() {
        let mut value = input();
        value.zodiac_type = "sidereal";
        value.houses_system_identifier = "absent";
        let error = value.validate().unwrap_err();
        assert_eq!(value.zodiac_type, "Sidereal");
        assert_eq!(value.sidereal_mode, Some("FAGAN_BRADLEY"));
        assert_eq!(error, birth_name_error("HousesSystemIdentifier", "absent"));
    }

    #[test]
    fn tropical_mode_combination_precedes_mode_and_house_membership() {
        let mut value = input();
        value.sidereal_mode = Some("absent");
        value.houses_system_identifier = "absent";
        assert_eq!(
            value.validate().unwrap_err().to_string(),
            "You can't set a sidereal mode with a Tropical zodiac type!"
        );
    }

    #[test]
    fn user_pair_precedes_house_membership() {
        let mut value = input();
        value.zodiac_type = "Sidereal";
        value.sidereal_mode = Some("USER");
        value.houses_system_identifier = "absent";
        assert!(
            value
                .validate()
                .unwrap_err()
                .to_string()
                .starts_with("Sidereal mode 'USER' requires both custom_ayanamsa_t0")
        );
    }

    #[test]
    fn unused_half_definition_belongs_to_the_later_birth_model_gate() {
        let mut value = input();
        value.custom_ayanamsa_t0 = Some(2_451_545.0);
        let config = value.validate().unwrap();
        assert_eq!(config.custom_ayanamsa_t0, value.custom_ayanamsa_t0);
        assert!(config.validate_with_nakshatra_flag(false).is_err());
    }

    #[test]
    fn nakshatra_user_definition_is_required_only_when_consulted() {
        let mut value = input();
        value.nakshatra_ayanamsa = Some("USER");
        assert_eq!(
            value.validate().unwrap().nakshatra_ayanamsa,
            Some(SiderealMode::User)
        );
        value.calculate_nakshatra = true;
        assert!(
            value
                .validate()
                .unwrap_err()
                .to_string()
                .starts_with("nakshatra_ayanamsa='USER' requires both custom_ayanamsa_t0")
        );
    }

    #[test]
    fn zodiac_normalization_keeps_the_ordinary_error_cause() {
        let mut value = input();
        value.zodiac_type = "absent";
        let KerykeionError::ApplicationWithCause { message, cause } = value.validate().unwrap_err()
        else {
            panic!("normalization must retain its cause");
        };
        assert_eq!(
            cause.kind(),
            crate::foundation::error::ErrorKind::InvalidValue
        );
        assert_eq!(cause.to_string(), message);
        assert_eq!(value.zodiac_type, "absent");
    }
}
