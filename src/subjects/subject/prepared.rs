//! Prepare explicit subject inputs once, then execute the shared calculation.
//!
//! Unlike the convenience factory, this boundary requires resolved civil fields,
//! coordinates and a timezone label. The caller supplies either a UTC offset or
//! a complete instant; preparation reads no clock, timezone database or network.
//! Each calculation clones the owned request and requests an optional backend
//! trace guard. It does not cache positions or select a different engine.

use super::request::ResolvedSubjectRequest;
use super::{
    BirthData, CalculationEffect, CalculationOutcome, SubjectStarReader, pipeline, resolve,
};
use crate::backend::EphemerisBackend;
use crate::foundation::error::Result;

/// Validated, owned inputs for repeated subject calculations.
///
/// Changing the original [`BirthData`] after preparation does not change this
/// request's instant, geometry, point selection or location. The configured
/// zodiac and perspective determine the output frame and observation center;
/// preparation does not certify backend coverage or data availability.
///
/// # Execution and callbacks
///
/// Every `calculate*` method borrows `backend`, clones the request and runs the
/// same pipeline synchronously. Backend/data failures can still occur. The
/// returned [`CalculationOutcome`] separates `result` (the owned subject or
/// error) from ordered degradation `effects`, which survive a later error.
/// Effects are not an exhaustive log of optional omissions or model warnings.
///
/// Callbacks are borrowed for this invocation only; none is retained. Callback
/// arguments are temporary views, so clone any data needed after the callback.
/// No native backend lock or mutable workspace borrow spans a callback; callers
/// must likewise not hold a backend lock that their callback would reacquire.
/// External callback writes are not rolled back on failure. The backend trace
/// guard, when supplied, is dropped on return or unwinding; panics are not caught.
/// This ownership contract does not add thread-safety guarantees to an adapter.
#[derive(Debug, Clone)]
pub struct PreparedSubject {
    /// Complete checked input; never exposed for unchecked mutation.
    request: ResolvedSubjectRequest,
}

impl PreparedSubject {
    /// Prepare complete local civil input with a caller-resolved UTC offset.
    ///
    /// # Arguments
    ///
    /// - `data`: required `year`, `month`, `day`, `hour`, `minute`, `lat`, `lng`
    ///   and nonempty `tz_str`, plus chart options. `seconds` defaults to zero in
    ///   [`BirthData::default`]. Latitude is north-positive degrees in
    ///   `[-90, 90]`; longitude is east-positive degrees, wrapped to `[-180, 180)`.
    ///   Supplied coordinates and optional altitude (meters) must be finite.
    ///   Empty/missing city and nation labels become Greenwich and GB. The
    ///   timezone label is retained, not looked up; `online` triggers no IO.
    /// - `offset_seconds`: local time minus UTC in whole seconds, strictly
    ///   between -86400 and 86400 for CE conversion. It takes precedence over
    ///   `data.is_dst` and `data.lmt_offset_seconds`.
    ///
    /// Years use astronomical numbering: 0 is 1 BCE. Years below 1 use the
    /// proleptic Julian calendar and longitude-based local mean time (LMT),
    /// ignoring `offset_seconds`; CE uses the proleptic Gregorian calendar.
    /// Point-selection defaults/filtering follow [`BirthData`]; preparation can
    /// log selection warnings but performs no ephemeris calculation.
    ///
    /// # Errors
    ///
    /// Missing required values and incompatible chart options return
    /// [`crate::KerykeionError::InvalidConfiguration`]. Civil bounds are checked
    /// first (year -10000 through 10000, month 1–12, day 1–31, hour 0–23,
    /// minute/seconds 0–59); calendar validation then rejects impossible dates.
    /// Invalid/nonfinite coordinates, an empty/filtered point selection, an
    /// unrepresentable offset or a CE UTC instant outside years 1–9999 fail
    /// through the corresponding coordinate, selection or conversion error.
    /// No failed stage retries another timezone or backend. Language-specific
    /// argument coercion must precede this typed boundary.
    ///
    /// ```
    /// use kerykeion_core::subjects::subject::{BirthData, PreparedSubject};
    /// let data = BirthData {
    ///     year: Some(2023), month: Some(10), day: Some(29),
    ///     hour: Some(2), minute: Some(30),
    ///     lng: Some(12.5), lat: Some(41.9),
    ///     tz_str: Some("Europe/Rome".into()),
    ///     ..BirthData::default()
    /// };
    /// let prepared = PreparedSubject::from_civil_offset(&data, 7200)?;
    /// assert_eq!(prepared.julian_day(), 2460246.5208333335);
    /// # Ok::<(), kerykeion_core::KerykeionError>(())
    /// ```
    pub fn from_civil_offset(data: &BirthData, offset_seconds: i32) -> Result<Self> {
        Ok(Self {
            request: resolve::resolve_explicit_offset(data, offset_seconds)?,
        })
    }

    /// Prepare an explicit offset with a call-local selection-warning sink.
    ///
    /// Arguments, units, defaults and validation order follow
    /// [`Self::from_civil_offset`]. `warning` receives each borrowed message
    /// synchronously instead of the process logger. It performs no ephemeris
    /// work and is not retained in the prepared request.
    ///
    /// # Errors
    /// Preserves explicit-input errors. A warning-sink failure aborts at the
    /// selection stage without replay or rollback of earlier callback writes.
    pub fn from_civil_offset_with_warnings(
        data: &BirthData,
        offset_seconds: i32,
        warning: &mut dyn FnMut(&str) -> Result<()>,
    ) -> Result<Self> {
        Ok(Self {
            request: resolve::resolve_explicit_offset_observing(data, offset_seconds, warning)?,
        })
    }

    /// Prepare explicit inputs while retaining a caller-resolved instant verbatim.
    ///
    /// `data` has the civil, coordinate and configuration requirements of
    /// [`Self::from_civil_offset`]. `moment` supplies local/UTC ISO labels and a
    /// finite Julian day in UT days; it is moved into the prepared request.
    /// Neither its time conversion nor consistency with `data` is recomputed.
    /// In particular, its UTC label is not validated here. The CE weekday is
    /// parsed from `moment.local_iso`; the BCE weekday uses `moment.julian_day`
    /// shifted by longitude/360 days to recover the local mean day.
    ///
    /// # Errors
    ///
    /// A nonfinite Julian day is rejected before civil validation. Otherwise
    /// explicit-input/configuration/selection errors propagate as in
    /// [`Self::from_civil_offset`], except that offset and UTC-range conversion
    /// are bypassed. An unsupported CE local ISO label fails weekday parsing;
    /// no fallback instant is calculated.
    pub fn from_resolved_moment(
        data: &BirthData,
        moment: crate::foundation::time::ResolvedMoment,
    ) -> Result<Self> {
        Ok(Self {
            request: resolve::resolve_supplied_moment(data, moment)?,
        })
    }

    /// Take ownership of `request` after its ingress resolver has validated it.
    ///
    /// This internal constructor only wraps the resolved values. It does not
    /// revalidate, convert time, consult a clock or call a backend.
    pub(super) fn from_complete_request(request: ResolvedSubjectRequest) -> Self {
        Self { request }
    }

    /// Return the prepared instant as a Julian day in the backend's UT convention.
    ///
    /// This reads the stored day count; it does not convert to TT or reevaluate
    /// a calendar. For supplied moments it returns the caller's admitted value.
    pub fn julian_day(&self) -> f64 {
        self.request.moment.julian_day
    }

    /// Return the resolved local second, including a clock-filled second.
    pub fn civil_second(&self) -> u8 {
        self.request.civil.seconds
    }

    /// Return a copy with the BCE instant recomputed through `calendar`.
    ///
    /// `seconds` supplies the whole seconds of the original civil minute (0–59);
    /// the prepared civil labels do not retain that component separately.
    /// `calendar` supplies Julian-calendar forward/reverse conversion using
    /// astronomical years. Longitude-LMT arithmetic, whole-second ties-to-even
    /// offset rounding, ISO formatting and weekday selection remain in Core.
    /// No timezone, location or chart configuration is resolved again.
    ///
    /// CE input returns an unchanged clone without validating `seconds` or
    /// invoking `calendar`. BCE input replaces only the moment and weekday in
    /// the clone; the original request remains unchanged even on failure.
    ///
    /// # Errors
    ///
    /// Invalid BCE civil components and calendar-service errors propagate
    /// without retrying the native calendar or another service.
    pub fn with_bce_calendar(
        &self,
        seconds: u8,
        calendar: &dyn crate::foundation::time::birth_conversion::BceCalendar,
    ) -> Result<Self> {
        if self.request.civil.year >= 1 {
            return Ok(self.clone());
        }
        let civil = &self.request.civil;
        let moment = crate::foundation::time::birth_conversion::bce_with_calendar(
            (
                civil.year,
                civil.month,
                civil.day,
                civil.hour,
                civil.minute,
                seconds,
            ),
            self.request.location.lng,
            calendar,
        )?;
        let mut prepared = self.clone();
        prepared.request.civil.seconds = seconds;
        prepared.request.civil.day_of_week = crate::foundation::time::weekday_from_julian_day(
            moment.julian_day + self.request.location.lng / 15.0 / 24.0,
        )
        .to_owned();
        prepared.request.moment = moment;
        Ok(prepared)
    }

    /// Calculate a subject with `backend`, without custom projection callbacks.
    ///
    /// Houses and required positions must succeed; optional bodies/enrichments
    /// keep their warning/omission policies. Sect failure can assume diurnal,
    /// and unavailable sidereal metadata can remain absent. No default engine
    /// is selected and this boundary never retries with another engine.
    ///
    /// # Returns
    ///
    /// An outcome whose `result` contains the subject or calculation error and
    /// whose `effects` retain degraded decisions in execution order, including
    /// on failure. Native fixed-star magnitudes are kept unchanged. See
    /// [`PreparedSubject`] for trace-guard lifetime and callback ownership.
    pub fn calculate<B: EphemerisBackend + ?Sized>(&self, backend: &B) -> CalculationOutcome {
        let _scope = backend.begin_trace_scope();
        let mut observer = |_: &CalculationEffect| Ok(());
        let mut magnitude_reader = |_: &str, native| Ok(native);
        let execution = pipeline::Execution::new(&mut observer, &mut magnitude_reader);
        pipeline::execute_configured(backend, self.request.clone(), execution)
    }

    /// Calculate while reporting each recorded degradation to `observer`.
    ///
    /// `backend` and the returned outcome follow [`Self::calculate`]. `observer`
    /// borrows each [`CalculationEffect`] immediately after it is recorded and
    /// before the next stage; a backend call that caused it has already returned.
    /// It is not a callback for every warning or successful point. Returning an
    /// error stops this execution and places that error in `result`, retaining
    /// the triggering effect and any earlier effects. It runs without a held
    /// native lock; see [`PreparedSubject`] for borrowing and unwind behavior.
    pub fn calculate_observing<B: EphemerisBackend + ?Sized>(
        &self,
        backend: &B,
        mut observer: impl FnMut(&CalculationEffect) -> Result<()>,
    ) -> CalculationOutcome {
        let _scope = backend.begin_trace_scope();
        let mut magnitude_reader = |_: &str, native| Ok(native);
        let execution = pipeline::Execution::new(&mut observer, &mut magnitude_reader);
        pipeline::execute_configured(backend, self.request.clone(), execution)
    }

    /// Calculate with per-star visual-magnitude projection.
    ///
    /// `backend`, `observer` and the outcome follow [`Self::calculate_observing`].
    /// `magnitude_reader` receives the trimmed catalog query (underscores changed
    /// to spaces) and the native optional magnitude after a successful star read,
    /// before point construction or the next star. It returns a dimensionless
    /// visual magnitude (lower means brighter); `Ok(None)` leaves it absent,
    /// with no fallback read. Positions and their frames remain backend-owned.
    /// A reader error aborts, retaining earlier effects. Both callbacks are
    /// invocation-local borrows as described on [`PreparedSubject`].
    pub fn calculate_with_star_magnitudes<B: EphemerisBackend + ?Sized>(
        &self,
        backend: &B,
        mut observer: impl FnMut(&CalculationEffect) -> Result<()>,
        mut magnitude_reader: impl FnMut(&str, Option<f64>) -> Result<Option<f64>>,
    ) -> CalculationOutcome {
        let _scope = backend.begin_trace_scope();
        let execution = pipeline::Execution::new(&mut observer, &mut magnitude_reader);
        pipeline::execute_configured(backend, self.request.clone(), execution)
    }

    /// Calculate with an optional fixed-star acquisition service.
    ///
    /// # Arguments
    ///
    /// - `backend`: configured services for houses, ordinary positions and
    ///   enrichment, also used for stars when `star_reader` is `None`.
    /// - `observer`: degradation callback as in [`Self::calculate_observing`].
    /// - `magnitude_reader`: metadata callback as in
    ///   [`Self::calculate_with_star_magnitudes`]; bypassed when this method has
    ///   a supplied `star_reader`, whose sample already carries its magnitude.
    /// - `star_reader`: receives trimmed display name, catalog query with
    ///   underscores replaced by spaces, and a borrowed UT [`crate::backend::PositionRequest`].
    ///   Return a [`super::SubjectStarSample`] in that request's zodiac and
    ///   perspective, with angles in degrees and speed in degrees/day, or
    ///   `Ok(None)` to omit the entry. Missing metadata stays absent.
    ///
    /// Names are deduplicated by lowercase slug (spaces/hyphens become
    /// underscores); blanks are skipped. A partial supplied-reader result records
    /// an incomplete-star effect before later stages. A reader or observer error
    /// aborts with prior effects retained. No callback is retained and no native
    /// lock spans one; see [`PreparedSubject`] for the shared ownership contract.
    pub fn calculate_with_star_readers<B: EphemerisBackend + ?Sized>(
        &self,
        backend: &B,
        observer: impl FnMut(&CalculationEffect) -> Result<()>,
        magnitude_reader: impl FnMut(&str, Option<f64>) -> Result<Option<f64>>,
        star_reader: Option<&mut SubjectStarReader<'_>>,
    ) -> CalculationOutcome {
        let _scope = backend.begin_trace_scope();
        let mut observer = observer;
        let mut magnitude_reader = magnitude_reader;
        let execution = pipeline::Execution::new(&mut observer, &mut magnitude_reader)
            .with_star_reader(star_reader);
        pipeline::execute_configured(backend, self.request.clone(), execution)
    }

    /// Calculate with a late, execution-only fixed-star selection.
    ///
    /// `backend`, `observer`, `magnitude_reader`, `star_reader` and the outcome
    /// follow [`Self::calculate_with_star_readers`]. If present, `star_selector`
    /// runs once after houses and sect (including its observer), before planets.
    /// Its owned names replace this execution's star list, not the prepared
    /// request; the usual trim/dedup/catalog-query policy still applies. `None`
    /// keeps the prepared selection. A selection error aborts before planets
    /// with prior effects retained. All hooks borrow only for the current call.
    pub fn calculate_with_late_star_selection<B: EphemerisBackend + ?Sized>(
        &self,
        backend: &B,
        observer: impl FnMut(&CalculationEffect) -> Result<()>,
        magnitude_reader: impl FnMut(&str, Option<f64>) -> Result<Option<f64>>,
        star_reader: Option<&mut SubjectStarReader<'_>>,
        star_selector: Option<&mut dyn FnMut() -> Result<Vec<String>>>,
    ) -> CalculationOutcome {
        let _scope = backend.begin_trace_scope();
        let mut observer = observer;
        let mut magnitude_reader = magnitude_reader;
        let execution = pipeline::Execution::new(&mut observer, &mut magnitude_reader)
            .with_star_reader(star_reader)
            .with_hooks(super::preparation::CalculationHooks {
                star_selector,
                ..Default::default()
            });
        pipeline::execute_configured(backend, self.request.clone(), execution)
    }

    /// Calculate with late star selection and a success-path completion hook.
    ///
    /// Arguments through `star_selector` follow
    /// [`Self::calculate_with_late_star_selection`]. `star_completion`, when
    /// present, runs after fixed-star reads and any incomplete-star observer,
    /// before provenance, enrichment and sidereal metadata. Earlier errors skip
    /// it; its own error aborts with prior effects retained. It is not an RAII
    /// cleanup guard and is not called on unwinding. `None` performs no extra
    /// completion work. Trace-guard cleanup is separate and always follows the
    /// scope lifetime described on [`PreparedSubject`].
    pub fn calculate_with_star_hooks<B: EphemerisBackend + ?Sized>(
        &self,
        backend: &B,
        observer: impl FnMut(&CalculationEffect) -> Result<()>,
        magnitude_reader: impl FnMut(&str, Option<f64>) -> Result<Option<f64>>,
        star_reader: Option<&mut SubjectStarReader<'_>>,
        star_selector: Option<&mut dyn FnMut() -> Result<Vec<String>>>,
        star_completion: Option<&mut dyn FnMut() -> Result<()>>,
    ) -> CalculationOutcome {
        let _scope = backend.begin_trace_scope();
        let mut observer = observer;
        let mut magnitude_reader = magnitude_reader;
        let execution = pipeline::Execution::new(&mut observer, &mut magnitude_reader)
            .with_star_reader(star_reader)
            .with_hooks(super::preparation::CalculationHooks {
                star_selector,
                star_completion,
                ayanamsa: None,
            });
        pipeline::execute_configured(backend, self.request.clone(), execution)
    }

    /// Calculate with selection, completion and ayanamsa presentation hooks.
    ///
    /// `backend`, `observer`, `magnitude_reader` and `star_reader` follow
    /// [`Self::calculate_with_star_readers`]. `hooks` supplies the optional stages
    /// documented by [`super::preparation::CalculationHooks`]: selection before
    /// planets, completion after stars, then ayanamsa before enrichment. A
    /// supplied ayanamsa hook replaces only native metadata acquisition; it does
    /// not change calculated longitudes or populate the typed subject's
    /// ayanamsa field. A caller's external model overlay is a separate operation.
    /// Callback errors abort and retain effects; all borrows end on return.
    pub fn calculate_with_projection<B: EphemerisBackend + ?Sized>(
        &self,
        backend: &B,
        mut observer: impl FnMut(&CalculationEffect) -> Result<()>,
        mut magnitude_reader: impl FnMut(&str, Option<f64>) -> Result<Option<f64>>,
        star_reader: Option<&mut SubjectStarReader<'_>>,
        hooks: super::preparation::CalculationHooks<'_, '_, '_>,
    ) -> CalculationOutcome {
        let _scope = backend.begin_trace_scope();
        let execution = pipeline::Execution::new(&mut observer, &mut magnitude_reader)
            .with_star_reader(star_reader)
            .with_hooks(hooks);
        pipeline::execute_configured(backend, self.request.clone(), execution)
    }
    /// Calculate while projecting house and successful Sun/Moon production events.
    ///
    /// Arguments through `hooks` follow [`Self::calculate_with_projection`].
    /// `projector` optionally borrows each [`super::preparation::LuminaryEvent`]
    /// at its production stage; `None` disables these notifications. It observes
    /// already computed geometry, not a second astronomy service. Hook errors
    /// abort with prior effects retained; external model writes are not undone.
    /// This method does not enable ordinary-model or fixed-star event flags.
    pub fn calculate_with_luminaries<B: EphemerisBackend + ?Sized>(
        &self,
        backend: &B,
        mut observer: impl FnMut(&CalculationEffect) -> Result<()>,
        mut magnitude_reader: impl FnMut(&str, Option<f64>) -> Result<Option<f64>>,
        star_reader: Option<&mut SubjectStarReader<'_>>,
        hooks: super::preparation::CalculationHooks<'_, '_, '_>,
        projector: Option<&mut super::preparation::LuminaryProjector<'_>>,
    ) -> CalculationOutcome {
        let _scope = backend.begin_trace_scope();
        let execution = pipeline::Execution::new(&mut observer, &mut magnitude_reader)
            .with_star_reader(star_reader)
            .with_hooks(hooks)
            .with_live(super::preparation::LiveSubjectHooks {
                luminaries: projector,
                ..Default::default()
            });
        pipeline::execute_configured(backend, self.request.clone(), execution)
    }
    /// Calculate with live point, lunar and model-copy presentation stages.
    ///
    /// Arguments through `hooks` follow [`Self::calculate_with_projection`].
    /// `live` carries the callbacks and branch flags documented by
    /// [`super::preparation::LiveSubjectHooks`]. Its lunar callback follows star
    /// completion and the ayanamsa hook, before enrichment, and replaces the
    /// later native phase branch. Model copy receives ordered computed deltas
    /// after motion classification when enabled, before native nutation.
    /// `raw_motion` instead skips native out-of-bounds/nutation work and
    /// pre-copy motion classification; its exact gates are documented on `live`.
    ///
    /// Projected model mutation never changes the checked geometry used by
    /// enrichment. Absent hooks retain native behavior subject to the explicit
    /// `live` flags. Errors abort with prior effects retained; callbacks borrow
    /// only for this call and external writes are not rolled back.
    pub fn calculate_with_lunar<B: EphemerisBackend + ?Sized>(
        &self,
        backend: &B,
        mut observer: impl FnMut(&CalculationEffect) -> Result<()>,
        mut magnitude_reader: impl FnMut(&str, Option<f64>) -> Result<Option<f64>>,
        star_reader: Option<&mut SubjectStarReader<'_>>,
        hooks: super::preparation::CalculationHooks<'_, '_, '_>,
        live: super::preparation::LiveSubjectHooks<'_, '_, '_, '_>,
    ) -> CalculationOutcome {
        let _scope = backend.begin_trace_scope();
        let execution = pipeline::Execution::new(&mut observer, &mut magnitude_reader)
            .with_star_reader(star_reader)
            .with_hooks(hooks)
            .with_live(live);
        pipeline::execute_configured(backend, self.request.clone(), execution)
    }
    /// Calculate with per-execution production and presentation callbacks.
    ///
    /// The execution can observe coincident cusp groups before house models,
    /// house-name capture before axes and finalized point selection after stars.
    /// With supplied production callbacks, a handled planet-group failure
    /// resumes at star completion, then ayanamsa, lunar hooks and enrichment.
    /// Prior writes and effects remain in the returned calculation outcome.
    /// The backend trace scope is restored on return or unwinding.
    pub fn calculate_with_execution<B: EphemerisBackend + ?Sized>(
        &self,
        backend: &B,
        execution: pipeline::Execution<'_>,
    ) -> CalculationOutcome {
        let _scope = backend.begin_trace_scope();
        pipeline::execute_configured(backend, self.request.clone(), execution)
    }
}

#[cfg(test)]
mod warning_tests {
    use super::*;
    use crate::{
        KerykeionError,
        foundation::{points::AstrologicalPoint, systems::Perspective},
    };

    fn input() -> BirthData {
        BirthData {
            year: Some(2000),
            month: Some(1),
            day: Some(1),
            hour: Some(12),
            minute: Some(0),
            lat: Some(0.0),
            lng: Some(0.0),
            tz_str: Some("UTC".into()),
            perspective_type: Perspective::Heliocentric,
            active_points: Some(vec![
                AstrologicalPoint::Sun,
                AstrologicalPoint::Moon,
                AstrologicalPoint::TrueNorthLunarNode,
            ]),
            ..Default::default()
        }
    }

    #[test]
    fn local_selection_sink_preserves_order_and_prepared_instant() {
        let data = input();
        let native = PreparedSubject::from_civil_offset(&data, 0).unwrap();
        let mut warnings = Vec::new();
        let local = PreparedSubject::from_civil_offset_with_warnings(&data, 0, &mut |message| {
            warnings.push(message.to_owned());
            Ok(())
        })
        .unwrap();
        assert_eq!(native.julian_day().to_bits(), local.julian_day().to_bits());
        assert_eq!(warnings.len(), 2);
        assert!(warnings[0].starts_with("Excluding ['Sun']"));
        assert!(warnings[1].starts_with("Excluding ['True_North_Lunar_Node']"));
    }

    #[test]
    fn selection_sink_failure_precedes_later_offset_validation() {
        let mut calls = 0;
        let error = PreparedSubject::from_civil_offset_with_warnings(&input(), 86400, &mut |_| {
            calls += 1;
            Err(KerykeionError::ApplicationError(
                "owned selection failure".into(),
            ))
        })
        .unwrap_err();
        assert_eq!(calls, 1);
        assert_eq!(
            error,
            KerykeionError::ApplicationError("owned selection failure".into())
        );
    }
}
