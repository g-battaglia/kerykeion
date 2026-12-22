//! Registration of typed ephemeris services and canonical public records.
use pyo3::prelude::*;
pub(crate) mod angle;
pub(crate) mod arguments;
mod data_setup;
mod error_record;
pub(crate) mod names;
pub(crate) mod namespace;
pub(crate) mod path_configuration;
pub(crate) mod rotation;
pub(crate) mod selection;
pub(crate) mod sidereal;

pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    crate::convert::ephe::register_time(module)?;
    crate::convert::ephe::register_stars(module)?;
    data_setup::register(module)?;
    error_record::register(module)?;
    path_configuration::register(module)?;
    namespace::register(module)
}
