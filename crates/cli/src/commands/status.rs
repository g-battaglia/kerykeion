//! Parse `status` options and deliver the selected diagnostic report to stdout.

use crate::status_command::Payload;
use crate::{
    EXIT_USAGE, EmitOpts, GlobalFlags, KerykeionError, Outcome, current_backend, envelope_refusal,
    fail_with, resolve_format, version_line,
};

use std::path::Path;

/// Run `status` from already-split argv (everything after `status`).
///
/// `text` and `json` are the two shapes it has (anything else is the
/// pinned `ValueError` at exit 4); `--check` adds the assertions and exits
/// 6 when one fails, like `diagnostics.render` — the payload is still
/// written first, and only then does the exit turn to 6.
pub(crate) fn run_status(
    args: &[String],
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
    store_override: Option<&Path>,
) -> Outcome {
    let mut format: Option<String> = None;
    let mut check = false;
    let mut envelope = false;
    let mut index = 0;
    while index < args.len() {
        let token = args[index].clone();
        if token == "--check" {
            check = true;
            index += 1;
            continue;
        }
        if token == "--envelope" {
            envelope = true;
            index += 1;
            continue;
        }
        let (flag, inline_value) = match token.split_once('=') {
            Some((flag, value)) if flag.starts_with("--") => {
                (flag.to_owned(), Some(value.to_owned()))
            }
            _ => (token.clone(), None),
        };
        if flag == "-h" || flag == "--help" {
            return Outcome::ok(status_help(), String::new());
        }
        if flag == "-V" || flag == "--version" {
            return Outcome::ok(version_line(), String::new());
        }
        if flag == "-f" || flag == "--format" || flag == "-o" || flag == "--output" {
            if flag == "-o" || flag == "--output" {
                return Outcome::fail(
                    "status takes no -o: the report goes to stdout; see `kerykeion status --help`.",
                    EXIT_USAGE,
                );
            }
            let value = match inline_value {
                Some(value) => value,
                None => {
                    index += 1;
                    if index >= args.len() {
                        return Outcome::fail(
                            &format!("{flag} needs a value; see `kerykeion status --help`."),
                            EXIT_USAGE,
                        );
                    }
                    args[index].clone()
                }
            };
            format = Some(value);
            index += 1;
            continue;
        }
        if flag.starts_with("--") || (flag.starts_with('-') && flag.len() > 1) {
            return Outcome::fail(
                &format!("unknown option {flag}; see `kerykeion status --help`."),
                EXIT_USAGE,
            );
        }
        return Outcome::fail(
            &format!("unexpected argument {flag}; see `kerykeion status --help`."),
            EXIT_USAGE,
        );
    }
    let select = || current_backend(globals.traceback);
    let services = crate::status_command::NativeServices::new(&select, store_override);
    crate::status_command::native_status(
        format.as_deref(),
        check,
        &|format| resolve_format(format, None, env_format, stdout_is_tty).map(str::to_owned),
        &services,
        &|payload| {
            let opts = EmitOpts {
                envelope,
                warnings_as_errors: globals.warnings_as_errors,
                traceback: globals.traceback,
            };
            let rendered = match payload {
                Payload::Text(_) if envelope => Err(envelope_refusal("text")),
                Payload::Text(text) => Ok(text),
                Payload::Json(report) => {
                    match crate::chart_output::typed_json_output(&report, envelope, &[]) {
                        Ok(json) => Ok(json),
                        Err(error) => {
                            let error = error.into_error(|source| {
                                KerykeionError::InvalidConfiguration(source.to_string())
                            });
                            return fail_with(&error, globals.traceback);
                        }
                    }
                }
            };
            crate::output::emit(rendered, Vec::new(), None, opts)
        },
        globals.traceback,
    )
}

/// `kerykeion status --help`.
pub(crate) fn status_help() -> String {
    crate::help::leaf_help(
        crate::CliCommand::Status,
        crate::PresentationProfile::default(),
    )
}

#[cfg(test)]
mod tests {

    fn format_status_text(state: &serde_json::Value, checks: &[serde_json::Value]) -> String {
        assert!(
            checks.is_empty(),
            "these fixture controls contain status metadata only"
        );
        crate::status_command::format_state(state.clone()).expect("valid diagnostic fixture")
    }

    fn leb_ephemeris_detail(
        inventory: &kerykeion_core::backend::diagnostics::LebInventory,
    ) -> serde_json::Value {
        crate::status_command::inventory_state(inventory.clone())
    }
    fn ephemeris_data_check(
        backend: &str,
        ephemeris: Option<&serde_json::Value>,
    ) -> serde_json::Value {
        let rows = crate::status_command::checks_state(
            serde_json::json!({"backend":backend,"ephemeris":ephemeris,"env":{}}),
        );
        rows.as_array()
            .expect("check rows")
            .iter()
            .find(|row| row["check"] == "ephemeris data")
            .expect("ephemeris row")
            .clone()
    }
    use kerykeion_core::backend::diagnostics::LebInventory;

    /// Minimal payload with the LEB `ephemeris` shape (`data_dir` arm).
    fn leb_state(ephemeris: serde_json::Value) -> serde_json::Value {
        serde_json::json!({
            "kerykeion_version": "0.1.0",
            "platform": "test/test",
            "backend": "libephemeris",
            "backend_version": "test",
            "ephemeris": ephemeris,
            "env": {},
        })
    }

    /// Minimal payload with the file-based `ephemeris` shape.
    fn swiss_state() -> serde_json::Value {
        serde_json::json!({
            "kerykeion_version": "0.1.0",
            "platform": "test/test",
            "backend": "swisseph",
            "backend_version": "test",
            "ephemeris": {"data_path": "/data", "se1_count": 3},
            "env": {},
        })
    }

    #[test]
    fn leb_text_header_names_data_dir_and_readiness() {
        let text = format_status_text(
            &leb_state(serde_json::json!({
                "data_dir": "/home/u/.libephemeris",
                "ready": true,
                "file_count": 2,
                "body_count": 42,
            })),
            &[],
        );
        assert!(
            text.contains("Ephemeris data (libephemeris LEB):"),
            "LEB header: {text}"
        );
        assert!(
            text.contains("  data dir:        /home/u/.libephemeris"),
            "data-dir row: {text}"
        );
        assert!(text.contains("  ready:           yes"), "ready row: {text}");
        assert!(
            text.contains("  files:           2, 42 bodies"),
            "files row: {text}"
        );
        assert!(
            !text.contains("Swiss Ephemeris"),
            "no Swiss header on the LEB arm: {text}"
        );
    }

    #[test]
    fn leb_text_error_names_inventory_failure() {
        let text = format_status_text(
            &leb_state(serde_json::json!({
                "data_dir": "/home/u/.libephemeris",
                "ready": false,
                "error": "LEB inventory: boom",
            })),
            &[],
        );
        assert!(text.contains("  ready:           no"), "ready row: {text}");
        assert!(
            text.contains("  inventory error: LEB inventory: boom"),
            "error row replaces the files row: {text}"
        );
        assert!(!text.contains("files:"), "no files row: {text}");
    }

    #[test]
    fn swiss_text_header_keeps_se1_inventory() {
        let text = format_status_text(&swiss_state(), &[]);
        assert!(
            text.contains("Ephemeris data (Swiss Ephemeris):"),
            "Swiss header: {text}"
        );
        assert!(
            text.contains("  data path:       /data"),
            "data-path row: {text}"
        );
        assert!(text.contains("  .se1 files:      3"), "se1 row: {text}");
        assert!(
            !text.contains("libephemeris LEB"),
            "no LEB header on the Swiss arm: {text}"
        );
    }

    #[test]
    fn leb_detail_keeps_pin_key_partition() {
        let ready = leb_ephemeris_detail(&LebInventory {
            ready: true,
            files: vec!["a.leb".to_owned(), "b.leb".to_owned()],
            body_count: Some(7),
            error: None,
        });
        assert_eq!(
            ready.get("file_count").and_then(|value| value.as_u64()),
            Some(2)
        );
        assert_eq!(
            ready.get("body_count").and_then(|value| value.as_u64()),
            Some(7)
        );
        assert!(ready.get("error").is_none(), "no error key: {ready}");
        let failed = leb_ephemeris_detail(&LebInventory {
            ready: false,
            files: Vec::new(),
            body_count: None,
            error: Some("gone".to_owned()),
        });
        assert_eq!(
            failed.get("error").and_then(|value| value.as_str()),
            Some("gone")
        );
        assert!(
            failed.get("file_count").is_none(),
            "no counts beside the error, like the pin: {failed}"
        );
    }

    #[test]
    fn ephemeris_check_row_mirrors_pin_arms() {
        let row = |value: &serde_json::Value| {
            (
                value
                    .get("status")
                    .and_then(|status| status.as_str())
                    .unwrap_or("?")
                    .to_owned(),
                value
                    .get("detail")
                    .and_then(|detail| detail.as_str())
                    .unwrap_or("?")
                    .to_owned(),
            )
        };
        // Inventory error fails on any backend.
        let failed = ephemeris_data_check("swisseph", Some(&serde_json::json!({"error": "bad"})));
        assert_eq!(
            row(&failed),
            ("fail".to_owned(), "inventory error: bad".to_owned())
        );
        // LEB ready passes with the file/dir detail; not-ready fails.
        let pass = ephemeris_data_check(
            "libephemeris",
            Some(&serde_json::json!({
                "data_dir": "/d", "ready": true, "file_count": 3,
            })),
        );
        assert_eq!(
            row(&pass),
            ("pass".to_owned(), "3 file(s) in /d".to_owned())
        );
        let not_ready = ephemeris_data_check(
            "libephemeris",
            Some(&serde_json::json!({"data_dir": "/d", "ready": false})),
        );
        assert_eq!(
            row(&not_ready),
            ("fail".to_owned(), "reader not ready in /d".to_owned())
        );
        // Swiss arms keep the pass/warn `.se1` row.
        let warn = ephemeris_data_check(
            "swisseph",
            Some(&serde_json::json!({"requested_data_path": "/d", "se1_count": 0})),
        );
        assert_eq!(
            row(&warn),
            (
                "warn".to_owned(),
                "0 .se1 file(s) available at /d".to_owned()
            )
        );
        let served = ephemeris_data_check(
            "swisseph-native",
            Some(&serde_json::json!({"requested_data_path": "/d", "se1_count": 5})),
        );
        assert_eq!(
            row(&served),
            (
                "pass".to_owned(),
                "5 .se1 file(s) available at /d".to_owned()
            )
        );
    }
}
