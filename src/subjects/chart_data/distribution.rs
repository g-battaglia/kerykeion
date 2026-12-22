//! Direct element/quality totals over borrowed canonical subject fields.

use super::{DistributionMethod, WeightLookup};
use crate::foundation::models::{ChartPoint, SubjectRef};
use std::collections::HashMap;

/// Normalize caller overrides once and merge the selected immutable defaults.
pub(super) fn prepare(
    method: DistributionMethod,
    custom: Option<&HashMap<String, f64>>,
) -> WeightLookup {
    prepare_with_defaults(method, custom, None)
}

pub(super) fn prepare_with_defaults(
    method: DistributionMethod,
    custom: Option<&HashMap<String, f64>>,
    defaults: Option<HashMap<String, f64>>,
) -> WeightLookup {
    let weighted = method == DistributionMethod::Weighted;
    let mut lookup: HashMap<String, f64> = if weighted {
        defaults.unwrap_or_else(|| {
            super::DEFAULT_WEIGHTED_POINT_WEIGHTS
                .iter()
                .map(|(name, value)| ((*name).to_owned(), *value))
                .collect()
        })
    } else {
        HashMap::new()
    };
    let mut fallback = if weighted {
        super::DEFAULT_WEIGHTED_FALLBACK
    } else {
        super::PURE_COUNT_FALLBACK
    };
    for (name, value) in custom.into_iter().flatten() {
        let name = name.to_lowercase();
        if name == super::DEFAULT_WEIGHT_OVERRIDE_KEY {
            fallback = *value;
        } else {
            lookup.insert(name, *value);
        }
    }
    WeightLookup {
        lookup,
        fallback,
        star_fallback: if weighted {
            super::FIXED_STAR_FALLBACK_WEIGHT
        } else {
            fallback
        },
    }
}

/// Borrow the declared ordinary point slot without creating a dated subject.
fn point<'a>(subject: SubjectRef<'a>, name: &str) -> Option<&'a ChartPoint> {
    match subject {
        SubjectRef::Dated(subject) => super::distribution_point(subject, name),
        SubjectRef::Base(subject) => super::distribution_point(subject, name),
    }
}

/// The sign map and output keys have the same canonical element/quality order.
fn groups(quality: bool) -> (&'static [&'static str; 12], &'static [&'static str]) {
    if quality {
        (&super::SIGN_TO_QUALITY, &super::QUALITY_KEYS)
    } else {
        (&super::SIGN_TO_ELEMENT, &super::ELEMENT_KEYS)
    }
}

/// Add each selected point, then fixed stars, in the original input order.
/// Missing points and sign indices outside the twelve signs contribute nothing.
pub(super) fn count(
    subject: SubjectRef<'_>,
    names: &[String],
    weights: &WeightLookup,
    include: bool,
    quality: bool,
) -> Vec<(String, f64)> {
    let ordinary = names.iter().filter_map(|name| {
        point(subject, name).map(|point| (name.as_str(), i64::from(point.sign_num)))
    });
    let stars = subject
        .fixed_stars()
        .iter()
        .filter(move |_| include)
        .map(|point| (point.name.as_str(), i64::from(point.sign_num)));
    count_points(ordinary, stars, weights, quality)
}

pub(super) fn count_points<'a>(
    ordinary: impl Iterator<Item = (&'a str, i64)>,
    stars: impl Iterator<Item = (&'a str, i64)>,
    weights: &WeightLookup,
    quality: bool,
) -> Vec<(String, f64)> {
    let (signs, keys) = groups(quality);
    let mut totals: Vec<(String, f64)> = keys.iter().map(|key| ((*key).into(), 0.0)).collect();
    let mut accumulate = |sign, name: &str, fallback| {
        if let Some(group) = usize::try_from(sign)
            .ok()
            .and_then(|index| signs.get(index))
        {
            let total = &mut totals
                .iter_mut()
                .find(|(key, _)| key.as_str() == *group)
                .expect("each sign maps to a declared distribution group")
                .1;
            *total += weights.lookup.get(name).copied().unwrap_or(fallback);
        }
    };
    for (name, sign) in ordinary {
        accumulate(sign, name, weights.fallback);
    }
    for (name, sign) in stars {
        let name = crate::sky::fixed_stars::star_slug(name).to_lowercase();
        accumulate(sign, &name, weights.star_fallback);
    }
    totals
}

/// Calculate dimensionless point-weight totals in the public map shape.
pub(super) fn calculate<'a>(
    subject: impl Into<SubjectRef<'a>>,
    names: &[String],
    method: DistributionMethod,
    custom: Option<&HashMap<String, f64>>,
    include: bool,
    quality: bool,
) -> HashMap<String, f64> {
    calculate_ordered(subject, names, method, custom, include, quality)
        .into_iter()
        .collect()
}

/// Keep canonical output group order while reading each borrowed point once.
pub(super) fn calculate_ordered<'a>(
    subject: impl Into<SubjectRef<'a>>,
    names: &[String],
    method: DistributionMethod,
    custom: Option<&HashMap<String, f64>>,
    include: bool,
    quality: bool,
) -> Vec<(String, f64)> {
    let names: Vec<String> = names.iter().map(|name| name.to_lowercase()).collect();
    let weights = prepare(method, custom);
    count(subject.into(), &names, &weights, include, quality)
}

/// Add partners' group totals before the existing ordered compensated sum.
/// Percentages preserve the operation order `combined / total * 100`; an exact
/// zero total returns positive float zeros, with no change to the raw totals.
pub(super) fn synastry_ordered<'a>(
    subjects: [SubjectRef<'a>; 2],
    names: &[String],
    method: DistributionMethod,
    custom: Option<&HashMap<String, f64>>,
    include: bool,
    percentages: bool,
    quality: bool,
) -> Vec<(String, f64)> {
    let names: Vec<String> = names.iter().map(|name| name.to_lowercase()).collect();
    let weights = prepare(method, custom);
    let [first, second] =
        subjects.map(|subject| count(subject, &names, &weights, include, quality));
    combine(first, second, percentages)
}

pub(super) fn combine(
    first: Vec<(String, f64)>,
    second: Vec<(String, f64)>,
    percentages: bool,
) -> Vec<(String, f64)> {
    let mut combined: Vec<(String, f64)> = first
        .into_iter()
        .zip(second)
        .map(|((key, first), (_, second))| (key, first + second))
        .collect();
    let total =
        crate::foundation::numbers::compensated_sum(combined.iter().map(|(_, value)| *value));
    if percentages {
        for (_, value) in &mut combined {
            *value = if total == 0.0 {
                0.0
            } else {
                *value / total * 100.0
            };
        }
    }
    combined
}
