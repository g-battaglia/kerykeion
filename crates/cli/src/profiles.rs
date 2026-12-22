//! Internal CLI profile facade with explicit responsibility owners.
//!
//! Storage owns names and atomic IO; recipes own typed admission and overlays;
//! host preparation owns checked time context; acquisition owns command-local
//! diagnostics; flags and presentation retain their existing boundary policies.
//! Callers continue to use this facade rather than depending on child modules.

mod acquisition;
mod flags;
mod host;
mod presentation;
mod recipe;
mod save_command;
mod storage;

pub(crate) use acquisition::{
    StoredProfiles, cast_stored_subject, with_stored_profiles_and_output,
};
pub(crate) use flags::{run_subject_save, take_analysis_flag};
pub(crate) use host::{
    HostProfileContext, host_profile_failure, recipe_to_birth_data_host,
    recipe_to_birth_data_host_with_warning_output,
};
pub(crate) use presentation::{
    EnvelopeError, envelope_refusal, envelope_value, svg_refusal, typed_envelope,
    warning_lines_for, warning_lines_many, xml_refusal,
};
#[cfg(test)]
pub(crate) use recipe::coerce_set_scalar;
pub(crate) use recipe::{
    apply_calc_flag_pair, apply_set_flag_list, canonicalize_recipe_enums, overlay_natal_inline,
    recipe_geonames_fields, recipe_uses_birth, saved_profile_input,
};

pub(crate) use storage::{
    check_profile_name, default_profile_version, list_store_names, read_profile_text,
    resolve_profile_path, write_profile_atomic,
};
