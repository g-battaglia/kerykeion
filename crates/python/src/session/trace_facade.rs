//! Mechanical transport of the existing optional owner's trace service.
use super::LebSession;
use pyo3::prelude::*;
use std::collections::BTreeMap;

pub(crate) fn facade_trace_start(owner: &Bound<'_, PyAny>) -> PyResult<u64> {
    let owner = owner.cast::<LebSession>()?;
    let generation = { owner.try_borrow()?.backend.start_tracing() };
    Ok(generation)
}

pub(crate) fn facade_trace_snapshot(owner: &Bound<'_, PyAny>) -> PyResult<BTreeMap<i32, String>> {
    let owner = owner.cast::<LebSession>()?;
    let entries = { owner.try_borrow()?.backend.trace_snapshot() };
    Ok(entries)
}

pub(crate) fn facade_trace_reset(owner: &Bound<'_, PyAny>, generation: u64) -> PyResult<bool> {
    let owner = owner.cast::<LebSession>()?;
    let matched = { owner.try_borrow()?.backend.reset_tracing(generation) };
    Ok(matched)
}
