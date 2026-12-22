//! Independent interval oracle and boundary contracts; no ephemeris resources.
use super::*;

fn positions(values: [f64; 5]) -> DiscepoloPositions {
    let [sun, moon, ascendant, venus, mars] = values;
    DiscepoloPositions {
        sun,
        moon,
        ascendant,
        venus,
        mars,
    }
}
const A: [f64; 5] = [10.0, 53.0, 101.0, 203.0, 254.0];
const B: [f64; 5] = [47.0, 167.0, 283.0, 321.0, 15.0];

/// Independent interval formulation, deliberately not calling recognition/awards.
fn reference(a: [f64; 5], b: [f64; 5]) -> i64 {
    let mut total = 0;
    let mut special_suns = false;
    for (one, two) in (0..3)
        .flat_map(|one| (0..3).map(move |two| (one, two)))
        .chain([(3, 4), (4, 3)])
    {
        let mut distance = (a[one] - b[two]).abs().floor();
        if distance > 190.0 {
            distance = 360.0 - distance;
        }
        let mut special = false;
        if matches!((one, two), (0, 1) | (1, 0)) && distance <= 8.0 {
            total += if distance <= 2.0 { 11 } else { 8 };
            special = true;
        }
        if one == 0 && two == 0 {
            if (88.0..=92.0).contains(&distance) || (178.0..=182.0).contains(&distance) {
                total += 11;
                special = true;
                special_suns = true;
            } else if (85.0..=95.0).contains(&distance) || (172.0..=188.0).contains(&distance) {
                total += 8;
                special = true;
                special_suns = true;
            }
        }
        if !special
            && [
                (-8.0..=8.0),
                (28.0..=32.0),
                (43.0..=47.0),
                (57.0..=63.0),
                (85.0..=95.0),
                (113.0..=127.0),
                (133.0..=137.0),
                (172.0..=188.0),
            ]
            .iter()
            .any(|range| range.contains(&distance))
        {
            total += 4;
        }
    }
    if !special_suns && (a[0] / 30.0).floor() % 3.0 == (b[0] / 30.0).floor() % 3.0 {
        total += 5;
    }
    total
}

#[test]
fn seeded_inputs_match_independent_intervals_symmetry_and_accounting() {
    let mut seed = 936275_u64;
    for _ in 0..500 {
        let mut sample = || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
            // Generate binary64 fractions without a random-library dependency.
            let unit = f64::from_bits((1023_u64 << 52) | (seed >> 12)) - 1.0;
            unit * 359.999999
        };
        let a = std::array::from_fn(|_| sample());
        let b = std::array::from_fn(|_| sample());
        let result = score_positions(positions(a), positions(b), ["A", "B"]).unwrap();
        assert_eq!(result.score_value, reference(a, b));
        assert_eq!(
            result.score_value,
            score_positions(positions(b), positions(a), ["B", "A"])
                .unwrap()
                .score_value
        );
        assert_eq!(
            result.score_value,
            result
                .score_breakdown
                .iter()
                .map(|row| row.points)
                .sum::<i64>()
        );
        let contacts = &result.v2.as_ref().unwrap().contacts;
        assert_eq!(contacts.len(), result.aspects.len());
        let unique: std::collections::HashSet<_> = contacts
            .iter()
            .map(|row| (&row.p1_name, &row.p2_name))
            .collect();
        assert_eq!(unique.len(), contacts.len());
    }
}

#[test]
fn all_recognition_windows_keep_inclusive_integer_edges() {
    for &(name, angle, orb) in &ASPECTS {
        let angle = f64::from(angle);
        for distance in [angle, angle + orb, (angle + orb + 1.0).next_down()] {
            assert_eq!(contact(0.0, distance, 1, 1).unwrap().aspect, name);
        }
        assert!(contact(0.0, angle + orb + 1.0, 1, 1).is_none());
    }
    for distance in [72.0, 144.0, 150.0] {
        assert!(contact(0.0, distance, 1, 1).is_none());
    }
}

#[test]
fn special_award_threshold_is_quantized_and_replaces_generic_award() {
    for (one, two, center) in [(0, 0, 90.0), (0, 0, 180.0), (0, 1, 0.0), (1, 0, 0.0)] {
        for (delta, points) in [(2.0, 11), (3.0_f64.next_down(), 11), (3.0, 8)] {
            let row = contact(0.0, center + delta, one, two).unwrap();
            // Adding to a nonzero center can round an adjacent input onto 3°;
            // expected selection follows the actual binary64 subtraction.
            let expected = if (center + delta - center).floor() <= 2.0 {
                points
            } else {
                8
            };
            assert_eq!(row.points, expected);
        }
    }
    assert_eq!(contact(0.0, 0.0, 0, 0).unwrap().points, 4);
    assert_eq!(contact(0.0, 2.99, 0, 1).unwrap().orbit, 2.99);
}

#[test]
fn wrap_order_and_190_threshold_are_deliberate() {
    let row = contact(0.0, 359.9, 1, 1).unwrap();
    assert_eq!(row.scoring_distance, 1);
    assert_eq!(row.distance, 360.0 - 359.9);
    assert_eq!(row.points, 4);
    for raw in [188.0, 188.999, 189.0, 190.0, 190.999, 191.0] {
        let row = contact(0.0, raw, 1, 1);
        assert_eq!(row.is_some(), raw < 189.0);
    }
}

#[test]
fn all_sign_combinations_and_suppression_flags_are_consistent() {
    for one in 0..12 {
        for two in 0..12 {
            let mut a = A;
            let mut b = B;
            a[0] = f64::from(one * 30 + 1);
            b[0] = f64::from(two * 30 + 20);
            let result = score_positions(positions(a), positions(b), ["A", "B"]).unwrap();
            assert_eq!(result.is_destiny_sign, (one - two) % 3 == 0);
            let details = result.v2.unwrap();
            assert!(!details.destiny_bonus_suppressed);
            assert_eq!(details.destiny_bonus_awarded, result.is_destiny_sign);
        }
    }
    for raw in [90.0, 92.99, 95.99, 180.0, 188.99] {
        let mut a = A;
        let mut b = B;
        a[0] = 0.0;
        b[0] = raw;
        let result = score_positions(positions(a), positions(b), ["A", "B"]).unwrap();
        let details = result.v2.unwrap();
        assert!(result.is_destiny_sign && details.destiny_bonus_suppressed);
        assert!(!details.destiny_bonus_awarded);
        assert!(
            !result
                .score_breakdown
                .iter()
                .any(|row| row.rule == "destiny_sign")
        );
    }
}

#[test]
fn every_luminary_pair_and_both_venus_mars_directions_contribute() {
    for one in 0..3 {
        for two in 0..3 {
            assert_eq!(contact(0.0, 60.0, one, two).unwrap().points, 4);
        }
    }
    let mut a = A;
    let mut b = B;
    a[3] = 0.0;
    b[4] = 60.0;
    a[4] = 10.0;
    b[3] = 100.0;
    let result = score_positions(positions(a), positions(b), ["A", "B"]).unwrap();
    assert_eq!(
        result
            .v2
            .unwrap()
            .contacts
            .iter()
            .filter(|row| row.rule == "venus_mars")
            .map(|row| row.points)
            .sum::<i64>(),
        8
    );
}

#[test]
fn invalid_inputs_fail_without_normalization() {
    for index in 0..5 {
        for bad in [
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            -0.01,
            360.0,
            361.0,
        ] {
            let mut a = A;
            a[index] = bad;
            assert!(score_positions(positions(a), positions(B), ["A", "B"]).is_err());
            assert!(score_positions(positions(B), positions(a), ["A", "B"]).is_err());
        }
    }
}

#[test]
fn serialized_result_retains_both_geometry_channels_and_independent_metadata() {
    let mut result = score_positions(positions(A), positions(B), ["A\nB", "Second"]).unwrap();
    let json = serde_json::to_value(&result).unwrap();
    let restored: RelationshipScore = serde_json::from_value(json.clone()).unwrap();
    assert_eq!(restored, result);
    assert_eq!(json["metadata"]["evaluated_pairs"], 11);
    assert_eq!(json["metadata"]["reference_verified"], false);
    assert!(json.get("v2").is_none());
    result.v2.as_mut().unwrap().metadata.aspect_orbs["sextile"] = 99.0;
    assert_eq!(
        score_positions(positions(A), positions(B), ["A", "B"])
            .unwrap()
            .v2
            .unwrap()
            .metadata
            .aspect_orbs["sextile"],
        3.0
    );
}

#[test]
fn malformed_v2_is_not_silently_read_as_v1() {
    let result = score_positions(positions(A), positions(B), ["A", "B"]).unwrap();
    let mut json = serde_json::to_value(result).unwrap();
    json["metadata"]
        .as_object_mut()
        .unwrap()
        .remove("point_awards");
    assert!(serde_json::from_value::<RelationshipScore>(json).is_err());
}

#[test]
fn stored_metadata_uses_canonical_defaults_without_weakening_required_fields() {
    let result = score_positions(positions(A), positions(B), ["A", "B"]).unwrap();
    let mut json = serde_json::to_value(&result).unwrap();
    for name in [
        "algorithm",
        "quantization",
        "orb_boundary",
        "special_awards",
        "venus_mars_counting",
        "zodiac_type",
        "perspective_type",
        "reference_verified",
    ] {
        json["metadata"].as_object_mut().unwrap().remove(name);
    }
    let stored: RelationshipScore = serde_json::from_value(json).unwrap();
    assert_eq!(stored, result);
}

#[test]
fn stored_metadata_keeps_its_declared_maps_without_calculation_invariants() {
    let result = score_positions(positions(A), positions(B), ["A", "B"]).unwrap();
    let mut json = serde_json::to_value(result).unwrap();
    json["metadata"]["aspect_orbs"] = serde_json::json!({"custom": 0.25});
    json["metadata"]["point_awards"] = serde_json::json!({"custom": -3});
    json["metadata"]["evaluated_pairs"] = serde_json::json!(-1);
    json["positions"] = serde_json::json!([{"Recorded": -10.5}]);
    json["subject_names"] = serde_json::json!(["Stored"]);
    json.as_object_mut().unwrap().remove("contacts");
    let stored: RelationshipScore = serde_json::from_value(json).unwrap();
    let details = stored.v2.unwrap();
    assert!(details.contacts.is_empty());
    assert_eq!(details.metadata.aspect_orbs["custom"], 0.25);
    assert_eq!(details.metadata.point_awards["custom"], -3);
    assert_eq!(details.metadata.evaluated_pairs, -1);
    assert_eq!(details.positions[0]["Recorded"], -10.5);
    assert_eq!(details.subject_names, ["Stored"]);
}
