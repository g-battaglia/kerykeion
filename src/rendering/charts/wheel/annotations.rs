//! Shared annotation accumulation and current borrowed drawer metadata policy.
//!
//! Frontends retain their own values and primitive maps/regexes. Ring selection,
//! projection recovery, grouping, attribute order and early returns belong here.

/// Primitive projection access for typed points or retained caller objects.
pub trait Projection {
    /// One point, retained through the outer annotation stage.
    type Point: Clone;
    /// Current point collection.
    type Points;
    /// Current cusp collection, in absolute ecliptic degrees.
    type Cusps;
    /// House result, with no string coercion before its original stage.
    type House: Clone;
    /// Map of ring/position keys to house/target pairs.
    type Map;
    /// Primitive or house-policy error.
    type Error;
    /// Original point iterator.
    type Iter: Iterator<Item = Result<Self::Point, Self::Error>>;
    /// Allocate an empty literal map.
    fn mapping(&self) -> Self::Map;
    /// Iterate the selected collection without another selection pass.
    fn iter(&self, points: &Self::Points) -> Result<Self::Iter, Self::Error>;
    /// Read longitude and invoke the captured house service inside the try stage.
    fn house(&self, point: &Self::Point, cusps: &Self::Cusps) -> Result<Self::House, Self::Error>;
    /// Only the source ValueError class permits skipping a projection.
    fn recoverable(&self, error: &Self::Error) -> Result<bool, Self::Error>;
    /// Read longitude again, form the key, and store the raw house/target pair.
    fn store(
        &self,
        map: &Self::Map,
        owner: &str,
        target: &str,
        point: &Self::Point,
        house: &Self::House,
    ) -> Result<(), Self::Error>;
}

/// Shared projection result retaining source loop locals until annotation ends.
pub struct Projected<P: Projection> {
    /// Accumulated map; both frontends consume this same collection policy.
    pub map: P::Map,
    /// Last point remains alive after the loop, as in the source function.
    pub point: Option<P::Point>,
    /// Last successful house remains alive even after a later recovered failure.
    pub house: Option<P::House>,
}

/// Accumulate the two selected rings in order, skipping only recoverable houses.
pub fn collect_projected<P: Projection>(
    p: &P,
    rings: &[(&str, &str, P::Points, P::Cusps)],
) -> Result<Projected<P>, P::Error> {
    let mut result = Projected {
        map: p.mapping(),
        point: None,
        house: None,
    };
    for (owner, target, points, cusps) in rings {
        for point in p.iter(points)? {
            let point = &*result.point.insert(point?);
            let house = &*result.house.insert(match p.house(point, cusps) {
                Ok(house) => house,
                Err(error) => {
                    if p.recoverable(&error)? {
                        continue;
                    }
                    return Err(error);
                }
            });
            p.store(&result.map, owner, target, point, house)?;
        }
    }
    Ok(result)
}

/// Primitive analysis access for typed records or retained caller objects.
pub trait Analysis {
    /// Current angularity and stellium collections.
    type Angularities;
    /// Selected stellium collection.
    type Stelliums;
    /// Current angularity record.
    type Angularity: Clone;
    /// Current stellium record.
    type Stellium: Clone;
    /// A point name before its current str conversion.
    type Name: Clone;
    /// Ordered map, including mutable list values.
    type Map;
    /// Captured append/insert service or typed list reference.
    type Entry;
    /// An angle pair or finished attribute.
    type Attribute;
    /// Map key and grouped pairs.
    type Key;
    /// A list of grouped angle pairs.
    type Pairs;
    /// Primitive error.
    type Error;
    /// Original angularity iterator.
    type Angles: Iterator<Item = Result<Self::Angularity, Self::Error>>;
    /// Original stellium iterator.
    type Stars: Iterator<Item = Result<Self::Stellium, Self::Error>>;
    /// Original name iterator.
    type Names: Iterator<Item = Result<Self::Name, Self::Error>>;
    /// Ordered map iterator.
    type Items: Iterator<Item = Result<(Self::Key, Self::Pairs), Self::Error>>;
    /// Allocate an empty literal map.
    fn mapping(&self) -> Self::Map;
    /// Iterate the previously selected/copied angularities.
    fn angles(&self, values: &Self::Angularities) -> Result<Self::Angles, Self::Error>;
    /// Iterate the previously selected/copied stelliums.
    fn stars(&self, values: &Self::Stelliums) -> Result<Self::Stars, Self::Error>;
    /// Read and iterate a current stellium's point collection.
    fn names(&self, value: &Self::Stellium) -> Result<Self::Names, Self::Error>;
    /// Form the angularity key, setdefault, then capture append before formatting.
    fn angle_entry(
        &self,
        map: &Self::Map,
        ring: &str,
        value: &Self::Angularity,
    ) -> Result<Self::Entry, Self::Error>;
    /// Current escape/round/f-string service, after append was captured.
    fn angle_pair(&self, value: &Self::Angularity) -> Result<Self::Attribute, Self::Error>;
    /// Form the stellium key and capture its append before reading house.
    fn star_entry(
        &self,
        map: &Self::Map,
        ring: &str,
        name: &Self::Name,
    ) -> Result<Self::Entry, Self::Error>;
    /// Format a current stellium's house attribute.
    fn star_attribute(&self, value: &Self::Stellium) -> Result<Self::Attribute, Self::Error>;
    /// Invoke captured append or its typed equivalent.
    fn append(&self, entry: &Self::Entry, value: Self::Attribute) -> Result<(), Self::Error>;
    /// Iterate angle groups in first-key insertion order.
    fn items(&self, map: &Self::Map) -> Result<Self::Items, Self::Error>;
    /// Setdefault then capture insert before joining the pairs.
    fn insert_entry(&self, map: &Self::Map, key: &Self::Key) -> Result<Self::Entry, Self::Error>;
    /// Join current pairs into the one angularity attribute.
    fn angle_attribute(&self, pairs: &Self::Pairs) -> Result<Self::Attribute, Self::Error>;
    /// Insert angularity before all existing stellium attributes.
    fn prepend(&self, entry: &Self::Entry, value: Self::Attribute) -> Result<(), Self::Error>;
}

/// Grouped analysis retaining maps and last source loop records.
pub struct Analyses<A: Analysis> {
    /// Resulting angle-first attribute lists.
    pub map: A::Map,
    /// Source angle groups remain alive through final regex annotation.
    pub angles: A::Map,
    /// Last angularity local.
    pub angularity: Option<A::Angularity>,
    /// Last stellium local.
    pub stellium: Option<A::Stellium>,
    /// Last name local.
    pub name: Option<A::Name>,
}

/// Collect all angle pairs and stelliums, then prepend one grouped angle field.
pub fn collect_analysis<A: Analysis>(
    a: &A,
    rings: &[(&str, A::Angularities, A::Stelliums)],
) -> Result<Analyses<A>, A::Error> {
    let angles = a.mapping();
    let map = a.mapping();
    let mut result = Analyses {
        map,
        angles,
        angularity: None,
        stellium: None,
        name: None,
    };
    for (ring, angularities, stelliums) in rings {
        for angularity in a.angles(angularities)? {
            let value = &*result.angularity.insert(angularity?);
            let entry = a.angle_entry(&result.angles, ring, value)?;
            a.append(&entry, a.angle_pair(value)?)?;
        }
        for stellium in a.stars(stelliums)? {
            let value = &*result.stellium.insert(stellium?);
            for name in a.names(value)? {
                let name = &*result.name.insert(name?);
                let entry = a.star_entry(&result.map, ring, name)?;
                a.append(&entry, a.star_attribute(value)?)?;
            }
        }
    }
    for item in a.items(&result.angles)? {
        let (key, pairs) = item?;
        let entry = a.insert_entry(&result.map, &key)?;
        a.prepend(&entry, a.angle_attribute(&pairs)?)?;
    }
    Ok(result)
}

/// Shared pass-through/augmentation decision after frontend identity lookup.
///
/// A missing entry returns the original tag object untouched; present entries
/// use the frontend's current slice/format primitives or typed string services.
pub fn augment_by<V, E>(
    tag: V,
    attributes: Option<V>,
    append: impl FnOnce(&V, &V) -> Result<V, E>,
) -> Result<V, E> {
    match attributes {
        Some(value) => append(&tag, &value),
        None => Ok(tag),
    }
}
