//! Typed shortest arcs, angularities and classical-planet house groups.

use super::{Angularity, Stellium};
use crate::foundation::{models::SubjectRef, points::AstrologicalPoint};
use std::collections::HashSet;

const PLANETS: [AstrologicalPoint; 7] = [
    AstrologicalPoint::Sun,
    AstrologicalPoint::Moon,
    AstrologicalPoint::Mercury,
    AstrologicalPoint::Venus,
    AstrologicalPoint::Mars,
    AstrologicalPoint::Jupiter,
    AstrologicalPoint::Saturn,
];
const ANGLES: [AstrologicalPoint; 4] = [
    AstrologicalPoint::Ascendant,
    AstrologicalPoint::MediumCoeli,
    AstrologicalPoint::Descendant,
    AstrologicalPoint::ImumCoeli,
];

pub(super) fn angular_distance(first: f64, second: f64) -> f64 {
    let distance = (first - second).abs() % 360.0;
    if distance > 180.0 {
        360.0 - distance
    } else {
        distance
    }
}

pub(super) fn subject_point_filter<'a>(
    subject: impl Into<SubjectRef<'a>>,
    caller: Option<&[String]>,
) -> Option<HashSet<String>> {
    Some(
        subject
            .into()
            .active_points()
            .iter()
            .map(|point| point.as_str())
            .filter(|name| {
                caller.is_none_or(|caller| caller.iter().any(|value| value.as_str() == *name))
            })
            .map(str::to_owned)
            .collect(),
    )
}

pub(super) fn angularities<'a>(
    subject: impl Into<SubjectRef<'a>>,
    orb: f64,
    active: Option<&HashSet<String>>,
) -> Vec<Angularity> {
    let subject = subject.into();
    if !super::has_terrestrial_frame(subject) {
        return Vec::new();
    }
    let mut result = Vec::new();
    for name in PLANETS {
        let Some(point) = subject.point(name) else {
            continue;
        };
        if active.is_some_and(|active| !active.contains(&point.name)) {
            continue;
        }
        for name in ANGLES {
            let Some(angle) = subject.point(name) else {
                continue;
            };
            let distance = angular_distance(point.abs_pos, angle.abs_pos);
            if distance <= orb {
                result.push(Angularity {
                    point: point.name.clone(),
                    angle: angle.name.clone(),
                    distance: crate::foundation::numbers::round_half_even(distance, 4),
                });
            }
        }
    }
    result.sort_by(|first, second| {
        first
            .distance
            .partial_cmp(&second.distance)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    result
}

pub(super) fn stelliums<'a>(
    subject: impl Into<SubjectRef<'a>>,
    minimum: usize,
    active: Option<&HashSet<String>>,
) -> Vec<Stellium> {
    let subject = subject.into();
    if !super::has_terrestrial_frame(subject) {
        return Vec::new();
    }
    let mut houses: [Vec<String>; 12] = std::array::from_fn(|_| Vec::new());
    for name in PLANETS {
        let Some(point) = subject.point(name) else {
            continue;
        };
        let Some(house) = point.house else {
            continue;
        };
        if active.is_none_or(|active| active.contains(&point.name)) {
            houses[usize::from(house.number() - 1)].push(point.name.clone());
        }
    }
    let mut result = houses
        .into_iter()
        .enumerate()
        .filter(|(_, points)| !points.is_empty() && points.len() >= minimum)
        .map(|(index, points)| Stellium {
            house: (index + 1) as i64,
            points,
        })
        .collect::<Vec<_>>();
    result.sort_by(|first, second| {
        second
            .points
            .len()
            .cmp(&first.points.len())
            .then(first.house.cmp(&second.house))
    });
    result
}
