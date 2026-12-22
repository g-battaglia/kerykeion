//! Native status metadata and install checks.

mod status;
pub(crate) use status::{NativeServices, Payload, run as native_status};
#[cfg(test)]
pub(crate) use status::{checks_state, format_state, inventory_state};
