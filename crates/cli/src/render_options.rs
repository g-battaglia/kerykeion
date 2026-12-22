//! Chart field projection and canonical choices for native CLI rendering.

pub mod path_settings;
pub mod raw_settings;
pub mod settings;

/// Selection operations for the CLI's canonical string domain.
trait ChoiceValues {
    type Value: Clone;
    type Error;
    type Iter: Iterator<Item = Result<Self::Value, Self::Error>>;
    type Map;
    type Getter;

    fn absent(&self) -> Self::Value;
    fn missing(&self, value: &Self::Value) -> bool;
    fn members(&self, param: &Self::Value) -> Result<Self::Iter, Self::Error>;
    fn canonical(&self) -> Self::Map;
    fn lower_member(&self, value: &Self::Value) -> Result<Self::Value, Self::Error>;
    fn store(
        &self,
        map: &mut Self::Map,
        key: Self::Value,
        value: Self::Value,
    ) -> Result<(), Self::Error>;
    fn getter(&self, map: &Self::Map) -> Result<Self::Getter, Self::Error>;
    fn query(&self, value: &Self::Value) -> Result<Self::Value, Self::Error>;
    fn selected(
        &self,
        getter: Self::Getter,
        query: Self::Value,
    ) -> Result<Self::Value, Self::Error>;
    fn invalid(
        &self,
        map: &Self::Map,
        value: &Self::Value,
        flag: &Self::Value,
    ) -> Result<Self::Error, Self::Error>;
}

/// Match a canonical member; the last member with a given lowercase key wins.
fn choose<O: ChoiceValues>(
    o: &O,
    value: &O::Value,
    param: &O::Value,
    flag: &O::Value,
) -> Result<O::Value, O::Error> {
    if o.missing(value) {
        return Ok(o.absent());
    }
    let mut canonical = o.canonical();
    for choice in o.members(param)? {
        let choice = choice?;
        let key = o.lower_member(&choice)?;
        o.store(&mut canonical, key, choice)?;
    }
    let getter = o.getter(&canonical)?;
    let query = o.query(value)?;
    let selected = o.selected(getter, query)?;
    if o.missing(&selected) {
        Err(o.invalid(&canonical, value, flag)?)
    } else {
        Ok(selected)
    }
}

/// Native string primitives; Unicode tables follow the Rust runtime profile.
struct TextChoices<'a> {
    members: &'a [&'a str],
}
impl ChoiceValues for TextChoices<'_> {
    type Value = Option<String>;
    type Error = String;
    type Iter = std::vec::IntoIter<Result<Self::Value, Self::Error>>;
    type Map = std::collections::HashMap<String, String>;
    type Getter = Self::Map;
    fn absent(&self) -> Self::Value {
        None
    }
    fn missing(&self, value: &Self::Value) -> bool {
        value.is_none()
    }
    fn members(&self, _: &Self::Value) -> Result<Self::Iter, Self::Error> {
        Ok(self
            .members
            .iter()
            .map(|v| Ok(Some((*v).into())))
            .collect::<Vec<_>>()
            .into_iter())
    }
    fn canonical(&self) -> Self::Map {
        Self::Map::new()
    }
    fn lower_member(&self, value: &Self::Value) -> Result<Self::Value, Self::Error> {
        Ok(Some(value.as_ref().expect("canonical text").to_lowercase()))
    }
    fn store(
        &self,
        map: &mut Self::Map,
        key: Self::Value,
        value: Self::Value,
    ) -> Result<(), Self::Error> {
        map.insert(key.expect("lowercase key"), value.expect("canonical text"));
        Ok(())
    }
    fn getter(&self, map: &Self::Map) -> Result<Self::Getter, Self::Error> {
        Ok(map.clone())
    }
    fn query(&self, value: &Self::Value) -> Result<Self::Value, Self::Error> {
        Ok(Some(
            value
                .as_ref()
                .expect("raw text")
                .trim_matches(|c: char| c.is_whitespace() || matches!(c, '\u{1c}'..='\u{1f}'))
                .to_lowercase(),
        ))
    }
    fn selected(
        &self,
        getter: Self::Getter,
        query: Self::Value,
    ) -> Result<Self::Value, Self::Error> {
        Ok(getter.get(&query.expect("normalized text")).cloned())
    }
    fn invalid(
        &self,
        map: &Self::Map,
        value: &Self::Value,
        flag: &Self::Value,
    ) -> Result<Self::Error, Self::Error> {
        let mut members = map.values().cloned().collect::<Vec<_>>();
        members.sort();
        Ok(format!(
            "{} must be one of {}, got {}",
            flag.as_ref().expect("flag text"),
            members.join(", "),
            kerykeion_core::foundation::utilities::python_repr_str(
                value.as_ref().expect("raw text")
            )
        ))
    }
}

/// Return the original member spelling. Diagnostics retain sorted members and
/// the representation of the raw input.
pub fn text_choice<'a>(raw: &str, members: &'a [&'a str], flag: &str) -> Result<String, String> {
    choose(
        &TextChoices { members },
        &Some(raw.into()),
        &None,
        &Some(flag.into()),
    )
    .map(|v| v.expect("text choice input"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_choice_matches_unicode_strip_and_last_canonical_key() {
        assert_eq!(
            text_choice(
                "\u{1c}blacK-and-white\u{1f}",
                &["classic", "black-and-white"],
                "--theme"
            )
            .unwrap(),
            "black-and-white"
        );
        assert_eq!(text_choice("UP", &["UP", "up"], "flag").unwrap(), "up");
        assert_eq!(
            text_choice("invalid", &["dark", "classic"], "--theme").unwrap_err(),
            "--theme must be one of classic, dark, got 'invalid'"
        );
    }
}
