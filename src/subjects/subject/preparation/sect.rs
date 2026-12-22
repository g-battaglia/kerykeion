//! Solar-altitude sect classification with the subject's typed fallback.
//! Numerical acquisition remains the selected observer service. The executor
//! owns its diagnostic/error transport; this seam introduces no house inference,
//! astronomical calculation, second engine or host-object policy.

/// Acquire, compare and handle one altitude result in that order.
/// Acquisition/comparison errors enter the same caller-supplied fallback once;
/// a fallback error propagates without a second handling attempt. The subject
/// pipeline retains its typed observer, diagnostic cause and cancellation rule.
pub fn classify<A, R, E>(
    acquire: impl FnOnce() -> Result<A, E>,
    compare: impl FnOnce(A) -> Result<R, E>,
    fallback: impl FnOnce(E) -> Result<R, E>,
) -> Result<R, E> {
    match acquire().and_then(compare) {
        Ok(value) => Ok(value),
        Err(error) => fallback(error),
    }
}
