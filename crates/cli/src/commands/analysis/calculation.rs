//! Compute analysis payloads from parsed arguments and borrowed command services.

use super::{AnalysisFlags, opt_number, parse_aspects_opt, split_csv_opt};
use crate::call::{cli_analysis, cli_handlers::active_aspects};
use crate::{CliBackend, KerykeionError, Outcome, cast_stored_subject, fail_with};
use kerykeion_core::analysis::aspects::{
    ActiveAspectConfig, AspectOptions, dual_chart_aspects, dual_chart_declination_aspects,
    single_chart_aspects, single_chart_declination_aspects,
};
use kerykeion_core::analysis::dominants::{
    DominantMethod, DominantSelection, DominantsConfig, DominantsFactory,
};
use kerykeion_core::analysis::relationship::{
    RelationshipScoreFactoryV1, ScoreVersion, v2::score_subjects,
};
use kerykeion_core::foundation::json::Value as WeightDocument;
use kerykeion_core::sky::moon_phase::MoonPhaseDetailsFactory;
use kerykeion_core::subjects::chart_data::DistributionMethod;
use std::collections::HashMap;
use std::path::Path;

use super::model::Model;

pub(super) enum Calculation {
    Aspects { axis: Option<f64>, orb: Option<f64> },
    Dominants,
    Moon { precision: i64 },
    Relationship { axis: Option<f64> },
}

pub(super) struct AnalysisArgs<'a> {
    pub(super) flags: &'a AnalysisFlags,
    pub(super) calculation: Calculation,
}

pub(super) struct AnalysisServices<'a, 'output> {
    pub(super) backend: &'a CliBackend,
    pub(super) profiles: &'a crate::profiles::StoredProfiles<'output>,
    pub(super) store: &'a Path,
    pub(super) traceback: bool,
}

impl AnalysisServices<'_, '_> {
    fn error(&self, error: KerykeionError) -> Outcome {
        fail_with(&error, self.traceback)
    }

    fn subject(
        &self,
        spec: Option<&str>,
        command: &str,
        flag: &str,
    ) -> Result<crate::Subject, Outcome> {
        cast_stored_subject(
            self.profiles,
            self.backend,
            self.store,
            spec,
            command,
            flag,
            self.traceback,
        )
    }
}

pub(super) fn run(
    args: AnalysisArgs<'_>,
    services: &AnalysisServices<'_, '_>,
) -> Result<Model, Outcome> {
    let AnalysisArgs { flags, calculation } = args;
    match calculation {
        Calculation::Aspects { axis, orb } => aspects(flags, axis, orb, services),
        Calculation::Dominants => dominants(flags, services),
        Calculation::Moon { precision } => {
            let subject = services.subject(flags.profile.as_deref(), "moon", "-s")?;
            MoonPhaseDetailsFactory::from_subject(
                services.backend,
                &subject,
                flags.using_default_location,
                precision,
            )
            .map(Model::Moon)
            .map_err(|error| services.error(error))
        }
        Calculation::Relationship { axis } => relationship(flags, axis, services),
    }
}

pub(super) fn aspect_options(
    flags: &AnalysisFlags,
    traceback: bool,
) -> Result<Calculation, Outcome> {
    let axis = opt_number(
        flags.axis_orb_limit.as_deref(),
        "--axis-orb-limit",
        traceback,
    )?;
    let orb = opt_number(flags.orb.as_deref(), "--orb", traceback)?;
    Ok(Calculation::Aspects { axis, orb })
}

fn aspects(
    flags: &AnalysisFlags,
    axis: Option<f64>,
    orb: Option<f64>,
    services: &AnalysisServices<'_, '_>,
) -> Result<Model, Outcome> {
    let first = services.subject(flags.profile.as_deref(), "aspects", "-s")?;
    let second = flags
        .subject2
        .as_deref()
        .filter(|value| !value.is_empty())
        .map(|value| services.subject(Some(value), "aspects", "-S"))
        .transpose()?;
    let points = split_csv_opt(&flags.planets);
    if flags.declinations {
        let supplied = (!flags.aspects.is_empty()).then_some(flags.aspects.as_slice());
        cli_analysis::check_declination_exclusions(supplied, axis)
            .map_err(|error| services.error(error))?;
        let orb = orb.unwrap_or(1.0);
        let result = if let Some(second) = &second {
            dual_chart_declination_aspects(&first, second, points.as_deref(), orb)
        } else {
            single_chart_declination_aspects(&first, points.as_deref(), orb)
        };
        return result
            .map(Model::Declination)
            .map_err(|error| services.error(error));
    }
    cli_analysis::check_ecliptic_orb(orb).map_err(|error| services.error(error))?;
    cli_analysis::check_axis_orb_limit(axis).map_err(|error| services.error(error))?;
    let parsed = parse_aspects_opt(&flags.aspects, services.traceback)?;
    let aspects = active_aspects(parsed.as_deref()).map_err(|error| services.error(error))?;
    let options = AspectOptions {
        active_points: points,
        axis_orb_limit: axis,
        active_aspects: aspects.map(|values| {
            values
                .into_iter()
                .map(|value| ActiveAspectConfig {
                    name: value.name,
                    orb: value.orb,
                })
                .collect()
        }),
        ..AspectOptions::default()
    };
    let result = if let Some(second) = &second {
        dual_chart_aspects(&first, second, &options, false, false).map(Model::Dual)
    } else {
        single_chart_aspects(&first, &options).map(Model::Single)
    };
    result.map_err(|error| services.error(error))
}

fn dominants(flags: &AnalysisFlags, services: &AnalysisServices<'_, '_>) -> Result<Model, Outcome> {
    let subject = services.subject(flags.profile.as_deref(), "dominants", "-s")?;
    let points = split_csv_opt(&flags.planets);
    let chosen = cli_analysis::resolve_dominants_method(flags.method.as_deref())
        .map_err(|error| services.error(error))?;
    let weights = flags
        .custom_weights
        .as_deref()
        .map(cli_analysis::decode_weight_object)
        .transpose()
        .map_err(|error| services.error(error))?;
    let mut config = DominantsConfig::new();
    config.active_points = points;
    config.include_accidental_dignities |= flags.accidental_dignities;
    config.include_score_breakdown |= flags.score_breakdown;
    if let Some(distribution) = flags.distribution_method.as_deref() {
        config.distribution_method =
            DistributionMethod::parse(distribution).map_err(|error| services.error(error))?;
    }
    let method = chosen
        .map(DominantMethod::parse)
        .transpose()
        .map_err(|error| services.error(error))?
        .unwrap_or(DominantMethod::Modern);
    if let Some(weights) = weights {
        config.custom_weights =
            Some(numeric_weights(weights).map_err(|error| services.error(error))?);
    }
    DominantsFactory::from_subject(&subject, DominantSelection::Method(method), &config, None)
        .map(Model::Dominants)
        .map_err(|error| services.error(error))
}

fn numeric_weights(document: WeightDocument) -> kerykeion_core::Result<HashMap<String, f64>> {
    let WeightDocument::Object(entries) = document else {
        return Err(KerykeionError::InternalError(
            "native analysis adapter: expected admitted JSON object".into(),
        ));
    };
    let mut weights = HashMap::with_capacity(entries.len());
    for (key, value) in entries {
        let Some(weight) = value.as_f64() else {
            let value = value
                .value()
                .map_err(|error| KerykeionError::InvalidConfiguration(error.to_string()))?;
            return Err(KerykeionError::InvalidConfiguration(format!(
                "invalid input at custom_weights.{key}: expected a number, got {value}"
            )));
        };
        weights.insert(key, weight);
    }
    Ok(weights)
}

fn relationship(
    flags: &AnalysisFlags,
    axis: Option<f64>,
    services: &AnalysisServices<'_, '_>,
) -> Result<Model, Outcome> {
    let version = ScoreVersion::parse(flags.score_version.as_deref().unwrap_or("v2"))
        .map_err(|error| services.error(error))?;
    let first = services.subject(flags.profile.as_deref(), "relationship-score", "-s")?;
    let second = services.subject(flags.subject2.as_deref(), "relationship-score", "-S")?;
    let score = match version {
        ScoreVersion::V1 => {
            RelationshipScoreFactoryV1::new(&first, &second, !flags.all_aspects, axis)
                .map(|factory| factory.into_prepared())
                .and_then(|prepared| prepared.score(&first, &second))
        }
        ScoreVersion::V2 => {
            if flags.all_aspects || axis.is_some() {
                return Err(services.error(KerykeionError::InvalidConfiguration(
                    "--all-aspects and --axis-orb-limit require --score-version v1.".into(),
                )));
            }
            score_subjects(&first, &second, version)
        }
    };
    score
        .map(Model::Relationship)
        .map_err(|error| services.error(error))
}
