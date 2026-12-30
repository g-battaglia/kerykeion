//! Conditions under which native longitude searches may skip reads.

use super::LibEphemerisBackend;
use crate::backend::ContinuousMotion;
use crate::backend::diagnostics::LebCalculationMode;
use libephemeris_core::constants::{EARTH, PLUTO, SUN};
use libephemeris_core::leb::{LebFile, SECTION_NUTATION};

/// More than the clocks, the light time and the sampling of rates move a read.
const MARGIN_DAYS: f64 = 2.0;

/// Prove the motion of the Sun, the Moon and the planets over `range`.
///
/// The coverage of a body implies that every read succeeds only for a published
/// file within its reader limits; see [`LebFile::serves_every_read`]. Another
/// file may fail at any instant.
pub(super) fn prove(
    backend: &LibEphemerisBackend,
    range: [f64; 2],
    complete_reads: usize,
) -> Option<ContinuousMotion> {
    let ordered = range[0].is_finite() && range[1].is_finite() && range[0] <= range[1];
    if !ordered || backend.iers.is_some() || libephemeris_core::trace::records_operations() {
        return None;
    }
    if !matches!(
        backend.lifecycle.requested_mode(),
        LebCalculationMode::Leb | LebCalculationMode::Auto
    ) {
        return None;
    }
    // Both modes read the images of the same admitted context.
    // An unreadable file is reported by the reads that need it, not from here.
    let session =
        libephemeris_core::config::inspect_available_data(|| backend.planetary_session(None, None))
            .ok()?;
    let context = session.context();
    let proved = context.spk_registry().is_empty()
        && !context.effective_iers_delta_t()
        && serves_every_read(context.leb_files(), range, complete_reads);
    proved.then(|| ContinuousMotion::over(range))
}

/// Whether every read of every body of an apparent position succeeds.
fn serves_every_read(files: &[LebFile], range: [f64; 2], complete_reads: usize) -> bool {
    let mut covered = false;
    let mut serving = Vec::with_capacity(files.len());
    for file in files {
        let Ok(index) = file.index() else {
            return false;
        };
        let mut bodies = (SUN..=PLUTO).chain([EARTH]);
        // The nutation may come from a file without any of these bodies.
        if !bodies.clone().any(|body| index.has_body(body))
            && index.section(SECTION_NUTATION).is_none()
        {
            continue;
        }
        serving.push(file);
        covered |= bodies.all(|body| {
            index.body_coverage(body).is_some_and(|(start, end)| {
                start + MARGIN_DAYS <= range[0] && range[1] <= end - MARGIN_DAYS
            })
        });
    }
    // This comes last: it is the only part that may read the files.
    covered
        && serving
            .into_iter()
            .all(|file| file.serves_every_read(complete_reads))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::{PositionService, RiseSetService};
    use libephemeris_core::config::ConfigurationSources;

    const YEAR: [f64; 2] = [2_451_545.0, 2_451_910.0];

    fn backend(mode: &str) -> LibEphemerisBackend {
        let sources = ConfigurationSources::load(Default::default(), None, None);
        LibEphemerisBackend::with_native_sources(sources, mode).unwrap()
    }

    #[test]
    fn bundled_data_are_proved_only_inside_their_coverage_and_unobserved() {
        for mode in ["auto", "leb"] {
            let backend = backend(mode);
            assert_eq!(
                backend.continuous_motion(YEAR, 0),
                Some(ContinuousMotion::over(YEAR))
            );
            for range in [
                [2_396_000.0, YEAR[1]],
                [YEAR[0], 2_600_000.0],
                [YEAR[1], YEAR[0]],
                [f64::NAN, YEAR[1]],
                [YEAR[0], f64::INFINITY],
            ] {
                assert_eq!(backend.continuous_motion(range, usize::MAX), None);
            }
            let (observed, _) = libephemeris_core::trace::capture_events(|| {
                backend.continuous_motion(YEAR, usize::MAX)
            });
            assert_eq!(observed, None);
            assert!(backend.continuous_motion(YEAR, 0).is_some());
        }
    }

    #[test]
    fn an_unreadable_optional_file_is_neither_proved_nor_reported() {
        static WARNINGS: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
        struct Capture;
        impl log::Log for Capture {
            fn enabled(&self, _: &log::Metadata<'_>) -> bool {
                true
            }
            fn log(&self, record: &log::Record<'_>) {
                let message = record.args().to_string();
                if message.contains("kerykeion-unreadable") {
                    WARNINGS.lock().unwrap().push(message);
                }
            }
            fn flush(&self) {}
        }
        log::set_logger(&Capture).unwrap();
        log::set_max_level(log::LevelFilter::Warn);
        let home =
            std::env::temp_dir().join(format!("kerykeion-unreadable-{}", std::process::id()));
        let directory = home.join(".libephemeris/leb");
        std::fs::create_dir_all(&directory).unwrap();
        std::fs::write(directory.join("base_core.leb2"), b"LEB2").unwrap();
        let backend =
            LibEphemerisBackend::with_default_leb_file_in(None, Some("auto"), home.clone())
                .unwrap();
        let count = || WARNINGS.lock().unwrap().len();
        let before = count();
        assert_eq!(backend.continuous_motion(YEAR, usize::MAX), None);
        assert_eq!(count(), before);
        // Every request still reports the file.
        for request in 1..=2 {
            backend.planetary_session(None, None).unwrap();
            assert_eq!(count(), before + request);
        }
        std::fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn a_selected_file_is_hashed_after_enough_work_and_must_be_published() {
        let directory =
            std::env::temp_dir().join(format!("kerykeion-published-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        let bytes = libephemeris_core::leb::bundled_base_core()
            .unwrap()
            .bytes()
            .unwrap()
            .to_vec();
        let enough = bytes.len() / (32 * 1024);
        let mut changed = bytes.clone();
        *changed.last_mut().unwrap() ^= 1;
        for (name, bytes, published) in [("same", bytes, true), ("changed", changed, false)] {
            let path = directory.join(name);
            std::fs::write(&path, bytes).unwrap();
            let backend = LibEphemerisBackend::with_leb_file(path).unwrap();
            assert_eq!(backend.continuous_motion(YEAR, enough - 1), None);
            assert_eq!(backend.continuous_motion(YEAR, 1).is_some(), published);
            // Unused solar events are left out under the same proof.
            assert_eq!(backend.allows_single_events(YEAR), published);
            // The digest is kept.
            assert_eq!(backend.continuous_motion(YEAR, 0).is_some(), published);
        }
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn a_file_with_only_nutation_must_be_published_too() {
        let core = libephemeris_core::leb::bundled_base_core().unwrap();
        let mut bytes = core.bytes().unwrap().to_vec();
        // The number of bodies in the header.
        bytes[12..16].copy_from_slice(&0_u32.to_le_bytes());
        let nutation_only = LebFile::from_bytes("nutation".into(), bytes).unwrap();
        assert!(serves_every_read(
            std::slice::from_ref(&core),
            YEAR,
            usize::MAX
        ));
        assert!(!serves_every_read(&[nutation_only, core], YEAR, usize::MAX));
    }

    /// Jupiter and Saturn are never opposed here, and the last frame is just
    /// above the limit: only the complete scan reads it and reports it.
    #[test]
    fn a_reader_limit_that_refuses_a_frame_keeps_the_complete_scan() {
        use crate::foundation::enums::ZodiacType;
        use crate::sky::mundane_aspects::{BackendPairSpeeds, mundane_body, scan_mundane_aspects};
        const RANGE: [f64; 2] = [2_458_790.0, 2_458_846.0];
        let home = std::env::temp_dir().join(format!("kerykeion-limited-{}", std::process::id()));
        let directory = home.join(".libephemeris/leb");
        std::fs::create_dir_all(&directory).unwrap();
        let bundled = libephemeris_core::leb::bundled_base_core().unwrap();
        std::fs::write(directory.join("base_core.leb2"), bundled.bytes().unwrap()).unwrap();
        for (limits, refuses) in [
            ("compressed_bytes = 64900", true),
            ("cache_bytes = 65536", false),
        ] {
            std::fs::write(
                home.join(".libephemeris/config.toml"),
                format!("[libephemeris.leb_limits]\n{limits}\n"),
            )
            .unwrap();
            for mode in ["auto", "leb"] {
                let sources =
                    ConfigurationSources::load(Default::default(), None, Some(home.clone()));
                let backend = LibEphemerisBackend::with_native_sources(sources, mode).unwrap();
                let proof = backend.continuous_motion(RANGE, usize::MAX);
                assert_eq!(proof.is_none(), refuses, "{mode} {limits}");
                let events = scan_mundane_aspects(
                    &BackendPairSpeeds::new(&backend, ZodiacType::Tropical, None),
                    RANGE[0],
                    RANGE[1],
                    &["Jupiter", "Saturn"].map(|name| (name.into(), mundane_body(name).unwrap())),
                    &[("opposition".into(), 180.0)],
                );
                match events {
                    Ok(events) => assert!(!refuses && events.is_empty(), "{mode} {limits}"),
                    Err(error) => assert!(
                        refuses && error.to_string().contains("2458841.5"),
                        "{mode} {limits}: {error}"
                    ),
                }
            }
        }
        std::fs::remove_dir_all(home).unwrap();
    }
}
