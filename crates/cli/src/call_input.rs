//! Connect the existing call planner to one invocation's actual text reader.
//! Coercion, host path admission, JSON parsing and subject binding remain in
//! the core owners; this adapter performs no file or model policy itself.
use crate::call::cli_call::{CallFlags, CallPlan, ResolvedShape};
use kerykeion_core::foundation::error::Result;

/// Retain the original planner signature while forwarding current input IO.
/// The reader stays lazy and synchronous; list/explain and scalar parameters
/// never read files, and provider failures never trigger another reader.
pub(super) fn plan_call(target: Option<&ResolvedShape>, flags: &CallFlags<'_>) -> Result<CallPlan> {
    crate::call::cli_call::plan_call_with_reader(target, flags, &crate::invocation_io::read_text)
}
