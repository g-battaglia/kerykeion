//! Exercise the chart drawer operations and their format-specific results.

use super::*;

#[test]
fn external_natal_lines_match_pin_geometry() {
    // Hand-computed from the pin formulas with a straight-up (0°)
    // geometry: edge stop (360, 240), intermediate stop (440, 240),
    // final stop (460, 240).
    let svg = draw_external_natal_lines(ExternalConnector {
        radius: 240.0,
        third: 120.0,
        lane: SINGLE_WHEEL_EXTERNAL_RADIUS,
        true_offset: 0.0,
        adjusted: 0.0,
        color: "#ff0000",
        name: "Test <Sun>",
        position: 123.456,
    })
    .unwrap();
    assert!(svg.contains("kr:node=\"ConnectingLine\""));
    assert!(svg.contains("kr:slug=\"Test &lt;Sun&gt;\""));
    assert!(svg.contains("kr:absoluteposition=\"123.456\""));
    assert_eq!(svg.matches("<line").count(), 2);
    assert!(svg.contains("x1=\"360.0\""), "{svg}");
    assert!(svg.contains("y1=\"240.0\""), "{svg}");
    assert!(svg.contains("x2=\"440.0\""), "{svg}");
    assert!(svg.contains("y2=\"240.0\""), "{svg}");
    assert!(svg.contains("x1=\"440.0\""), "{svg}");
    assert!(svg.contains("x2=\"460.0\""), "{svg}");
    assert!(svg.contains("stroke-opacity:.3;"));
    assert!(svg.contains("stroke-opacity:.5;"));
}

#[test]
fn analysis_injection_needs_slug_identity_tags() {
    // Single-wheel classic tags predate the `ChartPoint` slug/cx
    // contract: with no matchable identity the
    // analysis pass is a no-op there, pinned here so the gap cannot
    // silently change shape.
    let data = synthetic_natal_data();
    let drawer = ChartDrawer::new(&data).unwrap();
    let legacy =
        "<g kr:node=\"ChartPoint\" kr:horoscope=\"Sun\" kr:absoluteposition=\"280.0\"></g>";
    assert_eq!(drawer.inject_analysis_metadata(legacy), legacy);
    // ...while contract tags annotate.
    let tagged = "<g kr:node=\"ChartPoint\" kr:slug=\"Sun\" kr:absoluteposition=\"280.0\"></g>";
    let mut with_analysis = match &data {
        ChartData::Single(single) => single.clone(),
        ChartData::Dual(_) | ChartData::CanonicalSingle(_) | ChartData::CanonicalDual(_) => {
            unreachable!()
        }
    };
    with_analysis.angularities.push(Angularity {
        point: "Sun".to_owned(),
        angle: "Ascendant".to_owned(),
        distance: 0.8991,
    });
    let data = ChartData::Single(with_analysis);
    let drawer = ChartDrawer::new(&data).unwrap();
    assert_eq!(
        drawer.inject_analysis_metadata(tagged),
        "<g kr:node=\"ChartPoint\" kr:slug=\"Sun\" kr:absoluteposition=\"280.0\" kr:angularity=\"Ascendant:0.8991\"></g>"
    );
}

#[test]
fn projected_string_entry_retains_explicit_short_cusp_passthrough() {
    let mut data = synthetic_dual_data(ChartType::Transit);
    let ChartData::Dual(dual) = &mut data else {
        unreachable!()
    };
    dual.first_subject.houses_names_list.pop();
    let svg = "<g kr:node=\"ChartPoint\" kr:absoluteposition=\"280.0\">";
    let drawer = ChartDrawer::new(&data).unwrap();
    // Existing String API keeps its documented adaptation. The live helper
    // propagates the source IndexError from the checked house protocol instead.
    assert_eq!(drawer.inject_projected_house_metadata(svg), svg);
}

#[test]
fn default_filename_natal_plain_and_styled() {
    let data = synthetic_natal_data();
    let drawer = ChartDrawer::new(&data).unwrap();
    assert_eq!(
        drawer.default_filename(""),
        "Test <Name> & Co - Natal Chart"
    );
    assert_eq!(
        drawer.default_filename(" - Modern"),
        "Test <Name> & Co - Natal Chart - Modern"
    );
    assert_eq!(
        drawer.default_filename(" - Aspect Grid Only"),
        "Test <Name> & Co - Natal Chart - Aspect Grid Only"
    );
}

#[test]
fn default_filename_external_natal_alias() {
    let data = synthetic_natal_data();
    let options = ChartDrawerOptions {
        external_view: true,
        ..ChartDrawerOptions::default()
    };
    let drawer = ChartDrawer::with_options(&data, options).unwrap();
    // Only the classic wheel-only and grid-only suffixes alias;
    // the modern wheel ignores external_view, so its files keep the
    // Natal name instead of claiming that layout.
    assert_eq!(
        drawer.default_filename(" - Classic Wheel Only"),
        "Test <Name> & Co - ExternalNatal Chart - Classic Wheel Only"
    );
    assert_eq!(
        drawer.default_filename(" - Aspect Grid Only"),
        "Test <Name> & Co - ExternalNatal Chart - Aspect Grid Only"
    );
    assert_eq!(
        drawer.default_filename(" - Modern Wheel Only"),
        "Test <Name> & Co - Natal Chart - Modern Wheel Only"
    );
    assert_eq!(
        drawer.default_filename(""),
        "Test <Name> & Co - Natal Chart"
    );
}

#[test]
fn default_filename_dual_return_carries_english_label() {
    let mut data = synthetic_dual_data(ChartType::DualReturnChart);
    if let ChartData::Dual(dual) = &mut data {
        dual.first_subject.name = "A".to_owned();
        dual.second_return_type = Some(ReturnType::Solar);
    }
    let drawer = ChartDrawer::new(&data).unwrap();
    assert_eq!(
        drawer.default_filename(" - Modern"),
        "A - DualReturnChart Chart - Solar Return - Modern"
    );
}

#[test]
fn dual_synastry_outer_ring_visible_and_titled() {
    let data = synthetic_dual_data(ChartType::Synastry);
    let drawer = ChartDrawer::with_options(
        &data,
        ChartDrawerOptions {
            style: ChartStyle::Classic,
            ..ChartDrawerOptions::default()
        },
    )
    .unwrap();
    let rendered = drawer.render().unwrap();
    assert!(rendered.svg.contains("fill-opacity: .4;"));
    assert!(rendered.svg.contains("Synastry"));
    assert!(!rendered.svg.contains("Transits"));
    // Synastry auto-sizes past the comparison block: both grids sit
    // on the 250 px floor with these short synthetic names
    // (1290 + 250 + 20), with its own list title carrying both raw
    // subject names.
    assert!(rendered.svg.contains("viewBox='0 -15 1560 580'"));
    assert!(
        rendered.svg.contains(
            "Test &lt;Name&gt; &amp; Co - Second &lt;Name&gt; &amp; Co Synastry aspects:"
        )
    );
    // Synastry side tables: partner-titled headers, both houses grids
    // at their defaults, and still no lunar disc.
    assert!(
        rendered
            .svg
            .contains("Second &lt;Name&gt; &amp; Co (Outer Wheel)</text>")
    );
    assert!(rendered.svg.contains("<g transform='translate(645,0)'>"));
    assert!(rendered.svg.contains("<g transform='translate(910,0)'>"));
    assert!(rendered.svg.contains("<g transform='translate(750,30)'>"));
    assert!(rendered.svg.contains("<g transform='translate(1015,30)'>"));
    assert!(!rendered.svg.contains("$makeSecondaryHousesGrid"));
    assert!(!rendered.svg.contains("moonPhaseCutOffCircle"));
    // House comparison: dual tables at x=1090/1290 with first-word
    // subject labels, the second title blank.
    assert!(rendered.svg.contains(">Test Point</text>"));
    assert!(rendered.svg.contains(">Second Point</text>"));
    assert!(rendered.svg.contains("<g transform='translate(1090,0)'>"));
    assert!(rendered.svg.contains("<g transform='translate(1290,0)'>"));
    assert!(!rendered.svg.contains("$makeHouseComparisonGrid"));
}

#[test]
fn dual_transit_title_carries_date() {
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
    assert!(rendered.svg.contains("Transits for 2000-01-01"));
}

#[test]
fn progression_comparison_labels_and_extents() {
    let data = synthetic_dual_data(ChartType::Progression);
    let drawer = ChartDrawer::with_options(
        &data,
        ChartDrawerOptions {
            style: ChartStyle::Classic,
            ..ChartDrawerOptions::default()
        },
    )
    .unwrap();
    // Label hooks behind the inherited Transit comparison arm.
    assert_eq!(drawer.dual_comparison_point_label(), "Progressed Point");
    assert_eq!(drawer.dual_comparison_cusp_label(), "Progressed Cusp");
    assert_eq!(drawer.dual_outer_wheel_label(), "Progression");
    // Width plumbing: the single grid at x=980. (The 25-char title
    // outbids both comparison labels in the estimator, so Transit and
    // Progression share the 1224 edge exactly like the source.)
    let display = vec!["Sun".to_owned()];
    let columns = ["Progressed Point".to_owned(), "House Position".to_owned()];
    let width = house_comparison_grid_width(
        &columns,
        false,
        true,
        170.0,
        &display,
        "House Position Comparison",
    )
    .unwrap() as f64;
    assert_eq!(
        house_comparison_extents(
            ChartType::Progression,
            true,
            false,
            "A",
            "B",
            &display,
            &Translator::default()
        )
        .unwrap(),
        vec![TRANSIT_HOUSE_COMPARISON_X as f64 + width]
    );
}

#[test]
fn transit_extents_use_longer_comparison_label() {
    // Port of `max(filter(None, [point, cusp]), key=len, default="")`:
    // blanks drop out, the longer label (in characters) wins, the point
    // label holds ties, and a blank pair yields no label. Shipped packs
    // split either way (English point-longer, e.g. Italian cusp-longer).
    assert_eq!(
        comparison_first_column_label(
            "Punto di transito".to_owned(),
            "Cuspide di transito".to_owned()
        ),
        "Cuspide di transito"
    );
    assert_eq!(
        comparison_first_column_label("Transit Point".to_owned(), "Transit Cusp".to_owned()),
        "Transit Point"
    );
    assert_eq!(
        comparison_first_column_label("AA".to_owned(), "BB".to_owned()),
        "AA"
    );
    assert_eq!(
        comparison_first_column_label(String::new(), "Cusp".to_owned()),
        "Cusp"
    );
    assert_eq!(
        comparison_first_column_label("Point".to_owned(), String::new()),
        "Point"
    );
    assert!(comparison_first_column_label(String::new(), String::new()).is_empty());
    // English extents are unchanged: `"Transit Point"` (13 chars) still
    // heads its grid, exactly like the source's `max`.
    let display = vec!["S".to_owned()];
    let english = Translator::default();
    let title = english.translate("house_position_comparison", "House Position Comparison");
    let point_columns = ["Transit Point".to_owned(), "House Position".to_owned()];
    let point_width =
        house_comparison_grid_width(&point_columns, false, true, 170.0, &display, &title).unwrap()
            as f64;
    assert_eq!(
        house_comparison_extents(
            ChartType::Transit,
            true,
            false,
            "A",
            "B",
            &display,
            &english
        )
        .unwrap(),
        vec![TRANSIT_HOUSE_COMPARISON_X as f64 + point_width]
    );
}

#[test]
fn dual_return_renders_return_labels() {
    let data = synthetic_dual_data(ChartType::DualReturnChart);
    let drawer = ChartDrawer::with_options(
        &data,
        ChartDrawerOptions {
            style: ChartStyle::Classic,
            ..ChartDrawerOptions::default()
        },
    )
    .unwrap();
    let rendered = drawer.render().unwrap();
    // Title: neutral return label with the year-month arm (hand-built
    // pair without return metadata), no transit date.
    assert!(
        rendered
            .svg
            .contains("Test &lt;Name&gt; &amp; Co - Return 2000-01")
    );
    assert!(!rendered.svg.contains("Transits for"));
    // Aspect list, outer wheel, comparison and info rows relabelled.
    assert!(rendered.svg.contains("Natal-Return Aspects:"));
    assert!(rendered.svg.contains("Return (Outer Wheel)</text>"));
    assert!(rendered.svg.contains(">Natal Point</text>"));
    assert!(rendered.svg.contains(">Return:</text>"));
    assert!(
        rendered
            .svg
            .contains("Natal Diurnal · Return Diurnal</text>")
    );
    assert!(!rendered.svg.contains(">Transit (Outer Wheel)"));
    assert!(!rendered.svg.contains(">Transit Point"));
    assert!(!rendered.svg.contains(" - Transit aspects"));
    assert!(!rendered.svg.contains("Progression"));
    // Transit-only exclusions do not apply: inner house numbers stay
    // visible and the outer-ring houses stay drawn.
    assert!(rendered.svg.contains("fill-opacity: .4;"));
    assert!(rendered.svg.contains("class='transit-planet-name'"));
    // DualReturnChart side tables: both houses grids at their
    // defaults, no leftover placeholders.
    assert!(rendered.svg.contains("<g transform='translate(750,30)'>"));
    assert!(rendered.svg.contains("<g transform='translate(1015,30)'>"));
    assert!(!rendered.svg.contains("$makeSecondaryHousesGrid"));
    // Dual comparison tables at x=1090/1290 with the fixed
    // Natal/return labels.
    assert!(rendered.svg.contains("<g transform='translate(1090,0)'>"));
    assert!(rendered.svg.contains("<g transform='translate(1290,0)'>"));
    assert!(!rendered.svg.contains("$makeHouseComparisonGrid"));
}

#[test]
fn dual_return_labels_and_extents() {
    let data = synthetic_dual_data(ChartType::DualReturnChart);
    let drawer = ChartDrawer::with_options(
        &data,
        ChartDrawerOptions {
            style: ChartStyle::Classic,
            ..ChartDrawerOptions::default()
        },
    )
    .unwrap();
    // The hand-built pair carries no return kind: neutral labels and
    // the blank base-class comparison labels behind the dual tables.
    assert_eq!(drawer.dual_return_label(), "Return");
    assert_eq!(drawer.dual_outer_wheel_label(), "Return");
    assert_eq!(drawer.dual_comparison_point_label(), "");
    assert_eq!(drawer.dual_comparison_cusp_label(), "");
    assert_eq!(drawer.dual_aspect_list_title(), "Natal-Return Aspects");
    assert_eq!(drawer.dual_aspect_list_max_columns(), 7);
    // Width plumbing: dual tables with the fixed labels verbatim (no
    // first-word truncation), matching the Synastry estimator shape.
    let display = vec!["Sun".to_owned()];
    let first_columns = [
        "Natal Point".to_owned(),
        "Natal".to_owned(),
        "Solar Return".to_owned(),
    ];
    let second_columns = [
        "Solar Return Point".to_owned(),
        "Solar Return".to_owned(),
        "Natal".to_owned(),
    ];
    let first_width = house_comparison_grid_width(
        &first_columns,
        true,
        true,
        250.0,
        &display,
        "House Position Comparison",
    )
    .unwrap() as f64;
    let second_width = house_comparison_grid_width(
        &second_columns,
        true,
        false,
        250.0,
        &display,
        "House Position Comparison",
    )
    .unwrap() as f64;
    assert_eq!(
        house_comparison_extents(
            ChartType::DualReturnChart,
            true,
            false,
            "Natal",
            "Solar Return",
            &display,
            &Translator::default()
        )
        .unwrap(),
        vec![
            HOUSE_COMPARISON_GRID_X_FIRST as f64 + first_width,
            HOUSE_COMPARISON_GRID_X_SECOND as f64 + second_width,
        ]
    );
}

#[test]
fn dual_return_titles_follow_return_kind() {
    // Solar titles carry the year alone, everything else year-month.
    let labels = Translator::default();
    assert_eq!(
        dual_return_chart_title(
            "John Doe",
            "2021-03-20T12:00:00+01:00",
            Some(ReturnType::Solar),
            &labels,
        ),
        "John Doe - Solar Return 2021",
    );
    assert_eq!(
        dual_return_chart_title(
            "John Doe",
            "2021-06-15T08:30:00-04:00",
            Some(ReturnType::Lunar),
            &labels,
        ),
        "John Doe - Lunar Return 2021-06",
    );
    assert_eq!(
        dual_return_chart_title("John Doe", "2021-06-15T08:30:00-04:00", None, &labels),
        "John Doe - Return 2021-06",
    );
}

#[test]
fn single_return_accepted_in_both_styles_with_return_title() {
    for style in [ChartStyle::Classic, ChartStyle::Modern] {
        let data = synthetic_single_return_data(Some(ReturnType::Solar));
        let drawer = ChartDrawer::with_options(
            &data,
            ChartDrawerOptions {
                style,
                ..ChartDrawerOptions::default()
            },
        )
        .unwrap();
        let rendered = drawer.render().unwrap();
        // Solar year-alone title, escaped, plus the return identity rows.
        assert!(
            rendered
                .svg
                .contains("Test &lt;Name&gt; &amp; Co - Solar Return 2000")
        );
        assert!(rendered.svg.contains(">Info:</text>"));
        assert!(rendered.svg.contains("Type: Solar Return</text>"));
        assert!(rendered.svg.contains("Diurnality: Diurnal</text>"));
        assert!(!rendered.svg.contains("$top_left_0"));
        assert!(!rendered.svg.contains("$bottom_left_0"));
    }
    // Neutral kind reads the fall-through label with a year-month stamp.
    let data = synthetic_single_return_data(None);
    let drawer = ChartDrawer::new(&data).unwrap();
    let rendered = drawer.render().unwrap();
    assert!(
        rendered
            .svg
            .contains("Test &lt;Name&gt; &amp; Co - Return 2000-01")
    );
}

#[test]
fn composite_accepted_with_parents_and_titled() {
    for style in [ChartStyle::Classic, ChartStyle::Modern] {
        let data = synthetic_composite_data();
        let drawer = ChartDrawer::with_options(
            &data,
            ChartDrawerOptions {
                style,
                ..ChartDrawerOptions::default()
            },
        )
        .unwrap();
        let rendered = drawer.render().unwrap();
        // EN pack title (not the call-site defaults), escaped.
        assert!(rendered.svg.contains(
            "Composite Chart: Test &lt;Name&gt; &amp; Co and Second &lt;Name&gt; &amp; Co"
        ));
        // Both parents named, midpoint sect blank, no disc.
        assert!(rendered.svg.contains("Test &lt;Name&gt; &amp; Co</text>"));
        assert!(rendered.svg.contains("Second &lt;Name&gt; &amp; Co</text>"));
        assert!(rendered.svg.contains("Composite Chart - Midpoints</text>"));
        assert!(!rendered.svg.contains("$top_left_0"));
        assert!(!rendered.svg.contains("$bottom_left_0"));
        assert!(!rendered.svg.contains("moonPhaseCutOffCircle"));
    }
}

#[test]
fn composite_without_parents_rejected() {
    let single = synthetic_natal_data();
    let mut data = match single {
        ChartData::Single(data) => *data,
        ChartData::Dual(_) | ChartData::CanonicalSingle(_) | ChartData::CanonicalDual(_) => {
            unreachable!()
        }
    };
    data.chart_type = ChartType::Composite;
    assert!(data.composite_info.is_none());
    let wrapped = ChartData::Single(Box::new(data));
    let err = ChartDrawer::new(&wrapped).unwrap_err();
    assert!(
        matches!(err, KerykeionError::UnsupportedCapability { .. }),
        "unexpected error: {err:?}"
    );
}
