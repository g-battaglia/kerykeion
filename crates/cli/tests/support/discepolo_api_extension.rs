//! Explicit owner-authorized API deltas over immutable v6 reference captures.
//!
//! These expectations are declared here, never generated from the implementation.
//! All unrelated reference entries and numerical fixtures stay unchanged.
use serde_json::{Value, json};

fn selector() -> Value {
    json!({"name":"score_version", "required":false, "kind":"kwonly"})
}
fn chart_member(name: &str) -> bool {
    matches!(name, "create_chart_data" | "create_synastry_chart_data")
}

pub fn targets(mut value: Value) -> Value {
    for key in ["public_names", "surface"] {
        let entries = value[key].as_array_mut().unwrap();
        let index = entries
            .iter()
            .position(|entry| entry["name"] == "RelationshipScoreFactory")
            .unwrap();
        for (offset, name) in ["RelationshipScoreFactoryV1", "RelationshipScoreFactoryV2"]
            .into_iter()
            .enumerate()
        {
            let mut entry = entries[index].clone();
            entry["name"] = name.into();
            if key == "surface" && offset == 1 {
                entry["init"].as_array_mut().unwrap().truncate(2);
            }
            entries.insert(index + 1 + offset, entry);
        }
    }
    for entry in value["surface"].as_array_mut().unwrap() {
        if entry["name"] == "RelationshipScoreFactory" {
            entry["init"].as_array_mut().unwrap().push(selector());
        }
        if entry["name"] == "ChartDataFactory" {
            for member in entry["members"].as_array_mut().unwrap() {
                if chart_member(member["name"].as_str().unwrap()) {
                    member["params"].as_array_mut().unwrap().push(selector());
                }
            }
        }
    }
    for entry in value["resolve"].as_array_mut().unwrap() {
        if entry["owner"] == "RelationshipScoreFactory"
            && let Some(params) = entry["init_params"].as_array_mut()
        {
            params.push(selector());
        }
        if entry["owner"] == "ChartDataFactory"
            && entry["member"].as_str().is_some_and(chart_member)
            && let Some(params) = entry["method_params"].as_array_mut()
        {
            params.push(selector());
        }
    }
    let entries = value["list_targets"].as_array_mut().unwrap();
    let index = entries
        .iter()
        .position(|entry| entry["owner"] == "RelationshipScoreFactory")
        .unwrap();
    for (offset, name) in ["RelationshipScoreFactoryV1", "RelationshipScoreFactoryV2"]
        .into_iter()
        .enumerate()
    {
        let mut entry = entries[index].clone();
        entry["owner"] = name.into();
        entries.insert(index + 1 + offset, entry);
    }
    value
}

pub fn annotations(mut value: Value) -> Value {
    let entries = value["entries"].as_array_mut().unwrap();
    for entry in entries.iter_mut() {
        if entry["owner"] == "RelationshipScoreFactory"
            && entry["section"] == "init"
            && entry["param"] == "use_only_major_aspects"
        {
            entry["neutral"] = json!({"kind":"optional", "inner":{"kind":"bool"}});
            entry["ann_name"] = "bool | None".into();
            entry["default_repr"] = "None".into();
        }
    }
    for (owner, member, section) in [
        ("RelationshipScoreFactory", None, "init"),
        ("ChartDataFactory", Some("create_chart_data"), "method"),
        (
            "ChartDataFactory",
            Some("create_synastry_chart_data"),
            "method",
        ),
    ] {
        entries.push(json!({"owner":owner, "member":member, "section":section, "param":"score_version", "kind":"kwonly", "in_explain":true, "required":false, "ann_name":"str", "class":"cli", "csv_scalar":true, "is_subject":false, "neutral":{"kind":"str"}, "default_repr":"'v2'", "default_deterministic":true}));
    }
    value
}

pub fn options(mut value: Value) -> Value {
    let entries = value["options"].as_array_mut().unwrap();
    let index = entries
        .iter()
        .position(|entry| entry["alias"] == "AxisOrbLimitOpt")
        .unwrap();
    entries.insert(index + 1, json!({"alias":"ScoreVersionOpt", "kind":"str", "names":["--score-version"], "help":"Relationship scoring profile: v2 (default) or explicit legacy v1.", "group":"Analysis"}));
    value
}

pub fn signatures(mut value: Value) -> Value {
    // Both public scoring commands keep V2 by default and admit explicit V1.
    for command in ["relationship_score", "synastry"] {
        let entry = value["commands"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|entry| entry["func"] == command)
            .unwrap();
        entry["params"].as_array_mut().unwrap().insert(0, json!({"dest":"score_version", "entry":"shared", "alias":"ScoreVersionOpt", "default":{"type":"none"}}));
    }
    value
}
