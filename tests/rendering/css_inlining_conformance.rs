//! CSS byte/diagnostic preservation in a separate binary with its own logger.
//! Owned synthetic strings; no astronomical results or reference environment.
use kerykeion_core::foundation::utilities::inline_css_variables_in_svg;
use std::cell::RefCell;

thread_local! {
    static WARNINGS: RefCell<Vec<(log::Level, String, String)>> = const { RefCell::new(Vec::new()) };
}
struct Capture;
impl log::Log for Capture {
    fn enabled(&self, metadata: &log::Metadata<'_>) -> bool {
        metadata.level() <= log::Level::Warn
    }
    fn log(&self, record: &log::Record<'_>) {
        if self.enabled(record.metadata()) {
            WARNINGS.with(|warnings| {
                warnings.borrow_mut().push((
                    record.level(),
                    record.target().into(),
                    record.args().to_string(),
                ))
            });
        }
    }
    fn flush(&self) {}
}
static CAPTURE: Capture = Capture;

#[test]
fn css_conversion_preserves_unicode_fallback_errors_and_warning_contract() {
    // This integration binary owns its logger; never replace a workspace library's
    // logger or mix capture state from concurrently executing threads.
    log::set_logger(&CAPTURE).unwrap();
    log::set_max_level(log::LevelFilter::Warn);
    let cases = [
        ("<svg>日本 — é</svg>", "<svg>日本 — é</svg>", false),
        (
            "<svg><style>:root { --ink: 日本; }</style>var(--ink) — é</svg>",
            "<svg>日本 — é</svg>",
            false,
        ),
        (
            "<style>--ink: red; --ink: green;</style>var(--ink)",
            "green",
            false,
        ),
        ("<style>--ink: red</style>var(--ink)", "", false),
        ("<style>--: red;</style>var(--)", "var(--)", false),
        (
            "<style>--ink: red;</style>var(--absent, blue)",
            "blue",
            false,
        ),
        (
            "<style>--ink: red;</style>var(--absent, var(--ink))",
            "red",
            false,
        ),
        (
            "<style>--ink: red;</style>var(--absent, rgba(1,2,3,0.4))",
            "rgba(1,2,3,0.4)",
            false,
        ),
        (
            "<style>--ink: red;</style>var(--absent, var(--absent, red))",
            "red",
            false,
        ),
        (
            "var(--absent, var(--absent, var(--absent, red)))",
            "red",
            false,
        ),
        ("<style>--ink: red;</style>var(bad)", "var(bad)", false),
        ("<style>--ink: red;</style>var(--ink", "var(--ink", false),
        ("<style>--ink: red;</style>var(", "var(", false),
        (
            "<style>--ink: red;</style>var(--ink)var(--ink)",
            "redred",
            false,
        ),
        (
            "<style>--ink: var(--ink);</style>var(--ink)",
            "var(--ink)",
            false,
        ),
        (
            "<style>--ink: var(--alt); --alt: blue;</style>var(--ink)",
            "blue",
            false,
        ),
        ("<style>--ink: red;", "<style>--ink: red;", false),
        (
            "<style --ink: red;</style>",
            "<style --ink: red;</style>",
            false,
        ),
        (
            "<style class='日本'>--ink: red;</style>var(\u{2003}--ink\u{2003})",
            "red",
            false,
        ),
    ];
    for (input, expected, warning) in cases {
        check(input, expected, warning);
    }
    // Ten passes, not recursive expansion or a shortened fixpoint heuristic.
    let declarations: String = (0..11)
        .map(|i| format!("--v{i}: var(--v{});", i + 1))
        .collect();
    let chain = format!("<style>{declarations}--v11: red;</style>var(--v0)");
    check(&chain, "var(--v10)", true);
}

fn check(input: &str, expected: &str, warning: bool) {
    WARNINGS.with(|warnings| warnings.borrow_mut().clear());
    assert_eq!(
        inline_css_variables_in_svg(input),
        expected,
        "input: {input}"
    );
    WARNINGS.with(|warnings| {
        let warnings = warnings.borrow();
        assert_eq!(warnings.len(), usize::from(warning), "input: {input}");
        if warning {
            assert_eq!(warnings[0], (log::Level::Warn, "kerykeion.utilities".into(),
                "inline_css_variables_in_svg reached the substitution pass limit (10); returning the partially inlined SVG (possible circular CSS variable references).".into()));
        }
    });
}
