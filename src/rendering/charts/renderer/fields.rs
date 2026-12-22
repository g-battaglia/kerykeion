//! Field stages around the caller's renderer callback.
//!
//! Built-in assembly retains its own escape/pack policy. These stages operate
//! only on the custom-renderer dictionary. Packing and escaping complete the
//! template model before the output variant replaces its selected fields.

use super::super as charts;
use super::{ChartSection, SvgVariant, TemplateValue};
use crate::rendering::aspect_grids::AspectListError;
use charts::{ChartDrawer, ChartStyle, HashMap, escape_svg_text};

/// Classify section membership for selection and callback-dictionary seeding.
///
/// The numbered information rows belong to the renderer. The vertical
/// translation belongs to layout and is computed only after the callback.
pub(super) fn belongs_to_section(key: &str, section: ChartSection) -> bool {
    match section {
        ChartSection::Circles => matches!(
            key,
            "background_circle"
                | "first_circle"
                | "second_circle"
                | "third_circle"
                | "transitRing"
                | "degreeRing"
        ),
        ChartSection::Wheel => matches!(
            key,
            "makeZodiac"
                | "makeHouses"
                | "makePlanets"
                | "makeAspects"
                | "makeHouseSectors"
                | "makeGauquelinSectors"
        ),
        ChartSection::Aspects => matches!(key, "makeAspectGrid" | "makeDoubleChartAspectList"),
        ChartSection::Info => {
            key.starts_with("top_left_")
                || (key.starts_with("bottom_left_") && key != "bottom_left_translate_y")
                || key == "makeLunarPhase"
                || charts::ELEMENT_QUALITY_KEYS.contains(&key)
        }
        ChartSection::Comparison => key == "makeHouseComparisonGrid",
        ChartSection::Grids => {
            key.starts_with("make")
                && !belongs_to_section(key, ChartSection::Wheel)
                && !matches!(
                    key,
                    "makeAspectGrid"
                        | "makeDoubleChartAspectList"
                        | "makeLunarPhase"
                        | "makeHouseComparisonGrid"
                )
        }
    }
}

impl<'a> ChartDrawer<'a> {
    /// Seed the callback dictionary with scalars and non-section fields.
    ///
    /// Prepared sections remain separate: omitted fields must not silently
    /// regain built-in fragments after the callback. Only the declared canvas
    /// dimensions and translations are parsed, retaining their existing errors.
    pub(super) fn initial_renderer_fields(
        &self,
        prepared_sections: &HashMap<String, String>,
    ) -> Result<HashMap<String, TemplateValue>, AspectListError> {
        let mut initial = prepared_sections.clone();
        initial.retain(|key, _| {
            key == "makeZodiac"
                || ![
                    ChartSection::Circles,
                    ChartSection::Wheel,
                    ChartSection::Aspects,
                    ChartSection::Info,
                    ChartSection::Grids,
                    ChartSection::Comparison,
                ]
                .into_iter()
                .any(|section| belongs_to_section(key, section))
        });
        for key in [
            "chart_font_family",
            "lunar_phase_translate_y",
            "bottom_left_translate_y",
        ] {
            initial.remove(key);
        }
        for (key, row) in &self.element_quality_rows {
            initial.insert((*key).to_owned(), row.clone());
        }
        for key in ["makeHouseSectors", "makeGauquelinSectors"] {
            initial.insert(key.to_owned(), String::new());
        }
        initial
            .into_iter()
            .map(|(key, value)| {
                let scalar = if key == "chart_width" || key == "chart_height" {
                    TemplateValue::Float(
                        value
                            .parse()
                            .map_err(|_| AspectListError::Value("invalid canvas dimension"))?,
                    )
                } else if key.ends_with("_translate_y") {
                    TemplateValue::Integer(
                        value
                            .parse()
                            .map_err(|_| AspectListError::Value("invalid canvas translation"))?,
                    )
                } else {
                    TemplateValue::Text(value)
                };
                Ok((key, scalar))
            })
            .collect::<Result<HashMap<_, _>, AspectListError>>()
    }

    /// Pack the callback's six plain bottom rows using its lunar-disc presence.
    ///
    /// Missing rows become empty here, as before; unrelated missing fields stay
    /// absent for checked template substitution. Offsets remain SVG pixels.
    pub(super) fn pack_renderer_bottom_fields(&self, fields: &mut HashMap<String, TemplateValue>) {
        let (kind, offsets) = if self.data.is_dual() {
            (
                self.dual_data().chart_type,
                self.dual_grown_layout().offsets,
            )
        } else {
            (
                self.single_data().chart_type,
                self.single_grown_layout().offsets,
            )
        };
        let mut bottom = std::array::from_fn(|index| {
            fields
                .get(&format!("bottom_left_{index}"))
                .cloned()
                .map(TemplateValue::into_text)
                .unwrap_or_default()
        });
        let (lunar_y, bottom_y) = charts::pack_single_bottom_block(
            kind,
            &mut bottom,
            fields
                .get("makeLunarPhase")
                .is_some_and(|value| !value.text().is_empty()),
            offsets.lunar_phase,
            offsets.bottom_left,
        );
        for (index, value) in bottom.into_iter().enumerate() {
            fields.insert(format!("bottom_left_{index}"), TemplateValue::Text(value));
        }
        fields.insert(
            "lunar_phase_translate_y".to_owned(),
            TemplateValue::Integer(lunar_y),
        );
        fields.insert(
            "bottom_left_translate_y".to_owned(),
            TemplateValue::Integer(bottom_y),
        );
    }

    /// Replace only the full modern wheel after the callback and packing.
    ///
    /// Wheel-only modern fragments are deliberately deferred to their output
    /// branch. Existing checked modern-wheel errors propagate unchanged.
    pub(super) fn replace_renderer_modern_full_fields(
        &self,
        fields: &mut HashMap<String, String>,
        style: ChartStyle,
        variant: SvgVariant,
    ) -> Result<(), AspectListError> {
        if style == ChartStyle::Modern && variant == SvgVariant::Full {
            fields.insert(
                "background_circle".to_owned(),
                format!(
                    "<g transform=\"scale({:.4})\">\n{}\n</g>",
                    (2.0 * charts::MAIN_RADIUS) / 100.0,
                    self.modern_wheel_inner()?
                ),
            );
            for key in [
                "makeZodiac",
                "first_circle",
                "second_circle",
                "third_circle",
                "transitRing",
                "degreeRing",
                "makeHouses",
                "makePlanets",
                "makeAspects",
                "makeHouseSectors",
                "makeGauquelinSectors",
            ] {
                fields.insert(key.to_owned(), String::new());
            }
        }
        Ok(())
    }
}

/// Format template scalars for SVG substitution using their established format.
pub(super) fn into_renderer_text_fields(
    fields: HashMap<String, TemplateValue>,
) -> HashMap<String, String> {
    fields
        .into_iter()
        .map(|(key, value)| (key, value.into_text()))
        .collect()
}

/// Escape the present display fields before the template declaration sees them.
pub(super) fn escape_renderer_text_fields(fields: &mut HashMap<String, TemplateValue>) {
    for field in [
        "stringTitle",
        "stringDescription",
        "top_left_0",
        "top_left_1",
        "top_left_2",
        "top_left_3",
        "top_left_4",
        "top_left_5",
        "bottom_left_0",
        "bottom_left_1",
        "bottom_left_2",
        "bottom_left_3",
        "bottom_left_4",
        "bottom_left_5",
        "elements_string",
        "fire_string",
        "earth_string",
        "air_string",
        "water_string",
        "qualities_string",
        "cardinal_string",
        "fixed_string",
        "mutable_string",
    ] {
        if let Some(value) = fields.get_mut(field) {
            *value = TemplateValue::Text(escape_svg_text(&value.text()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn section_roles_do_not_expand_the_plain_text_escape_whitelist() {
        let fields = HashMap::from([
            ("stringTitle".into(), "<title>&".into()),
            ("stringDescription".into(), String::new()),
            ("top_left_5".into(), "<row>&".into()),
            ("top_left_6".into(), "<extra>&".into()),
            ("makePlanets".into(), "<g id=\"raw\"/>".into()),
            ("paper_color_0".into(), "var(--ink)".into()),
        ]);
        assert!(belongs_to_section("top_left_6", ChartSection::Info));
        assert!(belongs_to_section("makePlanets", ChartSection::Wheel));
        assert!(!belongs_to_section("makePlanets", ChartSection::Grids));
        assert!(belongs_to_section(
            "makeMainPlanetGrid",
            ChartSection::Grids
        ));
        assert!(!belongs_to_section("makeZodiac", ChartSection::Grids));
        assert!(!belongs_to_section("makeAspects", ChartSection::Grids));
        assert!(belongs_to_section(
            "makeHouseComparisonGrid",
            ChartSection::Comparison
        ));
        let mut fields = fields
            .into_iter()
            .map(|(key, value)| (key, TemplateValue::Text(value)))
            .collect();
        escape_renderer_text_fields(&mut fields);
        let fields = into_renderer_text_fields(fields);
        assert_eq!(fields["stringTitle"], "&lt;title&gt;&amp;");
        assert_eq!(fields["top_left_5"], "&lt;row&gt;&amp;");
        assert_eq!(fields["top_left_6"], "<extra>&");
        assert_eq!(fields["makePlanets"], "<g id=\"raw\"/>");
        assert_eq!(fields["paper_color_0"], "var(--ink)");
        assert_eq!(fields["stringDescription"], "");
        assert!(!fields.contains_key("bottom_left_0"));
    }
}
