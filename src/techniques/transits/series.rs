//! Transit snapshots and event scans over a calculated ephemeris grid.

use super::{
    TransitEventsRange, TransitMoment, TransitRuntime, TransitsFactory, TransitsRequest, assembly,
    refinement,
};
use crate::{
    Result,
    analysis::aspects::AspectRuntimeSettings,
    backend::EphemerisBackend,
    foundation::models::Subject,
    techniques::ephemeris::{EphemerisRequest, iter_series_subjects},
};

/// Analyze a moving sky without retaining a full subject for every instant.
///
/// The natal chart is fixed. Each request uses a single observer and calculation
/// frame for the moving chart. Civil days follow the observer's time zone,
/// while hours and minutes advance in UTC. The actual subject labels determine
/// event cadence, including variable gaps across daylight-saving changes.
///
/// Use [`TransitsFactory`] when the subjects are already available.
/// A new call to [`Self::moments`] or [`Self::events`] recalculates the series.
///
/// ```
/// use kerykeion_core::{Result, backend::EphemerisBackend, foundation::models::Subject};
/// use kerykeion_core::techniques::{
///     ephemeris::EphemerisRequest,
///     transits::{TransitSeries, TransitsRequest},
/// };
///
/// fn count_aspects(backend: &impl EphemerisBackend, natal: Subject, grid: EphemerisRequest)
///     -> Result<usize>
/// {
///     let series = TransitSeries::new(natal, grid, TransitsRequest::default())?;
///     let mut count = 0;
///     for moment in series.moments(backend, false)? {
///         count += moment?.aspects.len();
///     }
///     Ok(count)
/// }
/// ```
pub struct TransitSeries {
    /// Natal subject and validated aspect settings, with no stored moving charts.
    analysis: TransitsFactory,
    /// Shared observer, time bounds, step, limits and point selection.
    grid: EphemerisRequest,
}

impl TransitSeries {
    /// Configure a scan without acquiring a backend or calculating any positions.
    ///
    /// # Errors
    ///
    /// Returns an error when the supplied axis orb limit is nonpositive or
    /// nonfinite. Grid validation takes place when a calculation starts.
    pub fn new(natal: Subject, grid: EphemerisRequest, request: TransitsRequest) -> Result<Self> {
        Ok(Self {
            analysis: TransitsFactory::new(natal, Vec::new(), request)?,
            grid,
        })
    }

    /// Fixed reference chart, unchanged by a scan.
    pub fn natal(&self) -> &Subject {
        self.analysis.natal()
    }

    /// Yield aspects in grid order, optionally moving the calculated subject
    /// into each snapshot. Exhaust the iterator to receive diagnostics for
    /// the complete series. A partial iteration covers only the visited dates.
    ///
    /// # Errors
    ///
    /// Invalid bounds, sample limits or civil times fail before iteration.
    /// Each row can return a subject, frame, aspect or time-label error.
    /// Stop at the first failure if the result must cover the entire range.
    pub fn moments<B: EphemerisBackend + ?Sized>(
        &self,
        backend: &B,
        include_subjects: bool,
    ) -> Result<impl ExactSizeIterator<Item = Result<TransitMoment>>> {
        let rows = iter_series_subjects(backend, &self.grid, Some(self.grid.is_dst))?;
        let count = rows.len();
        let options = self.analysis.aspect_options();
        let settings = AspectRuntimeSettings::default();
        let runtime = TransitRuntime::default();
        let mut dates = Vec::with_capacity(count);
        let mut first = None;
        Ok(rows.map(move |row| {
            let (_, sample) = row?;
            // Every chart uses the same frame. Point availability diagnostics
            // refer to the first chart, but cadence uses every UTC label.
            let frame = first.get_or_insert_with(|| Box::new(sample.clone()));
            let date = sample.iso_formatted_utc_datetime.clone();
            dates.push(date.clone());
            if dates.len() == count {
                let labels = dates.iter().map(String::as_str);
                assembly::series_warnings(
                    &self.analysis,
                    std::slice::from_ref(frame.as_ref()),
                    labels.clone(),
                    &mut assembly::native_warning,
                )?;
                refinement::undersampled(&self.analysis, labels, &runtime)?;
            }
            let aspects =
                refinement::sample_aspects(&self.analysis, &sample, &options, &settings, &runtime)?;
            Ok(TransitMoment {
                date,
                aspects,
                subject: include_subjects.then(|| Box::new(sample)),
            })
        }))
    }

    /// Group consecutive in-orb samples into chronological passes. Memory
    /// grows with the grid and the in-orb readings. No moving chart is kept
    /// in an event. With `Some(iterations)`, refine the minimum in each
    /// bracket for apparent and true geocentric charts. Only a smaller orb
    /// replaces the coarse result. Other perspectives keep their sampled values.
    ///
    /// # Errors
    ///
    /// Propagates [`Self::moments`] errors, invalid event times and checked
    /// date arithmetic failures. No partial event list is returned.
    pub fn events<B: EphemerisBackend>(
        &self,
        backend: &B,
        refinement_iterations: Option<usize>,
    ) -> Result<TransitEventsRange> {
        let moments = self.moments(backend, false)?;
        let mut refine = |names: [&str; 3], dates: [&str; 2], count| {
            refinement::refine(&self.analysis, backend, names, dates, count)
        };
        refinement::events_from_moments(
            &self.analysis,
            moments,
            &TransitRuntime::default(),
            refinement_iterations.map(|_| &mut refine as &mut refinement::Refiner<'_>),
            refinement_iterations.unwrap_or_default(),
        )
    }
}
