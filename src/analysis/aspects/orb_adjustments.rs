//! Typed per-point orb validation, wildcard lookup and combination.

use super::{
    AspectDiagnostic, AspectDiagnosticArguments, AspectDiagnosticLevel, OrbAdjustmentStrategy,
    PointOrbAdjustment,
};
use crate::foundation::error::Result;
use std::collections::HashMap;

fn finite(point: &str, aspect: Option<&str>, value: f64) -> Result<()> {
    if value.is_finite() {
        return Ok(());
    }
    let point = crate::foundation::utilities::python_repr_str(point);
    let slot = aspect.map_or_else(
        || format!("[{point}]"),
        |name| {
            format!(
                "[{point}][{}]",
                crate::foundation::utilities::python_repr_str(name)
            )
        },
    );
    Err(super::value_error(format!(
        "point_orb_adjustments{slot} must be a finite number, got {value}."
    )))
}

/// Validate one typed point entry in its declared order, emitting application warnings.
pub fn validate_entry(
    point: &str,
    value: &PointOrbAdjustment,
    diagnostics: Option<&dyn Fn(AspectDiagnostic) -> Result<()>>,
) -> Result<()> {
    let entries: Box<dyn Iterator<Item = (&str, f64)> + '_> = match value {
        PointOrbAdjustment::Scalar(value) => return finite(point, None, *value),
        PointOrbAdjustment::PerAspect(values) => {
            Box::new(values.iter().map(|(key, value)| (key.as_str(), *value)))
        }
        PointOrbAdjustment::OrderedPerAspect(values) => {
            Box::new(values.iter().map(|(key, value)| (key.as_str(), *value)))
        }
    };
    for (name, value) in entries {
        if name != super::ASPECT_ORB_WILDCARD && !super::is_known_aspect_name(name) {
            super::factory_settings::emit(
                diagnostics,
                AspectDiagnostic {
                    logger: "kerykeion.aspects.orb_utils",
                    level: AspectDiagnosticLevel::Warning,
                    message: format!(
                        "point_orb_adjustments[{}] has an unrecognized aspect name {}; it will never match a computed aspect. Check for a typo.",
                        crate::foundation::utilities::python_repr_str(point),
                        crate::foundation::utilities::python_repr_str(name)
                    ),
                    arguments: AspectDiagnosticArguments::None,
                },
            )?;
        }
        finite(point, Some(name), value)?;
    }
    Ok(())
}

/// Validate a table using optional original point-key order.
pub fn validate(
    table: Option<&HashMap<String, PointOrbAdjustment>>,
    order: Option<&[String]>,
    diagnostics: Option<&dyn Fn(AspectDiagnostic) -> Result<()>>,
) -> Result<()> {
    let Some(table) = table else { return Ok(()) };
    if let Some(order) = order {
        for point in order {
            if let Some(value) = table.get(point) {
                validate_entry(point, value, diagnostics)?;
            }
        }
    } else {
        for (point, value) in table {
            validate_entry(point, value, diagnostics)?;
        }
    }
    Ok(())
}

/// Whether any configured entry is aspect-keyed, including an empty mapping.
pub fn has_aspects(table: Option<&HashMap<String, PointOrbAdjustment>>) -> bool {
    table.is_some_and(|table| {
        table
            .values()
            .any(|value| !matches!(value, PointOrbAdjustment::Scalar(_)))
    })
}

/// Select one original ordered entry without converting or cloning its value.
pub fn lookup_ordered_index(entries: &[(String, f64)], aspect: Option<&str>) -> Option<usize> {
    aspect
        .and_then(|name| entries.iter().position(|(key, _)| key == name))
        .or_else(|| {
            entries
                .iter()
                .position(|(key, _)| key == super::ASPECT_ORB_WILDCARD)
        })
}

/// A selected scalar leaf and its original mapping key, when aspect-keyed.
#[derive(Clone, Copy, Debug)]
pub struct OrbLeaf<'a> {
    /// Additive orb adjustment in decimal degrees, including an explicit zero.
    pub value: f64,
    /// Matched aspect name or wildcard; `None` identifies a scalar point entry.
    pub aspect_key: Option<&'a str>,
}
/// Typed result projection preserves the selected input number's public type.
#[derive(Clone, Copy, Debug)]
pub enum OrbResolution<'a> {
    /// No adjustment applies: the table is absent or the strategy selects none.
    Zero,
    /// The selected explicit leaf retains its original mapping metadata.
    Explicit {
        /// Whether the selected leaf belongs to the second point in the pair.
        second: bool,
        /// Selected configured value, in decimal degrees.
        leaf: OrbLeaf<'a>,
    },
    /// Sum of the two point adjustments, treating an absent point entry as zero.
    Sum {
        /// Combined additive adjustment in decimal degrees.
        value: f64,
        /// First point's selected leaf, absent when no matching entry exists.
        first: Option<OrbLeaf<'a>>,
        /// Second point's selected leaf, absent when no matching entry exists.
        second: Option<OrbLeaf<'a>>,
    },
}
impl OrbResolution<'_> {
    /// Resolved additive delta in decimal degrees.
    pub fn value(self) -> f64 {
        match self {
            Self::Zero => 0.0,
            Self::Explicit { leaf, .. } => leaf.value,
            Self::Sum { value, .. } => value,
        }
    }
}
fn selected<'a>(
    value: Option<&'a PointOrbAdjustment>,
    aspect: Option<&str>,
) -> Option<OrbLeaf<'a>> {
    match value? {
        PointOrbAdjustment::Scalar(value) => Some(OrbLeaf {
            value: *value,
            aspect_key: None,
        }),
        PointOrbAdjustment::PerAspect(values) => aspect
            .and_then(|name| values.get_key_value(name))
            .or_else(|| values.get_key_value(super::ASPECT_ORB_WILDCARD))
            .map(|(key, value)| OrbLeaf {
                value: *value,
                aspect_key: Some(key),
            }),
        PointOrbAdjustment::OrderedPerAspect(values) => {
            lookup_ordered_index(values, aspect).map(|index| OrbLeaf {
                value: values[index].1,
                aspect_key: Some(&values[index].0),
            })
        }
    }
}
/// Look up an explicit aspect before its wildcard; missing remains distinct from zero.
pub fn lookup(value: Option<&PointOrbAdjustment>, aspect: Option<&str>) -> Option<f64> {
    selected(value, aspect).map(|leaf| leaf.value)
}

/// Resolve the chosen input leaf or sum once, without copying caller metadata.
pub fn resolve_projection<'a>(
    first: &str,
    second: &str,
    table: Option<&'a HashMap<String, PointOrbAdjustment>>,
    strategy: OrbAdjustmentStrategy,
    aspect: Option<&str>,
) -> Result<OrbResolution<'a>> {
    let Some(table) = table.filter(|table| !table.is_empty()) else {
        return Ok(OrbResolution::Zero);
    };
    if strategy == OrbAdjustmentStrategy::None_ {
        return Ok(OrbResolution::Zero);
    }
    let one = selected(table.get(first), aspect);
    let two = selected(table.get(second), aspect);
    for (point, leaf) in [(first, one), (second, two)] {
        if let Some(leaf) = leaf {
            finite(point, None, leaf.value)?
        }
    }
    match (one, two) {
        (None, None) => Ok(OrbResolution::Zero),
        (one, two) if strategy == OrbAdjustmentStrategy::Sum => {
            let value = one
                .map(|leaf| leaf.value)
                .filter(|value| *value != 0.0)
                .unwrap_or(0.0)
                + two
                    .map(|leaf| leaf.value)
                    .filter(|value| *value != 0.0)
                    .unwrap_or(0.0);
            if !value.is_finite() {
                return Err(super::value_error(format!(
                    "Combined point-orb adjustment for {} and {} must be finite.",
                    crate::foundation::utilities::python_repr_str(first),
                    crate::foundation::utilities::python_repr_str(second)
                )));
            }
            Ok(OrbResolution::Sum {
                value,
                first: one,
                second: two,
            })
        }
        (Some(one), Some(two)) => {
            let choose_first = match strategy {
                OrbAdjustmentStrategy::MaxExplicit => one.value > two.value,
                OrbAdjustmentStrategy::MinExplicit => one.value < two.value,
                _ => false,
            };
            Ok(OrbResolution::Explicit {
                second: !choose_first,
                leaf: if choose_first { one } else { two },
            })
        }
        (Some(leaf), None) => Ok(OrbResolution::Explicit {
            second: false,
            leaf,
        }),
        (None, Some(leaf)) => Ok(OrbResolution::Explicit { second: true, leaf }),
    }
}
/// Preserve ordinary integer sums when both nonzero input leaves were integers.
/// Missing or zero operands select the floating zero used by the public rule.
pub fn integer_sum(first: Option<i64>, second: Option<i64>) -> Result<Option<i64>> {
    match (first, second) {
        (Some(first), Some(second)) if first != 0 && second != 0 => {
            first.checked_add(second).map(Some).ok_or_else(|| {
                crate::KerykeionError::NumericalOverflow(
                    "point-orb integer sum exceeds signed i64 capacity".into(),
                )
            })
        }
        _ => Ok(None),
    }
}
/// Resolve one pair, checking selected leaves and finite sum overflow.
pub fn resolve_pair(
    first: &str,
    second: &str,
    table: Option<&HashMap<String, PointOrbAdjustment>>,
    strategy: OrbAdjustmentStrategy,
    aspect: Option<&str>,
) -> Result<f64> {
    resolve_projection(first, second, table, strategy, aspect).map(OrbResolution::value)
}

/// Resolve requested aspect names in input order, including duplicate names.
pub fn resolve_ordered_aspects(
    first: &str,
    second: &str,
    table: Option<&HashMap<String, PointOrbAdjustment>>,
    strategy: OrbAdjustmentStrategy,
    names: &[String],
) -> Result<Vec<(String, f64)>> {
    if names.is_empty() {
        resolve_pair(first, second, table, strategy, None)?;
    }
    names
        .iter()
        .map(|name| {
            Ok((
                name.clone(),
                resolve_pair(first, second, table, strategy, Some(name))?,
            ))
        })
        .collect()
}

/// Resolve requested names, retaining the scalar empty-list validation behavior.
pub fn resolve_aspects(
    first: &str,
    second: &str,
    table: Option<&HashMap<String, PointOrbAdjustment>>,
    strategy: OrbAdjustmentStrategy,
    names: &[String],
) -> Result<HashMap<String, f64>> {
    Ok(
        resolve_ordered_aspects(first, second, table, strategy, names)?
            .into_iter()
            .collect(),
    )
}
