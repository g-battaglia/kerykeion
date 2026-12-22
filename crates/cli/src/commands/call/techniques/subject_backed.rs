//! Techniques that acquire a supplied subject before local method binding.
//! Borrow that single native subject for the selected factory; profile reads,
//! option evaluation and error precedence remain with their existing owners.

use super::factories::{call_dominant_method, call_dominants_config};
use super::payload::{Model, Product};
use crate::call_charts::call_required_arguments;
use crate::cmd_techniques::{
    search::Model as SearchModel, selected::Model as SelectedModel, simple::Model as SimpleModel,
};
use crate::{
    AcgOptions, AstroCartographyFactory, CliBackend, DominantSelection, DominantsFactory,
    GlobalFlags, KerykeionError, MidpointFactory, OrbAdjustmentStrategy, Outcome, Path,
    PlanetaryNodesFactory, PrimaryDirectionOptions, RateKey, SolarArcOptions,
    ZodiacalReleasingFactory, call_bool_or, call_float_or, call_int_or, call_kw, call_lat_range_or,
    call_literal_or, call_opt_float, call_opt_i32, call_opt_string, call_opt_string_list,
    call_point_orb_adjustments, call_required_float, call_required_string_list, call_subject_slot,
    compute_primary_directions, compute_primary_speculum, compute_solar_arc,
    compute_solar_directed_subject, fail_with, find_prominent_stars, relocate_subject,
};

/// Acquire the supplied subject once before binding its local static/class method.
///
/// Argument coercion already completed. Resolve the actual present subject before
/// collecting every missing required parameter from signature metadata, then run
/// the existing option/factory policy. The boxed subject remains borrowed by the
/// selected kernel; no calculation, schema, default or profile lookup is repeated.
/// This owner contains only static/class methods with empty constructor metadata;
/// the separately dispatched instance families retain their constructor stages.
pub(super) fn local_subject_result(
    profiles: &crate::profiles::StoredProfiles<'_>,
    backend: &CliBackend,
    store: &Path,
    invoked: &crate::call::cli_call::InvokePlan,
    globals: GlobalFlags,
) -> Result<Product, Outcome> {
    let spec = invoked.spec.as_str();
    // The `-s` subject slot keeps the target's own pinned name (`subject`
    // for most factories, `natal_subject` for the solar-arc and
    // secondary-progression specs).
    let slot = match spec {
        "SolarArcFactory.compute" | "SolarArcFactory.compute_directed_subject" => "natal_subject",
        "SecondaryProgressionFactory.compute" | "SecondaryProgressionFactory.compute_full" => {
            "natal_subject"
        }
        _ => "subject",
    };
    let subject = if call_kw(&invoked.kwargs, slot).is_some() {
        Some(Box::new(call_subject_slot(
            profiles,
            backend,
            store,
            crate::CallSubjectSlot {
                spec,
                name: slot,
                profile_flag: "-s",
                kwargs: &invoked.kwargs,
            },
            globals.traceback,
        )?))
    } else {
        None
    };
    call_required_arguments(invoked, false)
        .map_err(|error| fail_with(&error, globals.traceback))?;
    let subject = subject
        .as_deref()
        .expect("required subject acquired before local method binding");
    match spec {
        "ZodiacalReleasingFactory.from_subject" => {
            let lot = match call_literal_or(spec, &invoked.kwargs, "lot", "fortune") {
                Ok(value) => value,
                Err(error) => return Err(fail_with(&error, globals.traceback)),
            };
            let levels = match call_int_or(spec, &invoked.kwargs, "levels", 2) {
                Ok(value) => value,
                Err(error) => return Err(fail_with(&error, globals.traceback)),
            };
            let target_date = match call_opt_string(spec, &invoked.kwargs, "target_date") {
                Ok(value) => value,
                Err(error) => return Err(fail_with(&error, globals.traceback)),
            };
            // The public factory and technique wrapper share the 100-year cap.
            let life_cap = match call_int_or(spec, &invoked.kwargs, "life_cap_years", 100) {
                Ok(value) => value,
                Err(error) => return Err(fail_with(&error, globals.traceback)),
            };
            let model = match ZodiacalReleasingFactory::from_subject(
                subject,
                lot.as_str(),
                levels,
                target_date.as_deref(),
                life_cap,
            ) {
                Ok(model) => model,
                Err(error) => return Err(fail_with(&error, globals.traceback)),
            };
            Ok(Product::plain(Model::Selected(SelectedModel::Zr(model))))
        }
        "DominantsFactory.from_subject" => {
            let method = match call_dominant_method(spec, &invoked.kwargs) {
                Ok(method) => method,
                Err(error) => return Err(fail_with(&error, globals.traceback)),
            };
            let config = match call_dominants_config(spec, &invoked.kwargs) {
                Ok(config) => config,
                Err(error) => return Err(fail_with(&error, globals.traceback)),
            };
            let model = match DominantsFactory::from_subject(
                subject,
                DominantSelection::Method(method),
                &config,
                None,
            ) {
                Ok(model) => model,
                Err(error) => return Err(fail_with(&error, globals.traceback)),
            };
            Ok(Product::plain(Model::Dominants(model)))
        }
        "MidpointFactory.compute" => {
            let planets = match call_opt_string_list(spec, &invoked.kwargs, "active_points") {
                Ok(value) => value,
                Err(error) => return Err(fail_with(&error, globals.traceback)),
            };
            let compute_aspects = match call_bool_or(spec, &invoked.kwargs, "compute_aspects", true)
            {
                Ok(value) => value,
                Err(error) => return Err(fail_with(&error, globals.traceback)),
            };
            let orb = match call_float_or(spec, &invoked.kwargs, "aspect_orb", 1.0) {
                Ok(value) => value,
                Err(error) => return Err(fail_with(&error, globals.traceback)),
            };
            let aspects = match call_opt_string_list(spec, &invoked.kwargs, "aspects") {
                Ok(value) => value,
                Err(error) => return Err(fail_with(&error, globals.traceback)),
            };
            let midpoints = match MidpointFactory::compute(
                subject,
                planets.as_deref(),
                compute_aspects,
                orb,
                aspects.as_deref(),
            ) {
                Ok(midpoints) => midpoints,
                Err(error) => return Err(fail_with(&error, globals.traceback)),
            };
            Ok(Product::plain(Model::Simple(SimpleModel::Midpoints(
                midpoints,
            ))))
        }
        "MidpointFactory.compute_active_midpoint_points" => {
            let pairs = match call_required_string_list(spec, &invoked.kwargs, "pair_names") {
                Ok(value) => value,
                Err(error) => return Err(fail_with(&error, globals.traceback)),
            };
            let points = match MidpointFactory::compute_active_midpoint_points(subject, &pairs) {
                Ok(points) => points,
                Err(error) => return Err(fail_with(&error, globals.traceback)),
            };
            Ok(Product::plain(Model::Simple(SimpleModel::Stars(points))))
        }
        "PrimaryDirectionsFactory.compute" => {
            let max_years = match call_float_or(spec, &invoked.kwargs, "max_years", 100.0) {
                Ok(value) => value,
                Err(error) => return Err(fail_with(&error, globals.traceback)),
            };
            let rate = match call_literal_or(spec, &invoked.kwargs, "rate_key", "ptolemy") {
                Ok(value) => value,
                Err(error) => return Err(fail_with(&error, globals.traceback)),
            };
            let rate_key = match RateKey::parse(rate.as_str()) {
                Ok(rate_key) => rate_key,
                Err(error) => return Err(fail_with(&error, globals.traceback)),
            };
            let aspects = match call_opt_string_list(spec, &invoked.kwargs, "aspects") {
                Ok(value) => value,
                Err(error) => return Err(fail_with(&error, globals.traceback)),
            };
            let directions = match compute_primary_directions(
                backend,
                subject,
                &PrimaryDirectionOptions {
                    max_years,
                    rate_key,
                    aspects,
                },
            ) {
                Ok(directions) => directions,
                Err(error) => return Err(fail_with(&error, globals.traceback)),
            };
            Ok(Product::plain(Model::Directions(directions)))
        }
        "PrimaryDirectionsFactory.compute_speculum" => {
            let speculum = match compute_primary_speculum(backend, subject) {
                Ok(speculum) => speculum,
                Err(error) => return Err(fail_with(&error, globals.traceback)),
            };
            Ok(Product::plain(Model::Speculum(speculum)))
        }
        "AstroCartographyFactory.compute" => {
            let step = match call_float_or(spec, &invoked.kwargs, "step", 1.0) {
                Ok(value) => value,
                Err(error) => return Err(fail_with(&error, globals.traceback)),
            };
            let tolerance = match call_opt_float(spec, &invoked.kwargs, "tolerance") {
                Ok(value) => value,
                Err(error) => return Err(fail_with(&error, globals.traceback)),
            };
            let band = match call_lat_range_or(spec, &invoked.kwargs, "lat_range", (-66.0, 66.0)) {
                Ok(value) => value,
                Err(error) => return Err(fail_with(&error, globals.traceback)),
            };
            let planets = match call_opt_string_list(spec, &invoked.kwargs, "planets") {
                Ok(value) => value,
                Err(error) => return Err(fail_with(&error, globals.traceback)),
            };
            let lines = match AstroCartographyFactory::compute(
                backend,
                subject,
                &AcgOptions {
                    step,
                    tolerance,
                    lat_range: band,
                    planets,
                },
            ) {
                Ok(lines) => lines,
                Err(error) => return Err(fail_with(&error, globals.traceback)),
            };
            Ok(Product::plain(Model::Search(SearchModel::Acg(lines))))
        }
        "PlanetaryNodesFactory.from_subject" => {
            let method = match call_literal_or(spec, &invoked.kwargs, "method", "mean") {
                Ok(value) => value,
                Err(error) => return Err(fail_with(&error, globals.traceback)),
            };
            let planets = match call_opt_string_list(spec, &invoked.kwargs, "planets") {
                Ok(value) => value,
                Err(error) => return Err(fail_with(&error, globals.traceback)),
            };
            let planet_refs: Option<Vec<&str>> = planets
                .as_deref()
                .map(|names| names.iter().map(String::as_str).collect());
            let model = match PlanetaryNodesFactory::from_subject(
                backend,
                subject,
                method.as_str(),
                planet_refs.as_deref(),
            ) {
                Ok(model) => model,
                Err(error) => return Err(fail_with(&error, globals.traceback)),
            };
            Ok(Product::plain(Model::Selected(SelectedModel::Nodes(model))))
        }
        "RelocatedChartFactory.relocate" => {
            let new_lat = match call_required_float(spec, &invoked.kwargs, "new_lat") {
                Ok(value) => value,
                Err(error) => return Err(fail_with(&error, globals.traceback)),
            };
            let new_lng = match call_required_float(spec, &invoked.kwargs, "new_lng") {
                Ok(value) => value,
                Err(error) => return Err(fail_with(&error, globals.traceback)),
            };
            let new_city = match call_literal_or(spec, &invoked.kwargs, "new_city", "Relocated") {
                Ok(value) => value,
                Err(error) => return Err(fail_with(&error, globals.traceback)),
            };
            let new_nation = match call_literal_or(spec, &invoked.kwargs, "new_nation", "") {
                Ok(value) => value,
                Err(error) => return Err(fail_with(&error, globals.traceback)),
            };
            let new_tz = match call_opt_string(spec, &invoked.kwargs, "new_tz_str") {
                Ok(value) => value,
                Err(error) => return Err(fail_with(&error, globals.traceback)),
            };
            let relocated = match relocate_subject(
                backend,
                subject,
                new_lat,
                new_lng,
                new_city.as_str(),
                Some(new_nation.as_str()),
                new_tz.as_deref(),
            ) {
                Ok(relocated) => relocated,
                Err(error) => return Err(fail_with(&error, globals.traceback)),
            };
            Ok(Product::plain(Model::Subject(relocated)))
        }
        "SolarArcFactory.compute" => {
            let target_iso = match call_opt_string(spec, &invoked.kwargs, "target_iso_utc_datetime")
            {
                Ok(value) => value,
                Err(error) => return Err(fail_with(&error, globals.traceback)),
            };
            let target_year = match call_opt_i32(spec, &invoked.kwargs, "target_year") {
                Ok(value) => value,
                Err(error) => return Err(fail_with(&error, globals.traceback)),
            };
            let points = match call_opt_string_list(spec, &invoked.kwargs, "active_points") {
                Ok(value) => value,
                Err(error) => return Err(fail_with(&error, globals.traceback)),
            };
            let compute_aspects = match call_bool_or(spec, &invoked.kwargs, "compute_aspects", true)
            {
                Ok(value) => value,
                Err(error) => return Err(fail_with(&error, globals.traceback)),
            };
            let orb = match call_float_or(spec, &invoked.kwargs, "aspect_orb", 3.0) {
                Ok(value) => value,
                Err(error) => return Err(fail_with(&error, globals.traceback)),
            };
            let aspects = match call_opt_string_list(spec, &invoked.kwargs, "aspects") {
                Ok(value) => value,
                Err(error) => return Err(fail_with(&error, globals.traceback)),
            };
            let adjustments =
                match call_point_orb_adjustments(spec, &invoked.kwargs, "point_orb_adjustments") {
                    Ok(value) => value,
                    Err(error) => return Err(fail_with(&error, globals.traceback)),
                };
            let strategy_name = match call_literal_or(
                spec,
                &invoked.kwargs,
                "point_orb_adjustment_strategy",
                "max_explicit",
            ) {
                Ok(value) => value,
                Err(error) => return Err(fail_with(&error, globals.traceback)),
            };
            let strategy = match OrbAdjustmentStrategy::parse(strategy_name.as_str()) {
                Ok(strategy) => strategy,
                Err(error) => return Err(fail_with(&error, globals.traceback)),
            };
            let model = match compute_solar_arc(
                backend,
                subject,
                target_iso.as_deref(),
                target_year,
                &SolarArcOptions {
                    active_points: points,
                    compute_aspects,
                    aspect_orb: orb,
                    aspects,
                    point_orb_adjustments: adjustments,
                    point_orb_adjustment_strategy: strategy,
                },
            ) {
                Ok(model) => model,
                Err(error) => return Err(fail_with(&error, globals.traceback)),
            };
            Ok(Product::plain(Model::Selected(SelectedModel::SolarArc(
                model,
            ))))
        }
        "SolarArcFactory.compute_directed_subject" => {
            let target_iso = match call_opt_string(spec, &invoked.kwargs, "target_iso_utc_datetime")
            {
                Ok(value) => value,
                Err(error) => return Err(fail_with(&error, globals.traceback)),
            };
            let target_year = match call_opt_i32(spec, &invoked.kwargs, "target_year") {
                Ok(value) => value,
                Err(error) => return Err(fail_with(&error, globals.traceback)),
            };
            let directed = match compute_solar_directed_subject(
                backend,
                subject,
                target_iso.as_deref(),
                target_year,
            ) {
                Ok(directed) => directed,
                Err(error) => return Err(fail_with(&error, globals.traceback)),
            };
            Ok(Product::plain(Model::Subject(directed)))
        }
        "FixedStarDiscoveryFactory.find_prominent_stars" => {
            let orb = match call_float_or(spec, &invoked.kwargs, "orb", 1.0) {
                Ok(value) => value,
                Err(error) => return Err(fail_with(&error, globals.traceback)),
            };
            // Scan the canonical application inventory; only position requests
            // go to the selected engine, which can report unresolved names.
            let catalog = match backend.discovery_catalog() {
                Ok(catalog) => catalog,
                Err(error) => return Err(fail_with(&error, globals.traceback)),
            };
            let stars = match find_prominent_stars(subject, &catalog, backend, orb, profiles) {
                Ok(stars) => stars,
                Err(error) => return Err(fail_with(&error, globals.traceback)),
            };
            Ok(Product::plain(Model::Simple(SimpleModel::Stars(stars))))
        }
        _ => Err(fail_with(
            &KerykeionError::InternalError(format!("call target {spec} bypassed its result owner")),
            globals.traceback,
        )),
    }
}
