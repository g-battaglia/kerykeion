//! Explicit native LEB context reused by the serialized Python boundary.

#[cfg(doc)]
use super::errors::NativeCalculationError;
use super::errors::{EffectRecord, effect_record, effect_records, native_error};
use super::request::PreparedRequest;
use kerykeion_core::backend::diagnostics::CoverageService;
use kerykeion_core::backend::events::gauquelin::Request as GauquelinRequest;
use kerykeion_core::backend::libephemeris::{
    LebDiscoveryEnv, LebDiscoveryOptions, LebSourceSelection, LebValidationPolicy,
    LibEphemerisBackend,
};
use kerykeion_core::backend::session::{
    HeliacalObservingConditions, RawHeliacalObservation, RawOccultationQuery, RawRiseTransitQuery,
};
use kerykeion_core::backend::{
    DataIdentityService, EphemerisBackend, HeliacalAtmosphere, HeliacalObserver, HouseService,
    NodesService, PhenomenaService, PositionRequest, PositionService, StarService,
};
use kerykeion_core::configuration::settings::{
    BodyId, DEFAULT_SIDEREAL_MODE, STANDARD_PLANETS_ORDERED,
};
use kerykeion_core::foundation::enums::ZodiacType;
use kerykeion_core::foundation::error::KerykeionError;
use kerykeion_core::foundation::points::AstrologicalPoint;
use kerykeion_core::foundation::systems::{HouseSystem, Perspective, SiderealMode};

mod angles;
mod ephemeris_requests;
mod events;
mod projection;
mod time;

pub(crate) use ephemeris_requests::{
    SessionHouseRequest, SessionPositionRequest, SessionStarRequest,
};

pub(super) use angles::{
    ayanamsa_mode_params, azalt_sequences, c_int, degree_midpoint, gauquelin_sequence,
    lunar_how_sequence, lunar_local_sequence, normalize_degrees, normalize_radians,
    occult_local_sequence, positive_degree_difference, radian_midpoint, rise_sequence,
    rotate_coordinates_full, rotate_coordinates_with_rates_full, signed_degree_difference,
    signed_radian_difference, solar_how_sequence, solar_local_sequence, split_degrees,
};
use events::heliacal_event_kind;
pub(super) use events::{
    SessionCrossingArguments, SessionFrameArguments, heliacal_dict, heliocentric_crossing_jd,
    lunar_crossing_jd, lunar_eclipse_dict, lunar_eclipse_local_dict,
    lunar_eclipse_magnitudes_tuple, lunar_eclipse_saros_opt, lunar_node_crossing_dict,
    meridian_transit_value, occultation_global_dict, occultation_local_dict, rise_set_dict,
    solar_crossing_jd, solar_eclipse_dict, solar_eclipse_duration_opt, solar_eclipse_gamma_opt,
    solar_eclipse_local_dict, solar_eclipse_saros_opt,
};
/// Six native position/rate words; units follow the caller's raw flags.
pub(super) type NativePositionWords = (f64, f64, f64, f64, f64, f64);

/// Ten native UT-day event words, including absence and continuation sentinels.
pub(super) type NativeEventTimes = (f64, f64, f64, f64, f64, f64, f64, f64, f64, f64);
pub(super) use projection::{
    NativeEventTuple, NativeLocalEventTuple, NativeNodesTuple, NativeOccultWhereTuple,
    NativePositionTuple, NativeStarTuple, gauquelin_body, native_event_tuple,
    native_local_event_tuple, native_nodes_tuple, native_occult_where_tuple,
    native_phenomena_tuple, native_star_tuple, source_label,
};
pub(crate) use projection::{
    house_ring_model, identity_model, native_position_tuple, star_position_dict,
};
pub(crate) use time::facade_clock;
pub(super) use time::{
    custom_sidereal_time_hours, delta_t_days, sidereal_time_hours, true_obliquity_degrees,
};
mod house_facade;
pub(crate) use house_facade::{
    HouseArrayRequest, facade_house_arrays, facade_house_ring, facade_polar_house_arrays,
};

mod horizon_facade;
mod horizon_requests;

pub(crate) use horizon_facade::{
    facade_azalt, facade_gauquelin, facade_rise_trans, with_horizon_backend,
};
pub(crate) use horizon_requests::{
    SessionGauquelinRequest, SessionHeliacalRequest, SessionRawHeliacalRequest, SessionRiseRequest,
    SessionVisibilityRequest,
};

mod raw_eclipses;
pub(crate) use raw_eclipses::facade_raw_eclipse;

mod raw_occult;
pub(crate) use raw_occult::facade_raw_occultation;

mod raw_heliacal;
pub(crate) use raw_heliacal::{facade_next_heliacal, facade_raw_heliacal};

mod star_visibility_facade;
pub(crate) use star_visibility_facade::{
    facade_star_batch_execute, facade_star_batch_plan, facade_star_position,
};

mod optional_facade;
pub(crate) use optional_facade::{
    facade_optional_duration, facade_optional_maximum, with_event_backend,
};

mod positions_facade;
pub(crate) use positions_facade::{facade_position_pctr_tt, facade_position_tt, position_error};

mod ayanamsa_facade;
pub(crate) use ayanamsa_facade::{facade_ayanamsa_extended, facade_ayanamsa_mean};

mod visibility_limit;
pub(crate) use visibility_limit::facade_visibility_limit;

mod lifecycle_facade;
pub(crate) use lifecycle_facade::{
    close as facade_selection_close, create as facade_selection_create,
    reopen as facade_selection_reopen,
};

mod trace_facade;
pub(crate) use trace_facade::{facade_trace_reset, facade_trace_snapshot, facade_trace_start};

mod metadata_facade;
pub(crate) use metadata_facade::{
    facade_metadata_coverage, facade_metadata_identity, facade_metadata_inventory,
    facade_metadata_mode, facade_metadata_precision, facade_metadata_release_cache,
};

mod crossings;
pub(crate) use crossings::{
    facade_configured_crossing, facade_helio_crossing, facade_longitude_crossing,
    facade_lunar_node_crossing, facade_node_crossing,
};

mod orbits;
pub(crate) use orbits::{
    NativeNodesRequest, NativePhenomenaRequest, NativePlanetcentricRequest, facade_nodes,
    facade_orbital_nodes, facade_pheno, facade_phenomena,
};

#[cfg(test)]
mod memory_tests;
mod subject_backend;
pub(crate) use subject_backend::{
    preparation_scope as subject_preparation_scope, trace_scope as subject_trace_scope,
};

/// Borrow typed services from an actual captured LEB owner without facade calls.
/// Each service returns owned data before the next extension callback can run.
pub(crate) fn with_subject_backend<T>(
    owner: &Bound<'_, PyAny>,
    call: impl FnOnce(&dyn kerykeion_core::backend::EphemerisBackend) -> T,
) -> Option<T> {
    owner
        .cast::<LebSession>()
        .ok()
        .map(|owner| call(&subject_backend::SubjectBackend::new(owner)))
}
/// Borrow the captured native LEB backend for one typed configured operation.
/// The exclusive owner borrow ends before Python result or error projection.
/// A different owner returns `None`; native borrow failures remain explicit.
pub(crate) fn with_captured_backend<T>(
    owner: &Bound<'_, PyAny>,
    call: impl FnOnce(&mut LibEphemerisBackend) -> T,
) -> Option<PyResult<T>> {
    let owner = owner.cast::<LebSession>().ok()?;
    Some(
        owner
            .try_borrow_mut()
            .map(|mut owner| call(&mut owner.backend))
            .map_err(PyErr::from),
    )
}

/// Apply the native JPL-directory setting to the same captured LEB owner.
/// This changes no selected engine and leaves file acquisition to the native
/// Runtime. Errors propagate after releasing the owner borrow; no Python call,
/// path search, numerical operation or different-engine retry is introduced.
pub(crate) fn facade_path(
    owner: &Bound<'_, PyAny>,
    path: Option<&std::path::Path>,
) -> PyResult<()> {
    let result = with_captured_backend(owner, |backend| {
        backend.set_ephe_path(path.map(std::path::Path::to_path_buf))
    })
    .ok_or_else(|| {
        pyo3::exceptions::PyTypeError::new_err("the owner is not native LibEphemeris")
    })?;
    result?.map_err(|error| native_error(error, &[]))
}

/// Retain a public JPL filename on the same captured native Runtime.
/// The SDK owns path resolution and acquisition; this unitless configuration
/// boundary neither opens a file nor selects another engine. Native errors
/// are projected only after releasing the owner borrow.
pub(crate) fn facade_ephemeris_file(owner: &Bound<'_, PyAny>, filename: &str) -> PyResult<()> {
    let result = with_captured_backend(owner, |backend| backend.set_ephemeris_file(filename))
        .ok_or_else(|| {
            pyo3::exceptions::PyTypeError::new_err("the owner is not native LibEphemeris")
        })?;
    result?.map_err(|error| native_error(error, &[]))
}

/// Construct only the selected native LibEphemeris context.
/// An absent file leaves resource resolution to the SDK Runtime; an explicit
/// file stays explicit. The captured mode and cache budget are retained without
/// a Python calculation, synthesized default image or different-engine retry.
pub(crate) fn facade_owner<'py>(
    py: Python<'py>,
    path: Option<PathBuf>,
    cache: Option<usize>,
    mode: Option<&str>,
) -> PyResult<Bound<'py, PyAny>> {
    // Only the consumer's explicit import file uses its single-image contract.
    // SDK LIBEPHEMERIS_LEB remains inside Runtime so its companion groups and
    // configuration precedence are retained.
    let path = path.filter(|path| !path.as_os_str().is_empty());
    let explicit_file = path
        .as_deref()
        .map(|path| {
            path.to_str().ok_or_else(|| {
                pyo3::exceptions::PyValueError::new_err("selected LEB file path must be Unicode")
            })
        })
        .transpose()?;
    let home = LebDiscoveryEnv::from_process().home.unwrap_or_default();
    let backend = LibEphemerisBackend::with_default_leb_file_in(explicit_file, mode, home)
        .map_err(|error| native_error(error, &[]))?;
    bind_facade_owner(py, backend, cache)
}

pub(crate) fn facade_captured_owner<'py>(
    py: Python<'py>,
    configuration: &kerykeion_core::backend::libephemeris::CapturedNativeConfiguration,
    cache: Option<usize>,
) -> PyResult<Bound<'py, PyAny>> {
    let backend = configuration
        .open()
        .map_err(|error| native_error(error, &[]))?;
    bind_facade_owner(py, backend, cache)
}

fn bind_facade_owner(
    py: Python<'_>,
    mut backend: LibEphemerisBackend,
    cache: Option<usize>,
) -> PyResult<Bound<'_, PyAny>> {
    if let Some(bytes) = cache {
        backend
            .set_decoded_cache_budget(bytes)
            .map_err(|error| native_error(error, &[]))?;
    }
    let owner = LebSession { backend };
    Py::new(py, owner).map(|owner| owner.into_bound(py).into_any())
}

/// One typed raw UT read through the same LEB owner. Native configuration is
/// scoped and restored before public error mapping; no Python callback runs.
pub(crate) fn facade_calc_ut(
    owner: &Bound<'_, PyAny>,
    day: f64,
    body: i32,
    configuration: &kerykeion_core::backend::session::configuration::PositionConfiguration,
) -> PyResult<NativePositionTuple> {
    let py = owner.py();
    let owner = owner.cast::<LebSession>()?;
    let result = {
        let mut session = owner.try_borrow_mut()?;
        session
            .backend
            .facade_calc_ut_observed(day, body, configuration)
    };
    result
        .map(native_position_tuple)
        .map_err(|error| positions_facade::position_error(py, error))
}

/// Read the selected owner's full raw house arrays without a chart fallback.
/// The native borrow ends before creating public tuples or exceptions.
pub(crate) fn facade_houses<'py>(
    owner: &Bound<'py, PyAny>,
    day: f64,
    latitude: f64,
    longitude: f64,
    system: u8,
    flags: i32,
    configuration: &kerykeion_core::backend::session::configuration::PositionConfiguration,
) -> PyResult<Bound<'py, PyTuple>> {
    let owner = owner.cast::<LebSession>()?;
    let result = {
        let mut owner = owner.try_borrow_mut()?;
        owner
            .backend
            .facade_houses_ex2(day, latitude, longitude, system, flags, configuration)
    };
    let result = result.map_err(|error| native_error(error, &[]))?;
    PyTuple::new(
        owner.py(),
        [
            PyTuple::new(owner.py(), result.0)?,
            PyTuple::new(owner.py(), result.1)?,
            PyTuple::new(owner.py(), result.2)?,
            PyTuple::new(owner.py(), result.3)?,
        ],
    )
}

use pyo3::prelude::*;
use pyo3::types::{PyDict, PyTuple};

/// Read the native raw Saros series integer without an image or owner.
///
/// UT Julian Day and an already selected lower-case solar/lunar kind enter
/// the native mean-cycle catalog once. Preserve its positive series or negative
/// no-match sentinel without rounding/filtering; unknown internal kinds retain
/// the native sentinel. Native non-finite/arithmetic errors propagate. This
/// transport supplies no catalog, astronomical position, lifecycle or science
/// guarantee; the public caller preserves source scalar/error admission first.
#[pyfunction]
#[pyo3(signature = (*, julian_day, eclipse_type))]
pub(crate) fn saros_number(julian_day: f64, eclipse_type: &str) -> PyResult<i64> {
    kerykeion_core::backend::libephemeris::saros_series_number(julian_day, eclipse_type)
        .map_err(|error| native_error(error, &[]))
}

/// Read a static native heliacal planet/star id through the source name grammar.
///
/// Numeric strings remain names; Sun/unknown names return None. Native catalog
/// resolver errors propagate before any position/clock/session acquisition.
/// This metadata transport invents no identity or astronomical support.
#[pyfunction]
#[pyo3(signature = (*, name))]
pub(crate) fn heliacal_object_number(name: &str) -> PyResult<Option<i32>> {
    kerykeion_core::backend::libephemeris::heliacal_object_number(name)
        .map_err(|error| native_error(error, &[]))
}

use pythonize::pythonize;
use std::path::PathBuf;

/// Execute one checked request with optional explicit caller services.
///
/// The Core pipeline owns geometry, astronomy, enrichment and assembly. The
/// observer receives typed effects; magnitude and star readers return typed
/// samples. Original Python callback errors propagate unchanged after the Core
/// call, without retaining a native owner borrow across a callback.
pub(super) fn calculate_request<'py, B: EphemerisBackend + ?Sized>(
    py: Python<'py>,
    backend: &B,
    request: &PreparedRequest,
    observer: Option<&Bound<'py, PyAny>>,
    magnitude_reader: Option<&Bound<'py, PyAny>>,
    star_reader: Option<&Bound<'py, PyAny>>,
) -> PyResult<(Bound<'py, PyAny>, Vec<EffectRecord>)> {
    let errors = std::cell::RefCell::new(None::<PyErr>);
    let retain = |error: PyErr| {
        *errors.borrow_mut() = Some(error);
        kerykeion_core::KerykeionError::InternalError(
            "Python subject callback aborted execution".into(),
        )
    };
    let mut read_star = |name: &str, query: &str, request: &PositionRequest| {
        let reader = star_reader.expect("star reader is installed only when supplied");
        reader
            .call1((name, query, request.julian_day))
            .and_then(|value| {
                if value.is_none() {
                    Ok(None)
                } else {
                    pythonize::depythonize::<kerykeion_core::subjects::subject::SubjectStarSample>(
                        &value,
                    )
                    .map(Some)
                    .map_err(Into::into)
                }
            })
            .map_err(&retain)
    };
    let outcome = request.subject.calculate_with_star_readers(
        backend,
        |effect| {
            if let Some(observer) = observer {
                observer.call1((effect_record(effect),)).map_err(&retain)?;
            }
            Ok(())
        },
        |query, native| {
            let Some(reader) = magnitude_reader else {
                return Ok(native);
            };
            reader
                .call1((query,))
                .and_then(|value| value.extract::<Option<f64>>())
                .map_err(&retain)
        },
        star_reader.map(|_| {
            &mut read_star as &mut kerykeion_core::subjects::subject::SubjectStarReader<'_>
        }),
    );
    if let Some(error) = errors.into_inner() {
        return Err(error);
    }
    let subject = outcome
        .result
        .map_err(|error| native_error(error, &outcome.effects))?;
    Ok((pythonize(py, &subject)?, effect_records(&outcome.effects)))
}

/// Convert actual/requested identities explicitly; no backend labels are invented.
pub(super) fn identity_fields<'py, B: DataIdentityService + ?Sized>(
    py: Python<'py>,
    backend: &B,
) -> PyResult<Bound<'py, PyDict>> {
    identity_model(py, backend.data_identity())
}

/// Shared per-call house-ring binding for both native sessions.
///
/// Purpose: resolve one explicit neutral house request through
/// [`HouseService`], including the engine's polar fallback, and project the
/// ring to plain Python values. This is the first per-call `ephe` operation:
/// direct callers no longer need a full subject to read cusps and angles.
///
/// Method and order: parse every vocabulary first (house system, zodiac,
/// perspective, sidereal mode), apply the source defaults (sidereal charts
/// without a mode use `FAGAN_BRADLEY`; `USER` needs both finite custom
/// parameters; `Topocentric` needs a finite in-range observer tuple), then
/// run exactly one backend `houses` call. No retry, no engine fallback.
///
/// Units and domain: `julian_day` is UT days; `latitude`/`longitude` are
/// degrees north/east; observer altitude is meters; speeds are degrees/day.
/// `house_system` is one source character (`"P"`, ...); `context` labels the
/// fallback warning; `polar_strategy` is `"substitute_system"` or
/// `"clamp_latitude"`.
///
/// Errors: unknown vocabularies, non-finite coordinates, incomplete `USER`
/// parameters, missing/out-of-range `topo` and unknown strategies fail as
/// [`NativeCalculationError`]; backend polar-undefined failures return a
/// `polar_fallback` record instead of failing, every other backend failure
/// surfaces unchanged.
///
/// Limitations: sidereal output needs the backend's ayanamsa support; file
/// selections served analytically report `source_is_requested=false` like
/// subject construction does.
pub(super) fn houses_ring_dict<'py>(
    py: Python<'py>,
    backend: &(impl HouseService + ?Sized),
    arguments: &SessionHouseRequest,
) -> PyResult<Bound<'py, PyDict>> {
    let SessionHouseRequest {
        julian_day,
        latitude,
        longitude,
        ref house_system,
        ..
    } = *arguments;
    let house_system = house_system.as_str();
    let (context, polar_strategy) = (
        arguments.context.as_str(),
        arguments.polar_strategy.as_str(),
    );
    use kerykeion_core::backend::{PolarStrategy, houses};
    use kerykeion_core::foundation::systems::HouseSystem;

    if !julian_day.is_finite() || !latitude.is_finite() || !longitude.is_finite() {
        return Err(native_error(
            KerykeionError::InvalidConfiguration(
                "julian_day, latitude and longitude must be finite numbers".into(),
            ),
            &[],
        ));
    }
    let system = HouseSystem::parse(house_system).map_err(|error| native_error(error, &[]))?;
    let frame =
        events::frame_options(arguments.frame()).map_err(|error| native_error(error, &[]))?;
    let mut request = houses::request(
        julian_day,
        houses::HouseOptions {
            system,
            location: (latitude, longitude),
            frame,
            context,
            polar_strategy: PolarStrategy::SubstituteSystem,
        },
    )
    .map_err(|error| native_error(error, &[]))?;
    request.polar_strategy = match polar_strategy {
        "substitute_system" => PolarStrategy::SubstituteSystem,
        "clamp_latitude" => PolarStrategy::ClampLatitude,
        _ => {
            return Err(native_error(
                KerykeionError::InvalidConfiguration(format!(
                    "polar_strategy must be 'substitute_system' or 'clamp_latitude', got {polar_strategy:?}"
                )),
                &[],
            ));
        }
    };
    let ring = kerykeion_core::backend::houses::read(backend, &request)
        .map_err(|error| native_error(error, &[]))?;
    house_ring_model(py, ring)
}

/// Return source house-name metadata for a normalized Unicode selector code.
///
/// Delegate to the preferred adapter without acquiring a calculation owner.
/// The Python protocol normalizes ASCII case and sends the character's ordinal;
/// unknown/non-scalar codes yield empty text, including surrogates. No units,
/// files or astronomy are involved; see the adapter's catalogue contract.
#[pyfunction]
#[pyo3(signature = (*, code))]
pub(super) fn house_name(code: u32) -> String {
    LibEphemerisBackend::house_name(code).to_owned()
}

/// Read native v1 catalog magnitude/name without binding an ephemeris image.
///
/// Native alias/prefix/comma/sequential grammar supplies actual identity. Return
/// its unitless visual magnitude/name unchanged, lower brighter. No position,
/// date, mode, site or open owner is required. Typed lookup/invalid integer and
/// magnitude-unavailable errors propagate without v2 query substitution.
#[pyfunction]
#[pyo3(signature = (*, query))]
pub(super) fn fixed_star_magnitude_v1(query: &str) -> PyResult<(f64, String)> {
    LibEphemerisBackend::fixed_star_magnitude_v1(query).map_err(super::errors::native_star_error)
}

/// Read native v2 catalog magnitude/name without binding an ephemeris image.
///
/// Query semantics and typed misses belong to the native catalog. Return its
/// unitless visual magnitude/name unchanged; no date, mode, site or position
/// calculation is supplied. Invalid grammar/magnitude-unavailable errors
/// propagate through the raw-star transport. Metadata works with closed owners.
#[pyfunction]
#[pyo3(signature = (*, query))]
pub(super) fn fixed_star_magnitude_v2(query: &str) -> PyResult<(f64, String)> {
    LibEphemerisBackend::fixed_star_magnitude_v2(query).map_err(super::errors::native_star_error)
}

/// Copy native catalog name/designation/Hipparcos ID/visual magnitude records.
///
/// Return published order and actual fields only; no astrometric vectors,
/// epoch, file or native owner are acquired. Magnitude is unitless/lower
/// brighter, not instantaneous photometry. Python owns canonical models and
/// cache/mutation rules; metadata does not promise position serving/accuracy.
#[pyfunction]
pub(super) fn fixed_star_catalog_metadata() -> Vec<(String, String, i32, f64)> {
    LibEphemerisBackend::fixed_star_catalog_metadata()
}

/// Copy actual native integer star IDs and traditional names for key dispatch.
///
/// Metadata is independent of image, epoch, observer and owner lifecycle. It
/// retains native order/identity without astrometry, aliases or a guessed name;
/// allocation errors propagate and names do not prove calculation support.
#[pyfunction]
pub(super) fn fixed_star_id_names() -> Vec<(i32, String)> {
    LibEphemerisBackend::fixed_star_id_names()
}

/// Project complete raw house/sector arrays without a chart's polar fallback.
///
/// Parses the case-sensitive house system (`G` selects 36 sectors), zodiac
/// and sidereal mode before one neutral backend acquisition. Inputs are UT
/// days and degrees; outputs are degree longitudes and degree/day rates in
/// four native arrays, including all eight auxiliary angles. USER requires
/// both finite custom values; finite-coordinate and range checks belong to
/// the adapter. Invalid vocabulary, unsupported rotations, data and polar
/// failures propagate as native errors. No angle is inferred from a partial
/// chart ring, and no Python astronomy or alternate engine is involved.
pub(super) fn houses_full_dict<'py>(
    py: Python<'py>,
    backend: &(impl HouseService + ?Sized),
    arguments: &SessionHouseRequest,
) -> PyResult<Bound<'py, PyDict>> {
    let SessionHouseRequest {
        julian_day,
        latitude,
        longitude,
        ref house_system,
        ..
    } = *arguments;
    let house_system = house_system.as_str();
    let SessionFrameArguments {
        zodiac: zodiac_type,
        mode: sidereal_mode,
        epoch: custom_ayanamsa_t0,
        offset: custom_ayanamsa_ayan_t0,
        ..
    } = arguments.frame();
    use kerykeion_core::backend::{HouseCalculationRequest, HouseDivision};
    let division = if house_system == "G" {
        HouseDivision::Gauquelin
    } else {
        HouseDivision::Houses(HouseSystem::parse(house_system).map_err(|e| native_error(e, &[]))?)
    };
    let zodiac = ZodiacType::parse(zodiac_type).map_err(|e| native_error(e, &[]))?;
    let sidereal = sidereal_mode
        .map(SiderealMode::parse)
        .transpose()
        .map_err(|e| native_error(e, &[]))?;
    let result = backend
        .houses_full(&HouseCalculationRequest {
            julian_day,
            latitude,
            longitude,
            division,
            zodiac,
            sidereal,
            custom_ayanamsa_t0,
            custom_ayanamsa_ayan_t0,
        })
        .map_err(|e| native_error(e, &[]))?;
    let out = PyDict::new(py);
    out.set_item("cusps", result.cusps)?;
    out.set_item("angles", result.angles)?;
    out.set_item("cusp_speeds", result.cusp_speeds)?;
    out.set_item("angle_speeds", result.angle_speeds)?;
    Ok(out)
}

/// Shared per-call single-body position binding for both native sessions.
///
/// Purpose: resolve one explicit neutral position request through
/// [`PositionService`] and project it to plain Python values. This is the
/// second per-call `ephe` operation (`calc_ut`-equivalent): direct callers
/// read longitude/latitude/distance, daily speeds and declination without
/// casting a full subject.
///
/// Method and order: map the integer body id to its canonical point
/// (`STANDARD_PLANETS_ORDERED` plus White Moon id 56; TNO minor-planet ids
/// stay open), parse every vocabulary first (zodiac, perspective, sidereal
/// mode), apply the source defaults (sidereal charts without a mode use
/// `FAGAN_BRADLEY`; `USER` needs both finite custom parameters;
/// `Topocentric` needs a finite in-range observer tuple), derive the
/// planetocentric routing center from the perspective like the subject
/// pipeline does, then run exactly one backend `position` call. No retry,
/// no engine fallback.
///
/// Units and domain: `julian_day` is UT days; observer altitude is meters;
/// longitude/latitude/declination are degrees, distance AU, speeds per day.
///
/// Errors: unknown body ids, unknown vocabularies, non-finite dates,
/// incomplete `USER` parameters and missing/out-of-range `topo` fail as
/// [`NativeCalculationError`]; backend failures surface unchanged.
///
/// Limitations: fixed stars, lunar/planetary event searches and non-LEB
/// calculation modes stay open; file selections served analytically report
/// `source_is_requested=false` like subject construction does.
pub(super) fn position_dict<'py>(
    py: Python<'py>,
    backend: &(impl PositionService + ?Sized),
    julian_day: f64,
    body_id: i32,
    frame: SessionFrameArguments<'_>,
) -> PyResult<Bound<'py, PyDict>> {
    let SessionFrameArguments {
        zodiac: zodiac_type,
        mode: sidereal_mode,
        epoch: custom_ayanamsa_t0,
        offset: custom_ayanamsa_ayan_t0,
        perspective: perspective_type,
        topo,
    } = frame;
    if !julian_day.is_finite() {
        return Err(native_error(
            KerykeionError::InvalidConfiguration("julian_day must be a finite number".into()),
            &[],
        ));
    }
    let point = STANDARD_PLANETS_ORDERED
        .iter()
        .find(|(_, id)| *id == body_id)
        .map(|(point, _)| *point)
        .or(if body_id == 56 {
            Some(AstrologicalPoint::WhiteMoon)
        } else {
            None
        })
        .ok_or_else(|| {
            native_error(
                KerykeionError::InvalidConfiguration(format!(
                    "unknown body id {body_id}: expected a directly-calculable Swiss body number"
                )),
                &[],
            )
        })?;
    let zodiac = ZodiacType::parse(zodiac_type).map_err(|e| native_error(e, &[]))?;
    let perspective = Perspective::parse(perspective_type).map_err(|e| native_error(e, &[]))?;
    let sidereal = match sidereal_mode {
        Some(mode) => Some(SiderealMode::parse(mode).map_err(|e| native_error(e, &[]))?),
        None => (zodiac == ZodiacType::Sidereal).then_some(DEFAULT_SIDEREAL_MODE),
    };
    if sidereal == Some(SiderealMode::User)
        && !matches!(
            (custom_ayanamsa_t0, custom_ayanamsa_ayan_t0),
            (Some(t0), Some(ayan)) if t0.is_finite() && ayan.is_finite()
        )
    {
        return Err(native_error(
            KerykeionError::InvalidConfiguration(
                "sidereal_mode='USER' requires finite custom_ayanamsa_t0 and custom_ayanamsa_ayan_t0"
                    .into(),
            ),
            &[],
        ));
    }
    let observer = if perspective == Perspective::Topocentric {
        let (lng, lat, alt) = topo.ok_or_else(|| {
            native_error(
                KerykeionError::InvalidConfiguration(
                    "perspective_type='Topocentric' requires the topo=(lng, lat, alt) argument"
                        .into(),
                ),
                &[],
            )
        })?;
        if !lng.is_finite()
            || !lat.is_finite()
            || !alt.is_finite()
            || !(-180.0..=360.0).contains(&lng)
            || !(-90.0..=90.0).contains(&lat)
        {
            return Err(native_error(
                KerykeionError::InvalidConfiguration(
                    "topo must be finite (lng, lat, altitude_m) within [-180,360]/[-90,90] degrees"
                        .into(),
                ),
                &[],
            ));
        }
        Some((lng, lat, alt))
    } else {
        None
    };
    let center_point = match perspective {
        Perspective::Selenocentric => Some(AstrologicalPoint::Moon),
        Perspective::Mercurycentric => Some(AstrologicalPoint::Mercury),
        Perspective::Venuscentric => Some(AstrologicalPoint::Venus),
        Perspective::Marscentric => Some(AstrologicalPoint::Mars),
        Perspective::Jupitercentric => Some(AstrologicalPoint::Jupiter),
        Perspective::Saturncentric => Some(AstrologicalPoint::Saturn),
        _ => None,
    };
    let planetocentric_center = center_point.and_then(|p| {
        STANDARD_PLANETS_ORDERED
            .iter()
            .find(|(q, _)| *q == p)
            .map(|(_, id)| BodyId(*id))
    });
    let pos = backend
        .position(&PositionRequest {
            julian_day,
            body: BodyId(body_id),
            point,
            zodiac,
            sidereal,
            custom_ayanamsa_t0,
            custom_ayanamsa_ayan_t0,
            perspective,
            observer,
            planetocentric_center,
        })
        .map_err(|e| native_error(e, &[]))?;

    let out = PyDict::new(py);
    out.set_item("body", body_id)?;
    out.set_item("point", point.as_str())?;
    out.set_item("longitude", pos.longitude)?;
    out.set_item("latitude", pos.latitude)?;
    out.set_item("distance", pos.distance)?;
    out.set_item("longitude_speed", pos.longitude_speed)?;
    out.set_item("latitude_speed", pos.latitude_speed)?;
    out.set_item("distance_speed", pos.distance_speed)?;
    out.set_item("declination", pos.declination)?;
    out.set_item("source", source_label(pos.source))?;
    out.set_item("source_is_requested", pos.source_is_requested)?;
    Ok(out)
}

/// Shared per-call fixed-star binding for both native sessions.
///
/// Purpose: resolve one explicit neutral star request through
/// [`StarService`] and project it to plain Python values. This is the
/// third per-call `ephe` operation (`fixstar_ut`-equivalent): direct
/// callers read ecliptic longitude/latitude, precession speed,
/// declination and the guarded catalog magnitude without casting a full
/// subject.
///
/// Method and order: reject blank catalog names first, parse every
/// vocabulary next (zodiac, perspective name, sidereal mode), apply the
/// source defaults (sidereal charts without a mode use `FAGAN_BRADLEY`;
/// `USER` needs both finite custom parameters), then run exactly one
/// backend `star` call with a direction-only request (no observer is
/// ever attached, like the subject pipeline). No retry, no engine
/// fallback; underscores read as spaces inside the backends.
///
/// Units and domain: `julian_day` is UT days; longitude/latitude/
/// declination are degrees, speed degrees/day, magnitude visual
/// magnitudes when the catalog reports one.
///
/// Errors: blank names, unknown vocabularies, non-finite dates and
/// incomplete `USER` parameters fail as [`NativeCalculationError`];
/// unknown stars and catalog-free analytical requests surface the
/// backend failure unchanged (never zeroed).
///
/// Limitations: event searches, tracing, ephemeris-path data discovery
/// and non-LEB calculation modes stay open; file selections served
/// analytically report `source_is_requested=false` like subject
/// construction does.
pub(super) fn star_dict<'py>(
    py: Python<'py>,
    backend: &(impl StarService + ?Sized),
    julian_day: f64,
    catalog_name: &str,
    frame: SessionFrameArguments<'_>,
) -> PyResult<Bound<'py, PyDict>> {
    let SessionFrameArguments {
        zodiac: zodiac_type,
        mode: sidereal_mode,
        epoch: custom_ayanamsa_t0,
        offset: custom_ayanamsa_ayan_t0,
        perspective: perspective_type,
        topo: _,
    } = frame;
    let options = kerykeion_core::backend::session::configuration::SessionConfiguration {
        zodiac_type: Some(zodiac_type.to_owned()),
        sidereal_mode: sidereal_mode.map(str::to_owned),
        custom_ayanamsa_t0,
        custom_ayanamsa_ayan_t0,
        perspective_type: Some(perspective_type.to_owned()),
        topo: None,
    };
    let star =
        kerykeion_core::backend::stars::read_star(backend, julian_day, catalog_name, &options)
            .map_err(|error| native_error(error, &[]))?;
    star_position_dict(py, star)
}

/// Shared per-call planetary-phenomena binding for both native sessions.
///
/// Purpose: resolve one explicit neutral phenomena request through
/// [`PhenomenaService`] and project it to plain Python values. This is the
/// fourth per-call `ephe` operation (`pheno_ut`-equivalent): direct callers
/// read phase angle, illuminated fraction, elongation, apparent diameter
/// and apparent magnitude without casting a full subject.
///
/// Method and order: reject non-finite dates first, map the integer body id
/// to its canonical point (`STANDARD_PLANETS_ORDERED` plus White Moon id 56
/// for uniform validation; TNO minor-planet ids stay open), then run exactly
/// one backend `phenomena` call. No retry, no engine fallback. Phenomena are
/// geocentric apparent quantities in the default tropical frame, so no
/// zodiac/perspective/sidereal arguments travel with this operation, mirroring
/// the pinned `PlanetaryPhenomenaFactory._calculate` default-session read.
///
/// Units and domain: `julian_day` is UT days; angles/diameter are degrees,
/// `phase` is the illuminated fraction in `[0, 1]`, magnitude is visual.
///
/// Errors: non-finite dates and unknown body ids fail as
/// [`NativeCalculationError`]; backend failures (including bodies without a
/// served phenomena composition) surface unchanged, never zeroed.
///
/// Limitations: event searches, tracing, ephemeris-path data discovery and
/// non-LEB calculation modes stay open.
pub(super) fn phenomena_dict<'py>(
    py: Python<'py>,
    backend: &(impl PhenomenaService + ?Sized),
    julian_day: f64,
    body_id: i32,
) -> PyResult<Bound<'py, PyDict>> {
    let observation =
        kerykeion_core::backend::positions::phenomena::read(backend, julian_day, body_id)
            .map_err(|error| native_error(error, &[]))?;
    crate::ephe_orbits::phenomena_model(py, observation)
}

/// Shared per-call nodes/apsides binding for both native sessions.
///
/// Purpose: resolve one explicit neutral nodes request through
/// [`NodesService`] and project it to plain Python values. This is the
/// fifth per-call `ephe` operation (`nod_aps_ut`-equivalent): direct callers
/// read ascending/descending node plus perihelion/aphelion longitudes
/// without casting a full subject.
///
/// Method and order: reject non-finite dates first, map the integer body id
/// to its canonical point (Moon 1 through Pluto 9, mirroring the pinned
/// `_NODE_PLANETS` table; the Sun has no geocentric nodes and fails
/// explicitly like the factory, unknown ids fail as invalid configuration),
/// parse `method` (`"mean"` or `"osculating"`, source-exact labels), then run
/// exactly one backend `nodes_apsides` call. No retry, no engine fallback.
/// Nodes are always served tropically: the source masks `FLG_SIDEREAL` out
/// of the `nod_aps_ut` call on every backend and rotates by the session
/// ayanamsa in the factory, so no zodiac/perspective/sidereal arguments
/// travel with this operation and the open `ephemeris_session` block steers
/// nothing.
///
/// Units and domain: `julian_day` is UT days; all four longitudes are
/// tropical ecliptic degrees in `[0, 360)`.
///
/// Errors: non-finite dates, the Sun, unknown body ids and unknown methods
/// fail as [`NativeCalculationError`]; backend failures surface unchanged,
/// never zeroed.
///
/// Limitations: remaining event searches, tracing, ephemeris-path data
/// discovery and non-LEB calculation modes stay open.
pub(super) fn nodes_dict<'py>(
    py: Python<'py>,
    backend: &(impl NodesService + ?Sized),
    julian_day: f64,
    body_id: i32,
    method: &str,
) -> PyResult<Bound<'py, PyDict>> {
    let observation =
        kerykeion_core::backend::positions::nodes::read(backend, julian_day, body_id, method)
            .map_err(|error| native_error(error, &[]))?;
    crate::ephe_orbits::nodes_model(py, observation)
}

/// Private native session over admitted LEB images or one local NativeJpl SPK.
/// Immutable data is reused between subjects without engine substitution.
///
/// The owned backend is safely Send/Sync; PyO3 borrows protect mutation and the
/// public facade serializes configuration/acquisition with its lock. Ordinary
/// GIL-held calls can reuse this owner across threads without reopening images.
/// This does not establish free-threaded or unrelated native-client isolation.
#[pyclass(module = "kerykeion._native")]
pub(super) struct LebSession {
    /// Sole explicitly configured native engine; no Python astronomical engine.
    backend: LibEphemerisBackend,
}

#[pymethods]
impl LebSession {
    /// Store global east/north degree site and metre height without geometry.
    ///
    /// The facade validates source coordinate protocols; native reads retain
    /// their errors, actual source and data. Longitude through360 is unchanged.
    fn set_topo(&mut self, lon: f64, lat: f64, alt: f64) {
        self.backend.set_topo(lon, lat, alt);
    }

    /// Clear the global observer, preserving data; TOP reads need a new site.
    fn clear_topo(&mut self) {
        self.backend.clear_topo();
    }

    /// Suspend the global observer for one explicit per-request convenience.
    fn use_request_topo(&mut self) {
        self.backend.use_request_topo();
    }

    /// Store owner-local raw mode/USER epoch/degree offset without acquiring data.
    ///
    /// Epoch is TT JD unless USER_UT is present. The public facade handles
    /// integer protocols and warning order; calculations retain native errors.
    /// The stored ID/SIDBIT selection overrides neutral request defaults.
    fn set_sid_mode(&mut self, mode: i32, t0: f64, ayan_t0: f64) {
        self.backend.set_sid_mode(mode, t0, ayan_t0);
    }

    /// Clear the raw sidereal override, retaining owner/data and request modes.
    ///
    /// No calculation or data acquisition; facade session cleanup and scoped
    /// explicit named overrides use this before their next native read.
    fn clear_sid_mode(&mut self) {
        self.backend.clear_sid_mode();
    }

    /// Read mean offset degrees at TT JD through native clock/scalar kernels.
    ///
    /// Retained raw mode/USER/bits and native defining-epoch wrap are preserved.
    /// No TT-as-UT call or Python numeric adjustment; native errors propagate.
    fn ayanamsa_mean_tt(&self, julian_day: f64) -> PyResult<f64> {
        self.backend
            .retained_mean_tt(julian_day)
            .map_err(|error| native_error(error, &[]))
    }

    /// Raw TT position transport with actual native flags and retained modes.
    ///
    /// Six native words use flag-selected units/frames and daily speeds. Copy
    /// the completed tuple unchanged; data/clock/body/projection failures
    /// propagate without a UT call, clock inversion or reconstructed flag.
    fn calc_tt_raw(
        slf: &Bound<'_, Self>,
        julian_day: f64,
        body: i32,
        flags: i32,
    ) -> PyResult<NativePositionTuple> {
        let result = slf
            .try_borrow()?
            .backend
            .calc_tt_raw(julian_day, body, flags);
        result
            .map(native_position_tuple)
            .map_err(super::errors::native_position_error)
    }

    /// Raw UT position transport with actual native flags and retained SIDBIT.
    ///
    /// Six words use the native flag-selected units/frame and daily speeds;
    /// owned data/body/projection failures propagate without a mask echo.
    fn calc_ut_raw(
        slf: &Bound<'_, Self>,
        julian_day: f64,
        body: i32,
        flags: i32,
    ) -> PyResult<NativePositionTuple> {
        let result = slf
            .try_borrow()?
            .backend
            .calc_ut_raw(julian_day, body, flags);
        result
            .map(native_position_tuple)
            .map_err(|error| native_error(error, &[]))
    }

    /// Bind a supplied local LEB image; missing/corrupt images fail immediately.
    #[new]
    #[pyo3(signature = (path, cache_bytes=None))]
    fn new(path: PathBuf, cache_bytes: Option<usize>) -> PyResult<Self> {
        let mut backend =
            LibEphemerisBackend::with_leb_file(path).map_err(|e| native_error(e, &[]))?;
        if let Some(bytes) = cache_bytes {
            backend
                .set_decoded_cache_budget(bytes)
                .map_err(|e| native_error(e, &[]))?;
        }
        Ok(Self { backend })
    }

    /// Bind every required LEB2 group from one explicitly selected precision tier.
    ///
    /// Use the existing safe adapter constructor: core, asteroids, exotics,
    /// apogee, in registry order. Exact tier names are base/medium/extended;
    /// every required local container must open under compatible admission.
    /// Optional cache bytes apply per image, with at most sixteen decoded
    /// chunks each. Missing/corrupt groups, invalid tiers or invalid budgets
    /// raise native errors; no partial setup, download, hash or engine retry.
    /// This is single-tier, not cumulative discovery/default-product parity.
    /// Close/reopen preserves the directory/tier/cache selection. No mmap
    /// safety promise is imposed: Unix reads blocks through the open files.
    #[staticmethod]
    #[pyo3(signature = (directory, precision_tier="base", cache_bytes=None))]
    fn from_directory(
        directory: PathBuf,
        precision_tier: &str,
        cache_bytes: Option<usize>,
    ) -> PyResult<Self> {
        let mut backend = LibEphemerisBackend::with_leb_directory(directory, precision_tier)
            .map_err(|error| native_error(error, &[]))?;
        if let Some(bytes) = cache_bytes {
            backend
                .set_decoded_cache_budget(bytes)
                .map_err(|error| native_error(error, &[]))?;
        }
        Ok(Self { backend })
    }

    /// Bind source-precedence setup through the existing owned adapter.
    ///
    /// Tier is explicit exact base/medium/extended, then normalized
    /// LIBEPHEMERIS_PRECISION, then the cached canonical TOML precision, then
    /// medium. An explicit/additive adapter TOML file retains its independent
    /// existing top-level precision contract. Canonical config is never reread.
    /// Directory precedence is explicit, normalized LIBEPHEMERIS_DATA_DIR,
    /// then cached canonical data_dir, then HOME's .libephemeris; LEB discovery
    /// consumes the leb subdirectory. Canonical roots use the current stdlib
    /// expanduser/abspath services and are retained for reopen. Invalid explicit paths refuse; absent env
    /// candidates fall through. Missing groups always fail. Capture environment
    /// once; the backend preserves
    /// that snapshot/options on reopen (configured TOML is read again).
    /// Cumulative binds all eligible groups Base-first; false binds one tier.
    /// Calculation mode is supplied by the facade's source import pin;
    /// leb/auto admit the local LEB leg. Explicit skyfield binds its tier SPK
    /// directly under the data root (no /leb suffix), using Source Auto network
    /// policy; missing/corrupt kernels fail before a Session can acquire data.
    /// Explicit Horizons retains its configured native client and network
    /// policy without an HTTP request at construction. Typed context paths
    /// retain explicit refusals; raw operations own acquisition. No second
    /// provider is attempted.
    /// Cache bytes apply per image. Invalid explicit tier/mode/budget,
    /// unreadable configured TOML or missing/corrupt groups raise native
    /// errors. No implicit product default switch, download, mmap or hash.
    #[staticmethod]
    #[pyo3(signature = (directory=None, precision_tier=None, toml_file=None, cache_bytes=None, *, cumulative=true, calculation_mode="leb"))]
    fn from_setup(
        directory: Option<PathBuf>,
        precision_tier: Option<String>,
        toml_file: Option<PathBuf>,
        cache_bytes: Option<usize>,
        cumulative: bool,
        calculation_mode: &str,
    ) -> PyResult<Self> {
        let options = LebDiscoveryOptions {
            tier: precision_tier,
            directory,
            toml_file,
        };
        let mut env = LebDiscoveryEnv::from_process();
        env.mode = Some(calculation_mode.to_owned());
        let configuration = Python::attach(crate::convert::ephe::published_import_configuration);
        let options = match configuration {
            Some(configuration) => configuration
                .apply_setup_defaults(options, &mut env)
                .map_err(|error| native_error(error, &[]))?,
            None => {
                if options.directory.is_none() {
                    env.normalize_setup_data_root()
                        .map_err(|error| native_error(error, &[]))?;
                }
                options
            }
        };
        let discover = if cumulative {
            LibEphemerisBackend::with_discovered_cumulative_setup_in_with_reader
        } else {
            LibEphemerisBackend::with_discovered_setup_in_with_reader
        };
        let reader = std::env::var("LIBEPHEMERIS_LEB_READER").ok();
        let mut backend = discover(options, &env, Default::default(), reader.as_deref())
            .map_err(|error| native_error(error, &[]))?;
        if let Some(bytes) = cache_bytes {
            backend
                .set_decoded_cache_budget(bytes)
                .map_err(|error| native_error(error, &[]))?;
        }
        Ok(Self { backend })
    }

    /// Bind a read-only mapping of an immutable release asset (no whole-file copy).
    /// The caller/deployment must never write or truncate the opened inode while
    /// this session or any derived owner exists, including future reopen generations.
    /// Publish new releases as separate files with atomic replacement, not in-place
    /// changes. For arbitrary mutable paths use the owned `LebSession(path)` instead.
    /// Missing/corrupt files fail; no fallback, hash, download or implicit preload.
    #[staticmethod]
    #[pyo3(signature = (path, cache_bytes=None))]
    fn from_immutable_release(path: PathBuf, cache_bytes: Option<usize>) -> PyResult<Self> {
        // SAFETY: this explicit Python release-asset boundary requires the host's
        // immutable-inode contract above for current and future reopen generations.
        let mut backend = unsafe {
            LibEphemerisBackend::with_immutable_release(
                LebSourceSelection::File(path),
                LebValidationPolicy::Compatible,
            )
        }
        .map_err(|e| native_error(e, &[]))?;
        if let Some(bytes) = cache_bytes {
            backend
                .set_decoded_cache_budget(bytes)
                .map_err(|e| native_error(e, &[]))?;
        }
        Ok(Self { backend })
    }

    /// `(owned_image_capacity, retained_decoded_bytes, decoded_byte_limit)`; excludes
    /// mapped residency, chunk directories, Python objects, scratch and overhead.
    /// Owned capacity is zero for mmap, NOT zero process/cgroup RAM.
    /// No disk reads; directory capacities have a separate accessor.
    fn memory_usage(&self) -> (usize, usize, usize) {
        self.backend.memory_usage()
    }

    /// Mapped virtual/file extent, NOT RSS or cgroup memory. No file reads;
    /// zero for owned/closed sessions. Clean mapped/file-cache pages can consume RAM.
    fn mapped_file_bytes(&self) -> usize {
        self.backend.mapped_file_bytes()
    }

    /// Retained LEB2 v2 directory vector capacities, excluding map/Arc/allocator
    /// overhead. Additional to `memory_usage`; no parsing or disk reads. Cooling
    /// preserves these immutable indices; close releases this session's ownership.
    fn retained_chunk_index_bytes(&self) -> usize {
        self.backend.retained_chunk_index_bytes()
    }

    /// Set retained decoded bytes per image; zero disables coefficient caching without
    /// changing astronomy. Preserved across close/reopen. Negative/non-integer
    /// arguments are rejected by PyO3's checked integer conversion.
    fn set_decoded_cache_budget(&mut self, bytes_per_image: usize) -> PyResult<()> {
        self.backend
            .set_decoded_cache_budget(bytes_per_image)
            .map_err(|e| native_error(e, &[]))
    }

    /// Release decoded coefficients and advise mapped/Linux file-cache release
    /// without closing. Not guaranteed to reduce RSS immediately; later requests
    /// refault/decompress. Immutable chunk directory metadata remains.
    fn release_data_cache(&self) {
        self.backend.release_data_cache();
    }

    /// Actual engine/source/file identity, converted directly to Python values.
    fn data_identity<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        identity_fields(py, &self.backend)
    }

    /// Snapshot the same bound owner's LEB inventory as plain Python fields.
    ///
    /// Project ready/error/files/body_count in that order from the existing
    /// inventory service. Paths describe bound containers, and body_count is
    /// the unique indexed-body count, not a coverage or calculation guarantee.
    /// No directory scan, network access, alternate owner or fallback occurs.
    /// Closed owners retain the service's not-ready/empty/error record; None
    /// means the channel itself is absent. Inventory failures remain in error,
    /// while Python allocation failures propagate from this projection.
    fn get_leb_inventory<'py>(&self, py: Python<'py>) -> PyResult<Option<Bound<'py, PyDict>>> {
        let Some(inventory) =
            kerykeion_core::backend::diagnostics::LebInventoryService::leb_inventory(&self.backend)
        else {
            return Ok(None);
        };
        let fields = PyDict::new(py);
        fields.set_item("ready", inventory.ready)?;
        fields.set_item("error", inventory.error)?;
        fields.set_item("files", inventory.files)?;
        fields.set_item("body_count", inventory.body_count)?;
        Ok(Some(fields))
    }

    /// Drop bound data; no later operation silently reopens or selects an engine.
    fn close(&mut self) {
        self.backend.close();
    }

    /// Rebind the preserved compatible selection and retained cache budget.
    /// Structural validation remains required; default admission never hashes.
    fn reopen(&mut self) -> PyResult<()> {
        self.backend.reopen().map_err(|e| native_error(e, &[]))
    }

    /// Open a per-call source-trace scope, returning its generation token.
    ///
    /// Only successful serving calls record `{body_id: source}` labels afterwards; pass the
    /// token to `reset_tracing` on the same thread in stack order. Nested scopes start
    /// empty and restore the enclosing native map/generation. The token is an opaque
    /// counter. The analytical session has no such method, so the shared facade raises
    /// `AttributeError` there instead of emulating a channel.
    fn start_tracing(&self) -> u64 {
        self.backend.start_tracing()
    }

    /// Snapshot the `{body_id: source}` entries recorded since `start_tracing`.
    ///
    /// Returns a `{int: str}` dict copy in ascending body-id order; empty when no scope is
    /// open or nothing has been served yet. Entries come only from successful native calls
    /// and are never synthesized.
    fn get_trace_results<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let out = PyDict::new(py);
        for (body_id, source) in self.backend.trace_snapshot() {
            out.set_item(body_id, source)?;
        }
        Ok(out)
    }

    /// Close the scope opened by `start_tracing`, reporting whether it matched.
    ///
    /// Restores the parent native map, or deactivates the outer scope. Stale, foreign,
    /// out-of-order and repeated tokens change nothing and return `False`.
    /// Must run on the thread that opened the scope, in stack order.
    fn reset_tracing(&self, token: u64) -> bool {
        self.backend.reset_tracing(token)
    }

    /// Precision-tier name of the bound serving image (`base`/`medium`/`extended`).
    ///
    /// Projects the tier the serving context actually uses: the image's release
    /// `{tier}_...` path token, the explicit cumulative active tier, or the producer
    /// default for unnamed images. Refuses explicitly after `close` until `reopen`;
    /// the shared facade refuses closed handles before reaching this owner.
    fn get_precision_tier(&self) -> PyResult<String> {
        self.backend
            .precision_tier()
            .map_err(|e| native_error(e, &[]))
    }

    /// Advisory per-body coverage window (`get_body_coverage`-equivalent).
    ///
    /// Returns `{precision_class, jd_start, jd_end, reviewed}` for `body_id`
    /// (native backend id) at `julian_day` (UT days), or `None` when the bound
    /// image holds no entry for that body (fictitious ids, house-geometry-only
    /// quantities, catalog stars). The stored Julian-Day bounds are the
    /// producer's raw coefficient bounds, copied unchanged like the subject
    /// harvest; `None` is unavailable metadata, never a fabricated window.
    /// The analytical session has no such method, so the shared facade raises
    /// `AttributeError` there instead of emulating an inventory.
    fn get_body_coverage<'py>(
        &self,
        py: Python<'py>,
        body_id: i32,
        julian_day: f64,
    ) -> PyResult<Option<Bound<'py, PyDict>>> {
        let Some(window) = self.backend.body_coverage(body_id, julian_day) else {
            return Ok(None);
        };
        let out = PyDict::new(py);
        out.set_item("precision_class", window.precision_class)?;
        out.set_item("jd_start", window.jd_start)?;
        out.set_item("jd_end", window.jd_end)?;
        out.set_item("reviewed", window.reviewed)?;
        Ok(Some(out))
    }

    /// Execute a complete prepared request with no JSON transport or resolution.
    ///
    /// Returns `(subject_fields, effects)`. These fields are a native projection,
    /// not yet a public Pydantic object: the facade must preserve missing/null,
    /// explicit field sets, validation, mutability and observable warning timing.
    /// Failure exception args retain already-recorded effects. The GIL remains
    /// held; ordinary serialized thread handoffs reuse the owner, but no
    /// free-threaded or unrelated-client isolation is promised. An optional
    /// observer receives sect/ayanamsa decisions after the backend call has
    /// returned; its original Python exception stops execution immediately.
    /// An optional star magnitude reader receives each normalized catalog query
    /// after its place, before point construction/the next star. Optional visual
    /// magnitudes are dimensionless; None is preserved without fallback. The
    /// single native executor retains every position/clock/data calculation.
    /// An optional star reader replaces that acquisition with shared native raw
    /// reads, returning a neutral scalar sample or None. Point construction and
    /// enrichment remain native; source/optional fields are never inferred.
    /// Retain the same session object and borrow its backend only for each
    /// callback-free native service. Enrichment callbacks may synchronize that
    /// live owner's mode/site or lifecycle before its next native read; no
    /// backend configuration or image owner is copied for the execution.
    #[pyo3(signature = (request, observer=None, star_magnitude_reader=None, star_reader=None))]
    fn calculate_subject<'py>(
        slf: &Bound<'py, Self>,
        py: Python<'py>,
        request: &PreparedRequest,
        observer: Option<&Bound<'py, PyAny>>,
        star_magnitude_reader: Option<&Bound<'py, PyAny>>,
        star_reader: Option<&Bound<'py, PyAny>>,
    ) -> PyResult<(Bound<'py, PyAny>, Vec<EffectRecord>)> {
        calculate_request(
            py,
            &subject_backend::SubjectBackend::new(slf),
            request,
            observer,
            star_magnitude_reader,
            star_reader,
        )
    }

    /// Compute one single-body position (`calc_ut`-equivalent).
    ///
    /// Units: `julian_day` is UT days; observer altitude inside `topo` is
    /// meters; longitude/latitude/declination are degrees, distance AU,
    /// speeds per day. `body` is the native body number (Sun 0, ...);
    /// vocabularies are canonical source spellings; see [`position_dict`]
    /// for defaults, errors and limitations.
    #[pyo3(signature = (**request))]
    fn calc_ut<'py>(
        &self,
        py: Python<'py>,
        request: Option<&Bound<'py, PyDict>>,
    ) -> PyResult<Bound<'py, PyDict>> {
        let arguments = SessionPositionRequest::extract(py, request)?;
        position_dict(
            py,
            &self.backend,
            arguments.julian_day,
            arguments.body,
            arguments.frame(),
        )
    }

    /// Transport the native v1 star entry at a UT1 Julian Day.
    ///
    /// Query and raw flags reach the owned provider unchanged, with global
    /// mode/site selection. Return all six degree/AU/daily-rate or selected
    /// frame/format words, canonical name and actual flags. Catalog misses
    /// retain native search metadata; clock/data/frame/site failures propagate.
    /// No public dictionary or Python engine is consulted.
    #[pyo3(signature = (star, tjdut, flags=2))]
    pub(crate) fn fixstar_ut(
        &self,
        star: &str,
        tjdut: f64,
        flags: i32,
    ) -> PyResult<NativeStarTuple> {
        self.backend
            .fixstar_ut_raw(star, tjdut, flags)
            .map(native_star_tuple)
            .map_err(super::errors::native_star_error)
    }

    /// Transport the native v2 UT1 fixed-star entry with its actual identity.
    ///
    /// V2 exact/comma/sorted-number/wildcard lookup and native implied flag echo
    /// retain full degree/AU/daily-rate or selected frame/format words. Owned
    /// mode/USER/site/clock apply; lookup/data/diagnostic failures propagate
    /// with typed native search metadata. No v1-name or Python-engine substitute.
    #[pyo3(signature = (star, tjdut, flags=2))]
    pub(crate) fn fixstar2_ut(
        &self,
        star: &str,
        tjdut: f64,
        flags: i32,
    ) -> PyResult<NativeStarTuple> {
        self.backend
            .fixstar2_ut_raw(star, tjdut, flags)
            .map(native_star_tuple)
            .map_err(super::errors::native_star_error)
    }

    /// Transport the native v2 fixed-star entry directly at TT.
    ///
    /// Query/TT JD/flags reach native lookup/serving unchanged. Preserve six
    /// degree/AU/daily-rate or selected frame/format words, actual name/flags,
    /// owned mode/site and typed lookup/time/data errors. No UT getter, Delta-T
    /// conversion, alternate engine or guessed identity is introduced.
    #[pyo3(signature = (star, tjdet, flags=2))]
    pub(crate) fn fixstar2(&self, star: &str, tjdet: f64, flags: i32) -> PyResult<NativeStarTuple> {
        self.backend
            .fixstar2_raw(star, tjdet, flags)
            .map(native_star_tuple)
            .map_err(super::errors::native_star_error)
    }

    /// Transport native v1 fixed-star lookup/serving directly at TT.
    ///
    /// Preserve six degree/AU/daily-rate or selected frame/format words,
    /// canonical identity, verbatim flags and typed lookup/time/data errors.
    /// TT is unchanged and owned mode/site apply; no UT or v2 query substitute.
    #[pyo3(signature = (star, tjdet, flags=2))]
    pub(crate) fn fixstar(&self, star: &str, tjdet: f64, flags: i32) -> PyResult<NativeStarTuple> {
        self.backend
            .fixstar_raw(star, tjdet, flags)
            .map(native_star_tuple)
            .map_err(super::errors::native_star_error)
    }

    /// Compute one fixed-star position (`fixstar_ut`-equivalent).
    ///
    /// Units: `julian_day` is UT days; longitude/latitude/declination are
    /// degrees, speed degrees/day. `catalog_name` accepts spaces or
    /// underscores; vocabularies are canonical source spellings; see
    /// [`star_dict`] for defaults, errors and limitations. Stars are
    /// direction-only: no observer is ever attached.
    #[pyo3(signature = (**request))]
    fn star<'py>(
        &self,
        py: Python<'py>,
        request: Option<&Bound<'py, PyDict>>,
    ) -> PyResult<Bound<'py, PyDict>> {
        let arguments = SessionStarRequest::extract(py, request)?;
        star_dict(
            py,
            &self.backend,
            arguments.julian_day,
            &arguments.catalog_name,
            arguments.frame(),
        )
    }

    /// Read all twenty-four native TT node/apse words with method before flags.
    ///
    /// TT days, raw body/method/flags enter the selected owner. SIDEREAL parses
    /// mode/USER TT epoch and degree offset; TOP carries the explicit east/north
    /// degree/metre observer. The adapter owns numerical clocks, frames, rates,
    /// missing-channel and unsupported-projection errors; transport retains
    /// four six-word tuples in native order and units, including NaNs/sentinels.
    /// Date, body, method and flags are converted once to typed scalars.
    /// Typed unsupported-object errors retain their operation/detail transport.
    /// No dictionary, guessed rate or alternate engine is used.
    #[pyo3(signature = (**request))]
    fn nod_aps<'py>(
        &self,
        py: Python<'py>,
        request: Option<&Bound<'py, PyDict>>,
    ) -> PyResult<NativeNodesTuple> {
        let NativeNodesRequest {
            julian_day,
            body,
            method,
            flags,
            topo,
            sidereal_mode,
            custom_ayanamsa_t0,
            custom_ayanamsa_ayan_t0,
        } = NativeNodesRequest::extract(py, request, true)?;
        let sidereal_mode = sidereal_mode.as_str();
        let mode = if flags & 65536 != 0 {
            Some(ayanamsa_mode_params(
                sidereal_mode,
                custom_ayanamsa_t0,
                custom_ayanamsa_ayan_t0,
            )?)
        } else {
            None
        };
        self.backend
            .nod_aps_tt_raw(julian_day, body, method, flags, mode, topo)
            .map(native_nodes_tuple)
            .map_err(|error| match error {
                kerykeion_core::backend::libephemeris::RawNodesError::Object { entry, detail } => {
                    super::errors::NativeNodesQueryError::new_err((entry, detail))
                }
                kerykeion_core::backend::libephemeris::RawNodesError::Body(error) => {
                    native_error(error.into_domain(), &[])
                }
                kerykeion_core::backend::libephemeris::RawNodesError::Calculation(error) => {
                    native_error(error, &[])
                }
            })
    }

    /// Read all twenty-four native UT node/apse words with method before flags.
    ///
    /// UT days, raw body/method/flags enter the selected owner. SIDEREAL parses
    /// mode/USER TT epoch and degree offset; TOP carries the explicit east/north
    /// degree/metre observer. The adapter owns numerical clocks, frames, rates,
    /// missing-channel and unsupported-projection errors; transport retains
    /// four six-word tuples in native order and units, including NaNs/sentinels.
    /// No dictionary, guessed rate or alternate engine is used.
    #[pyo3(signature = (**request))]
    fn nod_aps_ut<'py>(
        &self,
        py: Python<'py>,
        request: Option<&Bound<'py, PyDict>>,
    ) -> PyResult<NativeNodesTuple> {
        let NativeNodesRequest {
            julian_day,
            body,
            method,
            flags,
            topo,
            sidereal_mode,
            custom_ayanamsa_t0,
            custom_ayanamsa_ayan_t0,
        } = NativeNodesRequest::extract(py, request, false)?;
        let sidereal_mode = sidereal_mode.as_str();
        let mode = if flags & 65536 != 0 {
            Some(ayanamsa_mode_params(
                sidereal_mode,
                custom_ayanamsa_t0,
                custom_ayanamsa_ayan_t0,
            )?)
        } else {
            None
        };
        self.backend
            .nod_aps_ut_raw(julian_day, body, method, flags, mode, topo)
            .map(native_nodes_tuple)
            .map_err(|error| native_error(error, &[]))
    }

    /// Read the full native TT physical-phenomena tuple with explicit flags.
    ///
    /// TT days and raw body/flags enter the current LEB owner; SIDEREAL alone
    /// parses mode/USER TT epoch and degree offset. TOP composes existing native
    /// states/photometry with the supplied degree/metre observer. Return
    /// all twenty native words through [`native_phenomena_tuple`], retaining
    /// lunar parallax, padding and native NaNs. Date/data/body/correction errors
    /// propagate; no chart perspective or five-field dictionary is substituted.
    /// Date, body and flags are converted once to typed scalars. The existing
    /// native metadata supplies Earth/ECL_NUT without acquiring a data image;
    /// nondegenerate requests retain native domain/data/calculation errors.
    #[pyo3(signature = (**request))]
    fn pheno<'py>(
        &self,
        py: Python<'py>,
        request: Option<&Bound<'py, PyDict>>,
    ) -> PyResult<Bound<'py, PyTuple>> {
        let NativePhenomenaRequest {
            julian_day,
            body,
            flags,
            topo,
            sidereal_mode,
            custom_ayanamsa_t0,
            custom_ayanamsa_ayan_t0,
        } = NativePhenomenaRequest::extract(py, request, true)?;
        let sidereal_mode = sidereal_mode.as_str();
        if matches!(body, 14 | -1) {
            let values = LibEphemerisBackend::degenerate_phenomena(body)
                .expect("Earth/ECL_NUT native degenerate dispatch");
            return native_phenomena_tuple(py, values);
        }
        let mode = if flags & 65536 != 0 {
            Some(ayanamsa_mode_params(
                sidereal_mode,
                custom_ayanamsa_t0,
                custom_ayanamsa_ayan_t0,
            )?)
        } else {
            None
        };
        let values = self
            .backend
            .pheno_tt_raw(julian_day, body, flags, mode, topo)
            .map_err(super::errors::native_position_error)?;
        native_phenomena_tuple(py, values)
    }

    /// Read the full native UT physical-phenomena tuple with explicit flags.
    ///
    /// UT days and raw body/flags enter the current LEB owner; SIDEREAL alone
    /// parses mode/USER TT epoch and degree offset. TOP composes existing native
    /// states/photometry with the supplied degree/metre observer. Return
    /// all twenty native words through [`native_phenomena_tuple`], retaining
    /// lunar parallax, padding and native NaNs. Date/data/body/correction errors
    /// propagate; no chart perspective or five-field dictionary is substituted.
    /// Date, body and flags are converted once to typed scalars. The existing
    /// native metadata supplies Earth/ECL_NUT without acquiring a data image;
    /// nondegenerate requests retain native domain/data/calculation errors.
    #[pyo3(signature = (**request))]
    fn pheno_ut<'py>(
        &self,
        py: Python<'py>,
        request: Option<&Bound<'py, PyDict>>,
    ) -> PyResult<Bound<'py, PyTuple>> {
        let NativePhenomenaRequest {
            julian_day,
            body,
            flags,
            topo,
            sidereal_mode,
            custom_ayanamsa_t0,
            custom_ayanamsa_ayan_t0,
        } = NativePhenomenaRequest::extract(py, request, true)?;
        let sidereal_mode = sidereal_mode.as_str();
        if matches!(body, 14 | -1) {
            let values = LibEphemerisBackend::degenerate_phenomena(body)
                .expect("Earth/ECL_NUT native degenerate dispatch");
            return native_phenomena_tuple(py, values);
        }
        let mode = if flags & 65536 != 0 {
            Some(ayanamsa_mode_params(
                sidereal_mode,
                custom_ayanamsa_t0,
                custom_ayanamsa_ayan_t0,
            )?)
        } else {
            None
        };
        let (_, values) = self
            .backend
            .pheno_ut_raw(julian_day, body, flags, mode, topo)
            .map_err(|error| native_error(error, &[]))?;
        native_phenomena_tuple(py, values)
    }

    /// Compute planetary phenomena (`pheno_ut`-equivalent).
    ///
    /// Units: `julian_day` is UT days; angles/diameter are degrees, `phase`
    /// is the illuminated fraction in `[0, 1]`. `body` is the native body
    /// number (Sun 0, Moon 1, ...); see [`phenomena_dict`] for validation,
    /// errors and limitations. Phenomena are geocentric apparent quantities,
    /// so no zodiac/perspective arguments are accepted.
    #[pyo3(signature = (julian_day, body))]
    fn phenomena<'py>(
        &self,
        py: Python<'py>,
        julian_day: f64,
        body: i32,
    ) -> PyResult<Bound<'py, PyDict>> {
        phenomena_dict(py, &self.backend, julian_day, body)
    }

    /// Compute nodes/apsides (`nod_aps_ut`-equivalent).
    ///
    /// Units: `julian_day` is UT days; all four longitudes are tropical
    /// ecliptic degrees in `[0, 360)`. `body` is the native body number
    /// (Moon 1 through Pluto 9; the Sun has no geocentric nodes); `method`
    /// is `"mean"` or `"osculating"`; see [`nodes_dict`] for validation,
    /// errors and limitations. Nodes are always served tropically, so no
    /// zodiac/perspective arguments are accepted.
    #[pyo3(signature = (julian_day, body, method="mean"))]
    fn nodes<'py>(
        &self,
        py: Python<'py>,
        julian_day: f64,
        body: i32,
        method: &str,
    ) -> PyResult<Bound<'py, PyDict>> {
        nodes_dict(py, &self.backend, julian_day, body, method)
    }

    /// Read a raw solar crossing directly from the native UT search.
    ///
    /// Target degrees, seed UT Julian days, integer flags default2 and a
    /// backward boolean enter the owned context unchanged. Return the actual
    /// UT float; propagate native domain/frame/coverage/advisory errors without
    /// Python geometry or TT conversion. Source binding and radians belong to
    /// the public facade; numerical compatibility needs separate evidence.
    #[pyo3(signature = (x2cross, tjdut, flags=2, backwards=false))]
    fn solcross_ut(&self, x2cross: f64, tjdut: f64, flags: i32, backwards: bool) -> PyResult<f64> {
        self.backend
            .solcross_ut_raw(x2cross, tjdut, flags, backwards)
            .map_err(super::errors::native_solar_crossing_error)
    }

    /// Read a raw lunar crossing directly from the native UT search.
    ///
    /// Target degrees, seed UT Julian days, integer flags default2 and a
    /// backward boolean enter the owned context unchanged. Return the actual
    /// UT float; propagate native domain/frame/coverage/advisory errors without
    /// Python geometry or TT conversion. Source binding and radians belong to
    /// the public facade; numerical compatibility needs separate evidence.
    #[pyo3(signature = (x2cross, tjdut, flags=2, backwards=false))]
    fn mooncross_ut(&self, x2cross: f64, tjdut: f64, flags: i32, backwards: bool) -> PyResult<f64> {
        self.backend
            .mooncross_ut_raw(x2cross, tjdut, flags, backwards)
            .map_err(super::errors::native_lunar_crossing_error)
    }

    /// Read a raw lunar-node crossing from the selected native clock/search path.
    ///
    /// Seed UT Julian days, integer flags default2 and a
    /// backward boolean select the owned context. Forward searches use native
    /// UT1-to-TT conversion, the TT getter and native TT-to-UT1 conversion;
    /// backward searches retain the native directional UT getter. Return the actual
    /// (UT day, longitude degrees, latitude degrees) tuple, without zeroing its
    /// last word; propagate native domain/frame/coverage/advisory errors without
    /// Python geometry or caller clock inversion. Source binding belongs to the
    /// public facade; angular shapes require native support, and numerical
    /// compatibility needs separate evidence.
    #[pyo3(signature = (tjdut, flags=2, backwards=false))]
    fn mooncross_node_ut(
        &self,
        tjdut: f64,
        flags: i32,
        backwards: bool,
    ) -> PyResult<(f64, f64, f64)> {
        self.backend
            .mooncross_node_ut_raw(tjdut, flags, backwards)
            .map_err(super::errors::native_node_crossing_error)
    }

    /// Read an actual raw heliocentric UT crossing in either native direction.
    ///
    /// Native body ID, degree target, UT seed, flags default2 and backwards
    /// defaultFalse enter the selected owner. Return its native UT-day float;
    /// domain/data/body/frame/convergence/advisory errors remain explicit.
    /// Original selected-source semantics and context remain; no Python
    /// search, TT conversion or inferred coordinate/result is introduced.
    #[pyo3(signature = (planet, x2cross, tjdut, flags=2, backwards=false))]
    fn helio_cross_ut(
        &self,
        planet: i32,
        x2cross: f64,
        tjdut: f64,
        flags: i32,
        backwards: bool,
    ) -> PyResult<f64> {
        self.backend
            .helio_cross_ut_raw(planet, x2cross, tjdut, flags, backwards)
            .map_err(super::errors::native_helio_crossing_error)
    }

    /// Read a complete native lunar-node TT crossing tuple.
    ///
    /// TT seed and flags default2 enter the selected native owner. LEB direction
    /// defaults forward and accepts backward; C is forward-only. Return actual
    /// (TT day, longitude, latitude), ordinary angles degrees and original
    /// native flags/shape retained. Context/body/date/frame/search/advisory and
    /// source failures stay explicit; no clock conversion or coordinate zeroing
    /// is introduced, and C configuration/read acquisitions remain separate.
    #[pyo3(signature = (tjdet, flags=2, backwards=false))]
    fn mooncross_node(&self, tjdet: f64, flags: i32, backwards: bool) -> PyResult<(f64, f64, f64)> {
        self.backend
            .mooncross_node_tt_raw(tjdet, flags, backwards)
            .map_err(super::errors::native_node_crossing_error)
    }

    /// Read an actual raw heliocentric TT crossing in either native direction.
    ///
    /// Native body ID, degree target, TT seed, flags default2 and backwards
    /// defaultFalse enter the selected owner. Return its native TT-day float;
    /// domain/data/body/frame/convergence/advisory errors remain explicit.
    /// Original selected-source semantics and context remain; no Python
    /// search, TT conversion or inferred coordinate/result is introduced.
    #[pyo3(signature = (planet, x2cross, tjdet, flags=2, backwards=false))]
    fn helio_cross(
        &self,
        planet: i32,
        x2cross: f64,
        tjdet: f64,
        flags: i32,
        backwards: bool,
    ) -> PyResult<f64> {
        self.backend
            .helio_cross_tt_raw(planet, x2cross, tjdet, flags, backwards)
            .map_err(super::errors::native_helio_crossing_error)
    }

    /// Read an actual raw solar crossing with direct native TT evaluation.
    ///
    /// Target degrees, seed/result TT Julian days and flags default2 retain
    /// the owned source/configuration. LEB admits backward direction; C stays
    /// forward-only. Native data/date/frame/convergence/advisory errors stay
    /// explicit. No TT reaches a UT getter, clock inversion or Python solver.
    #[pyo3(signature = (x2cross, tjdet, flags=2, backwards=false))]
    fn solcross(&self, x2cross: f64, tjdet: f64, flags: i32, backwards: bool) -> PyResult<f64> {
        self.backend
            .solcross_tt_raw(x2cross, tjdet, flags, backwards)
            .map_err(super::errors::native_solar_crossing_error)
    }

    /// Read an actual raw lunar crossing with direct native TT evaluation.
    ///
    /// Target degrees, seed/result TT Julian days and flags default2 retain
    /// the owned source/configuration. LEB admits backward direction; C stays
    /// forward-only. Native data/date/frame/convergence/advisory errors stay
    /// explicit. No TT reaches a UT getter, clock inversion or Python solver.
    #[pyo3(signature = (x2cross, tjdet, flags=2, backwards=false))]
    fn mooncross(&self, x2cross: f64, tjdet: f64, flags: i32, backwards: bool) -> PyResult<f64> {
        self.backend
            .mooncross_tt_raw(x2cross, tjdet, flags, backwards)
            .map_err(super::errors::native_lunar_crossing_error)
    }

    /// Compute the next solar-longitude crossing (`solcross_ut`-equivalent).
    ///
    /// Units: `julian_day` is UT days; `target_longitude` is ecliptic
    /// degrees in the request zodiac; the answer is the next crossing
    /// Julian Day (UT) strictly after the seed. See
    /// [`solar_crossing_jd`] for defaults, errors and limitations. The
    /// search is forward-only; sealed-serving frame refusals surface
    /// unchanged for the factory bisection fallback.
    #[pyo3(signature = (**request))]
    fn solar_crossing<'py>(
        &self,
        py: Python<'py>,
        request: Option<&Bound<'py, PyDict>>,
    ) -> PyResult<f64> {
        let arguments = SessionCrossingArguments::longitude(py, request)?;
        solar_crossing_jd(
            &self.backend,
            arguments.julian_day,
            arguments.target_longitude,
            arguments.frame(),
        )
    }

    /// Compute the next lunar-longitude crossing (`mooncross_ut`-equivalent).
    ///
    /// Units: `julian_day` is UT days; `target_longitude` is ecliptic
    /// degrees in the request zodiac; the answer is the next crossing
    /// Julian Day (UT) strictly after the seed. See [`lunar_crossing_jd`]
    /// for defaults, errors and limitations. Forward-only.
    #[pyo3(signature = (**request))]
    fn lunar_crossing<'py>(
        &self,
        py: Python<'py>,
        request: Option<&Bound<'py, PyDict>>,
    ) -> PyResult<f64> {
        let arguments = SessionCrossingArguments::longitude(py, request)?;
        lunar_crossing_jd(
            &self.backend,
            arguments.julian_day,
            arguments.target_longitude,
            arguments.frame(),
        )
    }

    /// Compute the next lunar-node crossing (`mooncross_node_ut`-equivalent).
    ///
    /// Units: `julian_day` is the UT seed; the answer dict carries the
    /// crossing `julian_day` (UT) plus the Moon's ecliptic longitude/latitude
    /// there. See [`lunar_node_crossing_dict`] for validation, errors and
    /// limitations. Zodiac-independent: the open session block steers
    /// nothing. Forward-only.
    #[pyo3(signature = (julian_day,))]
    fn lunar_node_crossing<'py>(
        &self,
        py: Python<'py>,
        julian_day: f64,
    ) -> PyResult<Bound<'py, PyDict>> {
        lunar_node_crossing_dict(py, &self.backend, julian_day)
    }

    /// Compute the next heliocentric-longitude crossing (`helio_cross_ut`-equivalent).
    ///
    /// Units: `julian_day` is UT days; `body` is the native body number;
    /// `target_longitude` is heliocentric ecliptic degrees in the request
    /// zodiac; the answer is the next crossing Julian Day (UT) strictly
    /// after the seed. See [`heliocentric_crossing_jd`] for defaults,
    /// errors and limitations. Forward-only; sealed-serving frame refusals
    /// surface unchanged for the factory bisection fallback.
    #[pyo3(signature = (**request))]
    fn heliocentric_crossing<'py>(
        &self,
        py: Python<'py>,
        request: Option<&Bound<'py, PyDict>>,
    ) -> PyResult<f64> {
        let (arguments, body) = SessionCrossingArguments::heliocentric(py, request)?;
        heliocentric_crossing_jd(
            &self.backend,
            arguments.julian_day,
            body,
            arguments.target_longitude,
            arguments.frame(),
        )
    }

    /// Compute the next rise/set pair and optionally its combined meridian transit.
    ///
    /// `include_transit=true` retains the legacy combined search/error behavior;
    /// false never invokes transit, keeping its result None for caller separation.
    ///
    /// Units: `julian_day` is UT days; `body` is the native body number;
    /// `latitude`/`longitude` are degrees north/east; each answer is a UT
    /// Julian Day strictly after the seed, or `None` for circumpolar
    /// geometry. See [`rise_set_dict`] for validation, errors and
    /// limitations. The open session block steers nothing.
    #[pyo3(signature = (julian_day, body, latitude, longitude, *, include_transit=true))]
    fn rise_set<'py>(
        &self,
        py: Python<'py>,
        julian_day: f64,
        body: i32,
        latitude: f64,
        longitude: f64,
        include_transit: bool,
    ) -> PyResult<Bound<'py, PyDict>> {
        rise_set_dict(
            py,
            &self.backend,
            julian_day,
            body,
            latitude,
            longitude,
            include_transit,
        )
    }

    /// Search only the next upper-meridian transit; no rise/set acquisition.
    ///
    /// UT days, native body number and sea-level north/east degrees; None is
    /// no event. See [`meridian_transit_value`] for method, domain and failures.
    #[pyo3(signature = (julian_day, body, latitude, longitude))]
    fn meridian_transit(
        &self,
        julian_day: f64,
        body: i32,
        latitude: f64,
        longitude: f64,
    ) -> PyResult<Option<f64>> {
        meridian_transit_value(&self.backend, julian_day, body, latitude, longitude)
    }

    /// Read physical equatorial coordinates of a directly mapped body.
    ///
    /// UT days, RA/declination degrees and observer height meters. One
    /// acquisition preserves perspective/center, never a zodiac rotation.
    /// See [`super::horizon::equatorial_dict`] for validation and refusals.
    #[pyo3(signature = (julian_day, body, perspective_type="Apparent Geocentric", topo=None))]
    fn equatorial<'py>(
        &self,
        py: Python<'py>,
        julian_day: f64,
        body: i32,
        perspective_type: &str,
        topo: Option<(f64, f64, f64)>,
    ) -> PyResult<Bound<'py, PyDict>> {
        super::horizon::equatorial_dict(py, &self.backend, julian_day, body, perspective_type, topo)
    }

    /// Read the full equatorial state of a directly mapped body.
    ///
    /// UT days, RA/declination degrees, AU distance, per-day rates and
    /// observer height meters. One acquisition preserves
    /// perspective/center, never a zodiac rotation. See
    /// [`super::horizon::equatorial_full_dict`] for validation and refusals.
    #[pyo3(signature = (julian_day, body, perspective_type="Apparent Geocentric", topo=None))]
    fn equatorial_full<'py>(
        &self,
        py: Python<'py>,
        julian_day: f64,
        body: i32,
        perspective_type: &str,
        topo: Option<(f64, f64, f64)>,
    ) -> PyResult<Bound<'py, PyDict>> {
        super::horizon::equatorial_full_dict(
            py,
            &self.backend,
            julian_day,
            body,
            perspective_type,
            topo,
        )
    }

    /// Next geometric Sun twilight crossing after the UT seed, or polar absence.
    ///
    /// `kind` selects civil/nautical/astronomical; `rising` selects dawn.
    /// Observer coordinates are degrees north/east at sea level. Invalid
    /// configuration and backend errors propagate without a retry; callers
    /// bound the result to a civil day. See [`super::horizon::twilight_crossing_jd`].
    fn twilight_crossing(
        &self,
        julian_day: f64,
        kind: &str,
        rising: bool,
        latitude: f64,
        longitude: f64,
    ) -> PyResult<Option<f64>> {
        super::horizon::twilight_crossing_jd(
            &self.backend,
            julian_day,
            kind,
            rising,
            latitude,
            longitude,
        )
    }

    /// True tropical geocentric Sun altitude for observer sect classification.
    ///
    /// UT days, degrees north/east and meters; output unrefracted degrees.
    /// Invalid coordinates and backend gaps remain errors; chart configuration
    /// is irrelevant. See [`super::horizon::sun_altitude_degrees`].
    #[pyo3(signature = (julian_day, latitude, longitude, altitude_m=0.0))]
    fn sun_altitude(
        &self,
        julian_day: f64,
        latitude: f64,
        longitude: f64,
        altitude_m: f64,
    ) -> PyResult<f64> {
        super::horizon::sun_altitude_degrees(
            &self.backend,
            julian_day,
            latitude,
            longitude,
            altitude_m,
        )
    }

    /// Compute Greenwich apparent sidereal time (`sidtime`-equivalent).
    ///
    /// Units: `julian_day` is UT days; the result is hours in `[0, 24)`.
    /// See [`sidereal_time_hours`] for validation, errors and limitations.
    /// Sidereal time depends on no session configuration, so the open
    /// `ephemeris_session` block steers nothing.
    #[pyo3(signature = (julian_day,))]
    fn sidereal_time(&self, julian_day: f64) -> PyResult<f64> {
        sidereal_time_hours(&self.backend, julian_day)
    }

    /// Extended UT ayanamsa with actual returned flags, not a requested echo.
    ///
    /// UT days and optional USER epoch/degree offset use the parsed mode.
    /// The adapter serves SWIEPH/SPEED/SIDEREAL/NONUT combinations and retains actual flags;
    /// model/domain errors and advisories refuse explicitly. See
    /// [`ayanamsa_mode_params`] and the adapter's raw-read contract.
    #[pyo3(signature = (julian_day, flags=0, sidereal_mode="FAGAN_BRADLEY", custom_ayanamsa_t0=None, custom_ayanamsa_ayan_t0=None))]
    fn ayanamsa_ex_ut(
        &self,
        julian_day: f64,
        flags: i32,
        sidereal_mode: &str,
        custom_ayanamsa_t0: Option<f64>,
        custom_ayanamsa_ayan_t0: Option<f64>,
    ) -> PyResult<(i32, f64)> {
        let mode =
            ayanamsa_mode_params(sidereal_mode, custom_ayanamsa_t0, custom_ayanamsa_ayan_t0)?;
        self.backend
            .ayanamsa_ex_ut(julian_day, mode, flags)
            .map_err(|error| native_error(error, &[]))
    }

    /// Read fixed-instant occultation geography through the owned native serving.
    ///
    /// UT JD, integer body or unchanged v1 star query and ephemeris bits enter
    /// one native where/how composition. Return actual flags, ten geographic
    /// degree words and twenty fraction/km/degree/native-tail circumstances.
    /// Quiet status0 retains actual output. Catalogue/clock/provider/geometry
    /// errors propagate; no site, geographic limit or event is inferred.
    #[pyo3(signature = (julian_day, body, flags=2))]
    fn lun_occult_where<'py>(
        &self,
        py: Python<'py>,
        julian_day: f64,
        body: &Bound<'_, PyAny>,
        flags: i32,
    ) -> PyResult<NativeOccultWhereTuple<'py>> {
        let (body, star_name) = gauquelin_body(body)?;
        let value = self
            .backend
            .lun_occult_where_raw(julian_day, body, star_name.as_deref(), flags)
            .map_err(super::errors::native_occultation_error)?;
        native_occult_where_tuple(py, value)
    }

    /// Search a local occultation through the owned native UT serving.
    ///
    /// Integer body or unchanged v1 star query, explicit east/north degree site,
    /// metre altitude, ephemeris bits, direction and single-conjunction control
    /// enter one native owner. Preserve actual type/visibility flags, all ten
    /// UT-day times and twenty fraction/km/degree/native-tail circumstances.
    /// Native zero contacts/continuations and catalogue/site/provider/clock/
    /// search errors remain actual; no geometry or chart observer is inferred.
    #[pyo3(signature = (julian_day, body, geopos, flags=2, backward=false, one_try=false))]
    fn lun_occult_when_loc<'py>(
        slf: PyRef<'py, Self>,
        julian_day: f64,
        body: &Bound<'_, PyAny>,
        geopos: (f64, f64, f64),
        flags: i32,
        backward: bool,
        one_try: bool,
    ) -> PyResult<NativeLocalEventTuple<'py>> {
        let (body, star_name) = gauquelin_body(body)?;
        let py = slf.py();
        let value = slf
            .backend
            .lun_occult_when_loc_raw(
                RawOccultationQuery {
                    julian_day,
                    body,
                    star_name: star_name.as_deref(),
                    flags,
                    backward,
                    one_try,
                },
                geopos,
            )
            .map_err(super::errors::native_occultation_error)?;
        native_local_event_tuple(py, value)
    }

    /// Read the native solar maximum UT day plus global gamma/local separation.
    ///
    /// Approximate UT day, optional east/north degree/metre site and signed day
    /// radius bind one native serving. Preserve both returned floats, global
    /// Earth-radii gamma or local degree separation, including non-positive
    /// interval behavior. Native site/clock/provider errors precede conversion;
    /// this transport adds no search, frame steering, epoch or fallback.
    #[pyo3(signature = (julian_day, geopos=None, search_range=0.125))]
    fn sol_eclipse_max_time(
        &self,
        julian_day: f64,
        geopos: Option<(f64, f64, f64)>,
        search_range: f64,
    ) -> PyResult<(f64, f64)> {
        self.backend
            .sol_eclipse_max_time_raw(julian_day, geopos, search_range)
            .map_err(|error| native_error(error, &[]))
    }

    /// Read full native fixed-instant solar geography and circumstances.
    ///
    /// UT day/ephemeris bits bind one native global shadow/ground-point local
    /// composition. Preserve actual global type, ten degree/reserved geographic
    /// words and twenty fraction/km/degree/Saros/reserved attributes, including
    /// quiet closest-point data. Native clock/provider/geometry errors precede
    /// tuple allocation; this transport adds no site/limit, search, visibility
    /// inference, clipping or fallback.
    #[pyo3(signature = (julian_day, flags=2))]
    fn sol_eclipse_where<'py>(
        &self,
        py: Python<'py>,
        julian_day: f64,
        flags: i32,
    ) -> PyResult<NativeOccultWhereTuple<'py>> {
        let value = self
            .backend
            .sol_eclipse_where_raw(julian_day, flags)
            .map_err(|error| native_error(error, &[]))?;
        native_occult_where_tuple(py, value)
    }

    /// Read central-line totality/annularity duration at a UT maximum.
    ///
    /// The bound native shadow-centre and local C2/C3 contact composition
    /// returns unrounded minutes, including zero for non-central events or
    /// missing contacts. Ephemeris bits steer the native serving; chart/site
    /// state supplies no replacement observer. Date/clock/provider errors
    /// precede transport, which adds no search, rounding, fallback or optional
    /// positivity filter. This is not the global shadow-path duration.
    #[pyo3(signature = (julian_day, flags=2))]
    fn calc_solar_eclipse_duration(&self, julian_day: f64, flags: i32) -> PyResult<f64> {
        self.backend
            .calc_solar_eclipse_duration_raw(julian_day, flags)
            .map_err(|error| native_error(error, &[]))
    }

    /// Read native solar type and twenty circumstances at UT/degree/metre site.
    ///
    /// Preserve actual type/visibility/centrality, quiet/below-horizon zero type
    /// and all magnitude/fraction/km/degree/
    /// Saros/reserved words. Native domain/clock/provider/advisory errors precede
    /// tuple allocation; transport supplies no fraction cap, search or retry.
    #[pyo3(signature = (julian_day, geopos, flags=2))]
    fn sol_eclipse_how<'py>(
        &self,
        py: Python<'py>,
        julian_day: f64,
        geopos: (f64, f64, f64),
        flags: i32,
    ) -> PyResult<(i32, Bound<'py, PyTuple>)> {
        let (status, attrs) = self
            .backend
            .sol_eclipse_how_raw(julian_day, geopos, flags)
            .map_err(|error| native_error(error, &[]))?;
        Ok((status, PyTuple::new(py, attrs)?))
    }

    /// Read native lunar type and twenty circumstances at UT/degree/metre site.
    ///
    /// Preserve actual zero/quiet/below-horizon type and all magnitude/degree/
    /// Saros/reserved words. Native domain/clock/provider/advisory errors precede
    /// tuple allocation; transport supplies no magnitude floor, phase or retry.
    #[pyo3(signature = (julian_day, geopos, flags=2))]
    fn lun_eclipse_how<'py>(
        &self,
        py: Python<'py>,
        julian_day: f64,
        geopos: (f64, f64, f64),
        flags: i32,
    ) -> PyResult<(i32, Bound<'py, PyTuple>)> {
        let (status, attrs) = self
            .backend
            .lun_eclipse_how_raw(julian_day, geopos, flags)
            .map_err(|error| native_error(error, &[]))?;
        Ok((status, PyTuple::new(py, attrs)?))
    }

    /// Search visible lunar contacts at an explicit native degree/metre site.
    ///
    /// UT seed, east longitude/north latitude, metre altitude, flags and
    /// direction enter the selected native owner. Copy actual type/visibility,
    /// full ten UT times (including lunar rise/set) and twenty circumstances.
    /// Native zero/absence, site/frame/clock/provider/search errors propagate;
    /// no phase, altitude or alternate engine is supplied by transport.
    #[pyo3(signature = (julian_day, geopos, flags=2, backward=false))]
    fn lun_eclipse_when_loc<'py>(
        &self,
        py: Python<'py>,
        julian_day: f64,
        geopos: (f64, f64, f64),
        flags: i32,
        backward: bool,
    ) -> PyResult<NativeLocalEventTuple<'py>> {
        let value = self
            .backend
            .lun_eclipse_when_loc_raw(julian_day, geopos, flags, backward)
            .map_err(super::errors::native_eclipse_error)?;
        native_local_event_tuple(py, value)
    }

    /// Search global lunar contacts through the owned native UT serving.
    ///
    /// UT seed, calculation flags, lunar type filter and direction enter the
    /// bound native search. Preserve actual type and ten UT times, including
    /// absent/reserved zero phases. Native filter/flag/clock/provider/search
    /// failures propagate; chart zodiac/observer do not steer lunar geometry,
    /// and transport supplies no contact, fitted date or alternative engine.
    #[pyo3(signature = (julian_day, flags=2, ecltype=0, backward=false))]
    fn lun_eclipse_when(
        &self,
        julian_day: f64,
        flags: i32,
        ecltype: i32,
        backward: bool,
    ) -> PyResult<NativeEventTuple> {
        self.backend
            .lun_eclipse_when_raw(julian_day, flags, ecltype, backward)
            .map(native_event_tuple)
            .map_err(super::errors::native_eclipse_error)
    }

    /// Search local solar contacts/circumstances through the owned native serving.
    ///
    /// UT seed, explicit east/north degree site/metre height, flags and direction
    /// enter one native local search. Preserve actual type/visibility, all ten
    /// UT times and twenty fraction/ratio/km/degree/magnitude/Saros words. Native
    /// zero contacts and horizon re-anchoring remain actual; chart zodiac/global
    /// observer do not replace the site. Site/flag/clock/provider/search errors
    /// propagate without extra contacts, inferred geometry or another engine.
    #[pyo3(signature = (julian_day, geopos, flags=2, backward=false))]
    fn sol_eclipse_when_loc<'py>(
        &self,
        py: Python<'py>,
        julian_day: f64,
        geopos: (f64, f64, f64),
        flags: i32,
        backward: bool,
    ) -> PyResult<NativeLocalEventTuple<'py>> {
        let value = self
            .backend
            .sol_eclipse_when_loc_raw(julian_day, geopos, flags, backward)
            .map_err(super::errors::native_eclipse_error)?;
        native_local_event_tuple(py, value)
    }

    /// Search global solar contacts through the owned native UT serving.
    ///
    /// UT-day seed, calculation flags, raw type mask and direction enter the
    /// bound native solar walk. Preserve actual type/centrality and all ten
    /// UT times, including absent/reserved zero contacts. Native clock/provider/
    /// flag/search errors propagate; chart zodiac/site are independent and
    /// transport derives no contacts or alternative ephemeris.
    #[pyo3(signature = (julian_day, flags=2, ecltype=0, backward=false))]
    fn sol_eclipse_when_glob(
        &self,
        julian_day: f64,
        flags: i32,
        ecltype: i32,
        backward: bool,
    ) -> PyResult<NativeEventTuple> {
        self.backend
            .sol_eclipse_when_glob_raw(julian_day, flags, ecltype, backward)
            .map(native_event_tuple)
            .map_err(super::errors::native_eclipse_error)
    }

    /// Search a global occultation through the owned native UT serving.
    ///
    /// Target integer or v1 star query, ephemeris bits, type filter, direction
    /// and single-conjunction flag enter the adapter unchanged. Preserve actual
    /// status and all ten UT-day words, including zero contact slots and status0
    /// continuation dates. Native catalogue/search/provider failures propagate;
    /// no event, missing contact, mode or observer is inferred by transport.
    #[pyo3(signature = (julian_day, body, flags=2, ecltype=0, backward=false, one_try=false))]
    fn lun_occult_when_glob(
        &self,
        julian_day: f64,
        body: &Bound<'_, PyAny>,
        flags: i32,
        ecltype: i32,
        backward: bool,
        one_try: bool,
    ) -> PyResult<NativeEventTuple> {
        let (body, star_name) = gauquelin_body(body)?;
        self.backend
            .lun_occult_when_glob_raw(
                RawOccultationQuery {
                    julian_day,
                    body,
                    star_name: star_name.as_deref(),
                    flags,
                    backward,
                    one_try,
                },
                ecltype,
            )
            .map(native_event_tuple)
            .map_err(super::errors::native_occultation_error)
    }

    /// Search a raw UT event, preserving actual status and the full ten-word tuple.
    ///
    /// Integer body or unchanged star name, source rsmi selectors/modifiers,
    /// explicit east/north degrees/metre-height site and mbar/C atmosphere go
    /// to this owner's existing native API. Pressure0 estimates from height;
    /// temperature0 remains0 C. Found status0 carries a real UT JD; status-2
    /// is native circumpolar absence with a zero sentinel. Formatting preserves
    /// nine source padding words, without deriving an event or pair dictionary.
    /// Native channel/catalog/geometry/date/search errors propagate; no chart
    /// observer, alternate source or Python astronomy is substituted. Backend
    /// flag/observer-isolation limits remain those documented by the adapter.
    #[pyo3(signature = (**request))]
    fn rise_trans<'py>(
        &self,
        py: Python<'py>,
        request: Option<&Bound<'py, PyDict>>,
    ) -> PyResult<NativeEventTuple> {
        let SessionRiseRequest {
            julian_day,
            body,
            rsmi,
            geopos,
            pressure,
            temperature,
            flags,
        } = SessionRiseRequest::extract(py, request)?;
        let body = &body;
        let (body, star_name) = gauquelin_body(body)?;
        self.backend
            .rise_trans_raw(RawRiseTransitQuery {
                julian_day,
                body,
                star_name: star_name.as_deref(),
                rsmi,
                geopos: [geopos.0, geopos.1, geopos.2],
                pressure,
                temperature,
                flags,
            })
            .map(native_event_tuple)
            .map_err(|error| native_error(error, &[]))
    }

    /// Read one fractional Gauquelin sector using the raw native method.
    ///
    /// UT day, integer body or unchanged star name, method0–5, east/north
    /// degrees/metre height and atmosphere mbar/C enter the selected owner.
    /// Geometric0/1 and real rise/set2–5 retain their own native algorithms;
    /// zero atmosphere uses native defaults. SIDEREAL parses optional mode/
    /// USER JD/degree offset, otherwise inert. Return float [1,37); transport,
    /// missing catalog/data, absent events and native domain failures propagate.
    /// No geometric substitution, guessed event or engine retry is performed.
    #[pyo3(signature = (**request))]
    fn gauquelin_sector<'py>(
        &self,
        py: Python<'py>,
        request: Option<&Bound<'py, PyDict>>,
    ) -> PyResult<f64> {
        let SessionGauquelinRequest {
            julian_day,
            body,
            method,
            geopos,
            pressure,
            temperature,
            flags,
            sidereal_mode,
            custom_ayanamsa_t0,
            custom_ayanamsa_ayan_t0,
        } = SessionGauquelinRequest::extract(py, request)?;
        let body = &body;
        let sidereal_mode = sidereal_mode.as_str();
        let (body, star_name) = gauquelin_body(body)?;
        let mode = if flags & 65536 != 0 {
            Some(ayanamsa_mode_params(
                sidereal_mode,
                custom_ayanamsa_t0,
                custom_ayanamsa_ayan_t0,
            )?)
        } else {
            None
        };
        self.backend
            .gauquelin_sector_raw(
                body,
                star_name.as_deref(),
                GauquelinRequest {
                    day: julian_day,
                    method,
                    observer: [geopos.0, geopos.1, geopos.2],
                    pressure,
                    temperature,
                    flags,
                },
                mode,
            )
            .map_err(|error| native_error(error, &[]))
    }

    /// Read six raw planet-centric words and actual native flags at TT.
    ///
    /// Target/center identifiers and raw flags go to this owner's TT entry.
    /// SIDEREAL parses the supplied mode/USER reference JD/degree offset;
    /// tropical flags ignore those settings. Default words are angular degrees,
    /// AU distance and daily rates; native flags can select equatorial,
    /// Cartesian or radian layouts. Native failures/advisories refuse without
    /// shifting through a UT getter, retflag reconstruction or engine retry.
    #[pyo3(signature = (**request))]
    fn calc_pctr_tt<'py>(
        &self,
        py: Python<'py>,
        request: Option<&Bound<'py, PyDict>>,
    ) -> PyResult<NativePositionTuple> {
        let NativePlanetcentricRequest {
            julian_day,
            body,
            center,
            flags,
            sidereal_mode,
            custom_ayanamsa_t0,
            custom_ayanamsa_ayan_t0,
        } = NativePlanetcentricRequest::extract(py, request)?;
        let sidereal_mode = sidereal_mode.as_str();
        let mode = if flags & 65536 != 0 {
            Some(ayanamsa_mode_params(
                sidereal_mode,
                custom_ayanamsa_t0,
                custom_ayanamsa_ayan_t0,
            )?)
        } else {
            None
        };
        let (values, flags) = self
            .backend
            .calc_pctr_tt(julian_day, body, center, flags, mode)
            .map_err(|error| native_error(error, &[]))?;
        Ok((
            (
                values[0], values[1], values[2], values[3], values[4], values[5],
            ),
            flags,
        ))
    }

    /// Extended TT ayanamsa, retaining actual backend flags and degree offset.
    ///
    /// Parse the mode/USER reference JD/degree offset, then delegate TT days
    /// unchanged to the owned adapter. SWIEPH/SPEED/SIDEREAL/NONUT combinations
    /// serve; NONUT yields mean. Invalid dates/modes/masks, missing anchors
    /// and advisories retain native failures. No binding TT-to-UT conversion;
    /// see [`ayanamsa_mode_params`] and the adapter's TT-read contract.
    #[pyo3(signature = (julian_day, flags=0, sidereal_mode="FAGAN_BRADLEY", custom_ayanamsa_t0=None, custom_ayanamsa_ayan_t0=None))]
    fn ayanamsa_ex_tt(
        &self,
        julian_day: f64,
        flags: i32,
        sidereal_mode: &str,
        custom_ayanamsa_t0: Option<f64>,
        custom_ayanamsa_ayan_t0: Option<f64>,
    ) -> PyResult<(i32, f64)> {
        let mode =
            ayanamsa_mode_params(sidereal_mode, custom_ayanamsa_t0, custom_ayanamsa_ayan_t0)?;
        self.backend
            .ayanamsa_ex_tt(julian_day, mode, flags)
            .map_err(|error| native_error(error, &[]))
    }

    /// Complete raw horizon projection with custom atmospheric settings.
    ///
    /// UT days, east/north degree observer/metre height, mbar pressure and
    /// Celsius temperature feed this owner's native frame/clock. Zero flag
    /// selects ecliptic angles, otherwise equatorial, in degrees; distance
    /// is ignored. Return south-westward azimuth, true and apparent altitude
    /// in degrees. Nonpositive pressure estimates atmosphere at height.
    /// Native numeric/data errors propagate without zodiac steering or retry.
    fn azalt(
        &self,
        julian_day: f64,
        flag: i32,
        geopos: (f64, f64, f64),
        pressure: f64,
        temperature: f64,
        angles: (f64, f64),
    ) -> PyResult<(f64, f64, f64)> {
        let result = self
            .backend
            .azalt(
                julian_day,
                flag,
                [geopos.0, geopos.1, geopos.2],
                pressure,
                temperature,
                [angles.0, angles.1],
            )
            .map_err(|error| native_error(error, &[]))?;
        Ok((result[0], result[1], result[2]))
    }

    /// TT-minus-UT offset in days at a finite UT Julian Day.
    ///
    /// See [`delta_t_days`] for selected-model behavior and errors. This does
    /// not inherit observer/zodiac settings or switch the native clock.
    fn deltat(&self, julian_day: f64) -> PyResult<f64> {
        delta_t_days(&self.backend, julian_day)
    }

    /// Apparent sidereal hours with optional true obliquity/nutation overrides.
    ///
    /// UT days and optional degree-valued angles are validated by the adapter;
    /// missing angles use its own model. See [`custom_sidereal_time_hours`]
    /// for units, error propagation and the bounded result channel.
    #[pyo3(signature = (julian_day, obliquity=None, nutation=None))]
    fn sidereal_time_custom(
        &self,
        julian_day: f64,
        obliquity: Option<f64>,
        nutation: Option<f64>,
    ) -> PyResult<f64> {
        custom_sidereal_time_hours(&self.backend, julian_day, obliquity, nutation)
    }

    /// Compute the true (apparent) obliquity of the ecliptic (ECL_NUT word 0).
    ///
    /// Units: `julian_day` is UT days; the result is degrees (about 23.44).
    /// See [`true_obliquity_degrees`] for validation, errors and
    /// limitations. Obliquity depends on no session configuration, so the
    /// open `ephemeris_session` block steers nothing.
    #[pyo3(signature = (julian_day,))]
    fn true_obliquity(&self, julian_day: f64) -> PyResult<f64> {
        true_obliquity_degrees(&self.backend, julian_day)
    }

    /// Compute the next global solar eclipse (`sol_eclipse_when_glob`-equivalent).
    ///
    /// Units: `julian_day` is the UT seed; the answer dict carries the
    /// maximum `time_maximum_jd` (UT) plus the `kind` label, or `None` when
    /// the backend reports no further eclipse. See [`solar_eclipse_dict`]
    /// for validation, errors and limitations. The open session block
    /// steers nothing. Forward-only, any type.
    #[pyo3(signature = (julian_day,))]
    fn solar_eclipse<'py>(
        &self,
        py: Python<'py>,
        julian_day: f64,
    ) -> PyResult<Option<Bound<'py, PyDict>>> {
        solar_eclipse_dict(py, &self.backend, julian_day)
    }

    /// Compute the next global lunar eclipse (`lun_eclipse_when`-equivalent).
    ///
    /// Units: `julian_day` is the UT seed; the answer dict carries the
    /// maximum `time_maximum_jd` (UT) plus the `kind` label, or `None` when
    /// the backend reports no further eclipse. See [`lunar_eclipse_dict`]
    /// for validation, errors and limitations. The open session block
    /// steers nothing. Forward-only, any type.
    #[pyo3(signature = (julian_day,))]
    fn lunar_eclipse<'py>(
        &self,
        py: Python<'py>,
        julian_day: f64,
    ) -> PyResult<Option<Bound<'py, PyDict>>> {
        lunar_eclipse_dict(py, &self.backend, julian_day)
    }

    /// Compute the next local solar eclipse (`sol_eclipse_when_loc`-equivalent).
    ///
    /// Units: `julian_day` is the UT seed; `latitude`/`longitude` are
    /// degrees north/east at sea level. The answer dict carries the local
    /// maximum plus the `kind` label, diameter `magnitude`, disk-area
    /// `obscuration` and geometric `sun_altitude` in degrees, or `None`
    /// when the backend reports no further visible eclipse. See
    /// [`solar_eclipse_local_dict`] for validation, errors and
    /// limitations. The open session block steers nothing. Forward-only,
    /// any type.
    #[pyo3(signature = (julian_day, latitude, longitude))]
    fn solar_eclipse_local<'py>(
        &self,
        py: Python<'py>,
        julian_day: f64,
        latitude: f64,
        longitude: f64,
    ) -> PyResult<Option<Bound<'py, PyDict>>> {
        solar_eclipse_local_dict(py, &self.backend, julian_day, latitude, longitude)
    }

    /// Compute the next local lunar eclipse (`lun_eclipse_when_loc`-equivalent).
    ///
    /// Units: `julian_day` is the UT seed; `latitude`/`longitude` are
    /// degrees north/east at sea level. The answer dict carries the
    /// observer-anchored maximum plus the `kind` label and the
    /// observer-independent `magnitude_umbral`/`magnitude_penumbral`
    /// pair, or `None` when the backend reports no further visible
    /// eclipse. See [`lunar_eclipse_local_dict`] for validation, errors
    /// and limitations. The open session block steers nothing.
    /// Forward-only, any type.
    #[pyo3(signature = (julian_day, latitude, longitude))]
    fn lunar_eclipse_local<'py>(
        &self,
        py: Python<'py>,
        julian_day: f64,
        latitude: f64,
        longitude: f64,
    ) -> PyResult<Option<Bound<'py, PyDict>>> {
        lunar_eclipse_local_dict(py, &self.backend, julian_day, latitude, longitude)
    }

    /// Evaluate lunar magnitudes at one instant (`lun_eclipse_how`-equivalent).
    ///
    /// Units: `julian_day` is UT days (normally a global lunar maximum);
    /// the answer is the observer-independent `(umbral, penumbral)` pair,
    /// unrounded. See [`lunar_eclipse_magnitudes_tuple`] for validation,
    /// errors and limitations. The open session block steers nothing.
    #[pyo3(signature = (julian_day,))]
    fn lunar_eclipse_magnitudes(&self, julian_day: f64) -> PyResult<(f64, f64)> {
        lunar_eclipse_magnitudes_tuple(&self.backend, julian_day)
    }

    /// Read the catalog Saros series for one solar maximum, if catalogued.
    ///
    /// Units: `julian_day` is the UT solar maximum; the answer is the
    /// positive series number or `None` when uncatalogued/unavailable. See
    /// [`solar_eclipse_saros_opt`] for validation, errors and limitations.
    /// The open session block steers nothing.
    #[pyo3(signature = (julian_day,))]
    fn solar_eclipse_saros(&self, julian_day: f64) -> PyResult<Option<i32>> {
        solar_eclipse_saros_opt(&self.backend, julian_day)
    }

    /// Read the catalog Saros series for one lunar maximum, if catalogued.
    ///
    /// Units: `julian_day` is the UT lunar maximum; the answer is the
    /// positive series number or `None` when uncatalogued/unavailable. See
    /// [`lunar_eclipse_saros_opt`] for validation, errors and limitations.
    /// The open session block steers nothing.
    #[pyo3(signature = (julian_day,))]
    fn lunar_eclipse_saros(&self, julian_day: f64) -> PyResult<Option<i32>> {
        lunar_eclipse_saros_opt(&self.backend, julian_day)
    }

    /// Read the shadow-axis distance at one global solar maximum, if served.
    ///
    /// Units: `julian_day` is the UT global solar maximum; the answer is
    /// Earth radii, unrounded, or `None` when unavailable. Never evaluated
    /// for local results. See [`solar_eclipse_gamma_opt`] for validation,
    /// errors and limitations. The open session block steers nothing.
    #[pyo3(signature = (julian_day,))]
    fn solar_eclipse_gamma(&self, julian_day: f64) -> PyResult<Option<f64>> {
        solar_eclipse_gamma_opt(&self.backend, julian_day)
    }

    /// Read the central-phase duration at one global solar maximum, if served.
    ///
    /// Units: `julian_day` is the UT global solar maximum; the answer is
    /// the local C2-to-C3 duration in minutes, unrounded, or `None` when
    /// unavailable or with no central phase. Never evaluated for local
    /// results. See [`solar_eclipse_duration_opt`] for validation, errors
    /// and limitations. The open session block steers nothing.
    #[pyo3(signature = (julian_day,))]
    fn solar_eclipse_duration_minutes(&self, julian_day: f64) -> PyResult<Option<f64>> {
        solar_eclipse_duration_opt(&self.backend, julian_day)
    }

    /// Compute the next global lunar occultation (`lun_occult_when_glob`-equivalent).
    ///
    /// Units: `julian_day` is the UT seed; `body` is the native body number
    /// (Venus 3, ...); the answer dict carries the maximum `time_maximum_jd`
    /// (UT) plus the source-exact capitalized `kind` label, or `None` when
    /// the backend reports no further occultation. See
    /// [`occultation_global_dict`] for validation, errors and limitations.
    /// The open session block steers nothing. Forward-only, any type.
    #[pyo3(signature = (julian_day, body))]
    fn occultation_global<'py>(
        &self,
        py: Python<'py>,
        julian_day: f64,
        body: i32,
    ) -> PyResult<Option<Bound<'py, PyDict>>> {
        occultation_global_dict(py, &self.backend, julian_day, body)
    }

    /// Compute the next local lunar occultation (`lun_occult_when_loc`-equivalent).
    ///
    /// Units: `julian_day` is the UT seed; `body` is the native body number;
    /// `latitude`/`longitude` are degrees north/east at sea level. The answer
    /// dict carries the local maximum `time_maximum_jd` (UT) plus the
    /// source-exact capitalized `kind` label, or `None` when the backend
    /// reports no further visible occultation. See [`occultation_local_dict`]
    /// for validation, errors and limitations. The open session block steers
    /// nothing. Forward-only, any type.
    #[pyo3(signature = (julian_day, body, latitude, longitude))]
    fn occultation_local<'py>(
        &self,
        py: Python<'py>,
        julian_day: f64,
        body: i32,
        latitude: f64,
        longitude: f64,
    ) -> PyResult<Option<Bound<'py, PyDict>>> {
        occultation_local_dict(py, &self.backend, julian_day, body, latitude, longitude)
    }

    /// Acquire real native Sun/Moon places before source object admission.
    ///
    /// UT/site/atmosphere/viewer units match the full visibility call. This
    /// native admission leg preserves required error priority; it returns no
    /// calculation output and uses the same immutable-image owner as the
    /// complete read. Native lookup/data/clock/model failures propagate.
    #[pyo3(signature = (julian_day, geopos, atmo, observer, flags=2))]
    fn vis_limit_mag_preflight(
        &self,
        julian_day: f64,
        geopos: (f64, f64, f64),
        atmo: (f64, f64, f64, f64),
        observer: Vec<f64>,
        flags: i32,
    ) -> PyResult<()> {
        self.backend
            .vis_limit_mag_preflight(
                julian_day,
                [geopos.0, geopos.1, geopos.2],
                [atmo.0, atmo.1, atmo.2, atmo.3],
                &observer,
                flags,
            )
            .map_err(super::errors::native_star_error)
    }

    /// Copy native float vision status and all ten visibility details unchanged.
    ///
    /// Explicit UT/site/atmosphere/viewer and admitted planet or original v2
    /// star query enter the same native model. Preserve source below-horizon
    /// policy, magnitude/degree units, Moon identity and original typed errors.
    /// Tuple construction follows completed native acquisition; it supplies no
    /// fields, astronomy, policy fallback or stronger isolation guarantee.
    #[pyo3(signature = (**request))]
    fn vis_limit_mag<'py>(
        &self,
        py: Python<'py>,
        request: Option<&Bound<'py, PyDict>>,
    ) -> PyResult<(f64, Bound<'py, PyTuple>)> {
        let SessionVisibilityRequest {
            julian_day,
            name,
            body,
            geopos,
            atmo,
            observer,
            flags,
        } = SessionVisibilityRequest::extract(py, request)?;
        let name = name.as_str();
        let (status, details) = self
            .backend
            .vis_limit_mag_raw(
                julian_day,
                name,
                body,
                RawHeliacalObservation {
                    geopos: [geopos.0, geopos.1, geopos.2],
                    atmosphere: [atmo.0, atmo.1, atmo.2, atmo.3],
                    viewer: &observer,
                },
                flags,
            )
            .map_err(|error| match error {
                kerykeion_core::backend::libephemeris::RawVisibilityError::Public(message) => {
                    crate::convert::ephe::public_error(py, "Error", message)
                }
                kerykeion_core::backend::libephemeris::RawVisibilityError::Star(error) => {
                    super::errors::native_star_error(error)
                }
            })?;
        Ok((status, PyTuple::new(py, details)?))
    }

    /// Read all fifty native heliacal circumstance words at an explicit UT/site.
    ///
    /// Degree/metre site, mbar/Celsius/percent/extinction atmosphere and original
    /// observer controls enter the native geometry/model/window composition.
    /// Copy complete native ordering and sentinels into a tuple only after all
    /// required acquisitions succeed. No field or return identity is inferred;
    /// native source/data/domain errors propagate without another executor.
    #[pyo3(signature = (**request))]
    fn heliacal_pheno_ut<'py>(
        &self,
        py: Python<'py>,
        request: Option<&Bound<'py, PyDict>>,
    ) -> PyResult<Bound<'py, PyTuple>> {
        let SessionRawHeliacalRequest {
            julian_day,
            body_name,
            body,
            event_type,
            geopos,
            atmo,
            observer,
            flags,
        } = SessionRawHeliacalRequest::extract(py, request)?;
        let body_name = body_name.as_str();
        let words = self
            .backend
            .heliacal_pheno_ut_raw(
                julian_day,
                body_name,
                body,
                event_type,
                RawHeliacalObservation {
                    geopos: [geopos.0, geopos.1, geopos.2],
                    atmosphere: [atmo.0, atmo.1, atmo.2, atmo.3],
                    viewer: &observer,
                },
                flags,
            )
            .map_err(|error| match error {
                kerykeion_core::backend::libephemeris::RawHeliacalError::Public(message) => {
                    crate::convert::ephe::public_error(py, "Error", message)
                }
                kerykeion_core::backend::libephemeris::RawHeliacalError::Calculation(error) => {
                    native_error(error, &[])
                }
            })?;
        PyTuple::new(py, words)
    }

    /// Read the native heliacal visibility start, optimum and end as UT days.
    ///
    /// Source-classified body/name, explicit east/north degree/metre site,
    /// mbar/Celsius/humidity-percent/range-or-extinction atmosphere, original
    /// observer words and heliacal controls bind one native search/window.
    /// Preserve all three instants, or native search absence as three policy
    /// zeros. NO_DETAILS retains search time/two policy zeros. Native model/
    /// clock/catalog/provider errors precede this transport; it adds no detail
    /// reconstruction, filtering, search, fallback or chart steering.
    #[pyo3(signature = (**request))]
    fn heliacal_ut<'py>(
        &self,
        py: Python<'py>,
        request: Option<&Bound<'py, PyDict>>,
    ) -> PyResult<(f64, f64, f64)> {
        let SessionRawHeliacalRequest {
            julian_day,
            body_name,
            body,
            event_type,
            geopos,
            atmo,
            observer,
            flags,
        } = SessionRawHeliacalRequest::extract(py, request)?;
        let body_name = body_name.as_str();
        let event = heliacal_event_kind(event_type)?;
        self.backend
            .heliacal_ut_raw(
                julian_day,
                body_name,
                Some(body),
                event,
                HeliacalObservingConditions {
                    observer: HeliacalObserver {
                        longitude: geopos.0,
                        latitude: geopos.1,
                        altitude_m: geopos.2,
                    },
                    atmosphere: HeliacalAtmosphere {
                        pressure_mbar: atmo.0,
                        temperature_c: atmo.1,
                        humidity_pct: atmo.2,
                        extinction: atmo.3,
                    },
                    viewer_words: &observer,
                },
                flags,
            )
            .map(|window| window.unwrap_or((0.0, 0.0, 0.0)))
            .map_err(|error| native_error(error, &[]))
    }

    /// Compute the next heliacal visibility event (`heliacal_ut`-equivalent).
    ///
    /// Units: `julian_day` is the UT seed; `body_name` is the planet or
    /// fixed-star name echoed verbatim; `event_type` is 1 (rising), 2
    /// (setting), 3 (evening first) or 4 (morning last); `latitude`/
    /// `longitude` are degrees north/east and `altitude_m` is metres above
    /// sea level; `atmo`/`observer` default to the source tuples when `None`.
    /// The answer dict carries the visibility-start `julian_day` (UT) plus
    /// the source-exact `event` label, or `None` when the backend reports
    /// no event in its window. See [`heliacal_dict`] for validation,
    /// errors and limitations. The open session block steers nothing.
    /// Forward-only, default search flags.
    #[pyo3(signature = (**request))]
    fn heliacal<'py>(
        &self,
        py: Python<'py>,
        request: Option<&Bound<'py, PyDict>>,
    ) -> PyResult<Option<Bound<'py, PyDict>>> {
        let SessionHeliacalRequest {
            julian_day,
            body_name,
            event_type,
            latitude,
            longitude,
            altitude_m,
            atmo,
            observer,
        } = SessionHeliacalRequest::extract(py, request)?;
        let body_name = body_name.as_str();
        heliacal_dict(
            py,
            &self.backend,
            julian_day,
            body_name,
            event_type,
            kerykeion_core::backend::events::heliacal::HeliacalConditions {
                site: kerykeion_core::backend::HeliacalObserver {
                    latitude,
                    longitude,
                    altitude_m,
                },
                atmosphere: atmo,
                viewer: observer,
            },
        )
    }

    /// Complete raw house/sector arrays, preserving eight angles and speeds.
    ///
    /// Inputs are UT days and geographic degrees; outputs use degrees and
    /// degrees/day. `G` selects 36 sectors, other systems 12 houses. See
    /// [`houses_full_dict`] for parsing, raw polar errors and limitations.
    #[pyo3(signature = (**request))]
    fn houses_full<'py>(
        &self,
        py: Python<'py>,
        request: Option<&Bound<'py, PyDict>>,
    ) -> PyResult<Bound<'py, PyDict>> {
        let arguments = SessionHouseRequest::extract(py, request, false)?;
        houses_full_dict(py, &self.backend, &arguments)
    }

    /// Return two native Sunshine arrays for source-selected zero solar declination.
    ///
    /// Supply UT days, north/east geographic degrees and I/i selector to the
    /// owned native geometry once. Zero declination is an explicit input, not
    /// a computed solar place. Return tuple(cusp tuple, eight-angle tuple) in
    /// degrees, retaining every native word. No rates or public getter are
    /// fabricated. Context/data/polar/domain errors propagate; no frame,
    /// ephemeris image or alternate engine is selected.
    #[pyo3(signature = (julian_day, latitude, longitude, house_system))]
    fn houses_zero_solar_declination<'py>(
        &self,
        py: Python<'py>,
        julian_day: f64,
        latitude: f64,
        longitude: f64,
        house_system: &str,
    ) -> PyResult<Bound<'py, PyTuple>> {
        let system = match house_system {
            "I" => 'I',
            "i" => 'i',
            _ => {
                return Err(pyo3::exceptions::PyValueError::new_err(
                    "zero-declination houses require Sunshine I/i",
                ));
            }
        };
        let (cusps, angles) = self
            .backend
            .tropical_houses_zero_solar_declination(julian_day, latitude, longitude, system)
            .map_err(|error| native_error(error, &[]))?;
        let cusp_tuple = PyTuple::new(py, cusps)?;
        let angle_tuple = PyTuple::new(py, angles)?;
        PyTuple::new(py, [cusp_tuple, angle_tuple])
    }

    /// Compute one house ring with the engine's polar fallback.
    ///
    /// Units: `julian_day` is UT days; `latitude`/`longitude` are degrees
    /// north/east; observer altitude inside `topo` is meters; speeds are
    /// degrees/day. Vocabularies are canonical source spellings; see
    /// [`houses_ring_dict`] for defaults, errors and limitations.
    #[pyo3(signature = (**request))]
    fn houses_ring<'py>(
        &self,
        py: Python<'py>,
        request: Option<&Bound<'py, PyDict>>,
    ) -> PyResult<Bound<'py, PyDict>> {
        let arguments = SessionHouseRequest::extract(py, request, true)?;
        houses_ring_dict(py, &self.backend, &arguments)
    }
}
