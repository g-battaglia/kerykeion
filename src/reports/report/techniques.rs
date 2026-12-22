//! Standalone technique sections over typed consumed model fields.

use super::{data::*, *};

fn row(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| (*value).to_owned()).collect()
}
fn text(value: &Option<String>) -> &str {
    value
        .as_deref()
        .filter(|value| !value.is_empty())
        .unwrap_or("-")
}
fn table(rows: &[Vec<String>], title: &str) -> Result<String, table::TableError> {
    ascii_table(rows, Some(title))
}
type Sections = Result<Vec<String>, table::TableError>;

pub(super) fn profections(model: &data::Profections) -> Sections {
    let current = &model.current;
    let mut sections = vec![table(
        &[
            row(&["Field", "Value"]),
            row(&["Age", &current.age.to_string()]),
            row(&["Profected House", &current.house.to_string()]),
            row(&["Sign", &current.sign]),
            row(&["Lord of the Year", &humanize(&current.lord)]),
            row(&["Year Begins", &current.year_start]),
            row(&["Year Ends", &current.year_end]),
        ],
        "Current Profection Year",
    )?];
    if !model.years.is_empty() {
        let mut rows = vec![row(&["", "Age", "House", "Sign", "Lord", "Begins", "Ends"])];
        for year in &model.years {
            rows.push(row(&[
                if year.age == current.age { "*" } else { "" },
                &year.age.to_string(),
                &year.house.to_string(),
                &year.sign,
                &humanize(&year.lord),
                &year.year_start,
                &year.year_end,
            ]));
        }
        sections.push(table(&rows, "Profection Years")?);
    }
    Ok(sections)
}

pub(super) fn firdaria(model: &data::Firdaria) -> Sections {
    let mut rows = vec![
        row(&["Field", "Value"]),
        row(&[
            "Sect",
            if model.is_diurnal {
                "Diurnal"
            } else {
                "Nocturnal"
            },
        ]),
    ];
    if let Some(current) = &model.current {
        rows.push(row(&["Current Lord", &humanize(&current.lord)]));
        rows.push(row(&[
            "Ages",
            &format!("{}–{}", current.age_start, current.age_end),
        ]));
    }
    if let Some(current) = &model.current_sub {
        rows.push(row(&["Current Sub-Lord", &humanize(&current.lord)]));
    }
    let mut sections = vec![table(&rows, "Firdaria Summary")?];
    if !model.periods.is_empty() {
        let mut rows = vec![row(&["", "Lord", "Years", "Ages", "Begins", "Ends"])];
        for period in &model.periods {
            rows.push(row(&[
                if model
                    .current
                    .as_ref()
                    .is_some_and(|current| current.start == period.start)
                {
                    "*"
                } else {
                    ""
                },
                &humanize(&period.lord),
                &period.years.to_string(),
                &format!("{}–{}", period.age_start, period.age_end),
                &period.start,
                &period.end,
            ]));
        }
        sections.push(table(&rows, "Firdaria Periods")?);
    }
    if let Some(current) = &model.current
        && !current.sub_periods.is_empty()
    {
        let mut rows = vec![row(&["", "Sub-Lord", "Begins", "Ends"])];
        for period in &current.sub_periods {
            rows.push(row(&[
                if model
                    .current_sub
                    .as_ref()
                    .is_some_and(|sub| sub.start == period.start)
                {
                    "*"
                } else {
                    ""
                },
                &humanize(&period.lord),
                &period.start,
                &period.end,
            ]));
        }
        sections.push(table(
            &rows,
            &format!("Sub-Periods of the {} Period", humanize(&current.lord)),
        )?);
    }
    Ok(sections)
}

fn receptions_table(entries: &[Reception]) -> Result<String, table::TableError> {
    if entries.is_empty() {
        return Ok(String::new());
    }
    let mut rows = vec![row(&["First Planet", "Second Planet", "Type"])];
    for entry in entries {
        rows.push(row(&[
            &humanize(&entry.first_planet),
            &humanize(&entry.second_planet),
            &capitalize(&entry.reception_type),
        ]));
    }
    table(&rows, "Mutual Receptions")
}

pub(super) fn receptions(model: &data::Receptions) -> Sections {
    let text = receptions_table(&model.receptions)?;
    Ok(vec![if text.is_empty() {
        "No mutual receptions between the classical planets.".into()
    } else {
        text
    }])
}

pub(super) fn horary(model: &data::Horary, settings: ReportSettings<'_>) -> Sections {
    let mut rows = vec![row(&[
        "Role",
        "House",
        "Sign",
        "Ruler",
        "Ruler Sign",
        "Ruler House",
        "Dignity",
        "Ret.",
    ])];
    for (role, entry) in [("Querent", &model.querent), ("Quesited", &model.quesited)] {
        rows.push(row(&[
            role,
            &entry.house.to_string(),
            text(&entry.sign),
            &entry
                .ruler
                .as_ref()
                .filter(|value| !value.is_empty())
                .map_or_else(|| "-".into(), |value| humanize(value)),
            text(&entry.ruler_sign),
            &entry
                .ruler_house_number
                .as_ref()
                .filter(|value| value.nonzero())
                .map_or_else(|| "-".into(), ToString::to_string),
            text(&entry.essential_dignity),
            if entry.ruler_retrograde == Some(true) {
                "R"
            } else {
                "-"
            },
        ]));
    }
    let mut sections = vec![table(&rows, "Significators")?];
    if let Some(degree) = model.ascendant_degree {
        sections.push(table(
            &[
                row(&["Field", "Value"]),
                row(&["Ascendant Degree", &format!("{degree:.2}°")]),
            ],
            "Ascendant",
        )?);
    }
    if !model.considerations.is_empty() {
        let mut rows = vec![row(&["Consideration", "Status"])];
        for entry in &model.considerations {
            let label = settings
                .horary_labels
                .map(|labels| {
                    labels
                        .get(&entry.key)
                        .cloned()
                        .unwrap_or_else(|| humanize(&entry.key))
                })
                .unwrap_or_else(|| {
                    serde_json::from_value::<HoraryConsiderationKey>(serde_json::Value::String(
                        entry.key.clone(),
                    ))
                    .map_or_else(
                        |_| humanize(&entry.key),
                        |key| horary_consideration_label(key).to_owned(),
                    )
                });
            rows.push(row(&[&label, &capitalize(&entry.status)]));
        }
        sections.push(table(&rows, "Considerations Before Judgment")?);
    }
    let receptions = receptions_table(&model.mutual_receptions)?;
    if !receptions.is_empty() {
        sections.push(receptions);
    }
    Ok(sections)
}

pub(super) fn dominants(model: &data::Dominants) -> Sections {
    let mut rows = vec![
        row(&["Field", "Value"]),
        row(&["Strategy", &humanize(&model.strategy_name)]),
    ];
    if let Some(method) = model.method.as_deref().filter(|value| !value.is_empty()) {
        rows.push(row(&["Method", &humanize(method)]));
    }
    for (label, value) in [
        ("Dominant Planet", &model.dominant_planet),
        ("Dominant Sign", &model.dominant_sign),
        ("Dominant Element", &model.dominant_element),
        ("Dominant Quality", &model.dominant_quality),
        ("Dominant House", &model.dominant_house),
    ] {
        if let Some(value) = value.as_deref().filter(|value| !value.is_empty()) {
            rows.push(row(&[label, &humanize(value)]));
        }
    }
    let mut sections = vec![table(&rows, "Dominants Summary")?];
    for (title, entries) in [
        ("Planets", &model.planets),
        ("Signs", &model.signs),
        ("Elements", &model.elements),
        ("Qualities", &model.qualities),
        ("Houses", &model.houses),
        ("Polarities", &model.polarities),
        ("Hemispheres", &model.hemispheres),
        ("Quadrants", &model.quadrants),
    ] {
        if entries.is_empty() {
            continue;
        }
        let mut rows = vec![row(&["Rank", "Name", "Score", "Share"])];
        for entry in entries {
            rows.push(row(&[
                &entry.rank.to_string(),
                &humanize(&entry.name),
                &format!("{:.2}", entry.score),
                &entry
                    .percentage
                    .map_or_else(|| "-".into(), |value| format!("{value:.1}%")),
            ]));
        }
        sections.push(table(&rows, &format!("Dominant {title}"))?);
    }
    Ok(sections)
}

fn periods(entries: &[ReleasingPeriod], title: &str) -> Result<String, table::TableError> {
    let mut rows = vec![row(&[
        "Level", "Sign", "Ruler", "Years", "Begins", "Ends", "Peak", "LB",
    ])];
    for entry in entries {
        rows.push(row(&[
            &format!("L{}", entry.level),
            &entry.sign,
            &entry
                .ruler
                .as_deref()
                .filter(|value| !value.is_empty())
                .map_or_else(|| "-".into(), humanize),
            &format!("{:.2}", entry.years),
            &entry.start,
            &entry.end,
            if entry.is_angular { "*" } else { "" },
            if entry.is_loosing_the_bond { "*" } else { "" },
        ]));
    }
    table(&rows, title)
}
pub(super) fn releasing(model: &data::Releasing) -> Sections {
    let mut sections = vec![table(
        &[
            row(&["Field", "Value"]),
            row(&["Lot", &capitalize(&model.lot)]),
            row(&["Lot Sign", &model.lot_sign]),
            row(&[
                "Lot Degree",
                &format!(
                    "{}°",
                    crate::foundation::utilities::format_absolute_degrees(model.lot_degree, 2)
                ),
            ]),
        ],
        "Releasing Summary",
    )?];
    for (title, entries) in [
        ("Level 1 Periods", &model.periods),
        ("Current Period Chain", &model.current_path),
    ] {
        if !entries.is_empty() {
            sections.push(periods(entries, title)?);
        }
    }
    Ok(sections)
}

fn eclipse(
    value: &Eclipse,
    title: &str,
    sections: &mut Vec<String>,
) -> Result<(), table::TableError> {
    let mut rows = vec![row(&["Field", "Value"])];
    for (label, value) in [("Date", &value.datestamp), ("Type", &value.kind)] {
        if let Some(value) = value.as_deref().filter(|value| !value.is_empty()) {
            rows.push(row(&[label, value]));
        }
    }
    if rows.len() > 1 {
        sections.push(table(&rows, title)?);
    }
    Ok(())
}
pub(super) fn moon(model: &Moon) -> Sections {
    let moon = &model.moon;
    let mut sections = Vec::new();
    let mut rows = vec![row(&["Field", "Value"])];
    if let Some(name) = &moon.phase_name {
        rows.push(row(&[
            "Phase Name",
            format!("{} {}", name, moon.emoji.as_deref().unwrap_or("")).trim(),
        ]));
    }
    for (label, value) in [
        ("Major Phase", &moon.major_phase),
        ("Stage", &moon.stage),
        ("Illumination", &moon.illumination),
    ] {
        if let Some(value) = value {
            rows.push(row(&[
                label,
                &if label == "Stage" {
                    capitalize(value)
                } else {
                    value.clone()
                },
            ]));
        }
    }
    if let Some(age) = &moon.age_days {
        rows.push(row(&["Age (days)", &age.to_string()]));
    }
    if let Some(age) = moon.age_days_precise {
        rows.push(row(&["Age (exact days)", &format!("{age:.4}")]));
    }
    if let Some(cycle) = &moon.lunar_cycle {
        rows.push(row(&["Lunar Cycle", cycle]));
    }
    if let Some(zodiac) = &moon.zodiac {
        rows.push(row(&["Sun Sign", &zodiac.sun_sign]));
        rows.push(row(&["Moon Sign", &zodiac.moon_sign]));
    }
    if rows.len() > 1 {
        sections.push(table(&rows, "Moon Summary")?);
    }
    if let Some(details) = &moon.detailed {
        if let Some(illumination) = &details.illumination_details {
            let mut rows = vec![row(&["Field", "Value"])];
            if let Some(value) = illumination.percentage {
                rows.push(row(&["Percentage", &format!("{}%", python_float(value))]));
            }
            if let Some(value) = illumination.visible_fraction {
                rows.push(row(&["Visible Fraction", &format!("{value:.4}")]));
            }
            if let Some(value) = illumination.phase_angle {
                rows.push(row(&["Phase Angle", &format!("{value:.2}°")]));
            }
            if rows.len() > 1 {
                sections.push(table(&rows, "Illumination Details")?);
            }
        }
        if let Some(upcoming) = &details.upcoming_phases {
            let mut rows = vec![row(&["Phase", "Last", "Next"])];
            for (label, window) in [
                ("New Moon", &upcoming.new_moon),
                ("First Quarter", &upcoming.first_quarter),
                ("Full Moon", &upcoming.full_moon),
                ("Last Quarter", &upcoming.last_quarter),
            ] {
                if let Some(window) = window {
                    rows.push(row(&[
                        label,
                        window
                            .last
                            .as_ref()
                            .and_then(|event| event.datestamp.as_deref())
                            .filter(|value| !value.is_empty())
                            .unwrap_or("N/A"),
                        window
                            .next
                            .as_ref()
                            .and_then(|event| event.datestamp.as_deref())
                            .filter(|value| !value.is_empty())
                            .unwrap_or("N/A"),
                    ]));
                }
            }
            if rows.len() > 1 {
                sections.push(table(&rows, "Upcoming Phases")?);
            }
        }
    }
    if let Some(value) = &moon.next_lunar_eclipse {
        eclipse(value, "Next Lunar Eclipse", &mut sections)?;
    }
    if let Some(sun) = &model.sun {
        let mut rows = vec![row(&["Field", "Value"])];
        for (label, instant) in [
            ("Sunrise", &sun.sunrise),
            ("Sunset", &sun.sunset),
            ("Solar Noon", &sun.solar_noon),
        ] {
            if let Some(instant) = instant {
                rows.push(row(&[
                    label,
                    &format!("{:02}:{:02}", instant.hour, instant.minute),
                ]));
            }
        }
        if let Some(duration) = sun.day_length {
            rows.push(row(&[
                "Day Length",
                &crate::foundation::calendar_utilities::native_duration_hhmm(duration),
            ]));
        }
        if let Some(position) = &sun.position {
            if let Some(value) = position.altitude {
                rows.push(row(&["Sun Altitude", &format!("{value:.2}°")]));
            }
            if let Some(value) = position.azimuth {
                rows.push(row(&["Sun Azimuth", &format!("{value:.2}°")]));
            }
        }
        if rows.len() > 1 {
            sections.push(table(&rows, "Sun Info")?);
        }
        if let Some(value) = &sun.next_solar_eclipse {
            eclipse(value, "Next Solar Eclipse", &mut sections)?;
        }
    }
    if let Some(location) = &model.location {
        let mut rows = vec![row(&["Field", "Value"])];
        for (label, value) in [
            ("Latitude", &location.latitude),
            ("Longitude", &location.longitude),
        ] {
            if let Some(value) = value {
                rows.push(row(&[label, value]));
            }
        }
        if let Some(value) = location.using_default_location {
            rows.push(row(&["Default Location", if value { "Yes" } else { "No" }]));
        }
        if rows.len() > 1 {
            sections.push(table(&rows, "Location")?);
        }
    }
    Ok(sections)
}
