//! Install checks over diagnostics and one native subject calculation.

#[cfg(not(unix))]
use super::Error;
use super::Result;
use super::presentation::{raw_text, truth};
use super::services::{Services, io_error};
use kerykeion_core::subjects::subject::BirthData;
use serde::Serialize;
use serde_json::{Map, Value as Json, json};

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Status {
    Pass,
    Warn,
    Fail,
}

#[derive(Serialize)]
pub(super) struct Check {
    pub(super) check: &'static str,
    pub(super) status: Status,
    pub(super) detail: String,
}

impl Check {
    fn new(check: &'static str, passed: Option<bool>, detail: String) -> Self {
        let status = match passed {
            Some(true) => Status::Pass,
            Some(false) => Status::Fail,
            None => Status::Warn,
        };
        Self {
            check,
            status,
            detail,
        }
    }
}

pub(super) fn failed_count(checks: &[Check]) -> usize {
    checks
        .iter()
        .filter(|check| check.status == Status::Fail)
        .count()
}

fn ephemeris(state: &Map<String, Json>) -> Check {
    let ephemeris = state.get("ephemeris").unwrap_or(&Json::Null);
    let (passed, detail) = if let Some(error) = ephemeris.get("error") {
        (Some(false), format!("inventory error: {}", raw_text(error)))
    } else if state.get("backend").and_then(Json::as_str) == Some("libephemeris") {
        let ready = truth(&ephemeris["ready"]);
        let dir = raw_text(&ephemeris["data_dir"]);
        let detail = if ready {
            let count = ephemeris
                .get("file_count")
                .map_or_else(|| "0".into(), raw_text);
            format!("{count} file(s) in {dir}")
        } else {
            format!("reader not ready in {dir}")
        };
        (Some(ready), detail)
    } else {
        let zero = json!(0);
        let count = ephemeris.get("se1_count").unwrap_or(&zero);
        let path = &ephemeris["requested_data_path"];
        let configured = if truth(path) {
            raw_text(path)
        } else {
            "native lookup".into()
        };
        (
            truth(count).then_some(true),
            format!("{} .se1 file(s) available at {configured}", raw_text(count)),
        )
    };
    Check::new("ephemeris data", passed, detail)
}

fn permissions(services: &dyn Services) -> Result<(Option<bool>, String)> {
    let store = services.store()?;
    if !store.is_dir() {
        return Ok((None, format!("{} does not exist yet", store.display())));
    }
    let metadata = std::fs::metadata(&store).map_err(io_error)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = metadata.permissions().mode() & 0o777;
        let suffix = if mode == 0o700 {
            ""
        } else {
            " (expected 0o700)"
        };
        Ok((
            (mode == 0o700).then_some(true),
            format!("{} is 0o{mode:o}{suffix}", store.display()),
        ))
    }
    #[cfg(not(unix))]
    {
        drop(metadata);
        Err(Error::Primitive(
            "AttributeError",
            "native permission bits are unavailable".into(),
        ))
    }
}

fn sample(services: &dyn Services) -> Result<Check> {
    let input = BirthData {
        name: "check".into(),
        year: Some(2000),
        month: Some(1),
        day: Some(1),
        hour: Some(12),
        minute: Some(0),
        lat: Some(51.5),
        lng: Some(-0.12),
        tz_str: Some("Europe/London".into()),
        online: false,
        suppress_geonames_warning: true,
        ..BirthData::default()
    };
    let (passed, detail) = match services.sample_sign(&input) {
        Ok(sign) => (
            sign.is_some(),
            format!(
                "2000-01-01 natal: Sun in {}",
                sign.as_deref().unwrap_or("?")
            ),
        ),
        Err(error) => {
            let (class, message) = error.diagnostic()?;
            (false, format!("{class}: {message}"))
        }
    };
    Ok(Check::new("sample calculation", Some(passed), detail))
}

pub(super) fn run(services: &dyn Services, state: &Map<String, Json>) -> Result<Vec<Check>> {
    let backend = state.get("backend").unwrap_or(&Json::Null);
    let backend_check = Check::new(
        "backend",
        Some(truth(backend) && backend.as_str() != Some("unknown")),
        format!("active backend: {}", raw_text(backend)),
    );
    let mut checks = vec![backend_check, ephemeris(state)];
    let (passed, detail) = match permissions(services) {
        Ok(result) => result,
        Err(error) => {
            let (_, message) = error.diagnostic()?;
            (None, format!("could not stat the store: {message}"))
        }
    };
    checks.push(Check::new("profile store permissions", passed, detail));
    if state
        .get("env")
        .and_then(|env| env.get("_cwd_env_present"))
        .is_some_and(truth)
    {
        checks.push(Check::new(
            "working-directory .env", None,
            "a .env in the current directory is loaded at import and may repoint LIBEPHEMERIS_* settings".into(),
        ));
    }
    checks.push(sample(services)?);
    Ok(checks)
}
