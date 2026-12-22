//! Test option placement, default values and parser refusals at the root command.

use super::*;
use crate::engine_backend::CliBackend;
use crate::invocation_services::CommandServices;
use kerykeion_core::backend::engine_selection::EngineKind;
use kerykeion_core::backend::{DataIdentityService, EphemerisSource};
use std::collections::BTreeMap;

/// Complete synthetic environment; absent keys never consult the process.
struct Given(BTreeMap<String, OsString>);
impl CommandEnvironment for Given {
    fn var_os(&self, name: &str) -> Option<OsString> {
        self.0.get(name).cloned()
    }
    fn current_dir(&self) -> io::Result<PathBuf> {
        Ok(PathBuf::from("/synthetic-only/outer-cwd"))
    }
}

/// Build a provider without changing process variables or user files.
fn services(entries: &[(&str, &str)]) -> Arc<CommandServices> {
    Arc::new(CommandServices {
        environment: Some(Arc::new(Given(
            entries
                .iter()
                .map(|(k, v)| ((*k).into(), (*v).into()))
                .collect(),
        ))),
        ..Default::default()
    })
}

/// Preserve argument boundaries, including empty operands and whitespace paths.
fn args(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| (*value).into()).collect()
}

/// Exercise the production value reader before applying its actual command scope.
fn options(values: &[&str]) -> BackendOptions {
    let values = args(values);
    let mut options = BackendOptions::default();
    let mut index = 0;
    while index < values.len() {
        let name = BackendOptions::name(&values[index]).expect("declared root option");
        options
            .take(&values, &mut index, name, PresentationProfile::Python312)
            .unwrap();
        index += 1;
    }
    options
}

/// LEB admission reaches the actual file constructor and cannot fall back to a
/// configured provider. Compatibility errors occur before construction.
#[test]
fn leb_selection_binds_the_requested_file_or_preserves_its_native_error() {
    invocation_services::with_services(services(&[("HOME", "/synthetic-only/home")]), || {
        for (values, expected) in [
            (
                vec!["--backend=libephemeris"],
                "--backend libephemeris requires --leb-file",
            ),
            (
                vec!["--backend=libephemeris", "--leb-file="],
                "--backend libephemeris requires --leb-file",
            ),
            (
                vec!["--leb-file=/synthetic-only/missing.leb2"],
                "--leb-file requires --backend libephemeris",
            ),
        ] {
            let mut called = false;
            let error = options(&values).configured(|| called = true).unwrap_err();
            assert_eq!(error.to_string(), expected);
            assert!(!called);
        }
        let path =
            std::env::temp_dir().join(format!("kerykeion-root-absent-{}.leb2", std::process::id()));
        assert!(!path.exists(), "owned absent-file fixture must be absent");
        let mut called = false;
        let error = options(&[
            "--backend=libephemeris",
            "--leb-file",
            path.to_str().unwrap(),
        ])
        .configured(|| called = true)
        .unwrap_err();
        assert!(!called, "the file must fail before even an info handler");
        let expected =
            kerykeion_core::backend::libephemeris::LibEphemerisBackend::with_leb_file(path.clone())
                .err()
                .expect("same absent file");
        assert_eq!(error.to_string(), expected.to_string());
        assert!(matches!(
            &error,
            ConfigurationError::Native(
                kerykeion_core::foundation::error::KerykeionError::IoError { .. }
            )
        ));
        let outcome = error.outcome(false);
        assert_eq!(
            outcome.code, 1,
            "canonical native io_error remains unclassified"
        );
        assert!(outcome.stdout.is_empty());
        let frame = invocation_services::current().unwrap();
        for tail in [vec!["info", "literals"], vec!["info", "points"]] {
            let mut values = vec![
                "--backend=libephemeris",
                "--leb-file",
                path.to_str().unwrap(),
            ];
            values.extend(tail);
            let (actual, parser_action) =
                crate::run_console_command_with_services(&args(&values), false, frame.clone());
            assert_eq!(
                actual, outcome,
                "actual commands must preserve the constructor failure before output"
            );
            assert!(!parser_action);
        }
        for tail in [vec!["--help"], vec!["--version"], vec![]] {
            let mut values = vec![
                "--backend=libephemeris",
                "--leb-file",
                path.to_str().unwrap(),
            ];
            values.extend(tail);
            let (actual, parser_action) =
                crate::run_console_command_with_services(&args(&values), false, frame.clone());
            assert_eq!(actual.code, 0, "help/menu/version never opens the file");
            assert!(parser_action);
        }
        // A structurally invalid owned scratch file reaches the same actual
        // decoder and native backend_failure classification, never a handler.
        struct Scratch(PathBuf);
        impl Drop for Scratch {
            fn drop(&mut self) {
                let _ = std::fs::remove_file(self.0.join(" invalid.leb2 "));
                let _ = std::fs::remove_dir(&self.0);
            }
        }
        let scratch = Scratch(
            std::env::temp_dir().join(format!("kerykeion-root-corrupt-{}", std::process::id())),
        );
        std::fs::create_dir(&scratch.0).unwrap();
        let invalid = scratch.0.join(" invalid.leb2 ");
        std::fs::write(&invalid, b"invalid LEB header").unwrap();
        let expected = kerykeion_core::backend::libephemeris::LibEphemerisBackend::with_leb_file(
            invalid.clone(),
        )
        .err()
        .expect("invalid header must refuse");
        let mut called = false;
        let error = options(&[
            "--backend=libephemeris",
            "--leb-file",
            invalid.to_str().unwrap(),
        ])
        .configured(|| called = true)
        .unwrap_err();
        assert!(!called);
        assert_eq!(error.to_string(), expected.to_string());
        assert!(matches!(
            &error,
            ConfigurationError::Native(
                kerykeion_core::foundation::error::KerykeionError::BackendFailure(_)
            )
        ));
        let outcome = error.outcome(false);
        assert_eq!(outcome.code, 6);
        let (actual, parser_action) = crate::run_console_command_with_services(
            &args(&[
                "--backend=libephemeris",
                "--leb-file",
                invalid.to_str().unwrap(),
                "info",
                "literals",
            ]),
            false,
            frame,
        );
        assert_eq!(actual, outcome);
        assert!(!parser_action);
    });
}

// Expected CLI 7 help at width 80 for both profiles. Only usable engines
// belong in the option list. Unsupported input diagnostics are tested below.
const APPROVED_ROOT_HELP: &str = r#"usage: kerykeion [-h] [-V] [--traceback] [--warnings-as-errors]
                 [--backend libephemeris] [--ephe-path EPHE_PATH]
                 [--leb-file LEB_FILE]
                 <command> ...

Astrology from the terminal. Save a subject once (kerykeion subject save ada
--date 1990-07-15 --time 10:30 --lat 41.9 --lng 12.5 --tz Europe/Rome), then
pass -s ada to any command. A terminal gets a text report, a pipe gets JSON;
-f text|json|xml|svg and -o FILE choose explicitly.

positional arguments:
  <command>
    natal               Natal chart: text report, JSON, XML or SVG.
    now                 Chart of the current moment at a place.
    synastry            Synastry of two stored subjects (dual wheel).
    transit             Natal chart against a transit moment (dual wheel).
    composite           Midpoint composite of two stored subjects.
    return              Solar or lunar return for a year (dual wheel).
    progression         Secondary progression to a target year (dual wheel).
    aspects             Aspects within a chart, or between two (-S).
    dominants           Dominant signs, elements, qualities and planets.
    moon                Moon phase at the subject's moment and place.
    relationship-score  Discepolo relationship score of two stored subjects.
    technique           Analytical techniques on a stored subject.
    sky                 Sun, Moon and planet events, at a moment or over a
                        range.
    ephemeris           Planet positions and house cusps over a date range.
    transits            Transits to a natal chart over a date range.
    subject             Save and inspect subjects; -s <name> reuses them
                        everywhere.
    info                What the flags accept: literals, point sets, fixed
                        stars, methods.
    status              Backend, ephemeris data and calc mode in use; --check
                        judges the install.
    call                Any public factory method, for what has no command of
                        its own.

options:
  -h, --help            show this help message and exit
  -V, --version         Print the kerykeion-cli version and exit.
  --traceback           Show a full traceback on error (default: a one-line
                        message).
  --warnings-as-errors  Exit 9 when any ephemeris warning or house fallback
                        occurs.
  --backend libephemeris
                        Select LibEphemeris, the only supported engine.
  --ephe-path EPHE_PATH
                        Legacy search path. No data is downloaded.
  --leb-file LEB_FILE   Existing LEB image for an explicit --backend
                        libephemeris selection.
"#;

/// Actual command parsing preserves values, action/first-error order and scope;
/// root inputs after a command remain command extras rather than new globals.
#[test]
fn root_values_actions_and_diagnostics_share_the_real_dispatcher() {
    let frame = services(&[("COLUMNS", "80"), ("HOME", "/synthetic-only/home")]);
    let run = |values: &[&str]| {
        crate::run_console_command_with_services(&args(values), false, frame.clone())
    };
    invocation_services::with_services(frame.clone(), || {
        assert_eq!(
            crate::help::root_help_profile(PresentationProfile::default()),
            APPROVED_ROOT_HELP
        );
    });
    for values in [
        vec![
            "--backend=swiss",
            "--ephe-path=/synthetic-only/data",
            "info",
            "literals",
            "-fjson",
        ],
        vec!["--b", "moshier", "--e", "", "info", "literals", "-fjson"],
        vec![
            "--backend=swiss",
            "--backend=moshier",
            "info",
            "literals",
            "-fjson",
        ],
        vec!["--leb-file=", "info", "literals", "-fjson"],
    ] {
        let (outcome, parser_action) = run(&values);
        let swiss = values
            .iter()
            .any(|value| value.contains("swiss") || value.contains("moshier"));
        if swiss {
            assert_eq!(outcome.code, 6);
            assert!(outcome.stderr.contains("native-swiss"));
            assert!(outcome.stdout.is_empty());
        } else {
            assert_eq!(outcome.code, 0, "{}", outcome.stderr);
            serde_json::from_str::<serde_json::Value>(&outcome.stdout).unwrap();
        }
        assert!(!parser_action);
        assert!(invocation_services::current().is_none());
    }
    for values in [
        vec!["--backend=libephemeris", "--version"],
        vec!["--ephe-path=", "--version"],
        vec!["--leb-file=", "--ver"],
    ] {
        let (outcome, parser_action) = run(&values);
        assert_eq!(
            (
                outcome.code,
                outcome.stdout.as_str(),
                outcome.stderr.as_str()
            ),
            (0, concat!(env!("CARGO_PKG_VERSION"), "\n"), "")
        );
        assert!(parser_action);
    }
    for values in [
        vec!["--help"],
        vec!["--backend=libephemeris"],
        vec!["--ephe-path", "path", "--he"],
    ] {
        let (outcome, parser_action) = run(&values);
        assert_eq!(outcome.code, 0);
        assert!(parser_action);
        for declaration in BACKEND_OPTIONS {
            assert!(outcome.stdout.contains(declaration.name));
            assert!(
                outcome
                    .stdout
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
                    .contains(declaration.help)
            );
        }
    }
    for (values, message) in [
        (
            vec!["--backend"],
            "argument --backend: expected one argument",
        ),
        (
            vec!["--ephe-path", "--help"],
            "argument --ephe-path: expected one argument",
        ),
        (
            vec!["--leb-file", "--version"],
            "argument --leb-file: expected one argument",
        ),
        (
            vec!["--backend=bad", "--version"],
            "argument --backend: invalid choice: 'bad' (choose from swiss, moshier, libephemeris)",
        ),
        (
            vec!["--backend=", "--help"],
            "argument --backend: invalid choice: '' (choose from swiss, moshier, libephemeris)",
        ),
        (
            vec!["--traceback=1", "--backend=bad"],
            "argument --traceback: ignored explicit argument '1'",
        ),
        (
            vec!["--backend", "--", "info"],
            "argument --backend: expected one argument",
        ),
        (
            vec!["info", "literals", "--backend=swiss"],
            "unrecognized arguments: --backend=swiss",
        ),
        (
            vec!["--", "--backend=swiss"],
            "argument <command>: invalid choice: '--backend=swiss'",
        ),
    ] {
        let (outcome, parser_action) = run(&values);
        assert_eq!(outcome.code, 2, "{values:?}");
        assert!(parser_action);
        assert!(outcome.stdout.is_empty());
        assert!(
            outcome.stderr.contains(message),
            "{values:?}: {}",
            outcome.stderr
        );
    }
    for (values, message) in [
        (
            vec!["--backend=libephemeris", "info", "literals"],
            "--backend libephemeris requires --leb-file",
        ),
        (
            vec!["--leb-file=data.leb2", "info", "literals"],
            "--leb-file requires --backend libephemeris",
        ),
    ] {
        let (outcome, parser_action) = run(&values);
        assert_eq!(outcome.code, 4);
        assert!(!parser_action);
        assert!(outcome.stderr.contains(message));
    }
}

/// Both actual info commands fail at the same native setter as the live route;
/// the LEB branch uses its shared SPK decision.
#[test]
fn explicit_path_configuration_precedes_handlers_and_preserves_leb_policy() {
    let frame = services(&[("HOME", "/synthetic-only/home"), ("COLUMNS", "80")]);

    struct Scratch(PathBuf);
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(self.0.join("owned.bsp"));
            let _ = std::fs::remove_dir(&self.0);
        }
    }
    let scratch =
        Scratch(std::env::temp_dir().join(format!("kerykeion-root-spk-{}", std::process::id())));
    std::fs::create_dir(&scratch.0).unwrap();
    let directory = scratch.0.to_str().unwrap();
    let leb_frame = services(&[
        ("HOME", "/synthetic-only/home"),
        ("KERYKEION_BACKEND", "libephemeris"),
    ]);
    for path in ["", "/synthetic-only/missing-root-directory", directory] {
        let (actual, parser_action) = crate::run_console_command_with_services(
            &args(&["--ephe-path", path, "info", "literals", "-fjson"]),
            false,
            leb_frame.clone(),
        );
        assert_eq!(
            actual.code, 0,
            "missing or empty LEB search directories are admitted: {}",
            actual.stderr
        );
        assert!(!parser_action);
        serde_json::from_str::<serde_json::Value>(&actual.stdout).unwrap();
    }
    std::fs::write(
        scratch.0.join("owned.bsp"),
        b"owned non-astronomical refusal fixture",
    )
    .unwrap();
    let (actual, parser_action) = crate::run_console_command_with_services(
        &args(&["--ephe-path", directory, "info", "literals", "-fjson"]),
        false,
        leb_frame.clone(),
    );
    assert_eq!(
        actual.code, 1,
        "Source raises ordinary NotImplementedError here"
    );
    assert!(actual.stdout.is_empty());
    assert!(actual.stderr.starts_with(&format!(
        "kerykeion: error: {}\n",
        kerykeion_core::backend::session::paths::LOCAL_SPK_UNAVAILABLE
    )));
    assert!(!parser_action);
    apply_path(EngineKind::LibEphemeris, directory, || {
        Some(directory.into())
    })
    .unwrap();
    let (actual, parser_action) = crate::run_console_command_with_services(
        &args(&[
            "--backend=libephemeris",
            "--leb-file=/synthetic-only/missing-path-order.leb2",
            "--ephe-path",
            directory,
            "info",
            "literals",
        ]),
        false,
        frame,
    );
    assert_eq!(actual.code, 1);
    assert!(actual.stdout.is_empty());
    assert!(actual.stderr.contains("cannot read LEB image"));
    assert!(
        !actual
            .stderr
            .contains(kerykeion_core::backend::session::paths::LOCAL_SPK_UNAVAILABLE)
    );
    assert!(!parser_action);
}

/// Root selection must reach the same local Skyfield setup as environment-only
/// dispatch, including for an ordinary non-calculating command.
#[test]
fn root_skyfield_admission_reuses_local_spk_without_a_leb_file() {
    use kerykeion_core::backend::diagnostics::{
        CalculationModeStatus, DiagnosticsService, LebCalculationMode,
    };
    let Some(spk) = crate::tests::external_ephemeris_file("de440.bsp") else {
        return;
    };
    let directory = spk.parent().expect("the SPK has a data directory");
    assert_eq!(std::fs::metadata(&spk).unwrap().len(), 119_799_808);
    let frame = services(&[
        ("KERYKEION_LEB_MODE", "\u{2003} SkyField \t"),
        ("LIBEPHEMERIS_PRECISION", "medium"),
        ("LIBEPHEMERIS_DATA_DIR", directory.to_str().unwrap()),
        ("KERYKEION_BACKEND", "swiss"),
        ("HOME", "/synthetic-only/not-the-process-home"),
    ]);
    let (baseline, _) = crate::run_console_command_with_services(
        &args(&["info", "literals", "-fjson"]),
        false,
        // The reference tables need no optional engine. Keep the outer frame's
        // Swiss request below: explicit LEB must override it even in builds
        // where Swiss is unavailable.
        services(&[("HOME", "/synthetic-only/not-the-process-home")]),
    );
    assert_eq!(baseline.code, 0);
    for selection in [
        vec!["--backend=libephemeris"],
        vec!["--backend=libephemeris", "--leb-file="],
    ] {
        let mut command = selection.clone();
        command.extend(["info", "literals", "-fjson"]);
        let (actual, parser_action) =
            crate::run_console_command_with_services(&args(&command), false, frame.clone());
        assert_eq!(
            actual, baseline,
            "explicit Skyfield uses its admitted local setup"
        );
        assert!(!parser_action);
        invocation_services::with_services(frame.clone(), || {
            options(&selection)
                .configured(|| {
                    assert!(private_value(EXPLICIT_LEB_FILE).is_none());
                    let backend = CliBackend::for_current_request().unwrap();
                    let identity = backend.data_identity();
                    assert_eq!(identity.source, EphemerisSource::Jpl);
                    assert_eq!(identity.requested_source, EphemerisSource::Jpl);
                    assert!(identity.source_is_requested);
                    assert_eq!(identity.data_path.as_deref(), spk.to_str());
                    let CalculationModeStatus::LibEphemeris {
                        mode,
                        network_policy,
                        ..
                    } = backend.diagnostics().mode
                    else {
                        panic!("the actual configured owner retains native diagnostics")
                    };
                    assert_eq!(mode, LebCalculationMode::Skyfield);
                    assert_eq!(network_policy, "allow");
                })
                .unwrap();
            assert!(Arc::ptr_eq(
                &invocation_services::current().unwrap(),
                &frame
            ));
        });
    }
}

/// The new no-file route is Skyfield-only. Explicit files and missing selected
/// SPKs still fail before a handler; other modes retain their root refusal.
#[test]
fn root_skyfield_admission_preserves_file_and_other_mode_failures() {
    for mode in ["", "leb", "auto", "invalid-mode"] {
        invocation_services::with_services(services(&[("KERYKEION_LEB_MODE", mode)]), || {
            let mut called = false;
            let error = options(&["--backend=libephemeris"])
                .configured(|| called = true)
                .unwrap_err();
            assert_eq!(
                error.to_string(),
                "--backend libephemeris requires --leb-file"
            );
            assert!(!called);
        });
    }
    let missing =
        std::env::temp_dir().join(format!("kerykeion-root-missing-spk-{}", std::process::id()));
    assert!(!missing.exists());
    let frame = services(&[
        ("KERYKEION_LEB_MODE", "skyfield"),
        ("LIBEPHEMERIS_PRECISION", "medium"),
        ("LIBEPHEMERIS_DATA_DIR", missing.to_str().unwrap()),
        ("HOME", "/synthetic-only/no-home"),
    ]);
    invocation_services::with_services(frame, || {
        let mut called = false;
        let error = options(&["--backend=libephemeris"])
            .configured(|| called = true)
            .unwrap_err();
        assert!(!called);
        let ConfigurationError::Native(error) = error else {
            panic!("the selected missing SPK must reach native data admission")
        };
        assert!(matches!(
            error,
            kerykeion_core::foundation::error::KerykeionError::BackendFailure(_)
        ));
        assert!(error.to_string().contains("cannot bind NativeJpl SPK"));
        assert!(error.to_string().contains(missing.to_str().unwrap()));
        let mut called = false;
        let path = missing.join("explicit.leb2");
        let error = options(&[
            "--backend=libephemeris",
            "--leb-file",
            path.to_str().unwrap(),
        ])
        .configured(|| called = true)
        .unwrap_err();
        assert!(!called);
        assert!(matches!(
            error,
            ConfigurationError::Native(
                kerykeion_core::foundation::error::KerykeionError::IoError { .. }
            )
        ));
        assert!(error.to_string().contains("cannot read LEB image"));
    });
}

/// Own only temporary links and malformed minor containers; the admitted main
/// SPK is never copied, modified or used as a numerical reference vector.
#[cfg(unix)]
struct RootLocalSpkFixture(PathBuf);
#[cfg(unix)]
impl RootLocalSpkFixture {
    /// Link the admitted main and create one deliberately malformed local minor.
    fn new() -> Option<Self> {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let source = crate::tests::external_ephemeris_file("de440.bsp")?;
        assert_eq!(std::fs::metadata(&source).unwrap().len(), 119_799_808);
        let directory = std::env::temp_dir().join(format!(
            "kerykeion-cli-local-spk-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&directory).unwrap();
        std::fs::create_dir(directory.join("main")).unwrap();
        std::fs::create_dir(directory.join("minor")).unwrap();
        std::os::unix::fs::symlink(source, directory.join("main/de440.bsp")).unwrap();
        std::fs::write(
            directory.join("minor/broken.bsp"),
            b"owned malformed minor SPK",
        )
        .unwrap();
        Some(Self(directory))
    }

    /// Capture only the fixture main, explicit Skyfield and a synthetic HOME.
    fn services(&self) -> Arc<CommandServices> {
        services(&[
            ("KERYKEION_BACKEND", "libephemeris"),
            ("KERYKEION_LEB_MODE", "skyfield"),
            ("LIBEPHEMERIS_PRECISION", "medium"),
            (
                "LIBEPHEMERIS_DATA_DIR",
                self.0.join("main").to_str().unwrap(),
            ),
            ("HOME", "/synthetic-only/no-implicit-data"),
        ])
    }
}
#[cfg(unix)]
impl Drop for RootLocalSpkFixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The actual root path stage admits malformed local minor files best-effort
/// only through the selected Skyfield registry, before an ordinary info handler.
#[cfg(unix)]
#[test]
fn root_local_spk_path_reaches_info_with_selected_native_main() {
    let Some(fixture) = RootLocalSpkFixture::new() else {
        return;
    };
    let frame = fixture.services();
    let (baseline, _) = crate::run_console_command_with_services(
        &args(&["info", "literals", "-fjson"]),
        false,
        frame.clone(),
    );
    assert_eq!(baseline.code, 0);
    serde_json::from_str::<serde_json::Value>(&baseline.stdout).unwrap();
    let path = fixture.0.join("minor");
    for explicit in [false, true] {
        let mut command = Vec::new();
        if explicit {
            command.push("--backend=libephemeris");
        }
        command.extend([
            "--ephe-path",
            path.to_str().unwrap(),
            "info",
            "literals",
            "-fjson",
        ]);
        let (actual, parser_action) =
            crate::run_console_command_with_services(&args(&command), false, frame.clone());
        assert_eq!(
            actual, baseline,
            "best-effort discovery must precede the same info handler"
        );
        assert!(!parser_action);
    }
}

/// Registration and the calculating handler share one open native owner. A
/// missing main pathname after admission cannot be repaired by a second open;
/// separate nested invocation frames must still perform their own admission.
#[cfg(unix)]
#[test]
fn root_local_spk_path_retains_serving_owner_through_handler_and_nested_frame() {
    use kerykeion_core::backend::diagnostics::TraceService;
    use kerykeion_core::backend::{PositionRequest, PositionService};
    use kerykeion_core::configuration::settings::BodyId;
    use kerykeion_core::foundation::enums::ZodiacType;
    use kerykeion_core::foundation::points::AstrologicalPoint;
    use kerykeion_core::foundation::systems::Perspective;

    let Some(fixture) = RootLocalSpkFixture::new() else {
        return;
    };
    let main = fixture.0.join("main/de440.bsp");
    let path = fixture.0.join("minor");
    let request = PositionRequest {
        julian_day: 2_451_545.0,
        body: BodyId(0),
        point: AstrologicalPoint::Sun,
        zodiac: ZodiacType::Tropical,
        sidereal: None,
        custom_ayanamsa_t0: None,
        custom_ayanamsa_ayan_t0: None,
        perspective: Perspective::ApparentGeocentric,
        observer: None,
        planetocentric_center: None,
    };
    let frame = fixture.services();
    invocation_services::with_services(frame.clone(), || {
        options(&[
            "--backend=libephemeris",
            "--ephe-path",
            path.to_str().unwrap(),
        ])
        .configured(|| {
            std::fs::remove_file(&main).unwrap();
            let backend = CliBackend::for_current_request()
                .expect("the calculating handler must reuse the admitted root owner");
            assert_eq!(backend.data_identity().data_path.as_deref(), main.to_str());
            assert_eq!(backend.data_identity().source, EphemerisSource::Jpl);
            {
                let _scope = backend
                    .begin_trace_scope()
                    .expect("actual native trace scope");
                backend
                    .position(&request)
                    .expect("retained local Sun must remain served");
                assert_eq!(
                    backend.trace_results().unwrap().get(&0).map(String::as_str),
                    Some("Skyfield")
                );
            }
            let foreign = invocation_services::with_services(fixture.services(), || {
                CliBackend::for_current_request()
            })
            .expect_err("a different invocation cannot inherit the parent's native owner");
            assert!(foreign.to_string().contains("cannot bind NativeJpl SPK"));

            let restored = CliBackend::for_current_request().unwrap();
            let _scope = restored.begin_trace_scope().unwrap();
            restored
                .position(&request)
                .expect("the nested scope must restore the parent owner");
            assert_eq!(
                restored
                    .trace_results()
                    .unwrap()
                    .get(&0)
                    .map(String::as_str),
                Some("Skyfield")
            );
        })
        .unwrap();
        assert!(Arc::ptr_eq(
            &invocation_services::current().unwrap(),
            &frame
        ));
        assert!(
            CliBackend::for_current_request().is_err(),
            "root ownership must not leak beyond its configuration scope"
        );
    });
}

/// Explicit Horizons owns no mandatory image and opens no HTTP request during
/// root admission. Its current native scalar/metadata services stay available
/// to the same info/configured handler without inventing ready LEB coverage.
#[test]
fn root_horizons_admission_reaches_info_and_owned_scalars_without_data() {
    use kerykeion_core::backend::TimeAngleService;
    use kerykeion_core::backend::diagnostics::{
        CalculationModeStatus, DiagnosticsService, LebCalculationMode, LebInventoryService,
    };
    let directory = std::env::temp_dir().join(format!(
        "kerykeion-cli-horizons-startup-{}",
        std::process::id()
    ));
    assert!(!directory.exists());
    let frame = services(&[
        ("KERYKEION_BACKEND", "libephemeris"),
        ("KERYKEION_LEB_MODE", "\u{2003} Horizons \t"),
        ("LIBEPHEMERIS_PRECISION", "medium"),
        ("LIBEPHEMERIS_DATA_DIR", directory.to_str().unwrap()),
        ("HOME", "/synthetic-only/no-implicit-data"),
    ]);
    let (baseline, _) = crate::run_console_command_with_services(
        &args(&["info", "literals", "-fjson"]),
        false,
        frame.clone(),
    );
    assert_eq!(baseline.code, 0);
    let (actual, parser_action) = crate::run_console_command_with_services(
        &args(&["--backend=libephemeris", "info", "literals", "-fjson"]),
        false,
        frame.clone(),
    );
    assert_eq!(
        actual, baseline,
        "a ready no-file mode must reach the info handler"
    );
    assert!(!parser_action);
    invocation_services::with_services(frame, || {
        options(&["--backend=libephemeris"])
            .configured(|| {
                let backend = CliBackend::for_current_request().unwrap();
                let CalculationModeStatus::LibEphemeris {
                    mode,
                    network_policy,
                    ..
                } = backend.diagnostics().mode
                else {
                    panic!("the actual remote owner must retain native diagnostics")
                };
                assert_eq!(mode, LebCalculationMode::Horizons);
                assert_eq!(network_policy, "allow");
                let identity = backend.data_identity();
                assert_eq!(identity.source, EphemerisSource::Other);
                assert_eq!(identity.requested_source, EphemerisSource::Other);
                assert!(identity.source_is_requested);
                assert!(identity.data_path.is_none());
                let inventory = backend.leb_inventory().unwrap();
                assert!(!inventory.is_ready());
                assert!(inventory.files.is_empty());
                let hours = backend.greenwich_sidereal_time_hours(2_451_545.0).unwrap();
                assert!(hours.is_finite() && (0.0..24.0).contains(&hours));
            })
            .unwrap();
    });
    assert!(
        !directory.exists(),
        "metadata/scalar admission must not create data directories"
    );
}

/// Environment-only construction reaches the same explicit remote setup.
/// An explicit root file still chooses LEB; unserved capabilities and other
/// root no-file modes retain their existing errors rather than gaining access.
#[test]
fn root_horizons_admission_preserves_explicit_file_and_unserved_capabilities() {
    use kerykeion_core::backend::PhenomenaService;
    use kerykeion_core::backend::diagnostics::{
        CalculationModeStatus, DiagnosticsService, LebCalculationMode,
    };
    let directory = std::env::temp_dir().join(format!(
        "kerykeion-cli-horizons-constructor-{}",
        std::process::id()
    ));
    assert!(!directory.exists());
    let frame = services(&[
        ("KERYKEION_BACKEND", "libephemeris"),
        ("KERYKEION_LEB_MODE", "horizons"),
        ("LIBEPHEMERIS_PRECISION", "medium"),
        ("LIBEPHEMERIS_DATA_DIR", directory.to_str().unwrap()),
        ("HOME", "/synthetic-only/no-implicit-data"),
    ]);
    invocation_services::with_services(frame, || {
        let backend = CliBackend::for_current_request()
            .expect("environment-only Horizons must reuse native setup");
        let error = backend
            .phenomena(
                2_451_545.0,
                kerykeion_core::configuration::settings::BodyId(4),
            )
            .unwrap_err();
        assert!(matches!(
            error,
            kerykeion_core::foundation::error::KerykeionError::UnsupportedCapability { .. }
        ));
        assert!(error.to_string().contains("non_leb_leg_wiring"));
        let Some(leb) = crate::tests::external_ephemeris_file("leb/base_core.leb2") else {
            return;
        };
        options(&[
            "--backend=libephemeris",
            "--leb-file",
            leb.to_str().unwrap(),
        ])
        .configured(|| {
            let selected = CliBackend::for_current_request().unwrap();
            assert_eq!(selected.data_identity().source, EphemerisSource::Leb);
            assert_eq!(selected.data_identity().data_path.as_deref(), leb.to_str());
            let CalculationModeStatus::LibEphemeris {
                mode,
                network_policy,
                ..
            } = selected.diagnostics().mode
            else {
                panic!("an explicit LEB file must retain its own diagnostics")
            };
            assert_eq!(mode, LebCalculationMode::Leb);
            assert_eq!(network_policy, "sealed");
        })
        .unwrap();
    });
    for mode in ["", "leb", "auto", "invalid-mode"] {
        invocation_services::with_services(services(&[("KERYKEION_LEB_MODE", mode)]), || {
            let mut called = false;
            let error = options(&["--backend=libephemeris"])
                .configured(|| called = true)
                .unwrap_err();
            assert_eq!(
                error.to_string(),
                "--backend libephemeris requires --leb-file"
            );
            assert!(!called);
        });
    }
    assert!(!directory.exists());
}

/// Own only text configuration files; no ephemeris image or process environment
/// is created or changed by the native dotenv admission controls.
struct DotenvFixture {
    directory: PathBuf,
}
impl DotenvFixture {
    fn new(label: &str) -> Self {
        let directory = std::env::temp_dir().join(format!(
            "kerykeion-cli-dotenv-{label}-{}",
            std::process::id()
        ));
        assert!(!directory.exists());
        std::fs::create_dir_all(directory.join("home/.libephemeris")).unwrap();
        Self { directory }
    }
    fn services(&self, entries: &[(&str, &str)]) -> Arc<CommandServices> {
        struct Environment {
            values: BTreeMap<String, OsString>,
            directory: PathBuf,
        }
        impl CommandEnvironment for Environment {
            fn var_os(&self, name: &str) -> Option<OsString> {
                self.values.get(name).cloned()
            }
            fn keys_os(&self) -> io::Result<Vec<OsString>> {
                Ok(self.values.keys().map(OsString::from).collect())
            }
            fn current_dir(&self) -> io::Result<PathBuf> {
                Ok(self.directory.clone())
            }
        }
        let mut values = BTreeMap::from([
            ("KERYKEION_BACKEND".into(), "libephemeris".into()),
            ("KERYKEION_LEB_MODE".into(), "horizons".into()),
            ("HOME".into(), self.directory.join("home").into_os_string()),
        ]);
        values.extend(
            entries
                .iter()
                .map(|(key, value)| (String::from(*key), OsString::from(*value))),
        );
        Arc::new(CommandServices {
            environment: Some(Arc::new(Environment {
                values,
                directory: self.directory.clone(),
            })),
            ..Default::default()
        })
    }
}
impl Drop for DotenvFixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.directory);
    }
}

/// Explicit-root and ENV-only selection must see the same namespaced no-override
/// dotenv snapshot before capturing the actual native owner's discovery inputs.
#[test]
fn root_vendor_dotenv_feeds_actual_owner_and_owned_environment() {
    use kerykeion_core::backend::diagnostics::{CalculationModeStatus, DiagnosticsService};
    let fixture = DotenvFixture::new("owned");
    std::fs::write(
        fixture.directory.join(".env"),
        concat!(
            "export LIBEPHEMERIS_PRECISION='extended' # retained comment\n",
            "LIBEPHEMERIS_PRECISION=base\n",
            "LIBEPHEMERIS_DATA_DIR=relative-owned-data # trailing comment\n",
            "LIBEPHEMERIS_CONFIG=\"nested # literal.toml\"\n",
            "KERYKEION_BACKEND=swiss\n",
            "IGNORED_VENDOR_KEY=never-installed\n",
            "\u{2003}LIBEPHEMERIS_DOTENV_UNICODE='unicode-value'\t# comment\r\n",
            "LIBEPHEMERIS_DOTENV_SPLITLINES=tail\n",
        ),
    )
    .unwrap();
    for explicit in [false, true] {
        let frame = fixture.services(&[]);
        invocation_services::with_services(frame.clone(), || {
            options(if explicit {
                &["--backend=libephemeris"]
            } else {
                &[]
            })
            .configured(|| {
                let backend = CliBackend::for_current_request().unwrap();
                let CalculationModeStatus::LibEphemeris { precision_tier, .. } =
                    backend.diagnostics().mode
                else {
                    panic!("dotenv admission must retain the selected native owner")
                };
                assert_eq!(precision_tier, "extended");
                assert_eq!(
                    invocation_services::var("LIBEPHEMERIS_DATA_DIR").unwrap(),
                    "relative-owned-data"
                );
                assert_eq!(
                    invocation_services::var("LIBEPHEMERIS_CONFIG").unwrap(),
                    "nested # literal.toml"
                );
                assert_eq!(
                    invocation_services::var("KERYKEION_BACKEND").unwrap(),
                    "libephemeris"
                );
                assert!(invocation_services::var("IGNORED_VENDOR_KEY").is_err());
                if !explicit {
                    let keys = invocation_services::keys_os()
                        .unwrap()
                        .into_iter()
                        .filter(|key| {
                            key.to_str()
                                .is_some_and(|key| key.starts_with("LIBEPHEMERIS_"))
                        })
                        .collect::<Vec<_>>();
                    assert_eq!(
                        keys,
                        [
                            "LIBEPHEMERIS_PRECISION",
                            "LIBEPHEMERIS_DATA_DIR",
                            "LIBEPHEMERIS_CONFIG",
                            "LIBEPHEMERIS_DOTENV_UNICODE",
                            "LIBEPHEMERIS_DOTENV_SPLITLINES"
                        ]
                        .map(OsString::from)
                    );
                }
                assert_eq!(
                    invocation_services::var("LIBEPHEMERIS_DOTENV_UNICODE").unwrap(),
                    "unicode-value"
                );
                assert_eq!(
                    invocation_services::var("LIBEPHEMERIS_DOTENV_SPLITLINES").unwrap(),
                    "tail"
                );
            })
            .unwrap();
            assert!(invocation_services::var("LIBEPHEMERIS_PRECISION").is_err());
            assert!(Arc::ptr_eq(
                &invocation_services::current().unwrap(),
                &frame
            ));
        });
    }
}

/// Existing keys (including empty values) win; an explicit missing dotenv file
/// stops discovery rather than selecting the otherwise present project/home file.
#[test]
fn root_vendor_dotenv_preserves_existing_values_and_missing_override() {
    use kerykeion_core::backend::diagnostics::{CalculationModeStatus, DiagnosticsService};
    let fixture = DotenvFixture::new("precedence");
    for path in [
        fixture.directory.join(".env"),
        fixture.directory.join("home/.libephemeris/.env"),
    ] {
        std::fs::write(
            path,
            "LIBEPHEMERIS_PRECISION=extended\nLIBEPHEMERIS_DATA_DIR=not-the-owned-empty-value\n",
        )
        .unwrap();
    }
    let missing = fixture.directory.join("absent.env");
    for (entries, expected) in [
        (
            vec![
                ("LIBEPHEMERIS_PRECISION", "base"),
                ("LIBEPHEMERIS_DATA_DIR", ""),
            ],
            "base",
        ),
        (
            vec![("LIBEPHEMERIS_ENV_FILE", missing.to_str().unwrap())],
            "medium",
        ),
    ] {
        let frame = fixture.services(&entries);
        invocation_services::with_services(frame, || {
            options(&["--backend=libephemeris"])
                .configured(|| {
                    let backend = CliBackend::for_current_request().unwrap();
                    let CalculationModeStatus::LibEphemeris { precision_tier, .. } =
                        backend.diagnostics().mode
                    else {
                        panic!("the real configured owner must retain native diagnostics")
                    };
                    assert_eq!(precision_tier, expected);
                    if expected == "base" {
                        assert_eq!(
                            invocation_services::var("LIBEPHEMERIS_DATA_DIR").unwrap(),
                            ""
                        );
                    } else {
                        assert!(invocation_services::var("LIBEPHEMERIS_PRECISION").is_err());
                    }
                })
                .unwrap();
        });
    }
}

/// Complete TOML syntax must precede nominal lookup; unrelated numeric tokens
/// must not narrow an otherwise valid canonical precision configuration.
#[test]
fn root_canonical_toml_precision_uses_complete_document_grammar() {
    use kerykeion_core::backend::diagnostics::{CalculationModeStatus, DiagnosticsService};
    let fixture = DotenvFixture::new("canonical-grammar");
    let documents = [
        "[libephemeris]\nprecision = 'extended'\n",
        "\"libephemeris\".\"precision\" = \"exten\\u0064ed\"\n",
        "libephemeris = { precision = 'extended', unrelated = [1, true, 'text'] }\n",
        "[libephemeris]\nprecision = \"\"\"\nextended\n\"\"\"\n",
        concat!(
            "unrelated_integer = 1000000000000000000000000000000000000000000000000000000000000\n",
            "unrelated_float = 1e400\n",
            "[libephemeris]\nprecision = 'extended'\n",
        ),
        concat!(
            "notice = '''[libephemeris]\nprecision = \"base\"\n'''\n",
            "[libephemeris]\nprecision = 'extended'\n",
        ),
    ];
    for (index, document) in documents.iter().enumerate() {
        std::fs::write(fixture.directory.join("libephemeris-config.toml"), document).unwrap();
        for explicit in [false, true] {
            invocation_services::with_services(fixture.services(&[]), || {
                options(if explicit {
                    &["--backend=libephemeris"]
                } else {
                    &[]
                })
                .configured(|| {
                    let backend = CliBackend::for_current_request().unwrap();
                    let CalculationModeStatus::LibEphemeris { precision_tier, .. } =
                        backend.diagnostics().mode
                    else {
                        panic!("canonical configuration must retain the actual native owner")
                    };
                    assert_eq!(
                        precision_tier, "extended",
                        "document {index}, explicit {explicit}"
                    );
                    assert!(
                        invocation_services::var("LIBEPHEMERIS_PRECISION").is_err(),
                        "canonical TOML must not masquerade as an environment assignment"
                    );
                })
                .unwrap();
            });
        }
    }
}

/// Canonical search stays distinct from live ENV and the additive adapter TOML
/// leg; an explicit missing file stops default project/home discovery.
#[test]
fn root_canonical_toml_precision_preserves_search_and_existing_priorities() {
    use kerykeion_core::backend::diagnostics::{CalculationModeStatus, DiagnosticsService};
    let fixture = DotenvFixture::new("canonical-priority");
    std::fs::write(
        fixture.directory.join("libephemeris-config.toml"),
        "[libephemeris]\nprecision = 'extended'\n",
    )
    .unwrap();
    std::fs::write(
        fixture.directory.join("home/.libephemeris/config.toml"),
        "[libephemeris]\nprecision = 'base'\n",
    )
    .unwrap();
    let explicit = fixture.directory.join("selected.toml");
    std::fs::write(&explicit, "libephemeris.precision = 'base'\n").unwrap();
    let additive = fixture.directory.join("adapter.toml");
    std::fs::write(&additive, "precision = 'base'\n").unwrap();
    let absent = fixture.directory.join("absent.toml");
    let wrong_type = fixture.directory.join("wrong-type.toml");
    std::fs::write(&wrong_type, "[libephemeris]\nprecision = true\n").unwrap();
    let wrong_section = fixture.directory.join("wrong-section.toml");
    std::fs::write(&wrong_section, "libephemeris = []\n").unwrap();
    let cases = [
        (vec![], "extended"),
        (
            vec![("LIBEPHEMERIS_CONFIG", explicit.to_str().unwrap())],
            "base",
        ),
        (
            vec![("LIBEPHEMERIS_CONFIG", absent.to_str().unwrap())],
            "medium",
        ),
        (
            vec![("LIBEPHEMERIS_CONFIG", wrong_type.to_str().unwrap())],
            "medium",
        ),
        (
            vec![("LIBEPHEMERIS_CONFIG", wrong_section.to_str().unwrap())],
            "medium",
        ),
        (vec![("LIBEPHEMERIS_PRECISION", "\u{2003} BASE \t")], "base"),
        (
            vec![("KERYKEION_LEB_CONFIG", additive.to_str().unwrap())],
            "base",
        ),
    ];
    for (entries, expected) in cases {
        invocation_services::with_services(fixture.services(&entries), || {
            options(&["--backend=libephemeris"])
                .configured(|| {
                    let backend = CliBackend::for_current_request().unwrap();
                    let CalculationModeStatus::LibEphemeris { precision_tier, .. } =
                        backend.diagnostics().mode
                    else {
                        panic!("canonical precision must use the actual existing discovery owner")
                    };
                    assert_eq!(precision_tier, expected);
                })
                .unwrap();
        });
    }
}

/// Compatibility is confined to this test's setup: production starts with the
/// existing options carrier and adds checked path errors through the same one.
trait DataDirectoryOptionsResult {
    fn checked(
        self,
    ) -> kerykeion_core::foundation::error::Result<
        kerykeion_core::backend::libephemeris::LebDiscoveryOptions,
    >;
}
impl DataDirectoryOptionsResult for kerykeion_core::backend::libephemeris::LebDiscoveryOptions {
    fn checked(self) -> kerykeion_core::foundation::error::Result<Self> {
        Ok(self)
    }
}
impl DataDirectoryOptionsResult
    for kerykeion_core::foundation::error::Result<
        kerykeion_core::backend::libephemeris::LebDiscoveryOptions,
    >
{
    fn checked(self) -> Self {
        self
    }
}

/// Canonical data roots use the already selected full document and the owned
/// cwd/HOME path primitives. Both root and ENV-only routes bind the same actual
/// metadata-only owner; no data directory, kernel or HTTP response is needed.
#[test]
fn root_canonical_toml_data_directory_uses_full_snapshot_and_owned_paths() {
    use kerykeion_core::backend::diagnostics::{
        CalculationModeStatus, DiagnosticsService, LebCalculationMode,
    };
    let fixture = DotenvFixture::new("canonical-data-paths");
    let documents = [
        (
            concat!(
                "unrelated = 1000000000000000000000000000000000000000000000\n",
                "[libephemeris]\ndata_dir = '~/datasets/../canonical-root'\n",
            ),
            fixture.directory.join("home/canonical-root"),
        ),
        (
            "libephemeris = { data_dir = './nested/../canonical-root' }\n",
            fixture.directory.join("canonical-root"),
        ),
        (
            "\"libephemeris\".\"data_dir\" = \"./nested/../canonical-root\"\n",
            fixture.directory.join("canonical-root"),
        ),
        (
            "[libephemeris]\ndata_dir = '  '\n",
            fixture.directory.join("  "),
        ),
    ];
    for (index, (document, expected)) in documents.iter().enumerate() {
        std::fs::write(fixture.directory.join("libephemeris-config.toml"), document).unwrap();
        for explicit in [false, true] {
            invocation_services::with_services(fixture.services(&[]), || {
                options(if explicit {
                    &["--backend=libephemeris"]
                } else {
                    &[]
                })
                .configured(|| {
                    let environment = CliBackend::setup_without_leb_file(Some("horizons".into()))
                        .expect("the existing no-file mode must remain admitted");
                    let captured = CliBackend::discovery_options(&environment)
                        .checked()
                        .unwrap();
                    assert_eq!(
                        captured.directory.as_ref(),
                        Some(expected),
                        "document {index}, explicit {explicit}"
                    );
                    let backend = CliBackend::for_current_request().unwrap();
                    assert!(matches!(
                        backend.diagnostics().mode,
                        CalculationModeStatus::LibEphemeris {
                            mode: LebCalculationMode::Horizons,
                            ..
                        }
                    ));
                    assert!(
                        invocation_services::var("LIBEPHEMERIS_DATA_DIR").is_err(),
                        "TOML is metadata, not an ENV assignment"
                    );
                    assert!(
                        !expected.exists(),
                        "configuration must not create its data directory"
                    );
                })
                .unwrap();
            });
        }
    }
}

/// Live ENV keeps its original spelling while Source strip/expand/absolute
/// precedence resolves the setup path. False/wrong-type cached values preserve
/// the existing default; the captured native selection survives file mutation.
#[test]
fn root_canonical_toml_data_directory_preserves_priority_and_reopen_snapshot() {
    let fixture = DotenvFixture::new("canonical-data-priority");
    let config = fixture.directory.join("libephemeris-config.toml");
    let cases = [
        (
            "data_dir = 'cached/../canonical'",
            None,
            Some(fixture.directory.join("canonical")),
        ),
        (
            "data_dir = 'cached'",
            Some("\u{2003} ~/env/../selected \t"),
            Some(fixture.directory.join("home/selected")),
        ),
        (
            "data_dir = 'cached/../canonical'",
            Some(" \u{2003}\t "),
            Some(fixture.directory.join("canonical")),
        ),
        (
            "data_dir = '~unavailable-account/a/../kept'",
            None,
            Some(fixture.directory.join("~unavailable-account/kept")),
        ),
        (
            "data_dir = ''",
            None,
            Some(fixture.directory.join("home/.libephemeris")),
        ),
        (
            "data_dir = true",
            None,
            Some(fixture.directory.join("home/.libephemeris")),
        ),
    ];
    for (assignment, environment_value, expected) in cases {
        std::fs::write(&config, format!("[libephemeris]\n{assignment}\n")).unwrap();
        let entries: Vec<_> = environment_value
            .into_iter()
            .map(|value| ("LIBEPHEMERIS_DATA_DIR", value))
            .collect();
        invocation_services::with_services(fixture.services(&entries), || {
            options(&["--backend=libephemeris"])
                .configured(|| {
                    let environment =
                        CliBackend::setup_without_leb_file(Some("horizons".into())).unwrap();
                    let captured = CliBackend::discovery_options(&environment)
                        .checked()
                        .unwrap();
                    assert_eq!(
                        captured.directory, expected,
                        "{assignment}, ENV {environment_value:?}"
                    );
                    assert_eq!(
                        invocation_services::var("LIBEPHEMERIS_DATA_DIR")
                            .ok()
                            .as_deref(),
                        environment_value
                    );
                })
                .unwrap();
        });
    }
    std::fs::write(
        &config,
        "[libephemeris]\ndata_dir = 'captured/../retained'\n",
    )
    .unwrap();
    invocation_services::with_services(fixture.services(&[]), || {
        options(&["--backend=libephemeris"])
            .configured(|| {
                let environment = CliBackend::setup_without_leb_file(Some("horizons".into())).unwrap();
                let captured = CliBackend::discovery_options(&environment).checked().unwrap();
                assert_eq!(captured.directory, Some(fixture.directory.join("retained")));
                let mut backend = kerykeion_core::backend::libephemeris::LibEphemerisBackend::with_discovered_cumulative_setup_in(captured, &environment).unwrap();
                let changed = fixture.directory.join("changed");
                std::fs::create_dir(&changed).unwrap();
                std::fs::write(changed.join("de440.bsp"), b"not an SPK; a reread must not select this file").unwrap();
                std::fs::write(&config, "[libephemeris]\ndata_dir = 'changed'\n").unwrap();
                backend.close();
                assert!(!backend.is_serving());
                backend.reopen().expect("reopen must replay the captured root without reading canonical TOML again");
                assert!(backend.is_serving());
                assert!(!fixture.directory.join("retained").exists());
            })
            .unwrap();
    });
}

/// Own the same selected text config while allowing raw HOME and genuine
/// account/cwd errors at the data-root primitive, without process mutation.
struct DataDirectoryEnvironment {
    values: BTreeMap<String, OsString>,
    directory: PathBuf,
    cwd_errno: Option<i32>,
    account_errno: Option<i32>,
}
impl CommandEnvironment for DataDirectoryEnvironment {
    fn var_os(&self, name: &str) -> Option<OsString> {
        self.values.get(name).cloned()
    }
    fn keys_os(&self) -> io::Result<Vec<OsString>> {
        Ok(self.values.keys().map(OsString::from).collect())
    }
    fn current_dir(&self) -> io::Result<PathBuf> {
        match self.cwd_errno {
            Some(errno) => Err(io::Error::from_raw_os_error(errno)),
            None => Ok(self.directory.clone()),
        }
    }
    fn account_home(
        &self,
        name: Option<&str>,
    ) -> Result<Option<OsString>, kerykeion_core::platform_home::HomeError> {
        match self.account_errno {
            Some(errno) => {
                assert_eq!(name, Some("owned-lookup"));
                Err(kerykeion_core::platform_home::HomeError::Io(
                    io::Error::from_raw_os_error(errno),
                ))
            }
            None => Ok(None),
        }
    }
}
impl DataDirectoryEnvironment {
    fn new(fixture: &DotenvFixture) -> Self {
        Self {
            values: BTreeMap::from([
                ("KERYKEION_BACKEND".into(), "libephemeris".into()),
                ("KERYKEION_LEB_MODE".into(), "horizons".into()),
                (
                    "HOME".into(),
                    fixture.directory.join("home").into_os_string(),
                ),
                (
                    "LIBEPHEMERIS_ENV_FILE".into(),
                    fixture.directory.join("missing.env").into_os_string(),
                ),
                (
                    "LIBEPHEMERIS_CONFIG".into(),
                    fixture.directory.join("selected.toml").into_os_string(),
                ),
            ]),
            directory: fixture.directory.clone(),
            cwd_errno: None,
            account_errno: None,
        }
    }
    fn services(self) -> Arc<CommandServices> {
        Arc::new(CommandServices {
            environment: Some(Arc::new(self)),
            ..Default::default()
        })
    }
}

/// A selected tilde root retains original POSIX HOME bytes through full TOML,
/// the shared policy and the actual no-data owner, without Unicode replacement.
#[cfg(unix)]
#[test]
fn root_canonical_data_directory_keeps_nonunicode_home_bytes() {
    use std::os::unix::ffi::OsStringExt;
    let fixture = DotenvFixture::new("canonical-home-bytes");
    std::fs::write(
        fixture.directory.join("selected.toml"),
        "[libephemeris]\ndata_dir = '~/nested/../retained'\n",
    )
    .unwrap();
    for explicit in [false, true] {
        let mut environment = DataDirectoryEnvironment::new(&fixture);
        let mut raw_home = fixture.directory.as_os_str().to_os_string().into_vec();
        raw_home.extend_from_slice(b"/home-\xff//");
        let original_home = OsString::from_vec(raw_home.clone());
        environment
            .values
            .insert("HOME".into(), original_home.clone());
        raw_home.truncate(raw_home.len() - 2);
        raw_home.extend_from_slice(b"/retained");
        let expected = PathBuf::from(OsString::from_vec(raw_home));
        invocation_services::with_services(environment.services(), || {
            options(if explicit {
                &["--backend=libephemeris"]
            } else {
                &[]
            })
            .configured(|| {
                let captured = CliBackend::setup_without_leb_file(Some("horizons".into())).unwrap();
                let options = CliBackend::discovery_options(&captured).checked().unwrap();
                assert_eq!(options.directory, Some(expected.clone()));
                assert_eq!(
                    invocation_services::var_os("HOME"),
                    Some(original_home.clone())
                );
                assert!(CliBackend::for_current_request().is_ok());
                assert!(!expected.exists());
            })
            .unwrap();
        });
    }
}

/// Lexical abspath preserves exactly two leading slashes and clamps parents at
/// the root. Relative parents use the owned cwd without resolving any symlink.
#[test]
fn root_canonical_data_directory_keeps_posix_root_and_parent_semantics() {
    let fixture = DotenvFixture::new("canonical-posix-paths");
    let cases = [
        ("//host/a/../../../retained", PathBuf::from("//retained")),
        (
            "///host//nested/../retained/./",
            PathBuf::from("/host/retained"),
        ),
        ("/first/../../retained", PathBuf::from("/retained")),
        (
            "../sibling/../retained",
            fixture.directory.parent().unwrap().join("retained"),
        ),
    ];
    for (path, expected) in cases {
        std::fs::write(
            fixture.directory.join("selected.toml"),
            format!("[libephemeris]\ndata_dir = '{path}'\n"),
        )
        .unwrap();
        invocation_services::with_services(
            DataDirectoryEnvironment::new(&fixture).services(),
            || {
                options(&["--backend=libephemeris"])
                    .configured(|| {
                        let captured =
                            CliBackend::setup_without_leb_file(Some("horizons".into())).unwrap();
                        let actual = CliBackend::discovery_options(&captured)
                            .checked()
                            .unwrap()
                            .directory
                            .expect("a supplied root must be captured");
                        assert_eq!(actual.as_os_str(), expected.as_os_str());
                        assert!(CliBackend::for_current_request().is_ok());
                    })
                    .unwrap();
            },
        );
    }
}

/// Real native cwd/account failures retain their primitive class, errno and
/// original IO backing at root admission; no configured handler may run.
#[test]
fn root_canonical_data_directory_stops_on_original_cwd_and_account_errors() {
    use kerykeion_core::foundation::error::KerykeionError;
    let fixture = DotenvFixture::new("canonical-path-errors");
    for account in [false, true] {
        let path = if account {
            "~owned-lookup/retained"
        } else {
            "relative/retained"
        };
        std::fs::write(
            fixture.directory.join("selected.toml"),
            format!("[libephemeris]\ndata_dir = '{path}'\n"),
        )
        .unwrap();
        let mut environment = DataDirectoryEnvironment::new(&fixture);
        if account {
            environment.account_errno = Some(13);
        } else {
            environment.cwd_errno = Some(13);
        }
        invocation_services::with_services(environment.services(), || {
            let mut called = false;
            let error = options(&["--backend=libephemeris"])
                .configured(|| called = true)
                .unwrap_err();
            assert!(!called);
            let ConfigurationError::Input(KerykeionError::IoError { path, message, .. }) = error
            else {
                panic!("path IO errors must stop before native constructor selection");
            };
            assert!(path.is_empty());
            assert_eq!(message, io::Error::from_raw_os_error(13).to_string());
        });
    }
}

/// The selected vendor captures its raw default once before the handler, then
/// shared data-root policy applies live overrides or late path primitives. No
/// directory/kernel/HTTP acquisition is needed for this no-image native setup.
#[cfg(unix)]
#[test]
fn root_default_data_directory_captures_home_once_and_preserves_late_policy() {
    use std::os::unix::ffi::OsStringExt;
    use std::sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    };
    struct Environment {
        values: Mutex<BTreeMap<String, OsString>>,
        cwd: Mutex<PathBuf>,
        account: Option<OsString>,
        account_errno: Option<i32>,
        account_calls: AtomicUsize,
    }
    impl CommandEnvironment for Environment {
        fn var_os(&self, name: &str) -> Option<OsString> {
            self.values.lock().unwrap().get(name).cloned()
        }
        fn keys_os(&self) -> io::Result<Vec<OsString>> {
            Ok(self
                .values
                .lock()
                .unwrap()
                .keys()
                .map(OsString::from)
                .collect())
        }
        fn current_dir(&self) -> io::Result<PathBuf> {
            Ok(self.cwd.lock().unwrap().clone())
        }
        fn account_home(
            &self,
            name: Option<&str>,
        ) -> Result<Option<OsString>, kerykeion_core::platform_home::HomeError> {
            assert!(name.is_none());
            self.account_calls.fetch_add(1, Ordering::SeqCst);
            match self.account_errno {
                Some(errno) => Err(kerykeion_core::platform_home::HomeError::Io(
                    io::Error::from_raw_os_error(errno),
                )),
                None => Ok(self.account.clone()),
            }
        }
    }
    let fixture = DotenvFixture::new("captured-default-data");
    let later = fixture.directory.join("later");
    std::fs::create_dir(&later).unwrap();
    let late_home = fixture.directory.join("changed-home");
    let mut raw = fixture.directory.as_os_str().to_os_string().into_vec();
    raw.extend_from_slice(b"/home-\xff//");
    let raw_home = OsString::from_vec(raw);
    let cases = [
        (
            Some(OsString::from("captured/../relative")),
            None,
            later.join("relative/.libephemeris"),
            0,
        ),
        (
            Some(OsString::from("")),
            None,
            PathBuf::from("/.libephemeris"),
            0,
        ),
        (
            Some(raw_home.clone()),
            None,
            PathBuf::from(raw_home).join(".libephemeris"),
            0,
        ),
        (
            None,
            Some(fixture.directory.join("account-home").into_os_string()),
            fixture.directory.join("account-home/.libephemeris"),
            1,
        ),
        // Unknown UID leaves '~' in the snapshot; initial root admission
        // expands it once more before this handler supplies a new HOME.
        (None, None, late_home.join(".libephemeris"), 2),
    ];
    for (home, account, expected, account_calls) in cases {
        let mut values = BTreeMap::from([
            ("KERYKEION_BACKEND".into(), "libephemeris".into()),
            ("KERYKEION_LEB_MODE".into(), "horizons".into()),
            ("LIBEPHEMERIS_PRECISION".into(), "medium".into()),
            (
                "LIBEPHEMERIS_ENV_FILE".into(),
                fixture.directory.join("absent.env").into_os_string(),
            ),
            (
                "LIBEPHEMERIS_CONFIG".into(),
                fixture.directory.join("absent.toml").into_os_string(),
            ),
        ]);
        if let Some(home) = home {
            values.insert("HOME".into(), home);
        }
        let environment = Arc::new(Environment {
            values: Mutex::new(values),
            cwd: Mutex::new(fixture.directory.clone()),
            account,
            account_errno: None,
            account_calls: AtomicUsize::new(0),
        });
        let frame = Arc::new(CommandServices {
            environment: Some(environment.clone()),
            ..Default::default()
        });
        invocation_services::with_services(frame, || {
            options(&["--backend=libephemeris"]).configured(||{
                // This must not recapture the changed HOME as the import default.
                environment.values.lock().unwrap().insert("HOME".into(),late_home.clone().into_os_string());
                *environment.cwd.lock().unwrap()=later.clone();
                let captured=CliBackend::setup_without_leb_file(Some("horizons".into())).unwrap();
                let selected=CliBackend::discovery_options(&captured).unwrap();
                assert_eq!(selected.directory.as_ref(),Some(&expected));
                assert_eq!(environment.account_calls.load(Ordering::SeqCst),account_calls);
                assert!(invocation_services::var("LIBEPHEMERIS_DATA_DIR").is_err());
                let mut owner=kerykeion_core::backend::libephemeris::LibEphemerisBackend::with_discovered_cumulative_setup_in(selected,&captured).unwrap();
                owner.close(); owner.reopen().unwrap();
                assert!(owner.is_serving());
                assert_eq!(environment.account_calls.load(Ordering::SeqCst),account_calls);
                assert!(!expected.exists(),"default resolution created a data directory");
                let live_root=fixture.directory.join("live-root");
                environment.values.lock().unwrap().insert("LIBEPHEMERIS_DATA_DIR".into(),live_root.clone().into_os_string());
                let live=CliBackend::setup_without_leb_file(Some("horizons".into())).unwrap();
                assert_eq!(CliBackend::discovery_options(&live).unwrap().directory,Some(live_root));
            }).unwrap();
        });
    }
    // Default UID errors are genuine primitive errors; the command is not run.
    // The explicit native file path and Swiss never require this default stage.
    let environment = Arc::new(Environment {
        values: Mutex::new(BTreeMap::from([
            ("KERYKEION_LEB_MODE".into(), "horizons".into()),
            (
                "LIBEPHEMERIS_ENV_FILE".into(),
                fixture.directory.join("absent.env").into_os_string(),
            ),
            (
                "LIBEPHEMERIS_CONFIG".into(),
                fixture.directory.join("absent.toml").into_os_string(),
            ),
        ])),
        cwd: Mutex::new(fixture.directory.clone()),
        account: None,
        account_errno: Some(13),
        account_calls: AtomicUsize::new(0),
    });
    let frame = Arc::new(CommandServices {
        environment: Some(environment.clone()),
        ..Default::default()
    });
    invocation_services::with_services(frame, || {
        let mut called = false;
        let error = options(&["--backend=libephemeris"])
            .configured(|| called = true)
            .unwrap_err();
        assert!(!called);
        assert!(matches!(
            error,
            ConfigurationError::Input(
                kerykeion_core::foundation::error::KerykeionError::IoError { .. }
            )
        ));
        let count = environment.account_calls.load(Ordering::SeqCst);
        let file = fixture.directory.join("missing-explicit.leb2");
        let error = options(&[
            "--backend=libephemeris",
            "--leb-file",
            file.to_str().unwrap(),
        ])
        .configured(|| called = true)
        .unwrap_err();
        assert!(
            matches!(error, ConfigurationError::Native(_)),
            "explicit file lost its constructor error"
        );
        assert_eq!(environment.account_calls.load(Ordering::SeqCst), count);
        options(&["--backend=swiss"])
            .configured(|| called = true)
            .unwrap();
        assert!(called);
        assert_eq!(environment.account_calls.load(Ordering::SeqCst), count);
    });
}
