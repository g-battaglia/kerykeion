//! Direct typed subject, point and optional-enrichment report sections.

use super::{
    ANGLE_NAMES, ChartPoint, LOT_NAMES, MAIN_PLANET_NAMES, NODE_NAMES, ReportGenerator,
    SubjectView, ascii_table, capitalize, find_star, humanize, sanitize, sign_emoji,
    states_diurnality, table,
};
use std::collections::HashMap;

type TextResult = std::result::Result<String, table::TableError>;
fn row(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| (*value).to_owned()).collect()
}
fn truth(value: &Option<String>) -> Option<&str> {
    value.as_deref().filter(|value| !value.is_empty())
}

impl<'a> ReportGenerator<'a> {
    pub(super) fn subject_data_report(self, subject: SubjectView<'a>, label: &str) -> TextResult {
        let mut birth = vec![
            row(&["Field", "Value"]),
            row(&["Name", &sanitize(subject.name())]),
        ];
        if let SubjectView::Composite(composite) = subject {
            birth.push(row(&[
                "Composite Members",
                &format!(
                    "{} & {}",
                    sanitize(&composite.first_subject.name),
                    sanitize(&composite.second_subject.name)
                ),
            ]));
            birth.push(row(&[
                "Composite Type",
                composite.composite_chart_type.as_str(),
            ]));
            if let Some(anchor) = composite.house_anchor {
                let anchor_name = anchor.as_str();
                let anchor = match composite.house_frame.map(|frame| frame.as_str()) {
                    Some("midpoints") => {
                        format!("{} (not held: no frame spans the two charts)", anchor_name)
                    }
                    Some("gapped") => format!(
                        "{} (not held: the twelve cusps are not a house division)",
                        anchor_name
                    ),
                    _ => anchor_name.to_owned(),
                };
                birth.push(row(&["House Anchor", &anchor]));
            }
        }
        if let Some(kind) = subject.return_type() {
            birth.push(row(&["Return Type", kind.as_str()]));
        }
        if let SubjectView::Natal(subject) = subject {
            birth.push(row(&[
                "Date",
                &format!("{:02}/{:02}/{}", subject.day, subject.month, subject.year),
            ]));
            birth.push(row(&[
                "Time",
                &format!("{:02}:{:02}", subject.hour, subject.minute),
            ]));
        }
        for (name, value) in [("City", subject.city()), ("Nation", subject.nation())] {
            if let Some(value) = value.filter(|value| !value.is_empty()) {
                birth.push(row(&[name, &sanitize(value)]));
            }
        }
        for (name, value) in [("Latitude", subject.lat()), ("Longitude", subject.lng())] {
            if let Some(value) = value {
                birth.push(row(&[name, &format!("{value:.4}°")]));
            }
        }
        for (name, value) in [
            ("Timezone", subject.tz_str()),
            ("Day of Week", subject.day_of_week()),
            ("ISO Local Datetime", subject.iso_local()),
        ] {
            if let Some(value) = value.filter(|value| !value.is_empty()) {
                birth.push(row(&[name, value]));
            }
        }
        if states_diurnality(subject.perspective(), subject.is_diurnal()) {
            birth.push(row(&[
                "Diurnality",
                if subject.is_diurnal() == Some(true) {
                    "Diurnal"
                } else {
                    "Nocturnal"
                },
            ]));
        }
        let mut settings = vec![
            row(&["Setting", "Value"]),
            row(&["Zodiac Type", &subject.zodiac_type()]),
        ];
        if let Some(mode) = subject.sidereal_mode().filter(|value| !value.is_empty()) {
            settings.push(row(&["Sidereal Mode", &mode]));
        }
        let mut system = subject.effective_houses_system_name();
        if let Some(fallback) = subject.main_house_fallback()
            && let Some(requested) = fallback
                .requested_house_system_name
                .as_deref()
                .filter(|name| !name.is_empty() && *name != system)
        {
            system = format!("{system} (substituted for {requested})");
        }
        settings.push(row(&["Houses System", &system]));
        for group in subject.coincident_house_cusps() {
            settings.push(row(&[
                "Cusps On One Longitude",
                &group
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(", "),
            ]));
        }
        settings.push(row(&["Perspective Type", subject.perspective().as_str()]));
        if let Some(day) = subject.julian_day() {
            settings.push(row(&["Julian Day", &format!("{day:.6}")]));
        }
        if subject.active_points_count() > 0 {
            settings.push(row(&[
                "Active Points Count",
                &subject.active_points_count().to_string(),
            ]));
        }
        let birth = ascii_table(&birth, Some(&format!("{label} — Birth Data")))?;
        let settings = ascii_table(&settings, Some(&format!("{label} — Settings")))?;
        Ok(format!("{birth}\n\n{settings}"))
    }

    pub(super) fn celestial_points_report(
        self,
        subject: SubjectView<'a>,
        title: &str,
    ) -> TextResult {
        let points = subject
            .collect_points()
            .into_iter()
            .filter(|point| !LOT_NAMES.contains(&point.name.as_str()))
            .collect::<Vec<_>>();
        if points.is_empty() {
            return Ok("No celestial points data available.".into());
        }
        let sorted = ordered(points);
        self.points_table(&sorted, title, &HashMap::new())
    }

    pub(super) fn lots_report(self, subject: SubjectView<'a>, title: &str) -> TextResult {
        let points = subject.collect_points();
        let lots = LOT_NAMES
            .into_iter()
            .filter_map(|name| {
                points
                    .iter()
                    .rev()
                    .copied()
                    .find(|point| point.name == name)
            })
            .collect::<Vec<_>>();
        if lots.is_empty() {
            return Ok(String::new());
        }
        self.points_table(&lots, title, &HashMap::new())
    }

    pub(super) fn dignities_report(self, subject: SubjectView<'a>, title: &str) -> TextResult {
        let mut rows = vec![row(&["Point", "Sign", "Dignity"])];
        for point in subject.collect_points() {
            if let Some(dignity) = truth(&point.essential_dignity) {
                rows.push(row(&[
                    &humanize(&point.name),
                    &format!("{} {}", point.sign, sign_emoji(&point.emoji)),
                    dignity,
                ]));
            }
        }
        if rows.len() == 1 {
            return Ok(String::new());
        }
        ascii_table(&rows, Some(title))
    }

    pub(super) fn nakshatra_report(self, subject: SubjectView<'a>, title: &str) -> TextResult {
        let mut rows = vec![row(&["Point", "Nakshatra", "#", "Pada", "Lord"])];
        for point in subject.collect_points() {
            if let Some(name) = truth(&point.nakshatra) {
                rows.push(row(&[
                    &humanize(&point.name),
                    name,
                    &point
                        .nakshatra_number
                        .map_or_else(|| "-".into(), |value| value.to_string()),
                    &point
                        .nakshatra_pada
                        .map_or_else(|| "-".into(), |value| value.to_string()),
                    &truth(&point.nakshatra_lord).map_or_else(|| "-".into(), humanize),
                ]));
            }
        }
        if rows.len() == 1 {
            return Ok(String::new());
        }
        ascii_table(&rows, Some(title))
    }

    pub(super) fn gauquelin_report(self, subject: SubjectView<'a>, title: &str) -> TextResult {
        let mut rows = vec![row(&["Point", "Sector"])];
        for point in subject.collect_points() {
            if let Some(sector) = point.gauquelin_sector {
                rows.push(row(&[&humanize(&point.name), &format!("{sector:.2}")]));
            }
        }
        if rows.len() == 1 {
            return Ok(String::new());
        }
        if let Some(clamp) = subject.polar_fallbacks().iter().find(|record| {
            record.requested_house_system_identifier == "G"
                && record.used_latitude != record.latitude
        }) {
            rows.push(row(&[
                "(computed at)",
                &format!("{:.4}° not {:.4}°", clamp.used_latitude, clamp.latitude),
            ]));
        }
        ascii_table(&rows, Some(title))
    }

    pub(super) fn points_table(
        self,
        points: &[&ChartPoint],
        title: &str,
        constellations: &HashMap<String, String>,
    ) -> TextResult {
        let magnitude = points.iter().any(|point| point.magnitude.is_some());
        let motion = points.iter().any(|point| point.motion_state.is_some());
        let oob = points
            .iter()
            .any(|point| point.is_out_of_bounds == Some(true));
        let constellation = !constellations.is_empty();
        let mut header = row(&["Point"]);
        if constellation {
            header.push("Constellation".into());
        }
        header.extend(row(&["Sign", "Position"]));
        if magnitude {
            header.push("Mag.".into());
        }
        header.push("Speed".into());
        if motion {
            header.push("Motion".into());
        }
        header.push("Decl.".into());
        if oob {
            header.push("OOB".into());
        }
        header.extend(row(&["Ret.", "House"]));
        let mut rows = vec![header];
        for point in points {
            let mut cells = vec![humanize(&point.name)];
            if constellation {
                cells.push(
                    constellations
                        .get(&point.name)
                        .cloned()
                        .unwrap_or_else(|| "-".into()),
                );
            }
            cells.push(format!("{} {}", point.sign, sign_emoji(&point.emoji)));
            cells.push(format!(
                "{}°",
                crate::foundation::utilities::format_degrees_below_bound(point.position, 30.0, 2)
            ));
            if magnitude {
                cells.push(
                    point
                        .magnitude
                        .map_or_else(|| "N/A".into(), |value| format!("{value:+.2}")),
                );
            }
            cells.push(
                point
                    .speed
                    .map_or_else(|| "N/A".into(), |value| format!("{value:+.4}°/d")),
            );
            if motion {
                cells.push(point.motion_state.map_or_else(
                    || "-".into(),
                    |value| match crate::rendering::charts::motion_state_name(value) {
                        "stationary_retrograde" => "Stationary (SR)".into(),
                        "stationary_direct" => "Stationary (SD)".into(),
                        value => capitalize(value),
                    },
                ));
            }
            cells.push(
                point
                    .declination
                    .map_or_else(|| "N/A".into(), |value| format!("{value:+.2}°")),
            );
            if oob {
                cells.push(
                    if point.is_out_of_bounds == Some(true) {
                        "Y"
                    } else {
                        "-"
                    }
                    .into(),
                );
            }
            cells.push(
                if point.retrograde == Some(true) {
                    "R"
                } else {
                    "-"
                }
                .into(),
            );
            cells.push(
                point
                    .house
                    .map_or_else(|| "-".into(), |value| humanize(value.as_str())),
            );
            rows.push(cells);
        }
        ascii_table(&rows, Some(title))
    }

    pub(super) fn fixed_stars_report(self, subject: SubjectView<'a>, title: &str) -> TextResult {
        if subject.fixed_stars().is_empty() {
            return Ok(String::new());
        }
        let mut constellations = HashMap::new();
        for point in subject.fixed_stars() {
            if let Some(value) = self
                .catalog_metadata
                .and_then(|catalog| find_star(catalog, &point.name))
                .and_then(|metadata| metadata.constellation.as_ref())
                .filter(|value| !value.is_empty())
            {
                constellations.insert(point.name.clone(), value.clone());
            }
        }
        self.points_table(
            &subject.fixed_stars().iter().collect::<Vec<_>>(),
            title,
            &constellations,
        )
    }

    pub(super) fn midpoints_report(self, subject: SubjectView<'a>, title: &str) -> TextResult {
        if subject.active_midpoints().is_empty() {
            return Ok(String::new());
        }
        self.points_table(
            &subject.active_midpoints().iter().collect::<Vec<_>>(),
            title,
            &HashMap::new(),
        )
    }

    pub(super) fn houses_report(self, subject: SubjectView<'a>, title: &str) -> TextResult {
        let houses = subject.collect_houses();
        if houses.is_empty() {
            return Ok("No houses data available.".into());
        }
        let mut rows = vec![row(&["House", "Sign", "Position", "Absolute Position"])];
        for house in houses {
            rows.push(row(&[
                &humanize(&house.name),
                &format!("{} {}", house.sign, sign_emoji(&house.emoji)),
                &format!(
                    "{}°",
                    crate::foundation::utilities::format_degrees_below_bound(
                        house.position,
                        30.0,
                        2
                    )
                ),
                &format!(
                    "{}°",
                    crate::foundation::utilities::format_absolute_degrees(house.abs_pos, 2)
                ),
            ]));
        }
        let system = subject.effective_houses_system_name();
        ascii_table(
            &rows,
            Some(&if system.is_empty() {
                title.to_owned()
            } else {
                format!("{title} ({system})")
            }),
        )
    }

    pub(super) fn lunar_phase_report(self, subject: SubjectView<'a>) -> TextResult {
        let Some(lunar) = subject.lunar_phase() else {
            return Ok(String::new());
        };
        ascii_table(
            &[
                row(&["Lunar Phase Information", "Value"]),
                row(&[
                    "Phase Name",
                    &format!(
                        "{} {}",
                        lunar.moon_phase_name.as_str(),
                        lunar.moon_emoji.as_str()
                    ),
                ]),
                row(&[
                    "Sun-Moon Angle",
                    &format!("{:.2}°", lunar.degrees_between_s_m),
                ]),
                row(&["Lunation Day", &lunar.moon_phase.to_string()]),
            ],
            Some("Lunar Phase"),
        )
    }
}

pub(super) fn ordered(points: Vec<&ChartPoint>) -> Vec<&ChartPoint> {
    let order = ANGLE_NAMES
        .into_iter()
        .chain(MAIN_PLANET_NAMES)
        .chain(NODE_NAMES)
        .collect::<Vec<_>>();
    let mut sorted = Vec::with_capacity(points.len());
    for name in &order {
        sorted.extend(
            points
                .iter()
                .copied()
                .filter(|point| point.name.as_str() == *name),
        );
    }
    sorted.extend(
        points
            .iter()
            .copied()
            .filter(|point| !order.contains(&point.name.as_str())),
    );
    sorted
}
