//! Reusable chart-analysis configuration over the canonical chart algorithms.

use crate::foundation::models::Subject;
use crate::subjects::chart_data::{ChartData, ChartDataOptions, ChartType};
use crate::subjects::composite::CompositeSubject;
use crate::techniques::returns::ReturnSubject;
use crate::{Result, subjects::chart_data};

/// Assemble computed subjects with reusable analysis configuration.
///
/// Unlike a namespace emulating Python classmethods, this factory owns optional
/// analysis options. [`Self::new`] uses method-specific defaults: house comparison
/// enabled, generic relationship scoring opt-in, synastry convenience scoring on.
/// [`Self::with_options`] selects an explicit profile for all subsequent calls;
/// per-call `*_with_options` overrides it completely, without merging flags.
///
/// No ephemeris backend, clock, transport or recast is involved. The canonical
/// algorithms retain ordering, roles, metadata, diagnostics and errors. Composite
/// and return inputs are typed; an ordinary subject cannot fabricate their metadata.
#[derive(Default)]
pub struct ChartDataFactory {
    options: Option<ChartDataOptions>,
}

impl ChartDataFactory {
    /// Use each chart method's documented defaults, without doing any analysis.
    pub fn new() -> Self {
        Self::default()
    }

    /// Own a reusable, explicit analysis profile. Validation remains per-call.
    /// All flags are authoritative, including false and explicit empty filters.
    pub fn with_options(options: ChartDataOptions) -> Self {
        Self {
            options: Some(options),
        }
    }

    /// Use an explicit profile or lazily construct this method's defaults.
    /// The closure calls the canonical assembler once; options are never merged.
    fn configured(
        &self,
        defaults: fn() -> ChartDataOptions,
        assemble: impl FnOnce(&ChartDataOptions) -> Result<ChartData>,
    ) -> Result<ChartData> {
        match &self.options {
            Some(options) => assemble(options),
            None => assemble(&defaults()),
        }
    }

    /// Dispatch ordinary subjects; default score off, house comparison on.
    /// Use typed composite/return methods for those inputs. Domains and errors:
    /// [`chart_data::create_chart_data`].
    pub fn chart(
        &self,
        kind: ChartType,
        first: &Subject,
        second: Option<&Subject>,
    ) -> Result<ChartData> {
        self.configured(ChartDataOptions::with_defaults, |options| {
            self.chart_with_options(kind, first, second, options)
        })
    }
    /// Dispatch with a complete per-call profile, overriding factory configuration.
    /// See [`chart_data::create_chart_data`] for domains, frames and errors.
    pub fn chart_with_options(
        &self,
        kind: ChartType,
        first: &Subject,
        second: Option<&Subject>,
        options: &ChartDataOptions,
    ) -> Result<ChartData> {
        chart_data::create_chart_data(kind, first, second, options)
    }
    /// Natal analysis with wide orbs, luminary bonus and weighted distributions.
    /// See [`chart_data::create_natal_chart_data`] for the full algorithm and errors.
    pub fn natal(&self, subject: &Subject) -> Result<ChartData> {
        self.configured(ChartDataOptions::with_defaults, |options| {
            self.natal_with_options(subject, options)
        })
    }
    /// Natal analysis with all per-call options explicit, without recasting.
    /// See [`chart_data::create_natal_chart_data`] for filtering, domains and errors.
    pub fn natal_with_options(
        &self,
        subject: &Subject,
        options: &ChartDataOptions,
    ) -> Result<ChartData> {
        chart_data::create_natal_chart_data(subject, options)
    }
    /// Synastry with both charts fixed; default house comparison and score on.
    /// This differs from generic dispatch. See [`chart_data::create_synastry_chart_data`].
    pub fn synastry(&self, first: &Subject, second: &Subject) -> Result<ChartData> {
        self.configured(ChartDataOptions::synastry_defaults, |options| {
            self.synastry_with_options(first, second, options)
        })
    }
    /// Synastry with explicit per-call options, including score false.
    /// See [`chart_data::create_synastry_chart_data`] for frame gates and errors.
    pub fn synastry_with_options(
        &self,
        first: &Subject,
        second: &Subject,
        options: &ChartDataOptions,
    ) -> Result<ChartData> {
        chart_data::create_synastry_chart_data(first, second, options)
    }
    /// Transit analysis with natal fixed/transit moving and predictive defaults.
    /// See [`chart_data::create_transit_chart_data`] for domains and errors.
    pub fn transit(&self, natal: &Subject, transit: &Subject) -> Result<ChartData> {
        self.configured(ChartDataOptions::with_defaults, |options| {
            self.transit_with_options(natal, transit, options)
        })
    }
    /// Transit analysis with explicit per-call options and unchanged roles.
    /// See [`chart_data::create_transit_chart_data`] for distributions, orbs and errors.
    pub fn transit_with_options(
        &self,
        natal: &Subject,
        transit: &Subject,
        options: &ChartDataOptions,
    ) -> Result<ChartData> {
        chart_data::create_transit_chart_data(natal, transit, options)
    }
    /// Progression analysis over an already computed progressed subject.
    /// See [`chart_data::create_progression_chart_data`] for domains and errors.
    pub fn progression(&self, natal: &Subject, progressed: &Subject) -> Result<ChartData> {
        self.configured(ChartDataOptions::with_defaults, |options| {
            self.progression_with_options(natal, progressed, options)
        })
    }
    /// Progression with all per-call options; never a second recast.
    /// See [`chart_data::create_progression_chart_data`] for its algorithm and errors.
    pub fn progression_with_options(
        &self,
        natal: &Subject,
        progressed: &Subject,
        options: &ChartDataOptions,
    ) -> Result<ChartData> {
        chart_data::create_progression_chart_data(natal, progressed, options)
    }
    /// Composite analysis with natal defaults and retained parent metadata.
    /// See [`chart_data::create_composite_chart_data`] for frame gates and errors.
    pub fn composite(&self, subject: &CompositeSubject) -> Result<ChartData> {
        self.configured(ChartDataOptions::with_defaults, |options| {
            self.composite_with_options(subject, options)
        })
    }
    /// Composite analysis with complete explicit per-call options.
    /// See [`chart_data::create_composite_chart_data`] for parent metadata and errors.
    pub fn composite_with_options(
        &self,
        subject: &CompositeSubject,
        options: &ChartDataOptions,
    ) -> Result<ChartData> {
        chart_data::create_composite_chart_data(subject, options)
    }
    /// Dual planetary-return analysis with predictive defaults and return kind.
    /// See [`chart_data::create_return_chart_data`] for roles, domains and errors.
    pub fn planetary_return(
        &self,
        natal: &Subject,
        returning: &ReturnSubject,
    ) -> Result<ChartData> {
        self.configured(ChartDataOptions::with_defaults, |options| {
            self.planetary_return_with_options(natal, returning, options)
        })
    }
    /// Dual return with explicit per-call options and unchanged metadata.
    /// See [`chart_data::create_return_chart_data`] for its full algorithm and errors.
    pub fn planetary_return_with_options(
        &self,
        natal: &Subject,
        returning: &ReturnSubject,
        options: &ChartDataOptions,
    ) -> Result<ChartData> {
        chart_data::create_return_chart_data(natal, returning, options)
    }
    /// Single return wheel with predictive defaults and retained return kind.
    /// See [`chart_data::create_single_wheel_return_chart_data`] for domains/errors.
    pub fn single_wheel_return(&self, returning: &ReturnSubject) -> Result<ChartData> {
        self.configured(ChartDataOptions::with_defaults, |options| {
            self.single_wheel_return_with_options(returning, options)
        })
    }
    /// Single return wheel honoring all explicit per-call options, no recast.
    /// See [`chart_data::create_single_wheel_return_chart_data`] for metadata/errors.
    pub fn single_wheel_return_with_options(
        &self,
        returning: &ReturnSubject,
        options: &ChartDataOptions,
    ) -> Result<ChartData> {
        chart_data::create_single_wheel_return_chart_data(returning, options)
    }
}
