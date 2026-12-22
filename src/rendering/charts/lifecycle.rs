//! Ordered verification, encoding, writing and success receipt for chart output.

/// Produce a receipt only after a successful write. The caller owns its stream.
pub(super) fn output_stages<P, B, E>(
    verify: impl FnOnce() -> Result<(), E>,
    encode: impl FnOnce() -> Result<B, E>,
    write: impl FnOnce(B) -> Result<(), E>,
    receipt: impl FnOnce() -> P,
) -> Result<P, E> {
    verify()?;
    let bytes = encode()?;
    write(bytes)?;
    Ok(receipt())
}

#[cfg(test)]
mod tests {
    //! Ensure a failed output stage cannot trigger a success notice.
    use super::output_stages;
    use std::cell::RefCell;

    /// A failed write must return its original error without creating a receipt.
    #[test]
    fn write_failure_suppresses_receipt() {
        let result = output_stages(
            || Ok(()),
            || Ok(b"SVG"),
            |_| Err("write failed"),
            || panic!("a failed write cannot have a success receipt"),
        );
        assert_eq!(result, Err("write failed"));
    }

    /// Check the order of effects both on encoding failure and on success.
    #[test]
    fn output_checks_precede_file_and_announcement_effects() {
        let events = RefCell::new(Vec::new());
        let result = output_stages(
            || {
                events.borrow_mut().push("verify");
                Ok::<_, &str>(())
            },
            || {
                events.borrow_mut().push("encode");
                Err::<(), _>("codec")
            },
            |_| {
                events.borrow_mut().push("write");
                Ok(())
            },
            || {
                events.borrow_mut().push("announce");
                "path"
            },
        );
        assert_eq!(result, Err("codec"));
        assert_eq!(*events.borrow(), ["verify", "encode"]);
        events.borrow_mut().clear();
        let result = output_stages(
            || {
                events.borrow_mut().push("verify");
                Ok::<_, &str>(())
            },
            || {
                events.borrow_mut().push("encode");
                Ok(b"SVG")
            },
            |bytes| {
                assert_eq!(bytes, b"SVG");
                events.borrow_mut().push("write");
                Ok(())
            },
            || {
                events.borrow_mut().push("announce");
                "path"
            },
        );
        assert_eq!(result, Ok("path"));
        assert_eq!(*events.borrow(), ["verify", "encode", "write", "announce"]);
    }
}
