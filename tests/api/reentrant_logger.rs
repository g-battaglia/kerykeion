//! A host logger may call the backend that reported an unreadable optional file.
//! Keep this test in its own executable: the logging facade is process-global.

use kerykeion_core::backend::LibEphemerisBackend;
use std::cell::{Cell, OnceCell};
use std::time::Duration;

thread_local! {
    /// Both the host and its synchronous logger use this exact owner.
    static OWNER: OnceCell<LibEphemerisBackend> = const { OnceCell::new() };
    /// Count callbacks independently of the success of the nested request.
    static WARNINGS: Cell<usize> = const { Cell::new(0) };
}

/// Application logger that needs another position while processing a warning.
struct ReentrantLogger;

impl log::Log for ReentrantLogger {
    fn enabled(&self, _: &log::Metadata<'_>) -> bool {
        true
    }

    fn log(&self, record: &log::Record<'_>) {
        if record
            .args()
            .to_string()
            .contains("Failed to open optional LEB")
        {
            WARNINGS.set(WARNINGS.get() + 1);
            // Bound recursion even if the engine loses its delivery guard.
            if WARNINGS.get() == 1 {
                calculate();
            }
        }
    }

    fn flush(&self) {}
}

/// Request the Sun through the public Auto chain with analytical fallback.
fn calculate() {
    OWNER.with(|owner| {
        let (values, _) = owner
            .get()
            .unwrap()
            .calc_ut_raw(2_451_545.0, 0, 258)
            .unwrap();
        assert!(values[0].is_finite());
    });
}

/// Reentry cannot deadlock, duplicate a warning or suppress a later one.
#[test]
fn logger_can_reenter_the_same_backend() {
    let home = std::env::temp_dir().join(format!("kerykeion-reentry-{}", std::process::id()));
    let directory = home.join(".libephemeris/leb");
    std::fs::create_dir(&home).unwrap();
    std::fs::create_dir_all(&directory).unwrap();
    std::fs::write(directory.join("base_core.leb2"), b"LEB2").unwrap();
    let (sender, receiver) = std::sync::mpsc::channel();
    let working_home = home.clone();
    let worker = std::thread::spawn(move || {
        let backend =
            LibEphemerisBackend::with_default_leb_file_in(None, Some("auto"), working_home)
                .unwrap();
        OWNER.with(|owner| assert!(owner.set(backend).is_ok()));
        log::set_logger(&ReentrantLogger).unwrap();
        log::set_max_level(log::LevelFilter::Warn);
        calculate();
        assert_eq!(WARNINGS.get(), 1);
        calculate();
        assert_eq!(WARNINGS.get(), 2);
        sender.send(()).unwrap();
    });
    let completed = receiver.recv_timeout(Duration::from_secs(15));
    std::fs::remove_dir_all(home).unwrap();
    completed.expect("logger did not return from the nested request");
    worker.join().unwrap();
}
