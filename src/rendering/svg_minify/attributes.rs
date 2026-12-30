//! Compact ordered attributes of one element.
//!
//! Elements have few attributes, so a sorted vector needs one allocation and
//! answers lookups faster than a tree. Iteration stays in lexical name order.
//! Names from the shared attribute table are borrowed instead of allocated.

use super::ATTRIBUTE_ORDER;
use std::borrow::Cow;
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};
use std::sync::LazyLock;

/// Attribute name, borrowed when it belongs to the known names.
pub(super) type Name = Cow<'static, str>;

/// Attributes sorted by name, with unique names.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Attributes(Vec<(Name, String)>);

impl Attributes {
    /// Room for an attribute count known before the values are read.
    pub(super) fn with_capacity(count: usize) -> Self {
        Self(Vec::with_capacity(count))
    }

    fn position(&self, key: &str) -> Option<usize> {
        self.0.iter().position(|(name, _)| name == key)
    }

    pub(super) fn get(&self, key: &str) -> Option<&String> {
        self.0
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value)
    }

    pub(super) fn get_mut(&mut self, key: &str) -> Option<&mut String> {
        self.0
            .iter_mut()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value)
    }

    pub(super) fn contains_key(&self, key: &str) -> bool {
        self.position(key).is_some()
    }

    pub(super) fn insert(&mut self, key: Name, value: String) {
        match self.0.binary_search_by(|(name, _)| name.cmp(&key)) {
            Ok(index) => self.0[index].1 = value,
            Err(index) => self.0.insert(index, (key, value)),
        }
    }

    pub(super) fn remove(&mut self, key: &str) -> Option<String> {
        self.position(key).map(|index| self.0.remove(index).1)
    }

    pub(super) fn retain(&mut self, mut keep: impl FnMut(&str, &String) -> bool) {
        self.0.retain(|(name, value)| keep(name, value));
    }

    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(super) fn len(&self) -> usize {
        self.0.len()
    }

    pub(super) fn keys(&self) -> impl Iterator<Item = &str> {
        self.0.iter().map(|(name, _)| name.as_ref())
    }

    pub(super) fn iter(&self) -> impl Iterator<Item = (&str, &String)> {
        self.0.iter().map(|(name, value)| (name.as_ref(), value))
    }

    pub(super) fn iter_mut(&mut self) -> impl Iterator<Item = (&str, &mut String)> {
        self.0
            .iter_mut()
            .map(|entry| (entry.0.as_ref(), &mut entry.1))
    }
}

/// FNV-1a, sufficient for a fixed table of short trusted names.
struct NameHasher(u64);

impl Default for NameHasher {
    fn default() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }
}

impl Hasher for NameHasher {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.0 = (self.0 ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3);
        }
    }
}

/// Known names with their serialization priority.
static KNOWN: LazyLock<HashMap<&'static str, usize, BuildHasherDefault<NameHasher>>> =
    LazyLock::new(|| ATTRIBUTE_ORDER.iter().copied().zip(0..).collect());

/// Borrow a known name from the table; copy any other one.
pub(super) fn intern(name: &str) -> Name {
    match KNOWN.get_key_value(name) {
        Some((known, _)) => Cow::Borrowed(known),
        None => Cow::Owned(name.to_owned()),
    }
}

/// Serialization priority; names outside the table come last.
pub(super) fn rank(name: &str) -> usize {
    KNOWN.get(name).copied().unwrap_or(usize::MAX)
}
