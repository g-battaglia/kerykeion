//! Decimal render-count conversion supplied by the invocation's runtime.
//!
//! Native commands reuse the checked Unicode grammar and saturate only slice
//! magnitudes. Hosted commands may supply their intrinsic integer primitive;
//! the command policy never consults a replaceable interpreter-global getter.

use crate::call::cli_introspect::{IntegerParseError, parse_integer_checked};
use kerykeion_core::foundation::error::KerykeionError;
use std::{cell::RefCell, collections::VecDeque, rc::Rc, sync::Arc};

/// One admitted integer, retaining only the magnitude needed for slicing.
/// Wider values are not narrowed to a float or a different signed integer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandInteger {
    /// The exact integer is within the existing signed native domain.
    Signed(i64),
    /// Positive magnitude exceeds that domain and saturates a slice end.
    WidePositive,
    /// Negative magnitude exceeds that domain and saturates a dropped suffix.
    WideNegative,
}
impl CommandInteger {
    /// Project an admitted slice end to the existing presentation owner.
    /// Saturation preserves full/empty slice behavior for wider magnitudes.
    pub fn presentation_limit(
        self,
    ) -> kerykeion_core::reports::report::presentation::PresentationLimit {
        use kerykeion_core::reports::report::presentation::PresentationLimit;
        match self {
            Self::Signed(value) if value < 0 => PresentationLimit::DropLast(
                usize::try_from(value.unsigned_abs()).unwrap_or(usize::MAX),
            ),
            Self::Signed(value) => {
                PresentationLimit::Prefix(usize::try_from(value).unwrap_or(usize::MAX))
            }
            Self::WidePositive => PresentationLimit::Prefix(usize::MAX),
            Self::WideNegative => PresentationLimit::DropLast(usize::MAX),
        }
    }
}

/// Runtime integer conversion used only by the unbounded render slice option.
/// Implementations return their actual primitive errors through the existing
/// owned error carrier. The dispatcher holds no TLS borrow during this call.
pub trait CommandIntegerParser: Send + Sync {
    /// Convert one original Unicode argument exactly once. ValueError/TypeError
    /// belong to the parser's existing invalid-int action; other failures retain
    /// their ordinary native exception presentation.
    fn parse_integer(&self, raw: &str) -> Result<CommandInteger, KerykeionError>;
}

/// Standalone decimal conversion with an invocation-owned digit budget.
/// No interpreter is needed. This is a render-count policy, not a replacement
/// for interpreter startup or the capacities of unrelated numeric options.
#[derive(Clone, Copy, Debug)]
pub struct NativeCommandIntegerParser {
    max_digits: usize,
}
impl NativeCommandIntegerParser {
    /// Capture an explicit decimal digit budget. None selects the shared native
    /// default (4300); zero disables it. Signs and separators are not digits.
    pub fn new(max_digits: Option<usize>) -> Self {
        Self {
            max_digits: max_digits.unwrap_or(4300),
        }
    }
}
impl Default for NativeCommandIntegerParser {
    fn default() -> Self {
        Self::new(None)
    }
}
impl CommandIntegerParser for NativeCommandIntegerParser {
    fn parse_integer(&self, raw: &str) -> Result<CommandInteger, KerykeionError> {
        let parsed = parse_integer_checked(raw);
        if parsed == Err(IntegerParseError::Syntax) {
            return Err(KerykeionError::InvalidConfiguration(
                "invalid decimal integer".into(),
            ));
        }
        let trimmed = raw.trim();
        let unsigned = trimmed
            .strip_prefix('+')
            .or_else(|| trimmed.strip_prefix('-'))
            .unwrap_or(trimmed);
        let digits = unsigned.chars().filter(|ch| *ch != '_').count();
        if self.max_digits != 0 && digits > self.max_digits {
            return Err(KerykeionError::InvalidConfiguration(
                "decimal integer exceeds the configured digit budget".into(),
            ));
        }
        match parsed {
            Ok(value) => Ok(CommandInteger::Signed(value)),
            Err(IntegerParseError::Capacity) if trimmed.starts_with('-') => {
                Ok(CommandInteger::WideNegative)
            }
            Err(IntegerParseError::Capacity) => Ok(CommandInteger::WidePositive),
            Err(IntegerParseError::Syntax) => unreachable!("grammar rejected above"),
        }
    }
}

/// Per-occurrence admission is retained in parser order, never memoized by raw
/// text. Repeated equal arguments each call the runtime primitive at admission.
struct Frame {
    parser: RefCell<Option<Arc<dyn CommandIntegerParser>>>,
    admitted: RefCell<VecDeque<(String, CommandInteger)>>,
}
type ParserSlot = Rc<Frame>;
thread_local! {
    static INTEGER_PARSER: RefCell<Option<ParserSlot>> = const { RefCell::new(None) };
}
/// Restore a nested caller's frame before releasing the removed owner.
struct Scope(Option<ParserSlot>);
impl Drop for Scope {
    fn drop(&mut self) {
        let removed = INTEGER_PARSER.with(|frame| frame.replace(self.0.take()));
        drop(removed);
    }
}
/// Select an explicitly supplied integer parser, if present.
fn selected() -> Option<Arc<dyn CommandIntegerParser>> {
    super::current().and_then(|frame| frame.integer_parser.clone())
}
/// Retain one parser frame through dispatch. Hosted providers and standalone
/// startup already own their policy; low-level calls capture lazily once. All
/// callbacks and removed-owner destruction occur outside the frame borrows.
pub(crate) fn with_parser<R>(operation: impl FnOnce() -> R) -> R {
    let frame = Rc::new(Frame {
        parser: RefCell::new(selected()),
        admitted: RefCell::new(VecDeque::new()),
    });
    let prior = INTEGER_PARSER.with(|current| current.replace(Some(frame)));
    let _scope = Scope(prior);
    operation()
}
/// Clone the retained parser before a conversion. Native fallback capture and
/// converter execution happen after all slot/TLS borrows have been released.
fn convert(frame: Option<&ParserSlot>, raw: &str) -> Result<CommandInteger, KerykeionError> {
    let retained = frame.and_then(|frame| frame.parser.borrow().clone());
    let parser = retained
        .or_else(selected)
        .unwrap_or_else(|| Arc::new(NativeCommandIntegerParser::default()));
    if let Some(frame) = frame {
        let removed = frame.parser.replace(Some(parser.clone()));
        drop(removed);
    }
    parser.parse_integer(raw)
}
/// Admit one leaf occurrence exactly once and retain its result in sequence.
/// The normalized small string preserves old collectors; wide arguments remain
/// original text. The later handler consumes this admission without conversion.
pub(crate) fn admit(raw: &str) -> Result<String, KerykeionError> {
    let frame = INTEGER_PARSER.with(|current| current.borrow().clone());
    let integer = convert(frame.as_ref(), raw)?;
    let normalized = match integer {
        CommandInteger::Signed(value) => value.to_string(),
        _ => raw.to_owned(),
    };
    if let Some(frame) = frame {
        frame
            .admitted
            .borrow_mut()
            .push_back((normalized.clone(), integer));
    }
    Ok(normalized)
}
/// Consume the next admitted occurrence only when its collector token matches.
/// This is an ordered handoff, not a lookup cache: equal occurrences are retained
/// separately. Direct raw-flag callers without an admission convert once here.
pub(crate) fn parse(raw: &str) -> Result<CommandInteger, KerykeionError> {
    let frame = INTEGER_PARSER.with(|current| current.borrow().clone());
    let admitted = frame.as_ref().and_then(|frame| {
        let mut admitted = frame.admitted.borrow_mut();
        if admitted.front().is_some_and(|(text, _)| text == raw) {
            admitted.pop_front().map(|(_, integer)| integer)
        } else {
            None
        }
    });
    match admitted {
        Some(integer) => Ok(integer),
        None => convert(frame.as_ref(), raw),
    }
}
/// The source argument parser catches these conversion failures only.
pub(crate) fn invalid(error: &KerykeionError) -> bool {
    use kerykeion_core::foundation::error::ErrorKind;
    matches!(
        error.kind(),
        ErrorKind::InvalidConfiguration | ErrorKind::InvalidValue | ErrorKind::InvalidType
    )
}
