//! Checked value comparison and independent serialized point construction.
use super::{
    ApsisKind, PlanetaryNode, PlanetaryNodesCollection, PointBorrowError, SharedChartPoint,
};
use crate::foundation::models::ChartPoint;
use serde::{Deserialize, Deserializer};

/// Distinguish omitted input from an explicit value, including rejected nulls.
struct Explicit<T>(Option<T>);
impl<T> Default for Explicit<T> {
    fn default() -> Self {
        Self(None)
    }
}
impl<'de, T: Deserialize<'de>> Deserialize<'de> for Explicit<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        T::deserialize(deserializer).map(|value| Self(Some(value)))
    }
}

/// Original serialized field names/order; only the generic aliases/kind may be omitted.
#[derive(Deserialize)]
struct Fields {
    planet_name: String,
    ascending_node: ChartPoint,
    descending_node: ChartPoint,
    perihelion: ChartPoint,
    aphelion: ChartPoint,
    #[serde(default)]
    periapsis: Explicit<ChartPoint>,
    #[serde(default)]
    apoapsis: Explicit<ChartPoint>,
    #[serde(default)]
    apsis_kind: Explicit<ApsisKind>,
}

/// Bind the shared missing-field policy to an already admitted typed value.
fn inherit<T>(slot: &mut Explicit<T>, fallback: impl FnOnce() -> T) {
    if slot.0.is_none() {
        slot.0 = Some(fallback());
    }
}

impl<'de> Deserialize<'de> for PlanetaryNode {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let mut fields = Fields::deserialize(deserializer)?;
        inherit(&mut fields.periapsis, || fields.perihelion.clone());
        inherit(&mut fields.apoapsis, || fields.aphelion.clone());
        inherit(&mut fields.apsis_kind, || {
            ApsisKind::of_planet(&fields.planet_name)
        });
        Ok(Self {
            planet_name: fields.planet_name,
            ascending_node: fields.ascending_node,
            descending_node: fields.descending_node,
            perihelion: SharedChartPoint::new(fields.perihelion),
            aphelion: SharedChartPoint::new(fields.aphelion),
            periapsis: SharedChartPoint::new(fields.periapsis.0.expect("generic alias filled")),
            apoapsis: SharedChartPoint::new(fields.apoapsis.0.expect("generic alias filled")),
            apsis_kind: fields.apsis_kind.0.expect("apsis kind filled"),
        })
    }
}
impl PlanetaryNode {
    /// Compare current values in original model-field order without blocking.
    ///
    /// This compares values rather than object identity. The first active point
    /// writer returns its checked read conflict; no alias is copied or detached.
    pub fn try_eq(&self, other: &Self) -> Result<bool, PointBorrowError> {
        Ok(self.planet_name == other.planet_name
            && self.ascending_node == other.ascending_node
            && self.descending_node == other.descending_node
            && self.perihelion.try_eq(&other.perihelion)?
            && self.aphelion.try_eq(&other.aphelion)?
            && self.periapsis.try_eq(&other.periapsis)?
            && self.apoapsis.try_eq(&other.apoapsis)?
            && self.apsis_kind == other.apsis_kind)
    }
}
impl PlanetaryNodesCollection {
    /// Compare collection fields and node values in original order.
    ///
    /// Point write conflicts propagate without a partial equality verdict.
    /// Metadata, point floats and collection lengths retain ordinary equality.
    pub fn try_eq(&self, other: &Self) -> Result<bool, PointBorrowError> {
        if self.iso_datetime != other.iso_datetime
            || self.julian_day != other.julian_day
            || self.method != other.method
            || self.nodes.len() != other.nodes.len()
        {
            return Ok(false);
        }
        for (left, right) in self.nodes.iter().zip(&other.nodes) {
            if !left.try_eq(right)? {
                return Ok(false);
            }
        }
        Ok(true)
    }
}
