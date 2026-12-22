//! One-pass public civil-model extraction for native time-lord factories.

use kerykeion_core::foundation::time::CivilBirthMoment;
use pyo3::prelude::*;

/// Capture the declared civil fields and timezone without running a serializer.
///
/// Public model declarations distinguish absent fields such as split seconds
/// from actual data. Non-model civil inputs use the same optional public reads.
/// Numeric/string extraction and genuine accessor failures propagate unchanged.
pub(crate) fn civil_fields(
    subject: &Bound<'_, PyAny>,
) -> PyResult<(CivilBirthMoment, Option<String>)> {
    let declarations = super::models::declared_fields(subject)?;
    let field = |name: &str| {
        if let Some(declarations) = &declarations
            && !declarations.contains(&name)
        {
            return Ok(subject.py().None().into_bound(subject.py()));
        }
        crate::canonical::optional_attr(subject, name)
    };
    Ok((
        CivilBirthMoment {
            year: field("year")?.extract()?,
            month: field("month")?.extract()?,
            day: field("day")?.extract()?,
            hour: field("hour")?.extract()?,
            minute: field("minute")?.extract()?,
            seconds: field("seconds")?.extract()?,
            local_iso: field("iso_formatted_local_datetime")?.extract()?,
            utc_iso: field("iso_formatted_utc_datetime")?.extract()?,
        },
        field("tz_str")?.extract()?,
    ))
}
