//! Template selection and document metadata, after all field customization.
//!
//! Each variant keeps its own framing and metadata policy. Postprocessing stays
//! at the public orchestration boundary and runs only after composition succeeds.

use super::super as charts;
use super::SvgVariant;
use crate::rendering::aspect_grids::AspectListError;
use charts::{ChartDrawer, ChartStyle, ChartTemplateName, HashMap, MAIN_RADIUS, RenderedChart};

impl<'a> ChartDrawer<'a> {
    /// Compose built-in or customized full-chart fields through the same asset.
    ///
    /// Growth is a wheel scale and `wheel_ty` is an SVG-pixel translation.
    /// Checked substitution errors precede glyph rebasing and metadata passes.
    /// Visibility includes sibling chart modules that assemble built-in fields.
    pub(in super::super) fn compose_full_payload(
        &self,
        values: HashMap<String, String>,
        style: ChartStyle,
        growth: f64,
        wheel_ty: f64,
    ) -> Result<RenderedChart, AspectListError> {
        let svg = charts::substitute_template(ChartTemplateName::Chart.xml(), &values)?;
        // The document holds a copy of every fragment from here on.
        drop(values);
        Ok(self.finish_full_document(svg, style, growth, wheel_ty))
    }

    /// Apply the metadata passes to a substituted full document.
    ///
    /// Each pass writes a new document; assigning it releases the previous one,
    /// so at most two copies exist at any time.
    fn finish_full_document(
        &self,
        mut svg: String,
        style: ChartStyle,
        growth: f64,
        wheel_ty: f64,
    ) -> RenderedChart {
        // Wheel-local glyph centres rebase to root space through the same
        // affine map the template pins above: classic values are
        // `Full_Wheel`-local (`growth` plus the grown `translate(100,ty)`),
        // modern values compose the ring scale with the growth scale
        // (`scale * wheel_scale`, like the source). Projected-house metadata
        // applies only to dual charts; chart-analysis metadata follows it for
        // both shapes, after the glyph centres have reached root space.
        svg = match style {
            ChartStyle::Classic => charts::rebase_glyph_centers(&svg, growth, 100.0, wheel_ty),
            ChartStyle::Modern => charts::rebase_glyph_centers(
                &svg,
                (2.0 * MAIN_RADIUS) / 100.0 * growth,
                100.0,
                wheel_ty,
            ),
        };
        if self.data.chart_type().is_dual() {
            svg = self.inject_projected_house_metadata(&svg);
        }
        svg = self.inject_analysis_metadata(&svg);
        RenderedChart {
            svg,
            template: ChartTemplateName::Chart,
            style,
        }
    }

    /// Compose one customized document, evaluating only its selected branch.
    ///
    /// Full output uses the prepared growth/translation; standalone documents
    /// retain their own viewBoxes. Existing template, wheel and grid errors
    /// propagate before the caller's postprocessor is reached.
    pub(super) fn compose_renderer_variant(
        &self,
        variant: SvgVariant,
        fields: &mut HashMap<String, String>,
        style: ChartStyle,
        growth: f64,
        wheel_y: f64,
    ) -> Result<RenderedChart, AspectListError> {
        match variant {
            SvgVariant::Full => {
                let svg = charts::substitute_template(ChartTemplateName::Chart.xml(), fields)?;
                Ok(self.finish_full_document(svg, style, growth, wheel_y))
            }
            SvgVariant::Wheel => {
                let (template, svg) = if style == ChartStyle::Modern {
                    fields.insert("makeModernHoroscope".to_owned(), self.modern_wheel_inner()?);
                    fields.insert("viewbox".to_owned(), "0 0 100 100".to_owned());
                    (
                        ChartTemplateName::ModernWheel,
                        charts::substitute_template(ChartTemplateName::ModernWheel.xml(), fields),
                    )
                } else {
                    fields.insert(
                        "viewbox".to_owned(),
                        charts::primitives::wheel_only_viewbox_with_radius(
                            charts::StateNumber::Integer(MAIN_RADIUS as i64),
                            charts::WHEEL_ONLY_MARGIN,
                        ),
                    );
                    (
                        ChartTemplateName::WheelOnly,
                        charts::substitute_template(ChartTemplateName::WheelOnly.xml(), fields),
                    )
                };
                let mut svg = svg?;
                if style == ChartStyle::Classic {
                    svg = charts::rebase_glyph_centers(&svg, 1.0, 100.0, 50.0);
                }
                svg = self.inject_projected_house_metadata(&svg);
                Ok(RenderedChart {
                    svg: self.inject_analysis_metadata(&svg),
                    template,
                    style,
                })
            }
            SvgVariant::AspectGrid => {
                let count = if self.data.is_dual() {
                    self.dual_aspect_grid_planets().len()
                } else {
                    self.grid_planets().len()
                };
                fields.insert(
                    "viewbox".to_owned(),
                    charts::grid_only_viewbox(count, self.data.is_dual(), charts::GRID_ONLY_MARGIN),
                );
                fields.insert(
                    "makeAspectGrid".to_owned(),
                    self.template_component("grid", None)
                        .map_err(AspectListError::Application)?,
                );
                charts::substitute_template(ChartTemplateName::AspectGridOnly.xml(), fields).map(
                    |svg| RenderedChart {
                        svg,
                        template: ChartTemplateName::AspectGridOnly,
                        style,
                    },
                )
            }
        }
    }
}
