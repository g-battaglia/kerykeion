//! Final selection, motion-state classification and subject projection.
use super::points::position_request;
use super::workspace::Calculation;
use crate::backend::EphemerisBackend;
use crate::configuration::settings::standard_body_id;
use crate::foundation::angles::{classify_motion_state, coincident_cusp_groups};
use crate::foundation::enums::HouseName;
use crate::foundation::models::Subject;
use crate::foundation::points::AstrologicalPoint;
use crate::foundation::systems::SiderealMode;

// ---------------------------------------------------------------------------
// Finalization
// ---------------------------------------------------------------------------

/// Freeze the reported `active_points`: successes in calculation order plus
/// the requested axial cusps.
///
/// Port of the pin's final `calculated_planets + calculated_axial_cusps`
/// assembly: failed optionals were warned and dropped along the way, so the
/// reported list is exactly what was computed — an explicit filter can never
/// empty into a silent full chart. Points stored but never requested (the
/// always-stored Ascendant/Medium Coeli, an auto-activated prerequisite)
/// populate the subject fields without entering this list unless requested.
pub(super) fn finalize_active_points(calc: &mut Calculation) {
    let mut all = calc.calculated.clone();
    for cusp in [AstrologicalPoint::Ascendant, AstrologicalPoint::MediumCoeli] {
        if calc.active_points.contains(&cusp) && !all.contains(&cusp) {
            all.push(cusp);
        }
    }
    calc.active_points = all;
}

/// Classify motion states for the ten planets (Earth-centered only).
///
/// Port of the source motion-state block: the gate is the geocentric triple
/// (Apparent/True Geocentric, Topocentric — the pin's
/// `_GEOCENTRIC_OOB_PERSPECTIVES`; Barycentric is excluded on both sides,
/// since the tabulated means are geocentric). Every stored point is visited
/// but only mean-table names classify, so houses, axes, nodes and stars
/// read `None` like the pin's `STANDARD_PLANETS.get` miss. The sampler
/// shifts the same request by whole days, like the pin's
/// `_make_speed_sampler`, and is only ever consulted inside the stationary
/// band.
pub(super) fn classify_all_motion_states<B: EphemerisBackend + ?Sized>(
    calc: &mut Calculation,
    backend: &B,
) {
    if !calc.perspective.is_earth_centred() {
        return;
    }
    let frame = position_request(
        calc,
        AstrologicalPoint::Sun,
        standard_body_id(AstrologicalPoint::Sun).expect("Sun has a standard body identity"),
        None,
    );
    // Configuration is constant throughout this stage. Capture it before the
    // mutable point traversal, then change only the body's typed identity.
    // This avoids copying every complete point merely to borrow the workspace.
    for point in calc.points.values_mut() {
        let identity = point.point_name().unwrap_or(AstrologicalPoint::Sun);
        let request = standard_body_id(identity).map(|body| crate::backend::PositionRequest {
            body,
            point: identity,
            ..frame.clone()
        });
        let sampler = |delta: f64| {
            request.as_ref().and_then(|r| {
                let mut shifted = r.clone();
                shifted.julian_day += delta;
                backend.speed_at(&shifted, 0.0)
            })
        };
        let sampler_ref = request
            .as_ref()
            .map(|_| &sampler as &dyn Fn(f64) -> Option<f64>);
        if let Some(state) = classify_motion_state(&point.name, point.speed, sampler_ref) {
            point.motion_state = Some(state);
            super::preparation::record_luminary_update(
                &mut calc.luminary_updates,
                &point.name,
                "motion_state",
                serde_json::json!(point.motion_state),
            );
        }
    }
}

// ---------------------------------------------------------------------------
// Assembly
// ---------------------------------------------------------------------------

/// Assemble the [`Subject`] from the calculation workspace.
///
/// Houses are required (`expect`: the houses call above already failed
/// loudly on error). Point fields populate from the stored map; a requested
/// point that degraded to a warning stays absent. Sidereal charts without a
/// mode cannot reach here (the configuration defaults it). The
/// coincident-cusp groups are recomputed off the stored cusps (the pin
/// files the ring's own list; same values). Out-of-bounds flags are set by
/// the `enrich_out_of_bounds` step and nutation words by `enrich_nutation`.
#[allow(clippy::too_many_lines)]
pub(super) fn assemble_subject(mut calc: Calculation) -> Subject {
    let take = |calc: &mut Calculation, key: &str| calc.points.remove(key);
    let cusp = |calc: &mut Calculation, key: &str| {
        // Assembly consumes the workspace; each house has exactly one output
        // field, so transfer ownership instead of cloning a complete model.
        calc.points.remove(key).expect("houses always stored")
    };

    let houses_names_list = HouseName::ORDERED.to_vec();
    let coincident = coincident_cusp_groups(&calc.cusps)
        .into_iter()
        .map(|group| group.into_iter().collect())
        .collect();

    let persist_user = calc.config.sidereal_mode == Some(SiderealMode::User)
        || calc.config.custom_ayanamsa_t0.is_some();

    Subject {
        name: std::mem::take(&mut calc.name),
        metadata: crate::foundation::models::DatedMetadata {
            city: std::mem::take(&mut calc.city),
            nation: std::mem::take(&mut calc.nation),
            lng: calc.lng,
            lat: calc.lat,
            tz_str: std::mem::take(&mut calc.tz_str),
            iso_formatted_local_datetime: std::mem::take(&mut calc.local_iso),
            iso_formatted_utc_datetime: std::mem::take(&mut calc.utc_iso),
            julian_day: calc.julian_day,
            day_of_week: std::mem::take(&mut calc.day_of_week),
            year: i64::from(calc.year),
            month: i64::from(calc.month),
            day: i64::from(calc.day),
            hour: i64::from(calc.hour),
            minute: i64::from(calc.minute),
        },
        altitude: calc.altitude,
        zodiac_type: calc.zodiac,
        sidereal_mode: calc.config.sidereal_mode,
        houses_system_identifier: calc.houses_system,
        houses_system_name: calc.houses_system.name().to_owned(),
        perspective_type: calc.perspective,
        ayanamsa_value: calc.ayanamsa_value,
        custom_ayanamsa_t0: persist_user
            .then_some(calc.config.custom_ayanamsa_t0)
            .flatten(),
        custom_ayanamsa_ayan_t0: persist_user
            .then_some(calc.config.custom_ayanamsa_ayan_t0)
            .flatten(),
        nakshatra_ayanamsa: calc.nakshatra_ayanamsa,
        nakshatra_ayanamsa_value: calc.nakshatra_ayanamsa_value,
        is_diurnal: Some(calc.is_diurnal),
        sun: take(&mut calc, "sun"),
        moon: take(&mut calc, "moon"),
        mercury: take(&mut calc, "mercury"),
        venus: take(&mut calc, "venus"),
        mars: take(&mut calc, "mars"),
        jupiter: take(&mut calc, "jupiter"),
        saturn: take(&mut calc, "saturn"),
        uranus: take(&mut calc, "uranus"),
        neptune: take(&mut calc, "neptune"),
        pluto: take(&mut calc, "pluto"),
        ascendant: take(&mut calc, "ascendant"),
        descendant: take(&mut calc, "descendant"),
        medium_coeli: take(&mut calc, "medium_coeli"),
        imum_coeli: take(&mut calc, "imum_coeli"),
        chiron: take(&mut calc, "chiron"),
        earth: take(&mut calc, "earth"),
        pholus: take(&mut calc, "pholus"),
        mean_lilith: take(&mut calc, "mean_lilith"),
        true_lilith: take(&mut calc, "true_lilith"),
        interpolated_lilith: take(&mut calc, "interpolated_lilith"),
        mean_priapus: take(&mut calc, "mean_priapus"),
        true_priapus: take(&mut calc, "true_priapus"),
        interpolated_perigee: take(&mut calc, "interpolated_perigee"),
        white_moon: take(&mut calc, "white_moon"),
        ceres: take(&mut calc, "ceres"),
        pallas: take(&mut calc, "pallas"),
        juno: take(&mut calc, "juno"),
        vesta: take(&mut calc, "vesta"),
        eris: take(&mut calc, "eris"),
        sedna: take(&mut calc, "sedna"),
        haumea: take(&mut calc, "haumea"),
        makemake: take(&mut calc, "makemake"),
        ixion: take(&mut calc, "ixion"),
        orcus: take(&mut calc, "orcus"),
        quaoar: take(&mut calc, "quaoar"),
        cupido: take(&mut calc, "cupido"),
        hades: take(&mut calc, "hades"),
        zeus: take(&mut calc, "zeus"),
        kronos: take(&mut calc, "kronos"),
        apollon: take(&mut calc, "apollon"),
        admetos: take(&mut calc, "admetos"),
        vulkanus: take(&mut calc, "vulkanus"),
        poseidon: take(&mut calc, "poseidon"),
        fixed_stars: std::mem::take(&mut calc.fixed_star_results),
        active_midpoints: Vec::new(),
        pars_fortunae: take(&mut calc, "pars_fortunae"),
        pars_spiritus: take(&mut calc, "pars_spiritus"),
        pars_amoris: take(&mut calc, "pars_amoris"),
        pars_fidei: take(&mut calc, "pars_fidei"),
        vertex: take(&mut calc, "vertex"),
        anti_vertex: take(&mut calc, "anti_vertex"),
        first_house: cusp(&mut calc, "first_house"),
        second_house: cusp(&mut calc, "second_house"),
        third_house: cusp(&mut calc, "third_house"),
        fourth_house: cusp(&mut calc, "fourth_house"),
        fifth_house: cusp(&mut calc, "fifth_house"),
        sixth_house: cusp(&mut calc, "sixth_house"),
        seventh_house: cusp(&mut calc, "seventh_house"),
        eighth_house: cusp(&mut calc, "eighth_house"),
        ninth_house: cusp(&mut calc, "ninth_house"),
        tenth_house: cusp(&mut calc, "tenth_house"),
        eleventh_house: cusp(&mut calc, "eleventh_house"),
        twelfth_house: cusp(&mut calc, "twelfth_house"),
        mean_north_lunar_node: take(&mut calc, "mean_north_lunar_node"),
        true_north_lunar_node: take(&mut calc, "true_north_lunar_node"),
        mean_south_lunar_node: take(&mut calc, "mean_south_lunar_node"),
        true_south_lunar_node: take(&mut calc, "true_south_lunar_node"),
        houses_names_list,
        active_points: std::mem::take(&mut calc.active_points),
        ephemeris_warnings: std::mem::take(&mut calc.warnings),
        polar_house_fallbacks: std::mem::take(&mut calc.fallbacks),
        coincident_house_cusps: coincident,
        lunar_phase: calc.lunar_phase.take(),
        gauquelin_sector_cusps: std::mem::take(&mut calc.gauquelin_sector_cusps),
        nutation: calc.nutation.take(),
    }
}
