//! Typed bidirectional overlays over current borrowed point and cusp fields.
use super::{
    HouseComparison, HouseComparisonFactory, HouseComparisonInput, HouseComparisonPointInput,
    HouseComparisonPointSource, HouseComparisonRing, PointInHouse,
};
use crate::foundation::enums::HouseName;
use crate::foundation::error::{KerykeionError, Result};
use crate::foundation::models::{ChartPoint, SubjectRef};
use crate::foundation::points::AstrologicalPoint;

pub(super) fn initialize<'a>(
    first: impl Into<SubjectRef<'a>>,
    second: impl Into<SubjectRef<'a>>,
    active: &[AstrologicalPoint],
) -> Result<Vec<AstrologicalPoint>> {
    crate::analysis::aspects::require_same_frame(first, second)?;
    Ok(active.to_vec())
}
fn project(degree: f64, cusps: &[f64]) -> Result<HouseName> {
    crate::foundation::angles::planet_house_from_cusps(degree, cusps).map_err(|error| {
        if matches!(error, KerykeionError::BackendFailure(_)) {
            let values = cusps
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(", ");
            KerykeionError::BackendFailure(format!(
                "Error in house calculation, planet: {degree}, houses: [{values}]"
            ))
        } else {
            error
        }
    })
}

#[derive(Clone, Copy)]
enum PointRef<'a> {
    Stored(&'a ChartPoint),
    Input(&'a HouseComparisonPointInput),
}
impl<'a> PointRef<'a> {
    fn name(self) -> &'a str {
        match self {
            Self::Stored(point) => &point.name,
            Self::Input(point) => &point.name,
        }
    }
    fn position(self) -> f64 {
        match self {
            Self::Stored(point) => point.position,
            Self::Input(point) => point.position,
        }
    }
    fn abs_pos(self) -> f64 {
        match self {
            Self::Stored(point) => point.abs_pos,
            Self::Input(point) => point.abs_pos,
        }
    }
    fn sign(self) -> &'a str {
        match self {
            Self::Stored(point) => point.sign.code(),
            Self::Input(point) => &point.sign,
        }
    }
}
fn placement(
    point: PointRef<'_>,
    owner: &str,
    target: &str,
    owner_house_name: String,
    owner_house_number: i64,
    projected: HouseName,
) -> PointInHouse {
    PointInHouse {
        point_name: point.name().into(),
        point_degree: point.position(),
        point_sign: point.sign().into(),
        point_owner_name: owner.into(),
        point_owner_house_number: Some(owner_house_number),
        point_owner_house_name: Some(owner_house_name),
        projected_house_number: i64::from(projected.number()),
        projected_house_name: projected.as_str().into(),
        projected_house_owner_name: target.into(),
    }
}
fn project_points<'a>(
    owner: HouseComparisonRing<'_>,
    target: HouseComparisonRing<'_>,
    points: impl Iterator<Item = (PointRef<'a>, Option<HouseName>)>,
) -> Result<Vec<PointInHouse>> {
    points
        .map(|(point, stored_house)| {
            let projected = project(point.abs_pos(), target.longitudes)?;
            let own_house = match stored_house {
                Some(house) => house,
                None => project(point.abs_pos(), owner.longitudes)?,
            };
            Ok(placement(
                point,
                owner.name,
                target.name,
                own_house.as_str().into(),
                i64::from(own_house.number()),
                projected,
            ))
        })
        .collect()
}
fn project_cusps<'a>(
    owner_name: &str,
    target: HouseComparisonRing<'_>,
    cusps: impl Iterator<Item = PointRef<'a>>,
) -> Result<Vec<PointInHouse>> {
    let mut result = Vec::new();
    for (index, cusp) in cusps.enumerate() {
        let projected = match project(cusp.abs_pos(), target.longitudes) {
            Ok(house) => house,
            Err(KerykeionError::BackendFailure(_)) => continue,
            Err(error) => return Err(error),
        };
        let ordinal = i64::try_from(index)
            .ok()
            .and_then(|index| index.checked_add(1))
            .ok_or_else(|| {
                KerykeionError::InvalidConfiguration("house ordinal exceeds i64 capacity".into())
            })?;
        result.push(placement(
            cusp,
            owner_name,
            target.name,
            cusp.name().into(),
            ordinal,
            projected,
        ));
    }
    Ok(result)
}

pub(super) fn points(
    owner: SubjectRef<'_>,
    target: SubjectRef<'_>,
    active: &[AstrologicalPoint],
) -> Result<Vec<PointInHouse>> {
    let target_cusps = target
        .houses()
        .iter()
        .map(|point| point.abs_pos)
        .collect::<Vec<_>>();
    let owner_cusps = owner
        .houses()
        .iter()
        .map(|point| point.abs_pos)
        .collect::<Vec<_>>();
    project_points(
        HouseComparisonRing {
            name: owner.name(),
            longitudes: &owner_cusps,
        },
        HouseComparisonRing {
            name: target.name(),
            longitudes: &target_cusps,
        },
        owner
            .active_points()
            .iter()
            .filter(|point| active.contains(point))
            .filter_map(|name| owner.point(*name))
            .map(|point| (PointRef::Stored(point), point.house)),
    )
}
pub(super) fn cusps(owner: SubjectRef<'_>, target: SubjectRef<'_>) -> Result<Vec<PointInHouse>> {
    let target_cusps = target
        .houses()
        .iter()
        .map(|point| point.abs_pos)
        .collect::<Vec<_>>();
    project_cusps(
        owner.name(),
        HouseComparisonRing {
            name: target.name(),
            longitudes: &target_cusps,
        },
        owner.houses().into_iter().map(PointRef::Stored),
    )
}

pub(super) fn points_from_input(
    owner: HouseComparisonPointSource<'_>,
    target: HouseComparisonRing<'_>,
    active: &[AstrologicalPoint],
) -> Result<Vec<PointInHouse>> {
    project_points(
        HouseComparisonRing {
            name: owner.name,
            longitudes: owner.house_longitudes,
        },
        target,
        owner
            .active_points
            .iter()
            .filter(|point| active.contains(point))
            .filter_map(|name| owner.points.iter().find(|(key, _)| key == name))
            .map(|(_, point)| (PointRef::Input(&point.point), point.house)),
    )
}
pub(super) fn cusps_from_input(
    owner_name: &str,
    cusps: &[HouseComparisonPointInput],
    target: HouseComparisonRing<'_>,
) -> Result<Vec<PointInHouse>> {
    project_cusps(owner_name, target, cusps.iter().map(PointRef::Input))
}
pub(super) fn compute_inputs(
    first: &HouseComparisonInput,
    second: &HouseComparisonInput,
    active: &[AstrologicalPoint],
) -> Result<HouseComparison> {
    let first_cusps = first
        .houses
        .iter()
        .map(|point| point.abs_pos)
        .collect::<Vec<_>>();
    let second_cusps = second
        .houses
        .iter()
        .map(|point| point.abs_pos)
        .collect::<Vec<_>>();
    let first_ring = HouseComparisonRing {
        name: &first.name,
        longitudes: &first_cusps,
    };
    let second_ring = HouseComparisonRing {
        name: &second.name,
        longitudes: &second_cusps,
    };
    let first_source = HouseComparisonPointSource {
        name: &first.name,
        active_points: &first.active_points,
        points: &first.points,
        house_longitudes: &first_cusps,
    };
    let second_source = HouseComparisonPointSource {
        name: &second.name,
        active_points: &second.active_points,
        points: &second.points,
        house_longitudes: &second_cusps,
    };
    // Match the stored-subject kernel's four-direction order and early failures.
    let first_points_in_second_houses = points_from_input(first_source, second_ring, active)?;
    let second_points_in_first_houses = points_from_input(second_source, first_ring, active)?;
    let first_cusps_in_second_houses = cusps_from_input(&first.name, &first.houses, second_ring)?;
    let second_cusps_in_first_houses = cusps_from_input(&second.name, &second.houses, first_ring)?;
    Ok(HouseComparison {
        first_subject_name: first.name.clone(),
        second_subject_name: second.name.clone(),
        first_points_in_second_houses,
        second_points_in_first_houses,
        first_cusps_in_second_houses,
        second_cusps_in_first_houses,
    })
}

pub(super) fn compute(factory: &HouseComparisonFactory<'_>) -> Result<HouseComparison> {
    compute_fields(
        factory.first_subject,
        factory.second_subject,
        &factory.active_points,
    )
}
pub(super) fn compute_fields<'a>(
    first: impl Into<SubjectRef<'a>>,
    second: impl Into<SubjectRef<'a>>,
    active: &[AstrologicalPoint],
) -> Result<HouseComparison> {
    let (first, second) = (first.into(), second.into());
    // Keep the public four-direction evaluation order, including early failures.
    let first_points_in_second_houses = points(first, second, active)?;
    let second_points_in_first_houses = points(second, first, active)?;
    let first_cusps_in_second_houses = cusps(first, second)?;
    let second_cusps_in_first_houses = cusps(second, first)?;
    Ok(HouseComparison {
        first_subject_name: first.name().into(),
        second_subject_name: second.name().into(),
        first_points_in_second_houses,
        second_points_in_first_houses,
        first_cusps_in_second_houses,
        second_cusps_in_first_houses,
    })
}
