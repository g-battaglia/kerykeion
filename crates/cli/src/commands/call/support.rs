//! Internal cli call support implementation.

mod metadata;
mod query;
mod results;

use crate::{
    CallArgValue, CallArgs, CallFlags, CallPlan, CliBackend, CoercedValue, EXIT_USAGE, EmitOpts,
    GlobalFlags, KerykeionError, MemberKind, OccultedBody, Outcome, ParamSpec, Path,
    PointOrbAdjustment, RenderRefusal, ResolvedRender, ResolvedShape, Subject,
    call_subject_document, cast_stored_subject, exit_code_for, fail_with, function_specs,
    init_specs, list_targets, method_specs, plan_call, render_payload, resolve_target,
    strip_warning_prefix, version_line, warning_lines_many,
};

/// Take the value of a value-taking `call` flag (`--flag value` or
/// `--flag=value`); a missing value is a usage error naming `call --help`.
fn take_call_value(
    args: &[String],
    index: &mut usize,
    flag: &str,
    inline: Option<String>,
) -> Result<String, Outcome> {
    if let Some(value) = inline {
        *index += 1;
        return Ok(value);
    }
    *index += 1;
    if *index >= args.len() {
        return Err(Outcome::fail(
            &format!("{flag} needs a value; see `kerykeion call --help`."),
            EXIT_USAGE,
        ));
    }
    let value = args[*index].clone();
    *index += 1;
    Ok(value)
}

/// Split argv after `call` into [`CallArgs`]; anything undeclared is a usage
/// error (exit 2), like argparse rejecting an unknown option.
fn collect_call_args(args: &[String]) -> Result<CallArgs, Outcome> {
    let mut flags = CallArgs::default();
    let mut index = 0;
    while index < args.len() {
        let token = args[index].clone();
        if token == "--" {
            flags.target = args.get(index + 1).cloned();
            break;
        }
        if token == "--list" {
            flags.list = true;
            index += 1;
            continue;
        }
        if token == "--explain" {
            flags.explain = true;
            index += 1;
            continue;
        }
        if token == "--envelope" {
            flags.envelope = true;
            index += 1;
            continue;
        }
        let (flag, inline_value) = match token.split_once('=') {
            Some((flag, value)) if flag.starts_with("--") => {
                (flag.to_owned(), Some(value.to_owned()))
            }
            _ => (token.clone(), None),
        };
        if flag == "-h" || flag == "--help" {
            return Err(Outcome::ok(call_help(), String::new()));
        }
        if flag == "-V" || flag == "--version" {
            return Err(Outcome::ok(version_line(), String::new()));
        }
        if flag == "-s"
            || flag == "--subject"
            || flag == "-S"
            || flag == "--subject2"
            || flag == "--param"
            || flag == "-f"
            || flag == "--format"
            || flag == "-o"
            || flag == "--output"
        {
            let value = take_call_value(args, &mut index, &flag, inline_value)?;
            match flag.as_str() {
                "-s" | "--subject" => flags.profile = Some(value),
                "-S" | "--subject2" => flags.profile2 = Some(value),
                "--param" => flags.params.push(value),
                "-f" | "--format" => flags.format = Some(value),
                _ => flags.output = Some(value),
            }
            continue;
        }
        if flag.starts_with("--") || (flag.starts_with('-') && flag.len() > 1) {
            return Err(Outcome::fail(
                &format!("unknown option {flag}; see `kerykeion call --help`."),
                EXIT_USAGE,
            ));
        }
        if flags.target.is_some() {
            return Err(Outcome::fail(
                &format!("unexpected argument {flag}; see `kerykeion call --help`."),
                EXIT_USAGE,
            ));
        }
        flags.target = Some(token);
        index += 1;
    }
    Ok(flags)
}

/// `kerykeion call --help`.
pub(crate) fn call_help() -> String {
    crate::help::leaf_help(
        crate::CliCommand::Call,
        crate::PresentationProfile::default(),
    )
}

/// The pinned `registry.py` member-kind spelling for a `--list` row.
fn call_member_kind(kind: MemberKind) -> &'static str {
    match kind {
        MemberKind::Static => "static",
        MemberKind::Classmethod => "classmethod",
        MemberKind::Instance => "instance",
        MemberKind::Function => "function",
    }
}

/// The `registry.list_targets()` payload: `{owner, kind, members}` rows in
/// `__all__` order, like the pin.
fn call_list_payload() -> crate::shared::InfoJson {
    metadata::list()
}

/// The `--explain` payload: `{name, annotation, cli, default}` rows in
/// signature order, like the pin's `ParamInfo.as_dict`.
fn call_explain_payload(
    rows: &[crate::call::cli_introspect::ParamInfo],
) -> crate::shared::InfoJson {
    metadata::explain(rows)
}

/// The resolved [`ResolvedShape`] for a registry target: init specs only for
/// instance methods (which build an instance first, like the pin's
/// `needs_instance`), method specs otherwise.
fn call_shape_for(spec: &str) -> Result<ResolvedShape, KerykeionError> {
    let target = resolve_target(spec)?;
    let init: Vec<ParamSpec> = if target.needs_instance {
        init_specs(target.owner).unwrap_or_default()
    } else {
        Vec::new()
    };
    let method: Vec<ParamSpec> = match target.member {
        Some(member) => method_specs(target.owner, member).ok_or_else(|| {
            KerykeionError::InternalError(format!(
                "call target {spec} resolved but has no recorded signature"
            ))
        })?,
        None => function_specs(target.owner).ok_or_else(|| {
            KerykeionError::InternalError(format!(
                "call target {spec} resolved but has no recorded signature"
            ))
        })?,
    };
    Ok(ResolvedShape {
        spec: spec.to_owned(),
        needs_instance: target.needs_instance,
        init,
        method,
    })
}

/// One planned kwarg by name.
pub(crate) fn call_kw<'a>(
    kwargs: &'a [(String, CallArgValue)],
    name: &str,
) -> Option<&'a CallArgValue> {
    kwargs
        .iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value)
}

/// An optional string `--param` (`None` = not given or explicit null).
pub(crate) fn call_opt_string(
    spec: &str,
    kwargs: &[(String, CallArgValue)],
    name: &str,
) -> Result<Option<String>, KerykeionError> {
    match call_kw(kwargs, name) {
        None | Some(CallArgValue::Param(CoercedValue::Null)) => Ok(None),
        Some(CallArgValue::Param(CoercedValue::Str(text))) => Ok(Some(text.clone())),
        Some(CallArgValue::Subject(_)) => Err(KerykeionError::InternalError(format!(
            "call target {spec} bound a subject to non-subject parameter {name:?}"
        ))),
        Some(other) => Err(KerykeionError::InvalidConfiguration(format!(
            "{spec}: parameter {name:?} expects a string, got {other:?}"
        ))),
    }
}

/// An integer `--param` with the library default when not given (a
/// whole-valued float from an over-`i64` spelling casts exactly; anything
/// else is invalid input, like the pin's `int()` arm).
pub(crate) fn call_int_or(
    spec: &str,
    kwargs: &[(String, CallArgValue)],
    name: &str,
    default: i64,
) -> Result<i64, KerykeionError> {
    match call_kw(kwargs, name) {
        None => Ok(default),
        Some(CallArgValue::Param(CoercedValue::Int(value))) => Ok(*value),
        Some(CallArgValue::Param(CoercedValue::Float(value)))
            if value.fract() == 0.0 && *value >= i64::MIN as f64 && *value <= i64::MAX as f64 =>
        {
            Ok(*value as i64)
        }
        Some(CallArgValue::Subject(_)) => Err(KerykeionError::InternalError(format!(
            "call target {spec} bound a subject to non-subject parameter {name:?}"
        ))),
        Some(other) => Err(KerykeionError::InvalidConfiguration(format!(
            "{spec}: parameter {name:?} expects an integer, got {other:?}"
        ))),
    }
}

/// A literal `--param` with the library default when not given.
pub(crate) fn call_literal_or(
    spec: &str,
    kwargs: &[(String, CallArgValue)],
    name: &str,
    default: &str,
) -> Result<String, KerykeionError> {
    match call_kw(kwargs, name) {
        None => Ok(default.to_owned()),
        Some(CallArgValue::Param(CoercedValue::Str(text))) => Ok(text.clone()),
        Some(CallArgValue::Subject(_)) => Err(KerykeionError::InternalError(format!(
            "call target {spec} bound a subject to non-subject parameter {name:?}"
        ))),
        Some(other) => Err(KerykeionError::InvalidConfiguration(format!(
            "{spec}: parameter {name:?} expects a string choice, got {other:?}"
        ))),
    }
}

/// An optional boolean `--param` (`None` = not given or explicit null).
pub(crate) fn call_opt_bool(
    spec: &str,
    kwargs: &[(String, CallArgValue)],
    name: &str,
) -> Result<Option<bool>, KerykeionError> {
    match call_kw(kwargs, name) {
        None | Some(CallArgValue::Param(CoercedValue::Null)) => Ok(None),
        Some(CallArgValue::Param(CoercedValue::Bool(value))) => Ok(Some(*value)),
        Some(CallArgValue::Subject(_)) => Err(KerykeionError::InternalError(format!(
            "call target {spec} bound a subject to non-subject parameter {name:?}"
        ))),
        Some(other) => Err(KerykeionError::InvalidConfiguration(format!(
            "{spec}: parameter {name:?} expects a boolean, got {other:?}"
        ))),
    }
}

/// An optional string-list `--param` (`None` = not given or explicit null).
pub(crate) fn call_opt_string_list(
    spec: &str,
    kwargs: &[(String, CallArgValue)],
    name: &str,
) -> Result<Option<Vec<String>>, KerykeionError> {
    match call_kw(kwargs, name) {
        None | Some(CallArgValue::Param(CoercedValue::Null)) => Ok(None),
        Some(CallArgValue::Param(CoercedValue::List(items))) => {
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                match item {
                    CoercedValue::Str(text) => out.push(text.clone()),
                    CoercedValue::Null => {}
                    _ => {
                        return Err(KerykeionError::InvalidConfiguration(format!(
                            "{spec}: parameter {name:?} expects a list of strings, got {item:?}"
                        )));
                    }
                }
            }
            Ok(Some(out))
        }
        Some(CallArgValue::Subject(_)) => Err(KerykeionError::InternalError(format!(
            "call target {spec} bound a subject to non-subject parameter {name:?}"
        ))),
        Some(other) => Err(KerykeionError::InvalidConfiguration(format!(
            "{spec}: parameter {name:?} expects a list of strings, got {other:?}"
        ))),
    }
}

/// An optional weight-map `--param` (`None` = not given or explicit null).
pub(crate) fn call_opt_weight_map(
    spec: &str,
    kwargs: &[(String, CallArgValue)],
    name: &str,
) -> Result<Option<std::collections::HashMap<String, f64>>, KerykeionError> {
    match call_kw(kwargs, name) {
        None | Some(CallArgValue::Param(CoercedValue::Null)) => Ok(None),
        Some(CallArgValue::Param(CoercedValue::Map(entries))) => {
            let mut weights = std::collections::HashMap::with_capacity(entries.len());
            for (key, value) in entries {
                match value.as_f64() {
                    Some(weight) => {
                        weights.insert(key.clone(), weight);
                    }
                    None => {
                        return Err(KerykeionError::InvalidConfiguration(format!(
                            "invalid input at custom_weights.{key}: expected a number, got {value}"
                        )));
                    }
                }
            }
            Ok(Some(weights))
        }
        Some(CallArgValue::Subject(_)) => Err(KerykeionError::InternalError(format!(
            "call target {spec} bound a subject to non-subject parameter {name:?}"
        ))),
        Some(other) => Err(KerykeionError::InvalidConfiguration(format!(
            "{spec}: parameter {name:?} expects a JSON object, got {other:?}"
        ))),
    }
}

/// A float `--param` with the library default when not given (an integer
/// spelling casts exactly; anything else is invalid input, like the pin's
/// `float()` arm).
pub(crate) fn call_float_or(
    spec: &str,
    kwargs: &[(String, CallArgValue)],
    name: &str,
    default: f64,
) -> Result<f64, KerykeionError> {
    match call_opt_float(spec, kwargs, name)? {
        Some(value) => Ok(value),
        None => Ok(default),
    }
}

/// An optional float `--param` (`None` = not given or explicit null).
pub(crate) fn call_opt_float(
    spec: &str,
    kwargs: &[(String, CallArgValue)],
    name: &str,
) -> Result<Option<f64>, KerykeionError> {
    match call_kw(kwargs, name) {
        None | Some(CallArgValue::Param(CoercedValue::Null)) => Ok(None),
        Some(CallArgValue::Param(CoercedValue::Int(value))) => Ok(Some(*value as f64)),
        Some(CallArgValue::Param(CoercedValue::Float(value))) => Ok(Some(*value)),
        Some(CallArgValue::Subject(_)) => Err(KerykeionError::InternalError(format!(
            "call target {spec} bound a subject to non-subject parameter {name:?}"
        ))),
        Some(other) => Err(KerykeionError::InvalidConfiguration(format!(
            "{spec}: parameter {name:?} expects a number, got {other:?}"
        ))),
    }
}

/// A required float `--param` (a missing entry is invalid input naming the
/// parameter, like the pin's missing-argument `TypeError` arm).
pub(crate) fn call_required_float(
    spec: &str,
    kwargs: &[(String, CallArgValue)],
    name: &str,
) -> Result<f64, KerykeionError> {
    match call_opt_float(spec, kwargs, name)? {
        Some(value) => Ok(value),
        None => Err(KerykeionError::InvalidConfiguration(format!(
            "{spec} needs --param {name}=<number> for required parameter '{name}'"
        ))),
    }
}

/// A required occulted-body `--param` (`planet_id: int | str`, like the
/// source `Union[int, str]`): an integer travels as a body number, a
/// string as a planet name (case-sensitive, resolved by the factory). A
/// missing entry is invalid input naming the parameter, like the pin's
/// missing-argument `TypeError` arm; an out-of-range integer keeps the
/// source's not-occultable text (the pin checks membership after the
/// `int` gate); any other shape keeps the source `TypeError` text with the
/// Python type name.
///
/// Adaptation: the `--param` coercion for `int | str` tries `int` first,
/// so a float spelling (e.g. `3.0`) or a boolean arrives here as `Str`
/// and reports the unknown-name text rather than the `TypeError` text —
/// still invalid input (exit 4), never a silent default.
pub(crate) fn call_occulted_body(
    spec: &str,
    kwargs: &[(String, CallArgValue)],
    name: &str,
) -> Result<OccultedBody, KerykeionError> {
    match call_kw(kwargs, name) {
        None => Err(KerykeionError::InvalidConfiguration(format!(
            "{spec} needs --param {name}=<id-or-name> for required parameter '{name}'"
        ))),
        Some(CallArgValue::Param(CoercedValue::Int(value))) => match i32::try_from(*value) {
            Ok(id) => Ok(OccultedBody::Id(id)),
            Err(_) => Err(KerykeionError::InvalidConfiguration(format!(
                "Swiss Ephemeris body ID {value} is not a physically occultable body. Occultation search accepts IDs for: {}.",
                kerykeion_core::sky::occultations::occultable_names_list(),
            ))),
        },
        Some(CallArgValue::Param(CoercedValue::Str(text))) => Ok(OccultedBody::Name(text.clone())),
        Some(CallArgValue::Subject(_)) => Err(KerykeionError::InternalError(format!(
            "call target {spec} bound a subject to non-subject parameter {name:?}"
        ))),
        Some(CallArgValue::Param(other)) => Err(KerykeionError::InvalidConfiguration(format!(
            "planet_id must be a Swiss Ephemeris body number (int) or a planet name (str), got {}.",
            coerced_type_name(other),
        ))),
    }
}

/// The Python type name of a coerced `--param` value for `TypeError`-style
/// texts (only reached for shapes the annotation coercion lets through).
fn coerced_type_name(value: &CoercedValue) -> &'static str {
    match value {
        CoercedValue::Bool(_) => "bool",
        CoercedValue::Int(_) => "int",
        CoercedValue::Float(_) => "float",
        CoercedValue::Str(_) => "str",
        CoercedValue::Null => "NoneType",
        CoercedValue::List(_) => "list",
        CoercedValue::Set(_) => "set",
        CoercedValue::FrozenSet(_) => "frozenset",
        CoercedValue::Tuple(_) => "tuple",
        CoercedValue::Map(_) => "dict",
        CoercedValue::Json(_) => "dict",
        CoercedValue::Datetime(_) | CoercedValue::Date(_) | CoercedValue::AwareDatetime(_) => "str",
        CoercedValue::ModelDocument { .. } | CoercedValue::RawModelDocument { .. } => "dict",
    }
}

/// A boolean `--param` with the library default when not given.
pub(crate) fn call_bool_or(
    spec: &str,
    kwargs: &[(String, CallArgValue)],
    name: &str,
    default: bool,
) -> Result<bool, KerykeionError> {
    match call_kw(kwargs, name) {
        None | Some(CallArgValue::Param(CoercedValue::Null)) => Ok(default),
        Some(CallArgValue::Param(CoercedValue::Bool(value))) => Ok(*value),
        Some(CallArgValue::Subject(_)) => Err(KerykeionError::InternalError(format!(
            "call target {spec} bound a subject to non-subject parameter {name:?}"
        ))),
        Some(other) => Err(KerykeionError::InvalidConfiguration(format!(
            "{spec}: parameter {name:?} expects a boolean, got {other:?}"
        ))),
    }
}

/// An optional year `--param` as `i32` (`None` = not given or explicit null;
/// a whole-valued float from an over-`i64` spelling casts exactly).
pub(crate) fn call_opt_i32(
    spec: &str,
    kwargs: &[(String, CallArgValue)],
    name: &str,
) -> Result<Option<i32>, KerykeionError> {
    match call_kw(kwargs, name) {
        None | Some(CallArgValue::Param(CoercedValue::Null)) => Ok(None),
        Some(CallArgValue::Param(CoercedValue::Int(value))) => match i32::try_from(*value) {
            Ok(year) => Ok(Some(year)),
            Err(_) => Err(KerykeionError::InvalidConfiguration(format!(
                "{spec}: parameter {name:?} expects a year, got {value:?}"
            ))),
        },
        Some(CallArgValue::Param(CoercedValue::Float(value)))
            if value.fract() == 0.0 && *value >= i32::MIN as f64 && *value <= i32::MAX as f64 =>
        {
            Ok(Some(*value as i32))
        }
        Some(CallArgValue::Subject(_)) => Err(KerykeionError::InternalError(format!(
            "call target {spec} bound a subject to non-subject parameter {name:?}"
        ))),
        Some(other) => Err(KerykeionError::InvalidConfiguration(format!(
            "{spec}: parameter {name:?} expects an integer year, got {other:?}"
        ))),
    }
}

/// An optional integer `--param` as `i32` (`None` = not given or explicit
/// null; a whole-valued float from an over-`i64` spelling casts exactly,
/// like [`call_int_or`]; anything else is invalid input, like the pin's
/// `int()` arm). The birth-data factory arms are the first consumers
/// (year/month/day/hour/minute/seconds are all optional there).
pub(crate) fn call_opt_integer(
    spec: &str,
    kwargs: &[(String, CallArgValue)],
    name: &str,
) -> Result<Option<i32>, KerykeionError> {
    match call_kw(kwargs, name) {
        None | Some(CallArgValue::Param(CoercedValue::Null)) => Ok(None),
        Some(CallArgValue::Param(CoercedValue::Int(value))) => match i32::try_from(*value) {
            Ok(number) => Ok(Some(number)),
            Err(_) => Err(KerykeionError::InvalidConfiguration(format!(
                "{spec}: parameter {name:?} expects an integer, got {value:?}"
            ))),
        },
        Some(CallArgValue::Param(CoercedValue::Float(value)))
            if value.fract() == 0.0 && *value >= i32::MIN as f64 && *value <= i32::MAX as f64 =>
        {
            Ok(Some(*value as i32))
        }
        Some(CallArgValue::Subject(_)) => Err(KerykeionError::InternalError(format!(
            "call target {spec} bound a subject to non-subject parameter {name:?}"
        ))),
        Some(other) => Err(KerykeionError::InvalidConfiguration(format!(
            "{spec}: parameter {name:?} expects an integer, got {other:?}"
        ))),
    }
}

/// A required string-list `--param` (a missing entry is invalid input naming
/// the parameter, like the pin's missing-argument `TypeError` arm).
pub(crate) fn call_required_string_list(
    spec: &str,
    kwargs: &[(String, CallArgValue)],
    name: &str,
) -> Result<Vec<String>, KerykeionError> {
    match call_opt_string_list(spec, kwargs, name)? {
        Some(items) => Ok(items),
        None => Err(KerykeionError::InvalidConfiguration(format!(
            "{spec} needs --param {name}=<csv-or-json> for required parameter '{name}'"
        ))),
    }
}

/// A required string `--param` (a missing entry is invalid input naming the
/// parameter, like the pin's missing-argument `TypeError` arm; the range
/// searches share the ISO-bound shape, so the lunation pair is the first
/// consumer).
pub(crate) fn call_required_string(
    spec: &str,
    kwargs: &[(String, CallArgValue)],
    name: &str,
) -> Result<String, KerykeionError> {
    match call_opt_string(spec, kwargs, name)? {
        Some(value) => Ok(value),
        None => Err(KerykeionError::InvalidConfiguration(format!(
            "{spec} needs --param {name}=<value> for required parameter '{name}'"
        ))),
    }
}

/// A required integer `--param` as `i32` (a missing entry is invalid input
/// naming the parameter, like the pin's missing-argument `TypeError` arm; a
/// whole-valued float from an over-`i64` spelling casts exactly, like
/// `call_int_or`; the sun-times/planetary-hours searches are the first
/// consumers).
pub(crate) fn call_required_i32(
    spec: &str,
    kwargs: &[(String, CallArgValue)],
    name: &str,
) -> Result<i32, KerykeionError> {
    match call_kw(kwargs, name) {
        None | Some(CallArgValue::Param(CoercedValue::Null)) => {
            Err(KerykeionError::InvalidConfiguration(format!(
                "{spec} needs --param {name}=<integer> for required parameter '{name}'"
            )))
        }
        Some(CallArgValue::Param(CoercedValue::Int(value))) => match i32::try_from(*value) {
            Ok(number) => Ok(number),
            Err(_) => Err(KerykeionError::InvalidConfiguration(format!(
                "{spec}: parameter {name:?} expects an integer, got {value:?}"
            ))),
        },
        Some(CallArgValue::Param(CoercedValue::Float(value)))
            if value.fract() == 0.0 && *value >= i32::MIN as f64 && *value <= i32::MAX as f64 =>
        {
            Ok(*value as i32)
        }
        Some(CallArgValue::Subject(_)) => Err(KerykeionError::InternalError(format!(
            "call target {spec} bound a subject to non-subject parameter {name:?}"
        ))),
        Some(other) => Err(KerykeionError::InvalidConfiguration(format!(
            "{spec}: parameter {name:?} expects an integer, got {other:?}"
        ))),
    }
}

/// A `(min, max)` latitude-band `--param` with the library default when not
/// given (the pin's `tuple[float, float]` shape arrives coerced as a pair).
pub(crate) fn call_lat_range_or(
    spec: &str,
    kwargs: &[(String, CallArgValue)],
    name: &str,
    default: (f64, f64),
) -> Result<(f64, f64), KerykeionError> {
    fn edge(spec: &str, name: &str, value: &CoercedValue) -> Result<f64, KerykeionError> {
        match value {
            CoercedValue::Int(edge) => Ok(*edge as f64),
            CoercedValue::Float(edge) => Ok(*edge),
            _ => Err(KerykeionError::InvalidConfiguration(format!(
                "{spec}: parameter {name:?} expects a pair of numbers, got {value:?}"
            ))),
        }
    }
    match call_kw(kwargs, name) {
        None | Some(CallArgValue::Param(CoercedValue::Null)) => Ok(default),
        Some(CallArgValue::Param(CoercedValue::Tuple(edges))) if edges.len() == 2 => {
            Ok((edge(spec, name, &edges[0])?, edge(spec, name, &edges[1])?))
        }
        Some(CallArgValue::Subject(_)) => Err(KerykeionError::InternalError(format!(
            "call target {spec} bound a subject to non-subject parameter {name:?}"
        ))),
        Some(other) => Err(KerykeionError::InvalidConfiguration(format!(
            "{spec}: parameter {name:?} expects a pair of numbers, got {other:?}"
        ))),
    }
}

/// An optional fixed-width float-tuple `--param` (`None` = not given or
/// explicit null; the pin's `Tuple[float, ...]` shapes arrive coerced as
/// comma-separated tuples, like `call_lat_range_or`).
pub(crate) fn call_opt_float_tuple(
    spec: &str,
    kwargs: &[(String, CallArgValue)],
    name: &str,
    expected: usize,
) -> Result<Option<Vec<f64>>, KerykeionError> {
    fn edge(spec: &str, name: &str, value: &CoercedValue) -> Result<f64, KerykeionError> {
        match value {
            CoercedValue::Int(edge) => Ok(*edge as f64),
            CoercedValue::Float(edge) => Ok(*edge),
            _ => Err(KerykeionError::InvalidConfiguration(format!(
                "{spec}: parameter {name:?} expects a tuple of numbers, got {value:?}"
            ))),
        }
    }
    match call_kw(kwargs, name) {
        None | Some(CallArgValue::Param(CoercedValue::Null)) => Ok(None),
        Some(CallArgValue::Param(CoercedValue::Tuple(items))) if items.len() == expected => {
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                out.push(edge(spec, name, item)?);
            }
            Ok(Some(out))
        }
        Some(CallArgValue::Subject(_)) => Err(KerykeionError::InternalError(format!(
            "call target {spec} bound a subject to non-subject parameter {name:?}"
        ))),
        Some(other) => Err(KerykeionError::InvalidConfiguration(format!(
            "{spec}: parameter {name:?} expects a tuple of {expected} numbers, got {other:?}"
        ))),
    }
}

/// An optional int-list `--param` (`None` = not given or explicit null; a
/// whole-valued float from an over-`i64` spelling casts exactly, like
/// `call_int_or`; explicit nulls are skipped, like `call_opt_string_list`).
pub(crate) fn call_opt_int_list(
    spec: &str,
    kwargs: &[(String, CallArgValue)],
    name: &str,
) -> Result<Option<Vec<i64>>, KerykeionError> {
    match call_kw(kwargs, name) {
        None | Some(CallArgValue::Param(CoercedValue::Null)) => Ok(None),
        Some(CallArgValue::Param(CoercedValue::List(items))) => {
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                match item {
                    CoercedValue::Int(value) => out.push(*value),
                    CoercedValue::Float(value)
                        if value.fract() == 0.0
                            && *value >= i64::MIN as f64
                            && *value <= i64::MAX as f64 =>
                    {
                        out.push(*value as i64);
                    }
                    CoercedValue::Null => {}
                    _ => {
                        return Err(KerykeionError::InvalidConfiguration(format!(
                            "{spec}: parameter {name:?} expects a list of integers, got {item:?}"
                        )));
                    }
                }
            }
            Ok(Some(out))
        }
        Some(CallArgValue::Subject(_)) => Err(KerykeionError::InternalError(format!(
            "call target {spec} bound a subject to non-subject parameter {name:?}"
        ))),
        Some(other) => Err(KerykeionError::InvalidConfiguration(format!(
            "{spec}: parameter {name:?} expects a list of integers, got {other:?}"
        ))),
    }
}

/// An optional per-point orb-adjustment table `--param` (`None` = not given
/// or explicit null; numbers become flat deltas, objects per-aspect deltas,
/// like the library's `point_orb_adjustments` shape).
pub(crate) fn call_point_orb_adjustments(
    spec: &str,
    kwargs: &[(String, CallArgValue)],
    name: &str,
) -> Result<Option<std::collections::HashMap<String, PointOrbAdjustment>>, KerykeionError> {
    match call_kw(kwargs, name) {
        None | Some(CallArgValue::Param(CoercedValue::Null)) => Ok(None),
        Some(CallArgValue::Param(CoercedValue::Map(entries))) => {
            let mut table = std::collections::HashMap::with_capacity(entries.len());
            for (point, value) in entries {
                if let Some(delta) = value.as_f64() {
                    table.insert(point.clone(), PointOrbAdjustment::Scalar(delta));
                } else if let Some(deltas) = value.as_object() {
                    let mut per_aspect = std::collections::HashMap::with_capacity(deltas.len());
                    for (aspect, delta) in deltas {
                        match delta.as_f64() {
                            Some(delta) => {
                                per_aspect.insert(aspect.clone(), delta);
                            }
                            None => {
                                return Err(KerykeionError::InvalidConfiguration(format!(
                                    "{spec}: parameter {name:?} expects numbers, got {delta} at {point}.{aspect}"
                                )));
                            }
                        }
                    }
                    table.insert(point.clone(), PointOrbAdjustment::PerAspect(per_aspect));
                } else {
                    return Err(KerykeionError::InvalidConfiguration(format!(
                        "{spec}: parameter {name:?} expects a JSON object of numbers, got {value} at {point}"
                    )));
                }
            }
            Ok(Some(table))
        }
        Some(CallArgValue::Subject(_)) => Err(KerykeionError::InternalError(format!(
            "call target {spec} bound a subject to non-subject parameter {name:?}"
        ))),
        Some(other) => Err(KerykeionError::InvalidConfiguration(format!(
            "{spec}: parameter {name:?} expects a JSON object, got {other:?}"
        ))),
    }
}

/// A subject slot and its bound arguments for a registered CLI target.
pub(crate) struct CallSubjectSlot<'a> {
    pub spec: &'a str,
    pub name: &'a str,
    pub profile_flag: &'a str,
    pub kwargs: &'a [(String, CallArgValue)],
}

/// The stored subject a wired `call` target's subject slot names.
///
/// `slot` is the target's own subject-parameter name (`subject` for most
/// factories, `natal_subject` for the solar-arc and secondary-progression
/// specs, `first_subject` /
/// `second_subject` for the dual-subject instance targets): `-s` binds the
/// first slot and `-S` the second in `plan_call`, whatever the spelling
/// (`flag` names the binding flag in texts); a `--param {slot}=`
/// model-document file binds the same slot instead (the pin's file-backed
/// model coercion, with `-s`/`-S` winning when both are given, like the
/// pin's `_bind_subjects` overwrite). A missing slot is invalid input
/// naming both spellings (the pin's missing argument `TypeError`
/// classifies the same way).
pub(crate) fn call_subject_slot(
    profiles: &crate::profiles::StoredProfiles<'_>,
    backend: &CliBackend,
    store: &Path,
    request: crate::CallSubjectSlot<'_>,
    traceback: bool,
) -> Result<Subject, Outcome> {
    let CallSubjectSlot {
        spec,
        name: slot,
        profile_flag: flag,
        kwargs,
    } = request;
    match call_kw(kwargs, slot) {
        Some(CallArgValue::Subject(profile)) => cast_stored_subject(
            profiles,
            backend,
            store,
            Some(profile),
            "call",
            flag,
            traceback,
        ),
        Some(CallArgValue::Param(CoercedValue::ModelDocument { json, .. })) => {
            match call_subject_document(spec, slot, json) {
                Ok(subject) => Ok(subject),
                Err(error) => Err(fail_with(&error, traceback)),
            }
        }
        Some(_) => Err(fail_with(
            &KerykeionError::InvalidConfiguration(format!(
                "{spec}: parameter {slot:?} needs a path to a subject JSON file, like the pin's file-backed model coercion"
            )),
            traceback,
        )),
        None => Err(fail_with(
            &KerykeionError::InvalidConfiguration(format!(
                "{spec} needs {flag} <profile> or --param {slot}=<path to JSON> for '{slot}'"
            )),
            traceback,
        )),
    }
}

/// Emit a `call` result that IS a subject (relocated charts, directed
/// subjects) through the natal render path, like `technique relocate`:
/// report/json/xml plus the natal chart-data wrapper for svg, with the
/// subject's own warnings.
/// Reuses the command's selected backend for nonempty text star metadata;
/// no second backend is constructed and its catalog errors retain exit roles.
pub(crate) fn emit_call_subject(
    backend: &CliBackend,
    subject: &Subject,
    format: &str,
    output: Option<&str>,
    envelope: bool,
    globals: GlobalFlags,
) -> Outcome {
    // `call` carries no render knobs (the pinned `with_render_flags` set is
    // a chart-command spelling), so the library defaults render here.
    let warnings = warning_lines_many(&[subject]);
    let warning_texts = strip_warning_prefix(&warnings);
    let opts = EmitOpts {
        envelope,
        warnings_as_errors: globals.warnings_as_errors,
        traceback: globals.traceback,
    };
    let rendered = match render_payload(
        backend,
        subject,
        format,
        opts,
        &warning_texts,
        &ResolvedRender::default(),
    ) {
        Ok(payload) => Ok(payload),
        Err(error) => Err(RenderRefusal {
            cause: None,
            message: error.to_string(),
            code: exit_code_for(&error),
        }),
    };
    crate::output::emit(rendered, warnings, output, opts)
}

/// Run `call` from already-split argv (everything after `call`).
///
/// Mirrors `commands/call.py`: `--list` short-circuits before any resolution
/// (no target needed); `--explain` returns after resolution, before the
/// `--param` loop; otherwise the planned kwargs invoke one of the wired
/// static/classmethod factories over the read-only profile store (or, for
/// the julian-day nodes search and the subject-factory birth-data trio,
/// straight off their `--param` values, and for the drawer/report/strategy
/// and composite/return chart-data targets, off `--param` model-document
/// JSON files).
pub(crate) fn run_call(
    args: &[String],
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
    store_override: Option<&Path>,
) -> Outcome {
    run_call_with_warning_output(
        args,
        stdout_is_tty,
        env_format,
        globals,
        store_override,
        None,
    )
}

/// Run `call` from already-split argv (everything after `call`).
///
/// Mirrors `commands/call.py`: `--list` short-circuits before any resolution
/// (no target needed); `--explain` returns after resolution, before the
/// `--param` loop; otherwise the planned kwargs invoke one of the wired
/// static/classmethod factories over the read-only profile store (or, for
/// the julian-day nodes search and the subject-factory birth-data trio,
/// straight off their `--param` values, and for the drawer/report/strategy
/// and composite/return chart-data targets, off `--param` model-document
/// JSON files).
///
/// Forward a borrowed warning writer through the existing profile/plan owners.
/// Its profiles packet borrows the writer for this synchronous command only.
/// Actual lookups use that reference immediately; no cache session or output
/// model retains the writer or its encoder after the command returns.
pub(crate) fn run_call_with_warning_output(
    args: &[String],
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
    store_override: Option<&Path>,
    warning_output: Option<&dyn crate::warning_output::WarningOutput>,
) -> Outcome {
    crate::profiles::with_stored_profiles_and_output(warning_output, |profiles| {
        run_call_with_profiles(
            args,
            stdout_is_tty,
            env_format,
            globals,
            store_override,
            profiles,
            warning_output,
        )
    })
}

/// Plan and invoke one registered callable before selecting its output.
///
/// Arguments are the tokens after `call`. List returns before resolution; explain
/// returns after resolution and before parameter coercion. Ordinary invocation
/// uses the existing plan, all supplied coercions/profile bindings, the selected
/// constructor/static/method acquisition owner, and only then selected emission.
/// Profile slots read the existing store; model-document slots retain their own
/// schema/class union admission. This dispatcher adds no binder, default table,
/// model projection, factory execution or serialization policy.
///
/// The borrowed `profiles` packet retains host-path diagnostics in acquisition
/// order, including those from an earlier successful profile if a later stage
/// fails. This body returns the original owned outcome; its outer entry consumes
/// that packet once. No collector borrow spans a service or caller callback.
///
/// # Errors and limits
///
/// Flag, profile-path/UTF-8/schema, host preparation, backend/factory, format,
/// rendering and output errors retain the selected service's existing outcome and
/// exit role; branches that do not reach a service do not introduce its errors.
/// The packet changes neither stdout nor later warning/error bytes and supplies
/// no timezone, astronomical, callback or unsupported-output fallback.
fn run_call_with_profiles(
    args: &[String],
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
    store_override: Option<&Path>,
    profiles: &crate::profiles::StoredProfiles<'_>,
    warning_output: Option<&dyn crate::warning_output::WarningOutput>,
) -> Outcome {
    let flags = match collect_call_args(args) {
        Ok(flags) => flags,
        Err(outcome) => return outcome,
    };
    let shape = match query::route(&flags, stdout_is_tty, env_format, globals) {
        Ok(query::Entry::Emitted(outcome)) => return outcome,
        Ok(query::Entry::Invoke(shape)) => shape,
        Err(outcome) => return outcome,
    };
    let params: Vec<&str> = flags.params.iter().map(String::as_str).collect();
    let plan = match plan_call(
        Some(&shape),
        &CallFlags {
            target: flags.target.as_deref(),
            list: false,
            explain: false,
            first_profile: flags.profile.as_deref(),
            second_profile: flags.profile2.as_deref(),
            params: &params,
        },
    ) {
        Ok(plan) => plan,
        Err(error) => return fail_with(&error, globals.traceback),
    };
    match plan {
        CallPlan::List | CallPlan::Explain(_) => fail_with(
            &KerykeionError::InternalError("terminal call plan returned after shared entry".into()),
            globals.traceback,
        ),
        CallPlan::Invoke(invoked) => {
            if crate::call_events::supports(&invoked.spec) {
                return crate::call_events::run(
                    profiles,
                    &invoked,
                    &flags,
                    globals,
                    stdout_is_tty,
                    env_format,
                    store_override,
                );
            }
            if results::supports(&invoked.spec) {
                return results::Invocation {
                    profiles,
                    invoked: &invoked,
                    flags: &flags,
                    globals,
                    stdout_is_tty,
                    env_format,
                    store_override,
                    warning_output,
                }
                .execute();
            }
            fail_with(
                &KerykeionError::InternalError(format!(
                    "registered call target {} has no acquisition owner",
                    invoked.spec
                )),
                globals.traceback,
            )
        }
    }
}

#[cfg(test)]
mod dispatch_closure {
    use super::results;

    /// Every registered factory member reaches one actual acquisition branch.
    /// Bare descriptors also reach their real owner; no second list is kept.
    #[test]
    fn native_registry_targets_have_one_acquisition_owner() {
        let mut targets = std::collections::HashSet::new();
        let mut bare = std::collections::HashSet::new();
        for owner in crate::call::cli_targets::list_targets() {
            if !owner.is_class {
                let resolved = crate::call::cli_targets::resolve_target(owner.owner)
                    .expect("listed bare export resolves through existing metadata");
                assert!(resolved.member.is_none());
                assert!(super::function_specs(resolved.owner).is_some());
                assert!(bare.insert(owner.owner), "duplicate bare descriptor");
                assert!(crate::call_bare::owns(owner.owner));
                assert!(results::supports(owner.owner));
                assert!(!crate::call_events::supports(owner.owner));
                assert!(!crate::call_charts::owns(owner.owner));
                assert!(!crate::call_subjects::owns(owner.owner));
                assert!(!crate::call_techniques::owns(owner.owner));
                assert!(!results::reportable_supports(owner.owner));
                continue;
            }
            let specs = owner
                .members
                .iter()
                .map(|member| format!("{}.{}", owner.owner, member.name));
            for spec in specs {
                let resolved = crate::call::cli_targets::resolve_target(&spec)
                    .expect("listed factory member resolves through existing metadata");
                assert_eq!(resolved.owner, owner.owner);
                assert!(resolved.member.is_some());
                assert!(
                    targets.insert(spec.clone()),
                    "duplicate registry target: {spec}"
                );
                let owners = [
                    ("techniques", crate::call_techniques::owns(&spec)),
                    ("reportable", results::reportable_supports(&spec)),
                    ("subjects", crate::call_subjects::owns(&spec)),
                    ("events", crate::call_events::supports(&spec)),
                    ("charts", crate::call_charts::owns(&spec)),
                ];
                assert_eq!(
                    owners.iter().filter(|(_, owns)| *owns).count(),
                    1,
                    "registry target {spec} must have exactly one acquisition owner: {owners:?}"
                );
                let aggregate = results::supports(&spec);
                assert_eq!(
                    aggregate,
                    owners.iter().any(|(name, owns)| *name != "events" && *owns),
                    "result dispatch disagrees with its actual leaf owner: {spec}"
                );
                assert_ne!(
                    aggregate,
                    crate::call_events::supports(&spec),
                    "outer dispatch must choose exactly one route: {spec}"
                );
            }
        }
        assert_eq!(
            targets.len(),
            97,
            "native registry cardinality changed; review ownership"
        );
        assert_eq!(bare.len(), 3, "bare registry descriptors changed");
        let absent = "AbsentFactory.absent";
        assert!(!crate::call_bare::owns(absent));
        assert!(!results::supports(absent));
        assert!(!crate::call_events::supports(absent));
    }
}
