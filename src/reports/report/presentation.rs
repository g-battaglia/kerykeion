//! Shared prefix-slice presentation limits without changing existing usize APIs.

/// A source prefix slice end, admitted by the caller's integer-index protocol.
///
/// Positive magnitudes retain at most that many entries; negative magnitudes
/// drop that many trailing entries. Magnitudes may be saturated at the largest
/// representable length, so arbitrary caller integers retain slice semantics.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PresentationLimit {
    /// Retain every entry and omit the capped-count suffix.
    Unlimited,
    /// Retain a bounded prefix.
    Prefix(usize),
    /// Retain everything preceding a trailing suffix.
    DropLast(usize),
}

impl PresentationLimit {
    /// Normalize an already-admitted signed slice end without overflow.
    pub fn from_signed(end: isize) -> Self {
        if end < 0 {
            Self::DropLast(end.unsigned_abs())
        } else {
            Self::Prefix(end as usize)
        }
    }

    /// Number of retained entries for a sequence of `length` entries.
    ///
    /// The result is within 0..=length. This operation is infallible; caller
    /// index coercion occurs beforehand at the original slicing stage.
    pub fn count(self, length: usize) -> usize {
        match self {
            Self::Unlimited => length,
            Self::Prefix(end) => length.min(end),
            Self::DropLast(end) => length.saturating_sub(end),
        }
    }

    /// Whether source output includes a showing-count suffix.
    pub fn is_limited(self) -> bool {
        self != Self::Unlimited
    }
}

impl From<Option<usize>> for PresentationLimit {
    fn from(value: Option<usize>) -> Self {
        value.map_or(Self::Unlimited, Self::Prefix)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signed_prefixes_match_source_slices() {
        for (end, expected) in [(0, 0), (1, 1), (4, 4), (8, 4), (-1, 3), (-4, 0), (-8, 0)] {
            assert_eq!(PresentationLimit::from_signed(end).count(4), expected);
        }
        assert_eq!(PresentationLimit::from_signed(isize::MIN).count(4), 0);
        assert_eq!(PresentationLimit::from_signed(isize::MAX).count(4), 4);
        assert_eq!(PresentationLimit::Unlimited.count(4), 4);
        assert!(!PresentationLimit::Unlimited.is_limited());
        assert!(PresentationLimit::Prefix(usize::MAX).is_limited());
    }
}
