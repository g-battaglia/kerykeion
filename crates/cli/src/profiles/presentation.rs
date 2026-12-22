//! Existing warning, refusal, completion and envelope presentation boundaries.
//!
//! Callers retain payload preparation and warning acquisition. This module
//! preserves the selected emission order, provenance clock and error projections.

use crate::{
    CliBackend, EXIT_INVALID_INPUT, EXIT_KERYKEION, EnvelopeBody, EnvelopeProvenance,
    EphemerisWarning, KerykeionError, PolarHouseFallback, RenderRefusal, Subject,
    ensure_trailing_newline, push_fallback_line, push_warning_line, py_repr,
};

/// Warning lines for several subjects with one shared dedup set.
///
/// The pinned `collect_warnings` walks every nested subject into one
/// ephemeris list and one polar list, then dedups each list separately — so
/// the same fallback on both synastry subjects warns once, while an
/// ephemeris warning and a fallback whose key triples coincide still warn
/// twice; per-subject dedup would print shared warnings twice.
pub(crate) fn warning_lines_many(subjects: &[&Subject]) -> Vec<String> {
    warning_lines_for(
        subjects
            .iter()
            .flat_map(|subject| subject.ephemeris_warnings.iter()),
        subjects
            .iter()
            .flat_map(|subject| subject.polar_house_fallbacks.iter()),
    )
}

/// Warning lines over already-flattened warning streams.
///
/// The pinned `collect_warnings` runs `_dedup` on the ephemeris list and the
/// polar list separately, so the two families never share a dedup set: an
/// ephemeris warning and a fallback whose key triples happen to coincide
/// still warn twice.
pub(crate) fn warning_lines_for<'a>(
    ephemeris: impl IntoIterator<Item = &'a EphemerisWarning>,
    fallbacks: impl IntoIterator<Item = &'a PolarHouseFallback>,
) -> Vec<String> {
    let mut lines = Vec::new();
    let mut seen: Vec<(String, String, String)> = Vec::new();
    for warning in ephemeris {
        push_warning_line(&mut lines, &mut seen, warning);
    }
    seen.clear();
    for fallback in fallbacks {
        push_fallback_line(&mut lines, &mut seen, fallback);
    }
    lines
}

/// The `--envelope` refusal, shared by every command family.
///
/// Mirrors the pinned `output_with_warnings` guard: the envelope wraps the
/// payload in a JSON object, so it needs `--format json` (or an `-o` path
/// ending in `.json`). A `ValueError` upstream, invalid input (exit 4) here.
pub(crate) fn envelope_refusal(format: &str) -> RenderRefusal {
    RenderRefusal {
        cause: None,
        message: format!(
            "--envelope wraps the payload in a JSON object; it needs --format json (or an -o path ending in .json), not {}.",
            py_repr(format)
        ),
        code: EXIT_INVALID_INPUT,
    }
}

/// The SVG refusal, shared by every non-chart command family.
///
/// Mirrors the pinned `render_svg` `KerykeionException`: only the chart
/// commands (`natal`, `synastry`, `transit`, `composite`, `return`,
/// `progression`) produce chart-data models.
pub(crate) fn svg_refusal() -> RenderRefusal {
    RenderRefusal {
        cause: None,
        message: "SVG output needs a chart-data model, which only the chart commands (natal, synastry, transit, composite, return, progression) produce.".to_owned(),
        code: EXIT_KERYKEION,
    }
}

/// Private envelope transport keeps bootstrap errors distinct from encoding.
/// No exception text/class conversion is performed at admission. Consumers keep
/// their existing serializer projection while forwarding a failed import's
/// actual native error through the existing cause-aware output boundary.
#[derive(Debug)]
pub(crate) enum EnvelopeError {
    /// Original failed native application initialization.
    Bootstrap(KerykeionError),
    /// Original selected JSON serializer error.
    Serialization(serde_json::Error),
}
impl From<serde_json::Error> for EnvelopeError {
    fn from(error: serde_json::Error) -> Self {
        Self::Serialization(error)
    }
}
impl EnvelopeError {
    /// Preserve the native error as a nominal cause for the common emitter.
    /// Its legacy message/code slots are unused when this cause is present;
    /// final error classification and presentation stay with fail_with.
    pub(crate) fn bootstrap_refusal(error: KerykeionError) -> RenderRefusal {
        RenderRefusal {
            cause: Some(Box::new(error)),
            message: String::new(),
            code: crate::EXIT_UNEXPECTED,
        }
    }
    /// Use only the original serializer mapper for a serialization failure.
    /// Bootstrap errors bypass that mapper without formatting or cloning them.
    pub(crate) fn into_refusal(
        self,
        serializer: impl FnOnce(serde_json::Error) -> RenderRefusal,
    ) -> RenderRefusal {
        match self {
            Self::Bootstrap(error) => Self::bootstrap_refusal(error),
            Self::Serialization(error) => serializer(error),
        }
    }
    /// Retain a bootstrap failure or apply the caller's existing JSON mapper.
    /// This is the native-error transport for consumers already returning that
    /// type; no display or exception-role policy is introduced here.
    pub(crate) fn into_error(
        self,
        serializer: impl FnOnce(serde_json::Error) -> KerykeionError,
    ) -> KerykeionError {
        match self {
            Self::Bootstrap(error) => error,
            Self::Serialization(error) => serializer(error),
        }
    }
}

/// Capture the original three provenance values through the existing owner.
/// The live native UTC clock is sampled once per envelope; version/backend
/// identify the serving product. Bootstrap errors escape before the clock; no
/// payload conversion or stream write occurs.
pub(crate) fn native_envelope_provenance() -> Result<EnvelopeProvenance, KerykeionError> {
    let [(_, generated_at), (_, version), (_, backend)] = crate::emission::checked_provenance(
        crate::emission::utc_seconds,
        || env!("CARGO_PKG_VERSION").to_owned(),
        CliBackend::active_backend_label,
    )?;
    Ok(EnvelopeProvenance {
        generated_at,
        version,
        backend,
    })
}

/// Wrap an already projected JSON value with the current provenance.
/// Existing callers retain their historical value projection; typed profile
/// callers use typed_envelope to preserve nested insertion order and errors.
/// Bootstrap errors propagate unchanged. This concrete body contains only JSON
/// values, provenance strings and warning strings: no custom fallible serializer
/// or non-string mapping key can enter it. In-memory serialization therefore has
/// no ordinary error path for this shape. Its defensive fallback is retained;
/// generic typed payloads keep their separate, genuinely fallible serializer.
pub(crate) fn envelope_value(
    data: serde_json::Value,
    warning_strings: &[String],
) -> Result<String, KerykeionError> {
    let body: EnvelopeBody = crate::emission::envelope_stages(
        native_envelope_provenance,
        || Ok(warning_strings.to_vec()),
        || Ok(data),
    )?;
    Ok(ensure_trailing_newline(
        serde_json::to_string_pretty(&body).unwrap_or_else(|_| "{\"kerykeion\":{}}\n".to_owned()),
    ))
}

/// Wrap a typed payload without converting its ordered mappings into JSON maps.
/// Provenance uses the same live native clock/version/backend owner as existing
/// envelopes. Data field order and ASCII presentation survive typed encoding;
/// checked serialization errors propagate instead of a canned empty envelope.
/// Bootstrap failures retain their native cause before clock/serialization;
/// serializer failures retain their existing separate projection. This helper
/// owns no terminal writes, warning acquisition or profile reads.
pub(crate) fn typed_envelope<T: serde::Serialize>(
    data: &T,
    warning_strings: &[String],
) -> Result<String, EnvelopeError> {
    let body: EnvelopeBody<&T> = crate::emission::envelope_stages(
        native_envelope_provenance,
        || Ok(warning_strings.to_vec()),
        || Ok(data),
    )
    .map_err(EnvelopeError::Bootstrap)?;
    crate::chart_output::typed_ascii_json(&body)
        .map(ensure_trailing_newline)
        .map_err(EnvelopeError::Serialization)
}

/// The pinned `to_context` refusal for a model XML cannot serialize.
///
/// `class` is the pinned model name (`SingleChartAspectsModel`, …,
/// `DominantsModel`, `RelationshipScoreModel`, or `list` for declination
/// aspects); an empty list gets the ambiguity refusal instead. The
/// supported-type list is pinned verbatim in `context/serializer.py`.
pub(crate) fn xml_refusal(class: &str) -> String {
    if class == "empty-list" {
        return "Cannot serialize an empty list: its element type is ambiguous. For an intentionally empty midpoints set call midpoints_to_context([]) directly.".to_owned();
    }
    format!(
        "Unsupported model type: {class}. Supported types are: KerykeionPointModel, LunarPhaseModel, AstrologicalSubjectModel, CompositeSubjectModel, PlanetReturnModel, AspectModel, SingleChartDataModel, DualChartDataModel, ElementDistributionModel, QualityDistributionModel, TransitMomentModel, TransitsTimeRangeModel, PointInHouseModel, HouseComparisonModel, MoonPhaseOverviewModel, SolarArcSubjectModel, list[MidpointModel]"
    )
}
