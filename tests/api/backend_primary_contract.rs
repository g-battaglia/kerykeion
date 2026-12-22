// Compile and execute the same primary contract against both concrete SDKs.
// Signature checks cover the agreed 65 session and 25 pure operations. Runtime
// checks exercise data-free clocks/geometry, optional channels and owned settings;
// engine-specific suites separately compare astronomical results to native SDKs.
use super::primary_api::*;

#[test]
#[allow(
    clippy::type_complexity,
    reason = "The test checks the exact public function types from the closed SDK contract."
)]
fn every_primary_operation_has_the_declared_signature() {
    let _: fn(&Session, f64, i32, i32) -> Result<Position, Error> = Session::calc;
    let _: fn(&Session, f64, i32, i32) -> Result<Position, Error> = Session::calc_ut;
    let _: fn(&Session, f64, i32, i32) -> Result<Phenomena, Error> = Session::pheno;
    let _: fn(&Session, f64, i32, i32) -> Result<Phenomena, Error> = Session::pheno_ut;
    let _: fn(&Session, f64, i32, i32, i32) -> Result<NodesApsides, Error> = Session::nod_aps;
    let _: fn(&Session, f64, i32, i32, i32) -> Result<NodesApsides, Error> = Session::nod_aps_ut;
    let _: fn(&Session, f64, i32, i32) -> Result<OrbitalElements, Error> =
        Session::get_orbital_elements;
    let _: fn(&Session, f64, i32, i32) -> Result<DistanceExtremes, Error> =
        Session::orbit_max_min_true_distance;
    let _: fn(&Session, f64, i32, i32, i32) -> Result<Position, Error> = Session::calc_pctr;
    let _: fn(&Session, i32) -> Result<Text, Error> = Session::get_planet_name;
    let _: fn(&Session, &str, f64, i32) -> Result<StarPosition, Error> = Session::fixstar;
    let _: fn(&Session, &str, f64, i32) -> Result<StarPosition, Error> = Session::fixstar_ut;
    let _: fn(&Session, &str, f64, i32) -> Result<StarPosition, Error> = Session::fixstar2;
    let _: fn(&Session, &str, f64, i32) -> Result<StarPosition, Error> = Session::fixstar2_ut;
    let _: fn(&Session, &str) -> Result<StarMagnitude, Error> = Session::fixstar_mag;
    let _: fn(&Session, &str) -> Result<StarMagnitude, Error> = Session::fixstar2_mag;
    let _: fn(&Session, f64, f64, f64, u8) -> Result<Houses, Error> = Session::houses;
    let _: fn(&Session, f64, i32, f64, f64, u8) -> Result<Houses, Error> = Session::houses_ex;
    let _: fn(&Session, f64, i32, f64, f64, u8) -> Result<HousesWithSpeeds, Error> =
        Session::houses_ex2;
    let _: fn(&Session, f64, i32, f64, f64) -> Result<GauquelinSectors, Error> =
        Session::houses_gauquelin;
    let _: fn(&Session, f64, f64, f64, u8) -> Result<ArmcHouses, Error> = Session::houses_armc;
    let _: fn(&Session, f64, f64, f64, u8, f64) -> Result<ArmcHousesWithSpeeds, Error> =
        Session::houses_armc_ex2;
    let _: fn(&Session, f64, f64, f64, u8, f64, f64) -> Result<HousePosition, Error> =
        Session::house_pos;
    let _: fn(
        &Session,
        f64,
        &Target,
        i32,
        [f64; 3],
        f64,
        f64,
        i32,
    ) -> Result<GauquelinSector, Error> = Session::gauquelin_sector;
    let _: fn(&Session, f64) -> Result<Angle, Error> = Session::get_ayanamsa;
    let _: fn(&Session, f64) -> Result<Angle, Error> = Session::get_ayanamsa_ut;
    let _: fn(&Session, f64, i32) -> Result<Ayanamsha, Error> = Session::get_ayanamsa_ex;
    let _: fn(&Session, f64, i32) -> Result<Ayanamsha, Error> = Session::get_ayanamsa_ex_ut;
    let _: fn(&Session, i32, i32, i32, i32, i32, f64, Calendar) -> Result<JulDays, Error> =
        Session::utc_to_jd;
    let _: fn(&Session, f64, Calendar) -> Result<UtcDateTime, Error> = Session::jdet_to_utc;
    let _: fn(&Session, f64, Calendar) -> Result<UtcDateTime, Error> = Session::jdut1_to_utc;
    let _: fn(&Session, f64) -> Result<DeltaT, Error> = Session::deltat;
    let _: fn(&Session, f64, i32) -> Result<DeltaT, Error> = Session::deltat_ex;
    let _: fn(&Session, f64) -> Result<EquationOfTime, Error> = Session::time_equ;
    let _: fn(&Session, f64, f64) -> Result<LocalTime, Error> = Session::lat_to_lmt;
    let _: fn(&Session, f64, f64) -> Result<LocalTime, Error> = Session::lmt_to_lat;
    let _: fn(&Session, f64) -> Result<SiderealTime, Error> = Session::sidtime;
    let _: fn(&Session, f64, f64, f64) -> Result<SiderealTime, Error> = Session::sidtime0;
    let _: fn(&Session, f64, f64, i32) -> Result<LongitudeCrossing, Error> = Session::solcross;
    let _: fn(&Session, f64, f64, i32) -> Result<LongitudeCrossing, Error> = Session::solcross_ut;
    let _: fn(&Session, f64, f64, i32) -> Result<LongitudeCrossing, Error> = Session::mooncross;
    let _: fn(&Session, f64, f64, i32) -> Result<LongitudeCrossing, Error> = Session::mooncross_ut;
    let _: fn(&Session, f64, i32) -> Result<NodeCrossing, Error> = Session::mooncross_node;
    let _: fn(&Session, f64, i32) -> Result<NodeCrossing, Error> = Session::mooncross_node_ut;
    let _: fn(&Session, i32, f64, f64, i32, i32) -> Result<LongitudeCrossing, Error> =
        Session::helio_cross;
    let _: fn(&Session, i32, f64, f64, i32, i32) -> Result<LongitudeCrossing, Error> =
        Session::helio_cross_ut;
    let _: fn(&Session, f64, &Target, i32, [f64; 3], f64, f64, i32) -> Result<RiseTransit, Error> =
        Session::rise_trans;
    let _: fn(
        &Session,
        f64,
        &Target,
        i32,
        [f64; 3],
        f64,
        f64,
        f64,
        i32,
    ) -> Result<RiseTransit, Error> = Session::rise_trans_true_hor;
    let _: fn(&Session, f64, i32, [f64; 3], f64, f64, f64, f64) -> Result<Horizontal, Error> =
        Session::azalt;
    let _: fn(&Session, f64, i32, [f64; 3], f64, f64) -> Result<Celestial, Error> =
        Session::azalt_rev;
    let _: fn(&Session, f64, f64, f64, i32) -> Result<Angle, Error> = Session::refrac;
    let _: fn(&Session, f64, f64, f64, f64, f64, i32) -> Result<Refraction, Error> =
        Session::refrac_extended;
    let _: fn(&Session, f64, i32, i32, bool) -> Result<GlobalSolarEclipse, Error> =
        Session::sol_eclipse_when_glob;
    let _: fn(&Session, f64, i32, i32, bool) -> Result<GlobalLunarEclipse, Error> =
        Session::lun_eclipse_when;
    let _: fn(&Session, f64, i32) -> Result<SolarEclipseGeometry, Error> =
        Session::sol_eclipse_where;
    let _: fn(&Session, f64, [f64; 3], i32) -> Result<SolarEclipseCircumstances, Error> =
        Session::sol_eclipse_how;
    let _: fn(&Session, f64, [f64; 3], i32) -> Result<LunarEclipseCircumstances, Error> =
        Session::lun_eclipse_how;
    let _: fn(&Session, f64, [f64; 3], i32, bool) -> Result<LocalSolarEclipse, Error> =
        Session::sol_eclipse_when_loc;
    let _: fn(&Session, f64, [f64; 3], i32, bool) -> Result<LocalLunarEclipse, Error> =
        Session::lun_eclipse_when_loc;
    let _: fn(&Session, f64, &Target, i32) -> Result<OccultationGeometry, Error> =
        Session::lun_occult_where;
    let _: fn(&Session, f64, &Target, i32, i32, i32) -> Result<GlobalOccultation, Error> =
        Session::lun_occult_when_glob;
    let _: fn(&Session, f64, &Target, [f64; 3], i32, i32) -> Result<LocalOccultation, Error> =
        Session::lun_occult_when_loc;
    let _: fn(
        &Session,
        f64,
        [f64; 3],
        [f64; 4],
        [f64; 6],
        &str,
        i32,
        i32,
    ) -> Result<HeliacalEvent, Error> = Session::heliacal_ut;
    let _: fn(
        &Session,
        f64,
        [f64; 3],
        [f64; 4],
        [f64; 6],
        &str,
        i32,
        i32,
    ) -> Result<HeliacalPhenomena, Error> = Session::heliacal_pheno_ut;
    let _: fn(&Session, f64, [f64; 3], [f64; 4], [f64; 6], &str, i32) -> Result<Visibility, Error> =
        Session::vis_limit_mag;
    let _: fn(i32, i32, i32, f64, Calendar) -> Result<JulianDay, Error> = julday;
    let _: fn(f64, Calendar) -> Result<CalendarDate, Error> = revjul;
    let _: fn(i32, i32, i32, f64, Calendar) -> Result<DateConversion, Error> = date_conversion;
    let _: fn(f64) -> Result<Weekday, Error> = day_of_week;
    let _: fn(i32, i32, i32, i32, i32, f64, f64) -> Result<UtcDateTime, Error> = utc_time_zone;
    let _: fn(f64) -> Result<Angle, Error> = degnorm;
    let _: fn(f64) -> Result<Angle, Error> = radnorm;
    let _: fn(f64, f64) -> Result<Angle, Error> = difdegn;
    let _: fn(f64, f64) -> Result<Angle, Error> = difdeg2n;
    let _: fn(f64, f64) -> Result<Angle, Error> = difrad2n;
    let _: fn(f64, f64) -> Result<Angle, Error> = deg_midp;
    let _: fn(f64, f64) -> Result<Angle, Error> = rad_midp;
    let _: fn(f64) -> Result<Integer, Error> = d2l;
    let _: fn(i64) -> Result<Integer, Error> = csnorm;
    let _: fn(i64) -> Result<Integer, Error> = csroundsec;
    let _: fn(i64, i64) -> Result<Integer, Error> = difcsn;
    let _: fn(i64, i64) -> Result<Integer, Error> = difcs2n;
    let _: fn(i64) -> Result<Text, Error> = cs2degstr;
    let _: fn(i64, &str, &str) -> Result<Text, Error> = cs2lonlatstr;
    let _: fn(i64, &str, bool) -> Result<Text, Error> = cs2timestr;
    let _: fn(f64, i32) -> Result<SplitDeg, Error> = split_deg;
    let _: fn(f64, f64, f64, f64) -> Result<Spherical, Error> = cotrans;
    let _: fn(f64, f64, f64, f64, f64, f64, f64) -> Result<SphericalState, Error> = cotrans_sp;
    let _: fn(u8) -> Result<Text, Error> = house_name;
    let _: fn(i32) -> Result<Text, Error> = get_ayanamsa_name;
}

#[test]
fn primary_calendar_keeps_tt_ut1_and_civil_fields_distinct() {
    let session = SessionBuilder::new().build().unwrap();
    let civil = (2000, 1, 1, 12, 0, 0.0);
    let days = session
        .utc_to_jd(
            civil.0,
            civil.1,
            civil.2,
            civil.3,
            civil.4,
            civil.5,
            Calendar::Gregorian,
        )
        .unwrap();
    assert!(days.tt.is_finite() && days.ut1.is_finite() && days.tt > days.ut1);
    for fields in [
        session.jdet_to_utc(days.tt, Calendar::Gregorian).unwrap(),
        session.jdut1_to_utc(days.ut1, Calendar::Gregorian).unwrap(),
    ] {
        assert_eq!(
            (
                fields.year,
                fields.month,
                fields.day,
                fields.hour,
                fields.minute
            ),
            (civil.0, civil.1, civil.2, civil.3, civil.4)
        );
        // Existing binary64 civil reconstruction resolution, not an ephemeris tolerance.
        assert!((fields.second - civil.5).abs() < 0.001);
    }
}

#[test]
fn primary_house_arrays_and_owner_settings_survive_an_interleaved_session() {
    let first = SessionBuilder::new().build().unwrap();
    let mut builder = SessionBuilder::new();
    builder
        .sid_mode(SIDM_LAHIRI, 0.0, 0.0)
        .topo(12.5, 41.9, 100.0);
    let other = builder.build().unwrap();
    let before = first.houses_ex2(2451545.0, 0, 41.9, 12.5, b'P').unwrap();
    let rotated = other
        .houses_ex2(2451545.0, FLG_SIDEREAL, 41.9, 12.5, b'P')
        .unwrap();
    let after = first.houses_ex2(2451545.0, 0, 41.9, 12.5, b'P').unwrap();
    assert_eq!(before, after);
    assert_ne!(before.cusps[1].to_bits(), rotated.cusps[1].to_bits());
    assert_eq!(before.cusps.len(), 12);
    assert_eq!(before.angles.len(), 8);
    assert_eq!(before.cusp_speeds.len(), 12);
    assert_eq!(before.angle_speeds.len(), 8);
    assert!(
        before
            .cusps
            .iter()
            .chain(before.angles.iter())
            .chain(before.cusp_speeds.iter())
            .chain(before.angle_speeds.iter())
            .all(|value| value.is_finite())
    );
}

#[test]
fn primary_invalid_date_retains_a_real_native_error_cause() {
    let session = SessionBuilder::new().build().unwrap();
    let error = session.calc_ut(f64::NAN, SUN, FLG_SWIEPH).unwrap_err();
    assert!(std::error::Error::source(&error).is_some());
    assert!(!error.to_string().is_empty());
}
