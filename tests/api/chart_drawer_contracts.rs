use std::{cell::RefCell, collections::HashMap};

use kerykeion_core::analysis::relationship::{RelationshipScore, RelationshipScoreDescription};
use kerykeion_core::configuration::translations::ChartLanguage;
use kerykeion_core::foundation::enums::ZodiacType;
use kerykeion_core::foundation::systems::SiderealMode;
use kerykeion_core::rendering::aspect_grids::AspectListError;
use kerykeion_core::rendering::chart_assets::ChartTemplateName;
use kerykeion_core::rendering::charts::{
    self, ChartDrawerOptions, ChartSection, ChartStyle, GlyphSize, RenderedChart, RendererError,
    SvgRenderOptions, SvgVariant, TemplateRenderer, TemplateValue, apply_svg_post_processing,
    renderer_section_fields,
};
use kerykeion_core::subjects::chart_data::ChartData;
use kerykeion_core::{ChartDataFactory, ChartDrawer};

use super::subjects;

fn fixture_charts() -> [ChartData; 2] {
    let (first, second) = subjects();
    let factory = ChartDataFactory::new();
    [
        factory.natal(&first).unwrap(),
        factory.transit(&first, &second).unwrap(),
    ]
}

#[derive(Clone, Copy)]
enum Document {
    Full,
    Wheel,
    ModernWheel,
    Grid,
}

impl Document {
    fn render(
        self,
        drawer: &ChartDrawer<'_>,
        options: &SvgRenderOptions,
        callback: &mut impl FnMut(&str, bool, bool) -> Result<String, AspectListError>,
    ) -> Result<RenderedChart, AspectListError> {
        match self {
            Self::Full => drawer.render_with_postprocessor(options, callback),
            Self::Wheel => drawer.render_wheel_with_postprocessor(options, callback),
            Self::ModernWheel => drawer.render_modern_wheel_with_postprocessor(options, callback),
            Self::Grid => drawer.render_aspect_grid_with_postprocessor(options, callback),
        }
    }

    fn standard(
        self,
        drawer: &charts::ChartDrawer<'_>,
        options: &SvgRenderOptions,
    ) -> RenderedChart {
        match self {
            Self::Full => drawer.render_with_options(options),
            Self::Wheel => drawer.render_wheel_with_options(options),
            Self::ModernWheel => drawer.render_modern_wheel_with_options(options),
            Self::Grid => drawer.render_aspect_grid_with_options(options),
        }
        .unwrap()
    }
}

#[test]
fn chart_documents_preserve_default_geometry_and_postprocessor_contracts() {
    for data in fixture_charts() {
        let drawer: ChartDrawer<'_> = charts::ChartDrawer::new(&data).unwrap();
        for style in [ChartStyle::Classic, ChartStyle::Modern] {
            let options = SvgRenderOptions {
                style: Some(style),
                custom_title: Some("A & B".into()),
                remove_css_variables: true,
                ..Default::default()
            };
            let explicit_defaults = SvgRenderOptions {
                show_zodiac_background_ring: Some(true),
                glyph_size: Some(GlyphSize::Medium),
                ..options.clone()
            };
            for document in [
                Document::Full,
                Document::Wheel,
                Document::ModernWheel,
                Document::Grid,
            ] {
                let expected = document.standard(&drawer, &options);
                assert_eq!(document.standard(&drawer, &explicit_defaults), expected);
                let mut calls = 0;
                let actual = document
                    .render(&drawer, &options, &mut |svg, minify, css| {
                        calls += 1;
                        assert!(svg.contains("<svg"));
                        assert_eq!((minify, css), (false, true));
                        assert_eq!(apply_svg_post_processing(svg, minify, css), expected.svg);
                        assert_eq!(
                            svg.contains("A &amp; B"),
                            matches!(document, Document::Full)
                        );
                        Ok("caller result <&>".into())
                    })
                    .unwrap();
                assert_eq!(calls, 1);
                assert_eq!(actual.svg, "caller result <&>");
                assert_eq!(actual.template, expected.template);
                assert_eq!(actual.style, expected.style);
                let refused = document.render(&drawer, &options, &mut |_, _, _| {
                    Err(AspectListError::Value("original postprocessor refusal"))
                });
                assert_eq!(
                    refused,
                    Err(AspectListError::Value("original postprocessor refusal"))
                );
            }
        }
        let standard = drawer
            .render_modern_wheel_with_options(&SvgRenderOptions::default())
            .unwrap();
        let overridden = drawer
            .render_modern_wheel_with_options(&SvgRenderOptions {
                style: Some(ChartStyle::Classic),
                show_zodiac_background_ring: Some(false),
                glyph_size: Some(GlyphSize::Small),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(overridden.style, ChartStyle::Modern);
        assert!(!standard.svg.contains("kr:glyphsize"));
        assert!(overridden.svg.contains("kr:glyphsize='small'"));
        assert_ne!(standard.svg, overridden.svg);
        assert_eq!(drawer.render_modern_wheel().unwrap(), standard);
    }
}

#[test]
fn save_postprocessors_write_once_after_success_and_leave_files_on_failure() {
    let [data, _] = fixture_charts();
    let drawer = ChartDrawer::new(&data).unwrap();
    let folder =
        std::env::temp_dir().join(format!("kerykeion-svg-callback-{}", std::process::id()));
    std::fs::create_dir(&folder).unwrap();
    let options = SvgRenderOptions {
        minify: true,
        ..Default::default()
    };
    for (variant, filename) in [
        (SvgVariant::Full, "full"),
        (SvgVariant::Wheel, "wheel"),
        (SvgVariant::AspectGrid, "grid"),
    ] {
        let save =
            |callback: &mut dyn FnMut(&str, bool, bool) -> Result<String, AspectListError>| {
                // Reborrow as a sized callback while retaining its original state.
                let mut callback = |svg: &str, minify, css| callback(svg, minify, css);
                match variant {
                    SvgVariant::Full => drawer.save_svg_with_postprocessor(
                        Some(&folder),
                        Some(filename),
                        &options,
                        &mut callback,
                    ),
                    SvgVariant::Wheel => drawer.save_wheel_svg_with_postprocessor(
                        Some(&folder),
                        Some(filename),
                        &options,
                        &mut callback,
                    ),
                    SvgVariant::AspectGrid => drawer.save_aspect_grid_svg_with_postprocessor(
                        Some(&folder),
                        Some(filename),
                        &options,
                        &mut callback,
                    ),
                }
            };
        let expected = folder.join(format!("{filename}.svg"));
        assert!(!expected.exists());
        let mut calls = 0;
        let path = save(&mut |svg, minify, css| {
            calls += 1;
            assert!(svg.contains("<svg"));
            assert!(!expected.exists());
            assert_eq!((minify, css), (true, false));
            Ok("<svg>é &amp; final</svg>".into())
        })
        .unwrap();
        assert_eq!(calls, 1);
        assert_eq!(path, expected);
        let contents = std::fs::read(&path).unwrap();
        assert_eq!(contents, "<svg>é &amp; final</svg>".as_bytes());
        let failure = save(&mut |_, _, _| Err(AspectListError::Value("no output")));
        assert!(failure.unwrap_err().to_string().contains("no output"));
        assert_eq!(std::fs::read(path).unwrap(), contents);
    }
    let written = charts::write_svg_file("<svg/>", Some(&folder), "raw").unwrap();
    assert_eq!(written, folder.join("raw.svg"));
    assert_eq!(std::fs::read(written).unwrap(), b"<svg/>");
    assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 4);
    std::fs::remove_dir_all(folder).unwrap();
}

struct Renderer<'a> {
    calls: &'a RefCell<Vec<&'static str>>,
    validation_error: Option<&'static str>,
}

impl TemplateRenderer for Renderer<'_> {
    type Error = &'static str;

    fn render(
        &mut self,
        fields: &mut HashMap<String, TemplateValue>,
        prepared_sections: &HashMap<String, String>,
    ) -> Result<(), Self::Error> {
        self.calls.borrow_mut().push("render");
        fields.extend(
            prepared_sections
                .iter()
                .map(|(key, value)| (key.clone(), TemplateValue::Text(value.clone()))),
        );
        fields.insert(
            "stringTitle".into(),
            TemplateValue::Text("Renderer <&>".into()),
        );
        Ok(())
    }

    fn validate_chart_template(
        &mut self,
        fields: &mut HashMap<String, TemplateValue>,
    ) -> Result<(), Self::Error> {
        self.calls.borrow_mut().push("validate");
        assert!(
            matches!(fields.get("stringTitle"), Some(TemplateValue::Text(text)) if text == "Renderer &lt;&amp;&gt;")
        );
        self.validation_error.map_or(Ok(()), Err)
    }
}

#[test]
fn extension_validation_precedes_composition_and_postprocessing() {
    for data in fixture_charts() {
        let drawer = ChartDrawer::new(&data).unwrap();
        let calls = RefCell::new(Vec::new());
        let mut renderer = Renderer {
            calls: &calls,
            validation_error: None,
        };
        let root =
            ChartDrawer::render_with_renderer(&drawer, &SvgRenderOptions::default(), &mut renderer)
                .unwrap();
        assert_eq!(root.template, ChartTemplateName::Chart);
        assert!(root.svg.contains("Renderer &lt;&amp;&gt;"));
        assert_eq!(calls.take(), ["render", "validate"]);
        for variant in [SvgVariant::Full, SvgVariant::Wheel, SvgVariant::AspectGrid] {
            let plain = SvgRenderOptions {
                remove_css_variables: true,
                ..Default::default()
            };
            let explicit = SvgRenderOptions {
                glyph_size: Some(GlyphSize::Medium),
                show_zodiac_background_ring: Some(true),
                ..plain.clone()
            };
            let mut render = |options| {
                drawer.render_variant_with_renderer_and_postprocessor(
                    variant,
                    options,
                    &mut renderer,
                    &mut |svg, minify, css| {
                        calls.borrow_mut().push("postprocess");
                        assert_eq!((minify, css), (false, true));
                        assert!(svg.contains("<svg"));
                        Ok(svg.to_owned())
                    },
                )
            };
            assert_eq!(render(&plain).unwrap(), render(&explicit).unwrap());
            assert_eq!(
                calls.take(),
                [
                    "render",
                    "validate",
                    "postprocess",
                    "render",
                    "validate",
                    "postprocess"
                ]
            );
        }
        renderer.validation_error = Some("template declaration rejected");
        let refused = drawer.render_with_renderer_and_postprocessor(
            &SvgRenderOptions::default(),
            &mut renderer,
            &mut |_, _, _| panic!("failed validation reached postprocessing"),
        );
        assert!(matches!(
            refused,
            Err(RendererError::Callback("template declaration rejected"))
        ));
        assert_eq!(calls.take(), ["render", "validate"]);
    }
}

#[test]
fn renderer_fields_keep_original_subjects_and_localized_labels() {
    let [natal, transit] = fixture_charts();
    let ChartData::Single(single) = &natal else {
        panic!("expected dated natal chart")
    };
    let ChartData::Dual(dual) = &transit else {
        panic!("expected dated transit chart")
    };
    let singles = ChartDrawer::new(&natal).unwrap();
    assert!(std::ptr::eq(
        singles.first_subject_fields().dated().unwrap(),
        &single.subject
    ));
    assert!(singles.second_subject_fields().is_none());
    assert_eq!(singles.initial_width(false), 870);
    assert_eq!(singles.comparison_point_label(), "");
    assert_eq!(singles.comparison_cusp_label(), "");
    assert_eq!(singles.chart_language_code(), "EN");

    let duals = ChartDrawer::with_options(
        &transit,
        ChartDrawerOptions {
            chart_language: ChartLanguage::It,
            language_pack: Some(
                serde_json::json!({"transit_point": "Punto & B", "transit_cusp": "Cuspide <B>"}),
            ),
            ..Default::default()
        },
    )
    .unwrap();
    assert!(std::ptr::eq(
        duals.first_subject_fields().dated().unwrap(),
        &dual.first_subject
    ));
    assert!(std::ptr::eq(
        duals.second_subject_fields().unwrap().dated().unwrap(),
        &dual.second_subject
    ));
    assert_eq!(duals.initial_width(true), 1250);
    assert_eq!(duals.chart_language_code(), "IT");
    assert_eq!(duals.translator().language(), ChartLanguage::It);
    assert_eq!(
        duals.translator().translate("transit_point", ""),
        "Punto & B"
    );
    assert_eq!(duals.comparison_point_label(), "Punto & B");
    assert_eq!(duals.comparison_cusp_label(), "Cuspide <B>");
}

#[test]
fn staged_rows_and_fragments_keep_plain_content_and_original_errors() {
    let (mut first, second) = subjects();
    first.metadata.city = "Rome <&>".into();
    first.zodiac_type = ZodiacType::Sidereal;
    first.sidereal_mode = Some(SiderealMode::Lahiri);
    first.ayanamsa_value = Some(23.5);
    let factory = ChartDataFactory::new();
    let natal = factory.natal(&first).unwrap();
    let lookup = |_, _: kerykeion_core::rendering::info_rows::SiderealNameRowPrefix<'_>| {
        Err(AspectListError::Value("native name unavailable"))
    };
    let unavailable = ChartDrawer::new(&natal)
        .unwrap()
        .with_sidereal_name_lookup(&lookup);
    let mut fields = HashMap::from([
        ("top_left_0".into(), "original".into()),
        ("untouched".into(), "datum".into()),
    ]);
    let before = fields.clone();
    assert_eq!(
        unavailable.set_renderer_info_rows(&mut fields),
        Err(AspectListError::Value("native name unavailable"))
    );
    assert_eq!(fields, before);
    let drawer = ChartDrawer::with_options(
        &natal,
        ChartDrawerOptions {
            show_ayanamsa_value: true,
            show_relationship_score: true,
            ..Default::default()
        },
    )
    .unwrap();
    drawer.set_renderer_info_rows(&mut fields).unwrap();
    assert_eq!(fields.len(), 13);
    assert_eq!(fields["untouched"], "datum");
    assert!(fields["top_left_1"].starts_with("Rome <&>, "));
    assert!(fields.values().any(|row| row.contains("23°30")));
    assert_eq!(
        drawer.relationship_score_rows().unwrap(),
        (String::new(), String::new())
    );
    assert!(
        drawer
            .template_component("modern", None)
            .unwrap()
            .contains("<g")
    );
    assert!(
        drawer
            .template_component("grid", None)
            .unwrap()
            .contains("<")
    );
    assert!(
        drawer
            .template_component("analysis", None)
            .unwrap_err()
            .to_string()
            .contains("requires SVG text")
    );
    assert!(
        drawer
            .template_component("unknown", None)
            .unwrap_err()
            .to_string()
            .contains("unknown private template component")
    );

    let (first, _) = subjects();
    let mut data = factory.transit(&first, &second).unwrap();
    let ChartData::Dual(chart) = &mut data else {
        panic!("expected dated dual chart")
    };
    chart.relationship_score = Some(RelationshipScore {
        score_value: 12,
        score_description: RelationshipScoreDescription::Important,
        is_destiny_sign: false,
        aspects: vec![],
        score_breakdown: vec![],
        subjects: vec![],
        v2: None,
    });
    assert_eq!(
        ChartDrawer::new(&data)
            .unwrap()
            .relationship_score_rows()
            .unwrap(),
        (String::new(), String::new())
    );
    let drawer = ChartDrawer::with_options(
        &data,
        ChartDrawerOptions {
            show_relationship_score: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(
        drawer.relationship_score_rows().unwrap(),
        ("Relationship Score: 12".into(), "Important".into())
    );
}

#[test]
fn renderer_section_selection_keeps_empty_and_raw_fields() {
    let input = HashMap::from([
        ("first_circle".into(), String::new()),
        ("transitRing".into(), "<circle/>".into()),
        ("makeAspects".into(), "<path/>".into()),
        ("makeAspectGrid".into(), String::new()),
        ("makeZodiac".into(), "keep elsewhere".into()),
    ]);
    assert_eq!(
        renderer_section_fields(&input, ChartSection::Circles),
        HashMap::from([
            ("first_circle".into(), String::new()),
            ("transitRing".into(), "<circle/>".into()),
        ])
    );
    assert_eq!(
        renderer_section_fields(&input, ChartSection::Aspects),
        HashMap::from([("makeAspectGrid".into(), String::new())])
    );
    assert_eq!(
        renderer_section_fields(&input, ChartSection::Wheel),
        HashMap::from([
            ("makeAspects".into(), "<path/>".into()),
            ("makeZodiac".into(), "keep elsewhere".into()),
        ])
    );
    assert_eq!(input.len(), 5);
}
