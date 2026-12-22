//! House ring and speed consistency on the bound `LibEphemeris` image.
use kerykeion_backend_libephemeris::LibEphemerisBackend;
use kerykeion_core::backend::{HouseRequest, HouseRing, HouseService, PolarStrategy};
use kerykeion_core::foundation::enums::ZodiacType;
use kerykeion_core::foundation::systems::{HouseSystem, Perspective};

/// Fixed UT Julian Day (2023-02-25 00:00 UT, inside the sealed LEB
/// coverage; an out-of-coverage refusal fails the suite loudly instead
/// of testing another date silently).
const JD: f64 = 2460000.5;

/// Adjudicated observers: northern mid-latitude plus a southern-hemisphere
/// control (name, longitude/latitude degrees east/north, height metres).
const OBSERVERS: [(&str, f64, f64, f64); 2] =
    [("rome", 12.5, 41.9, 50.0), ("sydney", 151.21, -33.87, 58.0)];

/// Adjudicated systems: the default plus a method-sensitive quadrant
/// system (Koch) and an arithmetic control (Equal from the Ascendant).
const SYSTEMS: [HouseSystem; 3] = [HouseSystem::Placidus, HouseSystem::Koch, HouseSystem::Equal];

fn house_request(system: HouseSystem, lon: f64, lat: f64, height: f64, topo: bool) -> HouseRequest {
    HouseRequest {
        julian_day: JD,
        latitude: lat,
        longitude: lon,
        system,
        zodiac: ZodiacType::Tropical,
        sidereal: None,
        custom_ayanamsa_t0: None,
        custom_ayanamsa_ayan_t0: None,
        perspective: if topo {
            Perspective::Topocentric
        } else {
            Perspective::ApparentGeocentric
        },
        observer: if topo { Some((lon, lat, height)) } else { None },
        context: "backend_divergences".to_owned(),
        polar_strategy: PolarStrategy::SubstituteSystem,
    }
}

/// Shortest signed longitude difference, degrees in (−180, 180].
fn ang_diff(a: f64, b: f64) -> f64 {
    (a - b + 540.0).rem_euclid(360.0) - 180.0
}

/// The fifteen ring longitudes: twelve cusps plus Ascendant, MC, Vertex.
fn ring_angles(ring: &HouseRing) -> Vec<f64> {
    let mut v = ring.cusps.to_vec();
    v.extend([ring.ascendant, ring.medium_coeli, ring.vertex]);
    v
}

/// The fourteen ring speeds: twelve cusp speeds plus ASC/MC speeds.
fn ring_speeds(ring: &HouseRing) -> Vec<f64> {
    let mut v = ring.cusp_speeds.to_vec();
    v.extend([ring.ascendant_speed, ring.medium_coeli_speed]);
    v
}

fn max_abs(values: &[f64]) -> f64 {
    values.iter().map(|v| v.abs()).fold(0.0, f64::max)
}

#[test]
fn leb_topo_ring_carries_no_altitude_correction() {
    // Slice-374 disposition, proved over the bound image: the flag routes
    // and the observer reaches the Sunshine fetch, but the cusp kernels
    // ignore altitude, so the served topo ring is the geocentric ring.
    // Bit-exact identity (guardrails against determinism noise) rules out
    // a dropped-flag mapping defect, which would surface as a nonzero or
    // fallback-carrying ring.
    let leb = LibEphemerisBackend::with_default_leb_file().expect("LEB bind");
    for &(name, lon, lat, height) in &OBSERVERS {
        for system in SYSTEMS {
            let geo = leb
                .houses(&house_request(system, lon, lat, height, false))
                .expect("LEB geo serves");
            let topo = leb
                .houses(&house_request(system, lon, lat, height, true))
                .expect("LEB topo serves");
            assert!(geo.polar_fallback.is_none() && topo.polar_fallback.is_none());
            let angle_max = max_abs(
                &ring_angles(&geo)
                    .iter()
                    .zip(ring_angles(&topo).iter())
                    .map(|(a, b)| ang_diff(*b, *a))
                    .collect::<Vec<_>>(),
            );
            let speed_max = max_abs(
                &ring_speeds(&geo)
                    .iter()
                    .zip(ring_speeds(&topo).iter())
                    .map(|(a, b)| (b - a).abs())
                    .collect::<Vec<_>>(),
            );
            assert!(
                angle_max <= 1e-12,
                "{name} {system:?}: LEB topo-vs-geo ring moves {angle_max:.3e}°"
            );
            assert!(
                speed_max <= 1e-9,
                "{name} {system:?}: LEB topo-vs-geo speeds move {speed_max:.3e}°/d"
            );
        }
    }
}

#[test]
fn leb_cusp_speeds_are_kernel_consistent() {
    let leb = LibEphemerisBackend::with_default_leb_file().expect("LEB bind");
    // Self-consistency of the LEB Koch speeds (Rome): central difference
    // of the kernel's own cusps over ±0.02 d reproduces the reported
    // derivative (truncation-dominated residual, not a scramble).
    let h = 0.02;
    let (lon, lat, height) = (OBSERVERS[0].1, OBSERVERS[0].2, OBSERVERS[0].3);
    let mut lo_req = house_request(HouseSystem::Koch, lon, lat, height, false);
    lo_req.julian_day = JD - h;
    let mut hi_req = house_request(HouseSystem::Koch, lon, lat, height, false);
    hi_req.julian_day = JD + h;
    let lo = leb.houses(&lo_req).expect("LEB Koch lo");
    let hi = leb.houses(&hi_req).expect("LEB Koch hi");
    let mid = leb
        .houses(&house_request(HouseSystem::Koch, lon, lat, height, false))
        .expect("LEB Koch mid");
    for i in [1usize, 2, 4, 5] {
        let fd = ang_diff(hi.cusps[i], lo.cusps[i]) / (2.0 * h);
        let rel = ((fd - mid.cusp_speeds[i]) / mid.cusp_speeds[i]).abs();
        assert!(
            rel <= 1e-2,
            "Koch cusp {}: finite-difference {fd:.3} vs reported {:.3} (rel {rel:.3e})",
            i + 1,
            mid.cusp_speeds[i],
        );
    }
}
