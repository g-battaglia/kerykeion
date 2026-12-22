//! The same public SDK contract compiled for this engine, with no runtime shim.
use libephemeris_core::api as primary_api;
mod primary_contract {
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/api/backend_primary_contract.rs"
    ));
}
