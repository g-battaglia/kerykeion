//! Supplied input/writers exercise actual native commands without user files.

use kerykeion_cli::{
    invocation_io::{CommandInput, run_console_command_with_io},
    invocation_services::{CommandEnvironment, CommandServices},
};
use std::{
    ffi::OsString,
    io::{self, Cursor, Read, Write},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
};

/// Owned scratch input path; no profile-store writes or process env mutation.
struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "kerykeion-supplied-io-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed),
        ));
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn file(&self) -> PathBuf {
        let path = self.0.join("supplied-é.json");
        std::fs::write(&path, b"host bytes must not be consumed").unwrap();
        path
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).unwrap();
    }
}

/// Isolated native store; missing environment values stay missing.
struct Environment {
    root: PathBuf,
}
impl CommandEnvironment for Environment {
    fn var_os(&self, name: &str) -> Option<OsString> {
        match name {
            "XDG_CONFIG_HOME" => Some(self.root.as_os_str().to_owned()),
            _ => None,
        }
    }
}

fn services(root: &Path, input: Option<Arc<dyn CommandInput>>) -> Arc<CommandServices> {
    Arc::new(CommandServices {
        environment: Some(Arc::new(Environment {
            root: root.to_owned(),
        })),
        input,
        ..CommandServices::default()
    })
}

/// Current supplied stream, with a nested command at the actual read callback.
struct Input {
    bytes: Mutex<Cursor<Vec<u8>>>,
    paths: Mutex<Vec<PathBuf>>,
    root: PathBuf,
}
impl CommandInput for Input {
    fn read_file(&self, path: &Path) -> io::Result<Vec<u8>> {
        self.paths.lock().unwrap().push(path.to_owned());
        let (mut stdout, mut stderr) = (Vec::new(), Vec::new());
        let code = run_console_command_with_io(
            &["--version".into()],
            false,
            services(&self.root, None),
            &mut stdout,
            &mut stderr,
        );
        assert_eq!(code, 0);
        assert_eq!(stdout, concat!(env!("CARGO_PKG_VERSION"), "\n").as_bytes());
        assert!(stderr.is_empty());
        let mut bytes = Vec::new();
        self.bytes.lock().unwrap().read_to_end(&mut bytes)?;
        Ok(bytes)
    }
}

#[test]
fn supplied_input_and_writers_run_actual_profile_reader_with_nested_callback() {
    let scratch = Scratch::new();
    let path = scratch.file();
    let input = Arc::new(Input {
        bytes: Mutex::new(Cursor::new(
            serde_json::to_vec(&serde_json::json!({
                "kerykeion_profile": 1,
                "name": "Supplied recipe",
                "input": {"name": "Ada", "date": "1990-07-15", "time": "10:30"},
                "meta": {"kerykeion_version": "test"},
            }))
            .unwrap(),
        )),
        paths: Mutex::new(Vec::new()),
        root: scratch.0.clone(),
    });
    let selected = services(&scratch.0, Some(input.clone()));
    let (mut stdout, mut stderr) = (Vec::new(), Vec::new());
    assert_eq!(
        run_console_command_with_io(
            &[
                "subject".into(),
                "show".into(),
                path.display().to_string(),
                "-f".into(),
                "json".into()
            ],
            false,
            selected.clone(),
            &mut stdout,
            &mut stderr,
        ),
        0,
        "{}",
        String::from_utf8_lossy(&stderr)
    );
    let profile: serde_json::Value = serde_json::from_slice(&stdout).unwrap();
    assert_eq!(profile["name"], "Supplied recipe");
    assert!(stderr.is_empty());
    assert_eq!(*input.paths.lock().unwrap(), std::slice::from_ref(&path));
    assert_eq!(
        std::fs::read(&path).unwrap(),
        b"host bytes must not be consumed"
    );

    // Parser admission remains lazy even with a supplied stream installed.
    let (mut stdout, mut stderr) = (Vec::new(), Vec::new());
    assert_eq!(
        run_console_command_with_io(
            &["--version".into()],
            false,
            selected,
            &mut stdout,
            &mut stderr,
        ),
        0
    );
    assert_eq!(input.paths.lock().unwrap().len(), 1);
}

struct RefusedInput;
impl CommandInput for RefusedInput {
    fn read_file(&self, _: &Path) -> io::Result<Vec<u8>> {
        Err(io::Error::from_raw_os_error(13))
    }
}

#[test]
fn supplied_input_errors_and_invalid_utf8_keep_existing_profile_failures() {
    let scratch = Scratch::new();
    let path = scratch.file();
    let invalid = Arc::new(Input {
        bytes: Mutex::new(Cursor::new(vec![0xff])),
        paths: Mutex::new(Vec::new()),
        root: scratch.0.clone(),
    });
    for (input, expected) in [
        (
            Arc::new(RefusedInput) as Arc<dyn CommandInput>,
            "[Errno 13]",
        ),
        (
            invalid as Arc<dyn CommandInput>,
            "'utf-8' codec can't decode byte 0xff",
        ),
    ] {
        let (mut stdout, mut stderr) = (Vec::new(), Vec::new());
        let code = run_console_command_with_io(
            &[
                "subject".into(),
                "show".into(),
                path.display().to_string(),
                "-f".into(),
                "json".into(),
            ],
            false,
            services(&scratch.0, Some(input)),
            &mut stdout,
            &mut stderr,
        );
        assert_eq!(code, 4);
        assert!(stdout.is_empty());
        assert!(
            String::from_utf8_lossy(&stderr).contains(expected),
            "{}",
            String::from_utf8_lossy(&stderr)
        );
    }

    // Settings consume the same bytes through their existing decoder/error owner.
    let invalid_settings = Arc::new(Input {
        bytes: Mutex::new(Cursor::new(vec![0xff])),
        paths: Mutex::new(Vec::new()),
        root: scratch.0.clone(),
    });
    let (mut stdout, mut stderr) = (Vec::new(), Vec::new());
    let mut argv: Vec<String> = "natal --date 1990-07-15 --time 10:30 --lat 41.9 --lng 12.5 --tz Europe/Rome -f svg --chart-settings"
        .split_whitespace().map(str::to_owned).collect();
    argv.push(path.display().to_string());
    let code = run_console_command_with_io(
        &argv,
        false,
        services(&scratch.0, Some(invalid_settings.clone())),
        &mut stdout,
        &mut stderr,
    );
    assert_eq!(code, 4, "{}", String::from_utf8_lossy(&stderr));
    assert!(stdout.is_empty());
    assert!(String::from_utf8_lossy(&stderr).contains("'utf-8' codec can't decode byte 0xff"));
    assert_eq!(*invalid_settings.paths.lock().unwrap(), [path]);
}

struct RefusedWriter;
impl Write for RefusedWriter {
    fn write(&mut self, _: &[u8]) -> io::Result<usize> {
        Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "supplied writer refusal",
        ))
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn supplied_delivery_writes_utf8_and_reports_writer_errors() {
    let scratch = Scratch::new();
    let path = scratch.file();
    let args = ["subject".into(), "path".into(), path.display().to_string()];
    let (mut stdout, mut stderr) = (Vec::new(), Vec::new());
    assert_eq!(
        run_console_command_with_io(
            &args,
            false,
            services(&scratch.0, None),
            &mut stdout,
            &mut stderr,
        ),
        0,
        "{}",
        String::from_utf8_lossy(&stderr)
    );
    assert_eq!(stdout, format!("{}\n", path.display()).as_bytes());
    assert!(stderr.is_empty());
    for argv in [&["--version".into()][..], &args[..]] {
        let mut stderr = Vec::new();
        assert_eq!(
            run_console_command_with_io(
                argv,
                false,
                services(&scratch.0, None),
                &mut RefusedWriter,
                &mut stderr,
            ),
            1
        );
        assert!(String::from_utf8_lossy(&stderr).contains("supplied writer refusal"));
    }
}
