//! Direct owned-document adapters for canonical legacy model defaults.
//!
//! The input remains the real JSON document. Numeric admission is performed only
//! at consumed fields; the existing typed model reader admits the rest. Ordered
//! documents keep their keys and supplied values without a callback interpreter.

use crate::foundation::error::{KerykeionError, Result};
use serde_json::Value as Json;

fn invalid(message: impl Into<String>) -> KerykeionError {
    KerykeionError::InvalidConfiguration(message.into())
}

/// Apply lunar defaults to an owned canonical JSON document.
pub(crate) fn lunar_document(mut document: Json) -> Result<Json> {
    let Json::Object(fields) = &mut document else {
        return Ok(document);
    };
    if fields.contains_key("major_phase") && fields.contains_key("stage") {
        return Ok(document);
    }
    let Some(Json::Number(degrees)) = fields.get("degrees_between_s_m") else {
        return Ok(document);
    };
    let degrees = degrees
        .as_f64()
        .ok_or_else(|| invalid("model number exceeds binary64"))?;
    let defaults = super::lunar_defaults(degrees);
    fields
        .entry("major_phase")
        .or_insert_with(|| defaults.major_phase.into());
    fields
        .entry("stage")
        .or_insert_with(|| defaults.stage.into());
    Ok(document)
}

/// Apply the same group rule to existing signed integer or u8 storage.
pub(crate) fn check_groups<T: Copy + Into<i64>>(groups: &[Vec<T>]) -> Result<()> {
    let groups: Vec<Vec<i64>> = groups
        .iter()
        .map(|group| group.iter().map(|&house| house.into()).collect())
        .collect();
    super::validate_groups(&groups).map_err(invalid)
}

fn number(value: &Json) -> Option<f64> {
    match value {
        Json::Number(value) => value.as_f64(),
        Json::Bool(value) => Some(if *value { 1.0 } else { 0.0 }),
        Json::String(value) => crate::foundation::numbers::number_text::parse_py_float(value),
        _ => None,
    }
}

/// Derive missing/null cusp groups while preserving all supplied document values.
pub(crate) fn cusp_document(mut document: Json, names: &[&str]) -> Result<Json> {
    let Json::Object(fields) = &mut document else {
        return Ok(document);
    };
    if fields
        .get("coincident_house_cusps")
        .is_some_and(|value| !value.is_null())
    {
        return Ok(document);
    }
    fields.remove("coincident_house_cusps");
    let mut cusps = Vec::with_capacity(names.len());
    for name in names {
        let Some(degree) = fields
            .get(*name)
            .and_then(|house| house.get("abs_pos"))
            .and_then(number)
        else {
            return Ok(document);
        };
        cusps.push(degree);
    }
    fields.insert(
        "coincident_house_cusps".into(),
        serde_json::to_value(crate::foundation::angles::coincident_longitude_groups(
            &cusps,
        ))
        .map_err(|error| invalid(error.to_string()))?,
    );
    Ok(document)
}

/// Apply the lunar before-validator without changing raw JSON key order.
pub(crate) fn lunar_ordered_document(
    mut document: crate::foundation::json::Value,
) -> Result<crate::foundation::json::Value> {
    use crate::foundation::json::Value as Raw;
    let Raw::Object(fields) = &mut document else {
        return Ok(document);
    };
    let get = |key| {
        fields
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value)
    };
    if get("major_phase").is_some() && get("stage").is_some() {
        return Ok(document);
    }
    let Some(value @ (Raw::Number(_) | Raw::Integer(_))) = get("degrees_between_s_m") else {
        return Ok(document);
    };
    let degrees = value
        .as_f64()
        .ok_or_else(|| invalid("model number exceeds binary64"))?;
    let defaults = super::lunar_defaults(degrees);
    if !fields.iter().any(|(key, _)| key == "major_phase") {
        fields.push((
            "major_phase".into(),
            Raw::String(defaults.major_phase.into()),
        ));
    }
    if !fields.iter().any(|(key, _)| key == "stage") {
        fields.push(("stage".into(), Raw::String(defaults.stage.into())));
    }
    Ok(document)
}

fn raw_number(value: &crate::foundation::json::Value) -> Option<f64> {
    use crate::foundation::json::Value as Raw;
    match value {
        Raw::Bool(value) => Some(if *value { 1.0 } else { 0.0 }),
        Raw::String(value) => crate::foundation::numbers::number_text::parse_py_float(value),
        value => value.as_f64(),
    }
}

/// Derive the same cusp defaults from the real ordered document.
/// Explicit non-null groups bypass derivation. Incomplete/unreadable houses
/// retain the filtered mapping for the checked field reader's original errors.
pub(crate) fn cusp_ordered_document(
    mut document: crate::foundation::json::Value,
    names: &[&str],
) -> Result<crate::foundation::json::Value> {
    use crate::foundation::json::Value as Raw;
    let Raw::Object(fields) = &mut document else {
        return Ok(document);
    };
    if fields
        .iter()
        .find(|(key, _)| key == "coincident_house_cusps")
        .is_some_and(|(_, value)| !matches!(value, Raw::Null))
    {
        return Ok(document);
    }
    fields.retain(|(key, _)| key != "coincident_house_cusps");
    let mut cusps = Vec::with_capacity(names.len());
    for name in names {
        let degree = fields
            .iter()
            .find(|(key, _)| key == *name)
            .and_then(|(_, house)| {
                let Raw::Object(house) = house else {
                    return None;
                };
                house
                    .iter()
                    .find(|(key, _)| key == "abs_pos")
                    .and_then(|(_, value)| raw_number(value))
            });
        let Some(degree) = degree else {
            return Ok(document);
        };
        cusps.push(degree);
    }
    let groups = crate::foundation::angles::coincident_longitude_groups(&cusps);
    let value = serde_json::to_value(groups).map_err(|error| invalid(error.to_string()))?;
    fields.push(("coincident_house_cusps".into(), Raw::from_value(value)));
    Ok(document)
}
