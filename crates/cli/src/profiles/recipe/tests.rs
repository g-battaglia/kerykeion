//! Shared scalar mechanics with deliberately separate extra/set policies.

use super::*;
use serde_json::json;

#[test]
fn extra_and_set_share_scalar_admission_without_changing_json_shapes() {
    for value in [
        json!(7),
        json!(7.0),
        json!(-7.0),
        json!(i64::MIN),
        json!(i64::MAX),
    ] {
        let mut extra = ProfileRecipe::default();
        let mut assigned = ProfileRecipe::default();
        apply_extra_value("owned", &mut extra, "seconds", &value).unwrap();
        assign_set_value(&mut assigned, "seconds", &value).unwrap();
        assert_eq!(extra.seconds, assigned.seconds);
        assert_eq!(extra.seconds, as_i64(&value));
    }
    for value in [json!(7.5), json!("7"), json!(true), json!([])] {
        let mut recipe = ProfileRecipe::default();
        assert!(apply_extra_value("owned", &mut recipe, "seconds", &value).is_err());
        assert!(assign_set_value(&mut recipe, "seconds", &value).is_err());
        assert!(recipe.seconds.is_none());
    }
    for value in [json!(false), json!(0), json!("OFF")] {
        let mut extra = ProfileRecipe::default();
        let mut assigned = ProfileRecipe::default();
        apply_extra_value("owned", &mut extra, "online", &value).unwrap();
        assign_set_value(&mut assigned, "online", &value).unwrap();
        assert_eq!(extra.online, Some(false));
        assert_eq!(assigned.online, Some(false));
    }
    for text in ["", " ", " keep whitespace "] {
        let mut extra = ProfileRecipe::default();
        let mut assigned = ProfileRecipe::default();
        apply_extra_value("owned", &mut extra, "name", &json!(text)).unwrap();
        assign_set_value(&mut assigned, "name", &json!(text)).unwrap();
        assert_eq!(extra.name.as_deref(), Some(text));
        assert_eq!(assigned.name.as_deref(), Some(text));
    }
}

#[test]
fn extra_null_clears_but_set_null_preserves_existing_slots() {
    let mut extra = ProfileRecipe {
        name: Some("existing".into()),
        online: Some(false),
        seconds: Some(0),
        ..Default::default()
    };
    let mut assigned = ProfileRecipe {
        name: Some("existing".into()),
        online: Some(false),
        seconds: Some(0),
        ..Default::default()
    };
    for key in ["name", "online", "seconds"] {
        apply_extra_value("owned", &mut extra, key, &serde_json::Value::Null).unwrap();
        assign_set_value(&mut assigned, key, &serde_json::Value::Null).unwrap();
    }
    assert!(extra.name.is_none());
    assert!(extra.online.is_none());
    assert!(extra.seconds.is_none());
    assert_eq!(assigned.name.as_deref(), Some("existing"));
    assert_eq!(assigned.online, Some(false));
    assert_eq!(assigned.seconds, Some(0));
}

#[test]
fn name_lists_share_text_splitting_but_only_extras_accept_arrays() {
    for key in ["active_points", "active_fixed_stars"] {
        let mut extra = ProfileRecipe::default();
        let mut assigned = ProfileRecipe::default();
        let text = json!(" Sun, , Moon ,, ");
        apply_extra_value("owned", &mut extra, key, &text).unwrap();
        assign_set_value(&mut assigned, key, &text).unwrap();
        assert_eq!(extra.active_points, assigned.active_points);
        assert_eq!(extra.active_fixed_stars, assigned.active_fixed_stars);
        let array = json!(["Sun", "", " Moon "]);
        apply_extra_value("owned", &mut extra, key, &array).unwrap();
        assert!(assign_set_value(&mut assigned, key, &array).is_err());
        let carried = if key == "active_points" {
            extra.active_points.unwrap()
        } else {
            extra.active_fixed_stars.unwrap()
        };
        assert_eq!(carried, ["Sun", "", " Moon "]);
    }
    assert_eq!(comma_names(" Sun, , Moon ,, "), ["Sun", "Moon"]);
    assert!(comma_names(" , , ").is_empty());
}

#[test]
fn extra_and_set_keep_distinct_key_errors_and_toggle_precedence() {
    let mut recipe = ProfileRecipe::default();
    apply_extra_value("owned", &mut recipe, "unknown", &json!(1)).unwrap();
    let error = apply_set_flag_list(&mut recipe, &["unknown=null".into()]).unwrap_err();
    assert!(error.to_string().contains("is not a profile field"));
    let error = apply_set_flag_list(&mut recipe, &["_hidden=0".into()]).unwrap_err();
    assert!(error.to_string().contains("refuses private parameter"));
    apply_calc_flag_pair(&mut recipe, &["dignities".into()], &["dignities".into()]).unwrap();
    assert_eq!(recipe.calculate_dignities, Some(false));
    apply_set_flag_list(&mut recipe, &["calculate_dignities=true".into()]).unwrap();
    assert_eq!(recipe.calculate_dignities, Some(true));
}
