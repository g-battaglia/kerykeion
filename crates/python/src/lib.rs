//! Private Python extension over native Kerykeion and explicit backend contexts.
//!
//! The experimental kernel demonstrates direct Python/Rust conversion and the
//! subject → chart-data → SVG path. It is not the public Kerykeion replacement:
//! complete 1:1 Python signatures, Pydantic projection, ephe module dispatch and
//! all family/lifecycle acceptance gates must precede that claim. Domain code
//! does not depend on PyO3, pythonize or a concrete ephemeris implementation.

pub mod adapter;

use analysis::aspect_utils;
use analysis::aspects as aspects_factory;
use sky::cartography as astro_cartography;
mod calendar_utilities;
mod canonical;
mod catalog_bridge;
use charts::factory as chart_factory;
mod charts;
use subjects::composite as composite_subject;
mod analysis;
mod context_bridge;
mod convert;
mod diagnostics;
mod ephe;
mod reports;
mod sky;
mod subjects;
mod techniques;
use analysis::dignities as dignity_helpers;
use analysis::dominants as dominants_utils;
use ephe::calendar as ephe_calendar;
use ephe::configuration as ephe_configuration_typed;
use ephe::crossings as ephe_crossings;
use ephe::eclipses as ephe_eclipses_typed;
use ephe::heliacal as ephe_heliacal_typed;
use ephe::horizon as ephe_horizon_typed;
use ephe::house_facade as ephe_house_facade;
use ephe::metadata as ephe_metadata_typed;
use ephe::occult as ephe_occult_typed;
use ephe::optional as ephe_optional_typed;
use ephe::orbits as ephe_orbits;
use ephe::polar as ephe_polar_typed;
use ephe::positions as ephe_positions_typed;
use ephe::series as ephemeris_series;
use ephe::session as ephe_session;
use ephe::star_visibility as ephe_star_visibility;
use ephe::trace as ephe_trace_typed;
use ephe::visibility as ephe_visibility_typed;
use sky::eclipses as eclipses_factory;
mod errors;
use analysis::horary_receptions;
use sky::heliacal as heliacal_factory;
use subjects::geonames;
use techniques::firdaria;
mod horizon;
mod host_timezone_bridge;
use analysis::house_comparison;
use sky::ingresses;
mod input;
use analysis::midpoints as midpoint_factory;
use sky::lunations as lunations_factory;
mod model_helpers;
mod model_validation;
use analysis::motion;
use sky::moon_phase as moon_phase_typed;
use sky::mundane_aspects;

mod numeric_utilities;
use analysis::orbs as orb_adjustments;
use analysis::relationship as relationship_score;
use reports::report as report_bridge;
use sky::nodes as planetary_nodes;
use sky::occultations as occultations_factory;
use sky::phenomena as planetary_phenomena;
use sky::planetary_hours;
use techniques::primary_directions;
use techniques::profections as profections_factory;
use techniques::returns as planetary_returns;
use techniques::utilities as predictive_utilities;
mod request;
use techniques::progressions as secondary_progressions;
mod session;
mod settings_bridge;
use analysis::vedic as vedic_helpers;
use sky::star_discovery;
use sky::stations as stations_factory;
use sky::sun_times as sun_times_typed;
use sky::void_of_course as void_of_course_moon;
use subjects::backend as subject_typed_backend;
use subjects::factory as subject_typed;
use subjects::preparation as subject_preparation;
use subjects::selection as subject_selection;
use techniques::solar_arc;
use techniques::transits as transits_factory;
use techniques::zodiacal_releasing as zodiacal_releasing_factory;

use pyo3::prelude::*;

/// Serialize unit fixtures sharing the embedded interpreter's mutable modules.
/// Acquire before initializing or attaching so lock contention never holds the
/// GIL. Production operations and native-only session controls do not use it.
#[cfg(test)]
static PYTHON_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Register only private kernel operations; never shadow public Python models.
#[pymodule]
fn _native(module: &Bound<'_, PyModule>) -> PyResult<()> {
    diagnostics::install_native_bridge(module.py())?;
    // Benchmark admission reads the compiled flag, not the filename or the
    // caller's claim about which extension was installed.
    module.add("_build_debug_assertions", cfg!(debug_assertions))?;
    numeric_utilities::register(module)?;
    motion::register(module)?;
    predictive_utilities::register(module)?;
    mundane_aspects::register(module)?;
    ephe_session::register(module)?;
    ephe_calendar::register(module)?;
    ephe_polar_typed::register(module)?;
    ephe_horizon_typed::register(module)?;
    ephe_metadata_typed::register(module)?;
    geonames::register(module)?;
    subject_preparation::register(module)?;
    subject_typed::register(module)?;
    subject_selection::register(module)?;
    settings_bridge::register(module)?;
    orb_adjustments::register(module)?;
    aspect_utils::register(module)?;
    astro_cartography::register(module)?;
    composite_subject::register(module)?;
    planetary_returns::register(module)?;
    transits_factory::register(module)?;
    lunations_factory::register(module)?;
    occultations_factory::register(module)?;
    void_of_course_moon::register(module)?;
    ephemeris_series::register(module)?;
    star_discovery::register(module)?;
    moon_phase_typed::register(module)?;
    sun_times_typed::register(module)?;
    eclipses_factory::register(module)?;
    stations_factory::register(module)?;
    planetary_hours::register(module)?;
    heliacal_factory::register(module)?;
    aspects_factory::register(module)?;
    dominants_utils::register(module)?;
    dignity_helpers::register(module)?;
    horary_receptions::register(module)?;
    house_comparison::register(module)?;
    relationship_score::register(module)?;
    chart_factory::register(module)?;
    midpoint_factory::register(module)?;
    profections_factory::register(module)?;
    secondary_progressions::register(module)?;
    solar_arc::register(module)?;
    primary_directions::register(module)?;
    planetary_phenomena::register(module)?;
    planetary_nodes::register(module)?;
    zodiacal_releasing_factory::register(module)?;
    vedic_helpers::register(module)?;
    model_validation::register(module)?;
    host_timezone_bridge::register(module)?;
    calendar_utilities::register(module)?;
    context_bridge::register(module)?;
    report_bridge::register(module)?;
    catalog_bridge::register(module)?;
    module.add_function(wrap_pyfunction!(firdaria::firdaria_from_subject, module)?)?;
    module.add_function(wrap_pyfunction!(
        ingresses::sign_ingresses_from_iso_range,
        module
    )?)?;
    module.add_function(wrap_pyfunction!(
        ingresses::sign_ingresses_from_julian_day,
        module
    )?)?;
    module.add_function(wrap_pyfunction!(
        ingresses::sign_periods_from_iso_range,
        module
    )?)?;
    module.add_function(wrap_pyfunction!(
        ingresses::sign_periods_from_julian_day,
        module
    )?)?;
    module.add_class::<session::LebSession>()?;
    module.add_class::<request::PreparedRequest>()?;

    module.add(
        "NativeRiseQueryError",
        module.py().get_type::<errors::NativeRiseQueryError>(),
    )?;
    module.add(
        "NativeCalculationError",
        module.py().get_type::<errors::NativeCalculationError>(),
    )?;
    module.add(
        "NativeCrossingSearchError",
        module.py().get_type::<errors::NativeCrossingSearchError>(),
    )?;
    module.add(
        "NativeUtcConversionError",
        module.py().get_type::<errors::NativeUtcConversionError>(),
    )?;
    module.add(
        "NativePositionQueryError",
        module.py().get_type::<errors::NativePositionQueryError>(),
    )?;
    module.add(
        "NativeStarQueryError",
        module.py().get_type::<errors::NativeStarQueryError>(),
    )?;
    module.add(
        "NativeOccultationSearchError",
        module
            .py()
            .get_type::<errors::NativeOccultationSearchError>(),
    )?;
    module.add(
        "NativeOccultationBodyError",
        module.py().get_type::<errors::NativeOccultationBodyError>(),
    )?;
    module.add(
        "NativeEclipseSearchError",
        module.py().get_type::<errors::NativeEclipseSearchError>(),
    )?;
    module.add(
        "NativeNodesQueryError",
        module.py().get_type::<errors::NativeNodesQueryError>(),
    )?;
    module.add_function(wrap_pyfunction!(charts::natal_chart_data, module)?)?;
    module.add_function(wrap_pyfunction!(charts::chart_data, module)?)?;
    module.add_function(wrap_pyfunction!(charts::composite_midpoint, module)?)?;
    module.add_function(wrap_pyfunction!(charts::render_svg, module)?)?;
    module.add_function(wrap_pyfunction!(charts::render_chart, module)?)?;
    charts::register_drawer(module)?;
    module.add_function(wrap_pyfunction!(charts::round_half_even, module)?)?;
    module.add_function(wrap_pyfunction!(charts::julday, module)?)?;
    module.add_function(wrap_pyfunction!(charts::julday_real, module)?)?;
    module.add_function(wrap_pyfunction!(charts::revjul, module)?)?;
    module.add_function(wrap_pyfunction!(session::saros_number, module)?)?;
    module.add_function(wrap_pyfunction!(session::heliacal_object_number, module)?)?;
    // Native event/mask metadata; names alone do not establish calculation support.
    for (name, value) in kerykeion_core::backend::libephemeris::HELIACAL_METADATA {
        module.add(name, value)?;
    }
    for (name, value) in kerykeion_core::backend::libephemeris::POSITION_FORMAT_METADATA {
        module.add(name, value)?;
    }
    module.add_function(wrap_pyfunction!(session::house_name, module)?)?;
    module.add_function(wrap_pyfunction!(session::fixed_star_magnitude_v1, module)?)?;
    module.add_function(wrap_pyfunction!(session::fixed_star_id_names, module)?)?;
    module.add_function(wrap_pyfunction!(session::fixed_star_magnitude_v2, module)?)?;
    module.add_function(wrap_pyfunction!(
        session::fixed_star_catalog_metadata,
        module
    )?)?;
    module.add_function(wrap_pyfunction!(session::azalt_sequences, module)?)?;
    module.add_function(wrap_pyfunction!(session::gauquelin_sequence, module)?)?;
    module.add_function(wrap_pyfunction!(session::rise_sequence, module)?)?;
    module.add_function(wrap_pyfunction!(session::solar_local_sequence, module)?)?;
    module.add_function(wrap_pyfunction!(session::lunar_local_sequence, module)?)?;
    module.add_function(wrap_pyfunction!(session::occult_local_sequence, module)?)?;
    module.add_function(wrap_pyfunction!(session::lunar_how_sequence, module)?)?;
    module.add_function(wrap_pyfunction!(session::solar_how_sequence, module)?)?;
    module.add_function(wrap_pyfunction!(horizon::equatorial_to_horizontal, module)?)?;
    model_helpers::schema_exports::register(module)?;
    model_helpers::package_exports::register(module)?;
    model_helpers::star_lookup::register(module)?;
    module.add_function(wrap_pyfunction!(model_helpers::difdeg2n, module)?)?;
    module.add_function(wrap_pyfunction!(
        model_helpers::lunar_major_phase_from_degrees,
        module
    )?)?;
    module.add_function(wrap_pyfunction!(
        model_helpers::lunar_stage_from_degrees,
        module
    )?)?;
    module.add_function(wrap_pyfunction!(
        model_helpers::coincident_cusp_groups,
        module
    )?)?;
    Ok(())
}
