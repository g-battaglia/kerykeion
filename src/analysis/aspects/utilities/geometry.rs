//! Typed scalar aspect geometry and movement.

use crate::analysis::aspects::{
    AspectHit, AspectMovement, AspectSetting, CELESTIAL_POINT_IDS, MOVEMENT_DT_DAYS,
    MOVEMENT_ORB_EPSILON, MOVEMENT_SPEED_EPSILON,
};
use crate::foundation::error::Result;
use std::collections::HashMap;

pub(in crate::analysis::aspects) fn hit(
    distance: f64,
    settings: &[AspectSetting],
    delta: impl Fn(&str) -> f64,
) -> AspectHit {
    let mut best: Option<(&AspectSetting, f64)> = None;
    for setting in settings {
        let sum = setting.orb + delta(&setting.name);
        let orb = if sum > 0.0 { sum } else { 0.0 };
        let deviation = (distance - f64::from(setting.degree)).abs();
        if deviation <= orb && best.is_none_or(|(_, old)| deviation < old) {
            best = Some((setting, deviation));
        }
    }
    let degree = best.map_or(0, |(setting, _)| setting.degree);
    let orbit = (distance - f64::from(degree)).abs();
    AspectHit {
        verdict: best.is_some(),
        name: best.map(|(setting, _)| setting.name.clone()),
        orbit,
        distance: orbit,
        aspect_degrees: degree,
        diff: distance,
    }
}

pub(in crate::analysis::aspects) fn from_points(
    settings: &[AspectSetting],
    first: f64,
    second: f64,
    extra: &HashMap<String, f64>,
) -> AspectHit {
    hit(
        crate::analysis::aspects::separation(first, second),
        settings,
        |name| extra.get(name).copied().unwrap_or(0.0),
    )
}
pub(in crate::analysis::aspects) fn scalar_points(
    settings: &[AspectSetting],
    first: f64,
    second: f64,
    extra: f64,
) -> AspectHit {
    hit(
        crate::analysis::aspects::separation(first, second),
        settings,
        |_| extra,
    )
}

pub(in crate::analysis::aspects) fn movement_with_geometry(
    first: f64,
    second: f64,
    aspect: f64,
    first_speed: Option<f64>,
    second_speed: Option<f64>,
    geometry: &dyn Fn(f64, f64) -> Result<f64>,
) -> Result<AspectMovement> {
    movement_with_labels(
        first,
        second,
        aspect,
        first_speed,
        second_speed,
        None,
        geometry,
    )
}

pub(in crate::analysis::aspects) fn movement_with_labels(
    first: f64,
    second: f64,
    aspect: f64,
    first_speed: Option<f64>,
    second_speed: Option<f64>,
    labels: Option<[&str; 3]>,
    geometry: &dyn Fn(f64, f64) -> Result<f64>,
) -> Result<AspectMovement> {
    let (Some(first_speed), Some(second_speed)) = (first_speed, second_speed) else {
        return Err(crate::analysis::aspects::value_error("Speed values for both points are required to compute aspect movement correctly. point_one_speed and point_two_speed cannot be None.".into()));
    };
    if !(0.0..360.0).contains(&first) || !(0.0..360.0).contains(&second) {
        return Err(crate::analysis::aspects::value_error(format!(
            "Positions must be in range [0, 360). Got p1={}, p2={}",
            labels.map_or_else(|| first.to_string(), |labels| labels[0].into()),
            labels.map_or_else(|| second.to_string(), |labels| labels[1].into())
        )));
    }
    if aspect < 0.0 {
        return Err(crate::analysis::aspects::value_error(format!(
            "Aspect degrees must be non-negative. Got {}",
            labels.map_or_else(|| aspect.to_string(), |labels| labels[2].into())
        )));
    }
    let relative = (first_speed - second_speed).abs();
    if relative < MOVEMENT_SPEED_EPSILON {
        return Ok(AspectMovement::Static);
    }
    let mut normalized = aspect % 360.0;
    if normalized > 180.0 {
        normalized = 360.0 - normalized;
    }
    let current = (geometry(first, second)?.abs() - normalized).abs();
    let maximum = if current <= MOVEMENT_ORB_EPSILON {
        1e-3
    } else {
        current.min(0.5)
    };
    let dt = MOVEMENT_DT_DAYS.min(maximum / relative);
    let future_first = modulo(first + first_speed * dt, 360.0);
    let future_second = modulo(second + second_speed * dt, 360.0);
    let future = (geometry(future_first, future_second)?.abs() - normalized).abs();
    let change = future - current;
    Ok(if change.abs() < MOVEMENT_ORB_EPSILON {
        AspectMovement::Static
    } else if change < 0.0 {
        AspectMovement::Applying
    } else {
        AspectMovement::Separating
    })
}
pub(in crate::analysis::aspects) fn movement(
    first: f64,
    second: f64,
    aspect: f64,
    first_speed: Option<f64>,
    second_speed: Option<f64>,
) -> Result<AspectMovement> {
    movement_with_geometry(
        first,
        second,
        aspect,
        first_speed,
        second_speed,
        &|one, two| Ok(crate::analysis::aspects::difdeg2n(one, two)),
    )
}
pub(in crate::analysis::aspects) fn planet_id(name: &str) -> i32 {
    CELESTIAL_POINT_IDS
        .iter()
        .find(|(candidate, _)| *candidate == name)
        .map_or(0, |(_, id)| *id)
}

fn modulo(value: f64, divisor: f64) -> f64 {
    let remainder = value % divisor;
    if remainder == 0.0 {
        0.0_f64.copysign(divisor)
    } else if (remainder < 0.0) != (divisor < 0.0) {
        remainder + divisor
    } else {
        remainder
    }
}
