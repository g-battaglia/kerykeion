//! Capture-once typed ephemeris ownership and public extension callbacks.
//!
//! The native handle owns the same session used by the compatibility facade.
//! Root types and Python declarations retain their identity here. Publication
//! and per-call capture live in `capture`; `native_identity` recognizes compiled
//! callables without discovering owners through Python private attributes.

use pyo3::types::{PyAnyMethods, PyDict, PyTuple};
use pyo3::{Bound, IntoPyObject, Py, PyAny, PyErr, PyResult, Python, pyclass, pymethods};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use crate::ephe_calendar::angle;

// Existing child tests keep their original owners and root metadata imports.
#[cfg(test)]
use pyo3::types::{PyDictMethods, PyModule, PyModuleMethods, PyStringMethods};

mod arguments;
mod capture;
mod facade;
mod native_identity;
mod optional_methods;

#[cfg(test)]
mod julday_tests;
mod lib_time;
mod time;
pub(crate) use facade::{HouseSystem, public_error};
pub(crate) use time::Clock;
pub(crate) use time::register as register_time;
mod stars;
pub(crate) use stars::{
    StarEntry, experimental_error as experimental_star_error, register as register_stars,
};
mod positions;
pub(crate) use capture::{
    create_handle, published_azalt, published_ephe_path, published_import_configuration,
    published_import_mode, published_sun_altitude,
};
pub(crate) use native_identity::original_native_operation;
pub(crate) use optional_methods::publish as publish_optional_methods;
pub(crate) use positions::{CapturedCleanup, CapturedPositions, CapturedScope};
// Publication internals remain private; unchanged child tests use these paths.
#[cfg(test)]
use capture::{DEFAULT, published_handle};

/// Subject-facing public operations, acquired once at the call boundary.
pub(crate) const SUBJECT_OPERATIONS: &[&str] = &[
    "calc_ut",
    "difdeg2n",
    "calc_pctr",
    "pheno_ut",
    "nod_aps_ut",
    "deltat",
    "sidtime",
    "julday",
    "revjul",
    "houses_ex2",
    "houses_ex",
    "get_ayanamsa_ut",
    "get_ayanamsa_ex_ut",
    "set_sid_mode",
    "sun_altitude",
    "azalt",
    "fixstar_ut",
    "fixstar2_mag",
    "start_tracing",
    "get_trace_results",
    "reset_tracing",
    "gauquelin_sector",
    "solcross_ut",
    "mooncross_ut",
    "helio_cross_ut",
    "mooncross_node_ut",
    "rise_trans",
    "heliacal_ut",
    "sol_eclipse_when_glob",
    "lun_eclipse_when",
    "sol_eclipse_when_loc",
    "lun_eclipse_when_loc",
    "lun_eclipse_how",
    "get_saros_number",
    "sol_eclipse_max_time",
    "calc_solar_eclipse_duration",
    "get_body_coverage",
    "get_planet_name",
    "lun_occult_when_glob",
    "lun_occult_when_loc",
    "set_ephe_path",
];

/// Preserve the facade's public native-engine exception type and message.
pub(crate) fn facade_error(py: Python<'_>, message: impl Into<String>) -> PyErr {
    facade::public_error(py, "Error", message)
}

/// Default ephemeris identity with its actual native owning session.
///
/// Public calls use this Rust-held owner and capture their documented callbacks
/// once at entry. There is no Python namespace or private compatibility owner.
#[pyclass(frozen, dict, subclass, module = "kerykeion._native")]
pub(crate) struct EphemerisHandle {
    owner: Mutex<Option<Py<PyAny>>>,
    state: Mutex<facade::State>,
}

#[pymethods]
impl EphemerisHandle {
    #[cfg_attr(doc, doc = "```text")]
    #[doc = r#"Compute the next global solar eclipse on the selected session.

        Purpose: thirteenth per-call ``ephe`` operation
        (``sol_eclipse_when_glob``-equivalent) — direct callers read the
        next global solar maximum without casting a full subject. Mirrors
        the pinned eclipse-family global search: geocentric, forward, any
        type, with no observer position. The open
        :func:`ephemeris_session` block contributes nothing.

        Method: run exactly one native ``solar_eclipse`` call on the
        selected session. No retry across engines and no synthesized
        instant.

        Units and domain: ``julian_day`` is the UT seed; the answer dict
        carries the maximum ``time_maximum_jd`` (UT) plus the ``kind``
        label (``total``/``hybrid``/``annular``/``partial``/``other``), or
        ``None`` when the backend reports no further eclipse (range edge),
        never zero.

        Errors: non-finite dates fail as ``NativeCalculationError``; use
        of a closed handle raises ``EpheSessionClosedError``; other
        native failures propagate unchanged, never zeroed.

        Limitations: local eclipses, occultation/heliacal searches,
        tracing and non-LEB calculation
        modes stay open; the analytical selection never reads data files,
        so this is not default LibEphemeris parity.
        "#]
    #[cfg_attr(doc, doc = "```")]
    #[pyo3(signature=(julian_day))]
    fn solar_eclipse<'py>(
        &self,
        py: pyo3::Python<'py>,
        julian_day: f64,
    ) -> pyo3::PyResult<Option<pyo3::Bound<'py, pyo3::types::PyDict>>> {
        crate::ephe_optional_typed::solar_eclipse(py, self, julian_day)
    }

    #[cfg_attr(doc, doc = "```text")]
    #[doc = r#"Compute the next global lunar eclipse on the selected session.

        Purpose: fourteenth per-call ``ephe`` operation
        (``lun_eclipse_when``-equivalent) — direct callers read the next
        global lunar maximum without casting a full subject. Validation,
        forward-only any-type search, ``None`` semantics, errors and
        limitations mirror :meth:`solar_eclipse`; the ``kind`` label is
        one of ``total``/``partial``/``penumbral``/``other``. Magnitudes
        stay on the separate ``lunar_eclipse_magnitudes`` capability and
        are not read here.
        "#]
    #[cfg_attr(doc, doc = "```")]
    #[pyo3(signature=(julian_day))]
    fn lunar_eclipse<'py>(
        &self,
        py: pyo3::Python<'py>,
        julian_day: f64,
    ) -> pyo3::PyResult<Option<pyo3::Bound<'py, pyo3::types::PyDict>>> {
        crate::ephe_optional_typed::lunar_eclipse(py, self, julian_day)
    }

    #[cfg_attr(doc, doc = "```text")]
    #[doc = r#"Compute the next solar eclipse visible from the observer.

        Purpose: fifteenth per-call ``ephe`` operation
        (``sol_eclipse_when_loc``-equivalent) — direct callers read the
        next solar maximum visible from (``latitude``, ``longitude``)
        without casting a full subject. Mirrors the pinned eclipse-family
        local search: forward, any type, sea-level observer, maximum
        re-anchored to the site. The observer travels in the explicit
        arguments, so the open :func:`ephemeris_session` block contributes
        nothing.

        Method: run exactly one native ``solar_eclipse_local`` call on
        the selected session. No retry across engines and no synthesized
        instant.

        Units and domain: ``julian_day`` is the UT seed;
        ``latitude``/``longitude`` are degrees north/east; the answer
        dict carries the local maximum ``time_maximum_jd`` (UT), the
        ``kind`` label (``total``/``hybrid``/``annular``/``partial``/
        ``other``), the diameter ``magnitude`` and disk-area
        ``obscuration`` fractions at maximum, and the geometric
        ``sun_altitude`` in degrees — or ``None`` when the backend
        reports no further visible eclipse (range edge), never zero.

        Errors: non-finite dates/coordinates and out-of-range
        coordinates fail as ``NativeCalculationError``; use of a closed
        handle raises ``EpheSessionClosedError``; other native failures
        propagate unchanged, never zeroed.

        Limitations: occultation/heliacal searches, tracing,
        non-LEB calculation modes stay
        open; the analytical selection never reads data files, so this is
        not default LibEphemeris parity.
        "#]
    #[cfg_attr(doc, doc = "```")]
    #[pyo3(signature=(julian_day, latitude, longitude))]
    fn solar_eclipse_local<'py>(
        &self,
        py: pyo3::Python<'py>,
        julian_day: f64,
        latitude: f64,
        longitude: f64,
    ) -> pyo3::PyResult<Option<pyo3::Bound<'py, pyo3::types::PyDict>>> {
        crate::ephe_optional_typed::solar_eclipse_local(py, self, julian_day, latitude, longitude)
    }

    #[cfg_attr(doc, doc = "```text")]
    #[doc = r#"Compute the next lunar eclipse visible from the observer.

        Purpose: sixteenth per-call ``ephe`` operation
        (``lun_eclipse_when_loc``-equivalent) — the maximum is
        re-anchored to moonrise/moonset when the geocentric maximum is
        not visible from (``latitude``, ``longitude``), while the
        magnitudes stay observer-independent. Validation, forward-only
        any-type search, ``None`` semantics, errors and limitations
        mirror :meth:`solar_eclipse_local`; the answer dict carries the
        ``magnitude_umbral``/``magnitude_penumbral`` pair instead of the
        solar disk fractions.
        "#]
    #[cfg_attr(doc, doc = "```")]
    #[pyo3(signature=(julian_day, latitude, longitude))]
    fn lunar_eclipse_local<'py>(
        &self,
        py: pyo3::Python<'py>,
        julian_day: f64,
        latitude: f64,
        longitude: f64,
    ) -> pyo3::PyResult<Option<pyo3::Bound<'py, pyo3::types::PyDict>>> {
        crate::ephe_optional_typed::lunar_eclipse_local(py, self, julian_day, latitude, longitude)
    }

    #[cfg_attr(doc, doc = "```text")]
    #[doc = r#"Evaluate lunar magnitudes at one instant on the selected session.

        Purpose: twentieth per-call ``ephe`` operation
        (``lun_eclipse_how``-equivalent) — direct callers read the
        observer-independent (umbral, penumbral) magnitude pair at a
        global lunar maximum without casting a full subject. Mirrors the
        pinned eclipse-family magnitude enrichment: evaluated at the
        maximum, so a dummy observer is sufficient and the open
        :func:`ephemeris_session` block contributes nothing.

        Method: run exactly one native ``lunar_eclipse_magnitudes``
        call on the selected session. No retry across engines and no
        synthesized values.

        Units and domain: ``julian_day`` is UT days (normally a global
        lunar maximum); the answer is the ``(umbral, penumbral)`` tuple,
        unrounded — callers apply decimal reporting precision.

        Errors: non-finite dates fail as ``NativeCalculationError``; use
        of a closed handle raises ``EpheSessionClosedError``; other
        native failures propagate unchanged, never zeroed.

        Limitations: solar disk fractions stay on the local-solar dict;
        tracing and non-LEB calculation
        modes stay open; the analytical selection never reads data
        files, so this is not default LibEphemeris parity.
        "#]
    #[cfg_attr(doc, doc = "```")]
    #[pyo3(signature=(julian_day))]
    fn lunar_eclipse_magnitudes(
        &self,
        py: pyo3::Python<'_>,
        julian_day: f64,
    ) -> pyo3::PyResult<(f64, f64)> {
        crate::ephe_optional_typed::lunar_eclipse_magnitudes(py, self, julian_day)
    }

    #[cfg_attr(doc, doc = "```text")]
    #[doc = r#"Read the catalog Saros series for one solar maximum, if catalogued.

        Purpose: twenty-first per-call ``ephe`` operation
        (``get_saros_number``-equivalent) — the pinned eclipse family
        keeps the field ``None`` unless a trusted catalog matches, so a
        non-positive or absent answer is "not catalogued", never a
        synthesized series. The open :func:`ephemeris_session` block
        contributes nothing.

        Method: run exactly one native ``solar_eclipse_saros`` call on
        the selected session. No retry across engines and no synthesized
        values.

        Units and domain: ``julian_day`` is the UT solar maximum; the
        answer is the positive series number or ``None``.

        Errors: non-finite dates fail as ``NativeCalculationError``; use
        of a closed handle raises ``EpheSessionClosedError``; catalog /
        provider failures propagate unchanged, never zeroed.

        Limitations: ``inex`` is deliberately never populated (no
        trustworthy source); tracing and
        non-LEB calculation modes stay open.
        "#]
    #[cfg_attr(doc, doc = "```")]
    #[pyo3(signature=(julian_day))]
    fn solar_eclipse_saros(
        &self,
        py: pyo3::Python<'_>,
        julian_day: f64,
    ) -> pyo3::PyResult<Option<i32>> {
        crate::ephe_optional_typed::solar_eclipse_saros(py, self, julian_day)
    }

    #[cfg_attr(doc, doc = "```text")]
    #[doc = r#"Read the catalog Saros series for one lunar maximum, if catalogued.

        Purpose: twenty-second per-call ``ephe`` operation
        (``get_saros_number``-equivalent on the lunar side). Validation,
        ``None`` semantics, errors and limitations mirror
        :meth:`solar_eclipse_saros`; the answer is the positive series
        number for the lunar maximum or ``None``.
        "#]
    #[cfg_attr(doc, doc = "```")]
    #[pyo3(signature=(julian_day))]
    fn lunar_eclipse_saros(
        &self,
        py: pyo3::Python<'_>,
        julian_day: f64,
    ) -> pyo3::PyResult<Option<i32>> {
        crate::ephe_optional_typed::lunar_eclipse_saros(py, self, julian_day)
    }

    #[cfg_attr(doc, doc = "```text")]
    #[doc = r#"Read the shadow-axis distance at one global solar maximum, if served.

        Purpose: twenty-third per-call ``ephe`` operation
        (``sol_eclipse_max_time``-equivalent) — the pinned eclipse
        family reports gamma only where the backend serves it, so
        ``None`` is unavailable, never zero. The open
        :func:`ephemeris_session` block contributes nothing.

        Method: run exactly one native ``solar_eclipse_gamma`` call on
        the selected session. No retry across engines and no synthesized
        values.

        Units and domain: ``julian_day`` is the UT global solar maximum;
        the answer is Earth radii, unrounded — callers apply decimal
        reporting precision. This global property is never evaluated
        for local results.

        Errors: non-finite dates fail as ``NativeCalculationError``; use
        of a closed handle raises ``EpheSessionClosedError``; other
        native failures propagate unchanged, never zeroed.

        Limitations: tracing and non-LEB
        calculation modes stay open.
        "#]
    #[cfg_attr(doc, doc = "```")]
    #[pyo3(signature=(julian_day))]
    fn solar_eclipse_gamma(
        &self,
        py: pyo3::Python<'_>,
        julian_day: f64,
    ) -> pyo3::PyResult<Option<f64>> {
        crate::ephe_optional_typed::solar_eclipse_gamma(py, self, julian_day)
    }

    #[cfg_attr(doc, doc = "```text")]
    #[doc = r#"Read the central-phase duration at one global solar maximum, if served.

        Purpose: twenty-fourth per-call ``ephe`` operation
        (``calc_solar_eclipse_duration``-equivalent) — the local C2-to-C3
        duration at greatest eclipse, not the hours the shadow crosses
        Earth. Validation, ``None`` semantics, errors and limitations
        mirror :meth:`solar_eclipse_gamma`; the answer is minutes,
        unrounded, or ``None`` when unavailable or with no central
        phase. Never evaluated for local results.
        "#]
    #[cfg_attr(doc, doc = "```")]
    #[pyo3(signature=(julian_day))]
    fn solar_eclipse_duration_minutes(
        &self,
        py: pyo3::Python<'_>,
        julian_day: f64,
    ) -> pyo3::PyResult<Option<f64>> {
        crate::ephe_optional_typed::solar_eclipse_duration_minutes(py, self, julian_day)
    }

    #[cfg_attr(doc, doc = "```text")]
    #[doc = r#"Compute the next global lunar occultation on the selected session.

        Purpose: seventeenth per-call ``ephe`` operation
        (``lun_occult_when_glob``-equivalent) — direct callers read the
        next global lunar occultation of ``body`` without casting a full
        subject. Mirrors the pinned occultation-family global search:
        geocentric, forward, any type, with no observer position. The open
        :func:`ephemeris_session` block contributes nothing (the pinned
        factory searches inside an empty session).

        Method: run exactly one native ``occultation_global`` call on the
        selected session. No retry across engines and no synthesized
        instant. ``body`` is the native Swiss number (Venus 3, ...);
        unknown ids fail in the native parser.

        Units and domain: ``julian_day`` is the UT seed; the answer dict
        carries the maximum ``time_maximum_jd`` (UT) plus the
        source-exact capitalized ``kind`` label (``Total``/``Annular``/
        ``Partial``/``Unknown``), or ``None`` when the backend reports no
        further occultation (range edge), never zero.

        Errors: non-finite dates and unknown body ids fail as
        ``NativeCalculationError``; use of a closed handle raises
        ``EpheSessionClosedError``; other native failures propagate
        unchanged, never zeroed.

        Limitations: local occultations are bound next door; heliacal
        searches, tracing and non-LEB
        calculation modes stay open; the analytical selection never reads
        data files, so this is not default LibEphemeris parity.
        "#]
    #[cfg_attr(doc, doc = "```")]
    #[pyo3(signature=(julian_day, body))]
    fn occultation_global<'py>(
        &self,
        py: pyo3::Python<'py>,
        julian_day: f64,
        body: i32,
    ) -> pyo3::PyResult<Option<pyo3::Bound<'py, pyo3::types::PyDict>>> {
        crate::ephe_optional_typed::occultation_global(py, self, julian_day, body)
    }

    #[cfg_attr(doc, doc = "```text")]
    #[doc = r#"Compute the next lunar occultation visible from the observer.

        Purpose: eighteenth per-call ``ephe`` operation
        (``lun_occult_when_loc``-equivalent) — direct callers read the
        next lunar occultation of ``body`` visible from (``latitude``,
        ``longitude``) without casting a full subject. The observer
        travels in the explicit arguments, so the open
        :func:`ephemeris_session` block contributes nothing.

        Method: run exactly one native ``occultation_local`` call on the
        selected session at sea level. No retry across engines and no
        synthesized instant.

        Units and domain: ``julian_day`` is the UT seed; ``body`` is the
        native Swiss number; ``latitude``/``longitude`` are degrees
        north/east; the answer dict carries the local maximum
        ``time_maximum_jd`` (UT) plus the source-exact capitalized
        ``kind`` label, or ``None`` when the backend reports no further
        visible occultation (range edge), never zero.

        Errors: non-finite dates/coordinates, out-of-range coordinates
        and unknown body ids fail as ``NativeCalculationError``; use of a
        closed handle raises ``EpheSessionClosedError``; other native
        failures propagate unchanged, never zeroed.

        Limitations: heliacal searches, tracing, ephemeris-path data
        discovery and non-LEB calculation modes stay open; the analytical
        selection never reads data files, so this is not default
        LibEphemeris parity.
        "#]
    #[cfg_attr(doc, doc = "```")]
    #[pyo3(signature=(julian_day, body, latitude, longitude))]
    fn occultation_local<'py>(
        &self,
        py: pyo3::Python<'py>,
        julian_day: f64,
        body: i32,
        latitude: f64,
        longitude: f64,
    ) -> pyo3::PyResult<Option<pyo3::Bound<'py, pyo3::types::PyDict>>> {
        crate::ephe_optional_typed::occultation_local(
            py, self, julian_day, body, latitude, longitude,
        )
    }

    #[cfg_attr(doc, doc = "```text")]
    #[doc = r#"Read a Saros series from the LibEphemeris catalog.

        Supply a UT Julian day and a case-insensitive solar or lunar kind.
        Solar is the default. Invalid kinds raise ValueError before the day
        is converted to a float. The catalog returns an integer, including its
        negative sentinel if there is no match. The lookup works on a closed
        handle and acquires no data. The method is absent on Swiss.

        Nonfinite dates and SDK arithmetic failures raise native calculation
        errors. A catalog match alone does not establish an eclipse.
        "#]
    #[cfg_attr(doc, doc = "```")]
    #[pyo3(signature=(*args, **kwargs), text_signature="($self, jd_eclipse, eclipse_type='solar')")]
    fn get_saros_number(
        &self,
        args: &Bound<'_, pyo3::types::PyTuple>,
        kwargs: Option<&Bound<'_, pyo3::types::PyDict>>,
    ) -> pyo3::PyResult<i64> {
        crate::ephe_optional_typed::get_saros_number(self, args, kwargs)
    }

    #[cfg_attr(doc, doc = "```text")]
    #[doc = r#"Read a native solar global/local maximum tuple around a UT day.

        Bind required/default inputs, require both latitude and longitude or
        neither, and convert the approximate day and search radius before
        obtaining the native owner. Search radius
        is days, latitude/longitude north/east degrees and altitude metres.
        The global search ignores altitude. Source flags are accepted but
        inert; chart settings do not steer this extension. The selected Swiss
        backend has no optional extension.

        Return maximum UT day plus gamma in Earth radii globally or minimum
        topocentric separation in degrees locally. Positive radii use the
        native 60-iteration/1e-8-day golden search; zero/reversed intervals keep
        the first decision and native objective reads without sorting bounds.
        Missing observer halves and scalar conversion errors precede session
        acquisition. Conversion failures retain the original exception with a
        note naming the operand. A non-finite evaluation raises ValueError for
        the argument rejected by the solver, not necessarily the input day.
        Closed-session, clock, observer and provider failures propagate.
        "#]
    #[cfg_attr(doc, doc = "```")]
    #[pyo3(signature=(*args, **kwargs), text_signature="($self, jd_approx, lat=None, lon=None, altitude=0.0, search_range=0.125, flags=2)")]
    fn sol_eclipse_max_time(
        &self,
        args: &Bound<'_, PyTuple>,
        kwargs: Option<&Bound<'_, PyDict>>,
    ) -> PyResult<(f64, f64)> {
        crate::ephe_optional_typed::sol_eclipse_max_time(self, args, kwargs)
    }

    #[cfg_attr(doc, doc = "```text")]
    #[doc = r#"Read local C2-to-C3 central-phase minutes at a UT solar maximum.

        Convert the required UT day followed by the optional flags, default 2.
        The native shadow-centre and local-contact calculation receives only
        the ephemeris-selection bits.
        Return unrounded minutes; non-central/partial events and missing inner
        contacts return native zero. This is the local duration at greatest
        eclipse, not the global shadow-path span. Stored observer and chart
        zodiac do not steer it; Swiss has no optional duration extension.

        Original flag/date scalar errors and malformed-date warnings precede
        owner acquisition. Closed/clock/provider/native failures propagate.
        No positivity filter, Python astronomy, search or fallback is supplied;
        broader scalar/date/flag and scientific domains need separate evidence.
        "#]
    #[cfg_attr(doc, doc = "```")]
    #[pyo3(signature=(*args, **kwargs), text_signature="($self, jd_max, flags=2)")]
    fn calc_solar_eclipse_duration(
        &self,
        args: &Bound<'_, PyTuple>,
        kwargs: Option<&Bound<'_, PyDict>>,
    ) -> PyResult<f64> {
        crate::ephe_optional_typed::calc_solar_eclipse_duration(self, args, kwargs)
    }

    /// Actual selected native engine version, also available after close.
    #[getter]
    fn __version__(&self, py: Python<'_>) -> PyResult<Option<String>> {
        crate::ephe_star_visibility::version(py, self)
    }

    /// Read one fixed star at a UT Julian day using the selected catalog.
    ///
    /// Frame options inherit the active chart session when omitted. In a
    /// sidereal frame, an empty mode selects Fagan-Bradley. Longitude,
    /// latitude and declination are in degrees, and speed is in degrees per
    /// day. Magnitude may be absent. Invalid options, a missing star or
    /// catalog, and a closed calculation owner raise the corresponding error.
    #[pyo3(signature=(*args, **kwargs), text_signature="($self, julian_day, catalog_name, *, zodiac_type=None, sidereal_mode=None, custom_ayanamsa_t0=None, custom_ayanamsa_ayan_t0=None, perspective_type=None)")]
    fn star<'py>(
        &self,
        args: &Bound<'py, PyTuple>,
        kwargs: Option<&Bound<'py, PyDict>>,
    ) -> PyResult<Bound<'py, pyo3::types::PyDict>> {
        let [
            julian_day,
            catalog_name,
            zodiac_type,
            sidereal_mode,
            custom_ayanamsa_t0,
            custom_ayanamsa_ayan_t0,
            perspective_type,
        ] = arguments::bind(
            args,
            kwargs,
            arguments::method(
                "star",
                &["julian_day", "catalog_name"],
                2,
                arguments::STAR_OPTIONS,
            ),
        )?;
        let julian_day: f64 = julian_day.required()?;
        let catalog_name: String = catalog_name.required()?;
        let zodiac_type: Option<String> = zodiac_type.or(None)?;
        let sidereal_mode: Option<String> = sidereal_mode.or(None)?;
        let custom_ayanamsa_t0: Option<f64> = custom_ayanamsa_t0.or(None)?;
        let custom_ayanamsa_ayan_t0: Option<f64> = custom_ayanamsa_ayan_t0.or(None)?;
        let perspective_type: Option<String> = perspective_type.or(None)?;
        let py = args.py();
        crate::ephe_star_visibility::star(
            py,
            self,
            julian_day,
            catalog_name,
            kerykeion_core::backend::session::configuration::SessionConfiguration {
                zodiac_type,
                sidereal_mode,
                custom_ayanamsa_t0,
                custom_ayanamsa_ayan_t0,
                perspective_type,
                topo: None,
            },
        )
    }

    /// Read ordered native batch slots when the explicitly selected engine supports them.
    #[pyo3(signature = (stars, tjdut, flags=2, *, skip_errors=false))]
    fn batch_fixstars_ut<'py>(
        &self,
        py: Python<'py>,
        stars: &Bound<'py, PyAny>,
        tjdut: f64,
        flags: i32,
        skip_errors: bool,
    ) -> PyResult<Bound<'py, pyo3::types::PyTuple>> {
        crate::ephe_star_visibility::batch(py, self, stars, tjdut, flags, skip_errors)
    }

    /// Read six native position words and actual flags at TT Julian days.
    #[pyo3(signature=(*args, **kwargs), text_signature="($self, tjdet, planet, flags=258)")]
    fn calc(
        &self,
        args: &Bound<'_, pyo3::types::PyTuple>,
        kwargs: Option<&Bound<'_, pyo3::types::PyDict>>,
    ) -> PyResult<crate::session::NativePositionTuple> {
        crate::ephe_positions_typed::call(self, args, kwargs, false)
    }

    /// Read native planet-centred position words at TT Julian days.
    #[pyo3(signature=(*args, **kwargs), text_signature="($self, tjdet, planet, center, flags=258)")]
    fn calc_pctr(
        &self,
        args: &Bound<'_, pyo3::types::PyTuple>,
        kwargs: Option<&Bound<'_, pyo3::types::PyDict>>,
    ) -> PyResult<crate::session::NativePositionTuple> {
        crate::ephe_positions_typed::call(self, args, kwargs, true)
    }

    /// Read the native mean ayanamsa in degrees at UT1 Julian days.
    #[pyo3(signature=(*args, **kwargs), text_signature="($self, tjdut)")]
    fn get_ayanamsa_ut(
        &self,
        args: &Bound<'_, pyo3::types::PyTuple>,
        kwargs: Option<&Bound<'_, pyo3::types::PyDict>>,
    ) -> PyResult<f64> {
        crate::ephe_calendar::sidereal::mean_call(self, args, kwargs, false)
    }

    /// Read the native mean ayanamsa in degrees at TT Julian days.
    #[pyo3(signature=(*args, **kwargs), text_signature="($self, tjdet)")]
    fn get_ayanamsa(
        &self,
        args: &Bound<'_, pyo3::types::PyTuple>,
        kwargs: Option<&Bound<'_, pyo3::types::PyDict>>,
    ) -> PyResult<f64> {
        crate::ephe_calendar::sidereal::mean_call(self, args, kwargs, true)
    }

    /// Read actual native flags and ayanamsa degrees at UT1 Julian days.
    /// LibEphemeris defaults flags to zero.
    #[pyo3(signature=(*args, **kwargs), text_signature="($self, tjdut, flags=0)")]
    fn get_ayanamsa_ex_ut(
        &self,
        args: &Bound<'_, pyo3::types::PyTuple>,
        kwargs: Option<&Bound<'_, pyo3::types::PyDict>>,
    ) -> PyResult<(i32, f64)> {
        crate::ephe_calendar::sidereal::extended_call(self, args, kwargs, false)
    }

    /// Read actual native flags and ayanamsa degrees at TT Julian days.
    /// LibEphemeris defaults flags to zero.
    #[pyo3(signature=(*args, **kwargs), text_signature="($self, tjdet, flags=0)")]
    fn get_ayanamsa_ex(
        &self,
        args: &Bound<'_, pyo3::types::PyTuple>,
        kwargs: Option<&Bound<'_, pyo3::types::PyDict>>,
    ) -> PyResult<(i32, f64)> {
        crate::ephe_calendar::sidereal::extended_call(self, args, kwargs, true)
    }

    /// Read native visual limiting magnitude and all ten native details.
    /// Site is east/north degrees/metres; atmosphere and observer use native
    /// four/six-word units. Native status and calculation failures propagate.
    #[pyo3(signature = (*args, **kwargs), text_signature = "($self, tjdut, geopos, atmo, observer, objname, flags=2)")]
    fn vis_limit_mag<'py>(
        &self,
        py: Python<'py>,
        args: &Bound<'py, PyTuple>,
        kwargs: Option<&Bound<'py, PyDict>>,
    ) -> PyResult<Bound<'py, PyTuple>> {
        crate::ephe_visibility_typed::visibility_call(py, self, args, kwargs)
    }

    /// Start the optional selected owner's trace service and return its token.
    /// Providers without tracing report that it is unavailable.
    fn start_tracing(&self, py: Python<'_>) -> PyResult<u64> {
        crate::ephe_trace_typed::start(py, self)
    }

    /// Return the selected owner's current body/source trace without a new run.
    fn get_trace_results<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, pyo3::types::PyDict>> {
        crate::ephe_trace_typed::snapshot(py, self)
    }

    /// Reset tracing with the original producer token on the same owner.
    fn reset_tracing(&self, py: Python<'_>, token: u64) -> PyResult<bool> {
        crate::ephe_trace_typed::reset(py, self, token)
    }

    /// Read the selected SDK's descriptive label for an integer body ID.
    /// Unknown IDs have an empty label. The read works with a closed session.
    #[pyo3(signature=(*args, **kwargs), text_signature="($self, planet)")]
    fn get_planet_name(
        &self,
        py: Python<'_>,
        args: &Bound<'_, pyo3::types::PyTuple>,
        kwargs: Option<&Bound<'_, pyo3::types::PyDict>>,
    ) -> PyResult<String> {
        let leb = self.facade_is_leb();
        let operand = crate::ephe_calendar::arguments::single_operand(
            args,
            kwargs,
            leb,
            "get_planet_name",
            "planet",
        )?;
        let planet = if leb {
            crate::ephe_calendar::arguments::lib_operand(&operand, "planet")?
        } else {
            crate::session::c_int(&operand)?
        };
        crate::ephe_calendar::names::ephe_planet_name_typed(py, self, planet)
    }

    /// Public native ayanamsa label for the admitted mode identifier.
    #[pyo3(signature=(*args, **kwargs), text_signature="($self, sidmode)")]
    fn get_ayanamsa_name(
        &self,
        args: &Bound<'_, pyo3::types::PyTuple>,
        kwargs: Option<&Bound<'_, pyo3::types::PyDict>>,
    ) -> PyResult<String> {
        let leb = self.facade_is_leb();
        let sidmode = crate::ephe_calendar::arguments::single_operand(
            args,
            kwargs,
            leb,
            "get_ayanamsa_name",
            "sidmode",
        )?;
        let mode = if leb {
            crate::ephe_calendar::arguments::lib_operand(&sidmode, "sidmode")?
        } else {
            crate::session::c_int(&sidmode)?
        };
        crate::ephe_calendar::names::ephe_ayanamsa_name_typed(self, mode)
    }

    /// Release caches only through the actual selected owner's public channel.
    fn release_data_cache(&self, py: Python<'_>) -> PyResult<()> {
        crate::ephe_metadata_typed::release_data_cache(py, self)
    }

    /// Circular midpoint in radians.
    #[pyo3(signature=(*args, **kwargs), text_signature="($self, x, y)")]
    fn rad_midp(
        &self,
        args: &Bound<'_, pyo3::types::PyTuple>,
        kwargs: Option<&Bound<'_, pyo3::types::PyDict>>,
    ) -> PyResult<f64> {
        let engine = angle::engine(self);
        let (first, second) = angle::pair(engine, args, kwargs, "rad_midp", [c"x", c"y"])?;
        crate::session::radian_midpoint(first, second, engine)
    }

    /// Circular midpoint in degrees.
    #[pyo3(signature=(*args, **kwargs), text_signature="($self, x1, x2)")]
    fn deg_midp(
        &self,
        args: &Bound<'_, pyo3::types::PyTuple>,
        kwargs: Option<&Bound<'_, pyo3::types::PyDict>>,
    ) -> PyResult<f64> {
        let engine = angle::engine(self);
        let (first, second) = angle::pair(engine, args, kwargs, "deg_midp", [c"x1", c"x2"])?;
        crate::session::degree_midpoint(first, second, engine)
    }

    /// Positive native degree difference.
    #[pyo3(signature=(*args, **kwargs), text_signature="($self, p1, p2)")]
    fn difdegn(
        &self,
        args: &Bound<'_, pyo3::types::PyTuple>,
        kwargs: Option<&Bound<'_, pyo3::types::PyDict>>,
    ) -> PyResult<f64> {
        let engine = angle::engine(self);
        let (first, second) = angle::pair(engine, args, kwargs, "difdegn", [c"p1", c"p2"])?;
        crate::session::positive_degree_difference(first, second, engine)
    }

    /// Signed native degree difference.
    #[pyo3(signature=(*args, **kwargs), text_signature="($self, p1, p2)")]
    fn difdeg2n(
        &self,
        args: &Bound<'_, pyo3::types::PyTuple>,
        kwargs: Option<&Bound<'_, pyo3::types::PyDict>>,
    ) -> PyResult<f64> {
        let engine = angle::engine(self);
        let (first, second) = angle::pair(engine, args, kwargs, "difdeg2n", [c"p1", c"p2"])?;
        crate::session::signed_degree_difference(first, second, engine)
    }

    /// Signed native radian difference.
    #[pyo3(signature=(*args, **kwargs), text_signature="($self, p1, p2)")]
    fn difrad2n(
        &self,
        args: &Bound<'_, pyo3::types::PyTuple>,
        kwargs: Option<&Bound<'_, pyo3::types::PyDict>>,
    ) -> PyResult<f64> {
        let engine = angle::engine(self);
        let (first, second) = angle::pair(engine, args, kwargs, "difrad2n", [c"p1", c"p2"])?;
        crate::session::signed_radian_difference(first, second, engine)
    }

    /// Normalize an angle in radians.
    #[pyo3(signature=(*args, **kwargs), text_signature="($self, x)")]
    fn radnorm(
        &self,
        args: &Bound<'_, pyo3::types::PyTuple>,
        kwargs: Option<&Bound<'_, pyo3::types::PyDict>>,
    ) -> PyResult<f64> {
        let engine = angle::engine(self);
        let value = angle::scalar(engine, args, kwargs, "radnorm")?;
        crate::session::normalize_radians(value, engine)
    }

    /// Normalize an angle in degrees.
    #[pyo3(signature=(*args, **kwargs), text_signature="($self, x)")]
    fn degnorm(
        &self,
        args: &Bound<'_, pyo3::types::PyTuple>,
        kwargs: Option<&Bound<'_, pyo3::types::PyDict>>,
    ) -> PyResult<f64> {
        let engine = angle::engine(self);
        let value = angle::scalar(engine, args, kwargs, "degnorm")?;
        crate::session::normalize_degrees(value, engine)
    }

    /// Rotate a three-word spherical position by the supplied obliquity.
    #[pyo3(signature=(*args, **kwargs), text_signature="($self, coord, eps)")]
    fn cotrans<'py>(
        &self,
        args: &Bound<'py, pyo3::types::PyTuple>,
        kwargs: Option<&Bound<'py, pyo3::types::PyDict>>,
    ) -> PyResult<(f64, f64, Bound<'py, PyAny>)> {
        crate::ephe_calendar::rotation::ephe_cotrans_typed(self, args, kwargs)
    }
    /// Rotate position and rate words, preserving the selected public layout.
    #[pyo3(signature=(*args, **kwargs), text_signature="($self, coord, eps_or_speed, eps=None)")]
    fn cotrans_sp<'py>(
        &self,
        py: Python<'py>,
        args: &Bound<'py, pyo3::types::PyTuple>,
        kwargs: Option<&Bound<'py, pyo3::types::PyDict>>,
    ) -> PyResult<Bound<'py, PyAny>> {
        crate::ephe_calendar::rotation::ephe_cotrans_sp_typed(py, self, args, kwargs)
    }
    /// Split decimal degrees with a signed 32-bit rounding mask (default zero).
    ///
    /// Return degrees, minutes, seconds, fractional arcseconds and sign or segment
    /// index. `LibEphemeris` rejects NaN with `ValueError` and magnitudes of at least
    /// 2^63 degrees with `OverflowError`, before segment selection.
    #[pyo3(signature = (degree, roundflag = 0))]
    fn split_deg(&self, degree: f64, roundflag: i32) -> PyResult<(i64, i64, i64, f64, i64)> {
        crate::session::split_degrees(self, degree, roundflag)
    }

    /// Retain the raw observer for subsequent calculations on this owner.
    #[pyo3(signature=(*args, **kwargs), text_signature="($self, lon, lat, alt=0.0)")]
    fn set_topo(
        &self,
        args: &Bound<'_, PyTuple>,
        kwargs: Option<&Bound<'_, PyDict>>,
    ) -> PyResult<()> {
        crate::ephe_configuration_typed::set_topo(self, args, kwargs)
    }

    /// Retain the selected raw sidereal mode and USER reference parameters.
    #[pyo3(signature=(*args, **kwargs), text_signature="($self, mode, t0=0.0, ayan_t0=0.0)")]
    fn set_sid_mode(
        &self,
        args: &Bound<'_, PyTuple>,
        kwargs: Option<&Bound<'_, PyDict>>,
    ) -> PyResult<()> {
        crate::ephe_configuration_typed::set_sid_mode(self, args, kwargs)
    }

    /// Read the retained raw mode, optionally with both reference parameters.
    #[pyo3(signature=(full=false))]
    fn get_sid_mode<'py>(&self, py: Python<'py>, full: bool) -> PyResult<Bound<'py, PyAny>> {
        crate::ephe_configuration_typed::get_sid_mode(py, self, full)
    }

    /// Apply an explicit JPL filename through the selected native owner.
    fn set_jpl_file(&self, py: Python<'_>, filename: String) -> PyResult<()> {
        crate::ephe_configuration_typed::set_jpl_file(py, self, filename)
    }

    /// Name of the explicitly selected native engine, including closed handles.
    #[getter]
    fn selected_backend(&self) -> String {
        crate::ephe_metadata_typed::selected_backend(self)
    }

    /// Exception raised for an unavailable sample on the current Lib selection.
    #[getter(EphemerisRangeError)]
    fn ephemeris_range_error<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        crate::ephe_metadata_typed::lib_exception(py, self, "EphemerisRangeError")
    }

    /// Exception raised when the current Lib selection requires a missing SPK.
    #[getter(SPKRequiredError)]
    fn spk_required_error<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        crate::ephe_metadata_typed::lib_exception(py, self, "SPKRequiredError")
    }

    /// Current lifecycle state without opening a selected backend.
    #[getter]
    fn is_closed(&self) -> bool {
        crate::ephe_metadata_typed::is_closed(self)
    }

    /// Effective explicit path or the public entry configuration.
    #[getter]
    fn ephe_path<'py>(
        &self,
        py: Python<'py>,
    ) -> PyResult<Option<Bound<'py, pyo3::types::PyString>>> {
        crate::ephe_metadata_typed::ephe_path(py, self)
    }

    /// Actual calculation-mode metadata or an explicit unsupported-channel error.
    fn get_calc_mode(&self, py: Python<'_>) -> PyResult<String> {
        crate::ephe_metadata_typed::get_calc_mode(py, self)
    }

    /// Set the selected LibEphemeris provider through its native Runtime.
    #[pyo3(signature=(mode))]
    fn set_calc_mode(&self, py: Python<'_>, mode: Option<&str>) -> PyResult<()> {
        crate::ephe_metadata_typed::set_calc_mode(py, self, mode)
    }

    /// Actual selected network policy, with no invented default.
    fn get_network_policy(&self, py: Python<'_>) -> PyResult<String> {
        crate::ephe_metadata_typed::get_network_policy(py, self)
    }

    /// Precision metadata supplied by the selected owner.
    fn get_precision_tier(&self, py: Python<'_>) -> PyResult<String> {
        crate::ephe_metadata_typed::get_precision_tier(py, self)
    }

    /// Project one actual identity query from the selected backend.
    fn data_identity<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, pyo3::types::PyDict>> {
        crate::ephe_metadata_typed::data_identity(py, self)
    }

    /// Expose only the real inventory of a backend that provides the channel.
    fn get_leb_inventory<'py>(
        &self,
        py: Python<'py>,
    ) -> PyResult<Option<Bound<'py, pyo3::types::PyDict>>> {
        crate::ephe_metadata_typed::get_leb_inventory(py, self)
    }

    /// Admit declared coverage primitives and project the selected owner's data.
    fn get_body_coverage<'py>(
        &self,
        py: Python<'py>,
        body_id: &Bound<'py, PyAny>,
        julian_day: &Bound<'py, PyAny>,
    ) -> PyResult<Option<Bound<'py, pyo3::types::PyDict>>> {
        crate::ephe_metadata_typed::get_body_coverage(py, self, body_id, julian_day)
    }

    /// Raw UT rise/transit status and native time words.
    #[pyo3(signature=(*args, **kwargs), text_signature="($self, tjdut, body, rsmi, geopos, atpress=0., attemp=0., flags=2)")]
    fn rise_trans<'py>(
        &self,
        args: &Bound<'py, PyTuple>,
        kwargs: Option<&Bound<'py, PyDict>>,
    ) -> PyResult<Bound<'py, pyo3::types::PyTuple>> {
        let [tjdut, body, rsmi, geopos, atpress, attemp, flags] = arguments::bind(
            args,
            kwargs,
            arguments::method(
                "rise_trans",
                &[
                    "tjdut", "body", "rsmi", "geopos", "atpress", "attemp", "flags",
                ],
                4,
                &[],
            ),
        )?;
        let tjdut: f64 = tjdut.required()?;
        let body: crate::ephe_horizon_typed::Body = body.required()?;
        let rsmi: i32 = rsmi.required()?;
        let geopos: crate::ephe_horizon_typed::Site = geopos.required()?;
        let atpress: f64 = atpress.or(0.)?;
        let attemp: f64 = attemp.or(0.)?;
        let flags: i32 = flags.or(2)?;
        let py = args.py();
        crate::ephe_horizon_typed::rise_trans(
            py,
            self,
            body,
            kerykeion_core::backend::events::rise::Request {
                day: tjdut,
                event: rsmi,
                observer: geopos.0,
                pressure: atpress,
                temperature: attemp,
                flags,
            },
        )
    }

    /// Gauquelin sector from the selected owner and explicit observer.
    #[pyo3(signature=(*args, **kwargs), text_signature="($self, tjdut, body, method, geopos, atpress=0., attemp=0., flags=32770)")]
    fn gauquelin_sector<'py>(
        &self,
        args: &Bound<'py, PyTuple>,
        kwargs: Option<&Bound<'py, PyDict>>,
    ) -> PyResult<f64> {
        let [tjdut, body, method, geopos, atpress, attemp, flags] = arguments::bind(
            args,
            kwargs,
            arguments::method(
                "gauquelin_sector",
                &[
                    "tjdut", "body", "method", "geopos", "atpress", "attemp", "flags",
                ],
                4,
                &[],
            ),
        )?;
        let tjdut: f64 = tjdut.required()?;
        let body: crate::ephe_horizon_typed::Body = body.required()?;
        let method: i32 = method.required()?;
        let geopos: crate::ephe_horizon_typed::Site = geopos.required()?;
        let atpress: f64 = atpress.or(0.)?;
        let attemp: f64 = attemp.or(0.)?;
        let flags: i32 = flags.or(32770)?;
        let py = args.py();
        crate::ephe_horizon_typed::gauquelin_sector(
            py,
            self,
            body,
            kerykeion_core::backend::events::gauquelin::Request {
                day: tjdut,
                method,
                observer: geopos.0,
                pressure: atpress,
                temperature: attemp,
                flags,
            },
        )
    }

    /// Horizontal azimuth, true altitude and apparent altitude in degrees.
    #[pyo3(signature=(*args, **kwargs), text_signature="($self, tjdut, flag, geopos, atpress, attemp, xin)")]
    fn azalt(
        &self,
        args: &Bound<'_, pyo3::types::PyTuple>,
        kwargs: Option<&Bound<'_, pyo3::types::PyDict>>,
    ) -> PyResult<(f64, f64, f64)> {
        crate::ephe_horizon_typed::azalt_call(self, args, kwargs)
    }

    /// Return physical right ascension and declination in degrees.
    ///
    /// `julian_day` is UT1 in days and `body` is an integer ID.
    /// An omitted perspective inherits the active session or defaults to
    /// apparent geocentric. Topocentric uses an explicit or inherited
    /// `(east_longitude, north_latitude, altitude_m)` observer. The selected
    /// owner supplies the physical equator, including in a sidereal session.
    /// Invalid requests, closed owners and native calculation errors propagate.
    #[pyo3(signature=(julian_day, body, *, perspective_type=None, topo=None))]
    fn equatorial<'py>(
        &self,
        py: Python<'py>,
        julian_day: f64,
        body: i32,
        perspective_type: Option<String>,
        topo: Option<(f64, f64, f64)>,
    ) -> PyResult<Bound<'py, pyo3::types::PyDict>> {
        crate::ephe_horizon_typed::equatorial(py, self, julian_day, body, perspective_type, topo)
    }

    /// True solar altitude in degrees for an explicit north/east/metre site.
    #[pyo3(signature=(julian_day, latitude, longitude, altitude_m=0.))]
    fn sun_altitude(
        &self,
        py: Python<'_>,
        julian_day: f64,
        latitude: f64,
        longitude: f64,
        altitude_m: f64,
    ) -> PyResult<f64> {
        crate::ephe_horizon_typed::sun_altitude(
            py, self, julian_day, latitude, longitude, altitude_m,
        )
    }

    /// Next requested twilight crossing, or absence at polar latitudes.
    fn twilight_crossing(
        &self,
        py: Python<'_>,
        julian_day: f64,
        kind: &str,
        rising: bool,
        latitude: f64,
        longitude: f64,
    ) -> PyResult<Option<f64>> {
        crate::ephe_horizon_typed::twilight_crossing(
            py, self, julian_day, kind, rising, latitude, longitude,
        )
    }

    /// Next rise/set pair and optional upper transit for one body.
    #[pyo3(signature=(julian_day, body, latitude, longitude, *, include_transit=true))]
    fn rise_set<'py>(
        &self,
        py: Python<'py>,
        julian_day: f64,
        body: i32,
        latitude: f64,
        longitude: f64,
        include_transit: bool,
    ) -> PyResult<Bound<'py, pyo3::types::PyDict>> {
        crate::ephe_horizon_typed::rise_set(
            py,
            self,
            julian_day,
            body,
            latitude,
            longitude,
            include_transit,
        )
    }

    /// Next upper meridian transit for one physical body and site.
    fn meridian_transit(
        &self,
        py: Python<'_>,
        julian_day: f64,
        body: i32,
        latitude: f64,
        longitude: f64,
    ) -> PyResult<Option<f64>> {
        crate::ephe_horizon_typed::meridian_transit(py, self, julian_day, body, latitude, longitude)
    }

    /// Apply the public path setter to the selected native owner.
    /// LibEphemeris accepts a string or path-like object and retains native
    /// path bytes.
    /// None restores the selected engine's default lookup. The setter returns
    /// None on success and retains changes made while closed for explicit reopen.
    #[pyo3(signature=(*args, **kwargs), text_signature="($self, path=None)")]
    fn set_ephe_path(
        &self,
        args: &Bound<'_, PyTuple>,
        kwargs: Option<&Bound<'_, PyDict>>,
    ) -> PyResult<()> {
        let path = crate::ephe_calendar::path_configuration::path_argument(
            args,
            kwargs,
            self.facade_is_leb(),
        )?;
        let _scope = crate::ephe_session::enter_read(args.py())?;
        self.apply_ephe_path(args.py(), path)?;
        self.state
            .lock()
            .expect("native ephemeris configuration")
            .helper_path = None;
        Ok(())
    }
    /// Return the declared active session without reading a legacy namespace.
    #[getter]
    fn current_config(&self, py: Python<'_>) -> PyResult<Option<Py<PyAny>>> {
        let (options, path) = self.current_position_context_with_path();
        options
            .map(|options| {
                crate::ephe_session::configuration_model(py, &options, path.as_deref())
                    .map(Bound::unbind)
            })
            .transpose()
    }

    /// Reset the calculation frame without closing the selected native image.
    /// Caller replacements are captured by factory scopes as public callbacks.
    fn reset_session(&self) {
        self.reset_position_context();
    }

    #[cfg_attr(doc, doc = "```text")]
    #[doc = r###"Find lunar occultation contacts from a UT Julian Day.

Supply a signed 32-bit body ID or a fixed-star name, calculation flags
(default 2), an eclipse-type mask (default 0) and a search direction
(default forward). For integer directions, bit 0 searches backward
and bit 32768 limits the search to one conjunction. Lib also accepts
the case-insensitive words backward, backwards, true, 1, forward,
forwards, false and 0, with optional surrounding spaces. Empty text
searches forward. Lib treats negative body IDs as the Sun and rejects
the Moon as a target. Both engines receive the original calculation
flags. Swiss also receives the original eclipse-type mask.

Return the native status and ten UT Julian Days. Slots 0–7 hold the
maximum, noon transit, outer contacts, total contacts and central
contacts. The final two slots hold Swiss hybrid transitions and are
reserved by Lib. Zero marks an absent contact. A one-conjunction miss
returns status zero and may put a continuation date in slot 0.

Invalid operands, unsupported event filters, a closed owner, catalog
or data errors and native search failures raise exceptions. The result
does not identify the data source that served the request."###]
    #[cfg_attr(doc, doc = "```")]
    #[pyo3(signature = (*args, **kwargs), text_signature = "($self, tjdut, body, flags=2, ecltype=0, backwards=False)")]
    fn lun_occult_when_glob<'py>(
        &self,
        py: Python<'py>,
        args: &Bound<'py, pyo3::types::PyTuple>,
        kwargs: Option<&Bound<'py, pyo3::types::PyDict>>,
    ) -> PyResult<Bound<'py, pyo3::types::PyTuple>> {
        crate::ephe_occult_typed::global(py, self, args, kwargs)
    }

    #[cfg_attr(doc, doc = "```text")]
    #[doc = r###"Read occultation geography and circumstances at one UT Julian Day.

Supply a signed 32-bit body ID or a fixed-star name and flags (default 2).
Lib defaults an omitted body to the Sun, maps its numbered star IDs
through the native catalog and treats negative IDs as the Sun. Swiss
requires the body. Both reject the Moon as its own target and receive
the original flags. Lib can reject unsupported flag combinations.

Return native status, ten geographic words and twenty circumstances.
Geographic slots 0 and 1 hold east longitude and north latitude in
degrees. Circumstances include magnitude and obscuration fractions,
core width in kilometres, angular values in degrees and available
Saros metadata. Status zero denotes a quiet instant. The native
closest-approach geometry remains available when the SDK supplies it.

The selected owner supplies the data. Invalid operands, a closed owner,
unknown targets and native data or geometry failures raise exceptions."###]
    #[cfg_attr(doc, doc = "```")]
    #[pyo3(signature = (*args, **kwargs), text_signature = "($self, tjdut, body=0, flags=2)")]
    fn lun_occult_where<'py>(
        &self,
        py: Python<'py>,
        args: &Bound<'py, pyo3::types::PyTuple>,
        kwargs: Option<&Bound<'py, pyo3::types::PyDict>>,
    ) -> PyResult<Bound<'py, pyo3::types::PyTuple>> {
        crate::ephe_occult_typed::geography(py, self, args, kwargs)
    }

    #[cfg_attr(doc, doc = "```text")]
    #[doc = r###"Find lunar occultation contacts visible from a site.

Supply a UT Julian Day, a signed 32-bit body ID or fixed-star name and a
site containing east longitude, north latitude and altitude. The angles
are in degrees and the altitude is in metres. The first three numeric
site words define the observer. Flags default to 2. The direction
defaults to forward and accepts the search bits documented by
`lun_occult_when_glob`. Lib also accepts the documented direction words
and numbered star IDs. An empty Lib star query raises `StarNotFoundError`;
use body ID 0 for the Sun. Swiss requires an integer direction. Both
engines receive the original calculation flags.

Return native visibility and type flags, ten UT Julian Days and twenty
circumstances. Time slots 0–6 hold maximum, four contacts and target
rise and set. The final three slots are reserved. The circumstances
include magnitude and obscuration fractions, core width in kilometres,
angular values in degrees and available Saros metadata. A one-conjunction
miss returns status zero and may include a continuation date in slot 0.

A short site raises ValueError with Lib and TypeError with Swiss.
Invalid operands, a closed owner, catalog or data errors and native
search failures raise exceptions. The result does not identify the
data source that served the request."###]
    #[cfg_attr(doc, doc = "```")]
    #[pyo3(signature = (*args, **kwargs), text_signature = "($self, tjdut, body, geopos, flags=2, backwards=False)")]
    fn lun_occult_when_loc<'py>(
        &self,
        py: Python<'py>,
        args: &Bound<'py, pyo3::types::PyTuple>,
        kwargs: Option<&Bound<'py, pyo3::types::PyDict>>,
    ) -> PyResult<Bound<'py, pyo3::types::PyTuple>> {
        crate::ephe_occult_typed::local(py, self, args, kwargs)
    }

    #[cfg_attr(doc, doc = "```text")]
    #[doc = r###"Read native heliacal visibility start, optimum and end as UT days.

Convert arguments in declared order, then validate the event selector
before admitting the target and applying native defaults. Site
words are east/north degrees and metre altitude; atmosphere is mbar,
Celsius, humidity percent and meteorological km/extinction coefficient.
Observer age/Snellen words and flag-controlled optical words retain
missing-word defaults. Native search and margin-window reporting return
the full tuple; NO_DETAILS keeps the search instant and two policy zeros.
Valid no-event returns native policy zeros. Required data/clock/model
failures propagate; original name/event/operand errors remain explicit.
No detail reconstruction, Python astronomy, chart steering or fallback
is supplied; wider domains/flags/science require separate evidence."###]
    #[cfg_attr(doc, doc = "```")]
    #[pyo3(signature = (*args, **kwargs), text_signature = "($self, tjdut, geopos, atmo, observer, objname, eventtype, flags=2)")]
    fn heliacal_ut<'py>(
        &self,
        py: Python<'py>,
        args: &Bound<'py, PyTuple>,
        kwargs: Option<&Bound<'py, PyDict>>,
    ) -> PyResult<Bound<'py, PyTuple>> {
        crate::ephe_heliacal_typed::raw_call(
            py,
            self,
            kerykeion_core::backend::events::heliacal::Operation::Visibility,
            args,
            kwargs,
        )
    }

    #[cfg_attr(doc, doc = "```text")]
    #[doc = r###"Read fifty native heliacal geometry, photometry and window words.

Convert arguments in declared order and resolve the object before
validating the event selector. Site
is east/north degrees/metres and atmosphere mbar/Celsius/percent/km-or-
extinction. Sun and Moon are valid objects. Geometric/apparent altitude,
degree arcs, magnitude, lunar metrics/illumination and UT window words
retain the native fifty-word layout and reserved tail. Required native
failures propagate; optional photometry and absent-time sentinels remain
source policy. Optional Swiss returns its initialized fifty-word buffer.
No Python astronomy, inferred padding, chart steering or fallback is
supplied; wider scalar/flag/scientific domains require separate proof."###]
    #[cfg_attr(doc, doc = "```")]
    #[pyo3(signature = (*args, **kwargs), text_signature = "($self, tjdut, geopos, atmo, observer, objname, eventtype, flags=2)")]
    fn heliacal_pheno_ut<'py>(
        &self,
        py: Python<'py>,
        args: &Bound<'py, PyTuple>,
        kwargs: Option<&Bound<'py, PyDict>>,
    ) -> PyResult<Bound<'py, PyTuple>> {
        crate::ephe_heliacal_typed::raw_call(
            py,
            self,
            kerykeion_core::backend::events::heliacal::Operation::Phenomena,
            args,
            kwargs,
        )
    }

    #[cfg_attr(doc, doc = "```text")]
    #[doc = r###"Compute the next heliacal visibility event on the selected session.

Purpose: nineteenth per-call ``ephe`` operation
(``heliacal_ut``-equivalent) — direct callers read the next
first/last visibility of ``body_name`` for the observer without
casting a full subject. Mirrors the pinned heliacal-family search:
forward, default flags, verbatim planet/fixed-star name, explicit
observer with source-default atmosphere/viewer tuples. The
observer travels in the explicit arguments, so the open
:func:`ephemeris_session` block contributes nothing.

Method: validate the seed/body/event/observer/atmosphere/viewer
shapes, then run exactly one native ``heliacal`` call on the
selected session. No retry across engines and no synthesized
instant. ``event_type`` is 1 (rising), 2 (setting), 3 (evening
first) or 4 (morning last); the factory-level inner/outer-planet
restriction lives above this boundary.

Units and domain: ``julian_day`` is the UT seed; ``latitude``/
``longitude`` are degrees north/east and ``altitude_m`` is metres
above sea level (source ``geopos`` longitude-first order);
``atmo`` is ``(pressure_mbar, temperature_c, humidity_pct,
extinction)`` and ``observer`` is ``(age, snellen, binocular,
magnification, aperture_mm, transmission)``, both defaulting to
the source tuples when ``None``. The answer dict carries the
visibility-start ``julian_day`` (UT) plus the source-exact
``event`` label (``heliacal_rising``/``heliacal_setting``/
``evening_first``/``morning_last``), or ``None`` when the
backend reports no event in its window (never zero: the source
``result_jd <= 0.0`` guard is enforced in the adapters).

Errors: non-finite dates/coordinates/parameters, blank bodies,
unknown event types and out-of-range coordinates fail as
``NativeCalculationError``; use of a closed handle raises
``EpheSessionClosedError``; backend range/data failures
propagate unchanged, never zeroed.

Limitations: tracing and non-LEB
calculation modes stay open; the analytical selection never reads
data files, so this is not default LibEphemeris parity."###]
    #[cfg_attr(doc, doc = "```")]
    #[pyo3(signature=(*args, **kwargs), text_signature="($self, julian_day, body_name, event_type, latitude, longitude, altitude_m=0.0, atmo=None, observer=None)")]
    fn heliacal<'py>(
        &self,
        args: &Bound<'py, PyTuple>,
        kwargs: Option<&Bound<'py, PyDict>>,
    ) -> PyResult<Option<Bound<'py, pyo3::types::PyDict>>> {
        let [
            julian_day,
            body_name,
            event_type,
            latitude,
            longitude,
            altitude_m,
            atmo,
            observer,
        ] = arguments::bind(
            args,
            kwargs,
            arguments::method(
                "heliacal",
                &[
                    "julian_day",
                    "body_name",
                    "event_type",
                    "latitude",
                    "longitude",
                    "altitude_m",
                    "atmo",
                    "observer",
                ],
                5,
                &[],
            ),
        )?;
        let julian_day: f64 = julian_day.required()?;
        let body_name: String = body_name.required()?;
        let event_type: i32 = event_type.required()?;
        let latitude: f64 = latitude.required()?;
        let longitude: f64 = longitude.required()?;
        let altitude_m: f64 = altitude_m.or(0.0)?;
        let atmo: Option<crate::ephe_heliacal_typed::Parameters> = atmo.or(None)?;
        let observer: Option<crate::ephe_heliacal_typed::Parameters> = observer.or(None)?;
        let py = args.py();
        crate::ephe_heliacal_typed::next(
            py,
            self,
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

    #[cfg_attr(doc, doc = "```text")]
    #[doc = r###"Find global solar contacts through the selected native owner.

Supply a UT Julian Day, calculation flags (default 2), eclipse type
mask (default 0) and direction (default forward). The Lib owner strips
ONE_TRY (32768) and rejects impossible central-partial or noncentral-hybrid
masks. The Swiss owner forwards the flags and type mask to the SDK. Both
accept bool/integer direction by truthiness. Lib also accepts the words
backward/backwards/true/1 or forward/forwards/false/0/empty, ignoring case
and surrounding whitespace. Invalid directions raise TypeError. Mask 0
accepts any eclipse; other masks constrain type or centrality. Other calculation bits are retained
and unsupported native frames fail explicitly. Chart zodiac/site do
not steer global geometry; there is no single-conjunction solar mode.

Return actual type/centrality flags and ten float UT Julian Days:
maximum, central apparent noon, Earth-wide outer begin/end, total/
annular begin/end, central-line begin/end and hybrid transitions.
Absent/reserved contacts remain native zeros. These are global instants,
not observer contacts. Direction/operand/filter, closed owner, native
flag/clock/provider/coverage/search errors propagate; no fitted time,
guessed contact, alternate engine or Python astronomy is used. Finite
comparisons do not establish full numerical/scientific acceptance.
Swiss backend-failure records with this actual C operation diagnostic
become the public Error with its original diagnostic and API prefix;
other native errors/advisories remain unchanged. Translation occurs
outside the catch so no transport cause/context is appended."###]
    #[cfg_attr(doc, doc = "```")]
    #[pyo3(signature=(*args, **kwargs), text_signature="($self, tjdut, flags=2, ecltype=0, backwards=False)")]
    fn sol_eclipse_when_glob<'py>(
        &self,
        py: Python<'py>,
        args: &Bound<'py, pyo3::types::PyTuple>,
        kwargs: Option<&Bound<'py, pyo3::types::PyDict>>,
    ) -> PyResult<Bound<'py, PyAny>> {
        crate::ephe_eclipses_typed::global(
            py,
            self,
            kerykeion_core::backend::lunar::Body::Solar,
            args,
            kwargs,
        )
    }

    #[cfg_attr(doc, doc = "```text")]
    #[doc = r###"Find a visible local solar eclipse with complete native output.

Supply a UT Julian Day and a site with east longitude and north latitude
in degrees and altitude in metres. The first three site values set the
observer. A short site raises ValueError with Lib and TypeError with Swiss.
Flags default to 2 and direction defaults to forward. Lib strips
ONE_TRY (32768) and accepts the direction words of sol_eclipse_when_glob. Swiss
forwards the original flags and accepts bool/integer direction. The
explicit observer drives geometry independently of chart settings.

Return actual type/visibility flags, ten float UT Julian Days (local
maximum or horizon crossing, contacts1–4, rise/set, three reserved zeros)
and twenty native circumstances: diameter/disc fractions, diameter ratio,
core width km, azimuth/altitudes/separation degrees and magnitude/Saros/
reserved tail. Solar fractions retain each source's real values without
the occultation-only ceiling. Swiss's three reserved time words are
source format zeros, not extra contacts. Original scalar/site/direction,
closed-owner, native flag/clock/provider/search failures propagate. No
inferred visibility/contact, fitted attribute, alternate provider or
Python astronomy is used; broader fallback/scientific acceptance stays
open."###]
    #[cfg_attr(doc, doc = "```")]
    #[pyo3(signature = (*args, **kwargs), text_signature = "($self, tjdut, geopos, flags=2, backwards=False)")]
    fn sol_eclipse_when_loc<'py>(
        &self,
        py: Python<'py>,
        args: &Bound<'py, pyo3::types::PyTuple>,
        kwargs: Option<&Bound<'py, pyo3::types::PyDict>>,
    ) -> PyResult<Bound<'py, PyAny>> {
        crate::ephe_eclipses_typed::observer(
            py,
            self,
            kerykeion_core::backend::lunar::Body::Solar,
            true,
            args,
            kwargs,
        )
    }

    #[cfg_attr(doc, doc = "```text")]
    #[doc = r###"Read complete solar geography/circumstances at one UT Julian Day.

Supply a UT Julian Day and calculation flags (default 2). Lib keeps
the three ephemeris selection bits. Swiss forwards the original flags
and supplies the complete geography buffer. Both return global type
and centrality, ten geographic words (east/north degrees and native
reserved fields), and twenty attributes (fractions, ratio, ground-core
width in kilometres, angular values in degrees, magnitude and Saros).
A quiet Lib result keeps the closest-point geometry and its attributes.
The calculation uses the selected owner. Invalid arguments, a closed
owner and native clock, provider or geometry failures raise errors."###]
    #[cfg_attr(doc, doc = "```")]
    #[pyo3(signature = (*args, **kwargs), text_signature = "($self, tjdut, flags=2)")]
    fn sol_eclipse_where<'py>(
        &self,
        py: Python<'py>,
        args: &Bound<'py, pyo3::types::PyTuple>,
        kwargs: Option<&Bound<'py, pyo3::types::PyDict>>,
    ) -> PyResult<Bound<'py, PyAny>> {
        crate::ephe_eclipses_typed::geography(py, self, args, kwargs)
    }

    #[cfg_attr(doc, doc = "```text")]
    #[doc = r###"Read full native solar circumstances at UT and a degree/metre site.

Supply a UT Julian Day and the site's east longitude and north latitude
in degrees and altitude in metres. A short site raises ValueError with Lib
and TypeError with Swiss. The first three values set the observer independently of chart
settings. Flags default to 2. Lib keeps the three ephemeris selection bits.
Swiss forwards the requested flags.

Return actual type/visibility/centrality and twenty floats: diameter
magnitude/ratio/disc fraction0/1/2, core width3 in km, azimuth/true and
apparent altitude/separation4..7 in degrees, NASA magnitude8, Saros9/10
and reserved zeros. Quiet/below-horizon type0 zeroes0/1/2/3/8/9/10 and
retains4..7; totality disc ratios may exceed one. No search or fraction
cap is introduced. Invalid arguments, a closed owner and native site,
clock or provider failures raise errors.
This tuple does not identify the data source that served a Swiss JPL request."###]
    #[cfg_attr(doc, doc = "```")]
    #[pyo3(signature = (*args, **kwargs), text_signature = "($self, tjdut, geopos, flags=2)")]
    fn sol_eclipse_how<'py>(
        &self,
        py: Python<'py>,
        args: &Bound<'py, pyo3::types::PyTuple>,
        kwargs: Option<&Bound<'py, pyo3::types::PyDict>>,
    ) -> PyResult<Bound<'py, PyAny>> {
        crate::ephe_eclipses_typed::observer(
            py,
            self,
            kerykeion_core::backend::lunar::Body::Solar,
            false,
            args,
            kwargs,
        )
    }

    #[cfg_attr(doc, doc = "```text")]
    #[doc = r###"Find a global lunar eclipse with complete native UT contacts.

Supply a UT Julian Day, calculation flags (default 2), eclipse type
mask (default 0) and direction (default forward). With Lib the call
strips ONE_TRY (32768), accepts the direction words of
sol_eclipse_when_glob and normalizes the lunar filter. Centrality
bits1/2 are ignored. Annular8/hybrid32 bits are dropped; annular-only
requests raise Error. Other bits reduce to total4/partial16/penumbral64;
zero accepts all lunar types. Swiss retains original calculation/type
bits and its admitted integer direction, with actual C domain errors.
Retain other calculation flags and native
unsupported-frame admission; chart zodiac/observer do not steer geometry.

Return actual type flags and ten float UT Julian Days: maximum,
reserved zero, umbral begin/end, total begin/end, penumbral begin/end,
two reserved zeros. Missing phases remain native zero fields. Original
flags/direction/filter/date, closed-owner and native clock/provider/
coverage/search failures propagate; no invented contact/type, fitted
time, alternative engine or Python astronomy is supplied. Finite proof
does not establish the full date/frame/default/scientific domain.
Matching C backend-failure diagnostics become public Error using the
original message/API prefix; other native errors/advisories remain.
Raise outside the handler to retain source None cause/context."###]
    #[cfg_attr(doc, doc = "```")]
    #[pyo3(signature=(*args, **kwargs), text_signature="($self, tjdut, flags=2, ecltype=0, backwards=False)")]
    fn lun_eclipse_when<'py>(
        &self,
        py: Python<'py>,
        args: &Bound<'py, pyo3::types::PyTuple>,
        kwargs: Option<&Bound<'py, pyo3::types::PyDict>>,
    ) -> PyResult<Bound<'py, PyAny>> {
        crate::ephe_eclipses_typed::global(
            py,
            self,
            kerykeion_core::backend::lunar::Body::Lunar,
            args,
            kwargs,
        )
    }

    #[cfg_attr(doc, doc = "```text")]
    #[doc = r###"Find a locally visible lunar eclipse with native UT contacts.

Supply a UT Julian Day and a site with east longitude and north latitude
in degrees and altitude in metres. The first three site values set the
observer independently of chart settings. A short site raises ValueError
with Lib and TypeError with Swiss. Flags default to 2 and direction defaults
to forward. Lib strips ONE_TRY (32768) and accepts the direction words of
sol_eclipse_when_glob. Swiss forwards the original flags and accepts
bool/integer direction.

Return actual type/visibility flags, ten float UT days (maximum or
horizon crossing, reserved zero, umbral/total/penumbral begin/end and
moonrise/moonset) and twenty native circumstances: umbral/penumbral
magnitudes0/1, azimuth/true/apparent altitude4/5/6 and opposition
distance7 in degrees, repeated umbral magnitude8, Saros series/member
9/10 and reserved slots. Native invisible or
absent phases retain zeros. Original scalar/site/direction errors and
closed/frame/clock/provider/search failures propagate; no phase,
visibility, fitted date or alternate engine is supplied. Finite proof
does not establish full date/flag/fallback/scientific domains. Native C
keeps its complete raw buffer in the Rust adapter; its public Python
projection repeats the actual Saros member10 in slots11..19, matching
the original C wrapper. A valid search does not by itself attest JPL."###]
    #[cfg_attr(doc, doc = "```")]
    #[pyo3(signature = (*args, **kwargs), text_signature = "($self, tjdut, geopos, flags=2, backwards=False)")]
    fn lun_eclipse_when_loc<'py>(
        &self,
        py: Python<'py>,
        args: &Bound<'py, pyo3::types::PyTuple>,
        kwargs: Option<&Bound<'py, pyo3::types::PyDict>>,
    ) -> PyResult<Bound<'py, PyAny>> {
        crate::ephe_eclipses_typed::observer(
            py,
            self,
            kerykeion_core::backend::lunar::Body::Lunar,
            true,
            args,
            kwargs,
        )
    }

    #[cfg_attr(doc, doc = "```text")]
    #[doc = r###"Read full native lunar circumstances at UT and a degree/metre site.

Supply a UT Julian Day and the site's east longitude and north latitude
in degrees and altitude in metres. A short site raises ValueError with Lib
and TypeError with Swiss. The first three values set the observer independently
of chart settings.
Flags default to 2. Lib keeps the three ephemeris selection bits. Swiss
forwards the requested flags.

Return actual type and twenty floats: umbral/penumbral magnitudes0/1,
degree azimuth/true/apparent altitude4/5/6 and opposition distance7,
repeated umbral8, Saros9/10 and reserved slots. Zero type when quiet or
below apparent horizon keeps filled attributes and negative magnitude;
no visibility bits or magnitude floor. Invalid arguments, a closed
owner and native site, clock or provider failures raise errors.
This tuple does not identify the data source that served a Swiss JPL request."###]
    #[cfg_attr(doc, doc = "```")]
    #[pyo3(signature = (*args, **kwargs), text_signature = "($self, tjdut, geopos, flags=2)")]
    fn lun_eclipse_how<'py>(
        &self,
        py: Python<'py>,
        args: &Bound<'py, pyo3::types::PyTuple>,
        kwargs: Option<&Bound<'py, pyo3::types::PyDict>>,
    ) -> PyResult<Bound<'py, PyAny>> {
        crate::ephe_eclipses_typed::observer(
            py,
            self,
            kerykeion_core::backend::lunar::Body::Lunar,
            false,
            args,
            kwargs,
        )
    }

    /// Convert signed civil fields and decimal hours to a Julian day.
    /// Use the proleptic Julian (0) or Gregorian (1) calendar.
    /// Defaults are noon and Gregorian. Out-of-range labels normalize.
    /// This conversion needs no open session. Invalid flags and nonfinite hours
    /// raise ValueError.
    #[staticmethod]
    #[pyo3(signature=(*args, **kwargs), text_signature="(year, month, day, hour=12.0, cal=1)")]
    fn julday(
        args: &Bound<'_, pyo3::types::PyTuple>,
        kwargs: Option<&Bound<'_, pyo3::types::PyDict>>,
    ) -> PyResult<f64> {
        time::swiss_julday(args, kwargs)
    }

    /// Return astronomical year/month/day and decimal hours from Julian days.
    /// Julian (0) and Gregorian (1, default) are proleptic. Conversion
    /// works on a closed handle and reads no data or timezone.
    /// Invalid flags or nonfinite Julian days raise ValueError. Days outside the
    /// native integer year range raise OverflowError for LibEphemeris.
    /// The SDK supplies the unrounded decimal hours.
    #[pyo3(signature=(*args, **kwargs), text_signature="($self, jd, cal=1)")]
    fn revjul(
        &self,
        args: &Bound<'_, pyo3::types::PyTuple>,
        kwargs: Option<&Bound<'_, pyo3::types::PyDict>>,
    ) -> PyResult<(i32, i32, i32, f64)> {
        time::facade_revjul(self.facade_is_leb(), args, kwargs)
    }

    /// Return the Source plain position tuple through the selected native owner.
    /// Days are UT Julian days; native flags determine units and returned flags.
    /// Explicit configuration is scoped to this call; native errors propagate.
    #[pyo3(signature=(*args, **kwargs), text_signature="($self, tjdut, planet, flags=258, *, zodiac_type=None, sidereal_mode=None, custom_ayanamsa_t0=None, custom_ayanamsa_ayan_t0=None, perspective_type=None, topo=None)")]
    fn calc_ut<'py>(
        &self,
        args: &Bound<'py, PyTuple>,
        kwargs: Option<&Bound<'py, PyDict>>,
    ) -> PyResult<crate::session::NativePositionTuple> {
        let [
            tjdut,
            planet,
            flags,
            zodiac_type,
            sidereal_mode,
            custom_ayanamsa_t0,
            custom_ayanamsa_ayan_t0,
            perspective_type,
            topo,
        ] = arguments::bind(
            args,
            kwargs,
            arguments::method(
                "calc_ut",
                &["tjdut", "planet", "flags"],
                2,
                arguments::FRAME_OPTIONS,
            ),
        )?;
        let tjdut: f64 = tjdut.required()?;
        let planet: i32 = planet.required()?;
        let flags: facade::Flags = flags.or(facade::Flags::Omitted)?;
        let zodiac_type: Option<String> = zodiac_type.or(None)?;
        let sidereal_mode: Option<String> = sidereal_mode.or(None)?;
        let custom_ayanamsa_t0: Option<f64> = custom_ayanamsa_t0.or(None)?;
        let custom_ayanamsa_ayan_t0: Option<f64> = custom_ayanamsa_ayan_t0.or(None)?;
        let perspective_type: Option<String> = perspective_type.or(None)?;
        let topo: Option<(f64, f64, f64)> = topo.or(None)?;
        let py = args.py();
        self.facade_calc_ut(
            py,
            tjdut,
            planet,
            flags,
            kerykeion_core::backend::session::configuration::SessionConfiguration {
                zodiac_type,
                sidereal_mode,
                custom_ayanamsa_t0,
                custom_ayanamsa_ayan_t0,
                perspective_type,
                topo,
            },
        )
    }

    #[cfg_attr(doc, doc = "```text")]
    #[doc = r###"Return all twenty native physical-phenomena words at TT.

        Convert the TT Julian day, body identifier and flags once before
        acquiring the selected owner. The body and flags use signed 32-bit
        integers, and flags default to 2. Operand conversion errors propagate.
        Output order is phase angle degrees, illuminated
        fraction, elongation degrees, apparent diameter degrees, visual
        magnitude, lunar horizontal parallax degrees and native reserved words.
        Native NaNs/degenerate sentinels remain unchanged; LEB Earth/ECL_NUT
        results come from native metadata without a placeholder date or
        clock. The native TT photometry
        clock preserves the source-prescribed Delta-T round trip internally;
        an unconverted TT is never passed to the public UT getter. SIDEREAL inherits
        active mode/USER TT epoch and degree offset; TOP inherits the explicit
        active degree/metre observer. Chart perspective does not replace flags.
        Closed owners, native date/body/data/flag errors and advisories remain
        errors; no dictionary reconstruction or astronomical Python is used.
        TOP requires a configured observer. The selected SDK determines how
        the frame, format and correction bits affect the result. Swiss setters/read retain
        separate C acquisitions and their documented isolation limits. Full
        backend/domain/numerical acceptance requires separate verification.
        Typed native observer/body errors retain the canonical source fields.
        Swiss native failures preserve the original C diagnostic and file path.

        Example: ``ephe.pheno(2451545.0, 1)[5]`` reads native lunar horizontal
        parallax degrees at the supplied TT epoch on the selected owner.
        "###]
    #[cfg_attr(doc, doc = "```")]
    #[pyo3(signature=(*args, **kwargs), text_signature="($self, tjdet, planet, flags=2)")]
    fn pheno<'py>(
        &self,
        py: Python<'py>,
        args: &Bound<'py, pyo3::types::PyTuple>,
        kwargs: Option<&Bound<'py, pyo3::types::PyDict>>,
    ) -> PyResult<Bound<'py, pyo3::types::PyTuple>> {
        crate::ephe_orbits::pheno(py, self, args, kwargs, true)
    }

    #[cfg_attr(doc, doc = "```text")]
    #[doc = r###"Return all twenty native physical-phenomena words at UT.

        Convert the UT1 Julian day, body identifier and flags once before
        acquiring the selected owner. The body and flags use signed 32-bit
        integers, and flags default to 2. Output order is phase angle degrees, illuminated
        fraction, elongation degrees, apparent diameter degrees, visual
        magnitude, lunar horizontal parallax degrees and native reserved words.
        Native NaNs/degenerate sentinels remain unchanged. SIDEREAL inherits
        active mode/USER TT epoch and degree offset; TOP inherits the explicit
        active degree/metre observer. Chart perspective does not replace flags.
        Closed owners, native date/body/data/flag errors and advisories remain
        errors; no dictionary reconstruction or astronomical Python is used.
        TOP requires a configured observer. The selected SDK determines how
        the frame, format and correction bits affect the result. Swiss setters/read retain
        separate C acquisitions and their documented isolation limits. Full
        backend/domain/numerical acceptance requires separate verification.
        "###]
    #[cfg_attr(doc, doc = "```")]
    #[pyo3(signature=(*args, **kwargs), text_signature="($self, tjdut, planet, flags=2)")]
    fn pheno_ut<'py>(
        &self,
        py: Python<'py>,
        args: &Bound<'py, pyo3::types::PyTuple>,
        kwargs: Option<&Bound<'py, pyo3::types::PyDict>>,
    ) -> PyResult<Bound<'py, pyo3::types::PyTuple>> {
        crate::ephe_orbits::pheno(py, self, args, kwargs, false)
    }

    #[cfg_attr(doc, doc = "```text")]
    #[doc = r###"Return ascending/descending nodes and peri/apoapsis as four six-word tuples.

        Bind free LEB versus ordered Swiss real/C-integer/keyword operands
        under the shared lock, then pass TT Julian Day/body/model/flags to
        the selected original native owner. LEB preserves flag/body/model
        operand errors and None TT fails without warnings; Swiss retains
        C-long/i32 overflow and keyword order. Original callback notes and
        tuple/error identities remain. Method precedes flags; the
        native low-byte model choice and focal/barycentric selectors are retained.
        Both engines require signed 32-bit method and flag values. Wider
        integers raise OverflowError before the session is acquired.
        TT enters the native orbital/lunar kernels directly; no UT getter or
        clock conversion is used.
        Each tuple carries two angles in degrees, distance AU and per-day rates;
        EQUATORIAL uses RA/declination, RADIANS changes angular units, XYZ uses
        Cartesian AU/AU-day. Native NaNs and zero sentinels are not reconstructed.
        SIDEREAL inherits active mode/USER TT epoch and degree offset, TOP the
        explicit active degree/metre observer. Native date/body/data/frame errors
        and closed-session errors propagate without retry. LEB delegates TOP and
        fixed-epoch sidereal projections to the configured native Session,
        retaining the effective observer and raw sidereal selection. Missing
        observer, coverage and native frame errors still propagate. Full
        numerical and dynamic-domain compatibility remains a separate gate.
        Swiss setters/read use separate C acquisitions with their documented
        isolation limitations.

        LEB operand conversion retains the SDK note on the original exception.
        Unsupported orbital objects retain the typed native diagnostic. Swiss C
        errors retain their diagnostic and source operation prefix.

        Example: ``ephe.nod_aps(2451545.0, 1)[2]`` reads the lunar periapsis
        at the supplied TT epoch from an explicitly selected open owner.
        "###]
    #[cfg_attr(doc, doc = "```")]
    #[pyo3(signature=(*args, **kwargs), text_signature="($self, tjdet, planet, method=1, flags=258)")]
    fn nod_aps(
        &self,
        py: Python<'_>,
        args: &Bound<'_, pyo3::types::PyTuple>,
        kwargs: Option<&Bound<'_, pyo3::types::PyDict>>,
    ) -> PyResult<crate::session::NativeNodesTuple> {
        crate::ephe_orbits::nod_aps(py, self, args, kwargs, true)
    }

    #[cfg_attr(doc, doc = "```text")]
    #[doc = r###"Return ascending/descending nodes and peri/apoapsis as four six-word tuples.

        Bind LEB arguments or the Swiss ordered C-integer signature before
        acquiring the owner. LEB adds the SDK operand note to the original
        conversion exception. Swiss retains its C argument diagnostics.
        Method precedes flags in the native read; the
        native low-byte model choice and focal/barycentric selectors are retained.
        Both engines require signed 32-bit method and flag values. Wider
        integers raise OverflowError before the session is acquired.
        Each tuple carries two angles in degrees, distance AU and per-day rates;
        EQUATORIAL uses RA/declination, RADIANS changes angular units, XYZ uses
        Cartesian AU/AU-day. Native NaNs and zero sentinels are not reconstructed.
        SIDEREAL inherits active mode/USER TT epoch and degree offset, TOP the
        explicit active degree/metre observer. Native date/body/data/frame errors
        and closed-session errors propagate without retry. LEB delegates TOP and
        fixed-epoch sidereal projections to the configured native Session,
        retaining the effective observer and raw sidereal selection. Missing
        observer, coverage and native frame errors still propagate. Full
        numerical and dynamic-domain compatibility remains a separate gate.
        Swiss setters/read use separate C acquisitions with their documented
        isolation limitations.
        "###]
    #[cfg_attr(doc, doc = "```")]
    #[pyo3(signature=(*args, **kwargs), text_signature="($self, tjdut, planet, method=1, flags=258)")]
    fn nod_aps_ut(
        &self,
        py: Python<'_>,
        args: &Bound<'_, pyo3::types::PyTuple>,
        kwargs: Option<&Bound<'_, pyo3::types::PyDict>>,
    ) -> PyResult<crate::session::NativeNodesTuple> {
        crate::ephe_orbits::nod_aps(py, self, args, kwargs, false)
    }

    #[cfg_attr(doc, doc = "```text")]
    #[doc = r###"Compute planetary phenomena on the selected session.

        Purpose: fourth per-call ``ephe`` operation
        (``pheno_ut``-equivalent) — direct callers read phase angle,
        illuminated fraction, elongation, apparent diameter and apparent
        magnitude without casting a full subject. Mirrors the pinned
        ``PlanetaryPhenomenaFactory._calculate`` default-session read:
        geocentric apparent quantities in the default tropical frame, so
        no zodiac/perspective/sidereal arguments are accepted and the open
        :func:`ephemeris_session` block contributes nothing.

        Method: run exactly one native ``phenomena`` call on the selected
        session. No retry across engines and no synthesized values.
        ``body`` is the native Swiss number (Sun 0, Moon 1, ...); unknown
        ids fail in the native parser.

        Units and domain: ``julian_day`` is UT days; angles/diameter are
        degrees, ``phase`` is the illuminated fraction in ``[0, 1]``.

        Errors: non-finite dates and unknown body ids fail as
        ``NativeCalculationError``; use of a closed handle raises
        ``EpheSessionClosedError``; other native failures propagate
        unchanged, never zeroed.

        Limitations: remaining event searches, tracing, ephemeris-path data
        discovery and non-LEB calculation modes stay open; the analytical
        selection never reads data files, so this is not default
        LibEphemeris parity.
        "###]
    #[cfg_attr(doc, doc = "```")]
    fn phenomena<'py>(
        &self,
        py: Python<'py>,
        julian_day: f64,
        body: i32,
    ) -> PyResult<Bound<'py, pyo3::types::PyDict>> {
        crate::ephe_orbits::phenomena(py, self, julian_day, body)
    }

    #[cfg_attr(doc, doc = "```text")]
    #[doc = r###"Compute nodes/apsides on the selected session.

        Purpose: fifth per-call ``ephe`` operation
        (``nod_aps_ut``-equivalent) — direct callers read ascending and
        descending node plus perihelion/aphelion longitudes without casting
        a full subject. Mirrors the pinned
        ``PlanetaryNodesFactory._calculate`` tropical serve: the source
        masks the sidereal flag out of the call on every backend and
        rotates by the session ayanamsa in the factory, so no
        zodiac/perspective/sidereal arguments are accepted and the open
        :func:`ephemeris_session` block contributes nothing.

        Method: run exactly one native ``nodes`` call on the selected
        session. No retry across engines and no synthesized values.
        ``body`` is the native Swiss number (Moon 1 through Pluto 9; the
        Sun has no geocentric nodes); ``method`` is ``"mean"`` or
        ``"osculating"`` with the source's labels.

        Units and domain: ``julian_day`` is UT days; all four longitudes
        are tropical ecliptic degrees in ``[0, 360)``.

        Errors: non-finite dates, the Sun, unknown body ids and unknown
        methods fail as ``NativeCalculationError``; use of a closed handle
        raises ``EpheSessionClosedError``; other native failures propagate
        unchanged, never zeroed.

        Limitations: remaining event searches, tracing, ephemeris-path data
        discovery and non-LEB calculation modes stay open; the analytical
        selection never reads data files, so this is not default
        LibEphemeris parity.
        "###]
    #[cfg_attr(doc, doc = "```")]
    #[pyo3(signature=(julian_day, body, method="mean"))]
    fn nodes<'py>(
        &self,
        py: Python<'py>,
        julian_day: f64,
        body: i32,
        method: &str,
    ) -> PyResult<Bound<'py, pyo3::types::PyDict>> {
        crate::ephe_orbits::nodes(py, self, julian_day, body, method)
    }

    #[cfg_attr(doc, doc = "```text")]
    #[doc = r###"Search solar longitude directly in TT through the selected native owner.

        Target is degrees or flagged LEB radians, seed/result TT Julian days,
        flags default2 and LEB direction defaultFalse. Bind own free/C slots
        and tjdet keyword first; LEB direction/radian/mask/modulo admission
        precedes original string/None clock protocols. None retains three
        cast warnings and the failing subtraction; no civil time is fabricated.
        C remains forward-only with original real/index/keyword admission.

        The native Sun solver receives direct native calc(TT) values in both
        LEB directions; C calls native solcross(TT). Original source, mode/site,
        actual errors and scalar identity remain. Native unserved frames/data/
        dates/diagnostics and unattested JPL refuse explicitly; convergence is
        typed without guessing an error chain. No TT enters a UT getter,
        fitted period/seed, clock inversion or Python astronomy/search is used.
        Full numerical/domain acceptance and C setup/read isolation remain open.
        "###]
    #[cfg_attr(doc, doc = "```")]
    #[pyo3(signature=(*args, **kwargs), text_signature="($self, x2cross, tjdet, flags=2, backwards=False)")]
    fn solcross(
        &self,
        args: &Bound<'_, pyo3::types::PyTuple>,
        kwargs: Option<&Bound<'_, pyo3::types::PyDict>>,
    ) -> PyResult<f64> {
        crate::ephe_crossings::longitude_call(self, args, kwargs, true, true)
    }

    #[cfg_attr(doc, doc = "```text")]
    #[doc = r###"Search a raw solar longitude through the selected native UT owner.

        Bind required target/seed and flags2 first. LEB then decodes bool/int/
        stripped string direction, converts flagged radians to degrees, clears
        RADIANS and applies original modulo360 before native transport. C
        retains its three-slot real/index admission and original flags, with
        forward-only semantics. UT seed/result remain Julian days; retained
        data, mode, observer and native clock govern the calculation.

        LEB string/None days retain original safe-cast errors and three cast
        warnings before the failing None operand; no time is calculated for
        either. Return the actual native float, with original operand/callback and
        native coverage/frame/convergence errors. Missing LEB TOP configuration
        is the original ConfigurationError. Unsupported angular/frame domains,
        remain explicit LEB limits. Native Swiss successful diagnostics remain
        data; this scalar entry supplies no physical-source attestation.
        No neutral source default, Python solver, fabricated instant, TT/UT
        conversion or alternate engine is used. Full dynamic/numerical parity
        and stronger C setup/read isolation remain separate requirements.
        "###]
    #[cfg_attr(doc, doc = "```")]
    #[pyo3(signature=(*args, **kwargs), text_signature="($self, x2cross, tjdut, flags=2, backwards=False)")]
    fn solcross_ut(
        &self,
        args: &Bound<'_, pyo3::types::PyTuple>,
        kwargs: Option<&Bound<'_, pyo3::types::PyDict>>,
    ) -> PyResult<f64> {
        crate::ephe_crossings::longitude_call(self, args, kwargs, true, false)
    }

    #[cfg_attr(doc, doc = "```text")]
    #[doc = r###"Search lunar longitude directly in TT through the selected native owner.

        Target is degrees or flagged LEB radians, seed/result TT Julian days,
        flags default2 and LEB direction defaultFalse. Bind own free/C slots
        and tjdet keyword first; LEB direction/radian/mask/modulo admission
        precedes original string/None clock protocols. None retains three
        cast warnings and the failing subtraction; no civil time is fabricated.
        C remains forward-only with original real/index/keyword admission.

        The native Moon solver receives direct native calc(TT) values in both
        LEB directions; C calls native mooncross(TT). Original source, mode/site,
        actual errors and scalar identity remain. Native unserved frames/data/
        dates/diagnostics and unattested JPL refuse explicitly; convergence is
        typed without guessing an error chain. No TT enters a UT getter,
        fitted period/seed, clock inversion or Python astronomy/search is used.
        Full numerical/domain acceptance and C setup/read isolation remain open.
        "###]
    #[cfg_attr(doc, doc = "```")]
    #[pyo3(signature=(*args, **kwargs), text_signature="($self, x2cross, tjdet, flags=2, backwards=False)")]
    fn mooncross(
        &self,
        args: &Bound<'_, pyo3::types::PyTuple>,
        kwargs: Option<&Bound<'_, pyo3::types::PyDict>>,
    ) -> PyResult<f64> {
        crate::ephe_crossings::longitude_call(self, args, kwargs, false, true)
    }

    #[cfg_attr(doc, doc = "```text")]
    #[doc = r###"Search a raw lunar longitude through the selected native UT owner.

        Bind required target/seed and flags2 first. LEB then decodes bool/int/
        stripped string direction, converts flagged radians to degrees, clears
        RADIANS and applies original modulo360 before native transport. C
        retains its three-slot real/index admission and original flags, with
        forward-only semantics. UT seed/result remain Julian days; retained
        data, mode, observer and native clock govern the calculation.

        LEB string/None days retain original safe-cast errors and three cast
        warnings before the failing None operand; no time is calculated for
        either. Return the actual native float, with original operand/callback and
        native coverage/frame/convergence errors. Missing LEB TOP configuration
        is the original ConfigurationError. Unsupported angular/frame domains,
        remain explicit LEB limits. Native Swiss successful diagnostics remain
        data; this scalar entry supplies no physical-source attestation.
        No neutral source default, Python solver, fabricated instant, TT/UT
        conversion or alternate engine is used. Full dynamic/numerical parity
        and stronger C setup/read isolation remain separate requirements.
        "###]
    #[cfg_attr(doc, doc = "```")]
    #[pyo3(signature=(*args, **kwargs), text_signature="($self, x2cross, tjdut, flags=2, backwards=False)")]
    fn mooncross_ut(
        &self,
        args: &Bound<'_, pyo3::types::PyTuple>,
        kwargs: Option<&Bound<'_, pyo3::types::PyDict>>,
    ) -> PyResult<f64> {
        crate::ephe_crossings::longitude_call(self, args, kwargs, false, false)
    }

    #[cfg_attr(doc, doc = "```text")]
    #[doc = r###"Find a lunar latitude-zero crossing with complete native TT coordinates.

        Bind original free LEB TT/flags2/directionFalse or C two-slot signature.
        LEB direction then SPEED bit admission precede clock string/None
        protocols. None retains three cast warnings and original failing
        subtraction; no undefined time or successful tuple is fabricated.
        Actual TOP configuration errors and original callbacks/notes remain.

        Native moon_node_crossing reads actual calc(TT,MOON) longitude,
        latitude and daily latitude speed, with SPEED added, in either LEB
        direction. C calls native mooncross_node(TT) forward with requested
        flags. Return actual (TT Julian day, longitude, latitude), ordinary
        angles degrees and original native shape units retained; latitude is
        never zeroed. Mode/site/path and native endpoint/convergence/errors/
        diagnostic/source limits remain. No TT reaches a UT getter, no Python
        clock inversion/search or coordinate reconstruction is introduced.
        Broader numerical acceptance is separate; C configuration/read
        acquisitions retain their existing isolation limits.
        "###]
    #[cfg_attr(doc, doc = "```")]
    #[pyo3(signature=(*args, **kwargs), text_signature="($self, tjdet, flags=2, backwards=False)")]
    fn mooncross_node(
        &self,
        args: &Bound<'_, pyo3::types::PyTuple>,
        kwargs: Option<&Bound<'_, pyo3::types::PyDict>>,
    ) -> PyResult<(f64, f64, f64)> {
        crate::ephe_crossings::node_call(self, args, kwargs, true)
    }

    #[cfg_attr(doc, doc = "```text")]
    #[doc = r###"Find a raw lunar latitude-zero crossing with its native coordinates.

        Bind selected LEB required UT/flags2/directionFalse or C two-slot
        real/index/width/keyword signature before ownership. LEB decodes
        direction, admits original clock string/None protocols, then the
        original SPEED bit operand before the native search. None retains two
        original clock-cast warnings; its undefined native time is unavailable
        through finite extraction, rather than a fabricated data-range verdict.
        Missing LEB/C global TOP configuration keeps the source error category.

        Return the actual three-float tuple (Julian Day, longitude, latitude)
        from the native owner. LEB forward searches use native UT1-to-TT
        conversion, the TT node getter and native TT-to-UT1 conversion;
        backward searches use the directional native UT getter, with a
        recorded coordinate precision gap. The selected C source applies the
        TT entry despite the UT spelling; this method retains that ET/TT
        seed/result behavior explicitly. Ordinary angular coordinates are degrees and
        latitude stays native near-zero. Caller flags retain shape units where
        the native API serves them. Keep mode/site/path/clock and actual search
        errors. Native unserved LEB shapes/frames, source attestation and nonempty
        diagnostics refuse explicitly. No coordinate zeroing/reconstruction,
        TT-as-UT getter, Python time inversion/search or alternate engine is used.
        Wider numerical domains need separate conformance proof; C setup/read
        acquisitions remain separate.
        "###]
    #[cfg_attr(doc, doc = "```")]
    #[pyo3(signature=(*args, **kwargs), text_signature="($self, tjdut, flags=2, backwards=False)")]
    fn mooncross_node_ut(
        &self,
        args: &Bound<'_, pyo3::types::PyTuple>,
        kwargs: Option<&Bound<'_, pyo3::types::PyDict>>,
    ) -> PyResult<(f64, f64, f64)> {
        crate::ephe_crossings::node_call(self, args, kwargs, false)
    }

    #[cfg_attr(doc, doc = "```text")]
    #[doc = r###"Search a selected raw heliocentric longitude in either native direction.

        Body is its original numeric identifier, target degrees or flagged
        radians and seed/result TT Julian days. Bind free LEB or C five-slot
        operands first. LEB decodes direction, converts flagged radians,
        clears RADIANS and applies original modulo360; original HELCTR/SPEED
        bit operands precede body/date admission. None dates retain the three
        cast warnings and original failing subtraction; string dates retain their
        safe-cast error. C index direction/flags and requested source remain.

        The published native heliocentric solver reads native calc(TT)
        longitude/speed with HELCTR/SPEED. It returns the actual TT float,
        retaining data, mode/site and clock. Native body/frame/shape/data/search/advisory
        and unattested-source failures remain explicit. Typed divergence
        becomes the source error without guessing an error chain or instant.
        No Python solver, alternate engine, TT conversion or source/scientific
        acceptance is added; C configuration/read acquisitions remain separate.
        "###]
    #[cfg_attr(doc, doc = "```")]
    #[pyo3(signature=(*args, **kwargs), text_signature="($self, planet, x2cross, tjdet, flags=2, backwards=False)")]
    fn helio_cross(
        &self,
        args: &Bound<'_, pyo3::types::PyTuple>,
        kwargs: Option<&Bound<'_, pyo3::types::PyDict>>,
    ) -> PyResult<f64> {
        crate::ephe_crossings::helio_call(self, args, kwargs, true)
    }

    #[cfg_attr(doc, doc = "```text")]
    #[doc = r###"Search a selected raw heliocentric longitude in either native direction.

        Body is its original numeric identifier, target degrees or flagged
        radians and seed/result UT Julian days. Bind free LEB or C five-slot
        operands first. LEB decodes direction, converts flagged radians,
        clears RADIANS and applies original modulo360; original HELCTR/SPEED
        bit operands precede body/date admission. None dates retain the three
        cast warnings and original failing addition; string dates retain their
        safe-cast error. C index direction/flags and requested source remain.

        The owned native UT search supplies the actual float and keeps data,
        mode/site and its clock. Native body/frame/shape/data/search/advisory
        and unattested-source failures remain explicit. Typed divergence
        becomes the source error without guessing an error chain or instant.
        No Python solver, alternate engine, TT conversion or source/scientific
        acceptance is added; C configuration/read acquisitions remain separate.
        "###]
    #[cfg_attr(doc, doc = "```")]
    #[pyo3(signature=(*args, **kwargs), text_signature="($self, planet, x2cross, tjdut, flags=2, backwards=False)")]
    fn helio_cross_ut(
        &self,
        args: &Bound<'_, pyo3::types::PyTuple>,
        kwargs: Option<&Bound<'_, pyo3::types::PyDict>>,
    ) -> PyResult<f64> {
        crate::ephe_crossings::helio_call(self, args, kwargs, false)
    }

    #[cfg_attr(doc, doc = "```text")]
    #[doc = r###"Compute the next solar-longitude crossing on the selected session.

        Purpose: eighth per-call ``ephe`` operation
        (``solcross_ut``-equivalent) — direct callers read the next solar
        return without casting a full subject. Arguments left as ``None``
        inherit the open :func:`ephemeris_session` block's configuration
        (mirroring the source's process-global session state); outside a
        block they fall back to the tropical apparent-geocentric defaults.

        Method: validate with the session rules/messages, then run exactly
        one native ``solar_crossing`` call on the selected session. No
        retry across engines and no synthesized instant. The search is
        forward-only; sealed-serving frame refusals (sidereal/topocentric
        on the LEB side) surface unchanged for the factory bisection
        fallback.

        Units and domain: ``julian_day`` is UT days;
        ``target_longitude`` is ecliptic degrees in the request zodiac;
        the answer is the next crossing Julian Day (UT) strictly after
        the seed.

        Errors: unknown zodiac/perspective names, incomplete ``USER``
        parameters and missing/out-of-range ``topo`` raise ``ValueError``
        with the source's messages; non-finite dates/targets fail as
        ``NativeCalculationError``; use of a closed handle raises
        ``EpheSessionClosedError``; other native failures propagate
        unchanged, never zeroed.

        Limitations: lunar-node/heliocentric crossings are bound next door;
        rise/eclipse/occultation/heliacal searches, tracing
        and non-LEB calculation modes stay open; the
        analytical selection never reads data files, so this is not default
        LibEphemeris parity.
        "###]
    #[cfg_attr(doc, doc = "```")]
    #[pyo3(signature=(*args, **kwargs), text_signature="($self, julian_day, target_longitude, *, zodiac_type=None, sidereal_mode=None, custom_ayanamsa_t0=None, custom_ayanamsa_ayan_t0=None, perspective_type=None, topo=None)")]
    fn solar_crossing<'py>(
        &self,
        args: &Bound<'py, PyTuple>,
        kwargs: Option<&Bound<'py, PyDict>>,
    ) -> PyResult<f64> {
        let [
            julian_day,
            target_longitude,
            zodiac_type,
            sidereal_mode,
            custom_ayanamsa_t0,
            custom_ayanamsa_ayan_t0,
            perspective_type,
            topo,
        ] = arguments::bind(
            args,
            kwargs,
            arguments::method(
                "solar_crossing",
                &["julian_day", "target_longitude"],
                2,
                arguments::FRAME_OPTIONS,
            ),
        )?;
        let julian_day: f64 = julian_day.required()?;
        let target_longitude: f64 = target_longitude.required()?;
        let zodiac_type: Option<String> = zodiac_type.or(None)?;
        let sidereal_mode: Option<String> = sidereal_mode.or(None)?;
        let custom_ayanamsa_t0: Option<f64> = custom_ayanamsa_t0.or(None)?;
        let custom_ayanamsa_ayan_t0: Option<f64> = custom_ayanamsa_ayan_t0.or(None)?;
        let perspective_type: Option<String> = perspective_type.or(None)?;
        let topo: Option<(f64, f64, f64)> = topo.or(None)?;
        let py = args.py();
        crate::ephe_crossings::solar(
            py,
            self,
            julian_day,
            target_longitude,
            kerykeion_core::backend::session::configuration::SessionConfiguration {
                zodiac_type,
                sidereal_mode,
                custom_ayanamsa_t0,
                custom_ayanamsa_ayan_t0,
                perspective_type,
                topo,
            },
        )
    }

    #[cfg_attr(doc, doc = "```text")]
    #[doc = r###"Compute the next lunar-longitude crossing on the selected session.

        Purpose: ninth per-call ``ephe`` operation
        (``mooncross_ut``-equivalent) — direct callers read the next lunar
        return without casting a full subject. Inheritance, validation,
        forward-only search, errors and limitations mirror
        :meth:`solar_crossing`; the answer is the next lunar crossing
        Julian Day (UT) strictly after the seed.
        "###]
    #[cfg_attr(doc, doc = "```")]
    #[pyo3(signature=(*args, **kwargs), text_signature="($self, julian_day, target_longitude, *, zodiac_type=None, sidereal_mode=None, custom_ayanamsa_t0=None, custom_ayanamsa_ayan_t0=None, perspective_type=None, topo=None)")]
    fn lunar_crossing<'py>(
        &self,
        args: &Bound<'py, PyTuple>,
        kwargs: Option<&Bound<'py, PyDict>>,
    ) -> PyResult<f64> {
        let [
            julian_day,
            target_longitude,
            zodiac_type,
            sidereal_mode,
            custom_ayanamsa_t0,
            custom_ayanamsa_ayan_t0,
            perspective_type,
            topo,
        ] = arguments::bind(
            args,
            kwargs,
            arguments::method(
                "lunar_crossing",
                &["julian_day", "target_longitude"],
                2,
                arguments::FRAME_OPTIONS,
            ),
        )?;
        let julian_day: f64 = julian_day.required()?;
        let target_longitude: f64 = target_longitude.required()?;
        let zodiac_type: Option<String> = zodiac_type.or(None)?;
        let sidereal_mode: Option<String> = sidereal_mode.or(None)?;
        let custom_ayanamsa_t0: Option<f64> = custom_ayanamsa_t0.or(None)?;
        let custom_ayanamsa_ayan_t0: Option<f64> = custom_ayanamsa_ayan_t0.or(None)?;
        let perspective_type: Option<String> = perspective_type.or(None)?;
        let topo: Option<(f64, f64, f64)> = topo.or(None)?;
        let py = args.py();
        crate::ephe_crossings::lunar(
            py,
            self,
            julian_day,
            target_longitude,
            kerykeion_core::backend::session::configuration::SessionConfiguration {
                zodiac_type,
                sidereal_mode,
                custom_ayanamsa_t0,
                custom_ayanamsa_ayan_t0,
                perspective_type,
                topo,
            },
        )
    }

    #[cfg_attr(doc, doc = "```text")]
    #[doc = r###"Compute the next heliocentric-longitude crossing on the selected session.

        Purpose: eleventh per-call ``ephe`` operation
        (``helio_cross_ut``-equivalent) — direct callers read the next
        return of a planet to its natal heliocentric longitude without
        casting a full subject. Arguments left as ``None`` inherit the
        open :func:`ephemeris_session` block's configuration (mirroring
        the source's process-global session state); outside a block they
        fall back to the tropical apparent-geocentric defaults. The
        sidereal flag travels with the search so it tracks the drifting
        ayanamsa, like the source ``helio_iflag``.

        Method: validate with the session rules/messages, then run exactly
        one native ``heliocentric_crossing`` call on the selected session.
        No retry across engines and no synthesized instant. The search is
        forward-only; sealed-serving frame refusals (sidereal/topocentric
        on the LEB side) surface unchanged for the factory bisection
        fallback. Unknown body ids fail in the native parser; the
        factory-level Sun/Moon heliocentric refusal lives above this
        boundary.

        Units and domain: ``julian_day`` is UT days; ``body`` is the
        native Swiss number; ``target_longitude`` is heliocentric
        ecliptic degrees in the request zodiac; the answer is the next
        crossing Julian Day (UT) strictly after the seed.

        Errors: unknown zodiac/perspective names, incomplete ``USER``
        parameters and missing/out-of-range ``topo`` raise ``ValueError``
        with the source's messages; non-finite dates/targets and unknown
        body ids fail as ``NativeCalculationError``; use of a closed
        handle raises ``EpheSessionClosedError``; other native failures
        propagate unchanged, never zeroed.

        Limitations: rise/eclipse/occultation/heliacal searches, tracing,
        non-LEB calculation modes stay
        open; the analytical selection never reads data files, so this is
        not default LibEphemeris parity.
        "###]
    #[cfg_attr(doc, doc = "```")]
    #[pyo3(signature=(*args, **kwargs), text_signature="($self, julian_day, body, target_longitude, *, zodiac_type=None, sidereal_mode=None, custom_ayanamsa_t0=None, custom_ayanamsa_ayan_t0=None, perspective_type=None, topo=None)")]
    fn heliocentric_crossing<'py>(
        &self,
        args: &Bound<'py, PyTuple>,
        kwargs: Option<&Bound<'py, PyDict>>,
    ) -> PyResult<f64> {
        let [
            julian_day,
            body,
            target_longitude,
            zodiac_type,
            sidereal_mode,
            custom_ayanamsa_t0,
            custom_ayanamsa_ayan_t0,
            perspective_type,
            topo,
        ] = arguments::bind(
            args,
            kwargs,
            arguments::method(
                "heliocentric_crossing",
                &["julian_day", "body", "target_longitude"],
                3,
                arguments::FRAME_OPTIONS,
            ),
        )?;
        let julian_day: f64 = julian_day.required()?;
        let body: i32 = body.required()?;
        let target_longitude: f64 = target_longitude.required()?;
        let zodiac_type: Option<String> = zodiac_type.or(None)?;
        let sidereal_mode: Option<String> = sidereal_mode.or(None)?;
        let custom_ayanamsa_t0: Option<f64> = custom_ayanamsa_t0.or(None)?;
        let custom_ayanamsa_ayan_t0: Option<f64> = custom_ayanamsa_ayan_t0.or(None)?;
        let perspective_type: Option<String> = perspective_type.or(None)?;
        let topo: Option<(f64, f64, f64)> = topo.or(None)?;
        let py = args.py();
        crate::ephe_crossings::heliocentric(
            py,
            self,
            julian_day,
            body,
            target_longitude,
            kerykeion_core::backend::session::configuration::SessionConfiguration {
                zodiac_type,
                sidereal_mode,
                custom_ayanamsa_t0,
                custom_ayanamsa_ayan_t0,
                perspective_type,
                topo,
            },
        )
    }

    #[cfg_attr(doc, doc = "```text")]
    #[doc = r###"Compute the next lunar-node crossing on the selected session.

        Purpose: tenth per-call ``ephe`` operation
        (``mooncross_node_ut``-equivalent) — direct callers read the next
        instant the Moon's latitude reaches zero without casting a full
        subject. Mirrors the pinned ``next_lunar_node_crossing``
        empty-session read: the search runs in the default tropical
        geocentric serving, so no zodiac/perspective/sidereal arguments
        are accepted and the open :func:`ephemeris_session` block
        contributes nothing.

        Method: run exactly one native ``lunar_node_crossing`` call on the
        selected session. No retry across engines and no synthesized
        instant. The search is forward-only; the factory serves backward
        searches from its session-frame bisection instead.

        Units and domain: ``julian_day`` is the UT seed; the answer dict
        carries the crossing ``julian_day`` (UT) plus the Moon's ecliptic
        ``longitude`` (degrees in ``[0, 360)``) and ``latitude`` (degrees,
        near zero) there.

        Errors: non-finite dates fail as ``NativeCalculationError``; use
        of a closed handle raises ``EpheSessionClosedError``; other
        native failures propagate unchanged, never zeroed.

        Limitations: heliocentric crossings are bound next door;
        rise/eclipse/occultation/heliacal searches, tracing,
        non-LEB calculation modes stay
        open; the analytical selection never reads data files, so this is
        not default LibEphemeris parity.
        "###]
    #[cfg_attr(doc, doc = "```")]
    fn lunar_node_crossing<'py>(
        &self,
        py: Python<'py>,
        julian_day: f64,
    ) -> PyResult<Bound<'py, pyo3::types::PyDict>> {
        crate::ephe_crossings::lunar_node(py, self, julian_day)
    }

    /// Return the selected SDK's descriptive label for a house-system byte.
    /// LibEphemeris accepts a single byte, single-character text or an integer code.
    /// Ordinary ASCII aliases share a label; Sunshine I/i stay distinct.
    /// Unknown selectors return empty text. The lookup also works when closed.
    #[pyo3(signature=(*args, **kwargs), text_signature="($self, hsys)")]
    fn house_name(
        &self,
        args: &Bound<'_, pyo3::types::PyTuple>,
        kwargs: Option<&Bound<'_, pyo3::types::PyDict>>,
    ) -> PyResult<String> {
        crate::ephe_house_facade::name_call(self, args, kwargs)
    }

    /// Return the native twelve house cusps and eight angles as two tuples.
    #[pyo3(signature=(*args, **kwargs), text_signature="($self, tjdut, lat, lon, hsys=80, iflag=0)")]
    fn houses<'py>(
        &self,
        args: &Bound<'py, pyo3::types::PyTuple>,
        kwargs: Option<&Bound<'py, pyo3::types::PyDict>>,
    ) -> PyResult<Bound<'py, pyo3::types::PyTuple>> {
        let (day, lat, lon, selector, flags) =
            crate::ephe_house_facade::operands(self, args, kwargs, "houses", true)?;
        crate::ephe_house_facade::pair(
            args.py(),
            self,
            crate::session::HouseArrayRequest {
                day,
                latitude: lat,
                longitude: lon,
                system: selector,
                flags,
                plain: true,
            },
        )
    }

    /// Return native house cusps and angles with the supplied raw flag mask.
    #[pyo3(signature=(*args, **kwargs), text_signature="($self, tjdut, lat, lon, hsys=80, flags=0)")]
    fn houses_ex<'py>(
        &self,
        args: &Bound<'py, pyo3::types::PyTuple>,
        kwargs: Option<&Bound<'py, pyo3::types::PyDict>>,
    ) -> PyResult<Bound<'py, pyo3::types::PyTuple>> {
        let (day, lat, lon, selector, flags) =
            crate::ephe_house_facade::operands(self, args, kwargs, "houses_ex", false)?;
        crate::ephe_house_facade::pair(
            args.py(),
            self,
            crate::session::HouseArrayRequest {
                day,
                latitude: lat,
                longitude: lon,
                system: selector,
                flags,
                plain: false,
            },
        )
    }

    /// Return a configured house ring using the shared native polar policy.
    #[pyo3(signature=(*args, **kwargs), text_signature="($self, julian_day, latitude, longitude, *, house_system=\"P\", zodiac_type=None, sidereal_mode=None, custom_ayanamsa_t0=None, custom_ayanamsa_ayan_t0=None, perspective_type=None, topo=None, context=\"\", polar_strategy=\"substitute_system\")")]
    fn houses_ring<'py>(
        &self,
        args: &Bound<'py, PyTuple>,
        kwargs: Option<&Bound<'py, PyDict>>,
    ) -> PyResult<Bound<'py, pyo3::types::PyDict>> {
        let [
            julian_day,
            latitude,
            longitude,
            house_system,
            zodiac_type,
            sidereal_mode,
            custom_ayanamsa_t0,
            custom_ayanamsa_ayan_t0,
            perspective_type,
            topo,
            context,
            polar_strategy,
        ] = arguments::bind(
            args,
            kwargs,
            arguments::method(
                "houses_ring",
                &["julian_day", "latitude", "longitude"],
                3,
                arguments::HOUSE_OPTIONS,
            ),
        )?;
        let julian_day: f64 = julian_day.required()?;
        let latitude: f64 = latitude.required()?;
        let longitude: f64 = longitude.required()?;
        let house_system: &str = house_system.or("P")?;
        let zodiac_type: Option<String> = zodiac_type.or(None)?;
        let sidereal_mode: Option<String> = sidereal_mode.or(None)?;
        let custom_ayanamsa_t0: Option<f64> = custom_ayanamsa_t0.or(None)?;
        let custom_ayanamsa_ayan_t0: Option<f64> = custom_ayanamsa_ayan_t0.or(None)?;
        let perspective_type: Option<String> = perspective_type.or(None)?;
        let topo: Option<(f64, f64, f64)> = topo.or(None)?;
        let context: &str = context.or("")?;
        let polar_strategy: &str = polar_strategy.or("substitute_system")?;
        let py = args.py();
        crate::ephe_house_facade::ring(
            py,
            self,
            julian_day,
            kerykeion_core::backend::houses::HouseRingArguments {
                location: (latitude, longitude),
                system: house_system,
                context,
                strategy: polar_strategy,
            },
            kerykeion_core::backend::session::configuration::SessionConfiguration {
                zodiac_type,
                sidereal_mode,
                custom_ayanamsa_t0,
                custom_ayanamsa_ayan_t0,
                perspective_type,
                topo,
            },
        )
    }

    /// Return complete cusps, angles and both daily-speed arrays as plain tuples.
    /// Inputs are UT Julian days, north/east degrees and a one-byte house system.
    /// This raw operation never applies the chart polar substitution.
    #[pyo3(signature=(*args, **kwargs), text_signature="($self, tjdut, lat, lon, hsys=80, flags=0)")]
    fn houses_ex2<'py>(
        &self,
        args: &Bound<'py, pyo3::types::PyTuple>,
        kwargs: Option<&Bound<'py, pyo3::types::PyDict>>,
    ) -> PyResult<Bound<'py, pyo3::types::PyTuple>> {
        let (day, lat, lon, selector, flags) =
            crate::ephe_house_facade::operands(self, args, kwargs, "houses_ex2", false)?;
        self.facade_houses(args.py(), day, lat, lon, selector, flags)
    }

    /// Convert UTC civil fields to native (TT, UT1) Julian days, including leap labels.
    /// Calendar 0 is Julian and 1 Gregorian; image closure does not affect this conversion.
    #[pyo3(signature=(*args, **kwargs), text_signature="($self, year, month, day, hour, minutes, seconds, cal=1)")]
    fn utc_to_jd(
        &self,
        args: &Bound<'_, pyo3::types::PyTuple>,
        kwargs: Option<&Bound<'_, pyo3::types::PyDict>>,
    ) -> PyResult<(f64, f64)> {
        time::swiss_utc_to_jd(self, args, kwargs)
    }

    /// Convert UT1 Julian days to complete astronomical UTC fields, retaining fractional seconds.
    #[pyo3(signature=(*args, **kwargs), text_signature="($self, tjdut, cal=1)")]
    fn jdut1_to_utc(
        &self,
        args: &Bound<'_, pyo3::types::PyTuple>,
        kwargs: Option<&Bound<'_, pyo3::types::PyDict>>,
    ) -> PyResult<time::Civil> {
        time::swiss_inverse_utc(self, args, kwargs, false)
    }

    /// Convert TT Julian days to complete astronomical UTC fields, retaining leap labels.
    #[pyo3(signature=(*args, **kwargs), text_signature="($self, tjdet, cal=1)")]
    fn jdet_to_utc(
        &self,
        args: &Bound<'_, pyo3::types::PyTuple>,
        kwargs: Option<&Bound<'_, pyo3::types::PyDict>>,
    ) -> PyResult<time::Civil> {
        time::swiss_inverse_utc(self, args, kwargs, true)
    }

    /// Subtract an east-positive offset in hours from a Gregorian local civil label.
    #[pyo3(signature=(*args, **kwargs), text_signature="($self, year, month, day, hour, minutes, seconds, offset)")]
    fn utc_time_zone(
        &self,
        args: &Bound<'_, pyo3::types::PyTuple>,
        kwargs: Option<&Bound<'_, pyo3::types::PyDict>>,
    ) -> PyResult<time::Civil> {
        time::swiss_utc_zone(self, args, kwargs)
    }

    /// Return the selected native TT-minus-UT offset in days at UT Julian days.
    /// This owner-dependent read preserves public closed-session and native errors.
    #[pyo3(signature=(*args, **kwargs), text_signature="($self, tjdut)")]
    fn deltat<'py>(
        &self,
        py: Python<'py>,
        args: &Bound<'py, pyo3::types::PyTuple>,
        kwargs: Option<&Bound<'py, pyo3::types::PyDict>>,
    ) -> PyResult<f64> {
        let leb = self.facade_is_leb();
        let day =
            crate::ephe_calendar::arguments::single_operand(args, kwargs, leb, "deltat", "tjdut")?;
        let day = if leb {
            crate::ephe_calendar::arguments::lib_operand(&day, "tjdut")?
        } else {
            day.extract()?
        };
        self.facade_clock(py, day, Clock::DeltaT)
    }

    /// Return Greenwich apparent sidereal hours at UT Julian days.
    /// The optional geographic longitude and degree-valued angle overrides are extensions.
    #[pyo3(signature=(*args, **kwargs), text_signature="($self, tjdut, longitude=0.0, obliquity=None, nutation=None)")]
    fn sidtime(
        &self,
        args: &Bound<'_, pyo3::types::PyTuple>,
        kwargs: Option<&Bound<'_, pyo3::types::PyDict>>,
    ) -> PyResult<f64> {
        use pyo3::types::{PyDictMethods, PyTupleMethods};
        let extended = args.len() > 1
            || kwargs.is_some_and(|values| {
                ["longitude", "obliquity", "nutation"]
                    .iter()
                    .any(|name| values.contains(*name).unwrap_or(false))
            });
        if extended {
            return time::sidtime_with(self, args, kwargs, "tjdut");
        }
        let day = time::swiss_clock_day(args, kwargs)?;
        self.facade_clock(args.py(), day, Clock::Sidereal)
    }

    /// Return sidereal hours from UT Julian days and explicit true-obliquity/nutation degrees.
    #[pyo3(signature=(*args, **kwargs), text_signature="($self, tjdut, eps, nutation)")]
    fn sidtime0(
        &self,
        args: &Bound<'_, pyo3::types::PyTuple>,
        kwargs: Option<&Bound<'_, pyo3::types::PyDict>>,
    ) -> PyResult<f64> {
        time::swiss_sidtime0(self, args, kwargs)
    }

    /// Return Greenwich apparent sidereal hours through the same native service.
    fn sidereal_time(&self, py: Python<'_>, julian_day: f64) -> PyResult<f64> {
        self.facade_clock(py, julian_day, Clock::ApparentSidereal(0.0, None, None))
    }

    /// Return native apparent-minus-mean solar time in days at UT Julian days.
    /// Retain the selected data owner and propagate native domain/data errors.
    #[pyo3(signature=(*args, **kwargs), text_signature="($self, tjdut)")]
    fn time_equ(
        &self,
        args: &Bound<'_, pyo3::types::PyTuple>,
        kwargs: Option<&Bound<'_, pyo3::types::PyDict>>,
    ) -> PyResult<f64> {
        let day = time::swiss_clock_day(args, kwargs)?;
        self.facade_clock(args.py(), day, Clock::Equation)
    }

    /// Return the true ecliptic obliquity in degrees through the selected native owner.
    fn true_obliquity(&self, py: Python<'_>, julian_day: f64) -> PyResult<f64> {
        self.facade_clock(py, julian_day, Clock::Obliquity)
    }

    /// Return the native six-word fixed-star result, resolved name and flags.
    /// `tjdut` is UT1 Julian days; output units follow `flags`.
    /// Use this same configured owner; native catalog/input errors propagate.
    #[pyo3(signature = (star, tjdut, flags=2))]
    fn fixstar_ut(
        &self,
        py: Python<'_>,
        star: &str,
        tjdut: f64,
        flags: i32,
    ) -> PyResult<crate::session::NativeStarTuple> {
        self.facade_star(py, star, tjdut, flags, StarEntry::V1Ut)
    }

    /// Return the native six-word fixed-star result, resolved name and flags.
    /// `tjdut` is UT1 Julian days; output units follow `flags`.
    /// Use this same configured owner; native catalog/input errors propagate.
    #[pyo3(signature = (star, tjdut, flags=2))]
    fn fixstar2_ut(
        &self,
        py: Python<'_>,
        star: &str,
        tjdut: f64,
        flags: i32,
    ) -> PyResult<crate::session::NativeStarTuple> {
        self.facade_star(py, star, tjdut, flags, StarEntry::V2Ut)
    }

    /// Return the native six-word fixed-star result, resolved name and flags.
    /// `tjdet` is TT Julian days; output units follow `flags`.
    /// Use this same configured owner; native catalog/input errors propagate.
    #[pyo3(signature = (star, tjdet, flags=2))]
    fn fixstar(
        &self,
        py: Python<'_>,
        star: &str,
        tjdet: f64,
        flags: i32,
    ) -> PyResult<crate::session::NativeStarTuple> {
        self.facade_star(py, star, tjdet, flags, StarEntry::V1Tt)
    }

    /// Return the native six-word fixed-star result, resolved name and flags.
    /// `tjdet` is TT Julian days; output units follow `flags`.
    /// Use this same configured owner; native catalog/input errors propagate.
    #[pyo3(signature = (star, tjdet, flags=2))]
    fn fixstar2(
        &self,
        py: Python<'_>,
        star: &str,
        tjdet: f64,
        flags: i32,
    ) -> PyResult<crate::session::NativeStarTuple> {
        self.facade_star(py, star, tjdet, flags, StarEntry::V2Tt)
    }

    /// Return unitless visual magnitude and the native resolved catalog name.
    /// No position or time query is made; catalog/input errors propagate.
    fn fixstar_mag(&self, py: Python<'_>, star: &str) -> PyResult<(f64, String)> {
        self.facade_star_magnitude(py, star, false)
    }

    /// Return unitless visual magnitude and the native resolved catalog name.
    /// No position or time query is made; catalog/input errors propagate.
    fn fixstar2_mag(&self, py: Python<'_>, star: &str) -> PyResult<(f64, String)> {
        self.facade_star_magnitude(py, star, true)
    }

    #[doc = "Select native Swiss with local data/environment/native precedence.\n\nDrop the current owner and reopen lazily; retain explicit data/mode/site\nsettings. Native flags and diagnostics expose actual physical sources.\nNo file download, inferred source or alternative executor is introduced."]
    fn select_swiss(&self, py: Python<'_>) -> PyResult<()> {
        crate::ephe_calendar::selection::swiss(py, self)
    }

    #[doc = "Select the explicit analytical session; clears any closed state."]
    fn select_analytical(&self, py: Python<'_>) -> PyResult<()> {
        crate::ephe_calendar::selection::analytical(py, self)
    }

    #[doc = "Select an explicit LEB file; missing/corrupt data fails at once.\n\nThe candidate is constructed before the selection changes, so a\nfailure leaves the previous selection untouched. No engine fallback\nis attempted."]
    #[pyo3(signature=(path, cache_bytes=None))]
    fn select_leb(
        &self,
        py: Python<'_>,
        path: std::path::PathBuf,
        cache_bytes: Option<usize>,
    ) -> PyResult<()> {
        crate::ephe_calendar::selection::file(py, self, path, cache_bytes)
    }

    #[doc = "Explicitly select all four native LEB2 groups from one local tier.\n\nResolve the directory using the same path protocol as ``select_leb``;\nunder the shared lock, refuse reselection during subject execution,\nthen construct an owned candidate before dropping the previous owner.\nExact tiers are base/medium/extended. The existing native registry\nrequires core/asteroids/exotics/apogee in order; missing/corrupt groups\nor invalid tier/budget fail atomically, without partial success, file\nsubstitution, download or another engine. Cache bytes apply per image.\n\nSingle-tier selection persists through close/reopen and context reset.\nNo dates, frames or physical units are supplied to this binding call;\nsubsequent operations retain their UT days/degree contracts. This is\nadditive explicit selection, not cumulative discovery or a new default.\nExisting ``select_leb`` remains file-only. Compatible admission makes\nno reviewed-data/scientific-acceptance claim and does not require mmap."]
    #[pyo3(signature=(directory, precision_tier="base", cache_bytes=None))]
    fn select_leb_directory(
        &self,
        py: Python<'_>,
        directory: std::path::PathBuf,
        precision_tier: &str,
        cache_bytes: Option<usize>,
    ) -> PyResult<()> {
        crate::ephe_calendar::selection::directory(
            py,
            self,
            directory,
            precision_tier.into(),
            cache_bytes,
        )
    }

    #[doc = "Explicitly bind existing native source-precedence LEB configuration.\n\nUnder the shared lock, refuse callback reselection, then construct a\nchecked candidate before detaching the current owner. Exact explicit\ntier wins normalized LIBEPHEMERIS_PRECISION, top-level TOML precision,\nthen medium. Explicit directory wins LIBEPHEMERIS_DATA_DIR/leb, then\nHOME/.libephemeris/leb. Invalid explicit paths refuse; absent env\ncandidates fall through, but missing groups in a chosen directory\nnever do. Configured TOML uses the adapter's documented\nminimal subset; unknown env/TOML tiers fall through, invalid explicit\ntier or unreadable config/missing groups fail atomically.\n\nCumulative (default) requires all eligible-tier groups in Base-first\npriority; false binds one resolved tier. Cache bytes apply per image.\nMode follows the source import pin, or the native \"leb\" default when\nthat pin is None; later process environment does not replace it.\nThe closed native owner retains its environment snapshot/options, not\nimages; reopen reuses it without recapturing environment. Configured\nTOML is read again by the existing adapter, with hard reopen failures.\nCalls keep their existing units/frames; setup supplies no physical\ncoordinates. No Python executor, download, different-engine retry,\nautomatic default switch, new data identity or acceptance is implied."]
    #[pyo3(signature=(directory=None, precision_tier=None, toml_file=None, cache_bytes=None, *, cumulative=true))]
    fn select_leb_setup(
        &self,
        py: Python<'_>,
        directory: Option<std::path::PathBuf>,
        precision_tier: Option<String>,
        toml_file: Option<std::path::PathBuf>,
        cache_bytes: Option<usize>,
        cumulative: bool,
    ) -> PyResult<()> {
        crate::ephe_calendar::selection::setup(
            py,
            self,
            directory,
            precision_tier,
            toml_file,
            cache_bytes,
            cumulative,
        )
    }

    #[doc = "Drop the bound session; later use fails until :meth:`reopen`."]
    fn close(&self, py: Python<'_>) -> PyResult<()> {
        crate::ephe_calendar::selection::close(py, self)
    }

    #[doc = "Rebind after close; an open handle is unchanged and failed binds stay closed.\n\nReplays the admitted filesystem path and cache budget without fallback.\nReentrant execution callbacks cannot mutate lifecycle or ownership."]
    fn reopen(&self, py: Python<'_>) -> PyResult<()> {
        crate::ephe_calendar::selection::reopen(py, self)
    }

    #[getter]
    fn __name__(&self) -> &'static str {
        self.selection_name()
    }
    #[getter]
    fn last_diagnostic(&self) -> String {
        self.position_diagnostic()
    }
    /// Visit the actual native session reference retained by this public owner.
    fn __traverse__(&self, visit: pyo3::PyVisit<'_>) -> Result<(), pyo3::PyTraverseError> {
        visit.call(&*self.owner.lock().expect("native ephemeris owner"))?;
        Ok(())
    }
}

/// Explicit per-call provider and typed native owner, with public operations.
pub(crate) struct CapturedEphe<'py> {
    /// Retain the actual public seam object for the complete invocation.
    pub(crate) provider: Bound<'py, PyAny>,
    /// Same native session, when the built-in handle has one. This reference
    /// keeps the owner alive without retaining a native backend borrow.
    pub(crate) owner: Option<Bound<'py, PyAny>>,
    /// Requested name, entry-time callable and compiled-identity decision.
    /// Neither callable lookups nor numerical results are cached across calls.
    operations: Vec<(&'static str, Option<Bound<'py, PyAny>>, bool)>,
}

impl<'py> CapturedEphe<'py> {
    /// Convert civil fields through the captured calendar operation.
    ///
    /// Astronomical year/month/day and decimal hours use the selected Gregorian
    /// or Julian convention. Unchanged built-ins reuse Core's calendar kernel;
    /// a replaced provider receives the same typed fields and integer flag.
    pub(crate) fn julday(
        &self,
        year: i32,
        month: u8,
        day: u8,
        hour: f64,
        gregorian: bool,
    ) -> PyResult<f64> {
        if self.original("julday") {
            return kerykeion_core::backend::calendar::julday(
                year,
                month,
                day,
                hour,
                if gregorian { "gregorian" } else { "julian" },
            )
            .map_err(|error| super::core_error(self.provider.py(), error));
        }
        self.operation("julday")?
            .call1((year, month, day, hour, i32::from(gregorian)))?
            .extract()
    }

    /// Invert Julian days through the same captured calendar operation.
    /// Errors propagate without selecting another provider or rounding hours.
    pub(crate) fn revjul(&self, day: f64, gregorian: bool) -> PyResult<(i32, u8, u8, f64)> {
        if self.original("revjul") {
            return kerykeion_core::backend::calendar::revjul(
                day,
                if gregorian { "gregorian" } else { "julian" },
            )
            .map_err(|error| super::core_error(self.provider.py(), error));
        }
        self.operation("revjul")?
            .call1((day, i32::from(gregorian)))?
            .extract()
    }

    /// Apply a manual or changed public path once without a Python callback for
    /// the unchanged native setter. A replacement setter receives the original
    /// optional path through the captured documented ephemeris seam.
    pub(crate) fn set_path(&self, path: Option<&str>, force: bool) -> PyResult<()> {
        self.set_native_path(path.map(Path::new), force)
    }

    pub(crate) fn moon_overview_has_callbacks(&self) -> PyResult<bool> {
        if !self.provider.is_instance_of::<EphemerisHandle>()
            || self
                .operations
                .iter()
                .any(|(_, callable, original)| callable.is_some() && !*original)
        {
            return Ok(true);
        }
        Ok(matches!(
            self.session_cleanup()?,
            Some(CapturedCleanup::Callback { .. })
                | Some(CapturedCleanup::Native {
                    mode_callback: Some(_),
                    ..
                })
        ))
    }

    /// Apply a lunar or solar helper default while preserving native ownership.
    /// A native active session keeps its selected path. An empty default only
    /// restores discovery when a helper installed the current file path.
    pub(crate) fn configure_legacy_path(&self, path: Option<&str>, force: bool) -> PyResult<()> {
        let Ok(handle) = self.provider.cast::<EphemerisHandle>() else {
            return self.set_path(path, force);
        };
        if !self.original("set_ephe_path") || !handle.get().facade_is_leb() {
            return self.set_path(path, force);
        }
        let py = self.provider.py();
        let Some(_scope) = crate::ephe_session::enter_read(py)? else {
            return Ok(());
        };
        let handle = handle.get();
        let path = path.filter(|path| !path.is_empty()).map(PathBuf::from);
        if path.is_none() {
            let state = handle.state.lock().expect("native ephemeris configuration");
            if state.helper_path.is_none() || state.native_path.as_ref() != Some(&state.helper_path)
            {
                return Ok(());
            }
        }
        handle.apply_ephe_path(py, path.clone())?;
        handle
            .state
            .lock()
            .expect("native ephemeris configuration")
            .helper_path = path;
        Ok(())
    }

    pub(crate) fn set_native_path(&self, path: Option<&Path>, force: bool) -> PyResult<()> {
        if self.original("set_ephe_path") {
            let handle = self.provider.cast::<EphemerisHandle>()?.get();
            let changed = handle
                .state
                .lock()
                .expect("native ephemeris configuration")
                .native_path
                .as_ref()
                .is_none_or(|current| {
                    current.as_deref().map(Path::as_os_str) != path.map(Path::as_os_str)
                });
            if force || changed {
                handle.apply_ephe_path(self.provider.py(), path.map(Path::to_path_buf))?;
            }
            Ok(())
        } else {
            let path = path
                .map(Path::as_os_str)
                .into_pyobject(self.provider.py())?;
            self.operation("set_ephe_path")?.call1((path,))?;
            Ok(())
        }
    }

    /// Read a native UT1 star place with an explicit request-owned frame.
    ///
    /// Julian day, flags and the captured observer/provider stay unchanged.
    /// A supplied named mode and USER reference day/degree offset override only
    /// this read; None retains the existing owner selection. No Python setting
    /// is reread, and the adapter restores its prior frame before returning.
    pub(crate) fn fixstar_ut_in_frame(
        &self,
        name: &str,
        jd: f64,
        flags: i32,
        mode: Option<kerykeion_core::backend::SiderealModeWithParams>,
    ) -> PyResult<([f64; 6], String, i32)> {
        let mut configuration = self
            .provider
            .cast::<EphemerisHandle>()?
            .get()
            .star_configuration(flags)?;
        if let Some(mode) = mode {
            configuration.sidereal = Some(
                kerykeion_core::backend::session::configuration::SiderealSelection::Named(
                    mode.mode,
                    mode.custom_t0,
                    mode.custom_ayan_t0,
                ),
            );
        }
        if let Some(result) = self
            .with_native_leb(|backend| backend.facade_fixstar_ut(name, jd, flags, &configuration))
        {
            return result?
                .map_err(crate::errors::native_star_error)
                .map_err(|error| stars::experimental_error(self.provider.py(), error, name));
        }
        Err(pyo3::exceptions::PyNotImplementedError::new_err(
            "the captured owner has no typed native star service",
        ))
    }
}

/// One captured public provider implements the shared predictive calendar.
/// Calendar errors retain the original callback object through the Core carrier;
/// this adapter owns no second session or mutable configuration.
impl kerykeion_core::techniques::progressions::ProgressionCalendar for CapturedEphe<'_> {
    fn julday(
        &self,
        year: i32,
        month: u8,
        day: u8,
        hour: f64,
        gregorian: bool,
    ) -> kerykeion_core::Result<f64> {
        CapturedEphe::julday(self, year, month, day, hour, gregorian).map_err(super::callback_error)
    }
    fn revjul(&self, day: f64, gregorian: bool) -> kerykeion_core::Result<(i32, u8, u8, f64)> {
        CapturedEphe::revjul(self, day, gregorian).map_err(super::callback_error)
    }
}
