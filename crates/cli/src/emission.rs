//! Payload, warning and envelope ordering shared by native CLI consumers.

/// Select warning escalation after emission.
pub fn escalates(has_warnings: bool, warnings_as_errors: bool) -> bool {
    has_warnings && warnings_as_errors
}

/// Ordered provenance fields for CLI envelopes.
fn provenance<V>(generated_at: V, version: V, backend: V) -> [(&'static str, V); 3] {
    [
        ("generated_at", generated_at),
        ("version", version),
        ("backend", backend),
    ]
}

/// Lossless envelope values in serialization order.
#[derive(Debug, serde::Serialize)]
pub struct EnvelopeParts<M, W, D> {
    pub kerykeion: M,
    pub warnings: W,
    pub data: D,
}

impl<V> EnvelopeParts<V, V, V> {
    /// Move homogeneous values into the same field order without cloning.
    pub fn into_fields(self) -> [(&'static str, V); 3] {
        [
            ("kerykeion", self.kerykeion),
            ("warnings", self.warnings),
            ("data", self.data),
        ]
    }
}

/// Acquire provenance, warnings and data in order, stopping at the first error.
pub fn envelope_stages<M, W, D, E>(
    metadata: impl FnOnce() -> Result<M, E>,
    warnings: impl FnOnce() -> Result<W, E>,
    data: impl FnOnce() -> Result<D, E>,
) -> Result<EnvelopeParts<M, W, D>, E> {
    let kerykeion = metadata()?;
    let warnings = warnings()?;
    let data = data()?;
    Ok(EnvelopeParts {
        kerykeion,
        warnings,
        data,
    })
}

/// Evaluate the native provenance services once, in clock/version/backend order.
pub(crate) fn checked_provenance<V>(
    clock: impl FnOnce() -> V,
    version: impl FnOnce() -> V,
    backend: impl FnOnce() -> V,
) -> Result<[(&'static str, V); 3], crate::KerykeionError> {
    let generated_at = clock();
    let version = version();
    let backend = backend();
    Ok(provenance(generated_at, version, backend))
}

/// Sample the invocation clock as second-resolution ISO text with a UTC offset.
pub fn utc_seconds() -> String {
    crate::invocation_services::now_utc()
        .format("%Y-%m-%dT%H:%M:%S%:z")
        .to_string()
}
