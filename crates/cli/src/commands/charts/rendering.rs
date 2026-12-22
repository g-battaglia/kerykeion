//! Borrowed chart services selected by the shared live/native format stages.

use crate::{
    ChartData, ChartDrawer, CliBackend, ContextValue, KerykeionError, RenderRefusal,
    ReportGenerator, ReportModel, ResolvedRender, SvgVariant, ensure_trailing_newline,
    exit_code_for, to_context,
};

/// Existing chart engines behind one selected rendering branch.
///
/// Data and the optional original composite stay borrowed. JSON alone acquires
/// envelope provenance; text alone reads report options/catalog metadata; SVG
/// alone materializes drawer settings. No service prepares another format.
pub(super) struct NativeChartRender<'a> {
    /// Command-selected backend for descriptive report metadata only.
    pub(super) backend: &'a CliBackend,
    /// Already validated JSON envelope request.
    pub(super) envelope: bool,
    /// Collected warning text used only by the envelope service.
    pub(super) warning_strings: &'a [String],
    /// Current original composite retained for its report owner.
    pub(super) composite: Option<&'a kerykeion_core::subjects::composite::CompositeSubject>,
}

impl crate::render_dispatch::RenderPayload for NativeChartRender<'_> {
    type Error = RenderRefusal;
    type Payload = ChartData;
    type Options = ResolvedRender;

    fn json_service(&self, data: &ChartData) -> Result<String, RenderRefusal> {
        crate::chart_output::typed_json_output(
            &crate::chart_output::ChartModelJson(data),
            self.envelope,
            self.warning_strings,
        )
        .map_err(json_refusal)
    }

    fn text_service(
        &self,
        data: &ChartData,
        render: &ResolvedRender,
    ) -> Result<String, RenderRefusal> {
        let (include_aspects, max_aspects) = render.report_args();
        let model = match data {
            ChartData::Single(single) => ReportModel::SingleChart(single),
            ChartData::Dual(dual) => ReportModel::DualChart(dual),
            ChartData::CanonicalSingle(single) => ReportModel::CanonicalSingleChart(single),
            ChartData::CanonicalDual(dual) => ReportModel::CanonicalDualChart(dual),
        };
        let generator =
            ReportGenerator::with_presentation_limit(model, include_aspects, max_aspects);
        let generator = self.composite.map_or(generator, |subject| {
            generator.with_composite_subject(subject)
        });
        let catalog = if generator.needs_catalog_metadata() {
            self.backend.discovery_catalog().map_err(refusal)?
        } else {
            Vec::new()
        };
        generator
            .with_catalog_metadata(&catalog)
            .generate_report(None, None)
            .map(ensure_trailing_newline)
            .map_err(|error| refusal(crate::output::report_error(error)))
    }

    fn xml_service(&self, data: &ChartData) -> Result<String, RenderRefusal> {
        let body = match data {
            ChartData::Single(single) => to_context(ContextValue::SingleChartData(single)),
            ChartData::Dual(dual) => to_context(ContextValue::DualChartData(dual)),
            ChartData::CanonicalSingle(single) => {
                to_context(ContextValue::CanonicalSingleChartData(single))
            }
            ChartData::CanonicalDual(dual) => {
                to_context(ContextValue::CanonicalDualChartData(dual))
            }
        };
        Ok(ensure_trailing_newline(body))
    }

    fn svg_service(
        &self,
        data: &ChartData,
        render: &ResolvedRender,
    ) -> Result<String, RenderRefusal> {
        let drawer = render
            .drawer_options()
            .and_then(|options| ChartDrawer::with_options(data, options))
            .map_err(refusal)?;
        let rendered = match render.variant {
            SvgVariant::Full => drawer.render(),
            SvgVariant::Wheel => drawer.render_wheel(),
            SvgVariant::AspectGrid => drawer.render_aspect_grid(),
        }
        .map_err(|error| refusal(error.into_library_error()))?;
        Ok(ensure_trailing_newline(rendered.svg))
    }
}

/// Preserve the selected JSON conversion error instead of an empty payload.
/// Bootstrap failures retain their cause; only JSON errors use this projection.
fn json_refusal(error: impl Into<crate::profiles::EnvelopeError>) -> RenderRefusal {
    error.into().into_refusal(|error| {
        refusal(KerykeionError::InternalError(format!(
            "cannot serialize the chart data: {error}"
        )))
    })
}

/// Transport the existing native error category without changing its message.
fn refusal(error: KerykeionError) -> RenderRefusal {
    let nominal = crate::error_categories::diagnostic_label(&error).is_some();
    RenderRefusal {
        message: error.to_string(),
        code: exit_code_for(&error),
        cause: nominal.then(|| Box::new(error)),
    }
}
