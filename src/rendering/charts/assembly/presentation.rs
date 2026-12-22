//! Shared presentation defaults for single- and dual-wheel template assembly.
//!
//! Geometry, offsets, information rows and fragment generation remain in their
//! respective assembly paths. This owner supplies only common canvas metadata
//! and the palette, in default, configured-ID, subject-name, aspect order.

use super::super::{
    CHART_TEXT_FONT_FAMILY, ChartDrawer, HashMap, default_celestial_points_settings, dual_viewbox,
};

impl ChartDrawer<'_> {
    /// Insert canvas metadata after the caller has resolved its own dimensions.
    ///
    /// Width and height use SVG pixels. The integer height is the caller's
    /// existing truncation; the viewBox still receives the untruncated height.
    pub(super) fn insert_template_canvas_fields(
        &self,
        values: &mut HashMap<String, String>,
        width: i64,
        height_int: i64,
        height: f64,
    ) {
        values.insert("color_style_tag".to_owned(), self.color_style_tag());
        values.insert("chart_width".to_owned(), width.to_string());
        values.insert("chart_height".to_owned(), height_int.to_string());
        values.insert("viewbox".to_owned(), dual_viewbox(width, height));
    }

    /// Insert common paper, zodiac, point and aspect inks, then the font.
    ///
    /// Numeric point IDs are seeded black before configured settings override
    /// them. Subject-name keys follow, with the second subject winning a shared
    /// name on dual wheels. No layout, grid or Modern fragment is prepared here.
    pub(super) fn insert_template_palette(&self, values: &mut HashMap<String, String>) {
        values.insert(
            "background_color".to_owned(),
            if self.options.transparent_background {
                "transparent".to_owned()
            } else {
                self.chart_color("paper_1")
            },
        );
        values.insert("paper_color_0".to_owned(), self.chart_color("paper_0"));
        for i in 0..12 {
            values.insert(
                format!("zodiac_color_{i}"),
                self.chart_color(&format!("zodiac_icon_{i}")),
            );
        }
        let (colors, secondary_colors) = if self.data.is_dual() {
            let dual = self.dual_data();
            let (first, _) = self.dual_point_colors(dual.first_subject);
            let (second, _) = self.dual_point_colors(dual.second_subject);
            (first, Some(second))
        } else {
            let (colors, _) = self.point_colors();
            (colors, None)
        };
        for i in 0..62 {
            values.insert(format!("planets_color_{i}"), "#000000".to_owned());
        }
        for setting in default_celestial_points_settings() {
            values.insert(
                format!("planets_color_{}", setting.id),
                "#000000".to_owned(),
            );
        }
        for setting in &self.planets_settings {
            values.insert(
                format!("planets_color_{}", setting.id),
                setting.color.clone(),
            );
        }
        for (name, ink) in colors
            .iter()
            .chain(secondary_colors.iter().flat_map(|colors| colors.iter()))
        {
            values.insert(format!("planets_color_{name}"), ink.clone());
        }
        let (aspect_colors, _) = self.aspect_colors();
        for (degree, ink) in &aspect_colors {
            values.insert(format!("orb_color_{degree}"), ink.clone());
        }
        values.insert(
            "chart_font_family".to_owned(),
            CHART_TEXT_FONT_FAMILY.to_owned(),
        );
    }
}
