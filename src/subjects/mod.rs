//! Subject factories, location and chart data.

pub mod chart_data;
pub mod composite;
pub mod context;
pub mod location;
pub mod subject;
/// Ordered source and private chart configuration policy over existing owners.
pub mod subject_configuration;
/// Shared selected point/perspective policy over current object services.
pub mod subject_selection;

mod builder;
pub use crate::foundation::models::Subject;
pub use builder::{AstrologicalSubjectFactory, SubjectBuilder};
pub use composite::CompositeSubjectFactory;
