# Kerykeion Core 1.0.0 and Kerykeion 7.0.0 release preparation

Core follows its own SemVer line. Python and the CLI share a version because
`kerykeion[cli]` pins the corresponding executable. Check `core_version` and
`pypi_version` separately in `artifacts.json`. For this release the proposed
tags are `rust-core-v1.0.0` and `v7.0.0` on the same verified commit.
Retain artifact identities, results and original failures for each run.
Check source-archive rebuilds and installed Python and CLI packages separately
for each supported platform.

## Products and publication order

| Artifact | Destination | Required order |
| --- | --- | --- |
| `kerykeion-core` 1.0.0 `.crate` | crates.io | After the frozen candidate passes the public-registry dry run and publication is authorized |
| `kerykeion_cli` 7.0.0 wheel and source archive | PyPI | Before exposing the coordinated Python extra |
| `kerykeion` 7.0.0 wheel and source archive | PyPI | After CLI 7.0.0 is available for `kerykeion[cli]` |

Core includes the LibEphemeris adapter, checked host
primitives, rendering resources, licenses and tests. Build without default Cargo
features to provide an engine yourself. The checked Rust host interface keeps
native calls scoped to the implementation. Its PSF grants are shipped alongside
the main license. The unpublished adapter harness keeps the SDK contract tests and
benchmarks runnable from the workspace.

Python retains canonical Pydantic models and minimal native delegates. Its
extension is ABI3 for Python 3.12+. The CLI wheel contains a native executable,
manual and notices, with no Python runtime/library dependency.

## Backend compositions and numerical preservation

The distributed products use LibEphemeris exclusively. Run `python tools/checks/engine_policy.py`
before compiling and pass the archive paths to the same checker afterwards.
It checks the locked graph with all features, wheel SBOMs and archive contents.
Retain legal notices and verify the origin of bundled data separately.

Cargo locks `libephemeris-core` 2.1.0 and `libephemeris-core-data` 1.0.0.
Use existing owner LEB resources in read-only mode and record their path,
size and digest when repeating the census.

V2 remains the default relationship score, with explicit V1. Physical geometry
is binary64; floor-before-wrap belongs only to V2's scoring channel. Metadata
does not configure new calculations, and stored V1 scores are not rescored.

## Preparation and verification

Build from an identified immutable source copy with Rust 1.98.1, Maturin 1.15+
below 2, a C compiler and at least 20 GiB free. Run one heavy command at a time.
Keep build products outside the checkout. When changing source roots, invalidate
all workspace package artifacts in debug and release, or use a distinct target;
retain immutable dependency caches only.

Qualify Core with `cargo package` and `cargo publish --dry-run` against
crates.io. Build a clean external consumer from the extracted Core archive and
exercise the default and engine-independent Core configurations. Record the source,
archive hashes and registry dependency checksums.

The coordinated preparation command, from the frozen source, is:

```sh
python3.14 tools/release/prepare.py --out /absolute/new/external/artifacts \
  --maturin /absolute/path/to/maturin --jobs 2 --offline
```

Preparation checks the locked dependency graph, source attribution, embedded
assets and CLI source package metadata. It builds one Cargo package, two
wheels and two source archives, checks both wheels and retains logs and
SHA-256 values. Any additional wheel composition fails preparation.
Use `--pypi-only` for a Python and CLI preparation run. The source archive
check accounts for every regular member against the frozen
tree and verifies the generated package description and license inventory.
It also checks runtime requirements, optional extras, classifiers and project
URLs against the selected frontend manifest.

From the root and `cli/` respectively, prepare Python/CLI wheels and source
archives with Maturin. Release verification covers LibEphemeris,
full workspace tests, strict Clippy/Rustdoc/doctests, static/runtime binding
guards, installed Python 3.12/3.13/3.14, exact selected-engine transport and V2
oracles, source rebuild payloads/licenses, SBOM/RECORD/metadata and no-Python CLI
execution. Artifact hash equality is explicit; old receipts never qualify a
different binary by assumption.

The current local binary platform is macOS arm64. Do not label these wheels as
Linux, Windows or x86_64 builds, or claim unexecuted platform checks. Source
archives provide rebuild inputs; successful execution on other platforms needs
its own evidence. A scientific acceptance or performance score is separate.

## Future publication, not executed here

Local qualification includes the Core Cargo dry run and strict Twine checks.
Run Rust checks with all workspace features and check rustdoc
with warnings as errors. Build one Python wheel and one CLI wheel,
then run the owned and pinned-reference Python suites using the new native
artifact. Compare release snapshots with matching engine and data. Keep
original negative results and report any allowed difference by case. Record
performance using the same build profile and workload inputs on an idle host.

Build and test platform wheels without publishing artifacts or exposing release secrets.
After separate owner authorization, publish Core and the
default PyPI artifacts identified in the upload manifest. Publish CLI before
Python so the extra resolves. Verify registry checksums, docs.rs and clean
installations against the reviewed hashes.

Do not run `maturin publish`, `twine upload`, `cargo publish` without `--dry-run`,
or release/tag creation as part of preparation.
