//! SVG minification conformance against pure default-optimizer fixtures.
//!
//! The source's successful optimizer path changes decimal rendering geometry,
//! quoting and group structure. Its exception branch remains separately tested
//! against the exact string fallback. Engine-free fixtures exercise decimal
//! rounding, symbols, inheritance, groups, paths, transforms and visible text.

use std::collections::HashMap;
use std::path::PathBuf;

use kerykeion_core::foundation::models::Subject;
use kerykeion_core::rendering::charts::{
    ChartDrawer, ChartDrawerOptions, ChartStyle, NativeSvgResources, SvgRenderOptions,
    apply_svg_post_processing, apply_svg_post_processing_with_notices, fallback_minify_svg,
    parse_chart_points, parse_indicators,
};
use kerykeion_core::subjects::chart_data::{
    ChartData, ChartType, ElementDistribution, QualityDistribution, SingleChartData,
};

fn workspace() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).to_owned()
}

fn natal_data() -> ChartData {
    let text = std::fs::read_to_string(
        workspace().join("validation/references/reference-chartdata/first_subject.json"),
    )
    .unwrap();
    let subject: Subject = serde_json::from_str(&text).unwrap();
    let active_points = subject
        .active_points
        .iter()
        .map(|p| p.as_str().to_owned())
        .collect();
    let totals: HashMap<String, f64> = HashMap::new();
    ChartData::Single(Box::new(SingleChartData {
        chart_type: ChartType::Natal,
        subject,
        aspects: Vec::new(),
        element_distribution: ElementDistribution::from_totals(&totals).unwrap(),
        quality_distribution: QualityDistribution::from_totals(&totals).unwrap(),
        angularities: Vec::new(),
        stelliums: Vec::new(),
        active_points,
        active_aspects: Vec::new(),
        single_return_type: None,
        composite_info: None,
    }))
}

fn render(style: ChartStyle, minify: bool) -> String {
    let data = natal_data();
    let drawer = ChartDrawer::with_options(
        &data,
        ChartDrawerOptions {
            style,
            ..Default::default()
        },
    )
    .unwrap();
    drawer
        .render_with_options(&SvgRenderOptions {
            minify,
            ..Default::default()
        })
        .unwrap()
        .svg
}

fn view_box(svg: &str) -> &str {
    let key = "viewBox=";
    let start = svg.find(key).expect("render must carry a viewBox") + key.len() + 1;
    let end = svg[start..]
        .find(['\'', '"'])
        .expect("viewBox value must terminate");
    &svg[start..start + end]
}

/// The minifier must retain the template's document-level glyph attribution.
fn assert_glyph_notice_preserved(plain: &str, optimized: &str) {
    let notice = plain
        .lines()
        .find(|line| line.starts_with("<!--- This file is part of Kerykeion. Chart glyphs:"))
        .expect("unoptimized chart must contain its glyph attribution");
    assert_eq!(optimized.matches(notice).count(), 1);
    assert!(optimized.find(notice).unwrap() < optimized.find("<svg").unwrap());
}

/// The fallback formula reproduces the source `except` arm verbatim.
#[test]
fn fallback_matches_source_except_arm() {
    // Whitespace runs collapse, `> <` joins, quotes swap, edges strip.
    assert_eq!(
        fallback_minify_svg("<svg  viewBox=\"0 0 1 1\">\n\t<g>  x  </g>\n</svg>"),
        "<svg viewBox='0 0 1 1'><g> x </g></svg>",
    );
    // Invalid XML invokes the source exception branch, rather than claiming
    // that successful native optimization equals whitespace-only fallback.
    let input = "<svg>\n  <g> a  b </svg>";
    assert_eq!(
        apply_svg_post_processing(input, true, false),
        fallback_minify_svg(input),
    );
    let missing_fill = r#"<svg xmlns="http://www.w3.org/2000/svg"><g>
        <rect width="3" height="4" fill="var(--ink)"/><circle r="2"/>
        </g></svg>"#;
    let inlined = missing_fill.replace("var(--ink)", "");
    let mut resources = NativeSvgResources::lazy(std::io::sink());
    let (rendered, warning) =
        apply_svg_post_processing_with_notices(missing_fill, true, true, &mut resources);
    assert_eq!(rendered, fallback_minify_svg(&inlined));
    assert_eq!(
        warning.as_deref(),
        Some("svg_polish failed on SVG minification, falling back to string-based minification: ")
    );
    // Idempotent: a minified document is a fixed point.
    let once = fallback_minify_svg(input);
    assert_eq!(fallback_minify_svg(&once), once);
}

/// A real classic render minifies to a shorter document with original chart
/// markers and the same integer viewBox. Decimal geometry is checked separately.
#[test]
fn classic_render_minify_guarantees() {
    let plain = render(ChartStyle::Classic, false);
    let min = render(ChartStyle::Classic, true);
    assert_glyph_notice_preserved(&plain, &min);
    assert!(plain.contains('\n'), "baseline spans lines");
    assert!(min.len() < plain.len(), "minified output must be shorter");
    assert!(
        min.contains("kr:node="),
        "rendered chart metadata remains present"
    );
    let values = |s: &str| {
        s.split_whitespace()
            .map(|v| v.parse::<f64>().unwrap())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        values(view_box(&min)),
        values(view_box(&plain)),
        "integer viewBox geometry must survive"
    );
}

/// Same guarantees through the modern wheel path.
#[test]
fn modern_render_minify_guarantees() {
    let plain = render(ChartStyle::Modern, false);
    let min = render(ChartStyle::Modern, true);
    assert_glyph_notice_preserved(&plain, &min);
    assert!(min.len() < plain.len(), "minified output must be shorter");
    assert!(
        min.contains("kr:node="),
        "rendered chart metadata remains present"
    );
    let values = |s: &str| {
        s.split_whitespace()
            .map(|v| v.parse::<f64>().unwrap())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        values(view_box(&min)),
        values(view_box(&plain)),
        "integer viewBox geometry must survive"
    );
}

/// Preserve XML metadata while reproducing the source regex parser limitation:
/// reordered attributes and rounded rotate centers make optimized tags invisible
/// to those parsers. This is a documented source discrepancy, not lost metadata.
#[test]
fn minify_preserves_metadata_parse() {
    for style in [ChartStyle::Classic, ChartStyle::Modern] {
        let plain = render(style, false);
        let min = render(style, true);
        let metadata = |svg: &str| {
            let mut reader = quick_xml::Reader::from_str(svg);
            let mut points = Vec::new();
            loop {
                match reader.read_event().unwrap() {
                    quick_xml::events::Event::Start(e) | quick_xml::events::Event::Empty(e) => {
                        let attrs: std::collections::BTreeMap<_, _> = e
                            .attributes()
                            .map(|a| {
                                let a = a.unwrap();
                                (
                                    a.key.as_ref().to_owned(),
                                    a.normalized_value(quick_xml::XmlVersion::Implicit1_0)
                                        .unwrap()
                                        .into_owned(),
                                )
                            })
                            .collect();
                        if attrs
                            .get("kr:node")
                            .is_some_and(|n| matches!(n.as_str(), "ChartPoint" | "Indicator"))
                        {
                            points.push(
                                attrs
                                    .into_iter()
                                    .filter(|(k, _)| k.starts_with("kr:"))
                                    .collect::<std::collections::BTreeMap<_, _>>(),
                            );
                        }
                    }
                    quick_xml::events::Event::Eof => break,
                    _ => {}
                }
            }
            points
        };
        assert_eq!(
            metadata(&plain),
            metadata(&min),
            "XML metadata must remain exact ({style:?})"
        );
        if style == ChartStyle::Modern {
            assert!(!parse_chart_points(&plain).unwrap().is_empty());
        }
        assert!(
            parse_chart_points(&min).unwrap().is_empty(),
            "source regex cannot match optimizer attribute order"
        );
        assert!(
            parse_indicators(&min).unwrap().is_empty(),
            "source regex cannot match optimizer attribute order"
        );
    }
}

use kerykeion_core::rendering::charts as native_svg_minify;

/// XML tokens compare every element, presentation attribute and visible text;
/// namespace declaration spelling and pretty-print indentation are syntax only.
fn xml_tokens(input: &str) -> Vec<String> {
    use quick_xml::{Reader, events::Event};
    use std::collections::BTreeMap;
    let mut reader = Reader::from_str(input);
    let mut out = Vec::new();
    let mut text_depth = Vec::new();
    loop {
        let event = reader.read_event().unwrap();
        let empty = matches!(&event, Event::Empty(_));
        match event {
            Event::Start(e) | Event::Empty(e) => {
                let name = e.name().as_ref().to_owned();
                let attrs: BTreeMap<_, _> = e
                    .attributes()
                    .map(|a| {
                        let a = a.unwrap();
                        (
                            a.key.as_ref().to_owned(),
                            a.normalized_value(quick_xml::XmlVersion::Implicit1_0)
                                .unwrap()
                                .into_owned(),
                        )
                    })
                    .filter(|(key, _)| !key.starts_with("xmlns"))
                    .collect();
                out.push(format!("OPEN {name} {attrs:?}"));
                if empty {
                    out.push(format!("CLOSE {name}"));
                } else {
                    text_depth.push(
                        text_depth.last().copied().unwrap_or(false)
                            || matches!(name.as_str(), "text" | "tspan" | "textPath" | "style"),
                    );
                }
            }
            Event::End(e) => {
                out.push(format!("CLOSE {}", e.name().as_ref()));
                text_depth.pop();
            }
            Event::Text(e) => {
                let text = quick_xml::escape::unescape(&e.xml10_content())
                    .unwrap()
                    .into_owned();
                if text_depth.last().copied().unwrap_or(false) || !text.trim().is_empty() {
                    out.push(format!("TEXT {text:?}"));
                }
            }
            Event::CData(e) => out.push(format!("TEXT {:?}", e.xml10_content())),
            Event::GeneralRef(e) => {
                let reference = format!("&{};", e.xml10_content());
                out.push(format!(
                    "TEXT {:?}",
                    quick_xml::escape::unescape(&reference).unwrap()
                ));
            }
            Event::Eof => break,
            _ => {}
        }
    }
    out
}

/// Each pure producer case has a complete SVG oracle, including all symbols and groups.
#[test]
fn native_optimizer_matches_pure_source_fixtures() {
    let cases: serde_json::Value = serde_json::from_str(include_str!(
        "../../validation/references/reference-svg-minify/cases.json"
    ))
    .unwrap();
    for case in cases.as_array().unwrap() {
        let result = native_svg_minify::optimize_svg(case["input"].as_str().unwrap());
        if case.get("expected_error").is_some() {
            assert!(
                result.is_err(),
                "source failure {} must remain explicit",
                case["name"]
            );
        } else {
            assert_eq!(
                xml_tokens(&result.unwrap()),
                xml_tokens(case["expected"].as_str().unwrap()),
                "native optimizer differs for {}",
                case["name"]
            );
        }
    }
}

/// Unsupported optimizer families do not masquerade as successful approximations.
#[test]
fn native_optimizer_reports_unsupported_operations() {
    assert!(native_svg_minify::optimize_svg("<!DOCTYPE svg><svg/>").is_err());
    assert!(
        native_svg_minify::optimize_svg("<svg><image href='https://example.com/a.png'/></svg>")
            .is_err()
    );
    assert!(
        native_svg_minify::optimize_svg(
            "<svg><g transform='matrix(0 1 -1 0 0 0)'><circle r='1'/></g></svg>"
        )
        .is_err()
    );
}

/// Document comments retain their payload and order around the doctype/root;
/// selected removal never removes the doctype, metadata or visible content.
#[test]
fn document_comments_keep_order_and_selected_controls() {
    use native_svg_minify::{SvgOptimizeOptions, SvgOptionValue, optimize_svg_with_options};

    let input = concat!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>",
        "<!--notice-before-doctype-->",
        "<!DOCTYPE svg>",
        "<!--notice-before-root-->",
        "<svg xmlns='http://www.w3.org/2000/svg'>",
        "<metadata>owned metadata</metadata>",
        "<!--notice-inside--><circle r='1'/></svg>",
        "<!--notice-after-root-->",
    );
    for newlines in [false, true] {
        for strip_prolog in [false, true] {
            for strip_comments in [false, true] {
                let mut options = SvgOptimizeOptions::default();
                for (name, value) in [
                    ("newlines", newlines),
                    ("strip_xml_prolog", strip_prolog),
                    ("strip_comments", strip_comments),
                ] {
                    options.set(name, SvgOptionValue::Boolean(value)).unwrap();
                }
                let optimized = optimize_svg_with_options(input, &options).unwrap();
                assert_eq!(optimized.starts_with("<?xml "), !strip_prolog);
                assert_eq!(xml_tokens(&optimized), xml_tokens(input));
                let root_start = optimized.find("<svg").unwrap();
                let root_end = optimized.find("</svg>").unwrap();
                assert_eq!(optimized[root_start..root_end].contains('\n'), newlines);
                if strip_comments {
                    assert!(!optimized.contains("<!--"));
                    assert!(optimized.find("<!DOCTYPE svg>").unwrap() < root_start);
                } else {
                    let mut previous = None;
                    for token in [
                        "<!--notice-before-doctype-->",
                        "<!DOCTYPE svg>",
                        "<!--notice-before-root-->",
                        "<svg",
                        "<!--notice-inside-->",
                        "</svg>",
                        "<!--notice-after-root-->",
                    ] {
                        assert_eq!(optimized.matches(token).count(), 1, "{token}");
                        let position = optimized.find(token).unwrap();
                        assert!(
                            previous.is_none_or(|previous| previous < position),
                            "{token}"
                        );
                        previous = Some(position);
                    }
                }
            }
        }
    }
}

/// The compact entry keeps the same comment order without adding a prolog.
#[test]
fn compact_optimizer_preserves_document_comments() {
    let input = "<!--before--><svg xmlns='http://www.w3.org/2000/svg'><metadata>kept</metadata></svg><!--after-->";
    let optimized = native_svg_minify::optimize_svg(input).unwrap();
    assert!(optimized.starts_with("<!--before--><svg"));
    assert!(optimized.ends_with("</svg><!--after-->"));
    assert_eq!(xml_tokens(&optimized), xml_tokens(input));
    assert!(!optimized.contains("<?xml"));
}

/// A reference nested inside a moved stop leaves the serialized document.
/// The existing external reference remains dangling, as in the Source result.
#[test]
fn gradient_reference_inside_moved_stop_leaves_the_document() {
    use native_svg_minify::{SvgOptimizeOptions, optimize_svg_with_options};

    let input = "<svg xmlns='http://www.w3.org/2000/svg' xmlns:xlink='http://www.w3.org/1999/xlink'><defs><linearGradient id='a'><stop><linearGradient id='b' xlink:href='#a'/></stop></linearGradient></defs><rect fill='url(#b)'/></svg>";
    let output = optimize_svg_with_options(input, &SvgOptimizeOptions::default()).unwrap();
    assert_eq!(
        xml_tokens(&output),
        xml_tokens("<svg><defs/><rect fill='url(#b)'/></svg>"),
    );
}

/// DOM identity survives moving a target's stops before its descendant reference.
#[test]
fn gradient_stop_moves_keep_the_captured_reference_node() {
    use native_svg_minify::{SvgOptimizeOptions, SvgOptionValue, optimize_svg_with_options};

    let sibling = "<svg xmlns='http://www.w3.org/2000/svg' xmlns:xlink='http://www.w3.org/1999/xlink'><defs><linearGradient id='a'><stop offset='0'/><stop offset='1' stop-color='red'/></linearGradient><linearGradient id='b' xlink:href='#a'/></defs><rect fill='url(#b)'/></svg>";
    let output = optimize_svg_with_options(sibling, &SvgOptimizeOptions::default()).unwrap();
    let tokens = xml_tokens(&output);
    let stops = tokens
        .iter()
        .filter(|token| token.starts_with("OPEN stop "))
        .collect::<Vec<_>>();
    assert_eq!(stops.len(), 2);
    assert!(stops[0].contains("\"offset\": \"0\""));
    assert!(stops[1].contains("\"offset\": \"1\""));
    assert!(!output.contains("id=\"a\""));
    assert!(output.contains("id=\"b\""));
    assert!(!output.contains("xlink:href="));

    // Both IDs survive the definition-admission pass. Moving the first stop
    // changes b's child index, while the actual DOM reference remains b.
    let nested = "<svg xmlns='http://www.w3.org/2000/svg' xmlns:xlink='http://www.w3.org/1999/xlink'><defs><linearGradient id='a'><stop offset='0'/><linearGradient id='b' xlink:href='#a'/><!--retained--></linearGradient></defs><rect fill='url(#b)'/></svg>";
    for strip_comments in [false, true] {
        let mut options = SvgOptimizeOptions::default();
        options
            .set("strip_comments", SvgOptionValue::Boolean(strip_comments))
            .unwrap();
        let output = optimize_svg_with_options(nested, &options).unwrap();
        // The reference is inside the removed target, so both gradient nodes
        // leave the document. The existing dangling reference stays unchanged.
        assert_eq!(
            xml_tokens(&output),
            xml_tokens("<svg><defs/><rect fill='url(#b)'/></svg>"),
        );
        assert!(!output.contains("retained"));
    }
}

/// Captured DOM IDs keep their allocation after a style replaces its children.
#[test]
fn id_shortening_keeps_detached_nodes_out_of_live_paths() {
    use native_svg_minify::{SvgOptimizeOptions, SvgOptionValue, optimize_svg_with_options};

    let mut options = SvgOptimizeOptions::default();
    options
        .set("shorten_ids", SvgOptionValue::Boolean(true))
        .unwrap();

    // Both referenced definitions are still attached in the ordinary control.
    let attached = "<svg xmlns='http://www.w3.org/2000/svg'><style>.s{fill:url(#long)}.t{stroke:url(#later)}</style><rect id='long'/><rect id='later'/><rect id='after'/></svg>";
    let output = optimize_svg_with_options(attached, &options).unwrap();
    assert_eq!(
        xml_tokens(&output),
        xml_tokens(
            "<svg><style>.s{fill:url(#a)}.t{stroke:url(#b)}</style><rect id='a'/><rect id='b'/><rect id='c'/></svg>"
        ),
    );

    // The XML parser and optimizer admit this mixed style content. The first
    // reference rewrite removes later's node from the document, as the Source
    // DOM does. Its captured identity still consumes b and its live CSS
    // reference must still be rewritten; after therefore receives c.
    let detached = "<svg xmlns='http://www.w3.org/2000/svg'><style>.s{fill:url(#long)}.t{stroke:url(#later)}<rect id='later'/></style><rect id='long'/><rect id='after'/></svg>";
    let output = optimize_svg_with_options(detached, &options).unwrap();
    assert_eq!(
        xml_tokens(&output),
        xml_tokens(
            "<svg><style>.s{fill:url(#a)}.t{stroke:url(#b)}</style><rect id='a'/><rect id='c'/></svg>"
        ),
    );
}
