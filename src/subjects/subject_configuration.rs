//! Typed chart configuration admission shared by subject creation.

/// Validate typed geometry through the same public configuration owner.
/// No host-value interpreter or field-name dispatch runs on this path.
pub fn validate_typed(
    config: crate::subjects::subject::ChartConfiguration,
    calculate_nakshatra: bool,
) -> crate::foundation::error::Result<crate::subjects::subject::ChartConfiguration> {
    let house = config.houses_system.code().to_string();
    crate::subjects::subject::ChartConfigurationInput {
        zodiac_type: config.zodiac_type.as_str(),
        sidereal_mode: config.sidereal_mode.map(|mode| mode.as_str()),
        houses_system_identifier: &house,
        perspective_type: config.perspective.as_str(),
        custom_ayanamsa_t0: config.custom_ayanamsa_t0,
        custom_ayanamsa_ayan_t0: config.custom_ayanamsa_ayan_t0,
        calculate_nakshatra,
        nakshatra_ayanamsa: config.nakshatra_ayanamsa.map(|mode| mode.as_str()),
    }
    .validate()
}

/// Assemble the existing typed configuration through the shared birth stage.
///
/// Geometry/enrichment values remain admitted typed enums and scalars. Existing
/// configuration validation and its later half-definition refusal are reused;
/// unused raw USER parameters stay on the returned typed configuration. Python
/// Path/home, catalog aliases and mutable models are a separate live boundary.
pub fn from_birth_data(
    data: &crate::subjects::subject::BirthData,
) -> crate::foundation::error::Result<crate::subjects::subject::ChartConfiguration> {
    crate::subjects::subject::ChartConfiguration {
        zodiac_type: data.zodiac_type,
        sidereal_mode: data.sidereal_mode,
        houses_system: data.houses_system,
        perspective: data.perspective_type,
        custom_ayanamsa_t0: data.custom_ayanamsa_t0,
        custom_ayanamsa_ayan_t0: data.custom_ayanamsa_ayan_t0,
        nakshatra_ayanamsa: data.nakshatra_ayanamsa,
    }
    .validate_with_nakshatra_flag(data.calculate_nakshatra)
}
