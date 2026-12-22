//! Actual registry/metadata/output services for shared call entry stages.
//!
//! Only terminal list/explain operations execute here. Invocation fallthrough
//! retains the original resolved shape and existing planner/factory engines.
use super::{CallArgs, GlobalFlags, KerykeionError, Outcome, ResolvedShape};

/// Listing and explanation finish at entry. Calculation keeps its resolved target.
pub(super) enum Entry {
    Emitted(Outcome),
    Invoke(ResolvedShape),
}

/// Selected metadata render services over the actual existing registry rows.
struct MetadataRender {
    envelope: bool,
}
/// Preserve checked JSON encoder failures instead of substituting empty output.
/// Bootstrap failures retain their cause; only JSON errors use this projection.
fn serialization(error: impl Into<crate::profiles::EnvelopeError>) -> crate::RenderRefusal {
    error.into().into_refusal(|error| crate::RenderRefusal {
        cause: None,
        message: error.to_string(),
        code: crate::EXIT_UNEXPECTED,
    })
}
impl crate::render_dispatch::RenderPayload for MetadataRender {
    type Error = crate::RenderRefusal;
    type Payload = crate::shared::InfoJson;
    type Options = ();
    fn json_service(&self, rows: &crate::shared::InfoJson) -> Result<String, crate::RenderRefusal> {
        crate::chart_output::typed_json_output(rows, self.envelope, &[]).map_err(serialization)
    }
    fn text_service(
        &self,
        rows: &crate::shared::InfoJson,
        _: &(),
    ) -> Result<String, crate::RenderRefusal> {
        Self { envelope: false }.json_service(rows)
    }
    fn xml_service(&self, _: &crate::shared::InfoJson) -> Result<String, crate::RenderRefusal> {
        Err(crate::RenderRefusal {
            cause: None,
            message: crate::xml_refusal("list"),
            code: crate::EXIT_INVALID_INPUT,
        })
    }
    fn svg_service(
        &self,
        _: &crate::shared::InfoJson,
        _: &(),
    ) -> Result<String, crate::RenderRefusal> {
        Err(crate::svg_refusal())
    }
}
/// Resolve output only after metadata acquisition and reject envelopes before
/// selected rendering. Existing warning/write and serializer owners remain.
fn render(
    rows: &crate::shared::InfoJson,
    format: Option<&str>,
    output: Option<&str>,
    envelope: bool,
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
) -> Outcome {
    let format = match crate::resolve_format(format, output, env_format, stdout_is_tty) {
        Ok(v) => v,
        Err(error) => return crate::fail_with(&error, globals.traceback),
    };
    if envelope && format != "json" {
        return crate::fail_with(
            &KerykeionError::InvalidConfiguration(crate::envelope_refusal(format).message),
            globals.traceback,
        );
    }
    let rendered = crate::render_dispatch::render(&MetadataRender { envelope }, rows, format, &());
    crate::output::emit(
        rendered,
        Vec::new(),
        output,
        crate::EmitOpts {
            envelope,
            warnings_as_errors: globals.warnings_as_errors,
            traceback: globals.traceback,
        },
    )
}
/// Resolve the target once. Listing bypasses resolution and explanation
/// returns before the invocation planner reads any factory arguments.
pub(super) fn route(
    flags: &CallArgs,
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
) -> Result<Entry, Outcome> {
    let emit = |rows| {
        Entry::Emitted(render(
            &rows,
            flags.format.as_deref(),
            flags.output.as_deref(),
            flags.envelope,
            stdout_is_tty,
            env_format,
            globals,
        ))
    };
    if flags.list {
        return Ok(emit(super::call_list_payload()));
    }
    let fail = |error| crate::fail_with(&error, globals.traceback);
    let target = flags.target.as_deref().ok_or_else(|| {
        fail(KerykeionError::InvalidConfiguration(
            crate::call::cli_call::MISSING_TARGET.into(),
        ))
    })?;
    let shape = super::call_shape_for(target).map_err(fail)?;
    if flags.explain {
        let rows = crate::call::cli_introspect::explain(&shape.init, &shape.method);
        return Ok(emit(super::call_explain_payload(&rows)));
    }
    Ok(Entry::Invoke(shape))
}
