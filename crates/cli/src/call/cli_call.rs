//! `call` argument validation and dispatch planning.
//!
//! This module ports the pure validation semantics the pinned
//! `kerykeion-cli` 6.0.3 `commands/call.py` dispatcher enforces before
//! touching the profile store or the factories: the missing-target guard,
//! the `--param key=value` item shape (the `=` split, the key strip, the
//! unknown-key refusal over the target's own parameter names), the
//! annotation coercion ([`plan_call`] threads the real
//! [`coerce_value`](crate::call::cli_introspect::coerce_value) through the
//! target's merged parameter set, method winning on duplicate names like
//! the pin's `{**init, **method}` merge) and the `-s`/`-S` subject-slot
//! assignment ([`bind_subject_slots`], with slots read off the real
//! [`explain`] classification, like the
//! pin). [`plan_call`] additionally pins the dispatch order (`--list`
//! short-circuits before the missing-target guard and before any
//! resolution; `--explain` returns after resolution and before the
//! `--param` loop; the `--param` loop runs before subject binding) and the
//! init/method kwarg split the invocation block performs (a name present in
//! both sets is sent to both; [`explain`]
//! display keeps the method entry only). Every failure message is
//! byte-exact with the pinned `ValueError` text, carried as
//! [`KerykeionError::InvalidConfiguration`] (the typed analogue of invalid
//! CLI input).
//!
//! Python compatibility: `None` as a runtime value keeps the source meaning
//! everywhere — "flag not given", distinct from any given value (including
//! the empty string, which the pin treats as a given target name and hands
//! to the registry). The registry resolution (`resolve_target`) and the
//! profile-store resolution (`resolve_subject`) stay outside this module:
//! the caller resolves the target name first (unless `--list` was passed,
//! which needs no target), hands the [`ResolvedShape`] to [`plan_call`],
//! emits [`CallPlan::List`] / [`CallPlan::Explain`] payloads and resolves each
//! [`CallArgValue::Subject`] profile spec before
//! invoking the factory with the [`InvokePlan::init_kwargs`] /
//! [`InvokePlan::method_kwargs`] split. Required-parameter enforcement is
//! the factory call's job: like the pin, the planner happily produces a
//! plan with unfilled required parameters (the pinned `TypeError` then
//! surfaces at invocation, not as a dispatcher `ValueError`).
//!
//! Reference: `validation/references/reference-cli-call/cases.json` (item shapes and
//! slot errors; dumped by `tools/reference/dump_cli_call_reference.py`) and
//! `validation/references/reference-cli-call-dispatch/cases.json` (dispatch order,
//! coercion passthrough, explain payloads and the init/method split over
//! synthetic recording factories; dumped by
//! `tools/reference/dump_cli_call_dispatch_reference.py` by running the real pinned
//! `introspect.py` + `commands/call.py` with stubbed `kerykeion_cli` /
//! `kerykeion` imports, recording stub subjects and factory invocations,
//! no backend import).
//!
//! # Examples
//!
//! ```rust
//! use kerykeion_cli::call::cli_call::{bind_subject_slots, check_call_target, parse_param_item};
//!
//! assert!(check_call_target(None).is_err());
//! assert!(check_call_target(Some("ProfectionsFactory.from_subject")).is_ok());
//!
//! let known = ["subject", "target_date"];
//! let (key, raw) = parse_param_item("target_date=2025-06-01", "ProfectionsFactory.from_subject", &known)
//!     .expect("valid item");
//! assert_eq!((key.as_str(), raw.as_str()), ("target_date", "2025-06-01"));
//!
//! let bound = bind_subject_slots("ProfectionsFactory.from_subject", &["subject"], Some("ada"), None)
//!     .expect("slot fits");
//! assert_eq!(bound, vec![("subject".to_owned(), "ada".to_owned())]);
//! ```

use crate::call::cli_introspect::{
    CoercedValue, ParamInfo, ParamSpec, coerce_value_with_reader, explain,
};
use crate::call::cli_targets::{ParamKind, TargetParam};
use crate::call::cli_validation::py_repr;
use kerykeion_core::foundation::error::{KerykeionError, Result};

/// Text shared by typed planning and current live target dispatch.
/// No target representation or backend selection is embedded in the message.
pub const MISSING_TARGET: &str = "call needs a target (Factory.method) or --list.";

/// Subject-slot refusal suffix shared by typed and live ordered binders.
/// Index zero is the first profile; every later index uses the second refusal.
pub fn subject_slot_refusal(index: usize) -> &'static str {
    if index == 0 {
        " has no subject parameter; -s is not used here."
    } else {
        " has fewer than two subject parameters; -S is not used here."
    }
}

/// The `call` missing-target guard.
///
/// The pin raises before resolving anything when no target was given and
/// `--list` was not passed (`if target_arg is None`). The `--list`
/// short-circuit is [`plan_call`] arm 1 in this same module: this guard
/// covers exactly the `None` arm.
///
/// # Errors
///
/// Returns [`KerykeionError::InvalidConfiguration`] with the verbatim pinned
/// text (`call needs a target (Factory.method) or --list.`) for `None`.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_call::check_call_target;
///
/// assert!(check_call_target(None).is_err());
/// // The empty string is a *given* name: the pin hands it to the registry.
/// assert!(check_call_target(Some("")).is_ok());
/// ```
pub fn check_call_target(target: Option<&str>) -> Result<()> {
    if target.is_none() {
        return Err(KerykeionError::InvalidConfiguration(
            MISSING_TARGET.to_owned(),
        ));
    }
    Ok(())
}

/// Split one `--param key=value` item and check the key against the target.
///
/// The pin splits at the first `=` (`item.split("=", 1)`), strips the key
/// only (`key.strip()` — the raw value keeps its padding for the coercion
/// to interpret) and refuses unknown keys before any coercion runs, so a
/// typo can never execute the library with defaults and no error. `known`
/// is the target's own parameter set (`{**init_params, **method_params}`);
/// the error lists it in code-point order (`sorted(known)`), like the pin
/// (byte-lexicographic `sort_unstable` over UTF-8 coincides with it).
///
/// Annotation coercion runs in [`plan_call`] through the real
/// `coerce_value`: this function returns the stripped key with the raw value.
///
/// # Errors
///
/// Returns [`KerykeionError::InvalidConfiguration`] with the verbatim pinned
/// text for items without `=` (`--param expects key=value, got ...`) and
/// for unknown keys (`--param ... is not a parameter of ... (known: ...)`).
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_call::parse_param_item;
///
/// let known = ["subject", "target_date"];
/// // Values keep their padding; only the key is stripped.
/// let (key, raw) = parse_param_item(" target_date = 2025-06-01", "ProfectionsFactory.from_subject", &known)
///     .expect("valid item");
/// assert_eq!((key.as_str(), raw.as_str()), ("target_date", " 2025-06-01"));
/// assert!(parse_param_item("bare", "ProfectionsFactory.from_subject", &known).is_err());
/// assert!(parse_param_item("dat=2025-06-01", "ProfectionsFactory.from_subject", &known).is_err());
/// // Non-ASCII names sort in code-point order on both sides (`sorted` on
/// // the pin, byte order over UTF-8 here): `Arch, zulu, éclair`.
/// let known = ["éclair", "zulu", "Arch"];
/// let err = parse_param_item("!=1", "Spec.method", &known).expect_err("unknown key");
/// assert_eq!(
///     err.to_string(),
///     "--param '!' is not a parameter of Spec.method (known: Arch, zulu, éclair)"
/// );
/// ```
pub fn parse_param_item(item: &str, spec: &str, known: &[&str]) -> Result<(String, String)> {
    let Some((raw_key, raw_value)) = item.split_once('=') else {
        return Err(KerykeionError::InvalidConfiguration(format!(
            "--param expects key=value, got {}",
            py_repr(item)
        )));
    };
    let key = raw_key.trim();
    if !known.contains(&key) {
        let mut ordered: Vec<&str> = known.to_vec();
        ordered.sort_unstable();
        return Err(KerykeionError::InvalidConfiguration(format!(
            "--param {} is not a parameter of {} (known: {})",
            py_repr(key),
            spec,
            ordered.join(", ")
        )));
    }
    Ok((key.to_owned(), raw_value.to_owned()))
}

/// Assign the `-s`/`-S` profile specs to the target's subject slots, in order.
///
/// `slots` are the target's subject-parameter names in signature order
/// (the pin reads them off `introspect.explain`: parameters classified
/// `SUBJECT`). Each given profile binds the slot at its position; `None`
/// ("flag not given") binds nothing. The `-s` arm runs before `-S`, like
/// the pin, so a bad `-s` reports even when `-S` is also bad.
///
/// The profile-store resolution (`subject_resolver.resolve_subject`) and
/// the factory invocation belong to the caller. This function returns the
/// `(slot, profile)` bindings the resolver would consume.
///
/// # Errors
///
/// Returns [`KerykeionError::InvalidConfiguration`] with the verbatim pinned
/// text when `-s` names a profile but the target has no subject parameter,
/// or `-S` does while it has fewer than two.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_call::bind_subject_slots;
///
/// // One slot: `-s` binds, `-S` refuses.
/// let bound = bind_subject_slots("ProfectionsFactory.from_subject", &["subject"], Some("ada"), None)
///     .expect("fits");
/// assert_eq!(bound, vec![("subject".to_owned(), "ada".to_owned())]);
/// assert!(bind_subject_slots("ProfectionsFactory.from_subject", &["subject"], Some("ada"), Some("bob")).is_err());
/// // No slots at all: even `-s` refuses.
/// assert!(bind_subject_slots("SomeFactory.plain", &[], Some("ada"), None).is_err());
/// // Neither flag given binds nothing, on any target.
/// assert!(bind_subject_slots("SomeFactory.plain", &[], None, None).expect("no-op").is_empty());
/// ```
pub fn bind_subject_slots(
    spec: &str,
    slots: &[&str],
    first: Option<&str>,
    second: Option<&str>,
) -> Result<Vec<(String, String)>> {
    let mut bound = Vec::new();
    if let Some(profile) = first {
        if slots.is_empty() {
            return Err(KerykeionError::InvalidConfiguration(format!(
                "{spec}{}",
                subject_slot_refusal(0)
            )));
        }
        bound.push((slots[0].to_owned(), profile.to_owned()));
    }
    if let Some(profile) = second {
        if slots.len() < 2 {
            return Err(KerykeionError::InvalidConfiguration(format!(
                "{spec}{}",
                subject_slot_refusal(1)
            )));
        }
        bound.push((slots[1].to_owned(), profile.to_owned()));
    }
    Ok(bound)
}

/// A resolved `call` target as [`plan_call`] consumes it: the registry
/// shape (spec, instance flag, stripped parameter names) joined with the
/// signature-mapping slice's neutral annotations.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedShape {
    /// The verbatim `Factory.method` (or bare `function`) spec.
    pub spec: String,
    /// Whether the dispatcher must build an instance first (instance
    /// methods only, like the pin's `needs_instance`).
    pub needs_instance: bool,
    /// `__init__` parameters (`self` removed; only set for instance methods).
    pub init: Vec<ParamSpec>,
    /// Method parameters (`self`/`cls` removed).
    pub method: Vec<ParamSpec>,
}

/// The already-parsed flags for one `kerykeion call` invocation.
///
/// `None` keeps the source meaning everywhere — "flag not given". The
/// payload format flags (`-f` and `-o`) select rendering and output, and
/// are not part of the plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallFlags<'a> {
    /// The `target_arg` positional (`None` = not given).
    pub target: Option<&'a str>,
    /// Whether `--list` was passed.
    pub list: bool,
    /// Whether `--explain` was passed.
    pub explain: bool,
    /// The `-s` profile spec (`None` = flag not given).
    pub first_profile: Option<&'a str>,
    /// The `-S` profile spec (`None` = flag not given).
    pub second_profile: Option<&'a str>,
    /// The repeatable `--param key=value` items, in command-line order
    /// (empty when the flag was not given, like the pin's `param or []`).
    pub params: &'a [&'a str],
}

/// One planned `call` argument: a coerced `--param` value or a subject
/// binding site awaiting profile-store resolution.
#[derive(Debug, Clone, PartialEq)]
pub enum CallArgValue {
    /// A `--param` value coerced through the parameter's annotation.
    Param(CoercedValue),
    /// A `-s` / `-S` profile spec bound to a subject-classified slot; the
    /// CLI resolves it (the pin calls
    /// `subject_resolver.resolve_subject`) before invoking the factory.
    Subject(String),
}

/// The factory-invocation plan: the final kwargs with their init/method
/// routing.
#[derive(Debug, Clone, PartialEq)]
pub struct InvokePlan {
    /// The verbatim target spec that planned this invocation.
    pub spec: String,
    /// The final kwargs in pin insertion order (`--param` items first,
    /// then `-s` / `-S` bindings overwriting same-named entries in place,
    /// like the pin's `kwargs` dict).
    pub kwargs: Vec<(String, CallArgValue)>,
    /// The kwarg names routed to the constructor (`owner(**...)` for
    /// instance targets, like the pin).
    pub init_kwargs: Vec<String>,
    /// The kwarg names routed to the method (`getattr(...)(**...)`, like
    /// the pin; a name present in both sets is sent to both). For
    /// static/classmethod and bare-function targets the pin passes the
    /// whole dict, so every kwarg lands here.
    pub method_kwargs: Vec<String>,
    /// Whether the dispatcher must build an instance first.
    pub needs_instance: bool,
}

/// Collect the first missing required binding group from actual signature metadata.
///
/// The caller selects the constructor or method's original parameter slice and
/// runs this only at that callable's entry, after parameter coercion and supplied
/// profile resolution. Required positional names precede required keyword-only
/// names; each group keeps declaration order. Variadic/defaulted parameters are
/// omitted. Key presence alone binds a parameter, including an explicit null;
/// values are never inspected, converted or defaulted here.
///
/// The returned kind is PositionalOrKeyword for the positional group (including
/// positional-only declarations), or KeywordOnly. This is only requiredness
/// collection, not positional-only keyword admission or a second call binder.
/// None means every required key is present. No IO or application call occurs.
pub fn missing_required_arguments(
    parameters: &[TargetParam],
    invoked: &InvokePlan,
) -> Option<(ParamKind, Vec<&'static str>)> {
    for kind in [ParamKind::PositionalOrKeyword, ParamKind::KeywordOnly] {
        let missing: Vec<_> = parameters
            .iter()
            .filter(|parameter| {
                let same_group = match kind {
                    ParamKind::PositionalOrKeyword => matches!(
                        parameter.kind,
                        ParamKind::PositionalOnly | ParamKind::PositionalOrKeyword
                    ),
                    ParamKind::KeywordOnly => parameter.kind == ParamKind::KeywordOnly,
                    _ => unreachable!("fixed required-argument groups"),
                };
                parameter.required
                    && same_group
                    && !invoked
                        .kwargs
                        .iter()
                        .any(|(name, _)| name == parameter.name)
            })
            .map(|parameter| parameter.name)
            .collect();
        if !missing.is_empty() {
            return Some((kind, missing));
        }
    }
    None
}

/// What the `call` dispatcher decided; payload emission (`_emit` routing)
/// and factory invocation run in the caller.
#[derive(Debug, Clone, PartialEq)]
pub enum CallPlan {
    /// Emit `registry.list_targets()` (no target needed, no resolution).
    List,
    /// Emit the `--explain` rows for the resolved target.
    Explain(Vec<ParamInfo>),
    /// Invoke the factory with the planned kwargs and routing.
    Invoke(InvokePlan),
}

/// Plan one `kerykeion call` invocation, pinning the dispatcher order.
///
/// 1. `--list` short-circuits before the missing-target guard and before
///    any resolution (no target is needed).
/// 2. A missing target raises the verbatim guard text.
/// 3. `--explain` returns the [`explain`] rows after resolution (any
///    `--param` / `-s` / `-S` flags are ignored, like the pin).
/// 4. Each `--param` item splits at the first `=`, strips the key only,
///    is refused when unknown (over the merged parameter names, sorted
///    for display) and is coerced through the merged annotation (the
///    method entry winning on duplicate names, like the pin's
///    `{**init, **method}` merge); coercion failures propagate verbatim.
/// 5. `-s` / `-S` bind the subject-classified slots in order (the pin
///    reads them off `introspect.explain`); bindings overwrite
///    same-named `--param` entries in place.
/// 6. The final kwargs split into init/method routing by set membership
///    (a name present in both sets is sent to both, like the pin's
///    invocation block).
///
/// The registry resolution itself stays outside: pass `None` for `target`
/// only together with `flags.list` (any other `None` arm reports the
/// missing-target guard); pass `Some` once `registry.resolve_target` has
/// succeeded (resolution failures propagate from the caller with the
/// pinned message text).
///
/// # Errors
///
/// Returns [`KerykeionError::InvalidConfiguration`] with the verbatim
/// pinned text for the missing-target guard, malformed `--param` items,
/// unknown `--param` keys, coercion failures and subject-slot mismatches.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli_call::{CallFlags, CallPlan, ResolvedShape};
/// use kerykeion_cli::call::cli_introspect::{CliAnnotation, ParamDefault, ParamSpec};
/// use kerykeion_cli::call::cli_targets::ParamKind;
///
/// let shape = ResolvedShape {
///     spec: "StaticFactory.check".to_owned(),
///     needs_instance: false,
///     init: vec![],
///     method: vec![ParamSpec {
///         name: "verbose".to_owned(),
///         annotation: CliAnnotation::Bool,
///         kind: ParamKind::PositionalOrKeyword,
///         default: ParamDefault::Repr("False".to_owned()),
///         verbatim_annotation: None,
///     }],
/// };
/// let flags = CallFlags {
///     target: Some("StaticFactory.check"),
///     list: false,
///     explain: false,
///     first_profile: None,
///     second_profile: None,
///     params: &["verbose=yes"],
/// };
/// let plan = kerykeion_cli::call::cli_call::plan_call(Some(&shape), &flags).expect("valid plan");
/// assert!(matches!(plan, CallPlan::Invoke(_)));
/// ```
pub fn plan_call(target: Option<&ResolvedShape>, flags: &CallFlags<'_>) -> Result<CallPlan> {
    plan_call_with_reader(target, flags, &|path| std::fs::read_to_string(path))
}

/// Plan the same call with an explicit model-file input primitive.
/// List/explain and parameter admission retain their existing early returns;
/// only a model-file coercion consumes the reader. It is forwarded unchanged
/// through recursive coercions, without a host-read fallback. IO/path/JSON
/// diagnostics and later subject binding retain the original policy.
pub fn plan_call_with_reader(
    target: Option<&ResolvedShape>,
    flags: &CallFlags<'_>,
    read_file: &dyn Fn(&std::path::Path) -> std::io::Result<String>,
) -> Result<CallPlan> {
    if flags.list {
        return Ok(CallPlan::List);
    }
    let shape = match target {
        Some(shape) => shape,
        None => {
            check_call_target(flags.target)?;
            // A `Some("")` target with no resolved shape cannot happen
            // through the registry (the empty string is handed to
            // `resolve_target`, which refuses it there); reaching here
            // means the caller skipped resolution, which is a wiring bug.
            return Err(KerykeionError::InvalidConfiguration(
                MISSING_TARGET.to_owned(),
            ));
        }
    };
    if flags.explain {
        return Ok(CallPlan::Explain(explain(&shape.init, &shape.method)));
    }
    // The merged parameter set (`{**init, **method}`): the method entry
    // wins on duplicate names for both the known-key check and coercion.
    let mut merged: Vec<(&str, &ParamSpec)> =
        Vec::with_capacity(shape.init.len() + shape.method.len());
    for param in shape.init.iter().chain(shape.method.iter()) {
        if let Some(position) = merged.iter().position(|(name, _)| *name == param.name) {
            merged[position] = (merged[position].0, param);
        } else {
            merged.push((param.name.as_str(), param));
        }
    }
    let known: Vec<&str> = merged.iter().map(|(name, _)| *name).collect();
    let mut kwargs: Vec<(String, CallArgValue)> = Vec::new();
    for item in flags.params {
        let (key, raw) = parse_param_item(item, &shape.spec, &known)?;
        let annotation = merged
            .iter()
            .find(|(name, _)| *name == key)
            .map(|(_, param)| &param.annotation);
        // `parse_param_item` already refused unknown keys, so the
        // annotation always exists here.
        let Some(annotation) = annotation else {
            continue;
        };
        let value = coerce_value_with_reader(annotation, &raw, read_file)?;
        if let Some(slot) = kwargs.iter_mut().find(|(name, _)| *name == key) {
            slot.1 = CallArgValue::Param(value);
        } else {
            kwargs.push((key, CallArgValue::Param(value)));
        }
    }
    let explained = explain(&shape.init, &shape.method);
    let slots: Vec<&str> = explained
        .iter()
        .filter(|row| row.class == crate::call::cli_introspect::ParamClass::Subject)
        .map(|row| row.name.as_str())
        .collect();
    let bound = bind_subject_slots(
        &shape.spec,
        &slots,
        flags.first_profile,
        flags.second_profile,
    )?;
    for (slot, profile) in bound {
        let value = CallArgValue::Subject(profile);
        if let Some(entry) = kwargs.iter_mut().find(|(name, _)| *name == slot) {
            entry.1 = value;
        } else {
            kwargs.push((slot, value));
        }
    }
    let in_init = |name: &str| shape.init.iter().any(|param| param.name == name);
    let in_method = |name: &str| shape.method.iter().any(|param| param.name == name);
    let mut init_kwargs = Vec::new();
    let mut method_kwargs = Vec::new();
    for (name, _) in &kwargs {
        if in_init(name) {
            init_kwargs.push(name.clone());
        }
        if in_method(name) {
            method_kwargs.push(name.clone());
        }
    }
    Ok(CallPlan::Invoke(InvokePlan {
        spec: shape.spec.clone(),
        kwargs,
        init_kwargs,
        method_kwargs,
        needs_instance: shape.needs_instance,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_target_is_given_not_missing() {
        assert!(check_call_target(Some("")).is_ok());
    }

    #[test]
    fn param_value_may_hold_equals() {
        let (key, raw) =
            parse_param_item("expr=a=b", "Spec.method", &["expr"]).expect("first split wins");
        assert_eq!((key.as_str(), raw.as_str()), ("expr", "a=b"));
    }

    #[test]
    fn param_empty_key_is_unknown() {
        let err = parse_param_item("=1", "Spec.method", &["a"]).expect_err("empty key");
        assert_eq!(
            err.to_string(),
            "--param '' is not a parameter of Spec.method (known: a)"
        );
    }

    #[test]
    fn param_known_list_sorts_for_display() {
        let err = parse_param_item("z=1", "Spec.method", &["subject", "arch", "target_date"])
            .expect_err("unknown key");
        assert_eq!(
            err.to_string(),
            "--param 'z' is not a parameter of Spec.method (known: arch, subject, target_date)"
        );
    }

    #[test]
    fn first_slot_error_precedes_second() {
        let err = bind_subject_slots("Spec.method", &[], Some("ada"), Some("bob"))
            .expect_err("-s reports first");
        assert!(err.to_string().contains("-s is not used here"));
    }

    #[test]
    fn second_slot_uses_index_one() {
        let bound = bind_subject_slots("Spec.method", &["natal", "transit"], None, Some("bob"))
            .expect("second alone binds slot one");
        assert_eq!(bound, vec![("transit".to_owned(), "bob".to_owned())]);
    }

    use crate::call::cli_introspect::{CliAnnotation, ParamDefault, ParamSpec};
    use crate::call::cli_targets::ParamKind;

    fn spec(name: &str, annotation: CliAnnotation, default: ParamDefault) -> ParamSpec {
        ParamSpec {
            name: name.to_owned(),
            annotation,
            kind: ParamKind::PositionalOrKeyword,
            default,
            verbatim_annotation: None,
        }
    }

    #[test]
    fn plan_list_short_circuits_without_target() {
        let flags = CallFlags {
            target: None,
            list: true,
            explain: false,
            first_profile: None,
            second_profile: None,
            params: &[],
        };
        assert!(matches!(plan_call(None, &flags), Ok(CallPlan::List)));
    }

    #[test]
    fn plan_explain_ignores_params_and_profiles() {
        let shape = ResolvedShape {
            spec: "StaticFactory.check".to_owned(),
            needs_instance: false,
            init: vec![],
            method: vec![spec(
                "verbose",
                CliAnnotation::Bool,
                ParamDefault::Repr("False".to_owned()),
            )],
        };
        let flags = CallFlags {
            target: Some("StaticFactory.check"),
            list: false,
            explain: true,
            first_profile: Some("ada"),
            second_profile: None,
            params: &["verbose=bogus"],
        };
        let plan = plan_call(Some(&shape), &flags).expect("explain wins");
        assert!(matches!(plan, CallPlan::Explain(rows) if rows.len() == 1));
    }

    #[test]
    fn plan_dup_name_coerces_with_method_entry_and_routes_to_both() {
        use crate::call::cli_introspect::CoercedValue;

        let shape = ResolvedShape {
            spec: "DupNameFactory.run".to_owned(),
            needs_instance: true,
            init: vec![spec(
                "count",
                CliAnnotation::Int,
                ParamDefault::Repr("1".to_owned()),
            )],
            method: vec![
                spec(
                    "count",
                    CliAnnotation::Str,
                    ParamDefault::Repr("'2'".to_owned()),
                ),
                spec(
                    "extra",
                    CliAnnotation::Str,
                    ParamDefault::Repr("'e'".to_owned()),
                ),
            ],
        };
        let params = ["count=9"];
        let flags = CallFlags {
            target: Some("DupNameFactory.run"),
            list: false,
            explain: false,
            first_profile: None,
            second_profile: None,
            params: &params,
        };
        let plan = plan_call(Some(&shape), &flags).expect("valid plan");
        let CallPlan::Invoke(invoked) = plan else {
            panic!("expected an invoke plan");
        };
        // The method entry wins the merge, so `count` coerces as a string.
        assert_eq!(
            invoked.kwargs,
            vec![(
                "count".to_owned(),
                CallArgValue::Param(CoercedValue::Str("9".to_owned()))
            )]
        );
        // …while the invocation block sends the shared name to both sets.
        assert_eq!(invoked.init_kwargs, vec!["count".to_owned()]);
        assert_eq!(invoked.method_kwargs, vec!["count".to_owned()]);
    }

    #[test]
    fn plan_subject_binding_appends_after_params() {
        use crate::call::cli_introspect::CoercedValue;

        let shape = ResolvedShape {
            spec: "InstanceFactory.run".to_owned(),
            needs_instance: true,
            init: vec![],
            method: vec![
                spec("subject", CliAnnotation::Subject, ParamDefault::Required),
                spec(
                    "limit",
                    CliAnnotation::Int,
                    ParamDefault::Repr("5".to_owned()),
                ),
            ],
        };
        let params = ["limit=6"];
        let flags = CallFlags {
            target: Some("InstanceFactory.run"),
            list: false,
            explain: false,
            first_profile: Some("ada"),
            second_profile: None,
            params: &params,
        };
        let plan = plan_call(Some(&shape), &flags).expect("valid plan");
        let CallPlan::Invoke(invoked) = plan else {
            panic!("expected an invoke plan");
        };
        // `--param` entries come first, then the `-s` binding (the pin
        // assigns `kwargs[slot]` after the param loop, overwriting a
        // same-named entry in place).
        assert_eq!(
            invoked.kwargs,
            vec![
                (
                    "limit".to_owned(),
                    CallArgValue::Param(CoercedValue::Int(6))
                ),
                (
                    "subject".to_owned(),
                    CallArgValue::Subject("ada".to_owned())
                ),
            ]
        );
        assert!(invoked.init_kwargs.is_empty());
        assert_eq!(
            invoked.method_kwargs,
            vec!["limit".to_owned(), "subject".to_owned()]
        );
    }

    #[test]
    fn plan_missing_target_without_list_reports_guard() {
        let flags = CallFlags {
            target: None,
            list: false,
            explain: false,
            first_profile: None,
            second_profile: None,
            params: &[],
        };
        let error = plan_call(None, &flags).expect_err("missing target");
        assert_eq!(
            error.to_string(),
            "call needs a target (Factory.method) or --list."
        );
    }
    #[test]
    fn required_argument_groups_keep_signature_order_and_bound_nulls() {
        let mut invoked = InvokePlan {
            spec: "OwnedFixture.call".into(),
            kwargs: vec![],
            init_kwargs: vec![],
            method_kwargs: vec![],
            needs_instance: false,
        };
        let parameters = [
            TargetParam {
                name: "keyword_first",
                required: true,
                kind: ParamKind::KeywordOnly,
            },
            TargetParam {
                name: "args",
                required: true,
                kind: ParamKind::VarPositional,
            },
            TargetParam {
                name: "second",
                required: true,
                kind: ParamKind::PositionalOrKeyword,
            },
            TargetParam {
                name: "first",
                required: true,
                kind: ParamKind::PositionalOnly,
            },
            TargetParam {
                name: "kwargs",
                required: true,
                kind: ParamKind::VarKeyword,
            },
            TargetParam {
                name: "optional",
                required: false,
                kind: ParamKind::PositionalOrKeyword,
            },
            TargetParam {
                name: "keyword_last",
                required: true,
                kind: ParamKind::KeywordOnly,
            },
        ];
        assert_eq!(
            missing_required_arguments(&parameters, &invoked),
            Some((ParamKind::PositionalOrKeyword, vec!["second", "first"]))
        );
        for name in ["first", "second"] {
            invoked
                .kwargs
                .push((name.into(), CallArgValue::Param(CoercedValue::Null)));
        }
        assert_eq!(
            missing_required_arguments(&parameters, &invoked),
            Some((
                ParamKind::KeywordOnly,
                vec!["keyword_first", "keyword_last"]
            ))
        );
        for name in ["keyword_last", "keyword_first"] {
            invoked
                .kwargs
                .push((name.into(), CallArgValue::Param(CoercedValue::Null)));
        }
        assert_eq!(missing_required_arguments(&parameters, &invoked), None);
    }
}
