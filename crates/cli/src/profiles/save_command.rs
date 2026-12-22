//! Save a profile recipe with its metadata before atomically installing it.

use crate::{GlobalFlags, KerykeionError, Outcome, Path, SavedProfile, SubjectSaveFlags};

fn save_profile(
    mut flags: SubjectSaveFlags,
    store: &Path,
    app_dir: Option<&Path>,
) -> Result<Outcome, KerykeionError> {
    let name = flags.store_name.as_deref().ok_or_else(|| {
        KerykeionError::InternalError(
            "native profile save adapter: unknown attribute receiver".into(),
        )
    })?;
    if name.ends_with(".json") {
        return Err(KerykeionError::InvalidConfiguration(
            crate::call::cli_handlers::PROFILE_JSON_NAME_REFUSAL.into(),
        ));
    }
    if flags.name.as_deref().is_none_or(str::is_empty) {
        flags.name = Some(name.to_owned());
    }

    let recipe = super::recipe::build_profile_recipe(&flags)?;
    // The profile caption is independent of the recipe's --set name override.
    let display_name = flags.name.unwrap_or_default();
    let input = super::saved_profile_input(&recipe);
    let meta = super::storage::profile_metadata();

    super::check_profile_name(name)?;
    super::storage::ensure_store_dir(store, app_dir)?;
    let path = store.join(format!("{name}.json"));
    let body = serde_json::to_string_pretty(&SavedProfile {
        kerykeion_profile: 1,
        name: display_name,
        input,
        meta: &meta,
    })
    .map_err(|error| KerykeionError::InternalError(error.to_string()))?;
    super::write_profile_atomic(&path, &body)?;

    Ok(Outcome::ok(
        format!("{}\n", path.display()),
        format!(
            "Saved profile {} ({}).\n",
            crate::py_repr(name),
            path.display()
        ),
    ))
}

/// Save the selected profile and emit its path only after the atomic write.
pub(super) fn run(
    flags: SubjectSaveFlags,
    store: &Path,
    app_dir: Option<&Path>,
    globals: GlobalFlags,
) -> Outcome {
    match save_profile(flags, store, app_dir) {
        Ok(outcome) => outcome,
        Err(error) => crate::fail_with(&error, globals.traceback),
    }
}
