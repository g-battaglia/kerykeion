//! Canonical owned and borrowed chart-subject classes and raw model admission.
//!
//! Each owned variant holds the existing complete model in one Box. Common
//! geometry is borrowed through SubjectRef; class-specific parents and return
//! kind remain in their original owners. No dated metadata is synthesized.

use super::{DualChartData, SingleChartData};
use crate::{
    foundation::{
        error::{KerykeionError, Result},
        model_validation::document,
        models::{Subject, SubjectRef},
    },
    subjects::composite::CompositeSubject,
    techniques::returns::{ReturnSubject, ReturnType},
};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

/// One original canonical chart-subject borrow, with no copied geometry.
#[derive(Debug, Clone, Copy)]
pub enum ChartSubjectRef<'a> {
    /// Dated natal subject.
    Dated(&'a Subject),
    /// Composite model retaining both actual parents and its own base fields.
    Composite(&'a CompositeSubject),
    /// Planetary return retaining its kind and optional place/instant metadata.
    Return(&'a ReturnSubject),
}

impl<'a> ChartSubjectRef<'a> {
    /// Borrow the actual common geometry/configuration without requiring dates.
    pub fn fields(self) -> SubjectRef<'a> {
        match self {
            Self::Dated(model) => model.into(),
            Self::Composite(model) => model.subject.as_ref().into(),
            Self::Return(model) => model.subject.as_ref().into(),
        }
    }

    /// Return kind only when the original canonical model is a return.
    pub fn return_type(self) -> Option<ReturnType> {
        match self {
            Self::Return(model) => Some(model.return_type),
            Self::Dated(_) | Self::Composite(_) => None,
        }
    }

    /// Clone the original canonical owner into the matching boxed class.
    /// No geometry, optional metadata or parent fields are projected or filled.
    pub fn to_owned(self) -> AnySubject {
        match self {
            Self::Dated(model) => AnySubject::Dated(Box::new(model.clone())),
            Self::Composite(model) => AnySubject::Composite(Box::new(model.clone())),
            Self::Return(model) => AnySubject::Return(Box::new(model.clone())),
        }
    }
}

impl<'a> From<&'a Subject> for ChartSubjectRef<'a> {
    fn from(model: &'a Subject) -> Self {
        Self::Dated(model)
    }
}
impl<'a> From<&'a CompositeSubject> for ChartSubjectRef<'a> {
    fn from(model: &'a CompositeSubject) -> Self {
        Self::Composite(model)
    }
}
impl<'a> From<&'a ReturnSubject> for ChartSubjectRef<'a> {
    fn from(model: &'a ReturnSubject) -> Self {
        Self::Return(model)
    }
}
impl<'a> From<&'a AnySubject> for ChartSubjectRef<'a> {
    fn from(model: &'a AnySubject) -> Self {
        model.as_ref()
    }
}

/// One complete canonical subject, retaining its actual nominal class.
///
/// Serialization delegates directly to that model's flat public document. All
/// three payloads are boxed so generic chart slots do not inline full models.
/// Deserialization uses the existing raw-value model readers, rather than an
/// untagged Serde buffer that would erase schema-directed scalar requests.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
pub enum AnySubject {
    /// Existing dated subject and its required civil/location metadata.
    Dated(Box<Subject>),
    /// Existing composite model and its two independently stored dated parents.
    Composite(Box<CompositeSubject>),
    /// Existing planetary-return model with optional base metadata.
    Return(Box<ReturnSubject>),
}

impl AnySubject {
    /// Borrow the original class without serializing, cloning or revalidating it.
    pub fn as_ref(&self) -> ChartSubjectRef<'_> {
        match self {
            Self::Dated(model) => ChartSubjectRef::Dated(model),
            Self::Composite(model) => ChartSubjectRef::Composite(model),
            Self::Return(model) => ChartSubjectRef::Return(model),
        }
    }

    /// Read the existing canonical JSON union in its established model rank.
    ///
    /// A valid composite's required parents outrank dated fields; a valid dated
    /// subject outranks the return kind. The secondary chart union excludes
    /// composites, selected by `allow_composite`. Each arm retains its own raw
    /// derivation, scalar declaration and ordered validators. A checked integer
    /// capacity failure cannot silently relabel a higher-ranked valid class.
    /// No chart calculation, ISO-derived civil fields or model dump occurs.
    ///
    /// # Errors
    /// Propagates the selected model's schema, validator or checked-capacity
    /// error. The final return arm reports malformed documents after the other
    /// structurally valid classes have been tried.
    pub fn from_model_document(raw: &Value, allow_composite: bool) -> Result<Self> {
        if allow_composite {
            match Self::composite_from_model_document(raw) {
                Ok(model) => return Ok(model),
                Err(error) if document::is_integer_capacity(&error) => return Err(error),
                Err(_) => {}
            }
        }
        match crate::subjects::subject::dated_subject_from_model_document(raw) {
            Ok(model) => return Ok(Self::Dated(model)),
            Err(error) if document::is_integer_capacity(&error) => return Err(error),
            Err(_) => {}
        }
        Self::return_from_model_document(raw)
    }

    /// Read only the actual composite declaration, including its parent owners.
    /// The composite owner performs base, parent and frame validation; this
    /// boundary adds no wheel-layout projection or required dated metadata.
    ///
    /// # Errors
    /// Returns the existing composite schema and ordered-validator errors.
    pub fn composite_from_model_document(raw: &Value) -> Result<Self> {
        Self::composite_from_ordered_model_document(raw, None)
    }

    /// Use the same composite decoder with optional original ordered operands.
    /// Ordered JSON changes diagnostic input representation only.
    pub(crate) fn composite_from_ordered_model_document(
        raw: &Value,
        ordered: Option<&crate::foundation::json::Value>,
    ) -> Result<Self> {
        crate::subjects::composite::composite_from_ordered_model_document_with(
            raw,
            ordered,
            |prepared| {
                document::numeric_fields::<Box<CompositeSubject>>(&prepared)
                    .map_err(|error| KerykeionError::InvalidConfiguration(error.to_string()))
            },
        )
        .map(Self::Composite)
    }

    /// Read only the actual return declaration, ignoring its source-unknown
    /// civil extras while preserving all optional base values and return kind.
    ///
    /// # Errors
    /// Returns the existing return schema and ordered-validator errors.
    pub fn return_from_model_document(raw: &Value) -> Result<Self> {
        Self::return_from_ordered_model_document(raw, None)
    }

    /// Retain ordered diagnostics before the same return decoder ignores extras.
    /// Original and prepared fields remain distinct through their existing owner.
    pub(crate) fn return_from_ordered_model_document(
        raw: &Value,
        ordered: Option<&crate::foundation::json::Value>,
    ) -> Result<Self> {
        crate::techniques::returns::return_subject_from_ordered_model_document_with(
            raw,
            ordered,
            |mut prepared| {
                if let Some(fields) = prepared.as_object_mut() {
                    for field in ["year", "month", "day", "hour", "minute"] {
                        fields.remove(field);
                    }
                }
                document::numeric_fields::<Box<ReturnSubject>>(&prepared)
                    .map_err(|error| KerykeionError::InvalidConfiguration(error.to_string()))
            },
        )
        .map(Self::Return)
    }
}

impl<'de> Deserialize<'de> for AnySubject {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        let raw = Value::deserialize(deserializer)?;
        Self::from_model_document(&raw, true).map_err(serde::de::Error::custom)
    }
}

/// Ignore exactly the native root sidecars absent from the Source declarations.
///
/// Ordinary documents remain borrowed. When extras exist, only the original raw
/// mapping is filtered, before its actual declaration can validate those native
/// fields. Nested models and every public field remain untouched. The output
/// serializer owns the shared name classification; no model is serialized or
/// reconstructed by this input boundary.
fn source_document(raw: &Value) -> std::borrow::Cow<'_, Value> {
    let Value::Object(fields) = raw else {
        return std::borrow::Cow::Borrowed(raw);
    };
    if !fields
        .keys()
        .any(|key| super::chart_serialization::private_field(key))
    {
        return std::borrow::Cow::Borrowed(raw);
    }
    std::borrow::Cow::Owned(Value::Object(
        fields
            .iter()
            .filter(|(key, _)| !super::chart_serialization::private_field(key))
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect(),
    ))
}

/// Decode the existing single declaration, then attach its actual child owner.
/// Supplied analyses move unchanged; canonical return metadata follows only the
/// selected class. No location/instant is derived and no calculation runs.
fn read_single(raw: &Value) -> Result<Box<SingleChartData<AnySubject>>> {
    let canonical = source_document(raw);
    let chart: Box<SingleChartData<Value>> = document::numeric_fields(canonical.as_ref())
        .map_err(|error| KerykeionError::InvalidConfiguration(error.to_string()))?;
    if chart.chart_type.is_dual() {
        return Err(KerykeionError::InvalidConfiguration(
            "invalid single-chart type".into(),
        ));
    }
    let subject = AnySubject::from_model_document(&chart.subject, true)?;
    let kind = subject.as_ref().return_type();
    let mut chart = (*chart).map_subject(|_| subject);
    chart.single_return_type = kind;
    Ok(Box::new(chart))
}

/// Decode the existing dual declaration and its two distinct subject unions.
/// Raw analyses remain model-owned; the secondary union excludes composites.
/// Return labels follow the actual selected classes rather than supplied extras.
fn read_dual(raw: &Value) -> Result<Box<DualChartData<AnySubject, AnySubject>>> {
    let canonical = source_document(raw);
    let chart: Box<DualChartData<Value, Value>> = document::numeric_fields(canonical.as_ref())
        .map_err(|error| KerykeionError::InvalidConfiguration(error.to_string()))?;
    if !chart.chart_type.is_dual() {
        return Err(KerykeionError::InvalidConfiguration(
            "invalid dual-chart type".into(),
        ));
    }
    let first = AnySubject::from_model_document(&chart.first_subject, true)?;
    let second = AnySubject::from_model_document(&chart.second_subject, false)?;
    let first_kind = first.as_ref().return_type();
    let second_kind = second.as_ref().return_type();
    let mut chart = (*chart).map_subjects(|_| first, |_| second);
    chart.first_return_type = first_kind;
    chart.second_return_type = second_kind;
    Ok(Box::new(chart))
}

/// Reuse single raw-model admission for the native enum's canonical payload.
/// This avoids an untagged buffer and retains its child scalar/validator order.
pub(super) fn deserialize_single<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Box<SingleChartData<AnySubject>>, D::Error> {
    let raw = Value::deserialize(deserializer)?;
    read_single(&raw).map_err(serde::de::Error::custom)
}

/// Reuse dual raw-model admission for the native enum's canonical payload.
/// In particular a secondary Composite cannot bypass its narrower declaration.
pub(super) fn deserialize_dual<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Box<DualChartData<AnySubject, AnySubject>>, D::Error> {
    let raw = Value::deserialize(deserializer)?;
    read_dual(&raw).map_err(serde::de::Error::custom)
}

/// Decode one supplied chart shape using the original generic declarations.
/// Analyses remain in that schema, and raw subject slots are replaced by their
/// actual canonical owners after each child's existing validation. No supplied
/// analysis is recomputed; angles remain degrees and stored epochs UT days.
///
/// # Errors
/// Returns schema, model and literal errors; checked integer capacity retains
/// its original diagnostic after both top-level shapes have been considered.
pub(super) fn read_chart(raw: &Value) -> Result<super::ChartData> {
    let first_error = match read_single(raw) {
        Ok(chart) => return Ok(super::ChartData::CanonicalSingle(chart)),
        Err(error) => error,
    };
    match read_dual(raw) {
        Ok(chart) => Ok(super::ChartData::CanonicalDual(chart)),
        Err(_) if document::is_integer_capacity(&first_error) => Err(first_error),
        Err(error) => Err(error),
    }
}
