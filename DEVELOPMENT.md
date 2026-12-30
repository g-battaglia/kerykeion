# Kerykeion development guide

## Prerequisites

Use Python 3.12 or later, `uv`, Rust 1.98.1, a native C toolchain and
the build tools in the [installation guide](docs/install.md#build-the-artifacts).
The library and CLI are built separately. A Python source checkout needs its
matching native extension before it can run.

## Quick start

Use locked dependencies. Before a build, check that at least
20 GiB are free. Run one heavy job at a time with two compiler jobs and the
repository's 12 GiB watchdog. `tools/dev.py` applies these limits to builds
and suites. Use Python 3.12+, `uv`, the pinned Rust toolchain and populated
Cargo and `uv` caches. The commands do not fetch missing dependencies.
The Python tests also need the NumPy version of `uv.lock` in the `uv` cache: they
install it after the wheels have passed the checks without it.

```sh
uv venv --offline --python 3.12 .venv  # only if you need a new environment
.venv/bin/python tools/dev.py setup    # install build tools into this venv
.venv/bin/python tools/dev.py doctor
.venv/bin/python tools/dev.py check    # quick; no release build
.venv/bin/python tools/dev.py test --scope core  # or cli
.venv/bin/python tools/dev.py test --scope python --file test_relationship_score_v2.py
.venv/bin/python tools/dev.py verify --dry-run
```

`build` creates fresh release wheels, installs both products in a new
`target/dev/` directory, checks their binary hashes and runs an offline smoke
test. Python tests use that installation, not an existing extension. For
matched dependencies, pass `--constraints target/oracle/lib-only/requirements.txt`
to the Python test command after [preparing the reference](docs/contributing.md#choose-a-check).
`verify` runs the quick checks, Clippy, Core and CLI suites and selected installed
Python tests. `verify --level full` adds documentation, the wheel suite,
[snapshot comparison](tools/snapshot/README.md), pinned oracle checks and
benchmarks. It stops on the first failing command. See `--help` for the
required baseline, Base data and idle-host confirmation. These local checks
are not release qualification.

## Project structure

| Directory | Responsibility |
| --- | --- |
| [src](src) | Typed domain models, calculations, rendering, reports and backend contracts |
| [crates/python](crates/python) | PyO3 extension and conversion to public Python objects |
| [python/kerykeion](python/kerykeion) | Python signatures, Pydantic models, settings and callback seams |
| [crates/cli](crates/cli) | Argument parsing, commands, output and exit codes |
| [cli](cli) | Distribution metadata, manual and CLI user guide |
| [tests](tests) and [validation](validation) | Regression cases, compatibility inputs and provenance |
| [tools](tools) | Local builds, comparisons, resource limits and packaging checks |

## Development workflow

1. Trace the request through the [contributor walkthrough](docs/contributing.md#follow-one-request).
2. Change application logic in Core. Preserve Python signatures and type conversions.
   Keep exit codes and exception selection at the CLI and Python boundaries.
3. Choose the relevant [tests](TEST.md) and rebuild the wheels after native changes.
4. Update the [public documentation](docs/documentation-contract.md) and run
   the examples from a clean directory against the installed product.

## Debugging

For missing modules or stale behavior, check which interpreter and installed
wheel you are using. For missing ephemeris data, check the [data directory and
precision tier](docs/install.md#backend-location-and-external-data).
For a numerical difference, record the inputs and [reproduce the difference](docs/contributing.md#reproduce-a-difference)
with matching engine and data.

## Building the package

Follow [local packaging](docs/install.md) and the [release checklist](docs/release-7.0.0.md).
Version 7.0.0 remains frozen. Local verification does not authorize publication.
