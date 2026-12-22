//! Native GeoNames cache-name selection and TTL store naming.

/// A selected raw cache name, distinguishing conversion from a live default.
pub enum CacheName<T> {
    /// An explicit or nonempty environment value must pass through Path.
    Convert(T),
    /// A mutable default is returned untouched, including unusual caller types.
    Default(T),
}

/// Select explicit, nonempty environment, then a lazily read mutable default.
///
/// The caller maps its None/truth protocol to Options and supplies projection.
/// Environment/default callbacks are never invoked before their source stage;
/// their original errors propagate. No IO, conversion or locking occurs here.
pub fn choose_cache_name<T, E>(
    explicit: Option<T>,
    environment: impl FnOnce() -> Result<Option<T>, E>,
    default: impl FnOnce() -> Result<T, E>,
) -> Result<CacheName<T>, E> {
    if let Some(value) = explicit {
        return Ok(CacheName::Convert(value));
    }
    if let Some(value) = environment()? {
        return Ok(CacheName::Convert(value));
    }
    default().map(CacheName::Default)
}

/// Append the declared whole-day TTL marker to an already rendered file stem.
///
/// Typed callers render unsigned days; live callers apply their source empty
/// format-spec primitive first. This function performs no numeric coercion or
/// validation, and preserves raw rendered text, including negative TTLs.
pub fn cache_stem_name(stem: &str, days: &str) -> String {
    cache_stem_parts(stem.to_owned(), days.to_owned(), str::to_owned).concat()
}

/// Declare the ordered TTL stem parts without imposing a string encoding.
///
/// Typed strings and live host Unicode share the separator/suffix policy. Host
/// values can retain surrogate codepoints that Rust UTF-8 strings cannot hold.
pub fn cache_stem_parts<T>(stem: T, days: T, text: impl Fn(&str) -> T) -> [T; 4] {
    [stem, text("_"), days, text("d")]
}
