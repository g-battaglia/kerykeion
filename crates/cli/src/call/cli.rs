//! Command-line command registry.
//!
//! This module ports the static command tree of the pinned `kerykeion-cli`
//! 6.0.3 package: the root parser built by `app.py::build_parser`, with the
//! eleven chart/analysis singles, the four command groups (`technique`,
//! `sky`, `subject`, `info`), the two time-series singles, and the `status`
//! and `call` singles. Every leaf keeps its exact CLI spelling (including
//! dashes such as `relationship-score`) and its one-line help, which upstream
//! derives from the first docstring line via `parser.py::summary`; group help
//! strings are the verbatim `add_group` texts from `app.py`.
//!
//! The registry maps an argument prefix to a command. Routing an
//! unknown name fails with [`KerykeionError::UnknownValue`] naming the
//! `command` setting, the typed analogue of argparse's invalid-choice error;
//! bare invocations resolve to [`CliRoute::RootHelp`] or
//! [`CliRoute::GroupHelp`], mirroring how `app.py::run` prints the menu
//! parser when no handler was selected instead of failing.
//!
//! # Examples
//!
//! ```rust
//! use kerykeion_cli::call::cli::{CliCommand, CliRoute, route_segments};
//!
//! assert_eq!(
//!     route_segments(["technique", "profections"]),
//!     Ok(CliRoute::Command(CliCommand::Profections))
//! );
//! assert_eq!(
//!     route_segments(["natal"]),
//!     Ok(CliRoute::Command(CliCommand::Natal))
//! );
//! ```

use kerykeion_core::foundation::error::KerykeionError;

/// Program name of the root parser (`argparse.ArgumentParser(prog=...)`).
pub const PROG_NAME: &str = "kerykeion";

/// Root parser description from `app.py::DESCRIPTION`.
///
/// It documents the stored-subject workflow (`subject save` once, `-s <name>`
/// everywhere) and the terminal-gets-text / pipe-gets-JSON output contract.
/// The CLI parses the `-f` and `-o` flags.
pub const CLI_DESCRIPTION: &str = "Astrology from the terminal. Save a subject once (kerykeion subject save ada --date 1990-07-15 --time 10:30 --lat 41.9 --lng 12.5 --tz Europe/Rome), then pass -s ada to any command. A terminal gets a text report, a pipe gets JSON; -f text|json|xml|svg and -o FILE choose explicitly.";

/// The four nested command groups mounted by `app.py::build_parser`.
///
/// Each group owns a second argv segment: `kerykeion <group> <command>`.
/// The help strings are the verbatim `add_group` texts, also used as the
/// group parser description upstream.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CommandGroup {
    /// `technique`: analytical techniques on a stored subject (14 commands).
    Technique,
    /// `sky`: Sun, Moon and planet events, at a moment or over a range (10 commands).
    Sky,
    /// `subject`: save and inspect subjects reused via `-s <name>` (5 commands).
    Subject,
    /// `info`: what the flags accept — literals, point sets, stars, methods (5 commands).
    Info,
}

impl CommandGroup {
    /// The argv spelling of the group (`technique`, `sky`, ...).
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            CommandGroup::Technique => "technique",
            CommandGroup::Sky => "sky",
            CommandGroup::Subject => "subject",
            CommandGroup::Info => "info",
        }
    }

    /// The verbatim `add_group` help string of the group.
    #[must_use]
    pub const fn help(self) -> &'static str {
        match self {
            CommandGroup::Technique => "Analytical techniques on a stored subject.",
            CommandGroup::Sky => "Sun, Moon and planet events, at a moment or over a range.",
            CommandGroup::Subject => "Save and inspect subjects; -s <name> reuses them everywhere.",
            CommandGroup::Info => {
                "What the flags accept: literals, point sets, fixed stars, methods."
            }
        }
    }

    /// All four groups in `build_parser` mount order.
    pub const ALL: [CommandGroup; 4] = [
        CommandGroup::Technique,
        CommandGroup::Sky,
        CommandGroup::Subject,
        CommandGroup::Info,
    ];
}

/// Every leaf command of the pinned CLI, in `build_parser` mount order.
///
/// Variant names are PascalCase renderings of the exact CLI spellings
/// returned by [`CliCommand::leaf_name`]; `ReturnChart` is spelled `return`
/// on the command line (the Python callable is `return_chart` because
/// `return` is a keyword), and `ZodiacalReleasing` is spelled `zr`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CliCommand {
    /// `natal`: natal chart (text report, JSON, XML or SVG).
    Natal,
    /// `now`: chart of the current moment at a place.
    Now,
    /// `synastry`: synastry of two stored subjects (dual wheel).
    Synastry,
    /// `transit`: natal chart against a transit moment (dual wheel).
    Transit,
    /// `composite`: midpoint composite of two stored subjects.
    Composite,
    /// `return`: solar or lunar return for a year (dual wheel).
    ReturnChart,
    /// `progression`: secondary progression to a target year (dual wheel).
    Progression,
    /// `aspects`: aspects within a chart, or between two (`-S`).
    Aspects,
    /// `dominants`: dominant signs, elements, qualities and planets.
    Dominants,
    /// `moon`: Moon phase at the subject's moment and place.
    Moon,
    /// `relationship-score`: Discepolo relationship score of two subjects.
    RelationshipScore,
    /// `technique profections`: annual profections around a target date.
    Profections,
    /// `technique firdaria`: Firdaria, the Persian time lords.
    Firdaria,
    /// `technique zr`: zodiacal releasing from the Lot of Fortune (or Spirit).
    ZodiacalReleasing,
    /// `technique receptions`: mutual receptions by domicile and exaltation.
    Receptions,
    /// `technique horary`: horary indicators and considerations before judgement.
    Horary,
    /// `technique midpoints`: midpoints and midpoint aspects.
    Midpoints,
    /// `technique directions`: primary directions (Ptolemy or Naibod rate).
    Directions,
    /// `technique acg`: astrocartography lines (rise, set, culmination).
    Acg,
    /// `technique heliacal`: heliacal risings and settings at the birthplace.
    Heliacal,
    /// `technique relocate`: the birth moment recast at another place.
    Relocate,
    /// `technique nodes`: planetary nodes and apsides.
    Nodes,
    /// `technique house-comparison`: each subject's points in the other's houses.
    HouseComparison,
    /// `technique solar-arc`: solar-arc directions to a target year or moment.
    SolarArc,
    /// `technique fixed-stars`: fixed stars conjunct the subject's points.
    FixedStars,
    /// `sky sun-times`: sunrise, sunset, noon and twilights for a date and place.
    SunTimes,
    /// `sky hours`: planetary hours and rulers for a moment.
    Hours,
    /// `sky voc`: void-of-course Moon windows in a range, or state at a moment.
    Voc,
    /// `sky eclipses`: solar and lunar eclipses, global or from a place.
    Eclipses,
    /// `sky lunations`: new, quarter and full moons in a range.
    Lunations,
    /// `sky ingresses`: sign ingresses in a range, or sign stays with `--periods`.
    Ingresses,
    /// `sky stations`: retrograde/direct stations in a range, or spans with `--periods`.
    Stations,
    /// `sky mundane`: exact planet-to-planet aspects in a range.
    Mundane,
    /// All passes through an absolute degree.
    Crossings,
    /// Periods in a directed longitude arc.
    LongitudeWindows,
    /// Aspect contacts and optional orb windows.
    AspectWindows,
    /// `sky phenomena`: phase, elongation, magnitude and diameter of the planets.
    Phenomena,
    /// `sky occultations`: lunar occultations of a body from the subject's moment on.
    Occultations,
    /// `ephemeris`: planet positions and house cusps over a date range.
    Ephemeris,
    /// `transits`: transits to a natal chart over a date range.
    Transits,
    /// `subject save`: save a subject under a name, for `-s <name>` everywhere.
    SubjectSave,
    /// `subject show`: print a stored profile.
    SubjectShow,
    /// `subject list`: list the stored profile names.
    SubjectList,
    /// `subject path`: print a profile's file path.
    SubjectPath,
    /// `subject verify`: rebuild a profile and print a short summary.
    SubjectVerify,
    /// `info literals`: accepted values by literal name.
    InfoLiterals,
    /// `info points`: the `--points` presets and their contents.
    InfoPoints,
    /// `info stars`: the `--fixed-stars` presets and their contents.
    InfoStars,
    /// `info houses`: what `--houses` accepts (letters and names).
    InfoHouses,
    /// `info methods`: strategy and method names per flag.
    InfoMethods,
    /// `status`: backend, ephemeris data and calc mode in use.
    Status,
    /// `call`: any public factory method, for what has no command of its own.
    Call,
}

impl CliCommand {
    /// The exact argv spelling of the leaf (`relationship-score`, `zr`, ...).
    #[must_use]
    pub const fn leaf_name(self) -> &'static str {
        match self {
            CliCommand::Natal => "natal",
            CliCommand::Now => "now",
            CliCommand::Synastry => "synastry",
            CliCommand::Transit => "transit",
            CliCommand::Composite => "composite",
            CliCommand::ReturnChart => "return",
            CliCommand::Progression => "progression",
            CliCommand::Aspects => "aspects",
            CliCommand::Dominants => "dominants",
            CliCommand::Moon => "moon",
            CliCommand::RelationshipScore => "relationship-score",
            CliCommand::Profections => "profections",
            CliCommand::Firdaria => "firdaria",
            CliCommand::ZodiacalReleasing => "zr",
            CliCommand::Receptions => "receptions",
            CliCommand::Horary => "horary",
            CliCommand::Midpoints => "midpoints",
            CliCommand::Directions => "directions",
            CliCommand::Acg => "acg",
            CliCommand::Heliacal => "heliacal",
            CliCommand::Relocate => "relocate",
            CliCommand::Nodes => "nodes",
            CliCommand::HouseComparison => "house-comparison",
            CliCommand::SolarArc => "solar-arc",
            CliCommand::FixedStars => "fixed-stars",
            CliCommand::SunTimes => "sun-times",
            CliCommand::Hours => "hours",
            CliCommand::Voc => "voc",
            CliCommand::Eclipses => "eclipses",
            CliCommand::Lunations => "lunations",
            CliCommand::Ingresses => "ingresses",
            CliCommand::Stations => "stations",
            CliCommand::Mundane => "mundane",
            CliCommand::Crossings => "crossings",
            CliCommand::LongitudeWindows => "longitude-windows",
            CliCommand::AspectWindows => "aspect-windows",
            CliCommand::Phenomena => "phenomena",
            CliCommand::Occultations => "occultations",
            CliCommand::Ephemeris => "ephemeris",
            CliCommand::Transits => "transits",
            CliCommand::SubjectSave => "save",
            CliCommand::SubjectShow => "show",
            CliCommand::SubjectList => "list",
            CliCommand::SubjectPath => "path",
            CliCommand::SubjectVerify => "verify",
            CliCommand::InfoLiterals => "literals",
            CliCommand::InfoPoints => "points",
            CliCommand::InfoStars => "stars",
            CliCommand::InfoHouses => "houses",
            CliCommand::InfoMethods => "methods",
            CliCommand::Status => "status",
            CliCommand::Call => "call",
        }
    }

    /// The group owning the command, or `None` for a root-level single.
    ///
    /// Mirrors the `add_command` (root subparsers) versus `add_group`
    /// (nested subparsers) mounting in `build_parser`.
    #[must_use]
    pub const fn group(self) -> Option<CommandGroup> {
        match self {
            CliCommand::Profections
            | CliCommand::Firdaria
            | CliCommand::ZodiacalReleasing
            | CliCommand::Receptions
            | CliCommand::Horary
            | CliCommand::Midpoints
            | CliCommand::Directions
            | CliCommand::Acg
            | CliCommand::Heliacal
            | CliCommand::Relocate
            | CliCommand::Nodes
            | CliCommand::HouseComparison
            | CliCommand::SolarArc
            | CliCommand::FixedStars => Some(CommandGroup::Technique),
            CliCommand::SunTimes
            | CliCommand::Hours
            | CliCommand::Voc
            | CliCommand::Eclipses
            | CliCommand::Lunations
            | CliCommand::Ingresses
            | CliCommand::Stations
            | CliCommand::Mundane
            | CliCommand::Crossings
            | CliCommand::LongitudeWindows
            | CliCommand::AspectWindows
            | CliCommand::Phenomena
            | CliCommand::Occultations => Some(CommandGroup::Sky),
            CliCommand::SubjectSave
            | CliCommand::SubjectShow
            | CliCommand::SubjectList
            | CliCommand::SubjectPath
            | CliCommand::SubjectVerify => Some(CommandGroup::Subject),
            CliCommand::InfoLiterals
            | CliCommand::InfoPoints
            | CliCommand::InfoStars
            | CliCommand::InfoHouses
            | CliCommand::InfoMethods => Some(CommandGroup::Info),
            _ => None,
        }
    }

    /// The one-line help shown next to the command name.
    ///
    /// Verbatim first docstring lines of the pinned command callables —
    /// exactly what `parser.py::summary` extracts — so a first-line change in
    /// a pinned command docstring surfaces as a registry mismatch here, not
    /// as a silent help-text change.
    #[must_use]
    pub const fn summary(self) -> &'static str {
        match self {
            CliCommand::Natal => "Natal chart: text report, JSON, XML or SVG.",
            CliCommand::Now => "Chart of the current moment at a place.",
            CliCommand::Synastry => "Synastry of two stored subjects (dual wheel).",
            CliCommand::Transit => "Natal chart against a transit moment (dual wheel).",
            CliCommand::Composite => "Midpoint composite of two stored subjects.",
            CliCommand::ReturnChart => "Solar or lunar return for a year (dual wheel).",
            CliCommand::Progression => "Secondary progression to a target year (dual wheel).",
            CliCommand::Aspects => "Aspects within a chart, or between two (-S).",
            CliCommand::Dominants => "Dominant signs, elements, qualities and planets.",
            CliCommand::Moon => "Moon phase at the subject's moment and place.",
            CliCommand::RelationshipScore => "Discepolo relationship score of two stored subjects.",
            CliCommand::Profections => "Annual profections around a target date.",
            CliCommand::Firdaria => "Firdaria, the Persian time lords.",
            CliCommand::ZodiacalReleasing => {
                "Zodiacal releasing from the Lot of Fortune (or Spirit)."
            }
            CliCommand::Receptions => "Mutual receptions by domicile and exaltation.",
            CliCommand::Horary => "Horary indicators and considerations before judgement.",
            CliCommand::Midpoints => "Midpoints and midpoint aspects.",
            CliCommand::Directions => "Primary directions (Ptolemy or Naibod rate).",
            CliCommand::Acg => "Astrocartography: where each planet rises, sets and culminates.",
            CliCommand::Heliacal => "Heliacal risings and settings at the birthplace.",
            CliCommand::Relocate => "The same birth moment recast at another place.",
            CliCommand::Nodes => "Planetary nodes and apsides (perigee and apogee for the Moon).",
            CliCommand::HouseComparison => "Each subject's points in the other's houses.",
            CliCommand::SolarArc => "Solar-arc directions to a target year or moment.",
            CliCommand::FixedStars => "Fixed stars conjunct the subject's points.",
            CliCommand::SunTimes => "Sunrise, sunset, noon and twilights for a date and place.",
            CliCommand::Hours => "Planetary hours and rulers for a moment.",
            CliCommand::Voc => {
                "Void-of-course Moon: the windows in a range, or the state at a moment."
            }
            CliCommand::Eclipses => "Solar and lunar eclipses, global or as seen from a place.",
            CliCommand::Lunations => "New, quarter and full moons in a range.",
            CliCommand::Ingresses => "Sign ingresses in a range, or the sign stays with --periods.",
            CliCommand::Stations => {
                "Retrograde and direct stations in a range, or the spans with --periods."
            }
            CliCommand::Mundane => "Exact planet-to-planet aspects in a range.",
            CliCommand::Crossings => "Find every passage through a zodiacal longitude.",
            CliCommand::LongitudeWindows => "Find stays in an arc, including arcs through zero.",
            CliCommand::AspectWindows => "Find exact contacts and windows inside an aspect orb.",
            CliCommand::Phenomena => "Phase, elongation, magnitude and diameter of the planets.",
            CliCommand::Occultations => {
                "Lunar occultations of a body, from the subject's moment on."
            }
            CliCommand::Ephemeris => "Planet positions and house cusps over a date range.",
            CliCommand::Transits => "Transits to a natal chart over a date range.",
            CliCommand::SubjectSave => "Save a subject under a name, for -s <name> everywhere.",
            CliCommand::SubjectShow => "Print a stored profile.",
            CliCommand::SubjectList => "List the stored profile names.",
            CliCommand::SubjectPath => "Print a profile's file path.",
            CliCommand::SubjectVerify => "Rebuild a profile and print a short summary.",
            CliCommand::InfoLiterals => {
                "Accepted values by literal name (house systems, ayanamsas, ...)."
            }
            CliCommand::InfoPoints => "The --points presets and their contents.",
            CliCommand::InfoStars => "The --fixed-stars presets and their contents.",
            CliCommand::InfoHouses => "What --houses accepts: letters (case matters) and names.",
            CliCommand::InfoMethods => {
                "Strategy and method names per flag, as the library reports them."
            }
            CliCommand::Status => {
                "Backend, ephemeris data and calc mode in use; --check judges the install."
            }
            CliCommand::Call => "Any public factory method, for what has no command of its own.",
        }
    }

    /// Complete pinned command description used by the shared help renderer.
    ///
    /// This is documentation metadata, including the original paragraph text;
    /// it contains no command execution, configuration policy or backend state.
    #[must_use]
    pub const fn description(self) -> &'static str {
        match self {
            Self::Aspects => {
                "Aspects within a chart, or between two (-S).\n\nDeclination aspects take a single ``--orb`` and have no per-aspect table\nor axis rule, so ``--aspects`` and ``--axis-orb-limit`` are rejected there."
            }
            Self::Transit => {
                "Natal chart against a transit moment (dual wheel).\n\nThe moment defaults to now at the natal birthplace (offline). Pass\n``--lat/--lng/--tz`` for a relocated transit, or ``--city`` to geocode; pass\n``--to-date`` and ``--to-time`` together for a specific moment."
            }
            Self::ReturnChart => {
                "Solar or lunar return for a year (dual wheel).\n\nCast for the natal birthplace by default (offline). Relocate with\n``--lat/--lng/--tz`` or with ``--city --nation`` (geocoded), never both."
            }
            Self::SubjectVerify => {
                "Rebuild a profile and print a short summary.\n\nThe cheap pre-flight for a batch: a malformed recipe, a bad timezone or an\nephemeris gap surfaces here, before a long run starts."
            }
            Self::Transits => {
                "Transits to a natal chart over a date range.\n\nPer-sample aspects by default; --events collapses them into applying,\nexact and separating events, and --refine sharpens the exact moments."
            }
            Self::Voc => {
                "Void-of-course Moon: the windows in a range, or the state at a moment.\n\nWith --from and --to, the windows in the range; with --from alone, the\nstate at that moment (needs --tz or -s)."
            }
            Self::Occultations => {
                "Lunar occultations of a body, from the subject's moment on.\n\nThe search starts from ``-s``'s moment (the library exposes no public\ndate-to-JD helper). Give ``--lat/--lng`` — or a profile that has them — for\na local search."
            }
            _ => self.summary(),
        }
    }

    /// The full invocation path, e.g. `"kerykeion technique profections"`.
    ///
    /// There is no pinned counterpart: upstream never renders the full path
    /// as a string (argparse joins `prog` at print time). The shape here is
    /// `"<prog> [<group> ]<leaf>"`, mirroring the mount structure.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use kerykeion_cli::call::cli::CliCommand;
    ///
    /// assert_eq!(
    ///     CliCommand::Profections.invocation(),
    ///     "kerykeion technique profections"
    /// );
    /// assert_eq!(CliCommand::Natal.invocation(), "kerykeion natal");
    /// ```
    #[must_use]
    pub fn invocation(self) -> String {
        match self.group() {
            Some(group) => format!("{} {} {}", PROG_NAME, group.name(), self.leaf_name()),
            None => format!("{} {}", PROG_NAME, self.leaf_name()),
        }
    }

    /// All leaf commands in mount order.
    pub const ALL: [CliCommand; 52] = [
        CliCommand::Natal,
        CliCommand::Now,
        CliCommand::Synastry,
        CliCommand::Transit,
        CliCommand::Composite,
        CliCommand::ReturnChart,
        CliCommand::Progression,
        CliCommand::Aspects,
        CliCommand::Dominants,
        CliCommand::Moon,
        CliCommand::RelationshipScore,
        CliCommand::Profections,
        CliCommand::Firdaria,
        CliCommand::ZodiacalReleasing,
        CliCommand::Receptions,
        CliCommand::Horary,
        CliCommand::Midpoints,
        CliCommand::Directions,
        CliCommand::Acg,
        CliCommand::Heliacal,
        CliCommand::Relocate,
        CliCommand::Nodes,
        CliCommand::HouseComparison,
        CliCommand::SolarArc,
        CliCommand::FixedStars,
        CliCommand::SunTimes,
        CliCommand::Hours,
        CliCommand::Voc,
        CliCommand::Eclipses,
        CliCommand::Lunations,
        CliCommand::Ingresses,
        CliCommand::Stations,
        CliCommand::Mundane,
        CliCommand::Crossings,
        CliCommand::LongitudeWindows,
        CliCommand::AspectWindows,
        CliCommand::Phenomena,
        CliCommand::Occultations,
        CliCommand::Ephemeris,
        CliCommand::Transits,
        CliCommand::SubjectSave,
        CliCommand::SubjectShow,
        CliCommand::SubjectList,
        CliCommand::SubjectPath,
        CliCommand::SubjectVerify,
        CliCommand::InfoLiterals,
        CliCommand::InfoPoints,
        CliCommand::InfoStars,
        CliCommand::InfoHouses,
        CliCommand::InfoMethods,
        CliCommand::Status,
        CliCommand::Call,
    ];
}

/// Where the leading argv segments route, before any flag is parsed.
///
/// `Command` carries the selected leaf. `GroupHelp` and `RootHelp` mirror
/// the pinned `run()` behavior of printing the group or root menu parser
/// when no command handler was selected. Both help routes resolve successfully.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CliRoute {
    /// A leaf command was selected. The CLI parses its flags.
    Command(CliCommand),
    /// A bare group name (`kerykeion technique`): the group menu is shown.
    GroupHelp(CommandGroup),
    /// A bare `kerykeion`: the root menu is shown.
    RootHelp,
}

/// Route leading argv segments to a [`CliRoute`].
///
/// The router consumes the command and group prefix. Root-level flags
/// (`-V`/`--version`, `--traceback`,
/// `--warnings-as-errors`) likewise live outside this module: the binary
/// layer handles them before routing, so `route_segments(["--version"])`
/// reporting `UnknownValue` is scoping, not a missed arm. Matching is
/// byte-exact: CLI spellings are
/// case-sensitive (`SIDM_` modes and house letters already establish that
/// the source treats casing as significant, and argparse choices match
/// exactly too).
///
/// # Errors
///
/// Returns [`KerykeionError::UnknownValue`] with setting `"command"` for an
/// unknown root or group subcommand, and setting `"group"` for an unknown
/// group name — the typed analogue of argparse's invalid-choice error.
///
/// # Examples
///
/// ```rust
/// use kerykeion_cli::call::cli::{CliCommand, CliRoute, CommandGroup, route_segments};
///
/// assert_eq!(route_segments(Vec::<String>::new()), Ok(CliRoute::RootHelp));
/// assert_eq!(
///     route_segments(["sky"]),
///     Ok(CliRoute::GroupHelp(CommandGroup::Sky))
/// );
/// assert!(route_segments(["technique", "nope"]).is_err());
/// ```
pub fn route_segments<I, S>(segments: I) -> Result<CliRoute, KerykeionError>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let segments: Vec<String> = segments
        .into_iter()
        .map(|s| s.as_ref().to_owned())
        .collect();
    if segments.is_empty() {
        return Ok(CliRoute::RootHelp);
    }
    if let Some(group) = CommandGroup::ALL
        .iter()
        .find(|group| group.name() == segments[0])
    {
        if segments.len() == 1 {
            return Ok(CliRoute::GroupHelp(*group));
        }
        return CliCommand::ALL
            .iter()
            .find(|command| command.group() == Some(*group) && command.leaf_name() == segments[1])
            .map(|command| CliRoute::Command(*command))
            .ok_or_else(|| KerykeionError::UnknownValue {
                setting: "command",
                value: segments[1].clone(),
            });
    }
    if segments.len() == 1
        && let Some(command) = CliCommand::ALL
            .iter()
            .find(|command| command.group().is_none() && command.leaf_name() == segments[0])
    {
        return Ok(CliRoute::Command(*command));
    }
    // A two-segment root path whose head is not a group (e.g. `natal extra`)
    // cannot be a group invocation; report the offending head segment.
    let setting = if segments.len() > 1 {
        "group"
    } else {
        "command"
    };
    Err(KerykeionError::UnknownValue {
        setting,
        value: segments[0].clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_commands_are_unique_in_path() {
        let mut seen = std::collections::HashSet::new();
        for command in CliCommand::ALL {
            let key = (command.group().map(CommandGroup::name), command.leaf_name());
            assert!(seen.insert(key), "duplicate CLI path for {command:?}");
        }
    }

    #[test]
    fn every_variant_is_listed_once() {
        assert_eq!(CliCommand::ALL.len(), 52);
    }

    #[test]
    fn unknown_names_name_their_setting() {
        assert_eq!(
            route_segments(["nope"]),
            Err(KerykeionError::UnknownValue {
                setting: "command",
                value: "nope".to_owned(),
            })
        );
        assert_eq!(
            route_segments(["technique", "nope"]),
            Err(KerykeionError::UnknownValue {
                setting: "command",
                value: "nope".to_owned(),
            })
        );
    }

    #[test]
    fn root_paths_do_not_capture_group_leaves() {
        // `save` is only valid under `subject`; at the root it is unknown.
        assert!(route_segments(["save"]).is_err());
        assert_eq!(
            route_segments(["subject", "save"]),
            Ok(CliRoute::Command(CliCommand::SubjectSave))
        );
    }
}
