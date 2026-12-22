//! Shared zodiac-option and range admission over current or typed primitives.
//! Normalization, given-field filtering and mapping expansion remain existing
//! services. This owner selects their original stages without parsing dates.

use super::{KerykeionError, RangeQuery, ZodiacOptions};

/// Operations actually consumed by zodiac keyword construction and its handler.
pub trait ZodiacCalls {
    /// Original optional value, without truth-based omission.
    type Value: Clone;
    /// Current dictionary or native zodiac fields.
    type Fields;
    /// Captured current normalizer or the existing typed normalization service.
    type Normalizer;
    /// Original import, callback or assignment error.
    type Error;
    /// Invoke existing given-field construction for the sidereal mode first.
    fn mode_fields(&self, mode: &Self::Value) -> Result<Self::Fields, Self::Error>;
    /// None-only admission of a zodiac argument.
    fn absent(&self, value: &Self::Value) -> bool;
    /// Capture/import the normalizer outside the narrow ValueError handler.
    fn normalizer(&self) -> Result<Self::Normalizer, Self::Error>;
    /// Invoke the captured normalizer with the original value.
    fn normalize(
        &self,
        normalizer: &Self::Normalizer,
        value: &Self::Value,
    ) -> Result<Self::Value, Self::Error>;
    /// Assign after normalization, retaining current mapping errors.
    fn assign(&self, fields: &mut Self::Fields, value: Self::Value) -> Result<(), Self::Error>;
    /// Match only the current ValueError handler class.
    fn catches(&self, error: &Self::Error) -> Result<bool, Self::Error>;
    /// Install original handled-error state while projecting its replacement.
    fn handled(
        &self,
        error: &Self::Error,
        body: impl FnOnce() -> Result<Self::Fields, Self::Error>,
    ) -> Result<Self::Fields, Self::Error>;
    /// Construct current ValueError from None with the shared literal message.
    fn invalid(&self, message: &'static str) -> Self::Error;
}

/// Build mode fields before importing a supplied zodiac normalizer; wrap only
/// its or the assignment's ValueError. All other failures propagate unchanged.
pub fn zodiac<A: ZodiacCalls>(a: &A, values: &[A::Value; 2]) -> Result<A::Fields, A::Error> {
    let mut fields = a.mode_fields(&values[1])?;
    if !a.absent(&values[0]) {
        let normalizer = a.normalizer()?;
        let result = a
            .normalize(&normalizer, &values[0])
            .and_then(|value| a.assign(&mut fields, value));
        if let Err(error) = result {
            if !a.catches(&error)? {
                return Err(error);
            }
            return a.handled(&error, || {
                Err(a.invalid("--zodiac must be Tropical or Sidereal"))
            });
        }
    }
    Ok(fields)
}

/// Range-specific capabilities; list fields remain protocol packing, not a new
/// sampling/search/configuration policy. Typed callers have no extra-list input.
pub trait RangeCalls {
    /// Original optional argument or native text operand.
    type Value: Clone;
    /// Current zodiac dictionary or native zodiac options.
    type Options;
    /// Raw list keyword dictionary or the typed signature's empty list pack.
    type Lists;
    /// Current tuple or public native RangeQuery.
    type Output;
    /// Existing validation, callback or mapping error.
    type Error;
    /// None-only missing-bound test.
    fn absent(&self, value: &Self::Value) -> bool;
    /// Capture the current error class before formatting cmd plus literal suffix.
    fn refusal(&self, cmd: &Self::Value, suffix: &'static str) -> Self::Error;
    /// Call the current zodiac helper, preserving replacements and raw operands.
    fn zodiac(
        &self,
        zodiac: &Self::Value,
        mode: &Self::Value,
    ) -> Result<Self::Options, Self::Error>;
    /// Existing given/keyword expansion and final tuple or typed field packing.
    fn pack(
        &self,
        start: &Self::Value,
        end: &Self::Value,
        options: Self::Options,
        lists: &Self::Lists,
    ) -> Result<Self::Output, Self::Error>;
}

/// Refuse absent bounds before zodiac callbacks, then pack the original fields.
/// Bounds remain unparsed and None alone counts as missing; empty text survives.
pub fn range<A: RangeCalls>(
    a: &A,
    values: &[A::Value; 5],
    lists: &A::Lists,
) -> Result<A::Output, A::Error> {
    let [cmd, start, end, zodiac, mode] = values;
    if a.absent(start) || a.absent(end) {
        return Err(a.refusal(cmd, " needs --from and --to"));
    }
    let options = a.zodiac(zodiac, mode)?;
    a.pack(start, end, options, lists)
}

/// Normalize the optional zodiac flag. The sidereal mode retains its raw value
/// until the selected factory's existing validation stage.
pub(super) fn typed_zodiac(
    zodiac: Option<&str>,
    mode: Option<&str>,
) -> kerykeion_core::foundation::error::Result<ZodiacOptions> {
    Ok(ZodiacOptions {
        zodiac_type: zodiac
            .map(super::normalize_zodiac_type)
            .transpose()?
            .map(str::to_owned),
        sidereal_mode: mode.map(str::to_owned),
    })
}

/// Refuse either missing bound before zodiac validation, leaving present text unparsed.
pub(super) fn typed_range(
    command: &str,
    start: Option<&str>,
    end: Option<&str>,
    zodiac: Option<&str>,
    mode: Option<&str>,
) -> kerykeion_core::foundation::error::Result<RangeQuery> {
    let (Some(start), Some(end)) = (start, end) else {
        return Err(KerykeionError::InvalidConfiguration(format!(
            "{command} needs --from and --to"
        )));
    };
    let options = typed_zodiac(zodiac, mode)?;
    Ok(RangeQuery {
        start: start.to_owned(),
        end: end.to_owned(),
        zodiac_type: options.zodiac_type,
        sidereal_mode: options.sidereal_mode,
    })
}

#[cfg(test)]
mod tests {
    use super::super::{range_query, zodiac_kwargs};

    /// Bound refusal precedes normalization; present empty text is retained and
    /// public typed mode fields are omitted only for None, as in given().
    #[test]
    fn missing_bounds_precede_zodiac_and_empty_fields_survive() {
        let error = range_query("cmd", None, Some("end"), Some("invalid"), None).unwrap_err();
        assert_eq!(error.to_string(), "cmd needs --from and --to");
        let query = range_query("cmd", Some(""), Some(""), Some("tropic"), Some("")).unwrap();
        assert_eq!((query.start.as_str(), query.end.as_str()), ("", ""));
        assert_eq!(query.zodiac_type.as_deref(), Some("Tropical"));
        assert_eq!(query.sidereal_mode.as_deref(), Some(""));
        let options = zodiac_kwargs(None, Some("")).unwrap();
        assert_eq!(options.zodiac_type, None);
        assert_eq!(options.sidereal_mode.as_deref(), Some(""));
        assert_eq!(
            zodiac_kwargs(Some("invalid"), None)
                .unwrap_err()
                .to_string(),
            "--zodiac must be Tropical or Sidereal"
        );
    }
}
