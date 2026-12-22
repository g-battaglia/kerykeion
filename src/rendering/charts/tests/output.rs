//! Check saved chart files and serialized SVG output options.

use super::*;

#[test]
fn svg_text_escaping_matches_source() {
    assert_eq!(escape_svg_text("A&B <C>"), "A&amp;B &lt;C&gt;");
    assert_eq!(
        escape_svg_text("O'Brian \"Jr\""),
        "O&apos;Brian &quot;Jr&quot;"
    );
    assert_eq!(escape_svg_text("a\x01b"), "ab");
    // `var(` is defused so the CSS inliner cannot match it.
    assert_eq!(escape_svg_text("var(--x)"), "var&#40;--x)");
}

#[test]
fn output_variants_share_the_translated_title_in_every_language() {
    // Output-variant translation review: every string-render entry
    // point builds from the same `_create_template_dictionary()` (the
    // pinned `reference-output-variant-i18n` methods record zero
    // `_translate` calls of their own), so the full chart, the
    // classic wheel-only document, the standalone modern wheel and
    // the aspect-grid-only document must carry the identical
    // translated `<title>` fragment in every chart language, on both
    // single and dual wheels.
    fn title_of(svg: &str) -> &str {
        // The post-processing step normalizes the template's double
        // quotes to single quotes, so accept either spelling.
        let marker = ["kerykeion-chart-title\">", "kerykeion-chart-title'>"]
            .into_iter()
            .find_map(|m| svg.find(m).map(|pos| pos + m.len()));
        let start = marker.expect("title slot substituted");
        let end = svg[start..].find("</title>").expect("title closed") + start;
        &svg[start..end]
    }
    let mut english_title = String::new();
    for language in crate::configuration::translations::ALL_LANGUAGES {
        for chart_type in [ChartType::Natal, ChartType::Transit] {
            let data = if chart_type == ChartType::Natal {
                synthetic_natal_data()
            } else {
                synthetic_dual_data(ChartType::Transit)
            };
            let full = ChartDrawer::with_options(
                &data,
                ChartDrawerOptions {
                    chart_language: language,
                    ..ChartDrawerOptions::default()
                },
            )
            .unwrap()
            .render()
            .unwrap();
            let classic_wheel_only = ChartDrawer::with_options(
                &data,
                ChartDrawerOptions {
                    style: ChartStyle::Classic,
                    chart_language: language,
                    ..ChartDrawerOptions::default()
                },
            )
            .unwrap()
            .render_wheel()
            .unwrap();
            let drawer = ChartDrawer::with_options(
                &data,
                ChartDrawerOptions {
                    chart_language: language,
                    ..ChartDrawerOptions::default()
                },
            )
            .unwrap();
            let modern = drawer.render_modern_wheel().unwrap();
            let grid_only = drawer.render_aspect_grid().unwrap();
            let expected = title_of(&full.svg);
            assert!(!expected.is_empty(), "{language:?} {chart_type:?} title");
            for (name, doc) in [
                ("wheel-only", &classic_wheel_only.svg),
                ("modern", &modern.svg),
                ("grid-only", &grid_only.svg),
            ] {
                assert!(
                    doc.contains(expected),
                    "{language:?} {chart_type:?} {name} shares the full-chart title",
                );
                assert!(
                    !doc.contains("$stringTitle") && !doc.contains("$stringDescription"),
                    "{language:?} {chart_type:?} {name} substitutes every title slot",
                );
            }
            if language == ChartLanguage::En && chart_type == ChartType::Natal {
                english_title = expected.to_owned();
            }
        }
    }
    // Non-degeneracy: at least one pack actually translates the title,
    // so the loop above cannot pass on English-only rendering.
    assert!(english_title.contains("Birth Chart"));
    let italian = ChartDrawer::with_options(
        &synthetic_natal_data(),
        ChartDrawerOptions {
            chart_language: ChartLanguage::It,
            ..ChartDrawerOptions::default()
        },
    )
    .unwrap()
    .render()
    .unwrap();
    assert!(title_of(&italian.svg).contains("Tema Natale"));
    assert_ne!(title_of(&italian.svg), english_title);
}

#[test]
fn metadata_passes_wire_through_dual_renders() {
    // Dual `ChartPoint` tags carry the slug/horoscope/cx contract, so
    // the render tail rebases and annotates them in every document the
    // source tail covers (full chart, wheel-only); the aspect-grid-only
    // document carries no points. The source tail
    // (`_inject_projected_house_metadata` /
    // `_inject_analysis_metadata`) runs unconditionally after the
    // style branch, and its tag regex matches modern `ChartPoint`
    // tags too — so modern dual renders carry the same annotations
    // once their tags are source-shaped (the earlier absence pinned
    // the simplified emitter's `kr:horoscope`-as-slug misuse, which
    // could never match the per-ring lookup keys).
    let data = synthetic_dual_data(ChartType::Transit);
    let drawer = ChartDrawer::with_options(
        &data,
        ChartDrawerOptions {
            style: ChartStyle::Classic,
            ..ChartDrawerOptions::default()
        },
    )
    .unwrap();
    let rendered = drawer.render().unwrap();
    assert!(rendered.svg.contains("kr:projectedhouse="));
    let rebase_hit = (rendered.svg.contains("kr:cx=\"") || rendered.svg.contains("kr:cx='"))
        && !rendered.svg.contains("$");
    assert!(rebase_hit);
    let wheel = drawer.render_wheel().unwrap();
    assert!(wheel.svg.contains("kr:projectedhouse="));
    let grid = drawer.render_aspect_grid().unwrap();
    assert!(!grid.svg.contains("kr:projectedhouse="));
    assert!(!grid.svg.contains("kr:angularity="));
    let modern_data = synthetic_dual_data(ChartType::Transit);
    let modern = ChartDrawer::with_options(
        &modern_data,
        ChartDrawerOptions {
            style: ChartStyle::Modern,
            ..ChartDrawerOptions::default()
        },
    )
    .unwrap();
    let modern_rendered = modern.render().unwrap();
    assert!(!modern_rendered.svg.contains("$"));
    assert!(modern_rendered.svg.contains("kr:projectedhouse="));
    assert!(!modern_rendered.svg.contains("kr:angularity="));
}

#[test]
fn metadata_float_rejects_second_sign_like_python_float() {
    // Pin-probed at `f7608a1`: `float()` accepts one leading sign and
    // rejects two (`"--1"`, `"++1"`, `"+-1"`, `"-+1"` all raise
    // `ValueError`). Unreachable through the renderers (`svg_num`
    // decimals), pinned here so the grammar cannot silently fold them.
    for bad in ["--1", "++1", "+-1", "-+1", "-", "+", ""] {
        assert_eq!(parse_metadata_float(bad), None, "input: {bad:?}");
    }
    assert_eq!(parse_metadata_float("-1"), Some(-1.0));
    assert_eq!(parse_metadata_float("+1.5"), Some(1.5));
    assert_eq!(parse_metadata_float("-.5"), Some(-0.5));
    assert_eq!(parse_metadata_float("1_0"), Some(10.0));
}

#[test]
fn sanitize_output_basename_edges() {
    assert_eq!(sanitize_output_basename("John Lennon"), "John Lennon");
    assert_eq!(sanitize_output_basename("a/b\\c"), "a_b_c");
    assert_eq!(sanitize_output_basename("../.."), "___");
    assert_eq!(sanitize_output_basename(""), "_");
}
