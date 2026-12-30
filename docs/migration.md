# Migrating to Kerykeion 7

Version 7 has three products: the standalone Rust `kerykeion-core` library,
the Python `kerykeion` distribution, and the independent Rust `kerykeion`
command shipped by `kerykeion-cli`. LibEphemeris is the default and recommended
engine for all three products.
The public application reference is Kerykeion 6.1.1 at the immutable pin in
`validation/source/source-pin.json`. Compare the same selected engine on both
sides; synthetic application tests retain identical providers. The
[release guide](release-7.0.0.md) records the qualification scope.

## Changes since the first v7 beta

- Python and CLI use `7.0.0`. Rust now uses its own version line, beginning
  with `kerykeion-core` 1.0.0. Replace any `7.0.0-beta.1` or `7.0.0-beta.2`
  requirement with `kerykeion-core = "1"` and refresh `Cargo.lock`.
  Cargo will not automatically move a 7.x requirement to 1.x.
- [Longitude events](longitude-events.md) are available in Rust, Python and
  the CLI. Exact contacts are separate from stays inside an arc or orb.

- The Python package no longer requires NumPy. Declare it in your application
  if you import it directly. The standalone CLI still needs no Python runtime.
- `auto` no longer discovers SPK files from the current directory. Configure
  a local SPK explicitly if a previous calculation relied on that behavior.
- On Unix, eligible external LEB files selected explicitly now use block reads.
  Keep each open file and its timestamps unchanged. If your application rewrites
  the data in place, select `LIBEPHEMERIS_LEB_READER=owned` before startup.
  See [reader selection](backend-contract.md#reader-selection-and-windows-timezone-lookup).
- A Rust logger can reenter the same backend while handling an optional LEB
  warning. This does not change the Python session nesting rules.

## Changes from 6.x

- Version 7 targets compatibility for ordinary application workflows, not
  identical module inventories or a recreation of the 6.x Python runtime.
  Use the public factories, models and extension points below. Error wording
  and which check reports first can change when several arguments are invalid.
- The built-in translations, dominant weights, point identifiers and nakshatra
  table come from Rust. Their public Python values can be inspected or copied.
  Editing those copies does not change calculation defaults. To customize a
  chart, pass `language_pack` or `celestial_points_settings` to `ChartDrawer`.
  Pass a strategy object to customize dominant scoring and `sidereal_mode` to
  select a different ayanamsa for a sidereal chart.
- Discepolo V2 is the default in Python and on the command line. Select
  `score_version="v1"` or `--score-version v1` for the configurable legacy rules.
- The Rust API is grouped by domain. Import individual models, operations and
  traits from their modules, and use the root re-exports for common entry points.
- Inline and file JSON follow the standard grammar. The validation section
  below records the input syntax and diagnostics that changed.

## Python applications

Keep using top-level factories and canonical Pydantic models. Calculations
and application logic run in Rust through `_native`; Python retains public
signatures, models and documented callbacks. Check the following before upgrading:

| If your application relies on… | In 7.x |
| --- | --- |
| A 6.x relationship score or its embedded synastry fields | Select `score_version="v1"` on the score or synastry factory. V2 has a different rule set and additional fields. |
| `use_only_major_aspects` or `axis_orb_limit` | Pass `score_version="v1"` to `RelationshipScoreFactory` or instantiate `RelationshipScoreFactoryV1`. V2 rejects these overrides; it does not silently ignore them. |
| Importing the V2 result type | `from kerykeion import RelationshipScoreV2Model` returns the same class as the existing imports from `kerykeion.schemas` and `kerykeion.relationship_score`. The explicit V2 factory returns this model and exposes read-only copies of both subjects. |
| Reading mutable score fields on the factory | Read `score_value`, `aspects` and `score_breakdown` on the result of `get_relationship_score()`. V2 snapshots its inputs and returns independent results. |
| Imports from another module's implementation | Import `ChartDrawer` from `kerykeion`, drawing helpers from `kerykeion.charts.utils` and models from `kerykeion.schemas` or their defining module. Incidental imports and internal scoring records are not a stable API. |
| Passing partial point or aspect dictionaries to `ChartDrawer` | Each point needs a `name` at construction. Active lists share the drawer’s shallow copies, including custom metadata. Complete the rows before rendering. Missing keys such as a point’s `id` or an aspect’s `color` raise `KeyError`. For complete rows, start with `DEFAULT_CELESTIAL_POINTS_SETTINGS` and `DEFAULT_CHART_ASPECTS_SETTINGS` in `kerykeion.settings.chart_defaults`. |
| Calling private `_native.chart_factory_*` convenience functions | Use the corresponding `ChartDataFactory` methods. Their public signatures and defaults are unchanged; all eight methods now share one native request. |
| Overriding a renderer's `get_initial_width()` | When comparisons are hidden, the base renderer forwards to that hook once. Transit and Progression inherit the base method and its docstring. Synastry and dual returns retain their own comparison-free widths. |
| Patching private renderer helpers or inspecting `_native` | Use documented renderer callbacks and `ChartDrawer` export methods. Private helper names, internal call order and native bindings can change. |
| Inspecting `HeliacalFactory` to discover its data path | Pass `ephe_path=` to the constructor and keep the path in your own configuration. The factory now stores it in native state. CPython 3.13+ lists `_state` rather than `_ephe_path` in `__static_attributes__`; neither field is a public getter. |
| Root logging configured by a calculation | Configure your own logging handler before the first call. Do not rely on a previous chart having captured a particular stderr stream. |
| SDK constants such as `ephe.MEAN_NODE`, `ephe.TRUE_NODE` and `ephe.EARTH` | Import `STANDARD_PLANETS` from `kerykeion.settings.config_constants` and look up `"Mean_North_Lunar_Node"`, `"True_North_Lunar_Node"` or `"Earth"`. An available body ID does not imply the body is a valid target for every calculation. |
| Continuing after `ephe.close()` | Call `ephe.reopen()` before requesting another calculation. |
| Exact backend versions, executable paths, CLI help or metadata | Read the installed version and selected backend from `status`. A standalone executable does not report a Python interpreter. Parse the data payload rather than comparing environment metadata to a 6.x constant. |

These differences do not relax numerical checks. Compare equivalent score
profiles with the same engine, data coverage, settings and inputs. For example,
`ephe.__version__` on the native LibEphemeris backend identifies the Rust SDK
(`2.1.0`), not the Python SDK (`4.1.0`) used by the 6.1.1 reference.

Install the actual ABI3 wheel for Python 3.12 or later as described in
[the installation guide](install.md). A successful import alone does not
qualify all public behavior.

An offline subject supplies coordinates and a timezone, avoiding GeoNames:

```python
from kerykeion import AstrologicalSubjectFactory

subject = AstrologicalSubjectFactory.from_birth_data(
    name="Ada", year=1990, month=6, day=15, hour=12, minute=30,
    lng=0.0, lat=51.5074, tz_str="Etc/GMT", online=False,
)
assert subject.name == "Ada"
```

An absent or blank `KERYKEION_BACKEND` selects LibEphemeris. The candidate
uses the Rust SDK directly and requires no Python astronomy package.
Configure external data before importing Kerykeion. See
[the local-data setup](#real-offline-libephemeris-library-paths).

Inspect actual source metadata rather than assuming a request flag proves a
physical source. Missing LibEphemeris resources never activate a different
engine or Python fallback.

The existing shared `ephe` seam, mutable settings, dominant strategies, renderer
protocols and caller callbacks remain documented extension points. Arguments
are converted once to declared types. Callbacks retain their return values and exceptions. See [the typed contract](backend-contract.md).

Model conversion retains only immutable declarations and lookup keys. Current
public field values are read on every call, including changes to nested models;
partial views and aliases retain their mapping semantics. A caller's models,
configuration snapshots and calculated results are never cached.

Timezone resolution reads the current public `zoneinfo.TZPATH` at entry. Rust
may share an unchanged parsed TZif file, but selects the path again on every
call and invalidates reuse when file identity or version inputs change. Path
reordering, replacement and fallback therefore remain observable. This is
immutable rule reuse, with no dependence on CPython's internal timezone cache.

## Rust applications

For a Python-background introduction to Rustdoc, borrowed values, `Option` and
`Result`, read [Reading the Rust API](rustdoc-for-python-users.md). Function docs
explain applicable units/scales, defaults, absence, errors and runnable examples;
a floating-point type alone does not define an astronomical convention.

Core is the `kerykeion-core` package, imported as `kerykeion_core`. It has
typed models, builders and backend traits and depends on neither PyO3 nor
Pydantic. Backend adapters own vendor flags and types. Use the
workspace Rustdoc for constructors, units, validation, warnings and errors;
Python signatures are preserved by the Python facade, not imposed on Rust
builders. Pin `kerykeion-core = "=1.0.0"` to reproduce this exact release.

Use `kerykeion_core::LibEphemerisBackend::with_default_leb_file()`
for the default native discovery path. It captures SDK configuration without
opening coefficient files; the operation needing data acquires a native Session.
Explicit file/directory constructors retain their own admission contracts.
The adapter pins `libephemeris-core` 2.1.0 at `ba774970`; its Rust crate name is
`libephemeris_core`. Use native Runtime/Session interfaces, not retired replay
or continuation protocols. Core remains independent of SDK/Python types.
Paired coordinate reads use its call-scoped `prepare_positions_ut` handle while
retaining both full scalar calculations. Current SDK name resolution prioritizes
literal Flamsteed names over ordinal queries. In `auto` mode, a missing explicitly
configured LEB file fails at session creation, before the first body lookup.

Direct calls through `RasterIo` return `SvgRasterError::Io` with
`ErrorKind::InvalidInput` when the input filename is absent or the reader has
already been closed.

## The command line

Install `kerykeion-cli` separately. The removed `kerykeion_cli` Python package
and `python -m kerykeion_cli` are not supported entry points. The command runs
without a Python runtime. Command names, options, defaults, outputs, exit codes
and Kerykeion-level errors remain in scope.

```sh
kerykeion natal --date 1990-06-15 --time 12:30 \
  --lat 51.5074 --lng 0 --tz Etc/GMT --name Ada --offline -f text
```

Place global backend options before the command. The active default is native
LibEphemeris; `--backend libephemeris` makes that choice explicit. Requests for
an unbuilt engine fail without fallback. See
[the CLI guide](../cli/README.md) and installed manual.

For `subject verify example -f json --envelope`, read the verification fields
from `data`. The envelope also includes the running version and backend, so
the entire document is not byte-identical across major versions.

## Numerical and data contracts

Use f64 without fast-math or fitted compensation. Preserve native output
layouts, flags, actual sources and diagnostics. UTC, UT and TT are distinct;
operation docs state the scale. Civil dates use astronomical year numbering,
including year zero. Checked native integer domains produce clear errors
instead of overflow. Non-finite solar-arc positions are rejected by the same
native-capacity admission; interpreter conversion wording is not preserved.
No tolerance changes or narrowed date ranges close a gap.

Pass a dated natal subject to `PlanetaryReturnFactory`. In particular,
`model_copy(update={"julian_day": None})` bypasses Pydantic validation and
leaves a required field empty. Version 7 rejects that input when constructing
the factory, rather than waiting for a heliocentric search. Handle
`KerykeionException` around construction as well as the search. Do not
substitute the search start date for the missing birth instant.

### Raw LibEphemeris exceptions

Catch errors on the handle you call, not on a separately installed Python
`libephemeris` package. In 7.x the native facade defines its own exceptions in
`kerykeion.ephemeris_backend.backend`. For example, a raw crossing rejected
for unsupported flags raises `ephe.Error`. For a failed `fixstar_mag` or
`fixstar2_mag` lookup, catch `ephe.StarNotFoundError` and inspect `star_id`
and `search_type`. For invalid observer coordinates, read the exception
fields rather than parsing `repr(error)`, which now includes the coordinate
and its limits.

```python
from kerykeion.ephemeris_backend.backend import ephe

try:
    ephe.set_topo(361, 91, 0)  # longitude and latitude in degrees, height in metres
except ephe.CoordinateError as error:
    print(error.coordinate_name, error.value, error.min_value, error.max_value)
    # latitude 91.0 -90.0 90.0
```

When LibEphemeris reports a sample outside its coverage in `calc_ut`, `calc`,
`calc_pctr` or `time_equ`, catch `ephe.EphemerisRangeError` (a subclass of
`ephe.CalculationError`). Read `start_jd`, `end_jd` and `requested_jd` in
Julian days and `body_id` when available. The failed sample may be just
outside the window even when the input date is on its boundary. An absent
or unreadable data file is a different error. No other engine is tried.

The same range exception applies to `fixstar_ut`, `fixstar2_ut`, `fixstar`
and `fixstar2`. A star can be in the catalog even if its position is
unavailable: `body_id` can identify the Earth (14) rather than the star.
For UT calls, `requested_jd` can be the converted instant used to sample
that body. Use `ephe.batch_fixstars_ut(names, jd_ut, skip_errors=True)` to
keep a `None` slot for each unavailable observation. This does not suppress
shared clock failures or change the order of the other results.

For `calc_ut`, `calc` and `calc_pctr`, catch `ephe.UnknownBodyError` before
`ephe.Error`. Its `body_id` identifies the rejected body, which can be the
**center** of a planet-centric request. A known moon without a LEB channel
can instead raise `ephe.Error` because the selected mode lacks satellite
SPK access. Neither refusal changes the selected data or engine.

The raw LibEphemeris setter validates latitude first and accepts longitude
from −180° through 360°. A rejected update leaves the previous observer intact.
A topocentric `ephemeris_session` instead requires longitude in [−180°, 180°].

### Optional LibEphemeris eclipse calls

For `ephe.sol_eclipse_max_time`, supply both `lat` and `lon` in degrees
(north and east positive), or omit both. In 7.x an incomplete site raises
`ValueError` **before** the approximate UT Julian day is converted. A global
search ignores `altitude`, even `None`; a local search requires a numeric
height in metres if you supply one. Omit `flags`: it has no effect on this
search. In contrast, the 6.1.1 Python binding can reject `None` for flags or
an unused global height during conversion.

```python
from kerykeion.ephemeris_backend.backend import ephe

# With LibEphemeris data covering the search interval:
maximum_jd, gamma = ephe.sol_eclipse_max_time(2460409.28)
local_jd, separation = ephe.sol_eclipse_max_time(2460409.28, lat=32.7, lon=-96.8)
```

Both times are UT Julian days. The global second value is gamma in Earth
radii; the local one is separation in degrees. A conversion failure keeps
its original exception and adds a note naming the operand. A non-finite
solver evaluation raises `ValueError` with the rejected value, which need
not be the value passed by the caller.

For `ephe.get_saros_number`, pass a finite UT Julian day and either `"solar"`
(the default) or `"lunar"`, case insensitive. The 7.x handle validates the
kind first and rejects non-finite days rather than returning a catalog result.
For `ephe.calc_solar_eclipse_duration`, only the low three ephemeris-selection
bits of `flags` reach the calculation. For example, `65538` now requests the
same local central-phase duration in minutes as `2`, rather than passing a
sidereal flag to the SDK.

### Signed zero in angular helpers

As in Python 6.1.1, `ephe.degnorm`, `ephe.radnorm`, `ephe.difdegn`,
`ephe.difdeg2n` and `ephe.difrad2n` preserve the selected engine's zero sign.
For example, `ephe.degnorm(-360.0)` returns `-0.0` with LibEphemeris.
Use `float.hex()` to distinguish positive and negative zero.

### Degree splitting and node calculations

Both engines accept signed 32-bit integers for `roundflag` in `ephe.split_deg`
and for `method` and `flags` in `ephe.nod_aps` (TT) and `ephe.nod_aps_ut` (UT).
Values outside `-2**31` through `2**31 - 1` raise `OverflowError`; no high bits
are silently discarded. Pass the intended flags directly, for example
`ephe.nod_aps_ut(2451545.0, 4, method=1, flags=258)` for Mars.

With LibEphemeris, catch `ephe.UnknownBodyError` for an unknown target and
inspect its `body_id`. Catch the broader `ephe.Error` for a known target whose
nodes the engine does not implement. Both time scales use these public errors.

For `ephe.split_deg(45.5, 8)` and other segment requests, LibEphemeris checks
the unreduced angle: NaN raises `ValueError`, and infinity or a magnitude of
at least `2**63` degrees raises `OverflowError` even with segment flags.

### LibEphemeris lunar occultations

Pass `0` for the Sun, not an empty star name. For example,
`ephe.lun_occult_when_loc(2460310.5, 0, (12.5, 41.9, 0), backwards=32768)`
requests one conjunction. Passing `""` instead raises `ephe.StarNotFoundError`
with the original query. The three `lun_occult_*` calls send the complete
calculation flags to the SDK. A combination accepted for a fixed star may
raise `ephe.Error` for a numeric body. Use the default `flags=2` unless you
need a specific calculation mode; pass direction bits in `backwards`.

### Engine configuration

Leave `KERYKEION_BACKEND` unset or set it to `libephemeris`. Remove obsolete
engine selections and configure the appropriate data before comparing results.
An unsupported selection raises an error. Kerykeion cannot migrate provider
state or search paths automatically. Check the configured paths before migrating.

### SPK files in the current directory

`auto` mode no longer loads the `.bsp` files of the process working directory by
itself. A result that depended on such a file can change. Set the native JPL/SPK
directory, for example with `set_ephe_path` or the CLI `--ephe-path` option.

### Shared application boundaries

Documented replacement providers receive the discovery path and sidereal
configuration before the first star read, with the original cleanup and error
precedence. Nested discovery sessions retain the existing nesting error; an
empty discovery does not enter or reset an enclosing session.

### Features from Python 6.1.1

- `EphemerisDataFactory.iter_ephemeris_data(as_model=False)` yields a sample
  as a dictionary or a canonical model. The list API keeps the same fields
  and order. The iterator releases the calculation session between samples.
  The CLI lists and explains the iterator in `call`. For CLI output, use
  `call EphemerisDataFactory.get_ephemeris_data` to serialize a list of samples.
  JSON and text refuse the iterator with exit code 4.
- To save memory, `get_ephemeris_data` and
  `get_ephemeris_data_as_astrological_subjects` may convert a sample to its models
  before they calculate the next one. They calculate all samples first when a
  Kerykeion service or model is replaced, when DEBUG logging is enabled, from 60
  degrees of latitude, and when the first sample logs a warning. In any other case,
  a model replaced by a logging handler during the series applies from the sample
  that logged the message.
- `ChartDrawer(show_ephemeris_notes=True)` and the CLI flag
  `--show-ephemeris-notes` add localized SVG notes from the chart's unavailable
  points and recorded approximate positions. The default omits the notes.
  Override their labels through `language_pack` using
  `ephemeris_omitted_points` and `ephemeris_approximate_positions`.
- `kerykeion.ephemeris_backend.coverage.get_body_coverage(body_id, jd)` queries
  metadata from the selected backend for a UT Julian day. Backends without
  the coverage operation report their original attribute error.
- Primary directions include exact horizon contact. V2 requires its declared
  points to be active as well as present. Native JPL provenance identifies
  ephemeris-grade positions.
- Legacy lunar and solar helpers keep an active LibEphemeris session's data
  selection. Omitted paths retain external SDK configuration and native
  discovery. The native adapter uses its own tracing and range errors.

### Input validation and diagnostics

- Kerykeion reports invalid civil components using their supplied values and
  accepted bounds. An invalid day includes the year, month and final day of
  that month. Error text uses the same component vocabulary on supported
  Python versions. A parser error can also expose its original Rust source in
  the cause chain. Callback exceptions retain their original Python object.
- Argument parsing validates zodiac names and orb strategies before calculation.
  The first diagnostic may change when a call contains several invalid inputs.
  Searches that ignore aspect options still ignore them when aspects are disabled.
- File and inline JSON use the standard JSON grammar. Use `null` for missing
  data. `NaN`, `Infinity`, unpaired surrogate escapes and excessive nesting
  are refused. Objects retain input key order, and a duplicate member takes
  its final value.
- Calendar prefixes accept ASCII decimal digits. The CLI uses one help and
  diagnostic presentation across supported Python versions. Numbers in
  validation diagnostics use Rust display formatting.
- Environment settings trim standard Unicode whitespace. Dotenv files use LF
  or CRLF line endings. Use line breaks supported by the file format when
  transferring configuration from another application. Fixed-star names and
  logging levels trim standard Unicode whitespace. Use spaces, dashes or
  underscores in star slugs and a plain name such as `DEBUG` for a log level.
  ASCII information separators U+001C through U+001F are treated as part of
  the input in these lookups and in astronomical ISO dates.

The SDK's enabled `bundled-data` feature supplies its base coefficient image.
Wider external data remains separately admitted: approved filenames and byte
sizes govern admission; actual opened-file/source checks establish use.
Source licenses, fonts and notices remain bundled. No numerical reference
vectors or calculated SVG goldens are
produced by qualification.

## Real offline LibEphemeris library paths

The default adapter uses `libephemeris-core` 2.1.0 with `bundled-data`
and `nbody` enabled. Bundled base data does not establish coverage for every
date, body or operation. To select existing external cumulative groups, configure
the SDK data root and tier before launching the command or importing Python:

```sh
export LIBEPHEMERIS_DATA_DIR=/absolute/path/to/libephemeris
export LIBEPHEMERIS_PRECISION=extended
export KERYKEION_LEB_MODE=leb
kerykeion --backend libephemeris status --check
```

The data root contains `leb/base_core.leb2`, `leb/medium_core.leb2` and the
corresponding installed tier/group files. Native SDK discovery owns cumulative
group selection. Do not rename or modify data to satisfy a check. The `leb`
mode is the Kerykeion default and uses sealed networking; missing required
resources produce explicit native errors. `auto`, `skyfield` and `horizons`
are explicit native provider modes with their own resource and network requirements.

By default `auto` tries LEB, then local JPL, then the offline DE441-H1
model for supported planetary positions. The model is not a JPL precision
guarantee and does not extend event or minor-body coverage. Check the actual
source on each point. The `leb` setting above disables this planetary fallback.
Rust consumers can omit the coefficients with `default-features = false` and
`features = ["libephemeris"]`. Choose `horizons` explicitly for remote calculations.

`LIBEPHEMERIS_LEB` is the SDK's native explicit-file configuration and retains
its companion-group resolution. `KERYKEION_LEB_FILE`, CLI `--leb-file` and
Python `ephe.select_leb(path)` instead request a consumer explicit single-image
owner. Keep those contracts distinct when a calculation needs multiple groups.

The selection also affects point provenance. The single-image loader checks
the file format without hashing the bytes. For example, the same official
Base file that the SDK recognizes as `source_reviewed=True` can report
`source_reviewed=False` and `precision_class="unverified-local"` when selected
with `KERYKEION_LEB_FILE`. To retain the SDK's review policy, use native SDK
discovery or set `LIBEPHEMERIS_LEB` before import without a single-image
override. Do not infer review status from the filename or coverage dates.

Native path/file/mode setters use the retained Runtime; environment changes do
not silently replace that captured owner. Session cleanup re-applies the mode
captured at Kerykeion import, even after a reset callback fails.
