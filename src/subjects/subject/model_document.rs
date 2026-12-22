//! Validation of mutable, externally supplied subject documents.
use crate::foundation::enums::ZodiacType;
use crate::foundation::error::{KerykeionError, Result};
use crate::foundation::models::Subject;
use crate::foundation::systems::SiderealMode;

// ---------------------------------------------------------------------------
// Subject model-document validation
// ---------------------------------------------------------------------------

/// House-cusp document keys in house order (source `HOUSE_FIELD_NAMES`).
///
/// Used only to read the twelve cusp longitudes back off a model document
/// that predates the `coincident_house_cusps` field.
const HOUSE_DOCUMENT_FIELDS: [&str; 12] = [
    "first_house",
    "second_house",
    "third_house",
    "fourth_house",
    "fifth_house",
    "sixth_house",
    "seventh_house",
    "eighth_house",
    "ninth_house",
    "tenth_house",
    "eleventh_house",
    "twelfth_house",
];

/// Strict zodiac/ayanamsa invariant (source
/// `AstrologicalBaseModel._validate_user_ayanamsa`).
///
/// Unlike [`super::ChartConfiguration::validate`] this never defaults: the pin's
/// factory fills a missing sidereal mode before the model is built, but a
/// document naming a sidereal zodiac without a mode is ambiguous input and
/// is refused. The half-`USER`-definition refusal carries the pin's model
/// text verbatim; the factory reaches the same refusal through
/// [`super::ChartConfiguration::validate`].
///
/// # Errors
///
/// Returns [`KerykeionError::InvalidConfiguration`] with the pin's
/// `ValueError` sentence when the combination is impossible.
pub fn validate_ayanamsa_fields(
    zodiac_type: ZodiacType,
    sidereal_mode: Option<SiderealMode>,
    custom_ayanamsa_t0: Option<f64>,
    custom_ayanamsa_ayan_t0: Option<f64>,
) -> Result<()> {
    if zodiac_type == ZodiacType::Sidereal && sidereal_mode.is_none() {
        return Err(KerykeionError::InvalidConfiguration(
            "sidereal_mode is required when zodiac_type='Sidereal'.".to_owned(),
        ));
    }
    if sidereal_mode == Some(SiderealMode::User)
        && (custom_ayanamsa_t0.is_none() || custom_ayanamsa_ayan_t0.is_none())
    {
        return Err(KerykeionError::InvalidConfiguration(
            "custom_ayanamsa_t0 and custom_ayanamsa_ayan_t0 are both required when sidereal_mode is 'USER'."
                .to_owned(),
        ));
    }
    if custom_ayanamsa_t0.is_none() != custom_ayanamsa_ayan_t0.is_none() {
        return Err(KerykeionError::InvalidConfiguration(
            "custom_ayanamsa_t0 and custom_ayanamsa_ayan_t0 must be both set or both None."
                .to_owned(),
        ));
    }
    Ok(())
}

/// Coincident-cusp group shape (source
/// `AstrologicalBaseModel._each_group_is_a_real_crowd`).
///
/// A group names at least two existing houses in ascending order and no
/// house appears twice. Checks run in the pin's order — size, order, then
/// per house range before reuse — so the first refusal matches the pin's.
/// Typed groups use the same stage policy as the live validator; immutable
/// typed sorting/comparison primitives operate on the existing u8 house domain.
///
/// # Errors
///
/// Returns [`KerykeionError::InvalidConfiguration`] with the pin's
/// `ValueError` sentence naming the offending group or house.
pub fn check_coincident_groups(groups: &[Vec<u8>]) -> Result<()> {
    crate::foundation::model_validation::inputs::admission::check_groups(groups)
}

/// Derive `coincident_house_cusps` off a pre-a88 model document (source
/// `AstrologicalBaseModel._read_coincident_cusps_off_a_pre_a88_payload`).
///
/// Payloads serialized before 6.0.0a88 carry the twelve cusps but not the
/// field, and the field promises to be empty only when the twelve cusps
/// are distinct — so a missing field is read off the cusps instead of
/// defaulting to empty. A document naming the field, even as `[]`, is
/// taken at its word; an explicit `null` reads as absent, like the pin's
/// `is not None` check. A document without twelve readable cusps (not a
/// chart) returns a filtered document without the missing/null group field.
/// Degree strings use the shared native decimal parser, including surrounding
/// whitespace, Unicode decimal digits and underscores between digits.
///
/// # Errors
///
/// Propagates checked native document/primitive projection failures; malformed
/// float values are caught at the source's TypeError/ValueError perimeter.
pub fn derive_coincident_groups(
    document: &mut serde_json::Map<String, serde_json::Value>,
) -> Result<()> {
    let derived = crate::foundation::model_validation::inputs::admission::cusp_document(
        serde_json::Value::Object(document.clone()),
        &HOUSE_DOCUMENT_FIELDS,
    )?;
    let serde_json::Value::Object(derived) = derived else {
        return Err(KerykeionError::InvalidConfiguration(
            "expected derived subject mapping".into(),
        ));
    };
    *document = derived;
    Ok(())
}

/// Derive the same legacy cusp fields while retaining ordered JSON operands.
/// Only objects run the shared before-model policy; non-objects remain available
/// to the selected declaration's shape validator. No chart is calculated.
pub(crate) fn derive_ordered_coincident_groups(
    document: crate::foundation::json::Value,
) -> Result<crate::foundation::json::Value> {
    if !matches!(document, crate::foundation::json::Value::Object(_)) {
        return Ok(document);
    }
    crate::foundation::model_validation::inputs::admission::cusp_ordered_document(
        document,
        &HOUSE_DOCUMENT_FIELDS,
    )
}

/// Prepare one subject document through exactly one existing before-model leg.
/// Ordered input stays ordered through that same policy, then projects checked
/// typed values for the original decoder. Typed-only callers keep their existing
/// map representation; no missing value, numeric conversion or rule is invented.
pub(crate) fn prepare_subject_model_document(
    document: &serde_json::Value,
    ordered: Option<&crate::foundation::json::Value>,
) -> Result<(serde_json::Value, Option<crate::foundation::json::Value>)> {
    if let Some(ordered) = ordered {
        let ordered = derive_ordered_coincident_groups(ordered.clone())?;
        let document = ordered
            .value()
            .map_err(|error| KerykeionError::InvalidConfiguration(error.to_string()))?;
        Ok((document, Some(ordered)))
    } else if let Some(mut fields) = document.as_object().cloned() {
        derive_coincident_groups(&mut fields)?;
        Ok((serde_json::Value::Object(fields), None))
    } else {
        Ok((document.clone(), None))
    }
}

/// Run the pin's subject-model validators over an owned [`Subject`].
///
/// Covers the strict ayanamsa invariant plus the coincident-group shape.
/// Checks run groups first, then the ayanamsa invariant — the pin's
/// field-validator-then-after-validator order — so the first refusal
/// matches the pin's. Factory outputs always satisfy both (the
/// configuration was validated and the groups computed); the check bites
/// on hand-built or stored documents entering through
/// [`subject_from_model_document`].
///
/// # Errors
///
/// Returns [`KerykeionError::InvalidConfiguration`] with the pin's
/// `ValueError` sentence on the first failing invariant.
pub fn validate_subject_model(subject: Subject) -> Result<Subject> {
    check_subject_model(&subject)?;
    Ok(subject)
}

/// Validate borrowed subject fields without moving the complete model through
/// another Result frame. Group checks still precede the ayanamsa invariant;
/// no field is modified, defaulted or omitted by this ownership boundary.
pub(crate) fn check_subject_model<M>(subject: &Subject<M>) -> Result<()> {
    check_coincident_groups(&subject.coincident_house_cusps)?;
    validate_ayanamsa_fields(
        subject.zodiac_type,
        subject.sidereal_mode,
        subject.custom_ayanamsa_t0,
        subject.custom_ayanamsa_ayan_t0,
    )
}

/// Deserialize a user-supplied `AstrologicalSubjectModel` document.
///
/// Runs the pin's model validators: the pre-a88 coincident-cusp
/// derivation for documents that predate the field, ordered field/group
/// admission and the strict ayanamsa invariant. All `--param` subject
/// slots funnel through here, so a stored or hand-built document gets
/// the same verdicts as the pin's `model_validate`.
///
/// # Errors
///
/// Returns native field/decoder errors and the existing Kerykeion model-rule
/// errors. No chart or replacement model is calculated.
pub fn subject_from_model_document(document: &serde_json::Value) -> Result<Subject> {
    subject_from_model_document_with(document, |prepared| {
        check_dated_sect(&prepared)?;
        serde_json::from_value(prepared)
            .map_err(|error| KerykeionError::InvalidConfiguration(error.to_string()))
    })
}

/// Read a subject through a caller-selected scalar decoder and owned storage.
///
/// Raw-cusp derivation precedes decoding, then borrowed group/ayanamsa checks
/// run in their original order. The decoded owner is returned unchanged: a
/// boxed caller need not move the large Subject through an intermediate Result.
/// Existing Subject fields, units, defaults and serialization remain model-owned.
/// This hook does not select composite/return variants or calculate a chart.
///
/// # Errors
/// Propagates canonical derivation, decoder and model-validation errors in that
/// order. Non-object documents retain the existing subject refusal.
pub fn subject_from_model_document_with<T: std::borrow::Borrow<Subject>>(
    document: &serde_json::Value,
    decode: impl FnOnce(serde_json::Value) -> Result<T>,
) -> Result<T> {
    subject_document_with_ordered(document, None, |prepared, _| decode(prepared))
}

/// Keep optional ordered operands beside the actual prepared decoder input.
/// Public decoder signatures and the post-decode mutable-model guard stay intact.
fn subject_document_with_ordered<T: std::borrow::Borrow<Subject>>(
    document: &serde_json::Value,
    ordered: Option<&crate::foundation::json::Value>,
    decode: impl FnOnce(serde_json::Value, Option<&crate::foundation::json::Value>) -> Result<T>,
) -> Result<T> {
    if !document.is_object() {
        return Err(KerykeionError::InvalidConfiguration(
            "subject document must be an object".into(),
        ));
    }
    let (prepared, prepared_ordered) = prepare_subject_model_document(document, ordered)?;
    let subject = decode(prepared, prepared_ordered.as_ref())?;
    check_subject_model(subject.borrow())?;
    Ok(subject)
}

/// Admit the dated public subject model with shared non-strict scalar fields.
///
/// Raw-cusp derivation runs first. Unlike the base/native unknown-sect model,
/// this declaration requires a present, non-null is_diurnal bool. The existing
/// scalar decoder then admits each actual field, followed by the same ordered
/// group/ayanamsa checks. The complete model stays boxed throughout; no chart
/// is calculated and names, dates, enums and literal fields are not normalized.
/// Existing finite-float and signed-integer capacity limits remain explicit.
///
/// # Errors
/// Returns canonical object/derivation/required-field, scalar-decoder and model
/// validator failures in that order, preserving the owned capacity diagnostic.
pub fn dated_subject_from_model_document(document: &serde_json::Value) -> Result<Box<Subject>> {
    dated_subject_document(document, None)
}

/// Admit the same dated declaration with its original ordered JSON operand.
/// This is diagnostic metadata only; the original scalar decoder and model rules
/// own every value and error. The caller supplies the checked typed projection.
pub(crate) fn dated_subject_from_ordered_model_document(
    document: &serde_json::Value,
    ordered: &crate::foundation::json::Value,
) -> Result<Box<Subject>> {
    dated_subject_document(document, Some(ordered))
}

/// Share the dated field admission for typed and ordered reader entry points.
fn dated_subject_document(
    document: &serde_json::Value,
    ordered: Option<&crate::foundation::json::Value>,
) -> Result<Box<Subject>> {
    subject_document_with_ordered(document, ordered, |prepared, _| {
        check_dated_sect(&prepared)?;
        crate::foundation::model_validation::document::numeric_fields(&prepared)
            .map_err(|error| KerykeionError::InvalidConfiguration(error.to_string()))
    })
}

/// Check the dated-only sect field before its one actual scalar decoder.
/// Base subjects may represent unknown sect; dated public models may not.
/// Missing or null values produce a native admission error without deserializing
/// and discarding an additional complete Subject on the caller's stack.
fn check_dated_sect(document: &serde_json::Value) -> Result<()> {
    let sect = document
        .get("is_diurnal")
        .ok_or_else(|| KerykeionError::InvalidConfiguration("missing field `is_diurnal`".into()))?;
    if sect.is_null() {
        return Err(KerykeionError::InvalidConfiguration(
            "is_diurnal must not be null in an AstrologicalSubjectModel".into(),
        ));
    }
    Ok(())
}
