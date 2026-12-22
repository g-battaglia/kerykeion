//! Diagnostics from the selected backend, process environment and data directories.

use super::services::{Services, io_error, source_name};
use super::{Error, KNOWN_ENV, Result};
use kerykeion_core::backend::diagnostics::{CalculationModeStatus, LebInventory};
use serde_json::{Map, Value as Json, json};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

fn probe(call: impl FnOnce() -> Result<Json>) -> Result<Json> {
    match call() {
        Ok(value) => Ok(value),
        Err(error) => {
            let (class, message) = error.diagnostic()?;
            Ok(json!({"_error": format!("{class}: {message}")}))
        }
    }
}

/// Resolve the configured diagnostic directory without opening ephemeris data.
fn data_dir() -> Result<PathBuf> {
    let configured = crate::invocation_services::var_os("LIBEPHEMERIS_DATA_DIR");
    if let Some(configured) = configured.filter(|value| !value.is_empty()) {
        return Ok(PathBuf::from(configured.to_string_lossy().as_ref()));
    }
    let home = match crate::invocation_services::var_os("HOME") {
        Some(home) => Some(home),
        None => crate::invocation_services::account_home(None)
            .map_err(|error| Error::Primitive("OSError", error.to_string()))?,
    };
    let home = home
        .as_deref()
        .map_or_else(|| "~".into(), |home| home.to_string_lossy());
    Ok(Path::new(home.as_ref()).join(".libephemeris"))
}

pub(super) fn inventory_details(inventory: LebInventory) -> Result<Json> {
    let mut details = Map::new();
    details.insert("data_dir".into(), json!(data_dir()?.display().to_string()));
    details.insert("ready".into(), json!(inventory.ready));
    if let Some(error) = inventory.error {
        details.insert("error".into(), json!(error));
    } else {
        details.insert("file_count".into(), json!(inventory.files.len()));
        details.insert("body_count".into(), json!(inventory.body_count));
    }
    Ok(Json::Object(details))
}

fn inventory(services: &dyn Services) -> Result<Json> {
    let inventory = services.inventory()?.ok_or_else(|| {
        Error::Primitive(
            "AttributeError",
            "active ephemeris does not expose get_leb_inventory".into(),
        )
    })?;
    inventory_details(inventory)
}

fn swiss_detail(services: &dyn Services) -> Result<Json> {
    let identity = services.identity()?;
    let separator = if cfg!(windows) { ';' } else { ':' };
    let mut count = 0;
    for path in identity
        .requested_data_path
        .as_deref()
        .unwrap_or_default()
        .split(separator)
    {
        if path.is_empty() || !Path::new(path).is_dir() {
            continue;
        }
        match std::fs::read_dir(path) {
            Ok(entries) => {
                count += entries
                    .filter_map(std::result::Result::ok)
                    .filter(|entry| {
                        entry
                            .path()
                            .extension()
                            .is_some_and(|extension| extension == "se1")
                    })
                    .count();
            }
            Err(error) if error.kind() == ErrorKind::PermissionDenied => {}
            Err(error) => return Err(io_error(error)),
        }
    }
    Ok(json!({
        "engine": identity.engine.as_str(),
        "source": source_name(identity.source),
        "data_path": identity.data_path,
        "source_is_requested": identity.source_is_requested,
        "requested_source": source_name(identity.requested_source),
        "requested_data_path": identity.requested_data_path,
        "se1_count": count,
    }))
}

fn mode_values(services: &dyn Services, field: usize, getter: &str) -> Result<Json> {
    let CalculationModeStatus::LibEphemeris {
        mode,
        precision_tier,
        network_policy,
    } = services.mode()?
    else {
        return Err(Error::Primitive(
            "AttributeError",
            format!("active ephemeris does not expose {getter}"),
        ));
    };
    let values = [mode.as_str().to_owned(), precision_tier, network_policy];
    Ok(json!(values[field]))
}

/// Collect configured engine facts and availability without performing a calculation.
pub(super) fn gather(services: &dyn Services) -> Result<Map<String, Json>> {
    let mut state = Map::new();
    state.insert("kerykeion_version".into(), json!(env!("CARGO_PKG_VERSION")));
    state.insert("python_version".into(), Json::Null);
    state.insert("implementation".into(), Json::Null);
    state.insert(
        "platform".into(),
        json!(format!(
            "{}/{}",
            std::env::consts::OS,
            std::env::consts::ARCH
        )),
    );
    state.insert(
        "executable".into(),
        json!(
            std::env::current_exe()
                .map_err(io_error)?
                .display()
                .to_string()
        ),
    );
    let mut backend = probe(|| services.backend_name().map(Json::String))?;
    match services.identity() {
        Ok(identity) => {
            let name = match identity.engine.as_str() {
                "swiss" => "swisseph",
                other => other,
            };
            if !name.is_empty() {
                backend = json!(name);
            }
        }
        Err(error) => {
            error.diagnostic()?;
        }
    }
    state.insert("backend".into(), backend.clone());
    state.insert(
        "backend_version".into(),
        probe(|| services.backend_version().map(Json::String))?,
    );
    match backend.as_str() {
        Some("libephemeris") => {
            for (index, (field, getter)) in [
                ("calc_mode", "get_calc_mode"),
                ("precision_tier", "get_precision_tier"),
                ("network_policy", "get_network_policy"),
            ]
            .into_iter()
            .enumerate()
            {
                state.insert(
                    field.into(),
                    probe(|| mode_values(services, index, getter))?,
                );
            }
            state.insert("ephemeris".into(), probe(|| inventory(services))?);
        }
        Some("swisseph") => {
            state.insert("ephemeris".into(), probe(|| swiss_detail(services))?);
        }
        _ => {}
    }
    let mut environment = Map::new();
    for key in KNOWN_ENV {
        let value = crate::invocation_services::var_os(key)
            .map(|value| value.to_string_lossy().into_owned());
        environment.insert(key.into(), json!(value));
    }
    let cwd = crate::invocation_services::current_dir().map_err(io_error)?;
    environment.insert("_cwd_env_present".into(), json!(cwd.join(".env").exists()));
    state.insert("env".into(), Json::Object(environment));
    Ok(state)
}
