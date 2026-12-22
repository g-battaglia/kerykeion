//! Typed chart assembly using the shared aspect, distribution and analysis kernels.

use std::borrow::Cow;

use super::{
    ANGULARITY_ORB_DEGREES, AspectOptions, AstrologicalPoint, ChartData, ChartDataOptions,
    ChartDataServices, ChartSubjectRef, ChartType, DEFAULT_ACTIVE_ASPECTS, DualChartData,
    ElementDistribution, HashMap, HouseComparison, HouseComparisonFactory, KerykeionError,
    PREDICTIVE_ACTIVE_ASPECTS, QualityDistribution, RelationshipScore, RelationshipScoreFactory,
    Result, STELLIUM_MIN_POINTS, SingleChartData, SingleChartInput, SingleChartSubjectKind,
    SubjectRef, WeightLookup, compute_angularities, compute_stelliums, configs_from_static,
    default_natal_adjustments, distribute_percentages_to_100, distribution, subject_point_filter,
};
use crate::analysis::relationship::RelationshipScoreModelValidator;

/// Optional caller services for one chart. The default uses the native kernels.
#[derive(Clone, Copy, Default)]
pub(super) struct Context<'a> {
    /// Captured settings and callbacks, used in the order of the calculation.
    pub(super) services: Option<&'a ChartDataServices<'a>>,
    /// Prepared point weights, when the caller supplied the distribution table.
    pub(super) weights: Option<&'a WeightLookup>,
    /// Binding validation for a V1 label outside the native vocabulary.
    pub(super) validate_score: Option<&'a RelationshipScoreModelValidator<'a>>,
}

impl<'a> Context<'a> {
    /// Capture the three binding inputs together for owned and borrowed charts.
    pub(super) fn binding(
        services: &'a ChartDataServices<'a>,
        weights: &'a WeightLookup,
        validate_score: &'a RelationshipScoreModelValidator<'a>,
    ) -> Self {
        Self {
            services: Some(services),
            weights: Some(weights),
            validate_score: Some(validate_score),
        }
    }

    /// Prepare defaults only when counting begins, without copying a supplied table.
    fn distribution_weights(self, options: &ChartDataOptions) -> Cow<'a, WeightLookup> {
        match self.weights {
            Some(weights) => Cow::Borrowed(weights),
            None => Cow::Owned(distribution::prepare(
                options.distribution_method,
                options.custom_weights.as_ref(),
            )),
        }
    }
}

/// Admit both roles before invoking any child service, returning the required partner.
fn validate_dual<'a>(
    kind: ChartType,
    first: ChartSubjectRef<'_>,
    second: Option<ChartSubjectRef<'a>>,
) -> Result<ChartSubjectRef<'a>> {
    let error = |message: &str| Err(KerykeionError::ApplicationError(message.to_owned()));
    if !kind.is_dual() {
        return error("a dual-wheel calculation requires a dual chart type");
    }
    let Some(second) = second else {
        return error(&format!("Second subject is required for {kind} charts."));
    };
    match kind {
        ChartType::DualReturnChart if !matches!(second, ChartSubjectRef::Return(_)) => error(
            "Second subject must be a PlanetReturnModel for DualReturnChart charts. Build it with PlanetaryReturnFactory (e.g. next_return_from_date).",
        ),
        ChartType::Progression if !matches!(first, ChartSubjectRef::Dated(_)) => {
            error("First subject must be an AstrologicalSubjectModel for Progression charts.")
        }
        ChartType::Progression if !matches!(second, ChartSubjectRef::Dated(_)) => {
            error("Second subject must be an AstrologicalSubjectModel for Progression charts.")
        }
        _ => Ok(second),
    }
}

/// Resolve actual tracking names without changing caller or subject ordering.
fn effective_points(
    first: SubjectRef<'_>,
    second: Option<SubjectRef<'_>>,
    active: Option<&[String]>,
) -> Vec<String> {
    let names = |subject: SubjectRef<'_>| {
        subject
            .active_points()
            .iter()
            .map(|point| point.as_str().to_owned())
            .collect::<Vec<_>>()
    };
    let own = names(first);
    let effective = match active {
        Some(active) => crate::analysis::aspects::find_common_active_points(active, &own),
        None => own,
    };
    match second {
        Some(second) => {
            crate::analysis::aspects::find_common_active_points(&effective, &names(second))
        }
        None => effective,
    }
}

/// Canonical settings determine counting order; tracking order remains separate.
fn distribution_names(points: &[String]) -> Vec<String> {
    crate::configuration::chart_settings::default_celestial_point_names()
        .filter(|name| points.iter().any(|point| point.as_str() == *name))
        .map(str::to_lowercase)
        .collect()
}

/// Allocate percentages after the original left-associated total guard.
fn percentages(totals: &[(String, f64)], sum_order: &[&str]) -> Result<HashMap<String, i64>> {
    let value = |key: &str| {
        totals
            .iter()
            .find(|(name, _)| name == key)
            .map_or(0.0, |(_, value)| *value)
    };
    let mut total = value(sum_order[0]);
    for key in &sum_order[1..] {
        total += value(key);
    }
    if total > 0.0 {
        distribute_percentages_to_100(
            &totals
                .iter()
                .map(|(key, value)| (key.as_str(), *value))
                .collect::<Vec<_>>(),
        )
    } else {
        Ok(totals.iter().map(|(key, _)| (key.clone(), 0)).collect())
    }
}

/// Count through the existing distribution owner, then construct its typed models.
fn distributions(
    kind: ChartType,
    first: ChartSubjectRef<'_>,
    second: Option<ChartSubjectRef<'_>>,
    effective: &[String],
    options: &ChartDataOptions,
    weights: &WeightLookup,
) -> Result<(ElementDistribution, QualityDistribution)> {
    let names = if kind == ChartType::Synastry {
        distribution_names(effective)
    } else {
        let primary = effective_points(first.fields(), None, options.active_points.as_deref());
        distribution_names(&primary)
    };
    let count = |quality| {
        let first_totals = distribution::count(first.fields(), &names, weights, true, quality);
        match (kind, first, second) {
            (
                ChartType::Synastry,
                ChartSubjectRef::Dated(_),
                Some(ChartSubjectRef::Dated(second)),
            ) => {
                let second_totals =
                    distribution::count(second.into(), &names, weights, true, quality);
                distribution::combine(first_totals, second_totals, false)
            }
            _ => first_totals,
        }
    };
    distribution_models(count(false), count(true))
}

/// Convert ordered element and quality totals to their public percentage models.
fn distribution_models(
    elements: Vec<(String, f64)>,
    qualities: Vec<(String, f64)>,
) -> Result<(ElementDistribution, QualityDistribution)> {
    let element_percentages = percentages(&elements, &["fire", "water", "earth", "air"])?;
    let quality_percentages = percentages(&qualities, &["cardinal", "fixed", "mutable"])?;
    let total = |totals: &[(String, f64)], key: &str| {
        totals
            .iter()
            .find(|(name, _)| name == key)
            .map_or(0.0, |(_, value)| *value)
    };
    let share =
        |percentages: &HashMap<String, i64>, key: &str| percentages.get(key).copied().unwrap_or(0);
    Ok((
        ElementDistribution {
            fire: total(&elements, "fire"),
            earth: total(&elements, "earth"),
            air: total(&elements, "air"),
            water: total(&elements, "water"),
            fire_percentage: share(&element_percentages, "fire"),
            earth_percentage: share(&element_percentages, "earth"),
            air_percentage: share(&element_percentages, "air"),
            water_percentage: share(&element_percentages, "water"),
        },
        QualityDistribution {
            cardinal: total(&qualities, "cardinal"),
            fixed: total(&qualities, "fixed"),
            mutable: total(&qualities, "mutable"),
            cardinal_percentage: share(&quality_percentages, "cardinal"),
            fixed_percentage: share(&quality_percentages, "fixed"),
            mutable_percentage: share(&quality_percentages, "mutable"),
        },
    ))
}

/// Optional dual analyses run after the primary aspects, before temperament counts.
fn comparisons(
    kind: ChartType,
    first: ChartSubjectRef<'_>,
    second: ChartSubjectRef<'_>,
    effective: &[String],
    options: &ChartDataOptions,
    context: Context<'_>,
) -> Result<(Option<HouseComparison>, Option<RelationshipScore>)> {
    let house_comparison = if options.include_house_comparison
        && matches!(first, ChartSubjectRef::Dated(_))
        && matches!(
            second,
            ChartSubjectRef::Dated(_) | ChartSubjectRef::Return(_)
        ) {
        Some(
            HouseComparisonFactory::new(
                first.fields(),
                second.fields(),
                Some(
                    effective
                        .iter()
                        .map(|name| AstrologicalPoint::parse(name))
                        .collect::<Result<_>>()?,
                ),
            )?
            .get_house_comparison()?,
        )
    } else {
        None
    };
    let relationship_score = if kind == ChartType::Synastry
        && options.include_relationship_score
        && matches!(first, ChartSubjectRef::Dated(_))
        && matches!(second, ChartSubjectRef::Dated(_))
    {
        if options.score_version == crate::analysis::relationship::ScoreVersion::V2 {
            Some(
                crate::analysis::relationship::RelationshipScoreFactoryV2::new(
                    first.fields(),
                    second.fields(),
                )?
                .into_relationship_score()?,
            )
        } else if first.fields().point(AstrologicalPoint::Sun).is_some()
            && second.fields().point(AstrologicalPoint::Sun).is_some()
        {
            Some(match context.services {
                Some(services) => RelationshipScoreFactory::with_aspect_services(
                    first.fields(),
                    second.fields(),
                    true,
                    options.axis_orb_limit,
                    services.score_aspects,
                    crate::analysis::relationship::RelationshipAspectServices {
                        settings: services.aspects,
                        geometry: services.geometry,
                        diagnostics: services.diagnostics,
                    },
                )?
                .score_with_model_validation(services.score_settings, context.validate_score)?,
                None => RelationshipScoreFactory::new(
                    first.fields(),
                    second.fields(),
                    true,
                    options.axis_orb_limit,
                )?
                .get_relationship_score()?,
            })
        } else {
            let message = "Skipping relationship_score: a partner subject has no Sun (a non-geocentric perspective excludes the center body). The score is a geocentric technique.";
            if let Some(services) = context.services {
                (services.diagnostics)(crate::analysis::aspects::AspectDiagnostic {
                    logger: "root",
                    level: crate::analysis::aspects::AspectDiagnosticLevel::Warning,
                    message: message.to_owned(),
                    arguments: crate::analysis::aspects::AspectDiagnosticArguments::None,
                })?;
            } else {
                log::warn!("{message}");
            }
            None
        }
    } else {
        None
    };
    Ok((house_comparison, relationship_score))
}

/// Install the explicit tracking list and select natal or predictive orb defaults.
fn aspect_options(
    kind: ChartType,
    effective: Vec<String>,
    options: &ChartDataOptions,
) -> AspectOptions {
    AspectOptions {
        active_points: Some(effective),
        active_aspects: Some(options.active_aspects.clone().unwrap_or_else(|| {
            configs_from_static(if kind.is_natal_family() {
                &DEFAULT_ACTIVE_ASPECTS
            } else {
                &PREDICTIVE_ACTIVE_ASPECTS
            })
        })),
        axis_orb_limit: options.axis_orb_limit,
        point_orb_adjustments: options
            .point_orb_adjustments
            .clone()
            .or_else(|| kind.is_natal_family().then(default_natal_adjustments))
            .filter(|adjustments| !adjustments.is_empty()),
        orb_strategy: options.orb_strategy,
        allow_cross_frame: false,
    }
}

/// Reject dual wheels and incompatible composite or return roles before analysis.
fn validate_single(kind: ChartType, role: SingleChartSubjectKind) -> Result<()> {
    let error = |message: &str| KerykeionError::ApplicationError(message.to_owned());
    if kind.is_dual() {
        return Err(error(
            "a single-wheel calculation requires a single chart type",
        ));
    }
    match kind {
        ChartType::Composite if role != SingleChartSubjectKind::Composite => {
            return Err(error(
                "First subject must be a CompositeSubjectModel for Composite charts.",
            ));
        }
        ChartType::SingleReturnChart if !matches!(role, SingleChartSubjectKind::Return(_)) => {
            return Err(error(
                "First subject must be a PlanetReturnModel for SingleReturnChart charts.",
            ));
        }
        _ => {}
    }
    Ok(())
}

/// Compute a borrowed single-wheel result through the existing shared kernels.
pub(super) fn single<'a>(
    kind: ChartType,
    first: SingleChartInput<'a>,
    second: Option<SubjectRef<'a>>,
    options: &ChartDataOptions,
    context: Context<'_>,
) -> Result<SingleChartData<SubjectRef<'a>>> {
    validate_single(kind, first.kind)?;
    let fields = first.fields;
    let effective = effective_points(fields, second, options.active_points.as_deref());
    let aspects = aspect_options(kind, effective, options);
    let computed = match context.services {
        Some(services) => crate::analysis::aspects::single_chart_aspects_with_settings(
            fields,
            &aspects,
            services.aspects,
            services.geometry,
            Some(services.diagnostics),
        )?,
        None => crate::analysis::aspects::single_chart_aspects_ref(fields, &aspects)?,
    };
    // A second operand narrows aspects only, never the primary distribution.
    let names = if second.is_some() {
        let primary = effective_points(fields, None, options.active_points.as_deref());
        distribution_names(&primary)
    } else {
        distribution_names(
            aspects
                .active_points
                .as_deref()
                .expect("explicit chart points"),
        )
    };
    let weights = context.distribution_weights(options);
    let count = |quality| distribution::count(fields, &names, &weights, true, quality);
    let (element_distribution, quality_distribution) =
        distribution_models(count(false), count(true))?;
    let filter = subject_point_filter(fields, options.active_points.as_deref());
    let angularities = compute_angularities(fields, ANGULARITY_ORB_DEGREES, filter.as_ref());
    let stelliums = compute_stelliums(fields, STELLIUM_MIN_POINTS, filter.as_ref());
    Ok(SingleChartData {
        chart_type: kind,
        subject: fields,
        aspects: computed.aspects,
        element_distribution,
        quality_distribution,
        angularities,
        stelliums,
        active_points: computed.active_points,
        active_aspects: computed.active_aspects,
        single_return_type: match first.kind {
            SingleChartSubjectKind::Return(kind) => Some(kind),
            _ => None,
        },
        composite_info: None,
    })
}

/// Attach owned subjects only after the borrowed calculation succeeds.
pub(super) fn assemble<'a>(
    kind: ChartType,
    first: ChartSubjectRef<'a>,
    second: Option<ChartSubjectRef<'a>>,
    options: &ChartDataOptions,
    context: Context<'_>,
) -> Result<ChartData> {
    if !kind.is_dual() {
        let value = single(
            kind,
            first.into(),
            second.map(ChartSubjectRef::fields),
            options,
            context,
        )?;
        return Ok(match first {
            ChartSubjectRef::Dated(subject) => {
                ChartData::Single(Box::new(value.map_subject(|_| subject.clone())))
            }
            _ => ChartData::CanonicalSingle(Box::new(value.map_subject(|_| first.to_owned()))),
        });
    }
    let value = dual(kind, first, second, options, context)?;
    match (value.first_subject, value.second_subject) {
        (ChartSubjectRef::Dated(first), ChartSubjectRef::Dated(second)) => Ok(ChartData::Dual(
            Box::new(value.map_subjects(|_| first.clone(), |_| second.clone())),
        )),
        _ => Ok(ChartData::CanonicalDual(Box::new(value.map_subjects(
            ChartSubjectRef::to_owned,
            ChartSubjectRef::to_owned,
        )))),
    }
}

/// Compute one dual chart over the original subjects. A consumer that owns
/// its subject models already can project the analysis without copying them.
pub(super) fn dual<'a>(
    kind: ChartType,
    first: ChartSubjectRef<'a>,
    second: Option<ChartSubjectRef<'a>>,
    options: &ChartDataOptions,
    context: Context<'_>,
) -> Result<DualChartData<ChartSubjectRef<'a>, ChartSubjectRef<'a>>> {
    let second = validate_dual(kind, first, second)?;
    let effective = effective_points(
        first.fields(),
        Some(second.fields()),
        options.active_points.as_deref(),
    );
    let aspects = aspect_options(kind, effective, options);
    let effective = aspects
        .active_points
        .as_deref()
        .expect("explicit chart points");
    let computed = match context.services {
        Some(services) => crate::analysis::aspects::dual_chart_aspects_with_settings(
            first.fields(),
            second.fields(),
            &aspects,
            crate::analysis::aspects::FixedAspectSubjects {
                first: true,
                second: kind == ChartType::Synastry,
            },
            services.aspects,
            services.geometry,
            Some(services.diagnostics),
        )?,
        None => crate::analysis::aspects::dual_chart_aspects_ref(
            first.fields(),
            second.fields(),
            &aspects,
            true,
            kind == ChartType::Synastry,
        )?,
    };
    let (house_comparison, relationship_score) =
        comparisons(kind, first, second, effective, options, context)?;
    let weights = context.distribution_weights(options);
    let (element_distribution, quality_distribution) =
        distributions(kind, first, Some(second), effective, options, &weights)?;
    let first_filter = if kind == ChartType::Synastry {
        Some(effective.iter().cloned().collect())
    } else {
        subject_point_filter(first.fields(), options.active_points.as_deref())
    };
    let first_subject_angularities = compute_angularities(
        first.fields(),
        ANGULARITY_ORB_DEGREES,
        first_filter.as_ref(),
    );
    let first_subject_stelliums =
        compute_stelliums(first.fields(), STELLIUM_MIN_POINTS, first_filter.as_ref());
    // The primary calculations have finished; synastry reuses the same set.
    let second_filter = if kind == ChartType::Synastry {
        first_filter
    } else {
        subject_point_filter(second.fields(), options.active_points.as_deref())
    };
    let second_subject_angularities = compute_angularities(
        second.fields(),
        ANGULARITY_ORB_DEGREES,
        second_filter.as_ref(),
    );
    let second_subject_stelliums =
        compute_stelliums(second.fields(), STELLIUM_MIN_POINTS, second_filter.as_ref());
    if matches!(second, ChartSubjectRef::Composite(_)) {
        return Err(KerykeionError::InvalidConfiguration(
            "DualChartDataModel second_subject requires a dated or return model".into(),
        ));
    }
    Ok(DualChartData {
        chart_type: kind,
        first_subject: first,
        second_subject: second,
        aspects: computed.aspects,
        house_comparison,
        relationship_score,
        element_distribution,
        quality_distribution,
        first_subject_angularities,
        first_subject_stelliums,
        second_subject_angularities,
        second_subject_stelliums,
        active_points: computed.active_points,
        active_aspects: computed.active_aspects,
        first_return_type: first.return_type(),
        second_return_type: second.return_type(),
    })
}

/// Use the built-in services and distribution defaults for the native factories.
pub(super) fn create<'a>(
    kind: ChartType,
    first: impl Into<ChartSubjectRef<'a>>,
    second: Option<ChartSubjectRef<'a>>,
    options: &ChartDataOptions,
) -> Result<ChartData> {
    assemble(kind, first.into(), second, options, Context::default())
}

#[cfg(test)]
mod tests {
    //! Guard catalog order independently of the caller's tracking order.

    use super::distribution_names;

    /// Reversed and repeated inputs still count each catalog entry once.
    #[test]
    fn distribution_names_keep_the_full_catalog_order() {
        let catalog = crate::configuration::chart_settings::default_celestial_points_settings();
        let mut requested = catalog
            .iter()
            .rev()
            .map(|point| point.name.clone())
            .collect::<Vec<_>>();
        requested.extend(["Sun".to_owned(), "Sirius".to_owned()]);
        let expected = catalog
            .iter()
            .map(|point| point.name.to_lowercase())
            .collect::<Vec<_>>();
        assert_eq!(expected.len(), 53);
        assert_eq!(distribution_names(&requested), expected);
        assert_eq!(
            distribution_names(&["Poseidon".into(), "Sun".into()]),
            ["sun", "poseidon"]
        );
    }
}
