//! Typed recipe projection, scalar admission, frame options and flag overlays.
//!
//! Stored `extra` values and explicit `--set` values deliberately retain their
//! distinct admission rules. Host preparation and its ordering remain separate.

#[cfg(test)]
mod tests;

use crate::{
    AstrologicalPoint, BirthData, BirthFlags, KerykeionError, ProfileRecipe,
    SETTABLE_RECIPE_FIELDS, SavedProfileInput, SubjectSaveFlags, ZodiacType, choose, py_repr,
    resolve_fixed_stars, resolve_house_system, resolve_perspective, resolve_points,
    resolve_sidereal_mode,
};

/// A loaded recipe → the ordered save/show document.
///
/// `extra` rides along untouched (a hand-written file may carry one; the
/// save path stores `None` like the pin). Numbers keep their JSON shapes:
/// floats print as `250.0`, integers as `7`, like the pinned pydantic dump.
pub(crate) fn saved_profile_input(recipe: &ProfileRecipe) -> SavedProfileInput {
    SavedProfileInput {
        name: recipe.name.clone(),
        mode: recipe.mode.clone(),
        date: recipe.date.clone(),
        time: recipe.time.clone(),
        seconds: recipe.seconds,
        iso_utc_time: recipe.iso_utc_time.clone(),
        lat: recipe.lat,
        lng: recipe.lng,
        tz_str: recipe.tz_str.clone(),
        city: recipe.city.clone(),
        nation: recipe.nation.clone(),
        online: recipe.online,
        altitude: recipe.altitude,
        is_dst: recipe.is_dst,
        zodiac_type: recipe.zodiac_type.clone(),
        sidereal_mode: recipe.sidereal_mode.clone(),
        houses_system_identifier: recipe.houses_system_identifier.clone(),
        perspective_type: recipe.perspective_type.clone(),
        geonames_username: recipe.geonames_username.clone(),
        cache_expire_after_days: recipe.cache_expire_after_days,
        active_points: recipe.active_points.clone(),
        active_fixed_stars: recipe.active_fixed_stars.clone(),
        custom_ayanamsa_t0: recipe.custom_ayanamsa_t0,
        custom_ayanamsa_ayan_t0: recipe.custom_ayanamsa_ayan_t0,
        calculate_lunar_phase: recipe.calculate_lunar_phase,
        calculate_dignities: recipe.calculate_dignities,
        calculate_nakshatra: recipe.calculate_nakshatra,
        calculate_gauquelin: recipe.calculate_gauquelin,
        calculate_nutation: recipe.calculate_nutation,
        calculate_local_space: recipe.calculate_local_space,
        extra: recipe.extra.clone(),
    }
}

/// Admit a JSON string without coercing booleans or numbers to text.
/// Both stored extras and explicit assignments use this scalar rule.
fn as_string(value: &serde_json::Value) -> Option<String> {
    value.as_str().map(str::to_owned)
}

/// Admit an integer or a whole JSON float using the existing i64 boundary rule.
/// Fractional numbers and nonnumeric values are rejected before assignment;
/// the shared conversion does not decide whether null clears or preserves a slot.
fn as_i64(value: &serde_json::Value) -> Option<i64> {
    match value {
        serde_json::Value::Number(number) => number.as_i64().or_else(|| {
            number
                .as_f64()
                .filter(|float| {
                    float.fract() == 0.0 && *float >= i64::MIN as f64 && *float <= i64::MAX as f64
                })
                .map(|float| float as i64)
        }),
        _ => None,
    }
}

/// Split comma-separated names, trimming each entry and dropping empty entries.
/// Array admission remains specific to stored extras, not explicit `--set`.
fn comma_names(text: &str) -> Vec<String> {
    text.split(',')
        .map(|part| part.trim().to_owned())
        .filter(|part| !part.is_empty())
        .collect()
}

/// Fold one stored `extra` value over its base recipe field.
///
/// Carried values overwrite the base unconditionally. Null clears a slot;
/// unknown keys are ignored. Name lists accept arrays of strings as well as
/// comma-separated text, unlike explicit `--set` assignments.
///
/// # Errors
/// A known field with a value of the wrong shape is invalid input (exit 4).
/// The diagnostic identifies the profile, key and offending JSON value.
pub(super) fn apply_extra_value(
    spec: &str,
    recipe: &mut ProfileRecipe,
    key: &str,
    value: &serde_json::Value,
) -> Result<(), KerykeionError> {
    fn as_strings(value: &serde_json::Value) -> Option<Vec<String>> {
        match value {
            serde_json::Value::Array(items) => items
                .iter()
                .map(|item| match item {
                    serde_json::Value::String(text) => Some(text.clone()),
                    _ => None,
                })
                .collect(),
            serde_json::Value::String(text) => Some(comma_names(text)),
            _ => None,
        }
    }
    let bad_type = || {
        KerykeionError::InvalidConfiguration(format!(
            "profile {} sets {} to a value of the wrong type (got {value}); fix the recipe.",
            py_repr(spec),
            py_repr(key),
        ))
    };
    if value.is_null() {
        match key {
            "name" => recipe.name = None,
            "mode" => recipe.mode = None,
            "date" => recipe.date = None,
            "time" => recipe.time = None,
            "seconds" => recipe.seconds = None,
            "iso_utc_time" => recipe.iso_utc_time = None,
            "lat" => recipe.lat = None,
            "lng" => recipe.lng = None,
            "tz_str" => recipe.tz_str = None,
            "city" => recipe.city = None,
            "nation" => recipe.nation = None,
            "online" => recipe.online = None,
            "altitude" => recipe.altitude = None,
            "is_dst" => recipe.is_dst = None,
            "zodiac_type" => recipe.zodiac_type = None,
            "sidereal_mode" => recipe.sidereal_mode = None,
            "houses_system_identifier" => recipe.houses_system_identifier = None,
            "perspective_type" => recipe.perspective_type = None,
            "geonames_username" => recipe.geonames_username = None,
            "cache_expire_after_days" => recipe.cache_expire_after_days = None,
            "active_points" => recipe.active_points = None,
            "active_fixed_stars" => recipe.active_fixed_stars = None,
            "custom_ayanamsa_t0" => recipe.custom_ayanamsa_t0 = None,
            "custom_ayanamsa_ayan_t0" => recipe.custom_ayanamsa_ayan_t0 = None,
            "calculate_lunar_phase" => recipe.calculate_lunar_phase = None,
            "calculate_dignities" => recipe.calculate_dignities = None,
            "calculate_nakshatra" => recipe.calculate_nakshatra = None,
            "calculate_gauquelin" => recipe.calculate_gauquelin = None,
            "calculate_nutation" => recipe.calculate_nutation = None,
            "calculate_local_space" => recipe.calculate_local_space = None,
            _ => {}
        }
        return Ok(());
    }
    match key {
        "name" => recipe.name = Some(as_string(value).ok_or_else(bad_type)?),
        "mode" => recipe.mode = Some(as_string(value).ok_or_else(bad_type)?),
        "date" => recipe.date = Some(as_string(value).ok_or_else(bad_type)?),
        "time" => recipe.time = Some(as_string(value).ok_or_else(bad_type)?),
        "seconds" => recipe.seconds = Some(as_i64(value).ok_or_else(bad_type)?),
        "iso_utc_time" => recipe.iso_utc_time = Some(as_string(value).ok_or_else(bad_type)?),
        "lat" => recipe.lat = Some(value.as_f64().ok_or_else(bad_type)?),
        "lng" => recipe.lng = Some(value.as_f64().ok_or_else(bad_type)?),
        "tz_str" => recipe.tz_str = Some(as_string(value).ok_or_else(bad_type)?),
        "city" => recipe.city = Some(as_string(value).ok_or_else(bad_type)?),
        "nation" => recipe.nation = Some(as_string(value).ok_or_else(bad_type)?),
        "online" => recipe.online = Some(coerce_set_bool(value).ok_or_else(bad_type)?),
        "altitude" => recipe.altitude = Some(value.as_f64().ok_or_else(bad_type)?),
        "is_dst" => recipe.is_dst = Some(coerce_set_bool(value).ok_or_else(bad_type)?),
        "zodiac_type" => recipe.zodiac_type = Some(as_string(value).ok_or_else(bad_type)?),
        "sidereal_mode" => recipe.sidereal_mode = Some(as_string(value).ok_or_else(bad_type)?),
        "houses_system_identifier" => {
            recipe.houses_system_identifier = Some(as_string(value).ok_or_else(bad_type)?);
        }
        "perspective_type" => {
            recipe.perspective_type = Some(as_string(value).ok_or_else(bad_type)?);
        }
        "geonames_username" => {
            recipe.geonames_username = Some(as_string(value).ok_or_else(bad_type)?);
        }
        "cache_expire_after_days" => {
            recipe.cache_expire_after_days = Some(as_i64(value).ok_or_else(bad_type)?);
        }
        "active_points" => {
            recipe.active_points = Some(as_strings(value).ok_or_else(bad_type)?);
        }
        "active_fixed_stars" => {
            recipe.active_fixed_stars = Some(as_strings(value).ok_or_else(bad_type)?);
        }
        "custom_ayanamsa_t0" => {
            recipe.custom_ayanamsa_t0 = Some(value.as_f64().ok_or_else(bad_type)?);
        }
        "custom_ayanamsa_ayan_t0" => {
            recipe.custom_ayanamsa_ayan_t0 = Some(value.as_f64().ok_or_else(bad_type)?);
        }
        "calculate_lunar_phase" => {
            recipe.calculate_lunar_phase = Some(coerce_set_bool(value).ok_or_else(bad_type)?);
        }
        "calculate_dignities" => {
            recipe.calculate_dignities = Some(coerce_set_bool(value).ok_or_else(bad_type)?);
        }
        "calculate_nakshatra" => {
            recipe.calculate_nakshatra = Some(coerce_set_bool(value).ok_or_else(bad_type)?);
        }
        "calculate_gauquelin" => {
            recipe.calculate_gauquelin = Some(coerce_set_bool(value).ok_or_else(bad_type)?);
        }
        "calculate_nutation" => {
            recipe.calculate_nutation = Some(coerce_set_bool(value).ok_or_else(bad_type)?);
        }
        "calculate_local_space" => {
            recipe.calculate_local_space = Some(coerce_set_bool(value).ok_or_else(bad_type)?);
        }
        _ => {}
    }
    Ok(())
}

/// Apply the frame/enrichment tail shared by the birth and ISO-UTC recipe
/// arms: the horizon-enrichment toggles, then zodiac, sidereal,
/// houses, perspective, points and stars. Gauquelin and local space thread
/// through `BirthData.calculate_gauquelin` / `calculate_local_space` into
/// the local-space and Gauquelin enrichments, like the pin running them through the
/// factory; nutation threads through `BirthData.calculate_nutation` since
/// the ECL_NUT serving slice.
pub(super) fn finish_recipe_frame(
    _spec: &str,
    recipe: &ProfileRecipe,
    mut data: BirthData,
) -> Result<BirthData, KerykeionError> {
    data.calculate_nutation = recipe.calculate_nutation.unwrap_or(false);
    data.calculate_gauquelin = recipe.calculate_gauquelin.unwrap_or(false);
    data.calculate_local_space = recipe.calculate_local_space.unwrap_or(false);
    if let Some(zodiac) = choose(
        recipe.zodiac_type.as_deref(),
        &["Tropical", "Sidereal"],
        "zodiac",
    )? {
        data.zodiac_type = match zodiac.as_str() {
            "Tropical" => ZodiacType::Tropical,
            _ => ZodiacType::Sidereal,
        };
    }
    data.sidereal_mode = resolve_sidereal_mode(recipe.sidereal_mode.as_deref())?;
    if let Some(system) = resolve_house_system(recipe.houses_system_identifier.as_deref())? {
        data.houses_system = system;
    }
    if let Some(perspective) = resolve_perspective(recipe.perspective_type.as_deref())? {
        data.perspective_type = perspective;
    }
    if let Some(names) = recipe.active_points.clone() {
        let mut points = Vec::with_capacity(names.len());
        for name in &names {
            points.push(AstrologicalPoint::parse(name)?);
        }
        data.active_points = Some(points);
    }
    data.active_fixed_stars = recipe.active_fixed_stars.clone();
    Ok(data)
}

/// Preserve recipe credentials and the representable legacy typed TTL view.
/// Signed Source days remain in the private invocation context until an actual
/// cache lookup. Unused negative/large values are not eager input errors; the
/// public BirthData compatibility field keeps its existing u32 representation.
pub(crate) fn recipe_geonames_fields(recipe: &ProfileRecipe) -> (Option<String>, Option<u32>) {
    (
        recipe.geonames_username.clone(),
        recipe
            .cache_expire_after_days
            .map(|days| u32::try_from(days.max(0)).unwrap_or(u32::MAX)),
    )
}

/// Select the existing ISO recipe arm after merge/overlay.
/// Explicit ISO mode selects ISO; a modeless recipe does so only for a nonempty
/// ISO string, regardless of carried date/time fields. Empty strings are false,
/// while whitespace stays present. This performs no parsing, lookup or conversion.
pub(super) fn recipe_uses_iso(recipe: &ProfileRecipe) -> bool {
    recipe.mode.as_deref() == Some("iso_utc")
        || (recipe.mode.is_none()
            && recipe
                .iso_utc_time
                .as_deref()
                .is_some_and(|value| !value.is_empty()))
}

/// Select recipes reaching the existing birth arm after merge/overlay.
/// Current and ISO keep their separate owners; all other modes retain the
/// original birth tail. Callers use this shared selection for the render gate,
/// not as validation or as a second moment preparation policy.
pub(crate) fn recipe_uses_birth(recipe: &ProfileRecipe) -> bool {
    recipe.mode.as_deref() != Some("current") && !recipe_uses_iso(recipe)
}

/// Project the shared checked CLI scalar owner into a JSON profile value.
/// Integer capacity errors propagate before field validation. Nonfinite floats
/// fail explicitly because native JSON cannot represent them; no string/null
/// fallback hides the limitation. Surviving text keeps its original whitespace.
pub(crate) fn coerce_set_scalar(raw: &str) -> Result<serde_json::Value, KerykeionError> {
    use crate::call::cli_introspect::{CoercedValue, coerce_scalar};
    Ok(match coerce_scalar(raw)? {
        CoercedValue::Bool(value) => serde_json::Value::Bool(value),
        CoercedValue::Null => serde_json::Value::Null,
        CoercedValue::Int(value) => serde_json::json!(value),
        CoercedValue::Float(value) => serde_json::Number::from_f64(value)
            .map(serde_json::Value::Number)
            .ok_or_else(|| {
                KerykeionError::InvalidConfiguration(
                    "nonfinite value cannot be represented by the native JSON profile".to_owned(),
                )
            })?,
        CoercedValue::Str(value) => serde_json::Value::String(value),
        _ => unreachable!("scalar owner never returns a collection/model"),
    })
}

/// A `--set` boolean in the shape the pinned pydantic field accepts.
///
/// `coerce_scalar` only maps `true`/`false`, but the `ProfileInput`
/// boolean fields then run pydantic coercion, which also takes
/// `yes`/`no`/`1`/`0`/`on`/`off` (and `1`/`0` as JSON numbers).
fn coerce_set_bool(raw: &serde_json::Value) -> Option<bool> {
    match raw {
        serde_json::Value::Bool(flag) => Some(*flag),
        serde_json::Value::Number(number) => match number.as_i64() {
            Some(1) => Some(true),
            Some(0) => Some(false),
            _ => None,
        },
        serde_json::Value::String(text) => match text.to_lowercase().as_str() {
            "true" | "yes" | "1" | "on" => Some(true),
            "false" | "no" | "0" | "off" => Some(false),
            _ => None,
        },
        _ => None,
    }
}

/// Assign one coerced `--set` value to its typed recipe slot.
///
/// Null leaves the current slot unchanged; it does not clear a stored value as
/// an `extra` null does. Name lists accept only comma-separated text here.
///
/// # Errors
/// A nonnull value of the wrong shape or an unknown key is invalid input
/// (exit 4). Scalar coercion and field-name admission occur before this stage.
fn assign_set_value(
    recipe: &mut ProfileRecipe,
    key: &str,
    value: &serde_json::Value,
) -> Result<(), KerykeionError> {
    if value.is_null() {
        return Ok(());
    }
    let bad_type = || {
        KerykeionError::InvalidConfiguration(format!(
            "--set {key} has the wrong type for a profile field (got {value}); pass a matching value."
        ))
    };
    match key {
        "name" => recipe.name = Some(as_string(value).ok_or_else(bad_type)?),
        "mode" => recipe.mode = Some(as_string(value).ok_or_else(bad_type)?),
        "date" => recipe.date = Some(as_string(value).ok_or_else(bad_type)?),
        "time" => recipe.time = Some(as_string(value).ok_or_else(bad_type)?),
        "iso_utc_time" => recipe.iso_utc_time = Some(as_string(value).ok_or_else(bad_type)?),
        "tz_str" => recipe.tz_str = Some(as_string(value).ok_or_else(bad_type)?),
        "city" => recipe.city = Some(as_string(value).ok_or_else(bad_type)?),
        "nation" => recipe.nation = Some(as_string(value).ok_or_else(bad_type)?),
        "zodiac_type" => recipe.zodiac_type = Some(as_string(value).ok_or_else(bad_type)?),
        "sidereal_mode" => recipe.sidereal_mode = Some(as_string(value).ok_or_else(bad_type)?),
        "houses_system_identifier" => {
            recipe.houses_system_identifier = Some(as_string(value).ok_or_else(bad_type)?);
        }
        "perspective_type" => {
            recipe.perspective_type = Some(as_string(value).ok_or_else(bad_type)?);
        }
        "geonames_username" => {
            recipe.geonames_username = Some(as_string(value).ok_or_else(bad_type)?);
        }
        "seconds" => {
            recipe.seconds = Some(as_i64(value).ok_or_else(bad_type)?);
        }
        "cache_expire_after_days" => {
            recipe.cache_expire_after_days = Some(as_i64(value).ok_or_else(bad_type)?);
        }
        "lat" => recipe.lat = Some(value.as_f64().ok_or_else(bad_type)?),
        "lng" => recipe.lng = Some(value.as_f64().ok_or_else(bad_type)?),
        "altitude" => recipe.altitude = Some(value.as_f64().ok_or_else(bad_type)?),
        "custom_ayanamsa_t0" => {
            recipe.custom_ayanamsa_t0 = Some(value.as_f64().ok_or_else(bad_type)?);
        }
        "custom_ayanamsa_ayan_t0" => {
            recipe.custom_ayanamsa_ayan_t0 = Some(value.as_f64().ok_or_else(bad_type)?);
        }
        "online" => recipe.online = Some(coerce_set_bool(value).ok_or_else(bad_type)?),
        "is_dst" => recipe.is_dst = Some(coerce_set_bool(value).ok_or_else(bad_type)?),
        "calculate_lunar_phase" => {
            recipe.calculate_lunar_phase = Some(coerce_set_bool(value).ok_or_else(bad_type)?);
        }
        "calculate_dignities" => {
            recipe.calculate_dignities = Some(coerce_set_bool(value).ok_or_else(bad_type)?);
        }
        "calculate_nakshatra" => {
            recipe.calculate_nakshatra = Some(coerce_set_bool(value).ok_or_else(bad_type)?);
        }
        "calculate_gauquelin" => {
            recipe.calculate_gauquelin = Some(coerce_set_bool(value).ok_or_else(bad_type)?);
        }
        "calculate_nutation" => {
            recipe.calculate_nutation = Some(coerce_set_bool(value).ok_or_else(bad_type)?);
        }
        "calculate_local_space" => {
            recipe.calculate_local_space = Some(coerce_set_bool(value).ok_or_else(bad_type)?);
        }
        "active_points" => {
            recipe.active_points = Some(comma_names(value.as_str().ok_or_else(bad_type)?));
        }
        "active_fixed_stars" => {
            recipe.active_fixed_stars = Some(comma_names(value.as_str().ok_or_else(bad_type)?));
        }
        _ => {
            return Err(KerykeionError::InvalidConfiguration(format!(
                "--set {} is not a profile field (known: {}).",
                py_repr(key),
                SETTABLE_RECIPE_FIELDS.join(", ")
            )));
        }
    }
    Ok(())
}

/// One `--with`/`--without` feature → its `calculate_*` recipe key.
///
/// Mirrors `subject_resolver._calc_param` (the `calculate_` prefix is
/// optional, matching is case-insensitive); anything else names the six
/// short features verbatim, like the pinned `sorted(_CALC_KEYS)` list.
fn calc_param(feature: &str) -> Result<&'static str, KerykeionError> {
    const FEATURES: [&str; 6] = [
        "dignities",
        "gauquelin",
        "local_space",
        "lunar_phase",
        "nakshatra",
        "nutation",
    ];
    let key = feature.trim().to_lowercase();
    let key = key.strip_prefix("calculate_").unwrap_or(&key);
    match key {
        "dignities" => Ok("calculate_dignities"),
        "gauquelin" => Ok("calculate_gauquelin"),
        "local_space" => Ok("calculate_local_space"),
        "lunar_phase" => Ok("calculate_lunar_phase"),
        "nakshatra" => Ok("calculate_nakshatra"),
        "nutation" => Ok("calculate_nutation"),
        _ => Err(KerykeionError::InvalidConfiguration(format!(
            "unknown feature {} for --with/--without; choose from {}.",
            py_repr(feature),
            FEATURES.join(", ")
        ))),
    }
}

/// Apply one `--with` list then one `--without` list onto a recipe, the
/// pinned `merge_inputs` order (profile → inline → `--with` → `--without` →
/// `--set`): `--without` wins when both name a feature.
///
/// Shared by `subject save`, the `natal -s` overlay and the inline
/// `natal`/`now` seed, so the toggle precedence is identical everywhere.
pub(crate) fn apply_calc_flag_pair(
    recipe: &mut ProfileRecipe,
    with_flags: &[String],
    without_flags: &[String],
) -> Result<(), KerykeionError> {
    for feature in with_flags {
        match calc_param(feature)? {
            "calculate_lunar_phase" => recipe.calculate_lunar_phase = Some(true),
            "calculate_dignities" => recipe.calculate_dignities = Some(true),
            "calculate_nakshatra" => recipe.calculate_nakshatra = Some(true),
            "calculate_gauquelin" => recipe.calculate_gauquelin = Some(true),
            "calculate_nutation" => recipe.calculate_nutation = Some(true),
            _ => recipe.calculate_local_space = Some(true),
        }
    }
    for feature in without_flags {
        match calc_param(feature)? {
            "calculate_lunar_phase" => recipe.calculate_lunar_phase = Some(false),
            "calculate_dignities" => recipe.calculate_dignities = Some(false),
            "calculate_nakshatra" => recipe.calculate_nakshatra = Some(false),
            "calculate_gauquelin" => recipe.calculate_gauquelin = Some(false),
            "calculate_nutation" => recipe.calculate_nutation = Some(false),
            _ => recipe.calculate_local_space = Some(false),
        }
    }
    Ok(())
}

/// Apply one `--set` list onto a recipe, the pinned `_apply_set_flags` arm:
/// `key=value` shape, no private keys, whitelisted against the
/// `ProfileInput` fields (`extra` excluded), coerced like `subject save`.
///
/// A value of the wrong shape is invalid input (exit 4): the pin stores the
/// raw value and fails later at `Profile(...)`/factory time (also exit 4 via
/// the `ValidationError` arm), so the exit class is exact and only the
/// wording is the documented adaptation. Shared by `subject save`, the
/// `natal -s` overlay and the inline `natal`/`now` seed.
pub(crate) fn apply_set_flag_list(
    recipe: &mut ProfileRecipe,
    set_flags: &[String],
) -> Result<(), KerykeionError> {
    for item in set_flags {
        let Some((key, raw)) = item.split_once('=') else {
            return Err(KerykeionError::InvalidConfiguration(format!(
                "--set expects key=value, got {}",
                py_repr(item)
            )));
        };
        let key = key.trim().to_owned();
        let raw = raw.trim();
        if key.starts_with('_') {
            return Err(KerykeionError::InvalidConfiguration(format!(
                "--set refuses private parameter {}",
                py_repr(&key)
            )));
        }
        if !SETTABLE_RECIPE_FIELDS.contains(&key.as_str()) {
            return Err(KerykeionError::InvalidConfiguration(format!(
                "--set {} is not a profile field (known: {}).",
                py_repr(&key),
                SETTABLE_RECIPE_FIELDS.join(", ")
            )));
        }
        assign_set_value(recipe, &key, &coerce_set_scalar(raw)?)?;
    }
    Ok(())
}

/// Canonicalise the enum-shaped recipe values wherever they came from (flag,
/// stored recipe or `--set`), the pinned `merge_inputs` post-`--set` arm.
pub(crate) fn canonicalize_recipe_enums(recipe: &mut ProfileRecipe) -> Result<(), KerykeionError> {
    if recipe.sidereal_mode.is_some() {
        recipe.sidereal_mode = resolve_sidereal_mode(recipe.sidereal_mode.as_deref())?
            .map(|mode| mode.as_str().to_owned());
    }
    if recipe.perspective_type.is_some() {
        recipe.perspective_type = resolve_perspective(recipe.perspective_type.as_deref())?
            .map(|perspective| perspective.as_str().to_owned());
    }
    Ok(())
}

/// Parse one save float flag now (the pinned argparse `type=float`
/// conversion at save time); the binary's exit-4 convention applies, like
/// every other numeric flag here.
fn parse_save_number(raw: &str, flag: &str) -> Result<f64, KerykeionError> {
    // `inf`/`nan` parse as floats but serde_json cannot serialize them, so
    // they are refused here instead of corrupting the saved recipe.
    let value: f64 = raw.parse().map_err(|_| {
        KerykeionError::InvalidConfiguration(format!(
            "invalid {flag} value {raw:?}; pass a number."
        ))
    })?;
    if value.is_finite() {
        Ok(value)
    } else {
        Err(KerykeionError::InvalidConfiguration(format!(
            "invalid {flag} value {raw:?}; pass a finite number."
        )))
    }
}

/// Inline `subject save` flags → the merged recipe, the no-profile arm of
/// `subject_resolver.merge_inputs`.
///
/// Only given flags travel; enum-shaped values are canonicalised wherever
/// they came from (flag or `--set`); the coordinate, online, city and mode
/// rules run in pin order with verbatim texts. City/online/ISO-UTC recipes
/// persist like the pin (resolution failures surface at rebuild time, with
/// the `recipe_to_birth_data` texts).
pub(super) fn build_profile_recipe(
    flags: &SubjectSaveFlags,
) -> Result<ProfileRecipe, KerykeionError> {
    let mut recipe = ProfileRecipe {
        name: flags.name.clone(),
        date: flags.date.clone(),
        time: flags.time.clone(),
        iso_utc_time: flags.iso_utc.clone(),
        tz_str: flags.tz.clone(),
        city: flags.city.clone(),
        nation: flags.nation.clone(),
        zodiac_type: flags.zodiac.clone(),
        ..ProfileRecipe::default()
    };
    if let Some(raw) = flags.seconds.as_deref() {
        let seconds: i64 = raw.parse().map_err(|_| {
            KerykeionError::InvalidConfiguration(format!("seconds out of range in {raw:?}"))
        })?;
        recipe.seconds = Some(seconds);
    }
    if let Some(raw) = flags.lat.as_deref() {
        recipe.lat = Some(parse_save_number(raw, "--lat")?);
    }
    if let Some(raw) = flags.lng.as_deref() {
        recipe.lng = Some(parse_save_number(raw, "--lng")?);
    }
    if let Some(raw) = flags.altitude.as_deref() {
        recipe.altitude = Some(parse_save_number(raw, "--altitude")?);
    }
    if flags.sidereal_mode.is_some() {
        recipe.sidereal_mode = resolve_sidereal_mode(flags.sidereal_mode.as_deref())?
            .map(|mode| mode.as_str().to_owned());
    }
    if flags.houses.is_some() {
        recipe.houses_system_identifier =
            resolve_house_system(flags.houses.as_deref())?.map(|system| system.code().to_string());
    }
    if flags.perspective.is_some() {
        recipe.perspective_type = resolve_perspective(flags.perspective.as_deref())?
            .map(|perspective| perspective.as_str().to_owned());
    }
    if flags.points.is_some() {
        recipe.active_points = resolve_points(flags.points.as_deref())?;
    }
    if flags.fixed_stars.is_some() {
        recipe.active_fixed_stars = resolve_fixed_stars(flags.fixed_stars.as_deref())?;
    }
    apply_calc_flag_pair(&mut recipe, &flags.with_flags, &flags.without_flags)?;
    apply_set_flag_list(&mut recipe, &flags.set_flags)?;
    canonicalize_recipe_enums(&mut recipe)?;

    let partial = [
        ("--lat", recipe.lat.is_some()),
        ("--lng", recipe.lng.is_some()),
        ("--tz", recipe.tz_str.is_some()),
    ];
    let partial: Vec<&str> = partial
        .iter()
        .filter(|(_, is_given)| *is_given)
        .map(|(flag, _)| *flag)
        .collect();
    if !partial.is_empty() && partial.len() < 3 {
        return Err(KerykeionError::InvalidConfiguration(format!(
            "coordinates are all-or-nothing: only {} given. Pass --lat, --lng and --tz together, or none of them (and let the city/geocode default supply the place); a partial group silently mixes your values with geocoded defaults.",
            partial.join(", ")
        )));
    }

    if flags.online && flags.offline {
        return Err(KerykeionError::InvalidConfiguration(
            "--online and --offline are mutually exclusive; pass one (or use --no-online, which means the same as --offline).".to_owned(),
        ));
    }
    if flags.online {
        recipe.online = Some(true);
    } else if flags.offline {
        recipe.online = Some(false);
    } else if recipe.online.is_none() {
        recipe.online =
            Some(recipe.lat.is_none() || recipe.lng.is_none() || recipe.tz_str.is_none());
    }

    if recipe.city.is_some()
        && (recipe.lat.is_some() || recipe.lng.is_some() || recipe.tz_str.is_some())
    {
        return Err(KerykeionError::InvalidConfiguration(
            "pass either --city or --lat/--lng/--tz, not both: mixing them silently picks one place and drops the other.".to_owned(),
        ));
    }
    if recipe.city.is_some() && recipe.online == Some(false) {
        return Err(KerykeionError::InvalidConfiguration(
            "--city cannot be resolved with --offline; drop it (geocoding needs the network) or pass --lat/--lng/--tz for an offline subject.".to_owned(),
        ));
    }

    if flags.iso_utc.is_some() {
        recipe.mode = Some("iso_utc".to_owned());
    } else if flags.date.is_some() || flags.time.is_some() {
        recipe.mode = Some("birth".to_owned());
    } else if recipe.mode.is_none() {
        recipe.mode = Some(
            if recipe_uses_iso(&recipe) {
                "iso_utc"
            } else {
                "birth"
            }
            .to_owned(),
        );
    }
    Ok(recipe)
}

/// Overlay `natal` inline flags onto a stored recipe, the profile arm of
/// `subject_resolver.merge_inputs`.
///
/// Only given flags travel (profile → inline → `--with`/`--without` →
/// `--set`, like the pin); enum-shaped values are canonicalised wherever
/// they came from (flag, recipe or `--set`); the online default follows the
/// merged coordinates, and the mode follows what is actually present:
/// inline `--date`/`--time` re-pin a stale recipe mode to `birth`, like the
/// pin. Inline online/city/ISO-UTC flags ride onto the recipe like the pin's
/// merge (explicit inline wins); actual lookups use the same native Source
/// cache/session and acquisition defaults as direct factory calls.
pub(crate) fn overlay_natal_inline(
    recipe: &mut ProfileRecipe,
    flags: &BirthFlags,
) -> Result<(), KerykeionError> {
    if let Some(name) = flags.name.clone() {
        recipe.name = Some(name);
    }
    if let Some(date) = flags.date.clone() {
        recipe.date = Some(date);
    }
    if let Some(time) = flags.time.clone() {
        recipe.time = Some(time);
    }
    if let Some(raw) = flags.seconds.as_deref() {
        let seconds: i64 = raw.parse().map_err(|_| {
            KerykeionError::InvalidConfiguration(format!("seconds out of range in {raw:?}"))
        })?;
        recipe.seconds = Some(seconds);
    }
    if let Some(iso) = flags.iso_utc.clone() {
        recipe.iso_utc_time = Some(iso);
    }
    if let Some(raw) = flags.lat.as_deref() {
        recipe.lat = Some(parse_save_number(raw, "--lat")?);
    }
    if let Some(raw) = flags.lng.as_deref() {
        recipe.lng = Some(parse_save_number(raw, "--lng")?);
    }
    if let Some(tz) = flags.tz.clone() {
        recipe.tz_str = Some(tz);
    }
    if let Some(city) = flags.city.clone() {
        recipe.city = Some(city);
    }
    if let Some(nation) = flags.nation.clone() {
        recipe.nation = Some(nation);
    }
    if flags.online.is_some() {
        recipe.online = flags.online;
    }
    if let Some(raw) = flags.altitude.as_deref() {
        recipe.altitude = Some(parse_save_number(raw, "--altitude")?);
    }
    if let Some(zodiac) = flags.zodiac.clone() {
        recipe.zodiac_type = Some(zodiac);
    }
    if let Some(sidereal) = flags.sidereal_mode.clone() {
        recipe.sidereal_mode = Some(sidereal);
    }
    if flags.houses.is_some() {
        recipe.houses_system_identifier =
            resolve_house_system(flags.houses.as_deref())?.map(|system| system.code().to_string());
    }
    if let Some(perspective) = flags.perspective.clone() {
        recipe.perspective_type = Some(perspective);
    }
    if flags.points.is_some() {
        recipe.active_points = resolve_points(flags.points.as_deref())?;
    }
    if flags.fixed_stars.is_some() {
        recipe.active_fixed_stars = resolve_fixed_stars(flags.fixed_stars.as_deref())?;
    }
    apply_calc_flag_pair(recipe, &flags.with_flags, &flags.without_flags)?;
    apply_set_flag_list(recipe, &flags.set_flags)?;
    canonicalize_recipe_enums(recipe)?;

    // No online inference here: `recipe_to_birth_data` merges (explicit
    // inline `--online`/`--offline` already folded above, else the stored
    // value, else inferred from missing coordinates) and keeps the
    // explicit-vs-inferred distinction for the lookup intent.

    if flags.iso_utc.is_some() {
        recipe.mode = Some("iso_utc".to_owned());
    } else if flags.date.is_some() || flags.time.is_some() {
        recipe.mode = Some("birth".to_owned());
    } else if recipe.mode.is_none() {
        recipe.mode = Some(
            if recipe_uses_iso(recipe) {
                "iso_utc"
            } else {
                "birth"
            }
            .to_owned(),
        );
    }
    Ok(())
}
