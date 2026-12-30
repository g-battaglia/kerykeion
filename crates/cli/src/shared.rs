//! Shared CLI flags, outcomes, stored-profile contracts and exit codes.
//!
//! Command internals remain private; the finished outcome and unexpected-exit
//! code are exposed by the reusable library. Serializers/defaults are unchanged.

use super::{
    CelestialPointSetting, ChartAspectSetting, ChartDrawerOptions, ChartLanguage, ChartStyle,
    ChartThemeName, CompositeSubject, Dominants, DoubleChartAspectGridType, DualChartData,
    Firdaria, HoraryIndicators, MoonPhaseOverview, MutualReceptions, PresentationLimit,
    Profections, ReturnSubject, SingleChartData, Subject, ZodiacalReleasing,
    default_profile_version,
};

#[cfg(test)]
mod chart_projection;

/// Exit codes, mirroring the pinned `errors.py::ExitCode` names.
///
/// Exit 130 is reserved for interruption.
/// Exit 5 identifies explicit native application
/// failures and the SVG refusal for non-chart commands (`svg_refusal`),
/// mirroring the pinned `KerykeionException` arm. Other native categories retain
/// their existing input/backend roles.
/// Exit 7 fires on explicit GeoNames lookups without a configured credential
/// (the sealed arm reports the network failure instead of performing it);
/// a configured credential performs the real HTTPS lookup, whose failure is
/// exit 7 too, without the sealed text. Unproduced arms never map
/// provisionally onto neighbouring codes.
pub(super) const EXIT_OK: i32 = 0;
/// Exit code for an unexpected internal failure caught by the executable.
pub const EXIT_UNEXPECTED: i32 = 1;
pub(super) const EXIT_USAGE: i32 = 2;
pub(super) const EXIT_INVALID_INPUT: i32 = 4;
// Exit codes reserved by the pinned table.
// Asserted in tests; the allow markers go away with the handlers that
// produce them.
#[allow(dead_code)]
pub(super) const EXIT_KERYKEION: i32 = 5;
pub(super) const EXIT_EPHEMERIS: i32 = 6;
pub(super) const EXIT_NETWORK: i32 = 7;
pub(super) const EXIT_SAMPLING_LIMIT: i32 = 8;
pub(super) const EXIT_WARNINGS_AS_ERRORS: i32 = 9;
#[allow(dead_code)]
pub(super) const EXIT_INTERRUPTED: i32 = 130;

/// Every format the pinned `rendering.VALID_FORMATS` accepts; all four are
/// wired for `natal`/`now`.
pub(super) const VALID_FORMATS: [&str; 4] = ["text", "json", "xml", "svg"];

/// Root-level switches from `app.py` (`--traceback`, `--warnings-as-errors`
/// live on the root parser, ahead of the command).
#[derive(Debug, Default, Clone, Copy)]
pub(super) struct GlobalFlags {
    /// Print the full error detail on failure.
    pub(super) traceback: bool,
    /// Exit 9 when any ephemeris warning or house fallback occurs.
    pub(super) warnings_as_errors: bool,
}

/// Per-emission switches: the globals plus the command-level `--envelope`.
#[derive(Debug, Default, Clone, Copy)]
pub(super) struct EmitOpts {
    /// Wrap the JSON payload with provenance in-band (`--envelope`).
    pub(super) envelope: bool,
    /// Exit 9 when any ephemeris warning or house fallback occurs.
    pub(super) warnings_as_errors: bool,
    /// Print the full error detail on failure.
    pub(super) traceback: bool,
}

/// A finished invocation: bytes for each stream plus the process exit code.
///
/// Keeping the outcome a value (instead of writing streams inside the
/// command logic) preserves the pinned stdout/stderr split under test:
/// warnings never land in `stdout`, even with `-f json`.
#[derive(Debug, PartialEq, Eq)]
pub struct Outcome {
    /// Payload bytes (or nothing when `-o` takes the payload).
    pub stdout: String,
    /// Diagnostics and `kerykeion: warning:` lines.
    pub stderr: String,
    /// Process exit code.
    pub code: i32,
}

impl Outcome {
    /// Success with a payload for stdout.
    pub(super) fn ok(stdout: String, stderr: String) -> Self {
        Outcome {
            stdout,
            stderr,
            code: EXIT_OK,
        }
    }

    /// Failure with a `kerykeion: error:` line on stderr.
    pub(super) fn fail(message: &str, code: i32) -> Self {
        Outcome {
            stdout: String::new(),
            stderr: format!("kerykeion: error: {message}\n"),
            code,
        }
    }
}

/// Raw birth-moment flag values straight off argv (`None` = flag not given,
/// the pinned `None`-means-not-given contract). Shared by `natal` and `now`:
/// `now` simply never fills the moment fields (the factory casts the current
/// moment instead). `--with`/`--without`/`--set` ride along and fold into
/// the recipe; `--iso-utc` (`natal` only) and the render knobs
/// are wired, and `--city`/`--nation`/`--online` resolve through the
/// composed GeoNames transport (sealed without a credential, real
/// HTTPS lookup with a recipe `geonames_username` or
/// `KERYKEION_GEONAMES_USERNAME`).
#[derive(Debug, Default)]
pub(super) struct BirthFlags {
    /// `--name`.
    pub(super) name: Option<String>,
    /// `--date` (`natal` only).
    pub(super) date: Option<String>,
    /// `--time` (`natal` only).
    pub(super) time: Option<String>,
    /// `--seconds` (`natal` only; ignored with `--iso-utc`, like the pin).
    pub(super) seconds: Option<String>,
    /// `--iso-utc` / `--iso_utc` (`natal` only): ISO-8601 UTC moment.
    pub(super) iso_utc: Option<String>,
    /// `--lat`.
    pub(super) lat: Option<String>,
    /// `--lng`.
    pub(super) lng: Option<String>,
    /// `--tz`.
    pub(super) tz: Option<String>,
    /// `--city` (display label, and GeoNames lookup when online).
    pub(super) city: Option<String>,
    /// `--nation` (GeoNames country code).
    pub(super) nation: Option<String>,
    /// `--online` (`Some(true)`), `--no-online` (`Some(false)`), not
    /// given (`None`). `--offline` rides the separate [`BirthFlags::offline`]
    /// switch, like the pinned `SubjectFlags.online`/`offline` pair, so the
    /// mutual exclusion stays detectable (last-wins would hide it).
    pub(super) online: Option<bool>,
    /// `--offline` (bare switch; combines with `online` in the merge).
    pub(super) offline: bool,
    /// `--zodiac` (`Tropical` | `Sidereal`).
    pub(super) zodiac: Option<String>,
    /// `--sidereal-mode`.
    pub(super) sidereal_mode: Option<String>,
    /// `--houses` (letter or name).
    pub(super) houses: Option<String>,
    /// `--perspective`.
    pub(super) perspective: Option<String>,
    /// `--altitude` (metres, topocentric charts).
    pub(super) altitude: Option<String>,
    /// `--points` (preset or comma-separated list).
    pub(super) points: Option<String>,
    /// `--fixed-stars` (preset or comma-separated list).
    pub(super) fixed_stars: Option<String>,
    /// `-s` / `--subject` (`natal` only: profile name or file path).
    pub(super) profile: Option<String>,
    /// `-f` / `--format`.
    pub(super) format: Option<String>,
    /// `-o` / `--output`.
    pub(super) output: Option<String>,
    /// `--envelope` (flag, no value): wrap the JSON payload in-band.
    pub(super) envelope: bool,
    /// `--with` (repeatable): enable a `calculate_*` feature.
    pub(super) with_flags: Vec<String>,
    /// `--without` (repeatable): disable a `calculate_*` feature.
    pub(super) without_flags: Vec<String>,
    /// `--set` (repeatable `key=value`): advanced profile field overrides.
    pub(super) set_flags: Vec<String>,
    /// Report/chart knobs (the pinned `with_render_flags` set).
    pub(super) render: RenderFlags,
}

/// Raw report/chart knobs straight off argv (`None` = not given, like the
/// pinned `None`-means-not-given contract). The pinned `with_render_flags`
/// set every subject/chart command declares (`natal`, `now`, `synastry`,
/// `transit`, `composite`, `return`, `progression`) plus `technique relocate`.
#[derive(Debug, Default, Clone)]
pub(super) struct RenderFlags {
    /// `--no-aspects` (bare): omit the aspects section from the text report.
    pub(super) no_aspects: bool,
    /// `--max-aspects N`: keep at most N aspects in the text report.
    pub(super) max_aspects: Option<String>,
    /// Admitted slice end from the parser, avoiding another runtime conversion
    /// during rendering. Direct raw-flag callers may leave this absent.
    pub(super) prepared_max_aspects:
        Option<kerykeion_core::reports::report::presentation::PresentationLimit>,
    /// `--theme NAME`: classic, dark or black-and-white.
    pub(super) theme: Option<String>,
    /// `--chart-language CODE`: EN, FR, PT, IT, CN, ES, RU, TR, DE or HI.
    pub(super) chart_language: Option<String>,
    /// `--style NAME`: classic or modern.
    pub(super) style: Option<String>,
    /// `--custom-title TEXT`: replace the chart's title line.
    pub(super) custom_title: Option<String>,
    /// `--padding N`: outer padding in SVG units.
    pub(super) padding: Option<String>,
    /// `--external-view` (bare): outer-ring layout (classic only).
    pub(super) external_view: bool,
    /// `--transparent-background` (bare): omit the background rectangle.
    pub(super) transparent_background: bool,
    /// Include notices about unavailable and approximate positions.
    pub(super) show_ephemeris_notes: bool,
    /// `--cusp-position-comparison` (bare): dual-wheel cusp comparison.
    pub(super) cusp_position_comparison: bool,
    /// `--auto-size` / `--no-auto-size` (paired, last wins).
    pub(super) auto_size: Option<bool>,
    /// `--degree-indicators` / `--no-degree-indicators` (paired, last wins).
    pub(super) degree_indicators: Option<bool>,
    /// `--aspect-icons` / `--no-aspect-icons` (paired, last wins).
    pub(super) aspect_icons: Option<bool>,
    /// `--zodiac-ring` / `--no-zodiac-ring` (paired, last wins).
    pub(super) zodiac_ring: Option<bool>,
    /// `--diurnality` / `--no-diurnality` (paired, last wins).
    pub(super) diurnality: Option<bool>,
    /// `--house-position-comparison` / `--no-house-position-comparison`
    /// (paired, last wins; dual wheels only).
    pub(super) house_position_comparison: Option<bool>,
    /// `--aspect-grid-type`: list or table (dual wheels).
    pub(super) aspect_grid_type: Option<String>,
    /// `--svg-variant`: full (default), wheel or aspect-grid.
    pub(super) svg_variant: Option<String>,
    /// `--chart-settings FILE`: JSON file with chart setting sections.
    pub(super) chart_settings: Option<String>,
}

/// The validated `--svg-variant` value, the pinned `SVG_VARIANTS` keys.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(super) enum SvgVariant {
    /// The full chart (`generate_svg_string`).
    #[default]
    Full,
    /// The wheel without side panels (`generate_wheel_only_svg_string`).
    Wheel,
    /// The aspect grid without the wheel
    /// (`generate_aspect_grid_only_svg_string`).
    AspectGrid,
}

/// Validated report/chart knobs for one render, the pinned `RenderOptions`.
///
/// Every field is `None` when the user did not ask (like the pin): emission
/// keeps the library defaults and the CLI never restates a default it would
/// have to keep in sync. The drawer options are rebuilt from these knobs at
/// each emission site, so one resolved value serves every command.
#[derive(Debug, Default)]
pub(super) struct ResolvedRender {
    /// Text-report aspects section (`Some(false)` with `--no-aspects`).
    pub(super) include_aspects: Option<bool>,
    /// Text-report prefix slice (`--max-aspects`), including negative ends.
    pub(super) max_aspects: Option<PresentationLimit>,
    /// Chart theme (`--theme`).
    pub(super) theme: Option<ChartThemeName>,
    /// Chart label language (`--chart-language`).
    pub(super) chart_language: Option<ChartLanguage>,
    /// Chart style (`--style`).
    pub(super) style: Option<ChartStyle>,
    /// Replacement title line (`--custom-title`).
    pub(super) custom_title: Option<String>,
    /// Outer padding in SVG units (`--padding`).
    pub(super) padding: Option<i64>,
    /// Outer-ring layout (`--external-view`).
    pub(super) external_view: Option<bool>,
    /// Omitted background rectangle (`--transparent-background`).
    pub(super) transparent_background: Option<bool>,
    /// Explicit SVG provenance footer request.
    pub(super) show_ephemeris_notes: Option<bool>,
    /// Content-sized viewBox (`--auto-size` / `--no-auto-size`).
    pub(super) auto_size: Option<bool>,
    /// Degree ticks (`--degree-indicators` / `--no-degree-indicators`).
    pub(super) degree_indicators: Option<bool>,
    /// Aspect glyphs in the grid (`--aspect-icons` / `--no-aspect-icons`).
    pub(super) aspect_icons: Option<bool>,
    /// Zodiac background ring (`--zodiac-ring` / `--no-zodiac-ring`).
    pub(super) zodiac_ring: Option<bool>,
    /// Day/night sect marks (`--diurnality` / `--no-diurnality`).
    pub(super) diurnality: Option<bool>,
    /// Dual-wheel house comparison
    /// (`--house-position-comparison` / `--no-house-position-comparison`).
    pub(super) house_position_comparison: Option<bool>,
    /// Dual-wheel cusp comparison (`--cusp-position-comparison`).
    pub(super) cusp_position_comparison: Option<bool>,
    /// Dual-wheel aspect panel shape (`--aspect-grid-type`).
    pub(super) grid_type: Option<DoubleChartAspectGridType>,
    /// Which SVG document to render (`--svg-variant`).
    pub(super) variant: SvgVariant,
    /// `--chart-settings` file sections, merged over the drawer defaults.
    pub(super) settings: Option<ChartSettingsOverlay>,
}

/// Raw ordered settings retained until an SVG actually constructs its drawer.
/// JSON/XML/text options do not impose typed section models. Valid mapping
/// defaults use the shared merge owner; checked materialization remains subject
/// to the native drawer's typed model/error representation requirements.
#[derive(Debug, Default)]
pub(super) struct ChartSettingsOverlay {
    /// Original diagnostic path, before expanduser.
    pub(super) path: String,
    /// Original JSON section order and unchanged decoded section values.
    pub(super) sections: Vec<(String, crate::render_options::raw_settings::RawJson)>,
}
impl ChartSettingsOverlay {
    /// Materialize typed settings only at the drawer boundary, retaining the
    /// existing typed validation diagnostics rather than panicking/coercing.
    /// Normal mapping/list sections share source merge/replacement semantics;
    /// exact Python errors for invalid section model contents remain required.
    fn apply(
        &self,
        options: &mut ChartDrawerOptions,
    ) -> Result<(), kerykeion_core::KerykeionError> {
        use crate::render_options::raw_settings::{self, RawJson};
        use kerykeion_core::KerykeionError;
        let path = &self.path;
        let mut object = serde_json::Map::new();
        for (key, value) in &self.sections {
            let default = if key == "colors_settings" {
                RawJson::Object(
                    options
                        .colors_settings
                        .iter()
                        .map(|(key, value)| (key.clone(), RawJson::String(value.clone())))
                        .collect(),
                )
            } else {
                RawJson::Null
            };
            object.insert(
                key.clone(),
                raw_settings::merge(default, value)
                    .value()
                    .map_err(|error| {
                        KerykeionError::InvalidConfiguration(format!(
                            "--chart-settings: {}: {error}",
                            super::py_repr(path)
                        ))
                    })?,
            );
        }
        let py_repr = super::py_repr;
        struct Materialized {
            colors: std::collections::HashMap<String, String>,
            celestial_points: Option<Vec<CelestialPointSetting>>,
            aspects: Option<Vec<ChartAspectSetting>>,
            language_pack: Option<serde_json::Value>,
        }
        let mut overlay = Materialized {
            colors: Default::default(),
            celestial_points: None,
            aspects: None,
            language_pack: None,
        };
        if let Some(colors) = object.get("colors_settings") {
            let entries = colors.as_object().ok_or_else(|| {
                KerykeionError::InvalidConfiguration(format!(
                    "--chart-settings: \"colors_settings\" expects an object of string inks in {}",
                    py_repr(path)
                ))
            })?;
            for (key, value) in entries {
                match value.as_str() {
                    Some(ink) => {
                        overlay.colors.insert(key.clone(), ink.to_owned());
                    }
                    None => {
                        return Err(KerykeionError::InvalidConfiguration(format!(
                            "--chart-settings: \"colors_settings\" expects string inks, got {value} at {}",
                            py_repr(key)
                        )));
                    }
                }
            }
        }
        if let Some(points) = object.get("celestial_points_settings") {
            let items = points.as_array().ok_or_else(|| {
            KerykeionError::InvalidConfiguration(format!(
                "--chart-settings: \"celestial_points_settings\" expects an array of point-setting objects in {}",
                py_repr(path)
            ))
        })?;
            let mut settings = Vec::with_capacity(items.len());
            for (index, item) in items.iter().enumerate() {
                match serde_json::from_value::<CelestialPointSetting>(item.clone()) {
                    Ok(setting) => settings.push(setting),
                    Err(error) => {
                        return Err(KerykeionError::InvalidConfiguration(format!(
                            "--chart-settings: \"celestial_points_settings\" holds an invalid point-setting document at index {index}: {error}"
                        )));
                    }
                }
            }
            overlay.celestial_points = Some(settings);
        }
        if let Some(aspects) = object.get("aspects_settings") {
            let items = aspects.as_array().ok_or_else(|| {
            KerykeionError::InvalidConfiguration(format!(
                "--chart-settings: \"aspects_settings\" expects an array of aspect-setting objects in {}",
                py_repr(path)
            ))
        })?;
            let mut settings = Vec::with_capacity(items.len());
            for (index, item) in items.iter().enumerate() {
                match serde_json::from_value::<ChartAspectSetting>(item.clone()) {
                    Ok(setting) => settings.push(setting),
                    Err(error) => {
                        return Err(KerykeionError::InvalidConfiguration(format!(
                            "--chart-settings: \"aspects_settings\" holds an invalid aspect-setting document at index {index}: {error}"
                        )));
                    }
                }
            }
            overlay.aspects = Some(settings);
        }
        if let Some(pack) = object.get("language_pack") {
            if !pack.is_object() {
                return Err(KerykeionError::InvalidConfiguration(format!(
                    "--chart-settings: \"language_pack\" expects a JSON object in {}",
                    py_repr(path)
                )));
            }
            overlay.language_pack = Some(pack.clone());
        }

        if object.contains_key("colors_settings") {
            options.colors_settings = overlay.colors;
        }
        if let Some(points) = overlay.celestial_points {
            options.celestial_points_settings = points;
        }
        if let Some(aspects) = overlay.aspects {
            options.aspects_settings = aspects;
        }
        if let Some(pack) = overlay.language_pack {
            options.language_pack = Some(pack);
        }
        Ok(())
    }
}

impl ResolvedRender {
    /// The drawer options for one emission: the library defaults with only
    /// the given knobs applied, the pinned `chart_kwargs` rule (plus the
    /// `--chart-settings` file merge, which the pin folds into the same
    /// kwargs before constructing the drawer).
    pub(super) fn drawer_options(
        &self,
    ) -> Result<ChartDrawerOptions, kerykeion_core::KerykeionError> {
        let defaults = ChartDrawerOptions::default();
        let mut options = ChartDrawerOptions {
            theme: self.theme.or(defaults.theme),
            chart_language: self.chart_language.unwrap_or(defaults.chart_language),
            style: self.style.unwrap_or(defaults.style),
            custom_title: self.custom_title.clone(),
            padding: self.padding.unwrap_or(defaults.padding),
            external_view: self.external_view.unwrap_or(defaults.external_view),
            transparent_background: self
                .transparent_background
                .unwrap_or(defaults.transparent_background),
            auto_size: self.auto_size.unwrap_or(defaults.auto_size),
            show_degree_indicators: self
                .degree_indicators
                .unwrap_or(defaults.show_degree_indicators),
            show_aspect_icons: self.aspect_icons.unwrap_or(defaults.show_aspect_icons),
            show_zodiac_background_ring: self
                .zodiac_ring
                .unwrap_or(defaults.show_zodiac_background_ring),
            show_diurnality: self.diurnality.unwrap_or(defaults.show_diurnality),
            show_ephemeris_notes: self
                .show_ephemeris_notes
                .unwrap_or(defaults.show_ephemeris_notes),
            show_house_position_comparison: self
                .house_position_comparison
                .unwrap_or(defaults.show_house_position_comparison),
            show_cusp_position_comparison: self
                .cusp_position_comparison
                .unwrap_or(defaults.show_cusp_position_comparison),
            double_chart_aspect_grid_type: self
                .grid_type
                .unwrap_or(defaults.double_chart_aspect_grid_type),
            ..defaults
        };
        if let Some(settings) = self
            .settings
            .as_ref()
            .filter(|settings| !settings.sections.is_empty())
        {
            settings.apply(&mut options)?;
        }
        Ok(options)
    }

    /// Select the report generator's aspect and end-of-list defaults.
    pub(super) fn report_args(&self) -> (bool, PresentationLimit) {
        (
            self.include_aspects.unwrap_or(true),
            self.max_aspects.unwrap_or(PresentationLimit::Unlimited),
        )
    }
}

// Chart commands: `synastry`, `transit`,
// `composite`, `return` and `progression`.
//
// The pinned `commands/charts.py` handlers all start from stored profiles
// (`-s`, plus `-S` for the pair charts) rebuilt through the read-only
// [`cast_stored_subject`] path, and emit chart-data models through the
// warnings funnel. `transit` and `return` share the `_relocation`
// place-group validation; `transit` additionally propagates the natal
// `_FRAME` onto the transit moment so the two rings agree.
// `--city`, `--nation` and `--online` configure geocoding (after
// the relocation validation, so the pin-verbatim group errors win);
// `--offline`/`--no-online` are satisfied no-ops — this binary runs
// offline, like the pin's `online=False` arm. `--iso-utc` takes no value
// on these commands; the report/chart knobs ride every command (the pinned
// `with_render_flags` set).

/// Raw chart-command flag values straight off argv (`None` = not given).
#[derive(Debug, Default)]
pub(super) struct ChartFlags {
    /// Synastry-only `--score-version`; absence selects V2, `v1` requests legacy scoring.
    pub(super) score_version: Option<String>,
    /// `-s` / `--subject`.
    pub(super) profile: Option<String>,
    /// `-S` / `--subject2`.
    pub(super) subject2: Option<String>,
    /// `--lat` / `--lng` / `--tz` (relocated `transit` / `return`).
    pub(super) lat: Option<String>,
    /// `--lng` (relocated place).
    pub(super) lng: Option<String>,
    /// `--tz` (relocated place).
    pub(super) tz: Option<String>,
    /// `--city` (geocoded place: sealed exit 7 without a credential, real
    /// lookup with one).
    pub(super) city: Option<String>,
    /// `--nation` (geocoded place label: same transport posture as `--city`).
    pub(super) nation: Option<String>,
    /// `--online` (rides along offline on complete coordinates; composed
    /// transport resolution with `--city`, exit 7 on failure).
    pub(super) online: bool,
    /// `--offline` (satisfied no-op: this binary runs offline).
    pub(super) offline: bool,
    /// `--no-online` (satisfied no-op, like `--offline`).
    pub(super) no_online: bool,
    /// `--altitude` (`transit` moment only).
    pub(super) altitude: Option<String>,
    /// `--to-date` (`transit` moment only).
    pub(super) to_date: Option<String>,
    /// `--to-time` (`transit` moment only).
    pub(super) to_time: Option<String>,
    /// `--type` (`return` only).
    pub(super) return_type: Option<String>,
    /// `--year` (`return` only).
    pub(super) year: Option<String>,
    /// `--month` (`return` only).
    pub(super) month: Option<String>,
    /// `--day` (`return` only).
    pub(super) day: Option<String>,
    /// `--target-year` (`progression` only).
    pub(super) target_year: Option<String>,
    /// `-f` / `--format`.
    pub(super) format: Option<String>,
    /// `-o` / `--output`.
    pub(super) output: Option<String>,
    /// `--envelope` (flag, no value).
    pub(super) envelope: bool,
    /// Report/chart knobs (the pinned `with_render_flags` set).
    pub(super) render: RenderFlags,
}

/// A stored recipe in CLI shapes (`profiles.ProfileInput`).
///
/// The native profile-schema service validates raw JSON in Source field order,
/// preserving clean nested error locations and supported scalar coercions before
/// these typed records are constructed. Unknown input keys remain forbidden;
/// outer envelope keys are ignored. The public Python declaration retains its
/// canonical Pydantic validation. Arbitrary precision and non-finite profile
/// JSON values remain explicit standalone capacity/serialization requirements.
/// `extra` carries the original --set values, folded only during materialization.
#[derive(Debug, Default, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ProfileRecipe {
    /// Recipe name (falls back to `"Now"`, like `materialize`).
    #[serde(default)]
    pub(super) name: Option<String>,
    /// `"birth"` (only wired mode here), `"iso_utc"`, `"current"`.
    #[serde(default)]
    pub(super) mode: Option<String>,
    /// `YYYY-MM-DD` (negative year = BCE).
    #[serde(default)]
    pub(super) date: Option<String>,
    /// `HH:MM` or `HH:MM:SS`.
    #[serde(default)]
    pub(super) time: Option<String>,
    /// Explicit seconds override.
    #[serde(default)]
    pub(super) seconds: Option<i64>,
    /// ISO UTC moment (refused: later slice).
    #[serde(default)]
    pub(super) iso_utc_time: Option<String>,
    /// Latitude north-positive.
    #[serde(default)]
    pub(super) lat: Option<f64>,
    /// Longitude east-positive.
    #[serde(default)]
    pub(super) lng: Option<f64>,
    /// IANA timezone key.
    #[serde(default)]
    pub(super) tz_str: Option<String>,
    /// City label for location resolution.
    #[serde(default)]
    pub(super) city: Option<String>,
    /// Nation label.
    #[serde(default)]
    pub(super) nation: Option<String>,
    /// Whether the caller requests an online lookup.
    #[serde(default)]
    pub(super) online: Option<bool>,
    /// Observer altitude in metres.
    #[serde(default)]
    pub(super) altitude: Option<f64>,
    /// DST disambiguator.
    #[serde(default)]
    pub(super) is_dst: Option<bool>,
    /// `Tropical` | `Sidereal`.
    #[serde(default)]
    pub(super) zodiac_type: Option<String>,
    /// Sidereal mode name.
    #[serde(default)]
    pub(super) sidereal_mode: Option<String>,
    /// House-system letter or name.
    #[serde(default)]
    pub(super) houses_system_identifier: Option<String>,
    /// Perspective name.
    #[serde(default)]
    pub(super) perspective_type: Option<String>,
    /// GeoNames username for online lookups (inert offline).
    #[serde(default)]
    pub(super) geonames_username: Option<String>,
    /// GeoNames cache TTL in days (inert offline).
    #[serde(default)]
    pub(super) cache_expire_after_days: Option<i64>,
    /// Custom ayanamsa epoch (USER mode).
    #[serde(default)]
    pub(super) custom_ayanamsa_t0: Option<f64>,
    /// Custom ayanamsa value at the epoch.
    #[serde(default)]
    pub(super) custom_ayanamsa_ayan_t0: Option<f64>,
    /// Point names to calculate.
    #[serde(default)]
    pub(super) active_points: Option<Vec<String>>,
    /// Catalog stars to calculate.
    #[serde(default)]
    pub(super) active_fixed_stars: Option<Vec<String>>,
    /// Lunar-phase summary.
    #[serde(default)]
    pub(super) calculate_lunar_phase: Option<bool>,
    /// Essential dignities.
    #[serde(default)]
    pub(super) calculate_dignities: Option<bool>,
    /// Vedic nakshatra/pada/lord.
    #[serde(default)]
    pub(super) calculate_nakshatra: Option<bool>,
    /// Gauquelin sectors (no `BirthData` field: refused when enabled).
    #[serde(default)]
    pub(super) calculate_gauquelin: Option<bool>,
    /// Nutation in longitude (no `BirthData` field: refused when enabled).
    #[serde(default)]
    pub(super) calculate_nutation: Option<bool>,
    /// Local-space chart (no `BirthData` field: refused when enabled).
    #[serde(default)]
    pub(super) calculate_local_space: Option<bool>,
    /// `--set` values persisted to the recipe.
    #[serde(default)]
    pub(super) extra: Option<crate::render_options::raw_settings::RawJson>,
}

/// A stored profile file: the envelope is tolerant (unknown keys ignored, so
/// a file written by another version still loads, like the pinned
/// `Profile(extra="ignore")`), while the `input` recipe refuses unknown
/// keys (the pinned `ProfileInput(extra="forbid")`, exit 4).
/// `name`/`input` are required here, like the pinned `Profile`
/// (`profiles.py:103-105`): a file missing either is refused at load (exit 4,
/// `missing field ...`), never echoed with defaults — the pin's
/// `profiles.load` raises `Field required` there, and the readers (`show`,
/// `verify`, every `-s` cast) surface it before any other work.
#[derive(Debug, serde::Deserialize)]
pub(super) struct StoredProfile {
    /// The profile format version (defaults to 1, like the pinned field default).
    #[serde(default = "default_profile_version")]
    pub(super) kerykeion_profile: i64,
    /// The profile name.
    pub(super) name: String,
    /// The editable recipe.
    pub(super) input: ProfileRecipe,
    /// The provenance block, echoed verbatim by `show`.
    #[serde(default)]
    pub(super) meta: Option<crate::render_options::raw_settings::RawJson>,
}

/// The saved profile file in the pinned `Profile` field order.
///
/// `serde_json::Value` maps sort their keys, so the binary serializes
/// through these structs instead: field declaration order is the file's key
/// order (`kerykeion_profile`, `name`, `input`, `meta`, and the `input`
/// recipe in `ProfileInput` definition order), like the pinned
/// `profile.model_dump_json(indent=2)`. `meta` keeps the pinned
/// `make_meta` insertion order (`kerykeion_version`, `backend`,
/// `created_at`).
#[derive(Debug, serde::Serialize)]
pub(super) struct SavedProfileMeta {
    /// The CLI crate version (the pinned `__version__` slot).
    pub(super) kerykeion_version: String,
    /// The adapter identity with the temporary marker (the pinned `BACKEND_NAME` slot).
    pub(super) backend: String,
    /// Aware-UTC creation time in seconds (the pinned `isoformat(timespec="seconds")` shape).
    pub(super) created_at: String,
}

/// The saved `input` recipe in `ProfileInput` definition order.
#[derive(Debug, serde::Serialize)]
pub(super) struct SavedProfileInput {
    /// Recipe name.
    pub(super) name: Option<String>,
    /// `"birth"` / `"iso_utc"` / `"current"`.
    pub(super) mode: Option<String>,
    /// `YYYY-MM-DD` (negative year = BCE).
    pub(super) date: Option<String>,
    /// `HH:MM` or `HH:MM:SS`.
    pub(super) time: Option<String>,
    /// Explicit seconds override.
    pub(super) seconds: Option<i64>,
    /// ISO UTC moment.
    pub(super) iso_utc_time: Option<String>,
    /// Latitude north-positive.
    pub(super) lat: Option<f64>,
    /// Longitude east-positive.
    pub(super) lng: Option<f64>,
    /// IANA timezone key.
    pub(super) tz_str: Option<String>,
    /// City label.
    pub(super) city: Option<String>,
    /// Nation label.
    pub(super) nation: Option<String>,
    /// Online lookup flag.
    pub(super) online: Option<bool>,
    /// Observer altitude in metres.
    pub(super) altitude: Option<f64>,
    /// DST disambiguator.
    pub(super) is_dst: Option<bool>,
    /// `Tropical` | `Sidereal`.
    pub(super) zodiac_type: Option<String>,
    /// Sidereal mode name.
    pub(super) sidereal_mode: Option<String>,
    /// House-system letter.
    pub(super) houses_system_identifier: Option<String>,
    /// Perspective name.
    pub(super) perspective_type: Option<String>,
    /// GeoNames username for online lookups.
    pub(super) geonames_username: Option<String>,
    /// GeoNames cache TTL in days.
    pub(super) cache_expire_after_days: Option<i64>,
    /// Point names to calculate.
    pub(super) active_points: Option<Vec<String>>,
    /// Catalog stars to calculate.
    pub(super) active_fixed_stars: Option<Vec<String>>,
    /// Custom ayanamsa epoch (USER mode).
    pub(super) custom_ayanamsa_t0: Option<f64>,
    /// Custom ayanamsa value at the epoch.
    pub(super) custom_ayanamsa_ayan_t0: Option<f64>,
    /// Lunar-phase summary.
    pub(super) calculate_lunar_phase: Option<bool>,
    /// Essential dignities.
    pub(super) calculate_dignities: Option<bool>,
    /// Vedic nakshatra/pada/lord.
    pub(super) calculate_nakshatra: Option<bool>,
    /// Gauquelin sectors.
    pub(super) calculate_gauquelin: Option<bool>,
    /// Nutation in longitude.
    pub(super) calculate_nutation: Option<bool>,
    /// Local-space chart.
    pub(super) calculate_local_space: Option<bool>,
    /// Original insertion-ordered `--set` values; absent on the save path,
    /// preserving the pinned extra=None default.
    pub(super) extra: Option<crate::render_options::raw_settings::RawJson>,
}

/// The saved profile envelope in the pinned `Profile` field order.
///
/// `meta` is generic: the save path stamps a fresh [`SavedProfileMeta`],
/// `show` echoes the file's own meta block.
#[derive(Debug, serde::Serialize)]
pub(super) struct SavedProfile<Meta: serde::Serialize> {
    /// The profile format version (`PROFILE_FORMAT_VERSION`, always 1).
    pub(super) kerykeion_profile: i64,
    /// The profile name.
    pub(super) name: String,
    /// The editable recipe.
    pub(super) input: SavedProfileInput,
    /// The provenance block.
    pub(super) meta: Meta,
}

/// The wall-clock fields an ISO-8601 UTC instant converts to for `tz_str`.
pub(super) struct IsoWallClock {
    /// Local year.
    pub(super) year: i32,
    /// Local month (1–12).
    pub(super) month: i32,
    /// Local day of month.
    pub(super) day: i32,
    /// Local hour (0–23).
    pub(super) hour: i32,
    /// Local minute (0–59).
    pub(super) minute: i32,
    /// Truncated seconds (0–59).
    pub(super) seconds: u8,
    /// Fold side as a pre-resolved whole-second UTC offset (the pin's
    /// `lmt_offset_seconds` hook: the UTC instant is never ambiguous, so
    /// the converted offset rides through instead of re-localizing the
    /// wall time under `is_dst`).
    pub(super) lmt_offset_seconds: Option<i32>,
    /// Resolved zone name.
    pub(super) tz_str: String,
    /// Latitude (explicit or Greenwich 51.5074).
    pub(super) lat: f64,
    /// Longitude (explicit or Greenwich 0.0).
    pub(super) lng: f64,
}

/// A held render refusal: the pinned `render_svg` `KerykeionException` (exit
/// 5) and the `to_context` `TypeError` (exit 4) surface after the payload
/// stage, so warnings are already known when they fire.
pub(super) struct RenderRefusal {
    /// Original selected nominal exception, when class-sensitive transport is needed.
    /// Legacy refusals retain None and their unchanged message/code presentation.
    pub(super) cause: Option<Box<kerykeion_core::foundation::error::KerykeionError>>,
    /// The verbatim pinned message.
    pub(super) message: String,
    /// Exit role (5 for the chart-model refusal, 4 for XML type refusals).
    pub(super) code: i32,
}

/// The `--envelope` object over an owned JSON payload.
///
/// Shares the profile envelope's provenance contract; the owned form serves
/// the `subject`/`status` families, whose payloads are already
/// `serde_json::Value` instead of a `Subject` (a stored profile, a name
/// list, the verify summary, the status report).
/// The `--envelope` provenance object, in the pinned `_wrap_envelope` key
/// order (`generated_at`, `version`, `backend`).
///
/// A struct (not a `json!` map, which `serde_json` would alphabetise) keeps
/// the pin's insertion order byte-stable.
#[derive(Debug, serde::Serialize)]
pub(super) struct EnvelopeProvenance {
    pub(super) generated_at: String,
    pub(super) version: String,
    pub(super) backend: String,
}

/// The `--envelope` object, in the pinned `_wrap_envelope` key order
/// (`kerykeion`, `warnings`, `data`).
pub(super) type EnvelopeBody<T = serde_json::Value> =
    crate::emission::EnvelopeParts<EnvelopeProvenance, Vec<String>, T>;

/// Raw analysis flag values straight off argv (`None` = flag not given).
#[derive(Debug, Default)]
pub(super) struct AnalysisFlags {
    /// Explicit relationship scoring profile; absent selects V2.
    pub(super) score_version: Option<String>,
    /// `-s` / `--subject`.
    pub(super) profile: Option<String>,
    /// `-S` / `--subject2`.
    pub(super) subject2: Option<String>,
    /// `--declinations`.
    pub(super) declinations: bool,
    /// `--planets` (repeatable + CSV).
    pub(super) planets: Vec<String>,
    /// `--aspects` (repeatable + CSV, `name` or `name:orb`).
    pub(super) aspects: Vec<String>,
    /// `--axis-orb-limit`.
    pub(super) axis_orb_limit: Option<String>,
    /// `--orb` (declination orb).
    pub(super) orb: Option<String>,
    /// `--method`.
    pub(super) method: Option<String>,
    /// `--distribution-method`.
    pub(super) distribution_method: Option<String>,
    /// `--custom-weights` (JSON object).
    pub(super) custom_weights: Option<String>,
    /// `--accidental-dignities`.
    pub(super) accidental_dignities: bool,
    /// `--score-breakdown`.
    pub(super) score_breakdown: bool,
    /// `--all-aspects`.
    pub(super) all_aspects: bool,
    /// `--using-default-location`.
    pub(super) using_default_location: bool,
    /// `--location-precision`.
    pub(super) location_precision: Option<String>,
    /// `-f` / `--format`.
    pub(super) format: Option<String>,
    /// `-o` / `--output`.
    pub(super) output: Option<String>,
    /// `--envelope` (flag, no value).
    pub(super) envelope: bool,
}

/// Raw technique flag values straight off argv (`None` = flag not given).
#[derive(Debug, Default)]
pub(super) struct TechniqueFlags {
    /// `-s` / `--subject`.
    pub(super) profile: Option<String>,
    /// `-S` / `--subject2` (house-comparison only).
    pub(super) subject2: Option<String>,
    /// `--target-date` (profections, firdaria, zr).
    pub(super) target_date: Option<String>,
    /// `--years-before` / `--years-after` (profections).
    pub(super) years_before: Option<String>,
    /// `--years-after` (profections).
    pub(super) years_after: Option<String>,
    /// `--life-cap-years` (firdaria, zr).
    pub(super) life_cap_years: Option<String>,
    /// `--lot` (zr).
    pub(super) lot: Option<String>,
    /// `--levels` (zr).
    pub(super) levels: Option<String>,
    /// `--moon-void` / `--no-moon-void` (horary, tri-state).
    pub(super) moon_void: Option<bool>,
    /// `--planets` (repeatable + CSV).
    pub(super) planets: Vec<String>,
    /// `--orb` (midpoints, fixed-stars).
    pub(super) orb: Option<String>,
    /// `--max-years` (directions).
    pub(super) max_years: Option<String>,
    /// `--rate` (directions).
    pub(super) rate: Option<String>,
    /// `--aspects` (repeatable + CSV, names only).
    pub(super) aspects: Vec<String>,
    /// `--step` (acg).
    pub(super) step: Option<String>,
    /// `--lat-range` (acg).
    pub(super) lat_range: Option<String>,
    /// `--count` (heliacal).
    pub(super) count: Option<String>,
    /// `--new-lat` / `--new-lng` (relocate).
    pub(super) new_lat: Option<String>,
    /// `--new-lng` (relocate).
    pub(super) new_lng: Option<String>,
    /// `--new-city` / `--new-nation` / `--new-tz` (relocate).
    pub(super) new_city: Option<String>,
    /// `--new-nation` (relocate).
    pub(super) new_nation: Option<String>,
    /// `--new-tz` (relocate).
    pub(super) new_tz: Option<String>,
    /// `--method` (nodes).
    pub(super) method: Option<String>,
    /// `--target-year` / `--target-iso` (solar-arc).
    pub(super) target_year: Option<String>,
    /// `--target-iso` (solar-arc).
    pub(super) target_iso: Option<String>,
    /// `--compute-aspects` / `--no-compute-aspects` (solar-arc, tri-state).
    pub(super) compute_aspects: Option<bool>,
    /// `--aspect-orb` (solar-arc).
    pub(super) aspect_orb: Option<String>,
    /// `-f` / `--format`.
    pub(super) format: Option<String>,
    /// `-o` / `--output`.
    pub(super) output: Option<String>,
    /// `--envelope` (flag, no value).
    pub(super) envelope: bool,
    /// Report/chart knobs (the pinned `with_render_flags` set, relocate only).
    pub(super) render: RenderFlags,
}

/// A JSON value the `info` commands can emit: plain string tables only.
///
/// [`InfoJson`] keeps the pinned key order (object entries are a `Vec`,
/// not a map): `serde_json` sorts built objects alphabetically, while the
/// pin emits insertion order (`methods` lists `chart_theme` before
/// `chart_language`; `houses` lists `letters` before `names`).
#[derive(Debug, Clone, PartialEq)]
pub(super) enum InfoJson {
    /// A string member.
    Str(String),
    /// An ordered list of members.
    Array(Vec<InfoJson>),
    /// An ordered object: entries keep the pinned emission order.
    Object(Vec<(String, InfoJson)>),
}

/// Raw `info` flag values straight off argv (`None` = flag not given).
#[derive(Debug, Default)]
pub(super) struct InfoFlags {
    /// The optional positional alias (`literals` only).
    pub(super) name: Option<String>,
    /// `-f` / `--format`.
    pub(super) format: Option<String>,
    /// `-o` / `--output`.
    pub(super) output: Option<String>,
    /// `--envelope` (flag, no value).
    pub(super) envelope: bool,
}

// `sky` command family: Sun, Moon and planet events.
//
// The pinned `commands/sky.py` handlers are thin wrappers over the
// already-ported domain factories: moment commands (`sun-times`, `hours`)
// read one wall-clock moment at a place (inline `--lat/--lng/--tz` first,
// then the `-s` profile, like `_location`), the `voc` moment/range split
// follows `_profile_tz`/`_attach_tz_offset`, and the pure-range commands
// (`lunations`, `ingresses`, `stations`, `mundane`) validate `--from`/`--to`
// through `_range_query` before touching the factory. Only given flags
// travel (`_given`); text is the JSON dump (the
// report generator rejects these models, like the pinned `render_text`
// fallback); `xml` names the pinned `to_context` refusal (exit 4) and `svg`
// the chart-model refusal (exit 5). Failures keep the core-conformance
// texts through `fail_with` (exit 4), never silent output.

/// Raw sky flag values straight off argv (`None` = flag not given).
#[derive(Debug, Default)]
pub(super) struct SkyFlags {
    /// `-s` / `--subject`.
    pub(super) profile: Option<String>,
    /// `--lat`.
    pub(super) lat: Option<String>,
    /// `--lng`.
    pub(super) lng: Option<String>,
    /// `--tz` / `--tz-str`.
    pub(super) tz: Option<String>,
    /// `--from`.
    pub(super) from: Option<String>,
    /// `--to`.
    pub(super) to: Option<String>,
    /// `--zodiac`.
    pub(super) zodiac: Option<String>,
    /// `--sidereal-mode`.
    pub(super) sidereal_mode: Option<String>,
    /// `--start-year` (eclipses).
    pub(super) start_year: Option<String>,
    /// `--count` (eclipses, occultations).
    pub(super) count: Option<String>,
    /// `--phase` (repeatable + CSV, lunations).
    pub(super) phase: Vec<String>,
    /// `--planets` (repeatable + CSV).
    pub(super) planets: Vec<String>,
    /// `--aspects` (repeatable + CSV, mundane names only).
    pub(super) aspects: Vec<String>,
    /// `--source` for a longitude search.
    pub(super) source: Option<String>,
    /// `--target` fixed longitude or body name.
    pub(super) target: Option<String>,
    /// `--end-longitude` for arcs.
    pub(super) end_longitude: Option<String>,
    /// `--angle` for aspects.
    pub(super) angle: Option<String>,
    /// `--orb` for aspect windows.
    pub(super) orb: Option<String>,
    /// `--planet` (occultations).
    pub(super) planet: Option<String>,
    /// `--periods` (ingresses, stations).
    pub(super) periods: bool,
    /// `-f` / `--format`.
    pub(super) format: Option<String>,
    /// `-o` / `--output`.
    pub(super) output: Option<String>,
    /// `--envelope` (flag, no value).
    pub(super) envelope: bool,
}

// `subject` and `status` command families.
//
// The pinned `commands/subject.py` handlers are thin wrappers over the
// profile store (`profiles.py`), the flag merge (`subject_resolver`) and
// the warnings funnel: `save` persists the merged recipe (JSON, 0600, the
// path on stdout and the human line on stderr), `show`/`list`/`path` read
// back without casting, and `verify` rebuilds through the factory and
// prints the `{ok, name, zodiac_type, sun, moon, ascendant}` summary with
// the subject's warnings attached. `status` is the thin wrapper over
// `diagnostics.py`: the effective backend/data/env payload as text or
// JSON, plus `--check` install assertions (a real calculation included)
// with exit 6 when one fails.
//
// Like every other family, text is the JSON dump where the report
// generator has no model (stored profiles, name lists, the verify
// summary), `xml` names the pinned `to_context` refusal (exit 4), `svg`
// the chart-model refusal (exit 5), and `--envelope` needs `json`.
// Numeric/date/frame failures keep the binary's exit-4 convention
// (argparse would exit 2); the `.json`-name, charset, all-or-nothing,
// city/online and `--set` texts are verbatim.

/// `ProfileInput` field names the pinned `--set` accepts (`extra` excluded).
pub(super) const SETTABLE_RECIPE_FIELDS: [&str; 30] = [
    "active_fixed_stars",
    "active_points",
    "altitude",
    "cache_expire_after_days",
    "calculate_dignities",
    "calculate_gauquelin",
    "calculate_local_space",
    "calculate_lunar_phase",
    "calculate_nakshatra",
    "calculate_nutation",
    "city",
    "custom_ayanamsa_ayan_t0",
    "custom_ayanamsa_t0",
    "date",
    "geonames_username",
    "houses_system_identifier",
    "is_dst",
    "iso_utc_time",
    "lat",
    "lng",
    "mode",
    "name",
    "nation",
    "online",
    "perspective_type",
    "seconds",
    "sidereal_mode",
    "time",
    "tz_str",
    "zodiac_type",
];

/// Raw `subject save` flag values straight off argv (`None` = not given).
#[derive(Debug, Default)]
pub(super) struct SubjectSaveFlags {
    /// Positional profile name.
    pub(super) store_name: Option<String>,
    /// `--name`.
    pub(super) name: Option<String>,
    /// `--date`.
    pub(super) date: Option<String>,
    /// `--time`.
    pub(super) time: Option<String>,
    /// `--seconds`.
    pub(super) seconds: Option<String>,
    /// `--iso-utc`.
    pub(super) iso_utc: Option<String>,
    /// `--lat`.
    pub(super) lat: Option<String>,
    /// `--lng`.
    pub(super) lng: Option<String>,
    /// `--tz`.
    pub(super) tz: Option<String>,
    /// `--city`.
    pub(super) city: Option<String>,
    /// `--nation`.
    pub(super) nation: Option<String>,
    /// `--online`.
    pub(super) online: bool,
    /// `--offline` / `--no-online`.
    pub(super) offline: bool,
    /// `--altitude`.
    pub(super) altitude: Option<String>,
    /// `--zodiac`.
    pub(super) zodiac: Option<String>,
    /// `--sidereal-mode`.
    pub(super) sidereal_mode: Option<String>,
    /// `--houses`.
    pub(super) houses: Option<String>,
    /// `--perspective`.
    pub(super) perspective: Option<String>,
    /// `--points`.
    pub(super) points: Option<String>,
    /// `--fixed-stars`.
    pub(super) fixed_stars: Option<String>,
    /// `--with` (repeatable).
    pub(super) with_flags: Vec<String>,
    /// `--without` (repeatable).
    pub(super) without_flags: Vec<String>,
    /// `--set` (repeatable `key=value`).
    pub(super) set_flags: Vec<String>,
}

/// Shared `-f`/`-o`/`--envelope` parsing for the `subject` readers.
#[derive(Debug, Default)]
pub(super) struct SubjectReadFlags {
    /// `-f` / `--format`.
    pub(super) format: Option<String>,
    /// `-o` / `--output` (`show` and `verify` only).
    pub(super) output: Option<String>,
    /// `--envelope`.
    pub(super) envelope: bool,
}

/// Run `subject verify SPEC` from already-split argv: rebuild the profile
/// through the factory and print the pinned summary shape.
/// The `subject verify` summary in the pinned key order (`ok`, `name`,
/// `zodiac_type`, `sun`, `moon`, `ascendant` — the pin builds that dict in
/// `subject.verify`, and JSON keeps insertion order on both sides). `sun`
/// /`moon` read the point's `sign` (absent when the subject carries no such
/// point, like the pin's `getattr` chain), `ascendant` prefers the first
/// house exactly as the pin's `sign("first_house") or sign("ascendant")`.
#[derive(Debug, serde::Serialize)]
pub(super) struct VerifySummary {
    /// Always `true` (a failure is an error, not a payload).
    pub(super) ok: bool,
    /// The rebuilt subject's name.
    pub(super) name: String,
    /// `Tropical` | `Sidereal`.
    pub(super) zodiac_type: String,
    /// The Sun's sign code, when the subject carries one.
    pub(super) sun: Option<String>,
    /// The Moon's sign code, when the subject carries one.
    pub(super) moon: Option<String>,
    /// The first-house cusp's sign code.
    pub(super) ascendant: String,
}

// Registered callable members use the actual list_targets registry and one
// acquisition owner each. Models and method side effects precede selected output.

/// Raw `call` flag values straight off argv (`None` = flag not given).
#[derive(Debug, Default)]
pub(super) struct CallArgs {
    /// The positional `Factory.method` (or bare `function`) target.
    pub(super) target: Option<String>,
    /// `--list`.
    pub(super) list: bool,
    /// `--explain`.
    pub(super) explain: bool,
    /// `-s` / `--subject`.
    pub(super) profile: Option<String>,
    /// `-S` / `--subject2`.
    pub(super) profile2: Option<String>,
    /// Repeatable `--param key=value` items, in command-line order.
    pub(super) params: Vec<String>,
    /// `-f` / `--format`.
    pub(super) format: Option<String>,
    /// `-o` / `--output`.
    pub(super) output: Option<String>,
    /// `--envelope` (flag, no value).
    pub(super) envelope: bool,
}

/// One `--param model=` document for the report pair, in the pin's
/// constructor-union order (chart data first, like `ChartDataModel`, then
/// the return/composite subject shapes the Rust report also accepts, then
/// the remaining models).
///
/// The variants differ greatly in size (subjects versus technique models),
/// but the union is built once per invocation and matched immediately, so
/// boxing every arm would only add heap traffic: the size lint stays off
/// here by decision, not by accident. Chart arms retain their decoding boxes so
/// nested subject readers do not pass complete charts through this union.
#[allow(clippy::large_enum_variant)]
pub(super) enum CallReportModel {
    /// A single-subject chart analysis.
    Single(Box<SingleChartData>),
    /// A two-subject chart analysis.
    Dual(Box<DualChartData>),
    /// A single chart retaining its actual dated, composite or return model.
    CanonicalSingle(Box<SingleChartData<kerykeion_core::subjects::chart_data::AnySubject>>),
    /// A dual chart retaining both canonical subject classes.
    CanonicalDual(
        Box<
            DualChartData<
                kerykeion_core::subjects::chart_data::AnySubject,
                kerykeion_core::subjects::chart_data::AnySubject,
            >,
        >,
    ),
    /// A canonical stored chart retaining exact supplied integer metadata.
    StoredChart(Box<kerykeion_core::subjects::chart_data::StoredChartDocument>),
    /// A return subject (cast at the return instant).
    Return(ReturnSubject),
    /// A midpoint or Davison composite subject.
    Composite(CompositeSubject),
    /// A natal-style subject.
    Subject(Subject),
    /// A moon-phase overview.
    Moon(MoonPhaseOverview),
    /// Canonical stored overview retaining exact supplied integer metadata.
    StoredMoon(Box<kerykeion_core::sky::moon_phase::StoredMoonOverviewDocument>),
    /// Annual profections.
    Profections(Profections),
    /// Canonical stored profections with exact supplied age and house metadata.
    StoredProfections(Box<kerykeion_core::techniques::profections::StoredProfectionsDocument>),
    /// Persian time-lord periods.
    Firdaria(Firdaria),
    /// Canonical stored firdaria with exact supplied plain integers.
    StoredFirdaria(Box<kerykeion_core::techniques::firdaria::StoredFirdariaDocument>),
    /// Horary significators and considerations.
    Horary(HoraryIndicators),
    /// Canonical stored horary retaining exact house-number integer metadata.
    StoredHorary(Box<kerykeion_core::analysis::horary::StoredHoraryDocument>),
    /// Mutual receptions.
    Receptions(MutualReceptions),
    /// Chart dominants.
    Dominants(Dominants),
    /// Canonical stored dominant categories retaining exact rank metadata.
    StoredDominants(Box<kerykeion_core::analysis::dominants::StoredDominantsDocument>),
    /// Zodiacal releasing periods.
    Releasing(ZodiacalReleasing),
    /// Canonical stored releasing with exact recursive period-level metadata.
    StoredReleasing(
        Box<kerykeion_core::techniques::zodiacal_releasing::StoredZodiacalReleasingDocument>,
    ),
}
