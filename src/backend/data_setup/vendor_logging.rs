//! Typed source-precedence data-directory configuration.
mod directories;
pub use directories::{
    DataDirectoryPaths, DataDirectoryRequest, resolve as resolve_data_directory,
};
