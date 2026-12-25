//! Chart drawer annotations implementation.

use super::ChartDrawer;
use crate::foundation::models::SubjectRef;

use super::wheel::annotations::{
    Analysis, Projection, augment_by, collect_analysis, collect_projected,
};
use super::{
    Angularity, ChartPoint, HashMap, Stellium, chart_point_attr, chart_point_tag_ranges,
    escape_svg_text, planet_house, round_half_even, svg_num,
};
use crate::foundation::error::{KerykeionError, Result};
use std::borrow::Cow;
use std::cell::RefCell;
use std::rc::Rc;

impl<'a> ChartDrawer<'a> {
    // ------------------------------------------------------------------
    // SVG metadata passes
    // ------------------------------------------------------------------

    /// Add reciprocal-house metadata to every point in a dual wheel.
    ///
    /// Port of `ChartDrawer._inject_projected_house_metadata`: `kr:house`
    /// stays the house in the point owner's own horoscope, while the additive
    /// `kr:projectedhouse` attribute is the house containing that point in
    /// the *other* horoscope and `kr:projectedhoroscope` identifies that
    /// target ring (`"1"` for first-subject points, `"0"` for
    /// second-subject points). Computing this from the two subjects keeps
    /// the SVG contract available even when the chart-data house comparison
    /// was disabled.
    ///
    /// Single wheels pass through unchanged (the source returns early when
    /// there is no second subject or the wheel is not dual). Points are
    /// matched to tags by `(kr:horoscope, kr:absoluteposition)` — a missing
    /// `kr:horoscope` reads as ring `"0"`, exactly like the source
    /// `identity.get("horoscope", "0")` — against the
    /// [`super::svg_num`]-rendered absolute longitude, the same rendering the
    /// `ChartPoint` emitters use. Points whose longitude falls in no house
    /// arc ([`super::planet_house`] error, the source `ValueError` skip) annotate
    /// nothing. Tags without a matching point pass through untouched; a
    /// missing `kr:absoluteposition` reads as `""`, which matches no key
    /// (keys always hold an [`super::svg_num`] rendering), so such tags pass
    /// through too.
    ///
    /// Defensive adaptation: the source indexes a 12-cusp list and would
    /// raise `IndexError` on a house list that is not twelve long; a ring
    /// whose cusp list is not twelve long contributes no entries here
    /// instead, leaving its tags unchanged.
    pub fn inject_projected_house_metadata(&self, svg: &str) -> String {
        if !self.data.chart_type().is_dual() {
            return svg.to_owned();
        }
        let dual = self.dual_data();
        fn cusp_array(subject: SubjectRef<'_>) -> Option<[f64; 12]> {
            let cusps: Vec<f64> = subject.houses().iter().map(|h| h.abs_pos).collect();
            cusps.try_into().ok()
        }
        let Some(first_cusps) = cusp_array(dual.first_subject) else {
            return svg.to_owned();
        };
        let Some(second_cusps) = cusp_array(dual.second_subject) else {
            return svg.to_owned();
        };
        projected(
            svg,
            self.render_points(dual.first_subject),
            self.render_points(dual.second_subject),
            first_cusps,
            second_cusps,
        )
    }

    /// Tag each point with the chart-level analyses it takes part in.
    ///
    /// Port of `ChartDrawer._inject_analysis_metadata`: angularities and
    /// stelliums live on the chart data, keyed by point name, so the
    /// finished markup is annotated the same route
    /// [`ChartDrawer::inject_projected_house_metadata`] takes.
    ///
    /// `kr:angularity` lists the angles the point stands on as
    /// `Angle:distance` pairs separated by spaces, closest first (e.g.
    /// `kr:angularity="Ascendant:0.8991 Medium_Coeli:4.3156"` — one
    /// attribute holding the one-to-many relation, since duplicate
    /// attribute names are not valid XML and keeping only the closest pair
    /// would drop what the analysis deliberately reports). `kr:stellium`
    /// carries the house of the crowd the point belongs to. Both are absent
    /// for a point that takes part in neither, and a chart with no analyses
    /// at all passes through unchanged. Dual wheels read the per-ring
    /// `first/second_subject_*` lists, single wheels the plain
    /// `angularities`/`stelliums`.
    ///
    /// Points are matched to tags by `(kr:horoscope, kr:slug)` — a missing
    /// `kr:horoscope` reads as ring `"0"` — against the raw point name, the
    /// same comparison the source performs (the tag carries the escaped
    /// name, the analysis key the raw one, so names needing escaping match
    /// on neither side; preserved, not repaired). A missing `kr:slug` reads
    /// as `""`, which matches no point name, so such tags pass through.
    /// Distances render through
    /// [`super::round_half_even`] at four places plus [`super::svg_num`], the source
    /// `round(distance, 4)` interpolation; angle names through
    /// [`super::escape_svg_text`].
    pub fn inject_analysis_metadata(&self, svg: &str) -> String {
        let rings: Vec<(&str, &[super::Angularity], &[super::Stellium])> =
            if self.data.chart_type().is_dual() {
                let dual = self.dual_data();
                vec![
                    (
                        "0",
                        dual.first_subject_angularities,
                        dual.first_subject_stelliums,
                    ),
                    (
                        "1",
                        dual.second_subject_angularities,
                        dual.second_subject_stelliums,
                    ),
                ]
            } else {
                let single = self.single_data();
                vec![("0", single.angularities, single.stelliums)]
            };
        analysis(svg, &rings)
    }
}

type Key = (String, String);
type Attributes = Rc<RefCell<Vec<String>>>;
type Ordered = RefCell<Vec<(Key, Attributes)>>;

/// Typed point/house services for the shared projection loop.
struct Points;
impl<'a> Projection for &'a Points {
    type Point = &'a ChartPoint;
    type Points = Vec<&'a ChartPoint>;
    type Cusps = [f64; 12];
    type House = String;
    type Map = RefCell<HashMap<Key, (String, String)>>;
    type Error = KerykeionError;
    type Iter = std::vec::IntoIter<Result<Self::Point>>;
    fn mapping(&self) -> Self::Map {
        RefCell::new(HashMap::new())
    }
    fn iter(&self, points: &Self::Points) -> Result<Self::Iter> {
        Ok(points
            .iter()
            .copied()
            .map(Ok)
            .collect::<Vec<_>>()
            .into_iter())
    }
    fn house(&self, point: &Self::Point, cusps: &Self::Cusps) -> Result<Self::House> {
        planet_house(point.abs_pos, cusps).map(|house| house.as_str().to_owned())
    }
    fn recoverable(&self, error: &Self::Error) -> Result<bool> {
        Ok(matches!(error, KerykeionError::BackendFailure(_)))
    }
    fn store(
        &self,
        map: &Self::Map,
        owner: &str,
        target: &str,
        point: &Self::Point,
        house: &Self::House,
    ) -> Result<()> {
        map.borrow_mut().insert(
            (owner.to_owned(), svg_num(point.abs_pos)),
            (house.clone(), target.to_owned()),
        );
        Ok(())
    }
}

/// Render selected typed projection entries through shared pass-through/splice.
fn projected(
    svg: &str,
    first: Vec<&ChartPoint>,
    second: Vec<&ChartPoint>,
    first_cusps: [f64; 12],
    second_cusps: [f64; 12],
) -> String {
    let points = Points;
    let values = collect_projected(
        &&points,
        &[
            ("0", "1", first, second_cusps),
            ("1", "0", second, first_cusps),
        ],
    )
    .expect("typed valid cusp projection has only recovered calculation errors");
    let map = values.map.borrow();
    splice(svg, |tag| {
        let key = (
            chart_point_attr(tag, "horoscope").unwrap_or_else(|| "0".to_owned()),
            chart_point_attr(tag, "absoluteposition").unwrap_or_default(),
        );
        map.get(&key).map(|(house, target)| {
            format!("kr:projectedhouse=\"{house}\" kr:projectedhoroscope=\"{target}\"")
        })
    })
}

/// Typed ordered list/map services for the shared analysis loop.
struct Analyses;
impl<'a> Analysis for &'a Analyses {
    type Angularities = &'a [Angularity];
    type Stelliums = &'a [Stellium];
    type Angularity = &'a Angularity;
    type Stellium = &'a Stellium;
    type Name = &'a String;
    type Map = Ordered;
    type Entry = Attributes;
    type Attribute = String;
    type Key = Key;
    type Pairs = Attributes;
    type Error = std::convert::Infallible;
    type Angles = std::vec::IntoIter<std::result::Result<Self::Angularity, Self::Error>>;
    type Stars = std::vec::IntoIter<std::result::Result<Self::Stellium, Self::Error>>;
    type Names = std::vec::IntoIter<std::result::Result<Self::Name, Self::Error>>;
    type Items = std::vec::IntoIter<std::result::Result<(Self::Key, Self::Pairs), Self::Error>>;
    fn mapping(&self) -> Self::Map {
        RefCell::new(Vec::new())
    }
    fn angles(
        &self,
        values: &Self::Angularities,
    ) -> std::result::Result<Self::Angles, Self::Error> {
        Ok(values.iter().map(Ok).collect::<Vec<_>>().into_iter())
    }
    fn stars(&self, values: &Self::Stelliums) -> std::result::Result<Self::Stars, Self::Error> {
        Ok(values.iter().map(Ok).collect::<Vec<_>>().into_iter())
    }
    fn names(&self, value: &Self::Stellium) -> std::result::Result<Self::Names, Self::Error> {
        Ok(value.points.iter().map(Ok).collect::<Vec<_>>().into_iter())
    }
    fn angle_entry(
        &self,
        map: &Self::Map,
        ring: &str,
        value: &Self::Angularity,
    ) -> std::result::Result<Self::Entry, Self::Error> {
        Ok(entry(map, (ring.to_owned(), value.point.clone())))
    }
    fn angle_pair(
        &self,
        value: &Self::Angularity,
    ) -> std::result::Result<Self::Attribute, Self::Error> {
        Ok(format!(
            "{}:{}",
            escape_svg_text(&value.angle),
            svg_num(round_half_even(value.distance, 4))
        ))
    }
    fn star_entry(
        &self,
        map: &Self::Map,
        ring: &str,
        name: &Self::Name,
    ) -> std::result::Result<Self::Entry, Self::Error> {
        Ok(entry(map, (ring.to_owned(), (*name).clone())))
    }
    fn star_attribute(
        &self,
        value: &Self::Stellium,
    ) -> std::result::Result<Self::Attribute, Self::Error> {
        Ok(format!("kr:stellium=\"{}\"", value.house))
    }
    fn append(
        &self,
        entry: &Self::Entry,
        value: Self::Attribute,
    ) -> std::result::Result<(), Self::Error> {
        entry.borrow_mut().push(value);
        Ok(())
    }
    fn items(&self, map: &Self::Map) -> std::result::Result<Self::Items, Self::Error> {
        Ok(map
            .borrow()
            .iter()
            .cloned()
            .map(Ok)
            .collect::<Vec<_>>()
            .into_iter())
    }
    fn insert_entry(
        &self,
        map: &Self::Map,
        key: &Self::Key,
    ) -> std::result::Result<Self::Entry, Self::Error> {
        Ok(entry(map, key.clone()))
    }
    fn angle_attribute(
        &self,
        pairs: &Self::Pairs,
    ) -> std::result::Result<Self::Attribute, Self::Error> {
        Ok(format!("kr:angularity=\"{}\"", pairs.borrow().join(" ")))
    }
    fn prepend(
        &self,
        entry: &Self::Entry,
        value: Self::Attribute,
    ) -> std::result::Result<(), Self::Error> {
        entry.borrow_mut().insert(0, value);
        Ok(())
    }
}

/// Keep first-key insertion order and return a shared mutable attribute list.
fn entry(map: &Ordered, key: Key) -> Attributes {
    let mut map = map.borrow_mut();
    if let Some((_, value)) = map.iter().find(|(candidate, _)| candidate == &key) {
        return Rc::clone(value);
    }
    let value = Rc::new(RefCell::new(Vec::new()));
    map.push((key, Rc::clone(&value)));
    value
}

/// Render typed analysis using the same angle grouping and attribute precedence.
fn analysis(svg: &str, rings: &[(&str, &[Angularity], &[Stellium])]) -> String {
    let analyses = Analyses;
    let values = match collect_analysis(&&analyses, rings) {
        Ok(values) => values,
        Err(never) => match never {},
    };
    let map = values.map.borrow();
    if map.is_empty() {
        return svg.to_owned();
    }
    splice(svg, |tag| {
        let key = (
            chart_point_attr(tag, "horoscope").unwrap_or_else(|| "0".to_owned()),
            chart_point_attr(tag, "slug").unwrap_or_default(),
        );
        map.iter()
            .find(|(candidate, _)| candidate == &key)
            .map(|(_, attributes)| attributes.borrow().join(" "))
    })
}

/// Existing typed scanner with the shared missing-entry/pass-through decision.
///
/// Byte/Unicode boundaries and first duplicate-attribute matching retain the
/// legacy scanner contract; the live frontend uses the current regex primitive.
fn splice(svg: &str, mut attributes: impl FnMut(&str) -> Option<String>) -> String {
    // Room for the added attributes, which are few on an ordinary chart.
    let mut out = String::with_capacity(svg.len() + svg.len() / 32);
    let mut cursor = 0;
    for (start, end) in chart_point_tag_ranges(svg) {
        let tag = &svg[start..end];
        out.push_str(&svg[cursor..start]);
        let value = augment_by::<_, std::convert::Infallible>(
            Cow::Borrowed(tag),
            attributes(tag).map(Cow::Owned),
            |tag, value| Ok(Cow::Owned(format!("{} {value}>", &tag[..tag.len() - 1]))),
        );
        out.push_str(&match value {
            Ok(value) => value,
            Err(never) => match never {},
        });
        cursor = end;
    }
    out.push_str(&svg[cursor..]);
    out
}

#[cfg(test)]
mod tests {
    use super::{Angularity, Stellium, analysis, projected};

    #[test]
    fn shared_projection_preserves_ring_and_missing_identity() {
        let point = crate::foundation::angles::point_from_degree(
            15.0,
            "Sun",
            crate::foundation::points::PointType::AstrologicalPoint,
        )
        .unwrap();
        let cusps = std::array::from_fn(|index| index as f64 * 30.0);
        let svg = r#"<g kr:node="ChartPoint" kr:absoluteposition="15.0"><g kr:node="ChartPoint" kr:horoscope="1" kr:absoluteposition="15.0"><g kr:node="ChartPoint">"#;
        assert_eq!(
            projected(svg, vec![&point], vec![&point], cusps, cusps),
            r#"<g kr:node="ChartPoint" kr:absoluteposition="15.0" kr:projectedhouse="First_House" kr:projectedhoroscope="1"><g kr:node="ChartPoint" kr:horoscope="1" kr:absoluteposition="15.0" kr:projectedhouse="First_House" kr:projectedhoroscope="0"><g kr:node="ChartPoint">"#
        );
    }

    #[test]
    fn shared_analysis_keeps_all_angles_before_repeated_stelliums() {
        let angles = [
            Angularity {
                point: "Sun".into(),
                angle: "A&<".into(),
                distance: 1.234567,
            },
            Angularity {
                point: "Sun".into(),
                angle: "Second".into(),
                distance: 2.345678,
            },
        ];
        let stars = [
            Stellium {
                points: vec!["Sun".into()],
                house: 1,
            },
            Stellium {
                points: vec!["Sun".into()],
                house: 2,
            },
        ];
        let svg =
            r#"<g kr:node="ChartPoint" kr:slug="Sun"><g kr:node="ChartPoint" kr:slug="Moon">"#;
        assert_eq!(
            analysis(svg, &[("0", &angles, &stars)]),
            r#"<g kr:node="ChartPoint" kr:slug="Sun" kr:angularity="A&amp;&lt;:1.2346 Second:2.3457" kr:stellium="1" kr:stellium="2"><g kr:node="ChartPoint" kr:slug="Moon">"#
        );
        assert_eq!(analysis(svg, &[("0", &[], &[])]), svg);
    }
}
