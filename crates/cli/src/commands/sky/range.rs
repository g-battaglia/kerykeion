//! Existing native range/configuration/factory services for sky commands.
//!
//! The shared range driver owns ordering. These services retain the selected
//! backend and original core query; all event searches keep their own engines.

use crate::call::cli_sky::RangeQuery;
use crate::output::subject_json::LunationsJson;
use crate::{
    BackendPairSpeeds, CliBackend, GlobalFlags, LunationFinderFactory, MundaneAspectFactory,
    Outcome, RetrogradeStationFactory, SignIngressFactory, SkyFlags, ZodiacType, aspect_names,
    collect_sky_flags, current_backend, fail_with, parse_aspects_opt, range_query, split_csv_opt,
};
use kerykeion_core::foundation::systems::parse_search_zodiac;
use kerykeion_core::sky::mundane_aspects::MundaneSearchOptions;

/// Actual computed collections, without precomputed display representations.
pub(super) enum Model {
    Lunations(kerykeion_core::sky::lunations::LunationsCollection),
    Ingresses(kerykeion_core::sky::ingresses::SignIngressesCollection),
    SignPeriods(kerykeion_core::sky::ingresses::SignPeriodsCollection),
    Stations(kerykeion_core::sky::stations::StationsCollection),
    RetrogradePeriods(kerykeion_core::sky::stations::RetrogradePeriodsCollection),
    Mundane(kerykeion_core::sky::mundane_aspects::MundaneAspectsCollection),
}
impl super::rendering::Payload for Model {
    /// Serialize the borrowed selected collection with Source JSON defaults.
    fn json_output(&self, envelope: bool) -> Result<String, crate::profiles::EnvelopeError> {
        match self {
            Self::Lunations(model) => {
                crate::chart_output::typed_json_output(&LunationsJson(model), envelope, &[])
            }
            Self::Ingresses(model) => crate::chart_output::typed_json_output(model, envelope, &[]),
            Self::SignPeriods(model) => {
                crate::chart_output::typed_json_output(model, envelope, &[])
            }
            Self::Stations(model) => crate::chart_output::typed_json_output(model, envelope, &[]),
            Self::RetrogradePeriods(model) => {
                crate::chart_output::typed_json_output(model, envelope, &[])
            }
            Self::Mundane(model) => crate::chart_output::typed_json_output(model, envelope, &[]),
        }
    }
    /// Current canonical class spelling for the existing context refusal.
    fn class(&self) -> &'static str {
        match self {
            Self::Lunations(_) => "LunationsCollectionModel",
            Self::Ingresses(_) => "SignIngressesCollectionModel",
            Self::SignPeriods(_) => "SignPeriodsCollectionModel",
            Self::Stations(_) => "RetrogradeStationsCollectionModel",
            Self::RetrogradePeriods(_) => "RetrogradePeriodsCollectionModel",
            Self::Mundane(_) => "MundaneAspectsCollectionModel",
        }
    }
}

/// The four commands sharing the ISO-range application stages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RangeCommand {
    Lunations,
    Ingresses,
    Stations,
    Mundane,
}

impl RangeCommand {
    /// Original command spelling used by range diagnostics.
    fn name(self) -> &'static str {
        match self {
            Self::Lunations => "lunations",
            Self::Ingresses => "ingresses",
            Self::Stations => "stations",
            Self::Mundane => "mundane",
        }
    }

    fn accepts_periods(self) -> bool {
        matches!(self, Self::Ingresses | Self::Stations)
    }
}

/// Original optional CSV operands, including the mundane aspect-name pack.
pub(super) struct Lists {
    entries: Option<Vec<String>>,
    aspects: Option<Vec<String>>,
}
/// Assigned range/configuration and original resolved list operands.
pub(super) struct Query {
    range: RangeQuery,
    lists: Lists,
}
/// Selected native backend and factory branch, retained through emission.
pub(super) struct Search {
    backend: CliBackend,
    command: RangeCommand,
    periods: bool,
    mundane: Option<(
        ZodiacType,
        Option<kerykeion_core::foundation::systems::SiderealMode>,
    )>,
}
/// Original standalone output context; no format is selected before acquisition.
pub(super) struct Services<'a> {
    pub(super) stdout_is_tty: bool,
    pub(super) env_format: Option<&'a str>,
    pub(super) globals: GlobalFlags,
}
impl Services<'_> {
    fn run(&self, flags: &SkyFlags, command: RangeCommand) -> Result<Outcome, Outcome> {
        let lists = self.lists(flags, command)?;
        let query = self.query(flags, command, lists)?;
        let periods = command.accepts_periods() && flags.periods;
        let search = self.search(command, periods, &query)?;
        let model = self.acquire(&query, &search)?;
        Ok(super::rendering::emit(
            &model,
            flags,
            self.stdout_is_tty,
            self.env_format,
            self.globals,
        ))
    }

    fn lists(&self, flags: &SkyFlags, command: RangeCommand) -> Result<Lists, Outcome> {
        let entries = split_csv_opt(if command == RangeCommand::Lunations {
            &flags.phase
        } else {
            &flags.planets
        });
        let aspects = if command == RangeCommand::Mundane {
            let parsed = parse_aspects_opt(&flags.aspects, self.globals.traceback)?;
            aspect_names(parsed.as_deref(), "mundane aspects")
                .map_err(|error| fail_with(&error, self.globals.traceback))?
        } else {
            None
        };
        Ok(Lists { entries, aspects })
    }
    fn query(
        &self,
        flags: &SkyFlags,
        command: RangeCommand,
        lists: Lists,
    ) -> Result<Query, Outcome> {
        range_query(
            command.name(),
            flags.from.as_deref(),
            flags.to.as_deref(),
            flags.zodiac.as_deref(),
            flags.sidereal_mode.as_deref(),
        )
        .map(|range| Query { range, lists })
        .map_err(|error| fail_with(&error, self.globals.traceback))
    }
    fn search(
        &self,
        command: RangeCommand,
        periods: bool,
        query: &Query,
    ) -> Result<Search, Outcome> {
        let backend = current_backend(self.globals.traceback)?;
        let mundane = if command == RangeCommand::Mundane {
            Some(super::sky_provider_config(
                query.range.zodiac_type.as_deref().unwrap_or("Tropical"),
                query.range.sidereal_mode.as_deref(),
                self.globals.traceback,
            )?)
        } else {
            None
        };
        Ok(Search {
            backend,
            command,
            periods,
            mundane,
        })
    }
    fn acquire(&self, query: &Query, search: &Search) -> Result<Model, Outcome> {
        let range = &query.range;
        let entries = query
            .lists
            .entries
            .as_ref()
            .map(|items| items.iter().map(String::as_str).collect::<Vec<_>>());
        let entries = entries.as_deref();
        let zodiac = range.zodiac_type.as_deref().unwrap_or("Tropical");
        let sidereal = range.sidereal_mode.as_deref();
        let typed_zodiac = || {
            parse_search_zodiac(zodiac, sidereal)
                .map_err(|error| fail_with(&error, self.globals.traceback))
        };
        let result = match (search.command, search.periods) {
            (RangeCommand::Lunations, _) => {
                let (zodiac, sidereal) = typed_zodiac()?;
                LunationFinderFactory::from_iso_range(
                    &search.backend,
                    &range.start,
                    &range.end,
                    entries,
                    zodiac,
                    sidereal,
                )
                .map(Model::Lunations)
            }
            (RangeCommand::Ingresses, false) => {
                let (zodiac, sidereal) = typed_zodiac()?;
                SignIngressFactory::from_iso_range(
                    &search.backend,
                    &range.start,
                    &range.end,
                    entries,
                    zodiac,
                    sidereal,
                )
                .map(Model::Ingresses)
            }
            (RangeCommand::Ingresses, true) => {
                let (zodiac, sidereal) = typed_zodiac()?;
                SignIngressFactory::sign_periods_from_iso_range(
                    &search.backend,
                    &range.start,
                    &range.end,
                    entries,
                    zodiac,
                    sidereal,
                )
                .map(Model::SignPeriods)
            }
            (RangeCommand::Stations, false) => {
                let (zodiac, sidereal) = typed_zodiac()?;
                RetrogradeStationFactory::from_iso_range(
                    &search.backend,
                    &range.start,
                    &range.end,
                    entries,
                    zodiac,
                    sidereal,
                )
                .map(Model::Stations)
            }
            (RangeCommand::Stations, true) => {
                let (zodiac, sidereal) = typed_zodiac()?;
                RetrogradeStationFactory::retrograde_periods_from_iso_range(
                    &search.backend,
                    &range.start,
                    &range.end,
                    entries,
                    zodiac,
                    sidereal,
                )
                .map(Model::RetrogradePeriods)
            }
            (RangeCommand::Mundane, _) => {
                let (zodiac_value, sidereal_value) = search
                    .mundane
                    .expect("mundane selection retains its checked provider configuration");
                let provider =
                    BackendPairSpeeds::new(&search.backend, zodiac_value, sidereal_value);
                let aspects = query
                    .lists
                    .aspects
                    .as_ref()
                    .map(|items| items.iter().map(String::as_str).collect::<Vec<_>>());
                MundaneAspectFactory::from_iso_range(
                    &provider,
                    &range.start,
                    &range.end,
                    MundaneSearchOptions {
                        points: entries,
                        aspects: aspects.as_deref(),
                        zodiac: zodiac_value,
                        sidereal: sidereal_value,
                    },
                )
                .map(Model::Mundane)
            }
        };
        result.map_err(|error| fail_with(&error, self.globals.traceback))
    }
}

/// Validate the range and acquire events before resolving output format.
pub(super) fn run(
    command: RangeCommand,
    args: &[String],
    stdout_is_tty: bool,
    env_format: Option<&str>,
    globals: GlobalFlags,
) -> Outcome {
    let flags = match collect_sky_flags(command.name(), args) {
        Ok(flags) => flags,
        Err(outcome) => return outcome,
    };
    let services = Services {
        stdout_is_tty,
        env_format,
        globals,
    };
    match services.run(&flags, command) {
        Ok(outcome) | Err(outcome) => outcome,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn range_admission_and_lists_precede_format_resolution() {
        for command in [
            RangeCommand::Lunations,
            RangeCommand::Ingresses,
            RangeCommand::Stations,
            RangeCommand::Mundane,
        ] {
            let outcome = run(
                command,
                &["--format".into(), "wat".into()],
                false,
                None,
                GlobalFlags::default(),
            );
            assert_eq!(outcome.code, crate::EXIT_INVALID_INPUT);
            assert!(
                outcome
                    .stderr
                    .contains(&format!("{} needs --from and --to", command.name()))
            );
            assert!(!outcome.stderr.contains("unknown format"));
        }
        let outcome = run(
            RangeCommand::Mundane,
            &[
                "--format".into(),
                "wat".into(),
                "--aspects".into(),
                "conjunction:2".into(),
            ],
            false,
            None,
            GlobalFlags::default(),
        );
        assert_eq!(outcome.code, crate::EXIT_INVALID_INPUT);
        assert!(outcome.stderr.contains("mundane aspects"));
        assert!(!outcome.stderr.contains("needs --from"));
    }
}
