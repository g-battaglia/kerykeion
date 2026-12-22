//! Borrowed canonical subject fields rendered directly as semantic XML.

use super::{Attrs, ChartPoint, Subject, chart_views::Model};

struct Birth<'a> {
    date: String,
    city: Option<&'a str>,
    nation: Option<&'a str>,
    latitude: f64,
    longitude: f64,
    timezone: Option<&'a str>,
}

enum Extra<'a> {
    None,
    Composite(&'a crate::subjects::composite::CompositeSubject),
    Return(crate::techniques::returns::ReturnType),
}

/// Render one actual dated, composite or return owner without object lookup.
pub(super) fn subject(model: Model<'_>, transit: bool) -> String {
    match model {
        Model::Subject(subject, midpoints) => {
            let date = &subject.metadata;
            render(
                subject,
                Some(Birth {
                    date: format!(
                        "{}-{:02}-{:02} {:02}:{:02}",
                        date.year, date.month, date.day, date.hour, date.minute
                    ),
                    city: Some(&date.city),
                    nation: Some(&date.nation),
                    latitude: date.lat,
                    longitude: date.lng,
                    timezone: Some(&date.tz_str),
                }),
                Extra::None,
                midpoints,
                transit,
            )
        }
        Model::Composite(subject) => render(
            &subject.subject,
            None,
            Extra::Composite(subject),
            None,
            transit,
        ),
        Model::Return(subject) => {
            let data = &subject.subject.metadata;
            let birth = data
                .lat
                .zip(data.lng)
                .zip(data.iso_formatted_local_datetime.as_deref())
                .map(|((latitude, longitude), iso)| {
                    let (date, time) = iso.split_once('T').unwrap_or((iso, ""));
                    let time = time
                        .split('+')
                        .next()
                        .unwrap_or("")
                        .split('Z')
                        .next()
                        .unwrap_or("");
                    Birth {
                        date: format!(
                            "{date} {}",
                            time.split(':').take(2).collect::<Vec<_>>().join(":")
                        ),
                        city: data.city.as_deref(),
                        nation: data.nation.as_deref(),
                        latitude,
                        longitude,
                        timezone: data.tz_str.as_deref(),
                    }
                });
            render(
                &subject.subject,
                birth,
                Extra::Return(subject.return_type),
                None,
                transit,
            )
        }
        _ => unreachable!("subject renderer requires a canonical subject owner"),
    }
}

fn point_section(lines: &mut Vec<String>, tag: &str, points: impl IntoIterator<Item = String>) {
    let points: Vec<_> = points.into_iter().collect();
    if points.is_empty() {
        return;
    }
    lines.push(format!("  {}", super::open_tag(tag, &Attrs::new())));
    lines.extend(points.into_iter().map(|point| format!("    {point}")));
    lines.push(format!("  {}", super::close_tag(tag)));
}

fn render<M>(
    subject: &Subject<M>,
    birth: Option<Birth<'_>>,
    extra: Extra<'_>,
    midpoints: Option<&[ChartPoint]>,
    transit: bool,
) -> String {
    let mut attrs = Attrs::new();
    attrs.set("name", &subject.name);
    let mut lines = vec![super::open_tag("chart", &attrs)];
    if let Some(birth) = birth {
        let mut attrs = Attrs::new();
        attrs
            .set("date", birth.date)
            .set_opt("city", birth.city)
            .set_opt("nation", birth.nation)
            .set("lat", format!("{:.2}", birth.latitude))
            .set("lng", format!("{:.2}", birth.longitude))
            .set("lng_dir", if birth.longitude < 0.0 { "W" } else { "E" })
            .set_opt("tz", birth.timezone);
        lines.push(format!(
            "  {}",
            super::self_closing(
                if transit {
                    "transit_data"
                } else {
                    "birth_data"
                },
                &attrs
            )
        ));
    }
    let mut attrs = Attrs::new();
    attrs
        .set("zodiac", subject.zodiac_type.as_str())
        .set("house_system", subject.effective_house_system_name())
        .set("perspective", subject.perspective_type.as_str())
        .set_opt(
            "sidereal_mode",
            subject.sidereal_mode.map(|mode| mode.as_str()),
        );
    lines.push(format!("  {}", super::self_closing("config", &attrs)));
    for fallback in &subject.polar_house_fallbacks {
        let mut attrs = Attrs::new();
        attrs
            .set("strategy", &fallback.strategy)
            .set_opt("requested", fallback.requested_house_system_name.as_deref())
            .set_opt("used", fallback.used_house_system_name.as_deref())
            .set("latitude", format!("{:.4}", fallback.latitude))
            .set("affects", fallback.affects.join(","))
            .set("used_latitude", format!("{:.4}", fallback.used_latitude));
        lines.push(format!(
            "  {}",
            super::self_closing("polar_house_fallback", &attrs)
        ));
    }
    for group in &subject.coincident_house_cusps {
        let mut attrs = Attrs::new();
        attrs.set(
            "houses",
            group
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(","),
        );
        lines.push(format!(
            "  {}",
            super::self_closing("coincident_house_cusps", &attrs)
        ));
    }
    match extra {
        Extra::None => {}
        Extra::Composite(composite) => {
            let mut attrs = Attrs::new();
            attrs
                .set("type", composite.composite_chart_type.as_str())
                .set("first_subject", &composite.first_subject.name)
                .set("second_subject", &composite.second_subject.name)
                .set_opt(
                    "house_anchor",
                    composite.house_anchor.map(|value| value.as_str()),
                )
                .set_opt(
                    "house_frame",
                    composite.house_frame.map(|value| value.as_str()),
                );
            lines.push(format!(
                "  {}",
                super::self_closing("composite_info", &attrs)
            ));
        }
        Extra::Return(kind) => {
            let mut attrs = Attrs::new();
            attrs.set("type", kind.as_str());
            lines.push(format!("  {}", super::self_closing("return_info", &attrs)));
        }
    }
    let active = if subject.active_points.is_empty() {
        &super::LEGACY_ACTIVE_POINTS[..]
    } else {
        &subject.active_points[..]
    };
    point_section(
        &mut lines,
        "planets",
        active
            .iter()
            .filter(|point| {
                !super::AXES_SECTION_NAMES.contains(&point.as_str())
                    && !point.as_str().ends_with("_Lunar_Node")
            })
            .filter_map(|point| subject.point(*point))
            .map(super::kerykeion_point_to_context),
    );
    point_section(
        &mut lines,
        "axes",
        super::AXES_AND_NODES_IN_READING_ORDER
            .iter()
            .filter_map(|point| subject.point(*point))
            .map(super::kerykeion_point_to_context),
    );
    point_section(
        &mut lines,
        "fixed_stars",
        subject
            .fixed_stars
            .iter()
            .map(super::kerykeion_point_to_context),
    );
    point_section(
        &mut lines,
        "active_midpoints",
        midpoints
            .unwrap_or(&subject.active_midpoints)
            .iter()
            .map(super::kerykeion_point_to_context),
    );
    lines.push(format!("  {}", super::open_tag("houses", &Attrs::new())));
    for house in [
        &subject.first_house,
        &subject.second_house,
        &subject.third_house,
        &subject.fourth_house,
        &subject.fifth_house,
        &subject.sixth_house,
        &subject.seventh_house,
        &subject.eighth_house,
        &subject.ninth_house,
        &subject.tenth_house,
        &subject.eleventh_house,
        &subject.twelfth_house,
    ] {
        let mut attrs = Attrs::new();
        attrs
            .set("name", &house.name)
            .set(
                "cusp",
                super::format_degrees_below_bound(house.position, 30.0, 2),
            )
            .set("sign", super::sign_full_name(house.sign.code()));
        lines.push(format!("    {}", super::self_closing("house", &attrs)));
    }
    lines.push(format!("  {}", super::close_tag("houses")));
    if let Some(lunar) = &subject.lunar_phase {
        lines.push(format!("  {}", super::lunar_phase_to_context(lunar)));
    }
    lines.push(super::close_tag("chart"));
    lines.join("\n")
}
