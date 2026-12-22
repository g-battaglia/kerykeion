//! Typed aspect settings and relevance filtering.

/// Original warning format for ignored declination-only active names.
const DECLINATION_WARNING: &str = "Declination aspects %s are not handled by the longitudinal aspect methods and were ignored; use single_chart_declination_aspects() / dual_chart_declination_aspects() instead.";
/// Original warning format for other names absent from the base settings.
const UNKNOWN_WARNING: &str =
    "Unknown active aspect names %s are not present in the chart aspect settings and were ignored.";
/// Original relevance-filter debug message.
const FILTER_DEBUG: &str = "Calculating relevant aspects by filtering orbs...";
/// Original positive-axis-limit refusal text.
const AXIS_LIMIT_ERROR: &str = "axis_orb_limit must be a positive number when provided";

use super::{
    AXIAL_POINTS, ActiveAspectConfig, Aspect, AspectDiagnostic, AspectDiagnosticArguments,
    AspectDiagnosticLevel, AspectSetting, AspectSettingDef, CHART_ASPECT_SETTINGS,
};
use crate::foundation::error::{KerykeionError, Result};
use std::collections::HashSet;

pub(super) fn emit(
    diagnostics: Option<&dyn Fn(AspectDiagnostic) -> Result<()>>,
    record: AspectDiagnostic,
) -> Result<()> {
    if let Some(sink) = diagnostics {
        return sink(record);
    }
    let text = match &record.arguments {
        AspectDiagnosticArguments::None => record.message.clone(),
        AspectDiagnosticArguments::Name(name) => record.message.replacen(
            "%r",
            &crate::foundation::utilities::python_repr_str(name),
            1,
        ),
        AspectDiagnosticArguments::Names(names) => {
            record.message.replacen("%s", &format!("{names:?}"), 1)
        }
    };
    match record.level {
        AspectDiagnosticLevel::Debug => log::debug!("{text}"),
        AspectDiagnosticLevel::Warning => log::warn!("{text}"),
    }
    Ok(())
}

pub(super) fn update(
    base: &[AspectSettingDef],
    active: &[ActiveAspectConfig],
) -> Vec<AspectSetting> {
    update_with_diagnostics(base, active, None)
        .expect("settings without a diagnostic callback cannot fail")
}

pub(super) fn update_with_diagnostics(
    base: &[AspectSettingDef],
    active: &[ActiveAspectConfig],
    diagnostics: Option<&dyn Fn(AspectDiagnostic) -> Result<()>>,
) -> Result<Vec<AspectSetting>> {
    let rows: Vec<_> = base
        .iter()
        .map(|row| AspectSetting {
            degree: row.degree,
            name: row.name.into(),
            orb: 0.0,
        })
        .collect();
    update_rows(&rows, active, diagnostics)
}

pub(super) fn update_rows(
    base: &[AspectSetting],
    active: &[ActiveAspectConfig],
    diagnostics: Option<&dyn Fn(AspectDiagnostic) -> Result<()>>,
) -> Result<Vec<AspectSetting>> {
    let result = base
        .iter()
        .filter_map(|setting| {
            active
                .iter()
                .find(|entry| entry.name == setting.name)
                .map(|entry| AspectSetting {
                    degree: setting.degree,
                    name: setting.name.clone(),
                    orb: entry.orb,
                })
        })
        .collect();
    let mut seen = HashSet::new();
    let unknown: Vec<_> = active
        .iter()
        .filter(|entry| seen.insert(entry.name.as_str()))
        .filter(|entry| !base.iter().any(|setting| setting.name == entry.name))
        .map(|entry| entry.name.clone())
        .collect();
    for (declination, message) in [(true, DECLINATION_WARNING), (false, UNKNOWN_WARNING)] {
        let names: Vec<_> = unknown
            .iter()
            .filter(|name| matches!(name.as_str(), "parallel" | "contra-parallel") == declination)
            .cloned()
            .collect();
        if !names.is_empty() {
            emit(
                diagnostics,
                AspectDiagnostic {
                    logger: "kerykeion.aspects.factory",
                    level: AspectDiagnosticLevel::Warning,
                    message: message.into(),
                    arguments: AspectDiagnosticArguments::Names(names),
                },
            )?;
        }
    }
    Ok(result)
}

pub(super) fn computed(active: &[ActiveAspectConfig]) -> Vec<ActiveAspectConfig> {
    active
        .iter()
        .filter(|entry| {
            CHART_ASPECT_SETTINGS
                .iter()
                .any(|base| base.name == entry.name)
        })
        .cloned()
        .collect()
}

pub(super) fn filter(all: Vec<Aspect>, limit: Option<f64>) -> Result<Vec<Aspect>> {
    filter_with_diagnostics(all, limit, None)
}

pub(super) fn filter_with_diagnostics(
    all: Vec<Aspect>,
    limit: Option<f64>,
    diagnostics: Option<&dyn Fn(AspectDiagnostic) -> Result<()>>,
) -> Result<Vec<Aspect>> {
    filter_with_axes(
        all,
        limit,
        &AXIAL_POINTS
            .iter()
            .map(|name| (*name).into())
            .collect::<Vec<_>>(),
        diagnostics,
    )
}

pub(super) fn filter_with_axes(
    all: Vec<Aspect>,
    limit: Option<f64>,
    axes: &[String],
    diagnostics: Option<&dyn Fn(AspectDiagnostic) -> Result<()>>,
) -> Result<Vec<Aspect>> {
    emit(
        diagnostics,
        AspectDiagnostic {
            logger: "kerykeion.aspects.factory",
            level: AspectDiagnosticLevel::Debug,
            message: FILTER_DEBUG.into(),
            arguments: AspectDiagnosticArguments::None,
        },
    )?;
    let Some(limit) = limit else { return Ok(all) };
    if !limit.is_finite() || limit <= 0.0 {
        return Err(KerykeionError::InvalidConfiguration(
            AXIS_LIMIT_ERROR.into(),
        ));
    }
    Ok(all
        .into_iter()
        .filter(|aspect| {
            !(axes.contains(&aspect.p1_name) || axes.contains(&aspect.p2_name))
                || aspect.orbit.abs() < limit
        })
        .collect())
}
