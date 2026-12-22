//! Public renderer annotation traits, before SVG formatting.

use kerykeion_core::rendering::charts::wheel::annotations::{
    Analyses, Analysis, Projected, Projection, collect_analysis, collect_projected,
};
use std::{cell::RefCell, rc::Rc, vec::IntoIter};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fault {
    RecoveredHouse,
    FatalHouse,
    Iteration,
    Match,
    Store,
    Analysis(&'static str),
}

#[derive(Debug)]
struct StoredProjection {
    owner: String,
    target: String,
    point: Rc<str>,
    house: Rc<str>,
}

#[derive(Default)]
struct ProjectionServices {
    trace: RefCell<Vec<String>>,
    fail_match: bool,
}

impl ProjectionServices {
    fn record(&self, event: impl Into<String>) {
        self.trace.borrow_mut().push(event.into());
    }
}

impl Projection for ProjectionServices {
    type Point = Rc<str>;
    type Points = Vec<Result<Self::Point, Fault>>;
    type Cusps = Rc<str>;
    type House = Rc<str>;
    type Map = RefCell<Vec<StoredProjection>>;
    type Error = Fault;
    type Iter = IntoIter<Result<Self::Point, Fault>>;

    fn mapping(&self) -> Self::Map {
        self.record("mapping");
        RefCell::new(Vec::new())
    }

    fn iter(&self, points: &Self::Points) -> Result<Self::Iter, Fault> {
        self.record("iter");
        Ok(points.clone().into_iter())
    }

    fn house(&self, point: &Self::Point, cusps: &Self::Cusps) -> Result<Self::House, Fault> {
        self.record(format!("house {point} on {cusps}"));
        match point.as_ref() {
            "skipped" => Err(Fault::RecoveredHouse),
            "fatal" => Err(Fault::FatalHouse),
            _ => Ok(Rc::clone(cusps)),
        }
    }

    fn recoverable(&self, error: &Fault) -> Result<bool, Fault> {
        self.record(format!("recoverable {error:?}"));
        if self.fail_match {
            return Err(Fault::Match);
        }
        Ok(*error == Fault::RecoveredHouse)
    }

    fn store(
        &self,
        map: &Self::Map,
        owner: &str,
        target: &str,
        point: &Self::Point,
        house: &Self::House,
    ) -> Result<(), Fault> {
        self.record(format!("store {owner} to {target}: {point} in {house}"));
        if point.as_ref() == "failed store" {
            return Err(Fault::Store);
        }
        map.borrow_mut().push(StoredProjection {
            owner: owner.into(),
            target: target.into(),
            point: Rc::clone(point),
            house: Rc::clone(house),
        });
        Ok(())
    }
}

#[test]
fn annotation_projection_visits_rings_in_order_and_retains_last_raw_values() {
    let services = ProjectionServices::default();
    let first_point = Rc::<str>::from("first");
    let second_point = Rc::<str>::from("second");
    let skipped = Rc::<str>::from("skipped");
    let first_cusps = Rc::<str>::from("first cusps");
    let second_cusps = Rc::<str>::from("second cusps");
    let result: Projected<ProjectionServices> = collect_projected(
        &services,
        &[
            (
                "0",
                "1",
                vec![Ok(Rc::clone(&first_point))],
                Rc::clone(&second_cusps),
            ),
            (
                "1",
                "0",
                vec![Ok(Rc::clone(&second_point)), Ok(Rc::clone(&skipped))],
                Rc::clone(&first_cusps),
            ),
        ],
    )
    .unwrap();
    assert_eq!(
        services.trace.into_inner(),
        [
            "mapping",
            "iter",
            "house first on second cusps",
            "store 0 to 1: first in second cusps",
            "iter",
            "house second on first cusps",
            "store 1 to 0: second in first cusps",
            "house skipped on first cusps",
            "recoverable RecoveredHouse",
        ]
    );
    let stored = result.map.into_inner();
    assert_eq!(stored.len(), 2);
    for (row, owner, target, point, house) in [
        (&stored[0], "0", "1", &first_point, &second_cusps),
        (&stored[1], "1", "0", &second_point, &first_cusps),
    ] {
        assert_eq!((row.owner.as_str(), row.target.as_str()), (owner, target));
        assert!(Rc::ptr_eq(&row.point, point));
        assert!(Rc::ptr_eq(&row.house, house));
    }
    assert!(Rc::ptr_eq(result.point.as_ref().unwrap(), &skipped));
    assert!(Rc::ptr_eq(result.house.as_ref().unwrap(), &first_cusps));

    let services = ProjectionServices::default();
    let empty = collect_projected(&services, &[]).unwrap();
    assert!(empty.map.into_inner().is_empty());
    assert!(empty.point.is_none() && empty.house.is_none());
    assert_eq!(services.trace.into_inner(), ["mapping"]);
}

#[test]
fn annotation_projection_aborts_at_iterator_house_classifier_and_store_errors() {
    type Case<'a> = (Result<&'a str, Fault>, bool, Fault, &'a [&'a str]);
    let cases: [Case<'_>; 4] = [
        (Err(Fault::Iteration), false, Fault::Iteration, &[]),
        (
            Ok("fatal"),
            false,
            Fault::FatalHouse,
            &["house fatal on cusps", "recoverable FatalHouse"],
        ),
        (
            Ok("skipped"),
            true,
            Fault::Match,
            &["house skipped on cusps", "recoverable RecoveredHouse"],
        ),
        (
            Ok("failed store"),
            false,
            Fault::Store,
            &[
                "house failed store on cusps",
                "store owner to target: failed store in cusps",
            ],
        ),
    ];
    for (point, fail_match, expected, tail) in cases {
        let services = ProjectionServices {
            fail_match,
            ..ProjectionServices::default()
        };
        let result = collect_projected(
            &services,
            &[
                (
                    "owner",
                    "target",
                    vec![point.map(Rc::from), Ok(Rc::from("unread"))],
                    Rc::from("cusps"),
                ),
                ("unused", "unused", Vec::new(), Rc::from("unread cusps")),
            ],
        );
        assert_eq!(result.err(), Some(expected));
        assert_eq!(
            services.trace.into_inner(),
            [&["mapping", "iter"][..], tail].concat()
        );
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Angle {
    point: &'static str,
    pair: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Star {
    names: Vec<&'static str>,
    house: &'static str,
}

type GroupKey = (String, &'static str);
type AttributeList = Rc<RefCell<Vec<String>>>;
type ObservedRow = (&'static str, String, Vec<String>);

#[derive(Default)]
struct OrderedAttributes(RefCell<Vec<(GroupKey, AttributeList)>>);

impl OrderedAttributes {
    fn entry(&self, ring: &str, name: &'static str) -> AttributeList {
        let mut map = self.0.borrow_mut();
        if let Some((_, attributes)) = map.iter().find(|(key, _)| key.0 == ring && key.1 == name) {
            return Rc::clone(attributes);
        }
        let attributes = AttributeList::default();
        map.push(((ring.into(), name), Rc::clone(&attributes)));
        attributes
    }

    fn rows(&self) -> Vec<ObservedRow> {
        self.0
            .borrow()
            .iter()
            .map(|((ring, name), values)| (*name, ring.clone(), values.borrow().clone()))
            .collect()
    }
}

#[derive(Default)]
struct AnalysisServices {
    trace: RefCell<Vec<String>>,
    fail: Option<&'static str>,
}

impl AnalysisServices {
    fn step(&self, service: &'static str, input: &str) -> Result<(), Fault> {
        let event = if input.is_empty() {
            String::from(service)
        } else {
            format!("{service} {input}")
        };
        self.trace.borrow_mut().push(event);
        if self.fail == Some(service) {
            return Err(Fault::Analysis(service));
        }
        Ok(())
    }
}

impl Analysis for AnalysisServices {
    type Angularities = Vec<Angle>;
    type Stelliums = Vec<Star>;
    type Angularity = Angle;
    type Stellium = Star;
    type Name = &'static str;
    type Map = OrderedAttributes;
    type Entry = AttributeList;
    type Attribute = String;
    type Key = GroupKey;
    type Pairs = AttributeList;
    type Error = Fault;
    type Angles = IntoIter<Result<Angle, Fault>>;
    type Stars = IntoIter<Result<Star, Fault>>;
    type Names = IntoIter<Result<&'static str, Fault>>;
    type Items = IntoIter<Result<(GroupKey, AttributeList), Fault>>;

    fn mapping(&self) -> Self::Map {
        self.trace.borrow_mut().push("mapping".into());
        OrderedAttributes::default()
    }

    fn angles(&self, values: &Self::Angularities) -> Result<Self::Angles, Fault> {
        self.step("angles", "")?;
        Ok(values
            .iter()
            .copied()
            .map(Ok)
            .collect::<Vec<_>>()
            .into_iter())
    }

    fn stars(&self, values: &Self::Stelliums) -> Result<Self::Stars, Fault> {
        self.step("stars", "")?;
        Ok(values
            .iter()
            .cloned()
            .map(Ok)
            .collect::<Vec<_>>()
            .into_iter())
    }

    fn names(&self, value: &Self::Stellium) -> Result<Self::Names, Fault> {
        self.step("names", value.house)?;
        Ok(value
            .names
            .iter()
            .copied()
            .map(Ok)
            .collect::<Vec<_>>()
            .into_iter())
    }

    fn angle_entry(
        &self,
        map: &Self::Map,
        ring: &str,
        value: &Self::Angularity,
    ) -> Result<Self::Entry, Fault> {
        self.step("angle_entry", &format!("{ring} {}", value.point))?;
        Ok(map.entry(ring, value.point))
    }

    fn angle_pair(&self, value: &Self::Angularity) -> Result<Self::Attribute, Fault> {
        self.step("angle_pair", value.pair)?;
        Ok(value.pair.into())
    }

    fn star_entry(
        &self,
        map: &Self::Map,
        ring: &str,
        name: &Self::Name,
    ) -> Result<Self::Entry, Fault> {
        let name = *name;
        self.step("star_entry", &format!("{ring} {name}"))?;
        Ok(map.entry(ring, name))
    }

    fn star_attribute(&self, value: &Self::Stellium) -> Result<Self::Attribute, Fault> {
        self.step("star_attribute", value.house)?;
        Ok(format!("stellium={}", value.house))
    }

    fn append(&self, entry: &Self::Entry, value: Self::Attribute) -> Result<(), Fault> {
        self.step("append", &value)?;
        entry.borrow_mut().push(value);
        Ok(())
    }

    fn items(&self, map: &Self::Map) -> Result<Self::Items, Fault> {
        self.step("items", "")?;
        Ok(map
            .0
            .borrow()
            .iter()
            .cloned()
            .map(Ok)
            .collect::<Vec<_>>()
            .into_iter())
    }

    fn insert_entry(&self, map: &Self::Map, key: &Self::Key) -> Result<Self::Entry, Fault> {
        self.step("insert_entry", &format!("{} {}", key.0, key.1))?;
        Ok(map.entry(&key.0, key.1))
    }

    fn angle_attribute(&self, pairs: &Self::Pairs) -> Result<Self::Attribute, Fault> {
        let text = pairs.borrow().join(" ");
        self.step("angle_attribute", &text)?;
        Ok(format!("angularity={text}"))
    }

    fn prepend(&self, entry: &Self::Entry, value: Self::Attribute) -> Result<(), Fault> {
        self.step("prepend", &value)?;
        entry.borrow_mut().insert(0, value);
        Ok(())
    }
}

type Ring = (&'static str, Vec<Angle>, Vec<Star>);

fn analysis_input() -> [Ring; 2] {
    [
        (
            "0",
            vec![
                Angle {
                    point: "Moon",
                    pair: "Asc:0.25",
                },
                Angle {
                    point: "Sun",
                    pair: "MC:2.0",
                },
                Angle {
                    point: "Moon",
                    pair: "IC:1.0",
                },
                Angle {
                    point: "Venus",
                    pair: "Asc:1.0",
                },
            ],
            vec![
                Star {
                    names: vec!["Sun", "Moon"],
                    house: "Ninth",
                },
                Star {
                    names: vec!["Moon"],
                    house: "Tenth",
                },
            ],
        ),
        (
            "1",
            vec![Angle {
                point: "Moon",
                pair: "Dsc:0.5",
            }],
            vec![Star {
                names: vec!["Mercury", "Moon"],
                house: "Sixth",
            }],
        ),
    ]
}

const ANALYSIS_TRACE: &[&str] = &[
    "mapping",
    "mapping",
    "angles",
    "angle_entry 0 Moon",
    "angle_pair Asc:0.25",
    "append Asc:0.25",
    "angle_entry 0 Sun",
    "angle_pair MC:2.0",
    "append MC:2.0",
    "angle_entry 0 Moon",
    "angle_pair IC:1.0",
    "append IC:1.0",
    "angle_entry 0 Venus",
    "angle_pair Asc:1.0",
    "append Asc:1.0",
    "stars",
    "names Ninth",
    "star_entry 0 Sun",
    "star_attribute Ninth",
    "append stellium=Ninth",
    "star_entry 0 Moon",
    "star_attribute Ninth",
    "append stellium=Ninth",
    "names Tenth",
    "star_entry 0 Moon",
    "star_attribute Tenth",
    "append stellium=Tenth",
    "angles",
    "angle_entry 1 Moon",
    "angle_pair Dsc:0.5",
    "append Dsc:0.5",
    "stars",
    "names Sixth",
    "star_entry 1 Mercury",
    "star_attribute Sixth",
    "append stellium=Sixth",
    "star_entry 1 Moon",
    "star_attribute Sixth",
    "append stellium=Sixth",
    "items",
    "insert_entry 0 Moon",
    "angle_attribute Asc:0.25 IC:1.0",
    "prepend angularity=Asc:0.25 IC:1.0",
    "insert_entry 0 Sun",
    "angle_attribute MC:2.0",
    "prepend angularity=MC:2.0",
    "insert_entry 0 Venus",
    "angle_attribute Asc:1.0",
    "prepend angularity=Asc:1.0",
    "insert_entry 1 Moon",
    "angle_attribute Dsc:0.5",
    "prepend angularity=Dsc:0.5",
];

#[test]
fn annotation_analysis_retains_raw_groups_and_prepends_angles_in_ring_order() {
    let services = AnalysisServices::default();
    let [first, second] = analysis_input();
    let final_angle = second.1[0];
    let final_star = second.2[0].clone();
    let result: Analyses<AnalysisServices> = collect_analysis(&services, &[first, second]).unwrap();
    assert_eq!(services.trace.into_inner().as_slice(), ANALYSIS_TRACE);

    let row = |name, ring: &str, values: &[&str]| {
        (
            name,
            ring.to_owned(),
            values
                .iter()
                .map(|value| (*value).to_owned())
                .collect::<Vec<_>>(),
        )
    };
    assert_eq!(
        result.angles.rows(),
        [
            row("Moon", "0", &["Asc:0.25", "IC:1.0"]),
            row("Sun", "0", &["MC:2.0"]),
            row("Venus", "0", &["Asc:1.0"]),
            row("Moon", "1", &["Dsc:0.5"]),
        ]
    );
    assert_eq!(
        result.map.rows(),
        [
            row("Sun", "0", &["angularity=MC:2.0", "stellium=Ninth"]),
            row(
                "Moon",
                "0",
                &[
                    "angularity=Asc:0.25 IC:1.0",
                    "stellium=Ninth",
                    "stellium=Tenth"
                ]
            ),
            row("Mercury", "1", &["stellium=Sixth"]),
            row("Moon", "1", &["angularity=Dsc:0.5", "stellium=Sixth"]),
            row("Venus", "0", &["angularity=Asc:1.0"]),
        ]
    );
    assert_eq!(result.angularity, Some(final_angle));
    assert_eq!(result.stellium, Some(final_star));
    assert_eq!(result.name, Some("Moon"));

    let services = AnalysisServices::default();
    let empty = collect_analysis(&services, &[]).unwrap();
    assert!(empty.angles.rows().is_empty() && empty.map.rows().is_empty());
    assert!(empty.angularity.is_none() && empty.stellium.is_none() && empty.name.is_none());
    assert_eq!(services.trace.into_inner(), ["mapping", "mapping", "items"]);
}

#[test]
fn annotation_analysis_propagates_original_stage_error_without_later_callbacks() {
    for (stage, terminal) in [
        ("angles", "angles"),
        ("angle_entry", "angle_entry 0 Moon"),
        ("angle_pair", "angle_pair Asc:0.25"),
        ("append", "append Asc:0.25"),
        ("stars", "stars"),
        ("names", "names Ninth"),
        ("star_entry", "star_entry 0 Sun"),
        ("star_attribute", "star_attribute Ninth"),
        ("items", "items"),
        ("insert_entry", "insert_entry 0 Moon"),
        ("angle_attribute", "angle_attribute Asc:0.25 IC:1.0"),
        ("prepend", "prepend angularity=Asc:0.25 IC:1.0"),
    ] {
        let services = AnalysisServices {
            fail: Some(stage),
            ..AnalysisServices::default()
        };
        assert_eq!(
            collect_analysis(&services, &analysis_input()).err(),
            Some(Fault::Analysis(stage))
        );
        let stop = ANALYSIS_TRACE
            .iter()
            .position(|event| *event == terminal)
            .unwrap();
        assert_eq!(
            services.trace.into_inner().as_slice(),
            &ANALYSIS_TRACE[..=stop],
            "{stage}"
        );
    }
}
