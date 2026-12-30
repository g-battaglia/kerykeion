//! Add only the documented v7 longitude commands to the immutable v6 captures.

use serde_json::{Value, json};

/// The manual and the independent registry assertions share the same additions.
fn extension() -> Value {
    serde_json::from_str(include_str!(
        "../../../../validation/manifests/longitude-cli.json"
    ))
    .expect("longitude CLI contract parses")
}

/// Insert each new flag after the last existing sky option in the captured order.
pub fn options(mut baseline: Value) -> Value {
    let rows = baseline["options"].as_array_mut().unwrap();
    let index = rows
        .iter()
        .position(|row| row["alias"] == "StepTypeOpt")
        .unwrap();
    rows.splice(
        index..index,
        extension()["options"].as_array().unwrap().iter().cloned(),
    );
    baseline
}

/// Extend both registry and signature captures in mount order. Registry tests
/// read only paths and summaries; signature tests check every parameter.
pub fn commands(mut baseline: Value) -> Value {
    let rows = baseline["commands"].as_array_mut().unwrap();
    let index = rows
        .iter()
        .position(|row| row["path"] == json!(["sky", "phenomena"]))
        .unwrap();
    let mut additions = extension();
    let commands = additions["commands"].as_array_mut().unwrap();
    for command in commands.iter_mut() {
        let geometry: Vec<(String, String)> =
            serde_json::from_value(command["geometry"].take()).unwrap();
        let mut params = vec![
            ("from_", "FromOpt"),
            ("to", "ToOpt"),
            ("source", "SourceBody"),
            ("target", "LongitudeTarget"),
        ];
        params.extend(
            geometry
                .iter()
                .map(|(dest, alias)| (dest.as_str(), alias.as_str())),
        );
        params.extend([
            ("zodiac", "ZodiacSkyOpt"),
            ("sidereal_mode", "SiderealSkyOpt"),
            ("fmt", "FormatOpt"),
            ("output", "OutputOpt"),
        ]);
        command["params"] = params
            .into_iter()
            .map(|(dest, alias)| {
                json!({
                    "dest": dest, "entry": "shared", "alias": alias, "default": {"type": "none"}
                })
            })
            .collect();
        command["render_flags"] = json!(false);
        command["has_fmt"] = json!(true);
        command["has_envelope"] = json!(true);
    }
    rows.splice(index..index, commands.drain(..));
    baseline
}
