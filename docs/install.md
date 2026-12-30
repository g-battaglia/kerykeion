# Local 7.0.0 beta 2 installation and verification

The Rust `kerykeion-core` library uses version `7.0.0-beta.2`. The Python
`kerykeion` distribution and the independent `kerykeion-cli` binary distribution
use the equivalent Python version `7.0.0b2`.
The local packaging target is macOS arm64. The Python extension uses abi3 for
Python 3.12 and later; the CLI executable does not use a Python interpreter.
LibEphemeris is the default and recommended engine. Wider LEB, SPK and ASSIST
data remain external. The adapter pins `libephemeris-core` 2.1.0 with
`bundled-data` and `nbody`. Bundled Base coefficients do not imply coverage for every date, body
or operation. No Python ephemeris package is a runtime dependency. Native
resource/preparation/result lifecycles follow the pinned SDK contract.

See the [release guide](release-7.0.0.md) for artifact status and qualification.

The macOS standalone executable defers acquisition of its optional system BLAS
resource until an operation uses it. No additional framework download or Python
runtime is needed. The public library retains its original native linkage;
see [native CLI resources](cli-native-resources.md) for acquisition failures,
platform behavior and implicit host-local time.

## Install the beta from PyPI

Once the beta is published, choose one of the following. Unpinned installs
can still select the stable 6.x release.

```sh
python -m pip install "kerykeion==7.0.0b2"       # library only
python -m pip install "kerykeion[cli]==7.0.0b2"  # library and command
uv tool install "kerykeion-cli==7.0.0b2"          # command only
```

The library wheel does not require NumPy or the separate Python LibEphemeris
SDK. Check `python -c 'import kerykeion; print(kerykeion.__version__)'` for
the library and `kerykeion --version` for the CLI. The latter prints the Rust
version `7.0.0-beta.2`. For worked examples see the [Python skill](../skills/kerykeion/SKILL.md)
and [CLI skill](../skills/kerykeion-cli/SKILL.md).

## Choose a starting point

- Already have the wheels? [Install Python](#install-the-python-library) or
  [install the CLI](#install-the-native-cli-separately) in separate environments.
  Neither product needs the other.
- Working on a local change? Follow the [contributor guide](contributing.md).
  `python tools/dev.py build` builds and checks both release wheels using the
  offline cache. It does not publish or install globally.
- Qualifying a distribution? Keep the wheel and source archive receipts from
  the build below, then [verify the artifacts](#verify-the-artifacts).
  A local smoke test is not a substitute for that qualification.

## Build the artifacts

Run from the repository root only when the shared target is available. The root
pyproject selects the native Python extension with LibEphemeris;
`cli/pyproject.toml` selects Maturin's binary bindings. Rust is pinned by
`rust-toolchain.toml`. Use Maturin **1.15.0 or later, below 2.0**, as required by
both build manifests. The library wheel must contain its CycloneDX SBOM under
`kerykeion-7.0.0b2.dist-info/sboms/`, with a valid wheel RECORD entry and the
immutable native SDK identity. Successful compilation alone does not verify that
dependency evidence.

```sh
export CARGO_BUILD_JOBS=2
export CARGO_INCREMENTAL=1
export CARGO_NET_OFFLINE=true
export PYO3_PYTHON=/opt/homebrew/bin/python3.14
ARTIFACT_SOURCE_ROOT="$PWD"
ARTIFACT_BUILD_ROOT="$(mktemp -d /private/tmp/kerykeion7-build.XXXXXX)"
export CARGO_TARGET_DIR="$ARTIFACT_BUILD_ROOT/cargo-target"
ARTIFACT_ARTIFACTS="$ARTIFACT_BUILD_ROOT/wheels"

maturin build --release --strip --locked --offline --out "$ARTIFACT_ARTIFACTS"
maturin sdist --out "$ARTIFACT_ARTIFACTS"
(cd cli && maturin build --bindings bin --release --strip --locked --offline \
  --out "$ARTIFACT_ARTIFACTS")
(cd cli && maturin sdist --out "$ARTIFACT_ARTIFACTS")
```

Offline builds need the declared Cargo, Git and build-tool dependencies cached.
If a current identified library wheel already exists, do not build it again for
this guide. Select actual filenames from the build output; platform tags may
differ. Record the source commit and artifact hashes before installing:

```sh
ARTIFACT_LIBRARY_WHEEL=/absolute/path/kerykeion-7.0.0b2-cp312-abi3-macosx_11_0_arm64.whl
ARTIFACT_SDIST=/absolute/path/kerykeion-7.0.0b2.tar.gz
ARTIFACT_CLI_WHEEL=/absolute/path/kerykeion_cli-7.0.0b2-py3-none-macosx_11_0_arm64.whl
ARTIFACT_CLI_SDIST=/absolute/path/kerykeion_cli-7.0.0b2.tar.gz
git rev-parse HEAD
git status --short
shasum -a 256 "$ARTIFACT_LIBRARY_WHEEL" "$ARTIFACT_SDIST" "$ARTIFACT_CLI_WHEEL" "$ARTIFACT_CLI_SDIST"
```

### Engine configuration

LibEphemeris is the only engine supplied with the Python module and CLI.
Installing a Python astronomy package cannot change the engine.

### Rebuild the library from its source distribution

Extract outside the checkout into a new directory. Build from the extracted
project, using the same declared features, toolchain and offline dependency
cache; no adjacent development repository may be required. Keep the rebuilt
wheel separate from the original one.

```sh
ARTIFACT_REBUILD="$(mktemp -d /private/tmp/kerykeion7-sdist.XXXXXX)"
tar -xzf "$ARTIFACT_SDIST" -C "$ARTIFACT_REBUILD"
(cd "$ARTIFACT_REBUILD/kerykeion-7.0.0b2" && \
  CARGO_TARGET_DIR="$ARTIFACT_REBUILD/cargo-target" maturin build \
  --release --strip --offline --out "$ARTIFACT_REBUILD/wheels")
```

Check the actual extraction directory before running the build. Preserve the
original sources, lockfile, assets and legal files; do not repair the extraction
with files from the checkout. A successful rebuild proves the packaging path,
not byte-for-byte reproducibility or scientific acceptance.

Maturin excludes the separately distributed CLI from this library workspace.
It also omits the root `default-members = ["."]` selection and records
the platform-time crate's existing `README.md` in its package metadata;
the README bytes and every other Cargo value remain unchanged.
Cargo therefore prunes unused CLI entries from the copied full-workspace lock
during a normal sdist build. Compare the original lock with the rebuilt lock.
Only unreachable entries may disappear. All surviving versions, sources,
checksums, dependency rows and Git pins must match. The additional `--locked`
check failed because it disallows pruning. Repository builds retain `--locked`.

### Rebuild the CLI from its source distribution

The CLI has its own source archive. Extract it separately and run Maturin from
the archive root, where the normalized `pyproject.toml` selects binary bindings:

```sh
ARTIFACT_CLI_REBUILD="$(mktemp -d /private/tmp/kerykeion7-cli-sdist.XXXXXX)"
tar -xzf "$ARTIFACT_CLI_SDIST" -C "$ARTIFACT_CLI_REBUILD"
(cd "$ARTIFACT_CLI_REBUILD/kerykeion_cli-7.0.0b2" && \
  CARGO_TARGET_DIR="$ARTIFACT_CLI_REBUILD/cargo-target" maturin build \
  --bindings bin --release --strip --offline --out "$ARTIFACT_CLI_REBUILD/wheels")
```

Check the archive's actual directory name first. Its workspace omits PyO3;
retain the original lock and admit only removal of now-unreachable package
rows. Surviving dependency identities and Git pins must remain unchanged.
Use separate external targets for extracted workspaces: a shared target with
other builds produced an `E0460` crate-version collision in the retained failed
attempt, while the ordinary isolated rebuild passed without source changes.
`CLI-README.md` preserves the CLI long description separately from Core's
`README.md`. The sdist excludes only the duplicate CLI-project `LICENSE` at
the archive root; the identical Cargo license remains there. Wheel licenses,
bundled fonts, notices and manual remain required in both packaging checks.

## Install the Python library

Use a fresh environment outside the checkout:

```sh
ARTIFACT_LIBRARY_PREFIX="$(mktemp -d /private/tmp/kerykeion7-python.XXXXXX)"
python3.14 -m venv "$ARTIFACT_LIBRARY_PREFIX"
"$ARTIFACT_LIBRARY_PREFIX/bin/python" -m pip install "$ARTIFACT_LIBRARY_WHEEL"
(cd /private/tmp && env -u KERYKEION_BACKEND \
  "$ARTIFACT_LIBRARY_PREFIX/bin/python" -I -c \
  'import kerykeion; from kerykeion.ephemeris_backend import backend; print(kerykeion.__file__, backend.BACKEND_NAME)')
```

The Python library has its declared runtime dependencies and public Pydantic
models. Use a prepared wheelhouse with `--no-index --find-links DIRECTORY` if
installation must remain offline. Installing the library alone adds no shell
command. Repeat installed-runtime validation with the identified 3.12, 3.13 and
3.14 environments; an import is only a smoke check.

### Check the installed Python API

Use the [contributor guide](contributing.md) to check a fresh wheel against the pinned Python reference. Record the engine, tier and data configuration for each comparison.

## Install the native CLI separately

The CLI wheel contains a platform-specific Rust executable, manual and complete
retained legal payload. It has no Python package or Python distribution
dependencies. Python 3.12 or later runs the installer only.

```sh
ARTIFACT_CLI_PREFIX="$(mktemp -d /private/tmp/kerykeion7-cli.XXXXXX)"
python3.14 -m venv "$ARTIFACT_CLI_PREFIX"
"$ARTIFACT_CLI_PREFIX/bin/python" -m pip install --no-deps "$ARTIFACT_CLI_WHEEL"
"$ARTIFACT_CLI_PREFIX/bin/kerykeion" --version
"$ARTIFACT_CLI_PREFIX/bin/kerykeion" --help
```

Use `kerykeion`; there is no `python -m kerykeion_cli` launcher. The wheel's
manual is `man/man1/kerykeion.1` under the distribution's installation root.
Locate it without importing Kerykeion:

```sh
ARTIFACT_MAN_ROOT="$("$ARTIFACT_CLI_PREFIX/bin/python" -I -c \
  "from importlib.metadata import distribution; print(distribution('kerykeion-cli').locate_file('man'))")"
man -M "$ARTIFACT_MAN_ROOT" kerykeion
```

A Cargo installation is an alternative independent prefix and installs the
executable only:

```sh
cargo install --locked --offline --path crates/cli --root /private/tmp/kerykeion7-rust-cli
/private/tmp/kerykeion7-rust-cli/bin/kerykeion --version
man -M cli/man kerykeion
```

## Backend, location and external data

Put global options before the command:

```sh
kerykeion status --check
LIBEPHEMERIS_DATA_DIR=/path/to/libephemeris LIBEPHEMERIS_PRECISION=extended \
  kerykeion --backend libephemeris status --check
# Explicit single-image selection, distinct from grouped SDK discovery:
kerykeion --backend libephemeris --leb-file /path/to/base_core.leb2 status
```

Missing resources never select another engine. The SDK
resolves configured local files/tier; use the same admitted data and configuration
when comparing an installed artifact against its reference.

For LibEphemeris, `LIBEPHEMERIS_DATA_DIR` is the root containing `leb/`.
`LIBEPHEMERIS_PRECISION` selects an installed tier; it does not download one.
Leave `KERYKEION_LEB_MODE` **unset** for the default offline route: supported
planetary positions try LEB, local JPL and then DE441-H1. Other calculations
retain their LEB requirements. Explicit `auto` selects the SDK's full Auto
routing and can require a local main SPK even within Base coverage. Set `leb`
to require LEB for planets too. Explicit `skyfield` and `horizons`
modes have separate native resource/network requirements. Native discovery
captures configuration without opening coefficient files. The operation needing
them obtains the actual SDK Session and reports missing resources then.

The SDK's `LIBEPHEMERIS_LEB` setting retains native companion-group resolution.
Consumer `KERYKEION_LEB_FILE`, CLI `--leb-file` and Python `ephe.select_leb(path)`
are explicit single-image requests instead. Use the appropriate contract; do
not force one image when the requested calculation requires multiple groups.
See [the migration data guide](migration.md#real-offline-libephemeris-library-paths).

The CLI supports online GeoNames lookup through Core's upstream-ureq/rustls
client and native TTL cache. Configure `KERYKEION_GEONAMES_USERNAME` for an
account of your own. To avoid a location request, supply coordinates and timezone
and use `--offline`:

```sh
"$ARTIFACT_CLI_PREFIX/bin/kerykeion" natal --date 1990-06-15 --time 12:30 \
  --lat 51.5074 --lng 0 --tz Etc/GMT --offline -f text
```

That command still exercises the selected astronomical backend. It does not
require Python or a GeoNames account, and is separate from the no-calculation
package/help checks below.

## Verify the artifacts

Run the static source and license checks first; they do not build or import the
application. The metadata checks invoke Cargo with `--offline --locked`.

```sh
python3.14 tools/checks/cli_package_contents.py
python3.14 tools/checks/cli_documentation.py --docs-only
python3.14 tools/checks/dependency_licenses.py
python3.14 tools/checks/packaged_assets.py
python3.14 tools/checks/attribution.py
```

The historical tool name `scripts/check_python_cli.py` now checks the native
package, generated manual, supplied binary's complete help tree and optional
wheel. It never imports a Python CLI package, builds, installs or calculates
astronomy:

```sh
python3.14 scripts/check_python_cli.py \
  --binary "$ARTIFACT_CLI_PREFIX/bin/kerykeion" --wheel "$ARTIFACT_CLI_WHEEL"
```

Wheel admission checks platform/executable metadata, absence of Python entry
points/dependencies, every original license/notice byte, manual content and
complete RECORD hashes. A synthetic archive unit test is not an actual wheel
admission. Check the installed legal files against that same wheel too:

```sh
"$ARTIFACT_CLI_PREFIX/bin/python" -I - "$ARTIFACT_CLI_WHEEL" <<'PY'
from importlib.metadata import distribution
from pathlib import Path
import sys
import zipfile

dist = distribution("kerykeion-cli")
with zipfile.ZipFile(sys.argv[1]) as wheel:
    metadata = [name for name in wheel.namelist() if name.endswith(".dist-info/METADATA")]
    if len(metadata) != 1:
        raise SystemExit("expected one wheel distribution")
    prefix = metadata[0].removesuffix("METADATA") + "licenses/"
    names = [name for name in wheel.namelist() if name.startswith(prefix) and not name.endswith("/")]
    if not names:
        raise SystemExit("wheel legal payload missing")
    for name in names:
        installed = Path(dist.locate_file(name))
        if not installed.is_file() or installed.read_bytes() != wheel.read(name):
            raise SystemExit("installed legal bytes differ: " + name)
print(f"Installed license/notice files matched: {len(names)}")
PY
```

Use `python tools/checks/cli_documentation.py --binary "$ARTIFACT_CLI_PREFIX/bin/kerykeion"`
for the offline command recipes. This check isolates profile storage and selects
bundled Base data. It verifies successful exports using the 1990 London example
and a range refusal (exit 6, diagnostics on stderr) for 10 December 1815. To
calculate an earlier chart, first select data that covers the requested date.
Full differential, numerical and source-distribution checks must identify their actual source and
artifacts. No old installed result proves a changed build.

Uninstall through the package installer for each environment. A Cargo prefix is
independent of both wheels. Removing an installation does not remove external
ephemeris data or user profiles.
