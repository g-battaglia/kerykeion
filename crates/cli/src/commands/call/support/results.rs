//! Real reportable factory results before shared selected call emission.
//!
//! Existing argument/profile/factory owners perform acquisition. The opaque
//! owned model moves to the same selected renderer used by technique commands;
//! no report, JSON view or format refusal is evaluated before the factory.
use super::{CallArgs, GlobalFlags, KerykeionError, Outcome};
use crate::call::cli_call::InvokePlan;
use crate::{
    call_techniques::payload::{Acquired, Model as PayloadModel, Product},
    cmd_techniques::simple::Model,
};
use kerykeion_core::{
    analysis::{horary::HoraryIndicatorsFactory, receptions::MutualReceptionsFactory},
    techniques::{firdaria::FirdariaFactory, profections::ProfectionsFactory},
};

/// Finite migrated report-result family; all other target owners stay separate.
pub(super) fn supports(spec: &str) -> bool {
    crate::call_bare::owns(spec)
        || crate::call_charts::owns(spec)
        || crate::call_subjects::owns(spec)
        || crate::call_techniques::owns(spec)
        || reportable_supports(spec)
}
/// The existing four reportable result factories with subject acquisition.
/// This selector is shared by actual dispatch and registry ownership checking.
pub(super) fn reportable_supports(spec: &str) -> bool {
    matches!(
        spec,
        "ProfectionsFactory.from_subject"
            | "FirdariaFactory.from_subject"
            | "MutualReceptionsFactory.from_subject"
            | "HoraryIndicatorsFactory.from_subject"
    )
}

/// One public invocation's original plan and output/profile services.
pub(super) struct Invocation<'a> {
    pub(super) profiles: &'a crate::profiles::StoredProfiles<'a>,
    pub(super) invoked: &'a InvokePlan,
    pub(super) flags: &'a CallArgs,
    pub(super) globals: GlobalFlags,
    pub(super) stdout_is_tty: bool,
    pub(super) env_format: Option<&'a str>,
    pub(super) store_override: Option<&'a std::path::Path>,
    pub(super) warning_output: Option<&'a dyn crate::warning_output::WarningOutput>,
}
impl Invocation<'_> {
    pub(super) fn execute(self) -> Outcome {
        match self.run() {
            Ok(outcome) | Err(outcome) => outcome,
        }
    }

    fn fail(&self, error: KerykeionError) -> Outcome {
        crate::fail_with(&error, self.globals.traceback)
    }

    fn run(&self) -> Result<Outcome, Outcome> {
        let model = self.acquire()?;
        let format = crate::resolve_format(
            self.flags.format.as_deref(),
            self.flags.output.as_deref(),
            self.env_format,
            self.stdout_is_tty,
        )
        .map_err(|error| model.forward(self.fail(error)))?;
        Ok(model.emit(format, self.flags, self.globals))
    }

    fn acquire(&self) -> Result<Box<Acquired>, Outcome> {
        // Select before acquiring: only one full native result crosses the
        // owning boundary, regardless of how many factory families are wired.
        let acquire: fn(&Self) -> Result<Acquired, Outcome> =
            if crate::call_bare::owns(&self.invoked.spec) {
                Self::acquire_bare
            } else if crate::call_charts::owns(&self.invoked.spec) {
                Self::acquire_charts
            } else if crate::call_subjects::owns(&self.invoked.spec) {
                Self::acquire_subjects
            } else if crate::call_techniques::owns(&self.invoked.spec) {
                Self::acquire_techniques
            } else {
                Self::acquire_reportable
            };
        acquire(self).map(Box::new)
    }
}
impl Invocation<'_> {
    /// Forward bare acquisition without retaining unrelated model temporaries.
    fn acquire_bare(&self) -> Result<Acquired, Outcome> {
        crate::call_bare::acquire(self.invoked, self.globals)
    }
    /// Forward subject acquisition without carrying another family's model.
    /// The existing owner retains admission, callbacks, errors and cleanup.
    fn acquire_subjects(&self) -> Result<Acquired, Outcome> {
        crate::call_subjects::acquire(
            self.profiles,
            self.invoked,
            self.globals,
            self.store_override,
        )
    }
    /// Forward technique acquisition without constructing unrelated models.
    /// The actual factory owner and its original invocation values are unchanged.
    fn acquire_techniques(&self) -> Result<Acquired, Outcome> {
        match self.warning_output {
            Some(output) => crate::call_techniques::acquire_with_warning_output(
                self.profiles,
                self.invoked,
                self.globals,
                self.store_override,
                Some(output),
            ),
            None => crate::call_techniques::acquire(
                self.profiles,
                self.invoked,
                self.globals,
                self.store_override,
            ),
        }
    }
    /// Retain actual chart callable results in their own acquisition frame.
    /// Other families do not construct unrelated chart/payload temporaries.
    fn acquire_charts(&self) -> Result<Acquired, Outcome> {
        let acquired = crate::call_charts::acquire(
            self.profiles,
            self.invoked,
            self.globals,
            self.store_override,
        )?;
        let model = match acquired.model {
            crate::call_charts::Model::ChartData(value) => PayloadModel::ChartData(value),
            crate::call_charts::Model::Text(value) => PayloadModel::Text(value),
            crate::call_charts::Model::None => PayloadModel::None,
            crate::call_charts::Model::Dominants(value) => PayloadModel::Dominants(*value),
            crate::call_charts::Model::Moon(value) => PayloadModel::Moon(value),
        };
        let product = Product::plain(model).with_stdout(acquired.stdout);
        Ok(match acquired.backend {
            Some(backend) => Acquired::new(product, backend),
            None => Acquired::without_backend(product),
        })
    }
    /// Acquire the original four reportable models in their own native frame.
    /// Shared signature binding follows supplied-profile acquisition and precedes
    /// body options. Other result families never carry these factories' unused
    /// result temporaries while acquiring their models.
    fn acquire_reportable(&self) -> Result<Acquired, Outcome> {
        // Coercion has completed. Without a supplied profile, static method
        // binding precedes the store/backend body services. A supplied profile
        // still resolves once before binding at the original subject stage.
        if !self
            .invoked
            .kwargs
            .iter()
            .any(|(_, value)| matches!(value, super::CallArgValue::Subject(_)))
        {
            crate::call_charts::call_required_arguments(self.invoked, false)
                .map_err(|error| self.fail(error))?;
        }
        let store = crate::resolve_store(self.store_override, self.globals.traceback)?;
        let backend = crate::current_backend(self.globals.traceback)?;
        let spec = self.invoked.spec.as_str();
        let fields = &self.invoked.kwargs;
        let subject = crate::call_subject_slot(
            self.profiles,
            &backend,
            &store,
            crate::CallSubjectSlot {
                spec,
                name: "subject",
                profile_flag: "-s",
                kwargs: fields,
            },
            self.globals.traceback,
        )?;
        if self
            .invoked
            .kwargs
            .iter()
            .any(|(_, value)| matches!(value, super::CallArgValue::Subject(_)))
        {
            crate::call_charts::call_required_arguments(self.invoked, false)
                .map_err(|error| self.fail(error))?;
        }
        let model = match spec {
            "ProfectionsFactory.from_subject" => {
                let target_date = super::call_opt_string(spec, fields, "target_date")
                    .map_err(|error| self.fail(error))?;
                let before = super::call_int_or(spec, fields, "years_before", 3)
                    .map_err(|error| self.fail(error))?;
                let after = super::call_int_or(spec, fields, "years_after", 4)
                    .map_err(|error| self.fail(error))?;
                Model::Profections(
                    ProfectionsFactory::from_subject_with_clock(
                        &subject,
                        target_date.as_deref(),
                        before,
                        after,
                        crate::invocation_services::now_utc,
                    )
                    .map_err(|error| self.fail(error))?,
                )
            }
            "FirdariaFactory.from_subject" => {
                let target_date = super::call_opt_string(spec, fields, "target_date")
                    .map_err(|error| self.fail(error))?;
                let cap = super::call_int_or(spec, fields, "life_cap_years", 120)
                    .map_err(|error| self.fail(error))?;
                Model::Firdaria(
                    FirdariaFactory::from_subject_with_clock(
                        &subject,
                        target_date.as_deref(),
                        cap,
                        crate::invocation_services::now_utc,
                    )
                    .map_err(|error| self.fail(error))?,
                )
            }
            "MutualReceptionsFactory.from_subject" => Model::Receptions(
                MutualReceptionsFactory::from_subject(&subject)
                    .map_err(|error| self.fail(error))?,
            ),
            "HoraryIndicatorsFactory.from_subject" => {
                let moon_void = super::call_opt_bool(spec, fields, "is_moon_void")
                    .map_err(|error| self.fail(error))?;
                Model::Horary(
                    HoraryIndicatorsFactory::from_subject(&subject, moon_void)
                        .map_err(|error| self.fail(error))?,
                )
            }
            _ => {
                return Err(self.fail(KerykeionError::InternalError(
                    "unsupported report-result family".into(),
                )));
            }
        };
        Ok(Acquired::new(
            Product::plain(PayloadModel::Simple(model)),
            backend,
        ))
    }
}
