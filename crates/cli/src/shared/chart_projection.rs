//! Tests for the resolved chart-option projection.

use super::*;
use crate::render_options::raw_settings::RawJson;

#[test]
fn native_drawer_projection_keeps_false_zero_empty_and_last_settings() {
    let model = ResolvedRender {
        include_aspects: Some(false),
        theme: Some(ChartThemeName::Dark),
        custom_title: Some(String::new()),
        padding: Some(0),
        auto_size: Some(false),
        degree_indicators: Some(false),
        house_position_comparison: Some(false),
        settings: Some(ChartSettingsOverlay {
            path: "unused-native-entry".into(),
            sections: vec![(
                "colors_settings".into(),
                RawJson::Object(vec![("paper_0".into(), RawJson::String("#abcdef".into()))]),
            )],
        }),
        ..ResolvedRender::default()
    };
    let options = model.drawer_options().unwrap();
    assert_eq!(options.theme, Some(ChartThemeName::Dark));
    assert_eq!(options.custom_title.as_deref(), Some(""));
    assert_eq!(options.padding, 0);
    assert!(!options.auto_size);
    assert!(!options.show_degree_indicators);
    assert!(!options.show_house_position_comparison);
    assert_eq!(options.colors_settings["paper_0"], "#abcdef");
    assert_eq!(
        options.chart_language,
        ChartDrawerOptions::default().chart_language
    );
}
