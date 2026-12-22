//! Typed ingress body admission and finite sample-count guard.
use super::{
    INGRESS_PLANETS, IngressBody, MAX_SAMPLES, SAMPLE_STEP_DAYS, VALID_PLANETS_TEXT, ingress_body,
    step_days_for,
};
use crate::foundation::error::{KerykeionError, Result};

pub(super) fn resolve(input: Option<&[&str]>) -> Result<Vec<IngressBody>> {
    let Some(input) = input else {
        return Ok(INGRESS_PLANETS.to_vec());
    };
    let mut names = Vec::new();
    for name in input {
        if !names.contains(name) {
            names.push(*name);
        }
    }
    let mut invalid = names
        .iter()
        .copied()
        .filter(|name| ingress_body(name).is_none())
        .collect::<Vec<_>>();
    invalid.sort_unstable();
    if !invalid.is_empty() {
        return Err(KerykeionError::InvalidConfiguration(format!(
            "Unknown planets: {}. Valid: {VALID_PLANETS_TEXT}",
            invalid.join(", ")
        )));
    }
    Ok(names
        .into_iter()
        .map(|name| ingress_body(name).expect("validated ingress body"))
        .collect())
}

pub(super) fn ensure(start: f64, end: f64, bodies: &[IngressBody]) -> Result<()> {
    let finest = bodies
        .iter()
        .map(|body| step_days_for(body.name))
        .fold(f64::INFINITY, f64::min);
    let step = if finest.is_finite() {
        finest
    } else {
        SAMPLE_STEP_DAYS
    };
    if (end - start) / step > MAX_SAMPLES as f64 {
        return Err(KerykeionError::InvalidConfiguration(format!(
            "Date range too large to scan at the current resolution (> {MAX_SAMPLES} samples). Narrow the date range."
        )));
    }
    Ok(())
}
