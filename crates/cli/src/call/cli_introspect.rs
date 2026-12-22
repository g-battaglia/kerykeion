//! Type coercion and parameter description for `kerykeion call`.
//!
//! This module ports the pure semantics of the pinned `kerykeion-cli` 6.0.3
//! `introspect.py` — [`coerce_scalar`], [`coerce_value`], [`is_csv_scalar`],
//! [`classify`], [`annotation_name`] and [`explain`] — plus the help
//! mechanics of the pinned `parser.py` that are independent of any command
//! table ([`summary_of_doc`], [`command_usage`]). Failures retain their existing
//! [`KerykeionError`] carriers, including ordered aggregate model diagnostics;
//! exit-code and user-facing message projection stay with the CLI adapter.
//!
//! Python compatibility: the pin coerces live `typing` annotations. The port
//! consumes the neutral [`CliAnnotation`] shape instead, so the same rules
//! run without importing the Python package. Annotation *names* render in
//! the canonical `typing` spelling (`List[int]`, `int | None`); whether the
//! source spelled a container `list[int]` or `List[int]` is a property of
//! the factory signature. This module coerces `--param` strings, classifies
//! parameters and builds the `--explain` description.
//!
//! Documented adaptations (each pinned by the reference battery, none
//! silent):
//!
//! - Python `int` is arbitrary precision; [`CoercedValue::Int`] is an `i64`.
//!   Integer/scalar annotations reject values outside this capacity without
//!   converting to float. Python bindings retain arbitrary-precision integers.
//! - Python `float()` uses the interpreter's string grammar; the typed port
//!   accepts Unicode decimal / `inf` / `infinity` / `nan`
//!   (case-insensitive, optional sign, underscores only between digits —
//!   `1e_5` fails here exactly as under CPython) and reports the pinned
//!   failure text otherwise.
//! - `datetime` / `date` accept the extended calendar shapes
//!   (`YYYY-MM-DD`, `T` or space separator, optional seconds / fraction /
//!   numeric offset); week dates, ordinal dates and other `fromisoformat`
//!   shapes report the pinned garbage-input text. A syntactically valid but
//!   calendrically impossible value (month 13, February 30) reports the
//!   same generic text where the pin reports the specific CPython range
//!   message.
//! - The bracket probe for sequence input uses strict JSON (like
//!   `json.loads` for the pinned shapes, but without its `NaN` /
//!   `Infinity` extensions); such literals stay on the CSV arm.
//! - Set results are sorted by their canonical rendering (Python sets are
//!   unordered; the reference normalises the same way), and mapping results
//!   are key-sorted (the pin preserves JSON insertion order).
//! - The pin validates JSON-sequence elements and model documents through
//!   pydantic, whose failure texts embed the installed pydantic version.
//!   The port validates elements with the same [`coerce_value`] rules and
//!   reports stable texts. Canonical subjects and single/dual chart documents
//!   reuse their existing schema readers before union selection; other model
//!   schemas remain with their existing consumers. Invalid subject diagnostics
//!   retain the original JSON dictionary order; typed success values retain
//!   their existing representation without model serialization. Known mutable
//!   subject models cannot become set or frozenset members.
//! - Case folding uses Unicode lowercase (the pinned words are ASCII, so
//!   the battery coincides).
//! - The variadic `tuple[X, ...]` shape renders the canonical `Tuple[...]`
//!   where the pin renders the source spelling `tuple[X, ...]` (proven on
//!   the pin; the reference naming battery pins no variadic name, and live
//!   tables keep the verbatim spelling — see [`annotation_name`]).
//!
//! A proven contained find: the pin's `UNSUPPORTED` classification string is
//! defined but never produced by `_classify` (no call site reads it either);
//! it is ported as a constant so the surface matches, documented as
//! defined-never-used.
//!
//! Another proven contained find: `parser._unwrap` strips `Optional`
//! *after* reading the `Annotated` metadata, so `Optional[Annotated[T,
//! Opt(...)]]` keeps the bare `Annotated` base with no metadata (and
//! `add_command` would reject the parameter), while
//! `Annotated[Optional[T], Opt(...)]` strips to `T` with metadata intact.
//! The reference pins both arms; CLI signatures always use the second
//! shape.
//!
//! Reference: `validation/references/reference-cli-introspect/cases.json`, dumped by
//! `tools/reference/dump_cli_introspect_reference.py` from the real pinned
//! `introspect.py` and `parser.py` (`git show <pin>`, stdlib + pydantic
//! only, no backend / `kerykeion` import) over synthetic annotations.
//!
//! # Examples
//!
//! ```rust
//! use kerykeion_cli::call::cli_introspect::{CliAnnotation, CoercedValue, coerce_value, classify, ParamClass};
//!
//! assert_eq!(coerce_value(&CliAnnotation::Int, "42").expect("valid"), CoercedValue::Int(42));
//! assert_eq!(classify(&CliAnnotation::Int), ParamClass::Cli);
//! assert!(coerce_value(&CliAnnotation::Int, "abc").is_err());
//! ```

use std::collections::BTreeMap;
use std::path::Path;

use chrono::{DateTime, NaiveDate, NaiveDateTime};
use serde_json::Value;

use crate::call::cli_hints::close_matches;
use crate::call::cli_targets::ParamKind;
use crate::call::cli_validation::py_repr;
use kerykeion_core::foundation::error::{KerykeionError, Result};
pub use kerykeion_core::foundation::numbers::number_text::{
    IntegerParseError, parse_integer_checked, parse_py_float,
};

/// The `cli` classification: the parameter is parsed from `--param key=value`.
pub const CLI: &str = "cli";
/// The `json-only` classification: the parameter needs `--param key='{...}'`
/// JSON (mappings, models, non-scalar unions).
pub const JSON_ONLY: &str = "json-only";
/// The `subject` classification: the parameter is bound from `-s` / `-S`,
/// never parsed.
pub const SUBJECT: &str = "subject";
/// Defined by the pin but never produced by `_classify` (no pinned producer).
pub const UNSUPPORTED: &str = "unsupported";

/// How `--explain` classifies one parameter (the pin's `cli` / `json-only` /
/// `subject` strings; `unsupported` has no pinned producer).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ParamClass {
    /// Parsed from `--param key=value` ([`CLI`]).
    Cli,
    /// Needs `--param key='{...}'` JSON or a JSON-file path ([`JSON_ONLY`]).
    JsonOnly,
    /// Bound from `-s` / `-S` ([`SUBJECT`]).
    Subject,
}

impl ParamClass {
    /// The pinned classification string.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Cli => CLI,
            Self::JsonOnly => JSON_ONLY,
            Self::Subject => SUBJECT,
        }
    }
}

/// One `Literal[...]` member (the pin drops `type` members such as classes
/// from the choice list; `None` survives the filter but never matches).
#[derive(Debug, Clone, PartialEq)]
pub enum LiteralChoice {
    /// A string member (the only kind that can match by identity).
    Str(String),
    /// An integer member: `type(member)(raw)` must round-trip exactly.
    Int(i64),
    /// A float member: parsed and compared with `==` (`NaN` never matches).
    Float(f64),
    /// A boolean member: matched through the `true`/`yes`/`1` grammar.
    Bool(bool),
    /// A `None` member: listed in miss texts, never matched.
    Null,
}

impl LiteralChoice {
    /// The Python `str(member)` spelling used for hint candidates.
    fn display(&self) -> String {
        match self {
            Self::Str(text) => text.clone(),
            Self::Int(value) => value.to_string(),
            Self::Float(value) => py_float_repr(*value),
            Self::Bool(true) => "True".to_owned(),
            Self::Bool(false) => "False".to_owned(),
            Self::Null => "None".to_owned(),
        }
    }

    /// The Python `repr(member)` spelling used in miss texts.
    fn render(&self) -> String {
        match self {
            Self::Str(text) => py_repr(text),
            Self::Null => "None".to_owned(),
            Self::Bool(_) | Self::Int(_) | Self::Float(_) => self.display(),
        }
    }
}

/// A neutral `introspect` annotation shape.
///
/// This mirrors the `typing` forms the pin branches on. Container spellings
/// (`list` vs `List`) are normalised to the canonical `typing` rendering by
/// [`annotation_name`]; the exact source spelling stays with the later
/// signature-mapping slice.
#[derive(Debug, Clone, PartialEq)]
pub enum CliAnnotation {
    /// `inspect.Parameter.empty` (no annotation): scalar coercion,
    /// `cli` classification (but *not* a CSV scalar).
    Empty,
    /// `typing.Any`: scalar coercion, `cli`, and a CSV scalar.
    Any,
    /// `bool`.
    Bool,
    /// `int`.
    Int,
    /// `float`.
    Float,
    /// `str`.
    Str,
    /// `datetime.datetime`.
    Datetime,
    /// `datetime.date`.
    Date,
    /// `Literal[...]` (type members already filtered out).
    Literal(Vec<LiteralChoice>),
    /// `Optional[X]` / `X | None`: a single non-`None` arm.
    Optional(Box<CliAnnotation>),
    /// `Union[X, Y, ...]`: two or more non-`None` arms, no `None` arm.
    Union(Vec<CliAnnotation>),
    /// `Union[X, Y, None]`: two or more non-`None` arms plus a `None` arm.
    NullableUnion(Vec<CliAnnotation>),
    /// `list[X]` / `List[X]`.
    List(Box<CliAnnotation>),
    /// `set[X]` / `Set[X]`.
    Set(Box<CliAnnotation>),
    /// `frozenset[X]` / `FrozenSet[X]`.
    FrozenSet(Box<CliAnnotation>),
    /// `tuple[A, B, ...]` / `Tuple[...]`; `variadic` is the `tuple[X, ...]`
    /// shape, whose items stay raw strings like the pin.
    Tuple {
        /// Fixed item annotations (empty when `variadic`).
        args: Vec<CliAnnotation>,
        /// Whether this is the `tuple[X, ...]` shape.
        variadic: bool,
    },
    /// `Sequence[X]` / `MutableSequence[X]` / `Iterable[X]` /
    /// `Collection[X]`: the abstract origins the pin instantiates as a list.
    Sequence(Box<CliAnnotation>),
    /// Bare `dict` (renders `dict`).
    Dict,
    /// `Dict[K, V]` (renders `Dict[K, V]`; subscripts are ignored when
    /// coercing, like the pin).
    DictOf(Box<CliAnnotation>, Box<CliAnnotation>),
    /// `Mapping[K, V]` (renders `Mapping[K, V]`; subscripts are ignored
    /// when coercing, like the pin).
    MappingOf(Box<CliAnnotation>, Box<CliAnnotation>),
    /// A pydantic model by class name (the JSON-file arm).
    Model(String),
    /// `AstrologicalSubjectModel`, directly or as a union arm: `subject`
    /// classification; coercion follows the model arm (the pin sees a
    /// `BaseModel` subclass), although `call.py` binds subjects from `-s` /
    /// `-S` and never parses them.
    Subject,
    /// Any other structural annotation: coercion falls through to the raw
    /// string, classification is `json-only`.
    Custom(String),
}

/// A coerced `--param` value.
///
/// Datetimes keep their normalized ISO spelling (naive shapes as wall time,
/// aware shapes with their numeric offset); mapping keys are sorted.
/// Model documents carry the parsed JSON. Most model schemas remain a
/// separate consumer boundary; canonical subject and single/dual chart
/// declarations validate through their existing readers before union selection.
#[derive(Debug, Clone, PartialEq)]
pub enum CoercedValue {
    /// A boolean.
    Bool(bool),
    /// An exact native i64 integer; larger values fail with a capacity diagnostic.
    Int(i64),
    /// A floating-point number (including `NaN` / infinities).
    Float(f64),
    /// A plain string (including the unknown-annotation fallthrough).
    Str(String),
    /// An explicit `none` / `null` on a nullable union.
    Null,
    /// A list (`list` / abstract-sequence input).
    List(Vec<CoercedValue>),
    /// A set, sorted by canonical rendering (Python sets are unordered).
    Set(Vec<CoercedValue>),
    /// A frozenset, sorted by canonical rendering like [`Self::Set`].
    FrozenSet(Vec<CoercedValue>),
    /// A tuple (fixed-shape items, or raw strings for the variadic shape).
    Tuple(Vec<CoercedValue>),
    /// A mapping: parsed JSON object with sorted keys (no per-value
    /// validation, like the pin).
    Map(BTreeMap<String, Value>),
    /// A JSON value carried through the JSON-sequence arm for a
    /// model-typed item for the caller's schema validation.
    Json(Value),
    /// A naive datetime as normalized `YYYY-MM-DDTHH:MM:SS[.ffffff]`.
    Datetime(String),
    /// A calendar date as `YYYY-MM-DD`.
    Date(String),
    /// An aware datetime as normalized `YYYY-MM-DDTHH:MM:SS[.ffffff]±HH:MM`.
    AwareDatetime(String),
    /// A declaration-selected stored model whose direct or nested plain integer
    /// distribution or firdaria metadata retains arbitrary precision. Validation precedes this transport; it is
    /// never selected by catching a typed-capacity error. Public typed model
    /// structs and integer CLI parameters keep their existing domains.
    RawModelDocument {
        /// Canonical class name, also used by the actual consuming owner.
        model: String,
        /// Validated original document, preserving strings and raw integer tokens.
        /// The consuming context or checked typed operation owns its projection.
        json: kerykeion_core::foundation::json::Value,
    },
    /// A model JSON document read from a file path. Canonical subjects and
    /// single/dual charts validate at coercion; other schemas retain their owner.
    ModelDocument {
        /// The model class name.
        model: String,
        /// The parsed document.
        json: Value,
    },
}

impl CoercedValue {
    /// A canonical rendering used to sort set items deterministically.
    fn sort_key(&self) -> String {
        match self {
            Self::Bool(value) => format!("bool:{value}"),
            Self::Int(value) => format!("int:{value}"),
            Self::Float(value) => format!("float:{}", py_float_repr(*value)),
            Self::Str(text) => format!("str:{text}"),
            Self::Null => "null:".to_owned(),
            Self::List(items) => format!(
                "list:[{}]",
                items
                    .iter()
                    .map(Self::sort_key)
                    .collect::<Vec<_>>()
                    .join(",")
            ),
            Self::Set(items) => format!(
                "set:[{}]",
                items
                    .iter()
                    .map(Self::sort_key)
                    .collect::<Vec<_>>()
                    .join(",")
            ),
            Self::FrozenSet(items) => format!(
                "frozenset:[{}]",
                items
                    .iter()
                    .map(Self::sort_key)
                    .collect::<Vec<_>>()
                    .join(",")
            ),
            Self::Tuple(items) => format!(
                "tuple:[{}]",
                items
                    .iter()
                    .map(Self::sort_key)
                    .collect::<Vec<_>>()
                    .join(",")
            ),
            Self::Map(map) => format!(
                "map:[{}]",
                map.iter()
                    .map(|(key, value)| format!("{key}={}", json_compact(value)))
                    .collect::<Vec<_>>()
                    .join(",")
            ),
            Self::Json(value) => format!("json:{}", json_compact(value)),
            Self::Datetime(text) => format!("datetime:{text}"),
            Self::Date(text) => format!("date:{text}"),
            Self::AwareDatetime(text) => format!("aware:{text}"),
            Self::ModelDocument { model, json } => {
                format!("model:{model}:{}", json_compact(json))
            }
            Self::RawModelDocument { model, json } => format!("raw-model:{model}:{json:?}"),
        }
    }
}

/// The compact JSON spelling of one value (object keys sorted).
fn json_compact(value: &Value) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| "null".to_owned())
}

/// Whether `raw` spells an explicit null on a nullable union (the pin's
/// `raw.lower() in {"none", "null"}`).
fn is_none_word(raw: &str) -> bool {
    matches!(raw.to_lowercase().as_str(), "none" | "null")
}

/// Test numeric Literal membership with the shared checked decimal grammar.
/// Out-of-capacity integers cannot equal a declared native i64 Literal member.
fn parse_py_int(raw: &str) -> Option<i64> {
    parse_integer_checked(raw).ok()
}

/// The Python `repr(float)` spelling: shortest round-trip with `.0` kept on
/// integral values (non-finite values render `inf` / `-inf` / `nan`).
fn py_float_repr(value: f64) -> String {
    if value.is_nan() {
        return "nan".to_owned();
    }
    if value.is_infinite() {
        return if value.is_sign_negative() {
            "-inf".to_owned()
        } else {
            "inf".to_owned()
        };
    }
    if value.fract() == 0.0 {
        format!("{value:.1}")
    } else {
        format!("{value}")
    }
}

/// Best-effort scalar coercion: `true` / `false`, `none` / `null`, integer,
/// float, else the string (shared with `--set`).
///
/// The pin lowercases without stripping, while `int()` / `float()` strip
/// surrounding whitespace themselves; the port keeps the same order, so
/// `" true "` stays a string.
///
/// # Errors
///
/// Valid decimal integers outside i64 fail explicitly; they never become floats.
/// Python bindings keep their current arbitrary-precision integer primitive.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_introspect::{CoercedValue, coerce_scalar};
///
/// assert_eq!(coerce_scalar("true"), Ok(CoercedValue::Bool(true)));
/// assert_eq!(coerce_scalar("none"), Ok(CoercedValue::Null));
/// assert_eq!(coerce_scalar("42"), Ok(CoercedValue::Int(42)));
/// assert_eq!(coerce_scalar("hello"), Ok(CoercedValue::Str("hello".to_owned())));
/// ```
pub fn coerce_scalar(raw: &str) -> Result<CoercedValue> {
    match raw.to_lowercase().as_str() {
        "true" => return Ok(CoercedValue::Bool(true)),
        "false" => return Ok(CoercedValue::Bool(false)),
        "none" | "null" => return Ok(CoercedValue::Null),
        _ => {}
    }
    match parse_integer_checked(raw) {
        Ok(value) => return Ok(CoercedValue::Int(value)),
        Err(IntegerParseError::Capacity) => return coerce_int(raw),
        Err(IntegerParseError::Syntax) => {}
    }
    if let Some(value) = parse_py_float(raw) {
        return Ok(CoercedValue::Float(value));
    }
    Ok(CoercedValue::Str(raw.to_owned()))
}

/// The `true` / `yes` / `1` and `false` / `no` / `0` grammars (matched
/// lowercased, never stripped: `" true "` is not a boolean, like the pin).
fn coerce_bool_inner(raw: &str) -> Option<bool> {
    match raw.to_lowercase().as_str() {
        "true" | "yes" | "1" => Some(true),
        "false" | "no" | "0" => Some(false),
        _ => None,
    }
}

/// Coerce `raw` to `bool`, or the pinned miss text.
///
/// # Errors
///
/// Returns [`KerykeionError::InvalidConfiguration`] with the verbatim
/// pinned text when `raw` is outside both grammars.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_introspect::coerce_bool;
///
/// assert_eq!(coerce_bool("yes"), Ok(true));
/// assert!(coerce_bool("maybe").is_err());
/// ```
pub fn coerce_bool(raw: &str) -> Result<bool> {
    coerce_bool_inner(raw).ok_or_else(|| {
        KerykeionError::InvalidConfiguration(format!(
            "{} is not a boolean; use true/false.",
            py_repr(raw)
        ))
    })
}

/// A `Literal[...]` member by value *and* type: `"1"` reaches `Literal[1]`
/// as an integer, while `True` and `1` do not collide (evaluation order
/// follows the choice list, like the pin).
fn coerce_literal_inner(choices: &[LiteralChoice], raw: &str) -> Option<CoercedValue> {
    if choices
        .iter()
        .any(|choice| matches!(choice, LiteralChoice::Str(text) if text == raw))
    {
        return Some(CoercedValue::Str(raw.to_owned()));
    }
    for choice in choices {
        match choice {
            LiteralChoice::Str(_) | LiteralChoice::Null => {}
            LiteralChoice::Bool(expected) => {
                if coerce_bool_inner(raw) == Some(*expected) {
                    return Some(CoercedValue::Bool(*expected));
                }
            }
            LiteralChoice::Int(expected) => {
                if parse_py_int(raw) == Some(*expected) {
                    return Some(CoercedValue::Int(*expected));
                }
            }
            LiteralChoice::Float(expected) => {
                if let Some(value) = parse_py_float(raw)
                    && value == *expected
                {
                    return Some(CoercedValue::Float(*expected));
                }
            }
        }
    }
    None
}

/// Coerce `raw` to one of `choices`, or the pinned miss text with the
/// `difflib` hint suffix over the stringified choices (`n=1`,
/// `cutoff=0.6`, via [`close_matches`]).
///
/// # Errors
///
/// Returns [`KerykeionError::InvalidConfiguration`] with the verbatim
/// pinned text when no member accepts `raw`.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_introspect::{LiteralChoice, coerce_literal};
///
/// let choices = vec![LiteralChoice::Str("tropical".to_owned()), LiteralChoice::Str("sidereal".to_owned())];
/// assert!(coerce_literal(&choices, "tropical").is_ok());
/// assert!(coerce_literal(&choices, "zzz").is_err());
/// ```
pub fn coerce_literal(choices: &[LiteralChoice], raw: &str) -> Result<CoercedValue> {
    if let Some(value) = coerce_literal_inner(choices, raw) {
        return Ok(value);
    }
    let rendered: Vec<String> = choices.iter().map(LiteralChoice::render).collect();
    let candidates: Vec<String> = choices.iter().map(LiteralChoice::display).collect();
    let hint = match close_matches(raw, &candidates, 1, 0.6).first() {
        Some(suggestion) => format!(" (did you mean {}?)", py_repr(suggestion)),
        None => String::new(),
    };
    Err(KerykeionError::InvalidConfiguration(format!(
        "{} is not a valid choice; choose from [{}]{hint}",
        py_repr(raw),
        rendered.join(", ")
    )))
}

/// Render a civil datetime without offset (`YYYY-MM-DDTHH:MM:SS` with a
/// trimmed fractional part, like the pin's default `isoformat`).
fn render_naive(moment: &NaiveDateTime) -> String {
    let nanos = moment.and_utc().timestamp_subsec_nanos();
    if nanos == 0 {
        moment.format("%Y-%m-%dT%H:%M:%S").to_string()
    } else if nanos.is_multiple_of(1000) {
        format!("{}.{:06}", moment.format("%Y-%m-%dT%H:%M:%S"), nanos / 1000)
    } else {
        format!("{}.{:09}", moment.format("%Y-%m-%dT%H:%M:%S"), nanos)
    }
}

/// Parse the supported `datetime.fromisoformat` calendar shapes: a calendar
/// date with a `T` / space separator plus optional seconds, fraction and
/// numeric offset, or a bare calendar date (midnight).
fn parse_py_datetime(raw: &str) -> Option<CoercedValue> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Ok(aware) = DateTime::parse_from_rfc3339(trimmed) {
        let offset = aware.offset().local_minus_utc();
        let sign = if offset < 0 { '-' } else { '+' };
        let absolute = offset.abs();
        let rendered = format!(
            "{}{sign}{:02}:{:02}",
            render_naive(&aware.naive_local()),
            absolute / 3600,
            (absolute % 3600) / 60
        );
        return Some(CoercedValue::AwareDatetime(rendered));
    }
    for format in [
        "%Y-%m-%dT%H:%M:%S%.f",
        "%Y-%m-%dT%H:%M",
        "%Y-%m-%d %H:%M:%S%.f",
        "%Y-%m-%d %H:%M",
    ] {
        if let Ok(moment) = NaiveDateTime::parse_from_str(trimmed, format) {
            return Some(CoercedValue::Datetime(render_naive(&moment)));
        }
    }
    if let Ok(day) = NaiveDate::parse_from_str(trimmed, "%Y-%m-%d") {
        return Some(CoercedValue::Datetime(format!(
            "{}T00:00:00",
            day.format("%Y-%m-%d")
        )));
    }
    None
}

/// Parse the supported `date.fromisoformat` shape (`YYYY-MM-DD`, real
/// calendar validity).
fn parse_py_date(raw: &str) -> Option<CoercedValue> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    NaiveDate::parse_from_str(trimmed, "%Y-%m-%d")
        .ok()
        .map(|day| CoercedValue::Date(day.format("%Y-%m-%d").to_string()))
}

/// The pinned garbage-input text for both temporal parsers.
fn invalid_isoformat(raw: &str) -> KerykeionError {
    KerykeionError::InvalidConfiguration(format!("Invalid isoformat string: {}", py_repr(raw)))
}

/// Coerce the CLI string `raw` to `annotation`; a clearly wrong value
/// raises [`KerykeionError::InvalidConfiguration`] with the pinned text.
///
/// Unknown structural types fall through to the raw string — the library
/// then validates it, which is the safest default. See the module docs for
/// the documented adaptations (integer width, float/datetime grammars,
/// strict-JSON probe, set/map ordering, pydantic-version texts, model
/// schema validation).
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_introspect::{CliAnnotation, CoercedValue, coerce_value};
///
/// assert_eq!(
///     coerce_value(&CliAnnotation::Int, "42").expect("valid"),
///     CoercedValue::Int(42)
/// );
/// assert_eq!(
///     coerce_value(&CliAnnotation::Str, "x").expect("valid"),
///     CoercedValue::Str("x".to_owned())
/// );
/// ```
pub fn coerce_value(annotation: &CliAnnotation, raw: &str) -> Result<CoercedValue> {
    coerce_value_with_reader(annotation, raw, &|path| std::fs::read_to_string(path))
}

/// Coerce through the same rules using a caller-selected model-file reader.
/// Nullable, union, sequence and tuple recursion retain this reader unchanged.
/// Model paths still pass the existing host is_file check before any read;
/// non-model values never invoke it. Reader failures keep their original path
/// and IO message, and never fall back to the host file contents. JSON parsing
/// stays shared. Canonical subject and single/dual chart schemas validate before
/// union selection; other model-schema boundaries retain their existing consumers.
pub fn coerce_value_with_reader(
    annotation: &CliAnnotation,
    raw: &str,
    read_file: &dyn Fn(&Path) -> std::io::Result<String>,
) -> Result<CoercedValue> {
    if is_nullable(annotation) && is_none_word(raw) {
        return Ok(CoercedValue::Null);
    }
    let annotation = strip_optional(annotation);
    match annotation {
        CliAnnotation::Empty | CliAnnotation::Any => coerce_scalar(raw),
        CliAnnotation::Union(arms) | CliAnnotation::NullableUnion(arms) => {
            let mut capacity_error = None;
            for arm in &arms {
                // A representation limit is not a Source conversion miss: do
                // not advance to a float/string arm after a valid integer.
                if matches!(
                    strip_optional(arm),
                    CliAnnotation::Int | CliAnnotation::Any | CliAnnotation::Empty
                ) && parse_integer_checked(raw) == Err(IntegerParseError::Capacity)
                {
                    return coerce_int(raw);
                }
                match coerce_value_with_reader(arm, raw, read_file) {
                    Ok(value) => return Ok(value),
                    Err(error)
                        if kerykeion_core::foundation::model_validation::document::is_integer_capacity(
                            &error,
                        ) =>
                    {
                        // A later model arm can still accept the same document.
                        // Retain the checked limit only when every arm fails.
                        capacity_error.get_or_insert(error);
                    }
                    Err(_) => {}
                }
            }
            if let Some(error) = capacity_error {
                return Err(error);
            }
            let names: Vec<String> = arms.iter().map(annotation_name).collect();
            let rendered: Vec<String> = names.iter().map(|name| py_repr(name)).collect();
            Err(KerykeionError::InvalidConfiguration(format!(
                "{} matches none of [{}]",
                py_repr(raw),
                rendered.join(", ")
            )))
        }
        CliAnnotation::Literal(choices) => coerce_literal(&choices, raw),
        CliAnnotation::Bool => coerce_bool(raw).map(CoercedValue::Bool),
        CliAnnotation::Int => coerce_int(raw),
        CliAnnotation::Float => parse_py_float(raw).map(CoercedValue::Float).ok_or_else(|| {
            KerykeionError::InvalidConfiguration(format!(
                "could not convert string to float: {}",
                py_repr(raw)
            ))
        }),
        CliAnnotation::Str => Ok(CoercedValue::Str(raw.to_owned())),
        CliAnnotation::Datetime => parse_py_datetime(raw).ok_or_else(|| invalid_isoformat(raw)),
        CliAnnotation::Date => parse_py_date(raw).ok_or_else(|| invalid_isoformat(raw)),
        CliAnnotation::List(inner) | CliAnnotation::Sequence(inner) => {
            coerce_sequence(SequenceKind::List, &inner, raw, read_file)
        }
        CliAnnotation::Set(inner) => coerce_sequence(SequenceKind::Set, &inner, raw, read_file),
        CliAnnotation::FrozenSet(inner) => {
            coerce_sequence(SequenceKind::FrozenSet, &inner, raw, read_file)
        }
        CliAnnotation::Tuple { args, variadic } => coerce_tuple(&args, variadic, raw, read_file),
        CliAnnotation::Dict | CliAnnotation::DictOf(_, _) | CliAnnotation::MappingOf(_, _) => {
            coerce_mapping(raw)
        }
        CliAnnotation::Model(name) => coerce_model(&name, raw, read_file),
        CliAnnotation::Subject => coerce_model("AstrologicalSubjectModel", raw, read_file),
        CliAnnotation::Custom(_) => Ok(CoercedValue::Str(raw.to_owned())),
        CliAnnotation::Optional(_) => unreachable_optional_branch(),
    }
}

/// Coerce an explicit integer annotation with the shared decimal grammar.
/// Valid values outside i64 fail with an explicit native capacity diagnostic;
/// malformed integers retain the interpreter's invalid-literal wording.
fn coerce_int(raw: &str) -> Result<CoercedValue> {
    match parse_integer_checked(raw) {
        Ok(value) => Ok(CoercedValue::Int(value)),
        Err(IntegerParseError::Capacity) => Err(KerykeionError::InvalidConfiguration(format!(
            "integer outside native i64 capacity: {}",
            py_repr(raw)
        ))),
        Err(IntegerParseError::Syntax) => Err(KerykeionError::InvalidConfiguration(format!(
            "invalid literal for int() with base 10: {}",
            py_repr(raw)
        ))),
    }
}

/// `Optional` is stripped before dispatch, so reaching this arm would mean
/// [`strip_optional`] failed to strip; it cannot happen.
fn unreachable_optional_branch() -> Result<CoercedValue> {
    debug_assert!(false, "Optional must be stripped before dispatch");
    Err(KerykeionError::InvalidConfiguration(
        "internal error: unstripped Optional annotation".to_owned(),
    ))
}

/// Whether the annotation carries a `None` arm that recognises an explicit
/// null (`Optional[X]` or a nullable union).
fn is_nullable(annotation: &CliAnnotation) -> bool {
    matches!(
        annotation,
        CliAnnotation::Optional(_) | CliAnnotation::NullableUnion(_)
    )
}

/// The pin's `_strip_optional`: a single non-`None` arm unwraps, anything
/// else (including multi-arm unions with `None`) is returned as-is.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_introspect::{CliAnnotation, annotation_name, strip_optional};
///
/// let optional = CliAnnotation::Optional(Box::new(CliAnnotation::Int));
/// assert_eq!(annotation_name(&strip_optional(&optional)), "int");
/// ```
#[must_use]
pub fn strip_optional(annotation: &CliAnnotation) -> CliAnnotation {
    match annotation {
        CliAnnotation::Optional(inner) => strip_optional(inner),
        _ => annotation.clone(),
    }
}

/// Which constructor the CSV sequence arm instantiates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SequenceKind {
    /// `list` / abstract origins (the pin instantiates them as a list).
    List,
    /// `set`.
    Set,
    /// `frozenset`.
    FrozenSet,
}

/// Coerce `raw` to a sequence: the CSV arm for scalar items, the JSON arm
/// otherwise (with the `[`-prefix probe that promotes scalar CSV input to
/// JSON when it parses, like the pin).
fn coerce_sequence(
    kind: SequenceKind,
    inner: &CliAnnotation,
    raw: &str,
    read_file: &dyn Fn(&Path) -> std::io::Result<String>,
) -> Result<CoercedValue> {
    let mut use_json = !is_csv_scalar(inner);
    if !use_json && raw.trim_start().starts_with('[') && serde_json::from_str::<Value>(raw).is_ok()
    {
        use_json = true;
    }
    if use_json {
        return coerce_json_sequence(kind, inner, raw, read_file);
    }
    let mut items = Vec::new();
    for part in raw.split(',') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        items.push(coerce_value_with_reader(inner, part, read_file)?);
    }
    Ok(match kind {
        SequenceKind::List => CoercedValue::List(items),
        SequenceKind::Set => CoercedValue::Set(sorted_unique_items(items)),
        SequenceKind::FrozenSet => CoercedValue::FrozenSet(sorted_unique_items(items)),
    })
}

/// Sort set items by canonical rendering and drop duplicates (Python sets
/// are unordered collections; the reference normalises the same way).
fn sorted_unique_items(mut items: Vec<CoercedValue>) -> Vec<CoercedValue> {
    items.sort_by_key(CoercedValue::sort_key);
    items.dedup_by(|right, left| left.sort_key() == right.sort_key());
    items
}

/// Coerce `raw` through the JSON sequence arm: `raw` must parse as JSON and
/// hold an array; scalar / literal / temporal items validate through
/// [`coerce_value`]. Canonical subject/chart items reuse their existing schema
/// owners before retaining raw JSON. Chart-setting TypedDict items validate
/// their declared fields at this same stage. Neutral field errors gain the item
/// index and aggregate across every rejected model item before returning the
/// outer schema title. Other errors keep their original carrier and priority,
/// including checked native capacity failures. Successful values retain raw JSON.
/// After successful element admission, sets/frozensets reject the canonical
/// mutable point and subject declarations before insertion, retaining one ordinary
/// error per input item. Their existing declaration metadata supplies the schema title;
/// unknown custom model hashability is not inferred. Lists and scalar collection
/// construction remain unchanged, with no second model validator or hash engine.
fn coerce_json_sequence(
    kind: SequenceKind,
    inner: &CliAnnotation,
    raw: &str,
    read_file: &dyn Fn(&Path) -> std::io::Result<String>,
) -> Result<CoercedValue> {
    // Select lossless storage from the declaration, before parsing/projection.
    let stripped = strip_optional(inner);
    let raw_model = if let CliAnnotation::Model(name) = &stripped {
        kerykeion_core::foundation::model_validation::document::raw_model_kind(name)
            .then_some(name.as_str())
    } else {
        None
    };
    let invalid_json = || {
        KerykeionError::InvalidConfiguration(format!(
            "{} is not valid JSON for {}",
            py_repr(raw),
            annotation_name(inner)
        ))
    };
    let ordered: kerykeion_core::foundation::json::Value = if raw_model.is_some() {
        kerykeion_core::foundation::json::decode(raw).map_err(|_| invalid_json())?
    } else {
        serde_json::from_str(raw).map_err(|_| invalid_json())?
    };
    let kerykeion_core::foundation::json::Value::Array(ordered_elements) = &ordered else {
        return Err(KerykeionError::InvalidConfiguration(format!(
            "{} is not valid JSON for {}: expected an array",
            py_repr(raw),
            annotation_name(inner)
        )));
    };
    // Existing typed declarations retain their whole-document capacity boundary.
    let parsed = if raw_model.is_none() {
        Some(
            ordered
                .value()
                .map_err(|error| KerykeionError::InvalidConfiguration(error.to_string()))?,
        )
    } else {
        None
    };
    // Only the known mutable point and subject declarations are covered by this
    // native admission owner; a caller's unknown class may define its own hash.
    let unhashable_model = match (kind, strip_optional(inner)) {
        (SequenceKind::List, _) => None,
        (_, CliAnnotation::Subject) => {
            kerykeion_core::foundation::model_validation::document::model_validation_schema_title(
                "AstrologicalSubjectModel",
            )
        }
        (_, CliAnnotation::Model(name)) => {
            kerykeion_core::foundation::model_validation::document::model_validation_schema_title(
                &name,
            )
        }
        _ => None,
    };
    let mut items = Vec::with_capacity(ordered_elements.len());
    let mut model_errors = Vec::new();
    let mut model_title = None;
    let mut raw_errors = Vec::new();
    for (index, ordered_element) in ordered_elements.iter().enumerate() {
        let element = parsed.as_ref().and_then(|value| value.get(index));
        let result = if let Some(model) = raw_model {
            kerykeion_core::foundation::model_validation::document::raw_model_document(
                model,
                ordered_element,
            )
            .map(|_| CoercedValue::RawModelDocument {
                model: model.into(),
                json: ordered_element.clone(),
            })
            .map_err(model_json_error)
        } else {
            let element = element.ok_or_else(|| {
                KerykeionError::InternalError(
                    "ordered model sequence projection changed shape".into(),
                )
            })?;
            coerce_json_element(inner, element, ordered_element, raw, read_file)
        };
        match result {
            Ok(item) => {
                if let Some(model) = &unhashable_model {
                    model_title.get_or_insert_with(|| model.clone().into());
                    let field = kerykeion_core::foundation::error::ModelFieldError {
                        location: vec![
                            kerykeion_core::foundation::error::ModelErrorLocation::Index(index),
                        ],
                        code: "set_item_not_hashable",
                        message: "Set items should be hashable".into(),
                        input: ordered_element.clone(),
                        ordered_input: Some(std::sync::Arc::new(ordered_element.clone())),
                        context: None,
                    };
                    if raw_model.is_some() {
                        raw_errors.push(field);
                    } else {
                        model_errors.push(kerykeion_core::foundation::error::ModelFieldError {
                            location: field.location,
                            code: field.code,
                            message: field.message,
                            input: element
                                .ok_or_else(|| {
                                    KerykeionError::InternalError(
                                        "typed model sequence operand disappeared".into(),
                                    )
                                })?
                                .clone(),
                            ordered_input: field.ordered_input,
                            context: field.context,
                        });
                    }
                } else {
                    items.push(item);
                }
            }
            Err(KerykeionError::ModelValidationErrors { model, errors }) => {
                model_title.get_or_insert(model);
                for mut field in errors {
                    field.location.insert(
                        0,
                        kerykeion_core::foundation::error::ModelErrorLocation::Index(index),
                    );
                    model_errors.push(field);
                }
            }
            Err(KerykeionError::ModelValidationRawErrors { model, errors }) => {
                model_title.get_or_insert(model);
                for mut field in errors {
                    field.location.insert(
                        0,
                        kerykeion_core::foundation::error::ModelErrorLocation::Index(index),
                    );
                    raw_errors.push(field);
                }
            }
            Err(KerykeionError::ModelValidation { location, message }) => {
                return Err(KerykeionError::ModelValidation {
                    location: if location.is_empty() {
                        index.to_string()
                    } else {
                        format!("{index}.{location}")
                    },
                    message,
                });
            }
            Err(error) => return Err(error),
        }
    }
    if let Some(model) = model_title {
        if raw_model.is_some() {
            return Err(KerykeionError::ModelValidationRawErrors {
                model: sequence_model_validation_title(kind, &model).into(),
                errors: raw_errors,
            });
        }
        return Err(KerykeionError::ModelValidationErrors {
            model: sequence_model_validation_title(kind, &model).into(),
            errors: model_errors,
        });
    }
    Ok(match kind {
        SequenceKind::List => CoercedValue::List(items),
        SequenceKind::Set => CoercedValue::Set(sorted_unique_items(items)),
        SequenceKind::FrozenSet => CoercedValue::FrozenSet(sorted_unique_items(items)),
    })
}

/// Compose a container caption from its model owner's declared schema metadata.
/// Lists, sets and frozensets retain their own title and per-item error order.
/// Subject after-validator labels come from the shared declaration metadata;
/// other schema titles remain opaque values supplied by their existing owner.
/// This performs no validation, model construction, sorting or hashability test.
fn sequence_model_validation_title(kind: SequenceKind, model: &str) -> String {
    let container = match kind {
        SequenceKind::List => "list",
        SequenceKind::Set => "set",
        SequenceKind::FrozenSet => "frozenset",
    };
    let schema =
        kerykeion_core::foundation::model_validation::document::model_validation_schema_title(
            model,
        )
        .unwrap_or_else(|| model.to_owned());
    format!("{container}[{schema}]")
}

/// Coerce one parsed-JSON element: canonical model-typed items validate through
/// the same admission owner as file-backed documents, while retaining raw JSON.
/// Inline strings at model positions are values, never file paths. Other
/// strings run through [`coerce_value`] for their scalar/literal/temporal
/// annotation; numbers and booleans map directly onto matching scalars.
fn coerce_json_element(
    inner: &CliAnnotation,
    element: &Value,
    ordered: &kerykeion_core::foundation::json::Value,
    raw: &str,
    read_file: &dyn Fn(&Path) -> std::io::Result<String>,
) -> Result<CoercedValue> {
    let invalid = || {
        KerykeionError::InvalidConfiguration(format!(
            "{} is not valid JSON for {}",
            py_repr(raw),
            annotation_name(inner)
        ))
    };
    let inner = strip_optional(inner);
    match (&inner, element) {
        (CliAnnotation::Model(_) | CliAnnotation::Subject, _) => {
            let model = if let CliAnnotation::Model(name) = &inner {
                name.as_str()
            } else {
                "AstrologicalSubjectModel"
            };
            kerykeion_core::foundation::model_validation::document::validate_ordered_model_document(
                model, element, ordered,
            )
            .map_err(model_json_error)?;
            Ok(CoercedValue::Json(element.clone()))
        }
        (_, Value::String(text)) => coerce_value_with_reader(&inner, text, read_file),
        (CliAnnotation::Int, Value::Number(number)) => number
            .as_i64()
            .map(CoercedValue::Int)
            .or_else(|| {
                number
                    .as_u64()
                    .and_then(|value| value.try_into().ok())
                    .map(CoercedValue::Int)
            })
            .or_else(|| number.as_f64().map(CoercedValue::Float))
            .ok_or_else(invalid),
        (CliAnnotation::Float, Value::Number(number)) => {
            number.as_f64().map(CoercedValue::Float).ok_or_else(invalid)
        }
        (CliAnnotation::Bool, Value::Bool(value)) => Ok(CoercedValue::Bool(*value)),
        (CliAnnotation::Custom(name), Value::Object(fields))
            if name == "_CelestialPointSetting" =>
        {
            kerykeion_core::configuration::chart_settings::validate_celestial_point_mapping(
                fields,
            )?;
            Ok(CoercedValue::Json(element.clone()))
        }
        (CliAnnotation::Custom(name), Value::Object(fields)) if name == "_ChartAspectSetting" => {
            kerykeion_core::configuration::chart_settings::validate_chart_aspect_mapping(fields)?;
            Ok(CoercedValue::Json(element.clone()))
        }
        // Other structured objects retain parsed JSON for their consuming
        // schema owner. Chart-setting TypedDict fields above validate at
        // argument coercion, before drawer construction and materialization.
        (CliAnnotation::Custom(_), Value::Object(_)) => Ok(CoercedValue::Json(element.clone())),
        _ => Err(invalid()),
    }
}

/// Coerce `raw` to a fixed or variadic tuple. Fixed shapes keep every part
/// (no empty filtering, like the pin) and check arity; the variadic
/// `tuple[X, ...]` shape keeps raw strings without coercion, like the pin.
fn coerce_tuple(
    args: &[CliAnnotation],
    variadic: bool,
    raw: &str,
    read_file: &dyn Fn(&Path) -> std::io::Result<String>,
) -> Result<CoercedValue> {
    let parts: Vec<&str> = raw.split(',').map(str::trim).collect();
    if variadic {
        return Ok(CoercedValue::Tuple(
            parts
                .into_iter()
                .map(|part| CoercedValue::Str(part.to_owned()))
                .collect(),
        ));
    }
    if parts.len() != args.len() {
        return Err(KerykeionError::InvalidConfiguration(format!(
            "expected {} comma-separated values, got {}",
            args.len(),
            parts.len()
        )));
    }
    parts
        .into_iter()
        .zip(args.iter())
        .map(|(part, annotation)| coerce_value_with_reader(annotation, part, read_file))
        .collect::<Result<Vec<_>>>()
        .map(CoercedValue::Tuple)
}

/// Coerce `raw` to a mapping: strict JSON that must hold an object (no
/// per-value validation, like the pin).
fn coerce_mapping(raw: &str) -> Result<CoercedValue> {
    let parsed: Value = serde_json::from_str(raw).map_err(|_| {
        KerykeionError::InvalidConfiguration(format!(
            "{raw} is not valid JSON for a mapping parameter",
            raw = py_repr(raw)
        ))
    })?;
    match parsed {
        Value::Object(map) => Ok(CoercedValue::Map(map.into_iter().collect())),
        other => Err(KerykeionError::InvalidConfiguration(format!(
            "{raw} parsed to a {kind}, not a JSON object",
            raw = py_repr(raw),
            kind = json_type_name(&other)
        ))),
    }
}

/// The Python `type(value).__name__` spelling for a JSON value.
fn json_type_name(value: &Value) -> &'static str {
    match value {
        Value::Null => "NoneType",
        Value::Bool(_) => "bool",
        Value::Number(number) => {
            if number.is_i64() || number.is_u64() {
                "int"
            } else {
                "float"
            }
        }
        Value::String(_) => "str",
        Value::Array(_) => "list",
        Value::Object(_) => "dict",
    }
}

/// Coerce `raw` to a model: the path must exist (verbatim pinned text
/// otherwise); the file is read and parsed as JSON now, schema validation
/// remains with the existing model consumers. Canonical points, subjects and
/// single/dual charts reuse those readers here before union selection, keeping
/// the original raw-path union diagnostic and checked integer-capacity errors. The shared
/// subject object/name boundary retains first-error data; other plain-model
/// Pydantic field-error wording remains outside this finite projection.
fn coerce_model(
    model: &str,
    raw: &str,
    read_file: &dyn Fn(&Path) -> std::io::Result<String>,
) -> Result<CoercedValue> {
    if !Path::new(raw).is_file() {
        return Err(KerykeionError::InvalidConfiguration(format!(
            "parameter of type {model} needs a path to a JSON file (got {raw}); \
             produce one with the matching command and -f json, then pass its path here.",
            raw = py_repr(raw)
        )));
    }
    let text = read_file(Path::new(raw))
        .map_err(|error| KerykeionError::from_io(raw.to_owned(), error.to_string(), error))?;
    if kerykeion_core::foundation::model_validation::document::raw_model_kind(model) {
        let ordered = kerykeion_core::foundation::json::decode(&text).map_err(|_| {
            KerykeionError::InvalidConfiguration(format!(
                "parameter of type {model} at {raw} holds invalid JSON",
                raw = py_repr(raw)
            ))
        })?;
        kerykeion_core::foundation::model_validation::document::raw_model_document(model, &ordered)
            .map_err(model_json_error)?;
        return Ok(CoercedValue::RawModelDocument {
            model: model.into(),
            json: ordered,
        });
    }
    let ordered: kerykeion_core::foundation::json::Value =
        serde_json::from_str(&text).map_err(|_| {
            KerykeionError::InvalidConfiguration(format!(
                "parameter of type {model} at {raw} holds invalid JSON",
                raw = py_repr(raw)
            ))
        })?;
    let json = ordered
        .value()
        .map_err(|error| KerykeionError::InvalidConfiguration(error.to_string()))?;
    kerykeion_core::foundation::model_validation::document::validate_ordered_model_document(
        model, &json, &ordered,
    )
    .map_err(model_json_error)?;
    Ok(CoercedValue::ModelDocument {
        model: model.to_owned(),
        json,
    })
}

/// Select the JSON-validator shape diagnostic from retained model-error codes.
/// Both CLI entry points validate JSON: model files use the declaration's JSON
/// validator and inline model sequences use the annotation's JSON TypeAdapter.
/// The mode applies recursively, so nested shape failures receive the same
/// diagnostic. Locations, inputs, context, order and non-model errors remain
/// unchanged; no diagnostic text is parsed or model constructed again. Direct
/// stored-document bindings retain their separate ordinary-object entry point.
fn model_json_error(mut error: KerykeionError) -> KerykeionError {
    if let KerykeionError::ModelValidationErrors { errors, .. } = &mut error {
        for field in errors {
            if field.code == "model_type" {
                field.message = "Input should be an object".into();
            }
        }
    }
    if let KerykeionError::ModelValidationRawErrors { errors, .. } = &mut error {
        for field in errors {
            if field.code == "model_type" {
                field.message = "Input should be an object".into();
            }
        }
    }
    error
}

/// Whether comma-separated text can represent this sequence element (the
/// pin's `_is_csv_scalar`): scalars, `Any`, literals and all-scalar unions
/// (after `Optional` stripping). `Empty` is not a CSV scalar.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_introspect::{CliAnnotation, is_csv_scalar};
///
/// assert!(is_csv_scalar(&CliAnnotation::Int));
/// assert!(!is_csv_scalar(&CliAnnotation::Empty));
/// ```
#[must_use]
pub fn is_csv_scalar(annotation: &CliAnnotation) -> bool {
    let annotation = strip_optional(annotation);
    match &annotation {
        CliAnnotation::Union(arms) | CliAnnotation::NullableUnion(arms) => {
            arms.iter().all(is_csv_scalar)
        }
        CliAnnotation::Any
        | CliAnnotation::Bool
        | CliAnnotation::Int
        | CliAnnotation::Float
        | CliAnnotation::Str
        | CliAnnotation::Datetime
        | CliAnnotation::Date
        | CliAnnotation::Literal(_) => true,
        _ => false,
    }
}

/// Whether the annotation is a subject binding site: the subject model
/// itself, or a union with it as one arm (the pin's `_is_subject`).
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_introspect::{CliAnnotation, is_subject};
///
/// assert!(is_subject(&CliAnnotation::Subject));
/// assert!(!is_subject(&CliAnnotation::Int));
/// ```
#[must_use]
pub fn is_subject(annotation: &CliAnnotation) -> bool {
    match annotation {
        CliAnnotation::Subject => true,
        CliAnnotation::Optional(inner) => is_subject(inner),
        CliAnnotation::Union(arms) | CliAnnotation::NullableUnion(arms) => {
            arms.iter().any(is_subject)
        }
        _ => false,
    }
}

/// Whether the annotation is one of the pin's `_SCALARS` (or a literal
/// arm) for union classification.
fn is_classify_scalar(annotation: &CliAnnotation) -> bool {
    matches!(
        annotation,
        CliAnnotation::Bool
            | CliAnnotation::Int
            | CliAnnotation::Float
            | CliAnnotation::Str
            | CliAnnotation::Datetime
            | CliAnnotation::Date
            | CliAnnotation::Literal(_)
    )
}

/// Classify a parameter for `--explain` (the pin's `_classify`):
/// `subject` for the subject model (directly or as a union arm),
/// `json-only` for models, mappings, custom annotations and unions with a
/// non-scalar arm, `cli` for everything else (including `Empty` / `Any`
/// and every sequence shape).
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_introspect::{CliAnnotation, ParamClass, classify};
///
/// assert_eq!(classify(&CliAnnotation::Subject), ParamClass::Subject);
/// ```
#[must_use]
pub fn classify(annotation: &CliAnnotation) -> ParamClass {
    let annotation = strip_optional(annotation);
    if matches!(annotation, CliAnnotation::Empty | CliAnnotation::Any) {
        return ParamClass::Cli;
    }
    if is_subject(&annotation) {
        return ParamClass::Subject;
    }
    if matches!(annotation, CliAnnotation::Model(_)) {
        return ParamClass::JsonOnly;
    }
    if let CliAnnotation::Union(arms) | CliAnnotation::NullableUnion(arms) = &annotation {
        if arms.iter().all(is_classify_scalar) {
            return ParamClass::Cli;
        }
        return ParamClass::JsonOnly;
    }
    if is_classify_scalar(&annotation) {
        return ParamClass::Cli;
    }
    match &annotation {
        CliAnnotation::List(_)
        | CliAnnotation::Set(_)
        | CliAnnotation::FrozenSet(_)
        | CliAnnotation::Tuple { .. }
        | CliAnnotation::Sequence(_) => ParamClass::Cli,
        _ => ParamClass::JsonOnly,
    }
}

/// Format a neutral annotation label: `any` for `Empty`, class names for
/// plain types, and structural spellings for generic aliases. Neutral model
/// names remain bare; the generated public CLI parameter tables retain their
/// canonical module-qualified union spellings in `ParamSpec::verbatim_annotation`.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_introspect::{CliAnnotation, annotation_name};
///
/// assert_eq!(annotation_name(&CliAnnotation::Int), "int");
/// ```
#[must_use]
pub fn annotation_name(annotation: &CliAnnotation) -> String {
    match annotation {
        CliAnnotation::Empty => "any".to_owned(),
        CliAnnotation::Any => "Any".to_owned(),
        CliAnnotation::Bool => "bool".to_owned(),
        CliAnnotation::Int => "int".to_owned(),
        CliAnnotation::Float => "float".to_owned(),
        CliAnnotation::Str => "str".to_owned(),
        CliAnnotation::Datetime => "datetime".to_owned(),
        CliAnnotation::Date => "date".to_owned(),
        CliAnnotation::Literal(choices) => {
            let rendered: Vec<String> = choices.iter().map(LiteralChoice::render).collect();
            format!("Literal[{}]", rendered.join(", "))
        }
        CliAnnotation::Optional(inner) => format!("{} | None", annotation_name(inner)),
        CliAnnotation::Union(arms) => arms
            .iter()
            .map(annotation_name)
            .collect::<Vec<_>>()
            .join(" | "),
        CliAnnotation::NullableUnion(arms) => {
            let mut names: Vec<String> = arms.iter().map(annotation_name).collect();
            names.push("None".to_owned());
            names.join(" | ")
        }
        CliAnnotation::List(inner) => format!("List[{}]", annotation_name(inner)),
        CliAnnotation::Set(inner) => format!("Set[{}]", annotation_name(inner)),
        CliAnnotation::FrozenSet(inner) => format!("FrozenSet[{}]", annotation_name(inner)),
        CliAnnotation::Tuple { args, variadic } => {
            if *variadic {
                "Tuple[...]".to_owned()
            } else {
                let rendered: Vec<String> = args.iter().map(annotation_name).collect();
                format!("Tuple[{}]", rendered.join(", "))
            }
        }
        CliAnnotation::Sequence(inner) => format!("Sequence[{}]", annotation_name(inner)),
        CliAnnotation::Dict => "dict".to_owned(),
        CliAnnotation::DictOf(key, value) => {
            format!("Dict[{}, {}]", annotation_name(key), annotation_name(value))
        }
        CliAnnotation::MappingOf(key, value) => format!(
            "Mapping[{}, {}]",
            annotation_name(key),
            annotation_name(value)
        ),
        CliAnnotation::Model(name) | CliAnnotation::Custom(name) => name.clone(),
        CliAnnotation::Subject => "AstrologicalSubjectModel".to_owned(),
    }
}

/// A parameter default for [`explain`]: required, or the Python `repr` of
/// the default value (rendered by the signature-mapping caller).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParamDefault {
    /// No default (`<required>` in `--explain` output).
    Required,
    /// The Python `repr` of the default (e.g. `'x'`, `None`).
    Repr(String),
    /// The pin's `_UNSET = object()` identity sentinel (the `Union[..., object]`
    /// `style` / `glyph_size` / `show_zodiac_background_ring` overrides and the
    /// `nakshatra_ayanamsa` default): the pin's `--explain` renders the live
    /// `repr`, whose `0x...` address is per-process and therefore
    /// nondeterministic. This arm renders the normalized
    /// `<object object at 0x0>` placeholder the reference manifests pin;
    /// comparisons must normalize the live address the same way.
    Unset,
}

impl ParamDefault {
    /// The `--explain` `default` column.
    #[must_use]
    pub fn render(&self) -> String {
        match self {
            Self::Required => "<required>".to_owned(),
            Self::Repr(text) => text.clone(),
            Self::Unset => "<object object at 0x0>".to_owned(),
        }
    }
}

/// One signature parameter feeding [`explain`]: the neutral analogue of an
/// `inspect.Parameter` (name, annotation, kind, default).
#[derive(Debug, Clone, PartialEq)]
pub struct ParamSpec {
    /// The verbatim parameter name.
    pub name: String,
    /// The neutral annotation.
    pub annotation: CliAnnotation,
    /// The `inspect` parameter kind (`*args` / `**kwargs` are skipped).
    pub kind: ParamKind,
    /// The default (required marker or Python `repr`).
    pub default: ParamDefault,
    /// The live `--explain` spelling, when this spec comes from a real
    /// pinned signature.
    ///
    /// The neutral [`annotation`](Self::annotation) drives coercion and
    /// classification and therefore normalises container spellings
    /// (`list[X]` and `List[X]` share [`CliAnnotation::List`]); the pin's
    /// `_annotation_name` preserves the source spelling (`list[str] | None`
    /// vs `List[str] | None`, `tuple[float, float]` vs
    /// `Tuple[float, ...]`), so live tables record the bare spelling here
    /// (the `kerykeion.stub.` qualification stripped, like
    /// [`annotation_name`]). [`explain`] renders this spelling when
    /// present and falls back to [`annotation_name`] for synthetic specs
    /// (`None`).
    pub verbatim_annotation: Option<String>,
}

/// One `--explain` row (the pin's `ParamInfo`): name, annotation spelling,
/// classification and default rendering.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParamInfo {
    /// The verbatim parameter name.
    pub name: String,
    /// The annotation spelling ([`annotation_name`]).
    pub annotation: String,
    /// The classification ([`classify`]).
    pub class: ParamClass,
    /// `<required>` or the Python `repr` of the default.
    pub default: String,
}

impl ParamInfo {
    /// The `--explain` payload mapping in pin key order
    /// (`name` / `annotation` / `cli` / `default`).
    ///
    /// # Examples
    ///
    /// ```rust
    /// use kerykeion_cli::call::cli_introspect::{ParamClass, ParamInfo};
    ///
    /// let info = ParamInfo {
    ///     name: "count".to_owned(),
    ///     annotation: "int".to_owned(),
    ///     class: ParamClass::Cli,
    ///     default: "<required>".to_owned(),
    /// };
    /// assert_eq!(
    ///     info.ordered_fields().map(|(key, _)| key),
    ///     ["name", "annotation", "cli", "default"]
    /// );
    /// ```
    #[must_use]
    pub fn ordered_fields(&self) -> [(&'static str, &str); 4] {
        [
            ("name", &self.name),
            ("annotation", &self.annotation),
            ("cli", self.class.as_str()),
            ("default", &self.default),
        ]
    }
}

/// Describe every parameter of a resolved target (`init` + `method`, in
/// that order with `method` winning on duplicate names but keeping the
/// first-seen position, like the pin's `{**init, **method}` merge);
/// `*args` / `**kwargs` are skipped.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_introspect::{CliAnnotation, ParamDefault, ParamSpec, explain};
/// use kerykeion_cli::call::cli_targets::ParamKind;
///
/// let params = vec![ParamSpec {
///     name: "count".to_owned(),
///     annotation: CliAnnotation::Int,
///     kind: ParamKind::PositionalOrKeyword,
///     default: ParamDefault::Required,
///     verbatim_annotation: None,
/// }];
/// let explained = explain(&params, &[]);
/// assert_eq!(explained.len(), 1);
/// assert_eq!(explained[0].default, "<required>");
/// ```
///
/// A live spelling (`list` vs `List`) rides along without changing
/// coercion:
///
/// ```rust
/// use kerykeion_cli::call::cli_introspect::{CliAnnotation, ParamDefault, ParamSpec, explain};
/// use kerykeion_cli::call::cli_targets::ParamKind;
///
/// let params = vec![ParamSpec {
///     name: "active_points".to_owned(),
///     annotation: CliAnnotation::List(Box::new(CliAnnotation::Str)),
///     kind: ParamKind::KeywordOnly,
///     default: ParamDefault::Repr("None".to_owned()),
///     verbatim_annotation: Some("list[str] | None".to_owned()),
/// }];
/// let explained = explain(&params, &[]);
/// assert_eq!(explained[0].annotation, "list[str] | None");
/// ```
#[must_use]
pub fn explain(init: &[ParamSpec], method: &[ParamSpec]) -> Vec<ParamInfo> {
    let mut merged: Vec<&ParamSpec> = Vec::with_capacity(init.len() + method.len());
    for param in init.iter().chain(method.iter()) {
        if matches!(param.kind, ParamKind::VarPositional | ParamKind::VarKeyword) {
            continue;
        }
        if let Some(position) = merged
            .iter()
            .position(|existing| existing.name == param.name)
        {
            merged[position] = param;
        } else {
            merged.push(param);
        }
    }
    merged
        .into_iter()
        .map(|param| ParamInfo {
            name: param.name.clone(),
            annotation: param
                .verbatim_annotation
                .clone()
                .unwrap_or_else(|| annotation_name(&param.annotation)),
            class: classify(&param.annotation),
            default: param.default.render(),
        })
        .collect()
}

/// The first line of a command function's docstring: what the command list
/// shows next to the name (the pin's `parser.summary`).
///
/// The caller passes the `inspect.getdoc`-cleaned text (leading blank lines
/// stripped, uniform indent removed): the pin cleans before splitting, so an
/// uncleaned `"\n\nBody"` would split to `""` here while the pin reports
/// `"Body"`. Docstring extraction stays with the later help-rendering slice;
/// the reference battery passes cleaned text, so both sides coincide there.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_introspect::summary_of_doc;
///
/// assert_eq!(summary_of_doc("First line summary.\n\nBody."), "First line summary.");
/// assert_eq!(summary_of_doc(""), "");
/// ```
#[must_use]
pub fn summary_of_doc(doc: &str) -> &str {
    doc.lines().next().unwrap_or("")
}

/// The compact usage line `add_command` stamps on each command parser:
/// required positionals bare, optional positionals in brackets, then
/// `[flags]` — not the forty-flag usage `argparse` would print.
///
/// (`true` is the pin's default-empty positional, `false` its `nargs="?"`
/// positional.)
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_introspect::command_usage;
///
/// assert_eq!(command_usage("kerykeion needs", &[("req", true)]), "kerykeion needs req [flags]");
/// ```
#[must_use]
pub fn command_usage(prog: &str, positionals: &[(&str, bool)]) -> String {
    let mut parts = vec![prog.to_owned()];
    for (dest, required) in positionals {
        if *required {
            parts.push((*dest).to_owned());
        } else {
            parts.push(format!("[{dest}]"));
        }
    }
    parts.push("[flags]".to_owned());
    parts.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn int_grammar_edges() {
        assert_eq!(parse_py_int("-7"), Some(-7));
        assert_eq!(parse_py_int("  -42 "), Some(-42));
        assert_eq!(parse_py_int("+8"), Some(8));
        assert_eq!(parse_py_int("1_0"), Some(10));
        assert_eq!(parse_py_int("1__0"), None);
        assert_eq!(parse_py_int("_1"), None);
        assert_eq!(parse_py_int("1_"), None);
        assert_eq!(parse_py_int(""), None);
        assert_eq!(parse_py_int("12.5"), None);
        assert_eq!(parse_py_int("0x10"), None);
        assert_eq!(parse_py_int("9223372036854775807"), Some(i64::MAX));
        assert_eq!(parse_py_int("-9223372036854775808"), Some(i64::MIN));
        assert_eq!(parse_py_int("9223372036854775808"), None);
    }

    #[test]
    fn explicit_integer_coercion_preserves_unicode_sign_and_capacity() {
        for (raw, value) in [
            (" +٢٠٢٤ ", 2024),
            ("-１２", -12),
            ("-9223372036854775808", i64::MIN),
        ] {
            assert_eq!(
                coerce_value(&CliAnnotation::Int, raw),
                Ok(CoercedValue::Int(value))
            );
        }
        for raw in [
            "9223372036854775808",
            "-9223372036854775809",
            "９２２３３７２０３６８５４７７５８０８",
        ] {
            assert_eq!(
                coerce_value(&CliAnnotation::Int, raw)
                    .expect_err("capacity")
                    .to_string(),
                format!("integer outside native i64 capacity: {}", py_repr(raw))
            );
        }
        assert_eq!(
            coerce_value(&CliAnnotation::Int, "1.5")
                .expect_err("syntax")
                .to_string(),
            "invalid literal for int() with base 10: '1.5'"
        );
    }

    #[test]
    fn scalar_unicode_decimal_values_keep_integer_type() {
        for (raw, value) in [("١_٢", 12), (" -１２ ", -12)] {
            assert_eq!(coerce_scalar(raw), Ok(CoercedValue::Int(value)));
            assert_eq!(
                coerce_value(&CliAnnotation::Any, raw),
                Ok(CoercedValue::Int(value))
            );
        }
        for annotation in [
            CliAnnotation::Any,
            CliAnnotation::Empty,
            CliAnnotation::Union(vec![CliAnnotation::Int, CliAnnotation::Float]),
            CliAnnotation::Union(vec![CliAnnotation::Any, CliAnnotation::Str]),
        ] {
            assert!(
                coerce_value(&annotation, "9223372036854775808")
                    .expect_err("native capacity")
                    .to_string()
                    .contains("integer outside native i64 capacity")
            );
        }
        assert_eq!(
            coerce_value(
                &CliAnnotation::Union(vec![CliAnnotation::Str, CliAnnotation::Int]),
                "9223372036854775808"
            ),
            Ok(CoercedValue::Str("9223372036854775808".to_owned()))
        );
        assert_eq!(
            coerce_scalar(" true "),
            Ok(CoercedValue::Str(" true ".to_owned()))
        );
    }

    #[test]
    fn float_conversion_uses_decimal_digits_and_exact_special_words() {
        for (raw, expected) in [
            ("١_٢.٥", 12.5_f64),
            (" +１２.５e-١ ", 1.25),
            (".𝟝", 0.5),
            ("-٠.٠", -0.0),
            ("１e３", 1000.0),
        ] {
            let CoercedValue::Float(actual) =
                coerce_value(&CliAnnotation::Float, raw).expect("Python decimal float")
            else {
                panic!("float variant required");
            };
            assert_eq!(actual.to_bits(), expected.to_bits(), "{raw:?}");
        }
        for raw in [
            "i_nf",
            "in_fin_ity",
            "n_an",
            "1e+-2",
            "１_.２",
            "0x1p2",
            "².5",
            "\u{1c}1.5",
        ] {
            assert!(coerce_value(&CliAnnotation::Float, raw).is_err(), "{raw:?}");
            assert_eq!(coerce_scalar(raw), Ok(CoercedValue::Str(raw.to_owned())));
        }
        assert!(matches!(coerce_scalar("١_٢.٥"), Ok(CoercedValue::Float(value)) if value == 12.5));
        assert_eq!(
            coerce_literal(&[LiteralChoice::Float(12.5)], "١_٢.٥"),
            Ok(CoercedValue::Float(12.5))
        );
    }

    #[test]
    fn union_first_wins_and_reports_names() {
        let annotation = CliAnnotation::Union(vec![CliAnnotation::Int, CliAnnotation::Float]);
        assert_eq!(
            coerce_value(&annotation, "3").expect("int"),
            CoercedValue::Int(3)
        );
        assert_eq!(
            coerce_value(&annotation, "3.5").expect("float"),
            CoercedValue::Float(3.5)
        );
        let error = coerce_value(&annotation, "z").expect_err("union miss");
        assert_eq!(error.to_string(), "'z' matches none of ['int', 'float']");
    }

    #[test]
    fn nullable_union_null_and_strip() {
        let annotation = CliAnnotation::Optional(Box::new(CliAnnotation::Int));
        assert_eq!(
            coerce_value(&annotation, "none").expect("null"),
            CoercedValue::Null
        );
        assert_eq!(annotation_name(&strip_optional(&annotation)), "int");
        let multi = CliAnnotation::NullableUnion(vec![CliAnnotation::Int, CliAnnotation::Str]);
        assert_eq!(annotation_name(&strip_optional(&multi)), "int | str | None");
    }

    #[test]
    fn sets_dedup_and_sort() {
        let annotation = CliAnnotation::Set(Box::new(CliAnnotation::Int));
        assert_eq!(
            coerce_value(&annotation, "2,1,2").expect("set"),
            CoercedValue::Set(vec![CoercedValue::Int(1), CoercedValue::Int(2)])
        );
    }

    #[test]
    fn subject_unions_classify_subject() {
        let annotation = CliAnnotation::Union(vec![CliAnnotation::Subject, CliAnnotation::Int]);
        assert!(is_subject(&annotation));
        assert_eq!(classify(&annotation), ParamClass::Subject);
    }

    #[test]
    fn native_model_sequences_check_shape_and_required_fields() {
        for inner in [
            CliAnnotation::Subject,
            CliAnnotation::Model("KerykeionPointModel".into()),
        ] {
            let annotation = CliAnnotation::List(Box::new(inner));
            assert_eq!(
                coerce_value(&annotation, "[]"),
                Ok(CoercedValue::List(Vec::new()))
            );
            for invalid in ["[{}]", "[[]]", "[null]", "[false]"] {
                assert!(coerce_value(&annotation, invalid).is_err());
            }
        }
    }
}
