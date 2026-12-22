//! Reusable native command parsing and dispatch for the standalone CLI.
//!
//! This library composes the neutral core with explicit backend, location and
//! presentation adapters. One dispatcher serves the executable and in-process
//! callers; arguments exclude the program name and output remains an owned
//! stdout/stderr/exit value. Optional supplied console delivery uses the same
//! terminal writer; process exit and top-level panic/signal ownership stay with
//! the caller.
//!
//! Existing entries retain host services. Explicit invocation services replace
//! environment, lazy UTC clock and file input without mutating process state;
//! the explicit-store entry still overrides profile-store resolution. Native
//! engine internals and filesystem metadata remain their named host primitives.
//! No Python runtime or second command executor is required by this library.

pub mod adapter;

#[doc(hidden)]
pub mod call;
mod clock_consumers;
mod emission;
mod environment_consumers;
mod error_categories;
mod error_presentation;
pub mod invocation_io;
pub mod invocation_services;
mod status_command;
mod vendor_config;
use environment_consumers::resolve_online_location;
mod chart_output;
mod render_dispatch;
mod render_options;
mod warning_output;

/// Canonical help and parser diagnostic layout for CLI invocations.
#[derive(Clone, Copy, Default)]
pub enum PresentationProfile {
    /// Existing standalone layout, shared by all entry points.
    #[default]
    Python312,
}

mod commands;
mod shared;
mod terminal;
pub use invocation_io::run_console_command_with_io;
#[cfg(test)]
use shared::EXIT_INTERRUPTED;
use shared::{
    AnalysisFlags, BirthFlags, CallArgs, CallReportModel, ChartFlags, ChartSettingsOverlay,
    EXIT_EPHEMERIS, EXIT_INVALID_INPUT, EXIT_KERYKEION, EXIT_NETWORK, EXIT_OK, EXIT_SAMPLING_LIMIT,
    EXIT_USAGE, EXIT_WARNINGS_AS_ERRORS, EmitOpts, EnvelopeBody, EnvelopeProvenance, GlobalFlags,
    InfoFlags, InfoJson, IsoWallClock, Outcome, ProfileRecipe, RenderFlags, RenderRefusal,
    ResolvedRender, SETTABLE_RECIPE_FIELDS, SavedProfile, SavedProfileInput, SavedProfileMeta,
    SkyFlags, StoredProfile, SubjectReadFlags, SubjectSaveFlags, SvgVariant, TechniqueFlags,
    VALID_FORMATS, VerifySummary,
};

mod help;
mod leaf_arguments;
mod root_options;
use help::{
    aspects_help, dominants_help, exit_after_warnings, exit_code_for, fail_with, group_help,
    moon_help, natal_help, now_help, parse_date, py_repr, relationship_score_help,
};

mod parsing;
use parsing::{
    apply_frame, collect_flags, ensure_trailing_newline, parse_number, parse_time, resolve_format,
    resolve_subject_place, take_render_flag, version_line, warning_lines,
};

mod output;
use output::{render_payload, resolve_command_render, seed_inline_recipe};

use cmd_subject::{run_natal, run_now, run_subject, subject_help};
use commands::subject as cmd_subject;

use cmd_charts::{
    emit_chart_data, run_chart_composite, run_chart_progression, run_chart_return,
    run_chart_synastry, run_chart_transit, strip_global_flags,
};
use commands::charts as cmd_charts;

mod dispatch;
pub use dispatch::run as run_command;
#[cfg(test)]
use dispatch::run;
pub use dispatch::run_console as run_console_command;
pub use dispatch::run_console_with_metadata as run_console_command_with_metadata;
pub use dispatch::run_console_with_warning_output as run_console_command_with_warning_output;
use dispatch::{current_backend, resolve_store, store_dir};
#[cfg(test)]
use dispatch::{engine_gate, run_impl};
pub use shared::EXIT_UNEXPECTED;
pub use shared::Outcome as CommandOutcome;

mod profile_schema;
mod profiles;
mod subject_diagnostics;
mod subject_presentation;
use profiles::{
    apply_calc_flag_pair, apply_set_flag_list, canonicalize_recipe_enums, cast_stored_subject,
    default_profile_version, envelope_refusal, envelope_value, list_store_names,
    overlay_natal_inline, read_profile_text, recipe_geonames_fields, resolve_profile_path,
    run_subject_save, saved_profile_input, svg_refusal, take_analysis_flag, warning_lines_many,
    xml_refusal,
};
#[cfg(test)]
use profiles::{check_profile_name, coerce_set_scalar, warning_lines_for};

use cmd_analysis::{
    opt_number, parse_aspects_opt, run_aspects, run_dominants, run_moon, run_relationship_score,
    split_csv_opt, strip_warning_prefix, technique_help,
};
use commands::analysis as cmd_analysis;

#[cfg(test)]
use cmd_techniques::py_json_escape;
use cmd_techniques::{list_text, opt_int, render_info_json, run_technique};
use commands::techniques as cmd_techniques;

use cmd_info::{
    collect_sky_flags, run_info, run_sky, sky_coord, sky_format, sky_place, sky_profile_tz,
};
use commands::info as cmd_info;

use cmd_sky::{
    run_sky_eclipses, run_sky_hours, run_sky_ingresses, run_sky_lunations, run_sky_mundane,
    run_sky_occultations, run_sky_phenomena, run_sky_stations, run_sky_sun_times, run_sky_voc,
    sky_provider_config,
};
use commands::sky as cmd_sky;

#[cfg(test)]
use cmd_series::series_bound;
use cmd_series::{
    map_series_error, push_fallback_line, push_warning_line, run_series_ephemeris,
    run_series_transits, sample_warning_lines,
};
use commands::series as cmd_series;

use cmd_status::run_status;
use commands::status as cmd_status;

use call_support::{
    CallSubjectSlot, call_bool_or, call_float_or, call_int_or, call_kw, call_lat_range_or,
    call_literal_or, call_occulted_body, call_opt_bool, call_opt_float, call_opt_float_tuple,
    call_opt_i32, call_opt_int_list, call_opt_integer, call_opt_string, call_opt_string_list,
    call_opt_weight_map, call_point_orb_adjustments, call_required_float, call_required_i32,
    call_required_string, call_required_string_list, call_subject_slot, emit_call_subject,
    run_call,
};
use commands::call::support as call_support;

use call_subjects::{call_opt_active_aspects, call_opt_thresholds};
use commands::call::subjects as call_subjects;

use commands::call::bare as call_bare;

#[cfg(test)]
use call_events::call_eclipse_config;
use commands::call::events as call_events;

#[cfg(test)]
use call_charts::call_chart_data_document;
use call_charts::call_subject_document;
use commands::call::charts as call_charts;

use commands::call::techniques as call_techniques;

#[cfg(test)]
mod tests;

mod engine_backend;

mod geonames;
mod svg_rasters;

use std::env;

use std::path::{Path, PathBuf};

use chrono::{FixedOffset, NaiveDate, NaiveDateTime, Utc};

use crate::call::cli::{CliCommand, CliRoute, CommandGroup, route_segments};
use crate::call::cli_analysis::check_axis_orb_limit;
use crate::call::cli_annotations::{function_specs, init_specs, method_specs};
use crate::call::cli_call::{CallArgValue, CallFlags, CallPlan, ResolvedShape};
use engine_backend::CliBackend;
use kerykeion_core::analysis::aspects::{
    AspectOptions, OrbAdjustmentStrategy, PointOrbAdjustment, dual_chart_aspects,
    dual_chart_declination_aspects, natal_aspects, single_chart_aspects,
    single_chart_declination_aspects, synastry_aspects,
};
use kerykeion_core::configuration::chart_settings::{CelestialPointSetting, ChartAspectSetting};
use kerykeion_core::rendering::chart_assets::ChartThemeName;
use kerykeion_core::rendering::charts::{
    ChartDrawer, ChartDrawerOptions, ChartStyle, DoubleChartAspectGridType, GlyphSize,
    SvgRenderOptions,
};
use kerykeion_core::sky::astro_cartography::{AcgOptions, AstroCartographyFactory};
use kerykeion_core::subjects::chart_data::{
    ChartData, ChartDataOptions, ChartType, DistributionMethod, DualChartData, SingleChartData,
    create_chart_data, create_composite_chart_data, create_natal_chart_data,
    create_progression_chart_data, create_return_chart_data, create_single_wheel_return_chart_data,
    create_synastry_chart_data, create_transit_chart_data,
};
mod call_input;
use crate::call::cli_handlers::{
    IsoMoment, StepType, aspect_names, check_stored_subject_spec, check_transits_flags, choose,
    map_sampled_error, parse_aspects, parse_ceiling_refusal, sampling_kwargs, series_range,
    split_csv,
};
use crate::call::cli_hints::close_matches;
use crate::call::cli_introspect::{CoercedValue, ParamSpec};
use crate::call::cli_sky::{range_query, zodiac_kwargs};
use crate::call::cli_targets::{MemberKind, list_targets, resolve_target};
use call_input::plan_call;
use environment_consumers::{attach_tz_offset, sky_moment};

use crate::call::cli_validation::{
    resolve_fixed_stars, resolve_house_system, resolve_perspective, resolve_points,
    resolve_sidereal_mode,
};
use kerykeion_core::analysis::dominants::{
    BreakdownItem, DominantMethod, DominantSelection, Dominants, DominantsConfig, DominantsFactory,
    build_model_from_json_categories as build_json_dominants_model,
};
use kerykeion_core::analysis::horary::{HoraryIndicators, HoraryIndicatorsFactory};
use kerykeion_core::analysis::house_comparison::HouseComparisonFactory;
use kerykeion_core::analysis::midpoints::MidpointFactory;
use kerykeion_core::analysis::receptions::{MutualReceptions, MutualReceptionsFactory};
use kerykeion_core::analysis::relationship::RelationshipScoreFactoryV1 as RelationshipScoreFactory;
use kerykeion_core::backend::engine_selection::{require_served_engine, resolve_engine};
use kerykeion_core::configuration::translations::ChartLanguage;
use kerykeion_core::foundation::enums::ZodiacType;
use kerykeion_core::foundation::error::KerykeionError;
use kerykeion_core::foundation::models::Subject;
use kerykeion_core::foundation::models::{EphemerisWarning, PolarHouseFallback};
use kerykeion_core::foundation::points::AstrologicalPoint;
use kerykeion_core::reports::report::{
    ReportGenerator, ReportModel, presentation::PresentationLimit,
};
use kerykeion_core::sky::eclipses::{
    BackendEclipses, search_from_location, search_global as search_eclipses_global,
};
use kerykeion_core::sky::heliacal::search_events as search_heliacal_events;
use kerykeion_core::sky::ingresses::SignIngressFactory;
use kerykeion_core::sky::lunations::LunationFinderFactory;
use kerykeion_core::sky::moon_phase::{MoonPhaseDetailsFactory, MoonPhaseOverview};
use kerykeion_core::sky::mundane_aspects::{BackendPairSpeeds, MundaneAspectFactory};
use kerykeion_core::sky::occultations::{
    BackendOccultations, OccultedBody, search_global as search_occultations_global,
    search_local as search_occultations_local,
};
use kerykeion_core::sky::phenomena::{PlanetaryPhenomenaFactory, SolarPhaseThresholds};
use kerykeion_core::sky::planetary_hours::PlanetaryHoursFactory;
use kerykeion_core::sky::planetary_nodes::PlanetaryNodesFactory;
use kerykeion_core::sky::stations::RetrogradeStationFactory;
use kerykeion_core::sky::sun_times::SunTimesFactory;
use kerykeion_core::sky::void_of_course::VoidOfCourseMoonFactory;
use kerykeion_core::subjects::composite::{
    CompositeHouseAnchor, CompositeSubject, CompositeSubjectFactory, composite_from_model_document,
    relocate_subject,
};
use kerykeion_core::subjects::context::{ContextValue, to_context};
use kerykeion_core::subjects::location::{
    LocationLookup, MergedPlace, SealedTransport, merge_place_inputs,
};
use kerykeion_core::subjects::subject::{BirthData, subject_from_model_document};
use kerykeion_core::techniques::ephemeris::{
    EphemerisRequest, SeriesBound, StepType as EphemerisStep,
};
use kerykeion_core::techniques::firdaria::{Firdaria, FirdariaFactory};
use kerykeion_core::techniques::primary_directions::{
    PrimaryDirectionOptions, RateKey, compute as compute_primary_directions,
    compute_speculum as compute_primary_speculum,
};
use kerykeion_core::techniques::profections::{Profections, ProfectionsFactory};
use kerykeion_core::techniques::progressions::{
    ProgressionOptions, SolarArcOptions,
    compute_directed_subject as compute_solar_directed_subject, compute_solar_arc,
};
use kerykeion_core::techniques::returns::{
    ReturnFactory, ReturnLocation, ReturnOptions, ReturnSubject, return_subject_from_model_document,
};
use kerykeion_core::techniques::transits::{TransitsFactory, TransitsRequest};
use kerykeion_core::techniques::zodiacal_releasing::{ZodiacalReleasing, ZodiacalReleasingFactory};
use subject_diagnostics::find_prominent_stars;
use subject_presentation::{
    compute_progressed_subject, compute_secondary_full, create_series_subjects, get_ephemeris_data,
};

/// Dispatch with invocation-local environment, clock and input services.
///
/// Arguments exclude the program name. The same parser/handlers produce the
/// existing owned output and exit contract. Providers are read lazily and an
/// explicit missing value never falls back to process services. Nested calls
/// restore the previous frame, including on panic; no process environment,
/// terminal ownership or native-engine global configuration is changed.
pub fn run_command_with_services(
    argv: &[String],
    stdout_is_tty: bool,
    services: std::sync::Arc<invocation_services::CommandServices>,
) -> CommandOutcome {
    invocation_services::with_services(services, || dispatch::run(argv, stdout_is_tty))
}

/// Retain parser write-error provenance while using explicit invocation services.
/// The returned boolean and owned outcome have the same meaning as
/// [`run_console_command`]; this function performs no terminal writes or exit.
pub fn run_console_command_with_services(
    argv: &[String],
    stdout_is_tty: bool,
    services: std::sync::Arc<invocation_services::CommandServices>,
) -> (CommandOutcome, bool) {
    invocation_services::with_services(services, || dispatch::run_console(argv, stdout_is_tty))
}

/// Dispatch with an explicit presentation/store and invocation-owned services.
/// This combines the existing entry points without changing command selection,
/// environment or output ownership. Nested invocations restore the prior packet
/// before releasing providers; callbacks never retain a thread-local borrow.
pub fn run_command_with_presentation_and_services(
    argv: &[String],
    stdout_is_tty: bool,
    store: Option<&Path>,
    profile: PresentationProfile,
    services: std::sync::Arc<invocation_services::CommandServices>,
) -> CommandOutcome {
    invocation_services::with_services(services, || {
        dispatch::run_impl_with_presentation(argv, stdout_is_tty, store, profile)
    })
}

/// Dispatch an invocation using an explicit profile-store directory.
///
/// Arguments exclude the program name; terminal status controls the existing
/// format defaults. Parsing, command selection and output/exit classification
/// use the same native executor as [`run_command`]. The supplied path replaces
/// HOME/XDG profile-store resolution and is not created unless a command needs
/// to write there. Commands retain their ordinary environment, clock, input,
/// file and backend services; errors are returned in [`CommandOutcome`].
/// No terminal writes, panic interception or process exit occurs here.
pub fn run_command_with_store(
    argv: &[String],
    stdout_is_tty: bool,
    store: &Path,
) -> CommandOutcome {
    dispatch::run_impl(argv, stdout_is_tty, Some(store))
}

/// Dispatch with an explicit help layout and optional isolated profile store.
/// Only root help formatting varies; arguments, command handlers, numerical
/// configuration and owned outcomes use the same executor. No Python is needed.
pub fn run_command_with_presentation(
    argv: &[String],
    stdout_is_tty: bool,
    store: Option<&Path>,
    profile: PresentationProfile,
) -> CommandOutcome {
    dispatch::run_impl_with_presentation(argv, stdout_is_tty, store, profile)
}
