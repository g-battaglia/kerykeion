# Making and verifying a change

Use the primary checkout. Start with the [documentation contract](documentation-contract.md),
[installation instructions](install.md) and [migration guide](migration.md).
The 7.x compatibility target is the documented workflow, not a reconstruction
of Python internals. Keep the 6.1.1 export read-only.

## Check the distributed skills

For user-facing changes, review the [Python skill](../skills/kerykeion/SKILL.md),
[CLI skill](../skills/kerykeion-cli/SKILL.md) and their linked references. Use a
fresh environment with the candidate wheel and `pytest` installed. From the
repository root, run:

```sh
python -m pytest --noconftest -q tests/core/test_agent_skill_contract.py
```

This isolated check covers frontmatter, release pins, licenses, reference links,
public exports and the bundled Python scripts. It does not execute CLI examples;
check those separately using the matching executable and a temporary profile store.

## Choose a check

Start in the repository root with a Python 3.12+ virtual environment, `uv`,
Rust 1.98.1 and the locked dependencies already cached. On Windows replace
`.venv/bin/python` with `.venv\Scripts\python.exe`.

```sh
.venv/bin/python tools/dev.py doctor
.venv/bin/python tools/dev.py check
.venv/bin/python tools/dev.py test --scope python --file test_public_svg_output.py
```

`doctor` checks the toolchain and environment. If the build tools are missing,
run `.venv/bin/python tools/dev.py setup` inside the virtual environment.
An offline cache miss requires preparing the missing package in the cache;
installing it in an unrelated environment does not populate that cache.
`check` verifies the CLI package sources without building wheels. When editing
`cli/README.md`, keep `cli/CLI-README.md` byte-identical: the CLI distribution
uses the latter to distinguish its description from the workspace README.

The Python test command rebuilds the extension. It installs both release
wheels in a new directory, checks installed binary hashes
and runs a single test file. Keep its `Artifacts:` path and `build.json`.
Use `--dry-run` to see the subprocesses without executing them.

For an exact aspect-geometry check, run:

```sh
.venv/bin/python tools/dev.py test --scope python --file test_aspect_geometry_pair2.py
```

This command and the `owned` stage of `verify --level full` build the
`aspect_geometry_lib` example from the unpublished LibEphemeris adapter.
For a direct `tools/run_python_tests.py --scope owned` run, first build the
LibEphemeris example used by the installed wheel.

```sh
.venv/bin/python tools/run_resource_limited.py --rss-limit-mib 12288 -- \
  cargo build --offline --locked -j 2 -p kerykeion-backend-libephemeris --example aspect_geometry_lib
```

The test looks under `target/debug/examples/`. For a custom Cargo target,
set `KERYKEION_GEOMETRY_PROBE` to the matching executable.
`Cargo.lock` selects the SDK. Do not save the probe's numeric output.

To test the Rust bindings themselves, point `--leb-data-dir` at the **parent**
of `leb/`, not at a single image. The memory tests need `base_core.leb2`,
`base_asteroids.leb2`, `base_exotics.leb2` and `base_apogee.leb2` there.

```sh
.venv/bin/python tools/dev.py test --scope pyo3 --leb-data-dir "/path/to/local data"
```

This scope checks that the four files exist and are nonempty before building.
It does not certify their contents. It builds and smoke-tests the release
wheels, then runs `cargo test -p kerykeion-python --lib`. Cargo embeds Python,
so activating a virtual environment alone does not put the installed models
on its import path. The command supplies the verified wheel's `site-packages`
and the explicit core image to that subprocess. If an import fails, inspect
the first error before diagnosing subsequent poisoned test locks.

For broader coverage, use `test --scope core`, `test --scope cli` or
`verify --level standard`. Budget at least 20 GiB of free space before a build.
Run one heavy command at a time. `tools/dev.py` limits compilation to two jobs
and runs heavy commands under the 12 GiB process-tree watchdog. Unset
`KERYKEION_TEST_CLI_BINARY` before running Cargo integration tests through
`tools/dev.py`; a relocated binary is a different verification target.
`verify --level full --help` describes the additional oracle, data and
baseline inputs. Only confirm an idle host when it is actually idle. Full
verification checks the exported source and the actual Python SDK imported
by its isolated interpreter. Both Python test scopes receive the explicit
`leb/base_core.leb2` file and the same verified LibEphemeris SDK digest, whether
an individual test asks for the selected backend or LibEphemeris by name.
For cumulative setup tests, both scopes also receive the image's parent
`leb/` directory via `KERYKEION_TEST_LEB_DIRECTORY`. The local SPK tests
look for `de440.bsp` and `spk/2060_2305447_2634166.bsp` beside `leb/` under
`--leb-data-dir`. They use `~/.libephemeris` only when no cumulative directory
is selected. The Skyfield trace test receives the explicit DE440 path via
`KERYKEION_TEST_TRACE_SPK_FILE`; it still fails if the kernel is missing.
A single `--leb-file` does not select a kernel directory. Base
images alone do not supply Medium or Extended groups or optional SPK kernels.
The two default-discovery suites (`test_public_leb_setup.py` and
`test_oracle_leb_parity.py`) clear the matrix tier, data root and adapter
config before importing the wheel. They still use the selected image and
sealed network policy. Their default cumulative setup requires Medium.
`oracle-inputs.json` records the backend and the SDK and image SHA-256 digests.
Tests that verify provenance read this file via `KERYKEION_TEST_SDK_ADMISSION`.
The SDK digest identifies the reference interpreter’s binary, not the installed
candidate extension.

To reproduce one installed test that needs an external image, pass
`--leb-file /path/to/leb/base_core.leb2` to `tools/run_python_tests.py`,
including with `--child`. The runner resolves the file before importing the
fixture, so availability checks see the selected path. The option overrides
`KERYKEION_LEB_FILE`; a missing file, directory or empty file is an argument
error. The backend still validates the contents. Grouped tests also require
the companion images alongside the selected file. When running a fixture
as a standalone script, set `KERYKEION_LEB_FILE` before launch: some skip
decorators run before the script parses its own arguments.

For declaration checks that read a pinned Git blob, `tools/run_python_tests.py`
uses `KERYKEION_SOURCE_REPOSITORY` (default: the sibling `../kerykeion`).
Point it at a read-only repository containing the requested commit, not a
source export. `verify --level full --repository /path/to/kerykeion` supplies
that setting to the installed scopes. It does not change the revision in a
historical test. To reproduce a historical numeric-utility check directly,
set `KERYKEION_SOURCE_ROOT` and `KERYKEION_SOURCE_PYTHON` to the matching
6.0.3 export and its isolated interpreter. Never mix the two oracle versions.

If the default 6.1.1 export includes a retired engine, keep it for historical
evidence. Create a separate export with
`python tools/oracle/setup.py --version 6.1.1 --out target/oracle/lib-only`
and add `--oracle-dir target/oracle/lib-only` to full verification. The selected
directory supplies the constraints, source and interpreter together. The runner
checks that the constraints and installed packages comply with the
LibEphemeris-only policy before building the candidate.

Set `KERYKEION_SOURCE_REPOSITORY` to a checkout containing the pinned Python release.

The installed GeoNames fixture uses the controller's pinned export and interpreter.
Its standalone default remains 6.0.3. The fixture and the chart image test start
HTTP servers on `127.0.0.1` with ephemeral ports. Allow local loopback traffic
for these checks; they require no external network or GeoNames account.

The wheel check also runs historical renderer tests in `tests/python`. Those
comparisons use the separate 6.0.3 export when available, not the 6.1.1
workflow oracle. Their child processes must use `oracle_inputs.candidate_root()`
to import the same candidate as the parent. Do not put the checkout's `python/`
first: it can contain a different `_native` build. A failed historical check
still fails the command; inspect the original traceback and the captured
snapshot separately.

`bench` compares release workloads as described in the
[snapshot guide](../tools/snapshot/README.md#historical-performance-workloads).
It requires an idle host and the parent of the `leb/` directory. A single
stable timing does not demonstrate a speedup.

## Review a Rust change

Check ownership, fallible operations and documentation together. A typed
configuration error should name the rejected value and units. Use `?` to
preserve the cause. Document what callers get, not just how a function is
implemented. Include private helpers, trait implementations and tests when
reviewing changed code. For a `Result` explain the failure cases under
`# Errors`; document actual panic conditions under `# Panics`.

The standard check treats compiler and ordinary Clippy warnings as errors.
A stricter documentation audit can also flag existing code. Run it on each
changed package separately so a failure in Core does not hide binding findings.
For example, after checking disk space:

```sh
.venv/bin/python tools/run_resource_limited.py --rss-limit-mib 12288 -- \
  cargo clippy --locked --offline -j 2 -p kerykeion-core --all-targets --no-deps -- \
  -D warnings -D missing_docs -D clippy::missing_docs_in_private_items \
  -D clippy::doc_markdown -D clippy::missing_errors_doc -D clippy::missing_panics_doc
```

Compare the diagnostics with the original source. Don't suppress a lint to
make the comparison pass. A clean rustdoc build checks links and markup; it
does not demonstrate that every contract is documented. Count executable,
`no_run` and `compile_fail` examples separately.

## Follow one request

| Responsibility | Where to change it |
| --- | --- |
| Python signature, defaults and public errors | `python/kerykeion/` factories and `schemas/` |
| Keyword admission, callbacks and public model construction | `crates/python/src/` (PyO3) |
| Calculation rules, numerical operations and typed errors | Domain modules in `src/` |
| Native SDK data and coverage | `src/backend/`; see the [backend contract](backend-contract.md) |
| Command parsing, formats and output streams | `crates/cli/src/commands/`, `chart_output.rs` and `output/` |

For example, the Python `RelationshipScoreFactory` selects the profile in
`crates/python/src/analysis/relationship.rs`. The CLI `relationship-score`
command selects it in `crates/cli/src/commands/analysis/calculation.rs`.
Both V2 paths reach `score_positions` in
`src/analysis/relationship/v2/calculator.rs`. Change an award there, not in
both callers. Validate active points and frames before scoring. The Python
boundary owns defensive Pydantic copies; one-shot Rust consumers can move
their subjects. V1 and V2 use different rules: compare like with like.

For a new subject option, check the public signature and delegate, the typed
PyO3 request and admitted keys, and the Core request. `None`, an omitted
keyword, zero and `False` are not interchangeable. `test_subject_request_keys.py`
checks the complete birth, ISO and current-time requests. For an output field,
check the Core model, Python schema, CLI projection and any XML/report view
that exposes it. Test the original bytes, not just parsed JSON: sorting keys
can hide a presentation regression.

Run `python tools/checks/model_field_order.py --source ../kerykeion` against
an existing read-only Git repository with both pinned commits. It checks the
historical 6.0.3 declaration order and the additional flattened Discepolo V2
fields against 6.1.1, including contacts and metadata. It does not execute
serializers. The quick checks exercise mutations of the V2 layout without
requiring the reference checkout.

## Reproduce a difference

1. Record the source revision, local changes, wheel hashes, engine, data,
   timezone and input. For a Python comparison use `--constraints` with the
   prepared 6.1.1 export. Do not mix results from a stale `_native` with new
   Rust sources.
2. Reproduce the smallest failing input. Keep the first failure and the
   original snapshot directory. Follow the [snapshot guide](../tools/snapshot/README.md)
   to capture into a **new** directory and compare with the baseline.
3. Fix the owning layer, rerun the focused test and broaden the check.
   Distinguish changed application behavior from a changed backend version,
   path, unsupported date or intentional major-version change. Do not silently
   normalize output, relax a tolerance or substitute a different engine.
4. Check [documentation requirements](documentation-contract.md) and the
   [release guide](release-7.0.0.md). A local test result is not release
   authorization or independent scientific acceptance.
