//! File/output lifecycle conformance vs pinned Python.
//!
//! Inputs: owned fixture in `validation/references/reference-file-lifecycle/`
//! (Kerykeion 6.0.3 drawer methods on synthetic stubs, no backend;
//! provenance in `provenance.json`; see
//! `tools/reference/dump_file_lifecycle_reference.py`). Overwrite behavior,
//! the unconditional `.svg` suffix and the non-minify quote arm
//! compare byte-exact (zero allowances). File round-trips run against
//! real temporary directories on the Rust side only. The foreign
//! working-directory render is Rust-side only: it proves the drawer
//! substitutes the compile-time embedded templates rather than
//! checkout-relative paths (the source loads its templates from the
//! installed package, likewise cwd-independent).
//!
//! Known adaptations (recorded, not hidden): the source `save_*`
//! methods return `None` and stash the document on `self.template`
//! (write-only there, never read back); the Rust port returns the
//! written `PathBuf` and carries no retained copy. The source prints
//! `SVG Generated Correctly in: …` to stdout; the Rust port prints
//! the same line. Neither print is asserted here (test-harness
//! captures stdout); the message template itself is pinned by
//! source-line assertion in the dump script.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;

use kerykeion_core::foundation::models::Subject;
use kerykeion_core::rendering::charts::{ChartDrawer, SvgRenderOptions};
use kerykeion_core::subjects::chart_data::{
    ChartData, ChartType, ElementDistribution, QualityDistribution, SingleChartData,
};

fn workspace() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).to_owned()
}

fn cases() -> serde_json::Value {
    let text = std::fs::read_to_string(
        workspace().join("validation/references/reference-file-lifecycle/cases.json"),
    )
    .unwrap();
    serde_json::from_str(&text).unwrap()
}

fn load_subject() -> Subject {
    let text = std::fs::read_to_string(
        workspace().join("validation/references/reference-chartdata/first_subject.json"),
    )
    .unwrap();
    serde_json::from_str(&text).unwrap()
}

fn natal_data(name: &str) -> ChartData {
    let mut subject = load_subject();
    subject.name = name.to_owned();
    let totals: HashMap<String, f64> = HashMap::new();
    ChartData::Single(Box::new(SingleChartData {
        chart_type: ChartType::Natal,
        subject,
        aspects: Vec::new(),
        element_distribution: ElementDistribution::from_totals(&totals).unwrap(),
        quality_distribution: QualityDistribution::from_totals(&totals).unwrap(),
        angularities: Vec::new(),
        stelliums: Vec::new(),
        active_points: Vec::new(),
        active_aspects: Vec::new(),
        single_return_type: None,
        composite_info: None,
    }))
}

fn scratch_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir()
        .join("kerykeion-file-lifecycle")
        .join(format!("{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn second_save_overwrites_silently_on_the_same_path() {
    let payload = cases();
    let overwrite = &payload["overwrite"];
    let data = natal_data("John Lennon");
    let drawer = ChartDrawer::new(&data).unwrap();
    let dir = scratch_dir("overwrite");
    let options = SvgRenderOptions::default();

    let first = drawer
        .save_svg_with_options(Some(dir.as_path()), None, &options)
        .unwrap();
    assert_eq!(
        first.file_name().unwrap().to_str().unwrap(),
        overwrite["default_name"].as_str().unwrap(),
        "default filename diverged from the pin"
    );
    // A stale longer file must be truncated, not appended to or renamed.
    std::fs::write(&first, "stale-content-longer-than-any-render").unwrap();
    let second = drawer
        .save_svg_with_options(Some(dir.as_path()), None, &options)
        .unwrap();
    assert!(
        overwrite["same_path"].as_bool().unwrap(),
        "fixture must pin same-path"
    );
    assert_eq!(second, first, "second save must reuse the path silently");
    let rendered = drawer.render_with_options(&options).unwrap();
    assert_eq!(
        std::fs::read_to_string(&first).unwrap(),
        rendered.svg,
        "second save must truncate the stale file with the fresh render"
    );
    let entries: Vec<_> = std::fs::read_dir(&dir).unwrap().collect();
    assert_eq!(entries.len(), 1, "no sidecar or renamed file may appear");
}

#[test]
fn custom_filename_always_gains_the_svg_suffix() {
    let payload = cases();
    let extension = &payload["extension"];
    let data = natal_data("John Lennon");
    let drawer = ChartDrawer::new(&data).unwrap();
    let dir = scratch_dir("extension");
    let options = SvgRenderOptions::default();

    let dotted = drawer
        .save_svg_with_options(Some(dir.as_path()), Some("mychart.svg"), &options)
        .unwrap();
    assert_eq!(
        dotted.file_name().unwrap().to_str().unwrap(),
        extension["dotted_name"].as_str().unwrap(),
        "dotted custom filename diverged from the pin"
    );
    let hostile = drawer
        .save_svg_with_options(Some(dir.as_path()), Some("../../evil"), &options)
        .unwrap();
    assert_eq!(
        hostile.file_name().unwrap().to_str().unwrap(),
        extension["hostile_name"].as_str().unwrap(),
        "hostile custom filename diverged from the pin"
    );
    assert!(
        hostile.starts_with(&dir),
        "sanitized stem must stay inside the dir"
    );
}

#[test]
fn default_save_normalizes_quotes_without_collapsing_whitespace() {
    let payload = cases();
    let quotes = &payload["quotes"];
    // The fixture pins the exact non-minify transform on a fixed input.
    assert_eq!(
        quotes["non_minify"].as_str().unwrap(),
        quotes["input"].as_str().unwrap().replace('"', "'"),
        "fixture must pin the quote-only transform"
    );
    // The real default save carries the same contract: single quotes
    // only, with the renderer's own newlines preserved.
    let data = natal_data("John Lennon");
    let drawer = ChartDrawer::new(&data).unwrap();
    let dir = scratch_dir("quotes");
    let path = drawer
        .save_svg_with_options(Some(dir.as_path()), None, &SvgRenderOptions::default())
        .unwrap();
    let written = std::fs::read_to_string(&path).unwrap();
    assert!(
        !written.contains('"'),
        "default save must carry single quotes only"
    );
    assert!(
        written.contains('\''),
        "quote normalization must be visible"
    );
    assert!(written.contains('\n'), "non-minify save must keep newlines");
    assert!(
        written.contains("kr:node"),
        "metadata markers must survive the default save"
    );
}

// Serializes the process-global working-directory switch below; every
// other test in this binary uses absolute paths only.
static CWD_GUARD: Mutex<()> = Mutex::new(());

#[test]
fn renders_do_not_depend_on_the_working_directory() {
    let _lock = CWD_GUARD.lock().unwrap();
    let data = natal_data("John Lennon");
    let drawer = ChartDrawer::new(&data).unwrap();
    let options = SvgRenderOptions::default();
    let home_full = drawer.render_with_options(&options).unwrap().svg;
    let home_wheel = drawer.render_wheel_with_options(&options).unwrap().svg;
    let home_grid = drawer
        .render_aspect_grid_with_options(&options)
        .unwrap()
        .svg;

    let foreign = scratch_dir("foreign-cwd").join("empty");
    std::fs::create_dir_all(&foreign).unwrap();
    // Restores the previous directory on drop so a panicking render
    // cannot leak the foreign cwd into sibling tests.
    struct RestoreCwd(PathBuf);
    impl Drop for RestoreCwd {
        fn drop(&mut self) {
            std::env::set_current_dir(&self.0).unwrap();
        }
    }
    let previous = std::env::current_dir().unwrap();
    // The process-global switch stays exclusive inside this binary
    // through the mutex above.
    std::env::set_current_dir(&foreign).unwrap();
    let _restore = RestoreCwd(previous);
    let away_full = drawer.render_with_options(&options).unwrap().svg;
    let away_wheel = drawer.render_wheel_with_options(&options).unwrap().svg;
    let away_grid = drawer
        .render_aspect_grid_with_options(&options)
        .unwrap()
        .svg;
    assert_eq!(
        away_full, home_full,
        "full render must not read checkout paths"
    );
    assert_eq!(
        away_wheel, home_wheel,
        "wheel render must not read checkout paths"
    );
    assert_eq!(
        away_grid, home_grid,
        "grid render must not read checkout paths"
    );
}
