# kerykeion-cli

**Astrology command line for agents and humans.**

LibEphemeris is the default and recommended engine. It uses NASA/JPL ephemerides.

Calculate astrology charts, inspect results and generate SVGs from the terminal, without writing Python integration code. `kerykeion-cli` is a Rust binary linked to [Kerykeion Core](https://www.kerykeion.net), with readable reports and command help for people, plus structured output, command discovery and explicit error codes for AI agents and automation.

## Install

Use Python 3.12 or later to install the CLI in a virtual environment.
`kerykeion --version` reports the CLI version, `7.0.0`, not the underlying
Kerykeion Core version, `1.0.0`:

```bash
python3.14 -m venv .venv
.venv/bin/python -m pip install "kerykeion-cli==7.0.0"
.venv/bin/kerykeion --version
```

The wheel contains the native `kerykeion` executable, manual, original notices
and retained third-party/font license texts. It has
no Python package or Python runtime dependencies, and it does not require the
separate `kerykeion` Python distribution. Python is used by the installer; the
command executes Rust directly. Installing the Python library alone adds no
shell command. Use `kerykeion`, rather than a Python module launcher.

For a development build from this repository, run `maturin build --bindings bin`
from `cli/`; its `pyproject.toml` selects the binary crate. See the
[local installation guide](https://github.com/g-battaglia/kerykeion/blob/v7/docs/install.md) for the coordinated build,
source-distribution rehearsal and actual wheel/license checks. The wheel's
platform tag identifies the target operating system and architecture.
LibEphemeris includes Base data. Wider date coverage requires external files. The [release guide](https://github.com/g-battaglia/kerykeion/blob/v7/docs/release-7.0.0.md) identifies the current
preparation and exact qualification scope. No upload occurs during preparation.

## Automation

Use `kerykeion --help` for commands and `kerykeion call --list` for supported factories. Specify an output format when writing scripts.

An example task for an agent:

> Use kerykeion-cli to calculate an offline natal chart for 15 July 1990 at 18:00 in London, using latitude 51.5074, longitude -0.1278 and Europe/London. Save a Modern SVG with the Dark theme and a JSON result including warnings. Report any coverage limitations instead of filling in missing data.

## First chart

For a single offline calculation without a saved profile, run:

```bash
kerykeion natal --date 1990-06-15 --time 12:30 --name Ada \
  --lat 51.5074 --lng 0 --tz Etc/UTC --offline -f json
```

In offline mode, the calculation uses the supplied coordinates and time zone.
The JSON fields `city` and `nation` keep their default labels, `Greenwich` and
`GB`. The `--city` option requires online lookup and cannot be combined with
coordinates.

For repeated calculations, save the birth data once, then reuse the profile:

```bash
kerykeion status --check -f json

kerykeion subject save example --name "Example Person" --date 1990-07-15 --time 18:00 \
  --lat 51.5074 --lng -0.1278 --tz Europe/London --offline

kerykeion natal -s example -f text
kerykeion natal -s example -f json --envelope -o example.json
kerykeion natal -s example -f svg -o example.svg --theme dark
kerykeion natal -s example -f xml -o example.xml
```

Modern is the default chart style. SVG output is suitable for display or embedding; JSON preserves the calculation data; XML supplies structured chart context for an LLM. Format support depends on the command and result type. Unsupported formats are rejected rather than silently substituted.

Add `--show-ephemeris-notes` when a chart SVG should list unavailable points
and positions with approximate provenance. The footer uses information already
present in the chart data.

## Synastry scoring

With two saved profiles, `synastry` includes house comparisons and a relationship
score. The default scoring profile is V2; select `v1` explicitly for legacy
scoring. The selector changes the score, not the subjects' astronomical positions.
It is available on `synastry` and `relationship-score`, not on other chart commands.

```bash
# Replace first/second with two existing profile names or profile file paths.
kerykeion synastry -s first -S second -f json
kerykeion synastry -s first -S second --score-version v1 -f json
kerykeion relationship-score -s first -S second --score-version v2 -f json
```

Invalid scoring profiles are rejected. Transit, return and progression charts
include house comparisons but do not request a relationship score.

## An agent workflow: discover, calculate, inspect

Ask the installed CLI what it supports instead of guessing parameter names:

```bash
kerykeion --help
kerykeion info literals SiderealMode -f json
kerykeion call --list -f json
kerykeion call ProfectionsFactory.from_subject --explain -f json
kerykeion call ProfectionsFactory.from_subject -s example -f json
```

Prefer the curated commands for common tasks. Use `call` when a public factory or parameter is not covered by them. The dispatcher accepts public library targets, refuses private or arbitrary Python names, and reports unsupported parameter types. It is not an arbitrary-code execution interface or a security sandbox.

## What you can calculate

| Area | Capabilities |
| --- | --- |
| Charts | Natal, synastry, transit, returns, midpoint composite and progressions |
| Analysis | Aspects, dominants, relationship scores, Moon context and midpoints |
| Predictive and locational | Primary directions, solar arc, secondary progressions and astrocartography |
| Traditional | Profections, firdaria, zodiacal releasing, receptions and horary indicators |
| Sky events | Eclipses, lunations, ingresses, stations, occultations and heliacal events |
| Time series | Ephemeris samples and transit timelines, with optional subjects and dignities |
| Daily calculations | Sun times, planetary hours and void-of-course Moon |

> **Davison note:** the library's `CompositeSubjectFactory.get_davison_composite_subject_model`
> has no dedicated `composite --davison` command. The `composite` command is the midpoint
> composite; reach Davison from the terminal with
> `kerykeion call CompositeSubjectFactory.get_davison_composite_subject_model -s ada -S bob`.


For example, reuse the profile above to build a transit timeline, or query sky events independently:

```bash
kerykeion transits -s example --from 2026-01-01 --to 2026-01-02 \
  --include-subjects --calculate-dignities -f json -o transits.json

kerykeion sky lunations --from 2026-01-01 --to 2026-02-01 -f json
kerykeion sky ingresses --help
kerykeion sky stations --help
```

## Output contracts for agents and scripts

Output defaults to text on a terminal and JSON in a pipe. In automation, specify `-f` explicitly so the result does not depend on terminal detection. Use `-o` to write a file.

Payloads go to **stdout**; warnings and diagnostics go to **stderr**. With `-f json --envelope`, the output contains:

| Field | Content |
| --- | --- |
| `kerykeion` | Version, backend and generation timestamp |
| `warnings` | Structured warnings, including coverage and fallback information |
| `data` | The calculation payload |

Inspect the result with `jq` (installed separately):

```bash
kerykeion natal -s example -f json --envelope \
  | jq '{backend: .kerykeion.backend, warnings: .warnings, sun: .data.sun.sign}'
```

`--envelope` is JSON-only. `--warnings-as-errors` returns exit 9 if warnings occur, **after writing the payload**. Do not treat a written file as proof of success without checking the exit code.

| Exit code | Meaning |
| --- | --- |
| 0 | Success |
| 1 | Unexpected error; use `--traceback` for diagnostics |
| 2 | Command-line syntax rejected by the parser |
| 4 | Invalid input or unsupported output format |
| 5 | Library calculation error |
| 6 | Ephemeris coverage or data-file problem |
| 7 | Network error |
| 8 | Sampling limit exceeded |
| 9 | Warnings treated as errors |
| 130 | Interrupted |

## Input accuracy, privacy and coverage

Always supply explicit coordinates, an IANA timezone and `--offline` when location lookup is unnecessary. Do not let an agent invent an unknown birth time, timezone or coordinate. Ambiguous local times require an explicit choice; inspect command help before proceeding.

Saved profiles contain personal birth data. Profile files are written with `0600` permissions. Keep real profiles, exported charts and JSON results out of public repositories and logs.

LibEphemeris is the native default. With no backend request, Core resolves its
configured local resources; an absent or unusable resource produces an explicit
error. Existing
`KERYKEION_LEB_FILE` and native configuration select the LEB resource. To select a
particular file through root options, place them before the command:

```bash
kerykeion status --check
kerykeion --backend libephemeris --leb-file /path/to/base_core.leb2 status
```

Check warnings and provenance for the coverage of the requested operation.
The executable uses only LibEphemeris and reports unsupported engine selections.

Online city/timezone lookup is available through Core's native GeoNames client
(upstream `ureq` with rustls) and JSON TTL cache. Set
`KERYKEION_GEONAMES_USERNAME` to your own account; the shared default retains its
warning and service limits. Use complete coordinates/timezone with `--offline`
when lookup is unnecessary. The CLI is not permanently network-sealed, and HTTP
session/cache internals from the old Python dependencies are not reproduced.

## Commercial projects

For commercial projects, use the hosted **[Astrologer API](https://www.kerykeion.net/content/astrologer-api/)**. The package documented here is the local Kerykeion CLI, not a client for that hosted service.

The local library and CLI are distributed under **AGPL-3.0**. The API recommendation does not change the rights and obligations of that license. See the complete [license](LICENSE) and the retained [notices and grants](licenses).

## Documentation and man page

- [CLI reference](https://github.com/g-battaglia/kerykeion/blob/v7/cli/man/man1/kerykeion.1)
- [Python library README](https://github.com/g-battaglia/kerykeion/blob/v7/README.md)

The wheel includes `man/man1/kerykeion.1` as package data. To read it from the
active installation:

```bash
man -M "$(python3.14 -I -c "from importlib.metadata import distribution; print(distribution('kerykeion-cli').locate_file('man'))")" kerykeion
```

A direct Cargo installation installs the executable only; use
`man -M cli/man kerykeion` from this repository for its manual.
