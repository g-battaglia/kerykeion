//! Owned birth arguments at the public factory boundary.

use kerykeion_core::Result;
use kerykeion_core::subjects::subject::{BirthData, BirthPointSelection, preparation};
use pyo3::prelude::*;

/// The public factory wraps invalid civil component types, but not unrelated
/// argument errors. Keep the original conversion exception as the cause and
/// leave omitted components for Core's clock resolution and range validation.
fn civil_component<'py, T: pyo3::conversion::FromPyObjectOwned<'py>>(
    value: &Bound<'py, PyAny>,
) -> PyResult<Option<T>> {
    if value.is_none() {
        return Ok(None);
    }
    let py = value.py();
    value.extract::<T>().map(Some).map_err(|error| {
        let error: PyErr = error.into();
        if !error.is_instance_of::<pyo3::exceptions::PyTypeError>(py) {
            return error;
        }
        let message = format!(
            "{}{}{}",
            preparation::COMPONENT_PREFIX,
            error.value(py),
            preparation::COMPONENT_SUFFIX
        );
        crate::canonical::application_error(py, &message, Some(error))
    })
}

/// Owned factory inputs before Core parses configuration and resolves the clock.
///
/// `FromPyObject` converts fields in declaration order. Keep the public
/// `from_birth_data` order so a later conversion cannot hide an earlier error.
#[derive(Clone, pyo3::FromPyObject)]
#[pyo3(from_item_all)]
pub(crate) struct BirthArguments {
    /// Display name of the subject.
    pub(crate) name: String,
    /// Astronomical year, including year zero.
    #[pyo3(from_py_with = civil_component)]
    pub(crate) year: Option<i32>,
    /// One-based civil month.
    #[pyo3(from_py_with = civil_component)]
    pub(crate) month: Option<i32>,
    /// One-based day of the month.
    #[pyo3(from_py_with = civil_component)]
    pub(crate) day: Option<i32>,
    /// Local hour on a 24-hour clock.
    #[pyo3(from_py_with = civil_component)]
    pub(crate) hour: Option<i32>,
    /// Local minute within the hour.
    #[pyo3(from_py_with = civil_component)]
    pub(crate) minute: Option<i32>,
    /// Place name for display or lookup.
    pub(crate) city: Option<String>,
    /// Country code for the place lookup.
    pub(crate) nation: Option<String>,
    /// Longitude in degrees east of Greenwich.
    pub(crate) lng: Option<f64>,
    /// Latitude in degrees north of the equator.
    pub(crate) lat: Option<f64>,
    /// Time zone used to resolve the local civil label.
    pub(crate) tz_str: Option<String>,
    /// Account for permitted `GeoNames` requests.
    pub(crate) geonames_username: Option<String>,
    /// Whether location resolution may use the network.
    pub(crate) online: bool,
    /// Zodiac name to validate in Core.
    pub(crate) zodiac_type: String,
    /// Sidereal reference mode, if supplied.
    pub(crate) sidereal_mode: Option<String>,
    /// House system code as provided by the caller.
    pub(crate) houses_system_identifier: String,
    /// Observation frame used for point selection and calculation.
    pub(crate) perspective_type: String,
    /// Lifetime of cached location responses in days.
    pub(crate) cache_expire_after_days: u32,
    /// Select the larger (`true`) or smaller (`false`) offset at a transition.
    pub(crate) is_dst: Option<bool>,
    /// Observer altitude above sea level in metres.
    pub(crate) altitude: Option<f64>,
    /// Requested point names; `None` leaves selection to Core.
    pub(crate) active_points: Option<Vec<String>>,
    /// Request the lunar phase from the Sun and Moon positions.
    pub(crate) calculate_lunar_phase: bool,
    /// Reference epoch in Julian days for the `USER` sidereal mode.
    pub(crate) custom_ayanamsa_t0: Option<f64>,
    /// Angular offset in degrees at the reference epoch.
    pub(crate) custom_ayanamsa_ayan_t0: Option<f64>,
    /// Include essential dignities.
    pub(crate) calculate_dignities: bool,
    /// Include nakshatra, pada and dasha lord for each point.
    pub(crate) calculate_nakshatra: bool,
    /// Sidereal rotation for nakshatras on a non-sidereal chart.
    pub(crate) nakshatra_ayanamsa: Option<String>,
    /// Include Gauquelin sectors.
    pub(crate) calculate_gauquelin: bool,
    /// Include nutation in longitude and obliquity.
    pub(crate) calculate_nutation: bool,
    /// Include local azimuth and altitude.
    pub(crate) calculate_local_space: bool,
    /// Fixed stars requested separately from the point list.
    pub(crate) active_fixed_stars: Option<Vec<String>>,
    /// Keyword-only seconds, kept signed until Core checks the range 0–59.
    #[pyo3(from_py_with = civil_component)]
    pub(crate) seconds: Option<i64>,
    /// Suppress the warning about the default `GeoNames` account.
    pub(crate) suppress_geonames_warning: bool,
    /// Explicit local mean time offset from UTC in seconds.
    pub(crate) lmt_offset_seconds: Option<i32>,
}

impl BirthArguments {
    /// Project only the public location fields needed before clock resolution.
    /// Geometry remains raw until the convenience route reaches birth admission.
    pub(crate) fn location_data(&self) -> BirthData {
        BirthData {
            name: self.name.clone(),
            city: self.city.clone(),
            nation: self.nation.clone(),
            lng: self.lng,
            lat: self.lat,
            tz_str: self.tz_str.clone(),
            geonames_username: self.geonames_username.clone(),
            online: self.online,
            cache_expire_after_days: Some(self.cache_expire_after_days),
            suppress_geonames_warning: self.suppress_geonames_warning,
            altitude: self.altitude,
            ..BirthData::default()
        }
    }

    /// Adopt the Core convenience route's already resolved civil/location data.
    /// Caller-selected geometry and enrichment options stay unchanged.
    pub(crate) fn with_civil(mut self, data: BirthData) -> Self {
        self.year = data.year;
        self.month = data.month;
        self.day = data.day;
        self.hour = data.hour;
        self.minute = data.minute;
        self.seconds = Some(i64::from(data.seconds));
        self.city = data.city;
        self.nation = data.nation;
        self.lng = data.lng;
        self.lat = data.lat;
        self.tz_str = data.tz_str;
        self.geonames_username = data.geonames_username;
        self.is_dst = data.is_dst;
        self.lmt_offset_seconds = data.lmt_offset_seconds;
        self.online = data.online;
        self
    }

    /// Transfer each explicit argument into the existing typed request.
    /// No clock, location, backend operation or public model is acquired here.
    pub(crate) fn into_core(self) -> Result<BirthData> {
        self.convert(None)
    }

    /// Run Core point selection before converting the remaining birth inputs.
    pub(crate) fn into_core_with_selection(
        mut self,
        warning: &mut dyn FnMut(&str) -> Result<()>,
    ) -> Result<(BirthData, BirthPointSelection)> {
        let selection = BirthPointSelection::from_names(
            self.active_points.take(),
            &self.perspective_type,
            self.active_fixed_stars.take(),
            kerykeion_core::backend::libephemeris::LibEphemerisBackend::fixed_star_catalog_contains,
            warning,
        )?;
        Ok((self.convert(Some(&selection))?, selection))
    }

    /// Admit seconds before configuration, retaining the calendar-specific cause.
    fn convert(self, selection: Option<&BirthPointSelection>) -> Result<BirthData> {
        let seconds = kerykeion_core::subjects::subject::preparation::source_birth_seconds(
            self.year,
            self.seconds.unwrap_or_default(),
        )?;
        Ok(BirthData {
            name: self.name,
            year: self.year,
            month: self.month,
            day: self.day,
            hour: self.hour,
            minute: self.minute,
            seconds,
            city: self.city,
            nation: self.nation,
            lng: self.lng,
            lat: self.lat,
            tz_str: self.tz_str,
            geonames_username: self.geonames_username,
            online: self.online,
            zodiac_type: kerykeion_core::subjects::subject::birth_zodiac_name(&self.zodiac_type)?,
            sidereal_mode: self
                .sidereal_mode
                .map(|value| {
                    value.parse().map_err(|_| {
                        kerykeion_core::subjects::subject::birth_name_error("SiderealMode", &value)
                    })
                })
                .transpose()?,
            houses_system: kerykeion_core::foundation::systems::HouseSystem::parse(
                &self.houses_system_identifier,
            )
            .map_err(|_| {
                kerykeion_core::subjects::subject::birth_name_error(
                    "HousesSystemIdentifier",
                    &self.houses_system_identifier,
                )
            })?,
            perspective_type: selection
                .map_or_else(
                    || self.perspective_type.parse().ok(),
                    BirthPointSelection::perspective,
                )
                .ok_or_else(|| {
                    kerykeion_core::subjects::subject::birth_name_error(
                        "PerspectiveType",
                        &self.perspective_type,
                    )
                })?,
            cache_expire_after_days: Some(self.cache_expire_after_days),
            is_dst: self.is_dst,
            altitude: self.altitude,
            active_points: self
                .active_points
                .map(kerykeion_core::subjects::subject::birth_active_points)
                .transpose()?,
            calculate_lunar_phase: self.calculate_lunar_phase,
            custom_ayanamsa_t0: self.custom_ayanamsa_t0,
            custom_ayanamsa_ayan_t0: self.custom_ayanamsa_ayan_t0,
            calculate_dignities: self.calculate_dignities,
            calculate_nakshatra: self.calculate_nakshatra,
            nakshatra_ayanamsa: self
                .nakshatra_ayanamsa
                .map(|value| {
                    value.parse().map_err(|_| {
                        kerykeion_core::subjects::subject::birth_name_error(
                            "NakshatraAyanamsa",
                            &value,
                        )
                    })
                })
                .transpose()?,
            calculate_gauquelin: self.calculate_gauquelin,
            calculate_nutation: self.calculate_nutation,
            calculate_local_space: self.calculate_local_space,
            active_fixed_stars: self.active_fixed_stars,
            suppress_geonames_warning: self.suppress_geonames_warning,
            lmt_offset_seconds: self.lmt_offset_seconds,
        })
    }
}
