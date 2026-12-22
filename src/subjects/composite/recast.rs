//! Typed composite validation, midpoint assembly and Davison request selection.
use super::{
    AstrologicalPoint, BirthData, ChartPoint, CompositeChartType, CompositeConfiguration,
    CompositeDiagnostic, CompositeDiagnosticLevel, CompositeHouseAnchor, CompositeHouseFrame,
    CompositeMidpoint, CompositeMidpointParent, CompositeRequest, CompositeSubject,
    CompositeSubjectFactory, DavisonLocation, EphemerisBackend, HashMap, HouseName, KerykeionError,
    OPPOSITE_PAIRS_ORDERED, Perspective, PointType, Result, Subject, angle_is_its_cusp,
    calculate_moon_phase, circular_mean, coincident_cusp_groups, composite_frame, create_subject,
    cusps_are_a_house_division, frame, normalize_degree, place_on_composite_frame,
    point_from_degree,
};

pub(super) fn initialize<'a>(
    first: &'a Subject,
    second: &'a Subject,
    name: Option<&str>,
    anchor: CompositeHouseAnchor,
) -> Result<CompositeSubjectFactory<'a>> {
    let (name, active_points) = settings(
        &first.name,
        &first.active_points,
        &CompositeConfiguration::from_subject(first),
        &second.name,
        &second.active_points,
        &CompositeConfiguration::from_subject(second),
        name,
    )?;
    Ok(CompositeSubjectFactory {
        first_subject: first,
        second_subject: second,
        name,
        house_anchor: anchor,
        active_points,
        configuration: CompositeConfiguration::from_subject(first),
    })
}

pub(super) fn settings(
    first_name: &str,
    first_active: &[AstrologicalPoint],
    first_config: &CompositeConfiguration,
    second_name: &str,
    second_active: &[AstrologicalPoint],
    second_config: &CompositeConfiguration,
    name: Option<&str>,
) -> Result<(String, Vec<AstrologicalPoint>)> {
    let common = crate::analysis::aspects::find_common_active_points(
        &first_active
            .iter()
            .map(|p| p.as_str().to_owned())
            .collect::<Vec<_>>(),
        &second_active
            .iter()
            .map(|p| p.as_str().to_owned())
            .collect::<Vec<_>>(),
    );
    if common.is_empty() {
        return Err(KerykeionError::ApplicationError("The two subjects share no common active points; a composite chart needs at least one. Align their active_points.".into()));
    }
    for (different, message) in [
        (
            first_config.zodiac_type != second_config.zodiac_type,
            "Both subjects must have the same zodiac type",
        ),
        (
            first_config.sidereal_mode != second_config.sidereal_mode,
            "Both subjects must have the same sidereal mode",
        ),
        (
            first_config.sidereal_mode == Some(crate::foundation::systems::SiderealMode::User)
                && (first_config.custom_ayanamsa_t0 != second_config.custom_ayanamsa_t0
                    || first_config.custom_ayanamsa_ayan_t0
                        != second_config.custom_ayanamsa_ayan_t0),
            "Both subjects must have the same custom ayanamsa values",
        ),
        (
            first_config.houses_system_identifier != second_config.houses_system_identifier,
            "Both subjects must have the same houses system",
        ),
        (
            first_config.houses_system_name != second_config.houses_system_name,
            "Both subjects must have the same houses system name",
        ),
        (
            first_config.perspective_type != second_config.perspective_type,
            "Both subjects must have the same perspective type",
        ),
    ] {
        if different {
            return Err(KerykeionError::ApplicationError(message.into()));
        }
    }
    Ok((
        name.map(str::to_owned)
            .unwrap_or_else(|| format!("{first_name} and {second_name} Composite Chart")),
        common
            .iter()
            .map(|value| value.parse())
            .collect::<Result<_>>()?,
    ))
}

/// Ordered typed diagnostic sink used by native and public binding consumers.
fn emit(
    sink: &mut dyn FnMut(CompositeDiagnostic) -> Result<()>,
    level: CompositeDiagnosticLevel,
    message: String,
) -> Result<()> {
    sink(CompositeDiagnostic {
        level,
        logger: "kerykeion.composite_subject.factory",
        message,
    })
}

pub(super) fn midpoint(factory: &CompositeSubjectFactory<'_>) -> Result<CompositeSubject> {
    midpoint_with_diagnostics(factory, &mut |record| {
        match record.level {
            CompositeDiagnosticLevel::Info => log::info!("{}", record.message),
            CompositeDiagnosticLevel::Warning => log::warn!("{}", record.message),
        }
        Ok(())
    })
}

pub(super) fn midpoint_with_diagnostics(
    factory: &CompositeSubjectFactory<'_>,
    sink: &mut dyn FnMut(CompositeDiagnostic) -> Result<()>,
) -> Result<CompositeSubject> {
    let midpoint = midpoint_base(
        factory.first_subject,
        factory.second_subject,
        CompositeRequest {
            name: &factory.name,
            house_anchor: factory.house_anchor,
            active_points: &factory.active_points,
            configuration: &factory.configuration,
        },
        sink,
    )?;
    Ok(CompositeSubject {
        subject: midpoint.subject.into(),
        first_subject: factory.first_subject.clone().into(),
        second_subject: factory.second_subject.clone().into(),
        composite_chart_type: CompositeChartType::Midpoint,
        house_anchor: Some(factory.house_anchor),
        house_frame: Some(midpoint.house_frame),
    })
}

pub(super) fn midpoint_base<M>(
    first: &crate::foundation::models::Subject<M>,
    second: &crate::foundation::models::Subject<M>,
    request: CompositeRequest<'_>,
    sink: &mut dyn FnMut(CompositeDiagnostic) -> Result<()>,
) -> Result<CompositeMidpoint> {
    let first = CompositeMidpointParent::from_subject(first, request.active_points);
    let second = CompositeMidpointParent::from_subject(second, request.active_points);
    midpoint_inputs(&first, &second, request, sink)
}

pub(super) fn midpoint_inputs(
    first: &CompositeMidpointParent,
    second: &CompositeMidpointParent,
    request: CompositeRequest<'_>,
    sink: &mut dyn FnMut(CompositeDiagnostic) -> Result<()>,
) -> Result<CompositeMidpoint> {
    if first.effective_house_system != second.effective_house_system {
        return Err(KerykeionError::ApplicationError(format!(
            "Both subjects must have the same houses system: {}'s cusps were computed with {} and {}'s with {}. A house system undefined at one subject's latitude was substituted there; see polar_house_fallbacks on that subject.",
            first.name,
            crate::foundation::utilities::python_repr_str(&first.effective_house_system_name),
            second.name,
            crate::foundation::utilities::python_repr_str(&second.effective_house_system_name),
        )));
    }
    let cusp_first = first.cusp_longitudes;
    let cusp_second = second.cusp_longitudes;
    let required = |subject: &CompositeMidpointParent, point: AstrologicalPoint| {
        subject.point_longitude(point).ok_or_else(|| {
            KerykeionError::ApplicationError(format!(
                "missing composite parent point {}",
                point.as_str()
            ))
        })
    };
    let angles_first = (
        required(first, AstrologicalPoint::Ascendant)?,
        required(first, AstrologicalPoint::MediumCoeli)?,
    );
    let angles_second = (
        required(second, AstrologicalPoint::Ascendant)?,
        required(second, AstrologicalPoint::MediumCoeli)?,
    );
    let (frame, house_degrees, coherent) = composite_frame(
        &cusp_first,
        &cusp_second,
        angles_first,
        angles_second,
        request.house_anchor,
    );
    let in_order = cusps_are_a_house_division(&house_degrees);
    if !in_order {
        emit(sink,CompositeDiagnosticLevel::Info,"Composite house cusps do not cover the circle once: the two subjects' houses do not run the same way round the wheel, so this composite has no coherent house division. Its house names are the house whose cusp each point last passed; house_frame records this as 'gapped'.".into())?;
    }
    if !coherent {
        emit(sink,CompositeDiagnosticLevel::Info,"No single frame spans these two subjects' houses, so this composite has none: every position is its own near midpoint except a cusp kept opposite its partner, and the angles follow the cusp ring where the subjects put them on a cusp.".into())?;
    }
    let mut placed = HashMap::new();
    for (point, a, b) in [
        (
            AstrologicalPoint::Ascendant,
            angles_first.0,
            angles_second.0,
        ),
        (
            AstrologicalPoint::MediumCoeli,
            angles_first.1,
            angles_second.1,
        ),
    ] {
        placed.insert(
            point,
            if coherent {
                place_on_composite_frame(a, b, &frame)
            } else {
                circular_mean(a, b)
            },
        );
    }
    placed.insert(
        AstrologicalPoint::Descendant,
        normalize_degree(placed[&AstrologicalPoint::Ascendant] + 180.0),
    );
    placed.insert(
        AstrologicalPoint::ImumCoeli,
        normalize_degree(placed[&AstrologicalPoint::MediumCoeli] + 180.0),
    );
    let mut preferred = HashMap::new();
    for (point, index) in [
        (AstrologicalPoint::Ascendant, 0),
        (AstrologicalPoint::ImumCoeli, 3),
        (AstrologicalPoint::Descendant, 6),
        (AstrologicalPoint::MediumCoeli, 9),
    ] {
        if angle_is_its_cusp(required(first, point)?, &cusp_first, index)
            && angle_is_its_cusp(required(second, point)?, &cusp_second, index)
        {
            preferred.insert(point, HouseName::ORDERED[index]);
        }
    }
    let derived = OPPOSITE_PAIRS_ORDERED
        .iter()
        .filter_map(|(opposite, pair)| {
            (request.active_points.contains(&pair.primary)
                || request.active_points.contains(opposite))
            .then_some((*opposite, pair.primary))
        })
        .collect::<Vec<_>>();
    let mut ordinary = request
        .active_points
        .iter()
        .copied()
        .filter(|point| !derived.iter().any(|(opposite, _)| opposite == point))
        .collect::<Vec<_>>();
    for (_, primary) in &derived {
        if !ordinary.contains(primary) {
            ordinary.push(*primary);
        }
    }
    for axis in [
        AstrologicalPoint::Ascendant,
        AstrologicalPoint::MediumCoeli,
        AstrologicalPoint::Descendant,
        AstrologicalPoint::ImumCoeli,
    ] {
        if !ordinary.contains(&axis) && !derived.iter().any(|(point, _)| *point == axis) {
            ordinary.push(axis);
        }
    }
    let mut points = HashMap::<String, ChartPoint>::new();
    for (point, primary) in ordinary.into_iter().map(|point| (point, None)).chain(
        derived
            .into_iter()
            .map(|(point, primary)| (point, Some(primary))),
    ) {
        let degree = if let Some(primary) = primary {
            normalize_degree(
                points
                    .get(&primary.key())
                    .expect("primary constructed before opposite")
                    .abs_pos
                    + 180.0,
            )
        } else if let Some(degree) = placed.get(&point) {
            *degree
        } else {
            circular_mean(required(first, point)?, required(second, point)?)
        };
        let mut value = point_from_degree(degree, point.as_str(), PointType::AstrologicalPoint)?;
        value.house = if let Some(house) = preferred.get(&point) {
            Some(*house)
        } else {
            let (house, gap) = frame::house_with_gap(degree, &house_degrees);
            if gap {
                emit(
                    sink,
                    CompositeDiagnosticLevel::Warning,
                    format!(
                        "These cusps do not partition the circle, so {degree:.4} falls in a gap between them; reading it as the house whose cusp it last passed. No arrangement of midpoints between these two charts closes it — usually because one of them has a reversed ring and the other a plain one."
                    ),
                )?;
            }
            Some(house)
        };
        points.insert(point.key(), value);
    }
    let house_points = HouseName::ORDERED
        .iter()
        .enumerate()
        .map(|(i, house)| point_from_degree(house_degrees[i], house.as_str(), PointType::House))
        .collect::<Result<Vec<_>>>()?;
    let lunar_phase = if matches!(
        request.configuration.perspective_type,
        Perspective::ApparentGeocentric | Perspective::TrueGeocentric | Perspective::Topocentric
    ) {
        points
            .get("moon")
            .zip(points.get("sun"))
            .map(|(moon, sun)| calculate_moon_phase(moon.abs_pos, sun.abs_pos))
    } else {
        None
    };
    let fallbacks = [first, second]
        .into_iter()
        .filter_map(|subject| subject.main_house_fallback.clone())
        .collect();
    let coincident = coincident_cusp_groups(&house_degrees);
    let subject = crate::foundation::models::Subject {
        name: request.name.to_owned(),
        metadata: crate::foundation::models::BaseMetadata::default(),
        altitude: None,
        zodiac_type: request.configuration.zodiac_type,
        sidereal_mode: request.configuration.sidereal_mode,
        houses_system_identifier: request.configuration.houses_system_identifier,
        houses_system_name: request.configuration.houses_system_name.clone(),
        perspective_type: request.configuration.perspective_type,
        ayanamsa_value: None,
        custom_ayanamsa_t0: request.configuration.custom_ayanamsa_t0,
        custom_ayanamsa_ayan_t0: request.configuration.custom_ayanamsa_ayan_t0,
        nakshatra_ayanamsa: None,
        nakshatra_ayanamsa_value: None,
        is_diurnal: None,
        sun: points.remove("sun"),
        moon: points.remove("moon"),
        mercury: points.remove("mercury"),
        venus: points.remove("venus"),
        mars: points.remove("mars"),
        jupiter: points.remove("jupiter"),
        saturn: points.remove("saturn"),
        uranus: points.remove("uranus"),
        neptune: points.remove("neptune"),
        pluto: points.remove("pluto"),
        ascendant: points.remove("ascendant"),
        descendant: points.remove("descendant"),
        medium_coeli: points.remove("medium_coeli"),
        imum_coeli: points.remove("imum_coeli"),
        chiron: points.remove("chiron"),
        earth: points.remove("earth"),
        pholus: points.remove("pholus"),
        mean_lilith: points.remove("mean_lilith"),
        true_lilith: points.remove("true_lilith"),
        interpolated_lilith: points.remove("interpolated_lilith"),
        mean_priapus: points.remove("mean_priapus"),
        true_priapus: points.remove("true_priapus"),
        interpolated_perigee: points.remove("interpolated_perigee"),
        white_moon: points.remove("white_moon"),
        ceres: points.remove("ceres"),
        pallas: points.remove("pallas"),
        juno: points.remove("juno"),
        vesta: points.remove("vesta"),
        eris: points.remove("eris"),
        sedna: points.remove("sedna"),
        haumea: points.remove("haumea"),
        makemake: points.remove("makemake"),
        ixion: points.remove("ixion"),
        orcus: points.remove("orcus"),
        quaoar: points.remove("quaoar"),
        cupido: points.remove("cupido"),
        hades: points.remove("hades"),
        zeus: points.remove("zeus"),
        kronos: points.remove("kronos"),
        apollon: points.remove("apollon"),
        admetos: points.remove("admetos"),
        vulkanus: points.remove("vulkanus"),
        poseidon: points.remove("poseidon"),
        fixed_stars: vec![],
        active_midpoints: vec![],
        pars_fortunae: points.remove("pars_fortunae"),
        pars_spiritus: points.remove("pars_spiritus"),
        pars_amoris: points.remove("pars_amoris"),
        pars_fidei: points.remove("pars_fidei"),
        vertex: points.remove("vertex"),
        anti_vertex: points.remove("anti_vertex"),
        first_house: house_points[0].clone(),
        second_house: house_points[1].clone(),
        third_house: house_points[2].clone(),
        fourth_house: house_points[3].clone(),
        fifth_house: house_points[4].clone(),
        sixth_house: house_points[5].clone(),
        seventh_house: house_points[6].clone(),
        eighth_house: house_points[7].clone(),
        ninth_house: house_points[8].clone(),
        tenth_house: house_points[9].clone(),
        eleventh_house: house_points[10].clone(),
        twelfth_house: house_points[11].clone(),
        mean_north_lunar_node: points.remove("mean_north_lunar_node"),
        true_north_lunar_node: points.remove("true_north_lunar_node"),
        mean_south_lunar_node: points.remove("mean_south_lunar_node"),
        true_south_lunar_node: points.remove("true_south_lunar_node"),
        houses_names_list: request.configuration.houses_names_list.clone(),
        active_points: request.active_points.to_vec(),
        ephemeris_warnings: vec![],
        polar_house_fallbacks: fallbacks,
        coincident_house_cusps: coincident,
        lunar_phase,
        gauquelin_sector_cusps: None,
        nutation: None,
    };
    Ok(CompositeMidpoint {
        subject,
        house_frame: if coherent {
            CompositeHouseFrame::Anchored
        } else if in_order {
            CompositeHouseFrame::Midpoints
        } else {
            CompositeHouseFrame::Gapped
        },
    })
}

pub(super) fn davison<B: EphemerisBackend + ?Sized>(
    factory: &CompositeSubjectFactory<'_>,
    backend: &B,
    custom: Option<(f64, f64)>,
) -> Result<CompositeSubject> {
    let data = davison_birth_data(
        factory,
        custom,
        &crate::techniques::progressions::NativeProgressionCalendar,
        &mut |record| {
            match record.level {
                CompositeDiagnosticLevel::Info => log::info!("{}", record.message),
                CompositeDiagnosticLevel::Warning => log::warn!("{}", record.message),
            };
            Ok(())
        },
    )?;
    let body = create_subject(backend, &data)?;
    Ok(davison_result(factory, body))
}

pub(super) fn davison_result(
    factory: &CompositeSubjectFactory<'_>,
    body: Subject,
) -> CompositeSubject {
    CompositeSubject {
        subject: body.into_base().into(),
        first_subject: factory.first_subject.clone().into(),
        second_subject: factory.second_subject.clone().into(),
        composite_chart_type: CompositeChartType::Davison,
        house_anchor: None,
        house_frame: None,
    }
}

/// Select the existing natal request for the real time/space midpoint.
pub(super) fn davison_birth_data(
    factory: &CompositeSubjectFactory<'_>,
    custom: Option<(f64, f64)>,
    calendar: &dyn crate::techniques::progressions::ProgressionCalendar,
    sink: &mut dyn FnMut(CompositeDiagnostic) -> Result<()>,
) -> Result<BirthData> {
    davison_request(
        (
            factory.first_subject,
            DavisonLocation {
                julian_day: factory.first_subject.julian_day,
                lat: factory.first_subject.lat,
                lng: factory.first_subject.lng,
                city: &factory.first_subject.city,
                nation: &factory.first_subject.nation,
            },
        ),
        (
            factory.second_subject,
            DavisonLocation {
                julian_day: factory.second_subject.julian_day,
                lat: factory.second_subject.lat,
                lng: factory.second_subject.lng,
                city: &factory.second_subject.city,
                nation: &factory.second_subject.nation,
            },
        ),
        CompositeRequest {
            name: &factory.name,
            house_anchor: factory.house_anchor,
            active_points: &factory.active_points,
            configuration: &factory.configuration,
        },
        custom,
        calendar,
        sink,
    )
}

pub(super) fn davison_request<M>(
    (first, first_location): (&crate::foundation::models::Subject<M>, DavisonLocation<'_>),
    (second, second_location): (&crate::foundation::models::Subject<M>, DavisonLocation<'_>),
    request: CompositeRequest<'_>,
    custom: Option<(f64, f64)>,
    calendar: &dyn crate::techniques::progressions::ProgressionCalendar,
    sink: &mut dyn FnMut(CompositeDiagnostic) -> Result<()>,
) -> Result<BirthData> {
    use crate::foundation::systems::SiderealMode;
    let config = request.configuration;
    if config.sidereal_mode == Some(SiderealMode::User) && custom.is_none() {
        return Err(KerykeionError::ApplicationError("get_davison_composite_subject_model requires both custom_ayanamsa_t0 and custom_ayanamsa_ayan_t0 when sidereal_mode='USER'.".into()));
    }
    let day = (first_location.julian_day + second_location.julian_day) / 2.0;
    let latitude = (first_location.lat + second_location.lat) / 2.0;
    let longitude = circular_mean(first_location.lng + 180.0, second_location.lng + 180.0) - 180.0;
    let fields = davison_components(day, longitude, calendar, sink)?;
    let calculate_nakshatra = first_major(first).is_some_and(|point| point.nakshatra.is_some())
        && first_major(second).is_some_and(|point| point.nakshatra.is_some());
    let mut data = BirthData {
        name: request.name.to_owned(),
        year: Some(fields.0),
        month: Some(fields.1),
        day: Some(fields.2),
        hour: Some(fields.3),
        minute: Some(fields.4),
        seconds: fields.5,
        city: Some(format!(
            "Davison({}-{})",
            first_location.city, second_location.city
        )),
        nation: Some(first_location.nation.to_owned()),
        lng: Some(longitude),
        lat: Some(latitude),
        tz_str: Some("Etc/GMT".into()),
        online: false,
        zodiac_type: config.zodiac_type,
        sidereal_mode: config.sidereal_mode,
        houses_system: config.houses_system_identifier,
        perspective_type: config.perspective_type,
        active_points: Some(request.active_points.to_vec()),
        custom_ayanamsa_t0: custom.map(|v| v.0),
        custom_ayanamsa_ayan_t0: custom.map(|v| v.1),
        calculate_dignities: first_major(first)
            .is_some_and(|point| point.essential_dignity.is_some())
            && first_major(second).is_some_and(|point| point.essential_dignity.is_some()),
        calculate_nakshatra,
        calculate_local_space: first_major(first).is_some_and(|point| point.azimuth.is_some())
            && first_major(second).is_some_and(|point| point.azimuth.is_some()),
        calculate_gauquelin: first.gauquelin_sector_cusps.is_some()
            && second.gauquelin_sector_cusps.is_some(),
        calculate_nutation: first.nutation.is_some() && second.nutation.is_some(),
        ..BirthData::default()
    };
    let mut common_stars = first
        .fixed_stars
        .iter()
        .filter(|point| {
            second
                .fixed_stars
                .iter()
                .any(|other| other.name == point.name)
        })
        .map(|point| point.name.clone())
        .collect::<Vec<_>>();
    common_stars.sort();
    common_stars.dedup();
    if !common_stars.is_empty() {
        data.active_fixed_stars = Some(common_stars);
    }
    if calculate_nakshatra {
        let same_user = first.custom_ayanamsa_t0.is_some()
            && first.custom_ayanamsa_ayan_t0.is_some()
            && first.custom_ayanamsa_t0 == second.custom_ayanamsa_t0
            && first.custom_ayanamsa_ayan_t0 == second.custom_ayanamsa_ayan_t0;
        if first.nakshatra_ayanamsa == second.nakshatra_ayanamsa
            && (first.nakshatra_ayanamsa != Some(SiderealMode::User) || same_user)
        {
            data.nakshatra_ayanamsa = first.nakshatra_ayanamsa;
            if first.nakshatra_ayanamsa == Some(SiderealMode::User) {
                data.custom_ayanamsa_t0 = data.custom_ayanamsa_t0.or(first.custom_ayanamsa_t0);
                data.custom_ayanamsa_ayan_t0 = data
                    .custom_ayanamsa_ayan_t0
                    .or(first.custom_ayanamsa_ayan_t0);
            }
        } else {
            let label = |subject: &crate::foundation::models::Subject<M>| match subject
                .nakshatra_ayanamsa
            {
                Some(SiderealMode::User) => {
                    let number = |value: Option<f64>| {
                        value.map_or_else(|| "None".into(), |value| format!("{value:?}"))
                    };
                    format!(
                        "USER(t0={}, ayan_t0={})",
                        number(subject.custom_ayanamsa_t0),
                        number(subject.custom_ayanamsa_ayan_t0)
                    )
                }
                Some(mode) => crate::foundation::utilities::python_repr_str(&mode.to_string()),
                None => "None".into(),
            };
            emit(
                sink,
                CompositeDiagnosticLevel::Warning,
                format!(
                    "The two subjects placed their nakshatras with different ayanamsas ({} and {}); the Davison chart falls back to the default rather than choosing between them.",
                    label(first),
                    label(second)
                ),
            )?;
        }
    }
    Ok(data)
}

/// The first populated classical/outer planet is the Source enrichment signal.
fn first_major<M>(subject: &crate::foundation::models::Subject<M>) -> Option<&ChartPoint> {
    [
        AstrologicalPoint::Sun,
        AstrologicalPoint::Moon,
        AstrologicalPoint::Mercury,
        AstrologicalPoint::Venus,
        AstrologicalPoint::Mars,
        AstrologicalPoint::Jupiter,
        AstrologicalPoint::Saturn,
        AstrologicalPoint::Uranus,
        AstrologicalPoint::Neptune,
        AstrologicalPoint::Pluto,
    ]
    .into_iter()
    .find_map(|point| subject.point(point))
}

/// The one Davison era-selection owner, shared by factories and native callers.
pub(super) fn davison_components(
    day: f64,
    longitude: f64,
    calendar: &dyn crate::techniques::progressions::ProgressionCalendar,
    sink: &mut dyn FnMut(CompositeDiagnostic) -> Result<()>,
) -> Result<(i32, i32, i32, i32, i32, u8)> {
    let shift = longitude / 15.0 / 24.0;
    let bce = calendar.revjul(day + shift, false)?.0 < 1;
    let mut fields = crate::techniques::predictive::calendar_components_with(
        calendar,
        if bce { day + shift } else { day },
        !bce,
    )?;
    if bce && fields.0 >= 1 {
        fields = (0, 12, 31, 23, 59, 59);
    } else if !bce && fields.0 < 1 {
        sink(CompositeDiagnostic {
            level: CompositeDiagnosticLevel::Warning,
            logger: "root",
            message: format!(
                "Davison midpoint JD {day:.6} falls in the ~2-day gap before 1 CE Jan 1 (proleptic Gregorian) that birth-data components cannot represent; clamping to 0001-01-01T00:00:00Z (error < ~2.5 days)."
            ),
        })?;
        fields = (1, 1, 1, 0, 0, 0);
    }
    let invalid = || {
        KerykeionError::InvalidConfiguration(
            "Davison calendar components exceed native capacity".into(),
        )
    };
    Ok((
        fields.0,
        i32::from(fields.1),
        i32::from(fields.2),
        i32::try_from(fields.3).map_err(|_| invalid())?,
        i32::try_from(fields.4).map_err(|_| invalid())?,
        u8::try_from(fields.5).map_err(|_| invalid())?,
    ))
}
