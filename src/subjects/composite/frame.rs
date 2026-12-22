//! Typed composite frame geometry over the shared angle/house kernels.

use super::{
    CompositeFrame, CompositeHouseAnchor, HouseName, angle_is_its_cusp, circular_mean,
    cusps_are_a_house_division, house_spans, planet_house,
};

/// Python's positive floating remainder, including tiny negative arcs that
/// round to a complete circle. This is deliberately not normalize_degree.
fn modulo(value: f64) -> f64 {
    let value = value % 360.0;
    if value == 0.0 {
        0.0
    } else if value < 0.0 {
        value + 360.0
    } else {
        value
    }
}

fn opposite(first: f64, second: f64) -> bool {
    (modulo(second - first) - 180.0).abs() < 1e-9
}

pub(super) fn place(first: f64, second: f64, frame: &CompositeFrame) -> f64 {
    modulo(
        frame.origin_midpoint
            + (modulo(first - frame.first_origin) + modulo(second - frame.second_origin)) / 2.0,
    )
}

pub(super) fn frame(
    first: &[f64; 12],
    second: &[f64; 12],
    first_angles: (f64, f64),
    second_angles: (f64, f64),
    anchor: CompositeHouseAnchor,
) -> (CompositeFrame, [f64; 12], bool) {
    let mut midpoints = std::array::from_fn(|i| circular_mean(first[i], second[i]));
    for (primary, derived) in [(0, 6), (9, 3), (1, 7), (2, 8), (4, 10), (5, 11)] {
        if opposite(first[primary], first[derived])
            && opposite(second[primary], second[derived])
            && !opposite(midpoints[primary], midpoints[derived])
        {
            midpoints[derived] = modulo(midpoints[primary] + 180.0);
        }
    }
    let first_angles = [first_angles.0, first_angles.1];
    let second_angles = [second_angles.0, second_angles.1];
    let held = match anchor {
        CompositeHouseAnchor::Ascendant => 0,
        CompositeHouseAnchor::Midheaven => 1,
        CompositeHouseAnchor::Auto => {
            let distance = |i: usize| {
                let delta = modulo((second_angles[i] - first_angles[i]).abs());
                delta.min(360.0 - delta)
            };
            if distance(0) <= distance(1) { 0 } else { 1 }
        }
    };
    let mut coherent = cusps_are_a_house_division(first)
        && cusps_are_a_house_division(second)
        && house_spans(first).1[0] == house_spans(second).1[0];
    let cusp_index = if held == 0 { 0 } else { 9 };
    let cusp_frame = CompositeFrame {
        first_origin: first[cusp_index],
        second_origin: second[cusp_index],
        origin_midpoint: circular_mean(first[cusp_index], second[cusp_index]),
    };
    let angle_frame = CompositeFrame {
        first_origin: first_angles[held],
        second_origin: second_angles[held],
        origin_midpoint: circular_mean(first_angles[held], second_angles[held]),
    };
    let mut cusps = if cusps_are_a_house_division(&midpoints) || !coherent {
        midpoints
    } else {
        let placed = std::array::from_fn(|i| place(first[i], second[i], &cusp_frame));
        if cusps_are_a_house_division(&placed) {
            placed
        } else {
            coherent = false;
            midpoints
        }
    };
    if coherent {
        let identities = [(0, 0), (1, 9)].map(|(angle, cusp)| {
            let placed = place(first_angles[angle], second_angles[angle], &angle_frame);
            let angle_to_cusp = circular_mean(
                modulo(first_angles[angle] - first[cusp]),
                modulo(second_angles[angle] - second[cusp]),
            );
            (
                cusp,
                modulo(placed - angle_to_cusp),
                angle_is_its_cusp(first_angles[angle], first, cusp)
                    && angle_is_its_cusp(second_angles[angle], second, cusp),
            )
        });
        let disagreements = identities.map(|(cusp, expected, _)| {
            (modulo(cusps[cusp] - expected + 180.0) - 180.0).abs() > 90.0
        });
        let exact = identities.iter().position(|(_, _, exact)| *exact);
        let rotate = if disagreements.iter().all(|value| *value) {
            true
        } else if let Some(exact) = exact {
            disagreements[exact]
        } else {
            disagreements[held]
        };
        if rotate {
            cusps = cusps.map(|value| modulo(value + 180.0));
        }
    }
    (angle_frame, cusps, coherent)
}

/// Existing house reader, with the sole documented composite gap fallback.
pub(super) fn house_with_gap(degree: f64, cusps: &[f64; 12]) -> (HouseName, bool) {
    match planet_house(degree, cusps) {
        Ok(house) => (house, false),
        Err(_) => {
            let index = (0..12)
                .min_by(|&a, &b| modulo(degree - cusps[a]).total_cmp(&modulo(degree - cusps[b])))
                .expect("twelve cusps");
            (HouseName::ORDERED[index], true)
        }
    }
}

#[cfg(test)]
pub(super) fn house(degree: f64, cusps: &[f64; 12]) -> HouseName {
    house_with_gap(degree, cusps).0
}
