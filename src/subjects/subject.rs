//! Subject creation: explicit resolution followed by deterministic calculation.
//!
//! Core geometry uses neutral backend contracts. Civil ingress, model-document
//! validation, the numerical pipeline and optional enrichments are separate
//! responsibilities. PreparedSubject accepts a caller-resolved UTC offset;
//! convenient constructors resolve clocks/timezones and injectable locations.
//!
//! # Reading the creation flow
//!
//! 1. A factory collects [`BirthData`], [`IsoUtcData`] or [`CurrentData`].
//! 2. Creation resolves configuration, location and civil time into one owned
//!    calculation request. [`PreparedSubject`] exposes this prepared boundary.
//!    No planetary position is calculated during resolution.
//! 3. Calculation establishes houses and day/night, then acquires positions,
//!    derived points and fixed stars in their declared order.
//! 4. Requested enrichments use those positions and the same configured backend.
//! 5. Assembly produces the owned [`crate::foundation::models::Subject`]. Ordered degradation
//!    effects remain available alongside the result in [`CalculationOutcome`].
//!
//! Internal `creation`, `resolve`, `pipeline` and `assembly` modules own those
//! stages. Julian days entering the pipeline are UT; coordinates are degrees
//! north/east and observer altitude is meters. Each concrete backend owns its
//! conversion to the time scale, frame and resources required by its SDK.

mod assembly;
mod configuration;
mod creation;
mod effects;
mod enrichment;
mod houses;
mod input;
mod model_document;
mod pipeline;
mod points;
/// Ordered birth-input assembly and civil validation over current primitives.
pub mod preparation;
mod prepared;
mod request;
mod resolve;
mod selection;
mod workspace;

pub use configuration::{
    ChartConfiguration, ChartConfigurationInput, birth_name_error, birth_zodiac_name,
};
pub use creation::{
    CompleteIsoBirth, HostIsoSubjectError, HostSubjectError, checked_birth_seconds, create_subject,
    create_subject_from_complete_civil_host_with_transport,
    create_subject_from_complete_civil_source_with_transport,
    create_subject_from_complete_civil_source_with_transport_and_environment,
    create_subject_from_current_time, create_subject_from_current_time_host_with_transport,
    create_subject_from_current_time_host_with_transport_and_clock,
    create_subject_from_current_time_host_with_transport_and_services,
    create_subject_from_current_time_with_transport, create_subject_from_iso_utc,
    create_subject_from_iso_utc_host_with_transport,
    create_subject_from_iso_utc_host_with_transport_and_environment,
    create_subject_from_iso_utc_with_transport, create_subject_with_transport,
    create_subject_with_transport_and_clock, create_subject_with_transport_and_services,
    create_subject_with_transport_and_services_and_producer,
    prepare_complete_current_host_with_transport,
    prepare_complete_current_host_with_transport_and_clock,
    prepare_complete_current_host_with_transport_and_services,
    prepare_complete_current_host_with_transport_and_warning,
    prepare_complete_iso_host_with_transport,
    prepare_complete_iso_host_with_transport_and_environment,
    prepare_complete_iso_host_with_transport_and_warning, prepare_subject_birth,
    prepare_subject_birth_with_environment, prepare_subject_birth_with_selection,
    prepare_subject_birth_with_selection_and_warning,
};
pub use effects::{CalculationEffect, CalculationOutcome};
pub use input::{BirthData, CurrentData, IsoUtcData};
pub(crate) use model_document::check_subject_model;
pub use model_document::{
    check_coincident_groups, dated_subject_from_model_document, derive_coincident_groups,
    subject_from_model_document, subject_from_model_document_with, validate_ayanamsa_fields,
    validate_subject_model,
};
pub(crate) use model_document::{
    dated_subject_from_ordered_model_document, prepare_subject_model_document,
};
pub use pipeline::Execution as SubjectExecution;
pub(crate) use points::planetocentric_center_id;
pub use points::{SubjectStarReader, SubjectStarSample};
pub use prepared::PreparedSubject;
pub use selection::{BirthPointSelection, birth_active_points};

#[cfg(test)]
mod geometry_tests;
#[cfg(test)]
mod pipeline_contract;
