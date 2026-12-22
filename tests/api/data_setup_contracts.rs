use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::process::Command;

use kerykeion_core::backend::data_setup::{
    LICENSE_WARNING, LicenseDecision, NativeSetupIo, SETUP_PROG, SetupFailure, SetupIo,
    SetupOptions, SetupSummary, default_path, default_target_dir, default_target_dir_checked,
    main_with_default_and_prompt, main_with_prompt, setup_help, workflow, write_argument_error,
};

#[test]
fn help_repeats_the_same_options_in_source_order() {
    let target = Path::new("/capture/custom");
    assert_eq!(
        SetupOptions::description(),
        "Download Swiss Ephemeris data files for the swisseph backend."
    );
    assert_eq!(
        SetupOptions::target_help(target),
        "Target directory (default: /capture/custom)"
    );
    assert_eq!(
        SetupOptions::yes_help(),
        "Skip license confirmation (for CI/scripts)"
    );
    assert_eq!(
        SetupOptions::skip_asteroids_help(),
        "Skip TNO/asteroid ephemeris files"
    );
    assert_eq!(
        setup_help(target),
        "usage: python -m kerykeion.swisseph_setup [--target TARGET] [--yes] [--skip-asteroids]\n\nDownload Swiss Ephemeris data files for the swisseph backend.\n\noptions:\n  -h, --help       show this help message and exit\n  --target TARGET Target directory (default: /capture/custom)\n  --yes, -y       Skip license confirmation (for CI/scripts)\n  --skip-asteroids Skip TNO/asteroid ephemeris files\n"
    );
}

#[test]
fn home_initialization_preserves_stage_order_and_failure_identity() {
    let trace = RefCell::new(Vec::new());
    let result = default_path::initialize_with(
        || {
            trace.borrow_mut().push("capture");
            Ok::<_, i32>(PathBuf::from(".kerykeion/sweph"))
        },
        || {
            trace.borrow_mut().push("home");
            Ok(PathBuf::from("relative/../home"))
        },
        |suffix, home| {
            trace.borrow_mut().push("join");
            Ok(home.join(suffix))
        },
    );
    assert_eq!(
        result,
        Ok(PathBuf::from("relative/../home/.kerykeion/sweph"))
    );
    assert_eq!(trace.into_inner(), ["capture", "home", "join"]);
    let refused = default_path::initialize_with(
        || Err::<(), i32>(31),
        || -> Result<(), i32> { panic!("failed capture must stop before home") },
        |_, _| panic!("failed capture must stop before join"),
    );
    assert_eq!(refused, Err(31));
}

#[test]
fn setup_home_and_stderr_are_projected_in_an_isolated_process() {
    const CHILD: &str = "KERYKEION_DATA_SETUP_CONTRACT_CHILD";
    if std::env::var_os(CHILD).is_some() {
        let target = PathBuf::from("relative/../custom/.kerykeion/sweph");
        if cfg!(unix) {
            assert_eq!(default_path::native_home().unwrap(), "relative/../custom");
            assert_eq!(default_path::native().unwrap(), target);
            assert_eq!(default_target_dir_checked().unwrap(), target);
            assert_eq!(default_target_dir(), Some(target));
        } else {
            assert!(default_path::native_home().is_err());
            assert!(default_path::native().is_err());
            assert!(default_target_dir_checked().is_err());
            assert_eq!(default_target_dir(), None);
        }
        write_argument_error("unrecognized local option").unwrap();
        return;
    }

    let result = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "data_setup_contracts::setup_home_and_stderr_are_projected_in_an_isolated_process",
            "--nocapture",
        ])
        .env(CHILD, "1")
        .env("HOME", "relative/../custom///")
        .output()
        .unwrap();
    assert!(result.status.success(), "{result:?}");
    assert!(
        String::from_utf8(result.stdout)
            .unwrap()
            .contains("1 passed")
    );
    assert_eq!(
        result.stderr,
        format!("{SETUP_PROG}: unrecognized local option\n").as_bytes()
    );
}

#[derive(Default)]
struct LocalSetupIo {
    lines: Vec<String>,
    directory: Option<PathBuf>,
}

impl SetupIo for LocalSetupIo {
    fn create_dir_all(&mut self, path: &Path) -> Result<(), String> {
        self.directory = Some(path.to_owned());
        Ok(())
    }

    fn file_nonempty(&self, path: &Path) -> bool {
        assert_eq!(path.parent(), self.directory.as_deref());
        true
    }

    fn write_atomic(&mut self, _: &Path, _: &[u8]) -> Result<(), String> {
        panic!("no writes for files already present")
    }

    fn fetch(&self, _: &str) -> Result<Vec<u8>, String> {
        panic!("no transfers for files already present")
    }

    fn emit(&mut self, line: &str) {
        self.lines.push(line.to_owned());
    }
}

#[test]
fn prompt_retains_the_original_service_failure_and_the_captured_default() {
    let target = Path::new("/capture/options");
    let options = SetupOptions {
        target: target.to_owned(),
        assume_yes: false,
        skip_asteroids: true,
    };
    let mut local = LocalSetupIo::default();
    let refused = main_with_prompt(&options, &mut local, |io| {
        assert_eq!(io.lines, [LICENSE_WARNING]);
        assert!(io.directory.is_none());
        let service = SetupFailure::Service("selected prompt failed".into());
        let SetupFailure::Service(original) = &service else {
            unreachable!()
        };
        assert_eq!(original, "selected prompt failed");
        Err(service)
    });
    assert_eq!(refused, Err("selected prompt failed".into()));
    assert_eq!(local.lines, [LICENSE_WARNING]);
    assert!(local.directory.is_none());

    let mut local = LocalSetupIo::default();
    let summary = main_with_default_and_prompt(&options, target, &mut local, |io| {
        assert_eq!(io.lines, [LICENSE_WARNING]);
        Ok(Some(" Y ".into()))
    })
    .unwrap()
    .unwrap();
    assert_eq!(
        summary,
        SetupSummary {
            downloaded: 0,
            existing: 4,
            failed: 0,
            is_default_target: true,
            target: "/capture/options".into()
        }
    );
    assert_eq!(local.directory.as_deref(), Some(target));

    let mut local = LocalSetupIo::default();
    let declined = main_with_prompt(&options, &mut local, |_| Ok(Some("no".into()))).unwrap();
    assert_eq!(declined, Err(LicenseDecision::Cancelled));
    assert_eq!(local.lines, [LICENSE_WARNING, "Download cancelled."]);
    assert!(local.directory.is_none());
}

#[test]
fn summary_stops_at_the_first_fallible_line_and_returns_the_same_writer() {
    let summary = SetupSummary {
        downloaded: 3,
        existing: 1,
        failed: 1,
        is_default_target: false,
        target: "selected".into(),
    };
    let mut io = NativeSetupIo::new(Vec::new());
    let mut calls = Vec::new();
    let error = summary.write_lines(
        |line| -> Result<(), <SummarySink as workflow::SummaryStages>::Error> {
            calls.push(line.to_owned());
            if line.starts_with("Failed:") {
                return Err(SetupFailure::Service("summary writer refused".into()));
            }
            io.emit_checked(line)
        },
    );
    assert_eq!(
        error,
        Err(SetupFailure::Service("summary writer refused".into()))
    );
    assert_eq!(
        calls,
        [
            "\n============================================================",
            "Downloaded:     3 files",
            "Found existing: 1 files",
            "Failed:         1 files",
        ]
    );
    assert_eq!(
        io.into_output(),
        b"\n============================================================\nDownloaded:     3 files\nFound existing: 1 files\n"
    );
}

struct SummarySink;

impl workflow::SummaryStages for SummarySink {
    type Error = SetupFailure;

    fn line(&mut self, _: &str) -> Result<(), Self::Error> {
        Err(SetupFailure::Service("summary writer refused".into()))
    }

    fn count(&mut self, _: workflow::Category, _: &str) -> Result<(), Self::Error> {
        panic!("the first line failed")
    }

    fn has_failures(&mut self) -> Result<bool, Self::Error> {
        panic!("the first line failed")
    }

    fn target(&mut self, _: &str) -> Result<(), Self::Error> {
        panic!("the first line failed")
    }

    fn is_default(&mut self) -> Result<bool, Self::Error> {
        panic!("the first line failed")
    }
}

#[test]
fn policy_associated_errors_preserve_identity_at_the_correct_stage() {
    assert_eq!(
        workflow::summary(&mut SummarySink),
        Err(SetupFailure::Service("summary writer refused".into()))
    );

    #[derive(Default)]
    struct Entry(Vec<&'static str>);

    impl workflow::EntryStages for Entry {
        type Args = ();
        type Answer = ();
        type Report = ();
        type Summary = ();
        type Error = SetupFailure;

        fn notice(&mut self) -> Result<(), Self::Error> {
            self.0.push("notice");
            Ok(())
        }

        fn assumes_yes(&mut self, _: &()) -> Result<bool, Self::Error> {
            self.0.push("acceptance flag");
            Ok(false)
        }

        fn answer(&mut self) -> Result<Option<()>, Self::Error> {
            self.0.push("answer");
            Ok(None)
        }

        fn abort(&mut self) -> Result<(), Self::Error> {
            self.0.push("returning exit");
            Ok(())
        }

        fn unbound_answer(&mut self) -> Self::Error {
            self.0.push("unbound answer");
            SetupFailure::Service("input remained unassigned".into())
        }

        fn accepts(&mut self, _: &()) -> Result<bool, Self::Error> {
            panic!("there was no answer")
        }

        fn cancel(&mut self) -> Result<(), Self::Error> {
            panic!("there was no licence decision")
        }

        fn download(&mut self, _: &()) -> Result<(), Self::Error> {
            panic!("download requires a licence decision")
        }

        fn summary(&mut self, _: &(), _: ()) -> Result<(), Self::Error> {
            panic!("no transfer occurred")
        }
    }

    let mut entry = Entry::default();
    assert_eq!(
        workflow::entry(&mut entry, &()),
        Err(SetupFailure::Service("input remained unassigned".into()))
    );
    assert_eq!(
        entry.0,
        [
            "notice",
            "acceptance flag",
            "answer",
            "returning exit",
            "unbound answer"
        ]
    );
}
