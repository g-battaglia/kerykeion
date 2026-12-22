//! Typed public metadata admission for the selected ephemeris owner.

/// A read that requires the explicit optional file-backed owner.
#[derive(Clone, Copy, Debug)]
pub enum LebRead {
    /// Pinned calculation mode.
    Calculation,
    /// Effective network policy.
    Network,
    /// Serving precision tier.
    Precision,
    /// Advisory per-body coverage.
    Coverage,
}

/// Public selection label, independent of whether its owner is open.
pub fn selected_backend(engine: &str) -> &str {
    if engine == "swisseph" {
        "swiss"
    } else {
        engine
    }
}

/// Refuse metadata that the selected engine does not publish.
/// The caller acquires its actual open owner before this capability check.
pub fn require_leb(engine: &str, read: LebRead) -> Result<(), &'static str> {
    if engine == "leb" {
        return Ok(());
    }
    Err(match read {
        LebRead::Calculation => {
            "The analytical selection has no LEB calculation mode; select an explicit LEB file to read the pinned mode."
        }
        LebRead::Network => {
            "The analytical selection has no network policy gate; select an explicit LEB file to read the sealed policy."
        }
        LebRead::Precision => {
            "The analytical selection has no precision tier; select an explicit LEB file to read the bound tier."
        }
        LebRead::Coverage => {
            "The analytical selection publishes no per-body coverage inventory; select an explicit LEB file to read body coverage."
        }
    })
}

/// Current missing-channel diagnostic, without fabricating an empty trace.
pub const TRACE_UNAVAILABLE: &str = "The analytical selection exposes no tracing channel; select an explicit LEB file for per-call source tracing.";

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn selection_labels_do_not_relabel_analytical_as_a_file_source() {
        assert_eq!(selected_backend("swisseph"), "swiss");
        assert_eq!(selected_backend("analytical"), "analytical");
        assert_eq!(selected_backend("leb"), "leb");
    }
    #[test]
    fn optional_metadata_is_never_invented_for_swiss() {
        for read in [
            LebRead::Calculation,
            LebRead::Network,
            LebRead::Precision,
            LebRead::Coverage,
        ] {
            assert!(require_leb("swisseph", read).is_err());
            assert!(require_leb("analytical", read).is_err());
            assert!(require_leb("leb", read).is_ok());
        }
    }
}
