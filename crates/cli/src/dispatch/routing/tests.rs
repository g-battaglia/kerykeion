//! Lazy store resolution and selection of the existing warning entry points.

use super::*;
use std::{
    cell::Cell,
    ffi::OsString,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

struct Environment {
    store_reads: Arc<AtomicUsize>,
    missing_home: bool,
}
impl crate::invocation_services::CommandEnvironment for Environment {
    fn var_os(&self, name: &str) -> Option<OsString> {
        if name == "XDG_CONFIG_HOME" {
            self.store_reads.fetch_add(1, Ordering::Relaxed);
            Some(
                if self.missing_home {
                    "~missing-owner"
                } else {
                    "/owned"
                }
                .into(),
            )
        } else {
            None
        }
    }
}

fn with_environment<R>(missing_home: bool, operation: impl FnOnce(&AtomicUsize) -> R) -> R {
    let store_reads = Arc::new(AtomicUsize::new(0));
    let services = Arc::new(crate::invocation_services::CommandServices {
        environment: Some(Arc::new(Environment {
            store_reads: store_reads.clone(),
            missing_home,
        })),
        ..Default::default()
    });
    crate::invocation_services::with_services(services, || operation(&store_reads))
}

fn buffered(
    args: &[String],
    store: &Path,
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
) -> Outcome {
    assert_eq!(args, ["--owned"]);
    assert!(!stdout_is_tty);
    assert_eq!(env_format, Some("json"));
    assert!(globals.traceback);
    Outcome::ok(store.display().to_string(), "buffered\n".into())
}

fn live(
    args: &[String],
    store: &Path,
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
    output: Option<&dyn WarningOutput>,
) -> Outcome {
    if let Err(error) = output.expect("selected live writer").emit("owned warning") {
        return crate::fail_with(&error, globals.traceback);
    }
    let mut outcome = buffered(args, store, stdout_is_tty, env_format, globals);
    outcome.stderr = "live\n".into();
    outcome
}

#[test]
fn stored_routes_resolve_only_when_run_and_overrides_skip_discovery() {
    let args = ["--owned".into()];
    with_environment(false, |reads| {
        let mut invocation = StoredInvocation {
            args: &args,
            stdout_is_tty: false,
            env_format: Some("json"),
            globals: GlobalFlags {
                traceback: true,
                ..Default::default()
            },
            store_override: Some(Path::new("/explicit/store")),
            warning_output: None,
        };
        assert_eq!(reads.load(Ordering::Relaxed), 0);
        let outcome = invocation.run(buffered, live);
        assert_eq!(outcome.stdout, "/explicit/store");
        assert_eq!(outcome.stderr, "buffered\n");
        assert_eq!(reads.load(Ordering::Relaxed), 0);
        invocation.store_override = None;
        let outcome = invocation.run(buffered, live);
        assert_eq!(outcome.stdout, "/owned/kerykeion/subjects");
        assert_eq!(outcome.stderr, "buffered\n");
        assert_eq!(reads.load(Ordering::Relaxed), 1);
    });
}

#[test]
fn stored_routes_preserve_live_writer_success_and_failure_outcomes() {
    let args = ["--owned".into()];
    for fail in [false, true] {
        let writes = Cell::new(0);
        let writer = |message: &str| {
            assert_eq!(message, "owned warning");
            writes.set(writes.get() + 1);
            if fail {
                Err(crate::KerykeionError::InvalidConfiguration(
                    "owned writer failure".into(),
                ))
            } else {
                Ok(())
            }
        };
        let invocation = StoredInvocation {
            args: &args,
            stdout_is_tty: false,
            env_format: Some("json"),
            globals: GlobalFlags {
                traceback: true,
                ..Default::default()
            },
            store_override: Some(Path::new("/explicit/store")),
            warning_output: Some(&writer),
        };
        let outcome = invocation.run(
            |_, _, _, _, _| panic!("live output must not select the buffered entry"),
            live,
        );
        assert_eq!(writes.get(), 1);
        if fail {
            let expected = crate::fail_with(
                &crate::KerykeionError::InvalidConfiguration("owned writer failure".into()),
                true,
            );
            assert_eq!(
                (outcome.code, outcome.stdout, outcome.stderr),
                (expected.code, expected.stdout, expected.stderr)
            );
        } else {
            assert_eq!(outcome.code, crate::EXIT_OK);
            assert_eq!(outcome.stdout, "/explicit/store");
            assert_eq!(outcome.stderr, "live\n");
        }
    }
}

#[test]
fn stored_routes_stop_before_both_handlers_on_store_failure() {
    with_environment(true, |reads| {
        let invocation = StoredInvocation {
            args: &[],
            stdout_is_tty: false,
            env_format: None,
            globals: GlobalFlags::default(),
            store_override: None,
            warning_output: None,
        };
        let outcome = invocation.run(
            |_, _, _, _, _| panic!("store failure precedes buffered handler"),
            |_, _, _, _, _, _| panic!("store failure precedes live handler"),
        );
        assert_eq!(outcome.code, EXIT_INVALID_INPUT);
        assert!(outcome.stdout.is_empty());
        assert!(
            outcome
                .stderr
                .contains("Could not determine home directory")
        );
        assert_eq!(reads.load(Ordering::Relaxed), 1);
    });
}
