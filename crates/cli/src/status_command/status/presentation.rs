//! Report output for existing diagnostics and check rows.

use super::KNOWN_ENV;
use super::checks::{Check, Status};
use serde_json::{Map, Value as Json};
use std::fmt::Write as _;

pub(super) fn truth(value: &Json) -> bool {
    match value {
        Json::Null => false,
        Json::Bool(value) => *value,
        Json::Number(value) => value.as_f64().is_none_or(|value| value != 0.0),
        Json::String(value) => !value.is_empty(),
        Json::Object(value) => !value.is_empty(),
        Json::Array(value) => !value.is_empty(),
    }
}

pub(super) fn raw_text(value: &Json) -> String {
    match value {
        Json::Null => "None".into(),
        Json::Bool(true) => "True".into(),
        Json::Bool(false) => "False".into(),
        Json::String(text) => text.clone(),
        other => other.to_string(),
    }
}

fn error_marker(value: &Json) -> Option<&Json> {
    value
        .as_object()
        .filter(|map| map.len() == 1)
        .and_then(|map| map.get("_error"))
}

fn formatted(value: &Json) -> String {
    if let Some(error) = error_marker(value) {
        format!("<{}>", raw_text(error))
    } else if value.is_null() || value.as_str() == Some("") {
        "unknown".into()
    } else {
        raw_text(value)
    }
}

fn readiness(value: &Json) -> String {
    if let Some(error) = error_marker(value) {
        format!("<{}>", raw_text(error))
    } else if value.is_null() {
        "unknown".into()
    } else if truth(value) {
        "yes".into()
    } else {
        "no".into()
    }
}

pub(super) fn status(state: &Map<String, Json>) -> String {
    let display = |key| formatted(state.get(key).unwrap_or(&Json::Null));
    let mut lines = vec![
        format!("kerykeion {} - status", display("kerykeion_version")),
        String::new(),
        format!(
            "Python:   {} ({}) on {}",
            display("python_version"),
            display("implementation"),
            display("platform")
        ),
    ];
    if let Some(executable) = state.get("executable").filter(|value| truth(value)) {
        lines.push(format!("          {}", raw_text(executable)));
    }
    let backend = display("backend");
    lines.extend([
        String::new(),
        format!("Backend:  {backend} {}", display("backend_version")),
    ]);
    for (field, prefix, suffix) in [
        ("calc_mode", "  calc mode:       ", "    (LEB mode)"),
        ("precision_tier", "  precision tier:  ", ""),
        ("network_policy", "  network policy:  ", ""),
    ] {
        if state.contains_key(field) {
            lines.push(format!("{prefix}{}{suffix}", display(field)));
        }
    }
    lines.push(String::new());
    if let Some(ephemeris) = state
        .get("ephemeris")
        .filter(|value| value.is_object() && error_marker(value).is_none())
    {
        if backend == "swisseph" {
            lines.extend([
                "Ephemeris data (Swiss Ephemeris):".into(),
                format!("  data path:       {}", formatted(&ephemeris["data_path"])),
                format!("  .se1 files:      {}", formatted(&ephemeris["se1_count"])),
            ]);
        } else {
            lines.extend([
                "Ephemeris data (libephemeris LEB):".into(),
                format!("  data dir:        {}", formatted(&ephemeris["data_dir"])),
                format!("  ready:           {}", readiness(&ephemeris["ready"])),
            ]);
            if let Some(error) = ephemeris.get("error").filter(|value| truth(value)) {
                lines.push(format!("  inventory error: {}", raw_text(error)));
            } else {
                let count = ephemeris
                    .get("file_count")
                    .map_or_else(|| "0".into(), raw_text);
                lines.push(format!(
                    "  files:           {count}, {} bodies",
                    formatted(&ephemeris["body_count"])
                ));
            }
        }
        lines.push(String::new());
    }
    if let Some(env) = state
        .get("env")
        .filter(|value| value.is_object() && error_marker(value).is_none())
    {
        lines.push("Environment:".into());
        for key in KNOWN_ENV {
            let value = env
                .get(key)
                .filter(|value| !value.is_null())
                .map_or_else(|| "(unset)".into(), raw_text);
            lines.push(format!("  {key:<24} {value}"));
        }
        if truth(&env["_cwd_env_present"]) {
            lines.push("  Note: a ./.env file is present in the current directory; libephemeris\n        loads it at import (cwd ./.env before ~/.libephemeris/.env), so\n        LIBEPHEMERIS_* keys in it affect the backend. KERYKEION_LEB_MODE\n        still pins the calc mode regardless.".into());
        }
        lines.push(String::new());
    }
    let mut text = lines.join("\n");
    text.push('\n');
    text
}

pub(super) fn checks(rows: &[Check], failed: usize) -> String {
    let mut output = "Checks:\n".to_owned();
    for row in rows {
        let mark = match row.status {
            Status::Pass => "ok  ",
            Status::Warn => "warn",
            Status::Fail => "FAIL",
        };
        writeln!(output, "  [{mark}] {}: {}", row.check, row.detail)
            .expect("writing to a String is infallible");
    }
    if failed == 0 {
        output.push_str("\nAll checks passed.\n");
    } else {
        writeln!(output, "\n{failed} check(s) failed.").expect("writing to a String is infallible");
    }
    output
}
