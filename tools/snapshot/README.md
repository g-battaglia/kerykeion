# Behavior snapshots

Build the Python extension and CLI with the locked release profile. Capture the
baseline from the unchanged product and keep both the baseline and its repeat
under ignored `target/` paths. Capture only LibEphemeris builds.

```sh
.venv/bin/python tools/snapshot/run.py --out target/snapshots/baseline-leb \
  --cli target/release/kerykeion --coverage
.venv/bin/python tools/snapshot/run.py --out target/snapshots/baseline-leb-repeat \
  --cli target/release/kerykeion
.venv/bin/python tools/snapshot/compare.py target/snapshots/baseline-leb \
  target/snapshots/baseline-leb-repeat
.venv/bin/python tools/snapshot/coverage_report.py target/snapshots/baseline-leb
```

The default uses bundled Base LibEphemeris. `--leb-file` opts into a specific
external image. For exact release
parity, compare runs with the same backend, ephemeris and timezone data,
platform, Python version, and Pydantic version. Use a separate baseline for
each interpreter: for example, CPython 3.14 can expose different docstring
whitespace and datetime validation messages than 3.12 for identical package
bytes. Do not normalize these differences out of same-runtime comparisons.
`--python` selects a different installed interpreter, including an oracle
interpreter. Use `--select 'subject/*'` for a subset of cases and repeat
`--exclude GLOB` to omit named groups from a capture. Without `--cli`, the
runner omits binary invocations.

At the fixed modern birth date, every named sidereal mode must produce a
subject on bundled Base, including the modes that need catalog anchors. The
BCE case still expects a coverage error there. Older baselines that recorded
anchor failures will differ; keep those artifacts for review rather than
allowing either outcome. SVG save cases use `.` inside a private directory so
that the success message, including the actual path, is comparable byte for byte.

The `utility/*` and `model-context/*` supplements cover direct public helpers,
model access, and XML converters that Core-backed factories can bypass.
`utility/chart-*` exercises the Python chart helpers directly, capturing
scalar formatting and wheel geometry alongside individual SVG layers.
`cli/additional/*` covers method execution through `call` and plain `status`
in both text and JSON, plus text output for `call --list`, `status --check`,
and `subject verify`. To compare against the archived 777-case baseline,
capture its original scope with `--exclude 'utility/*' --exclude 'model-context/*'
--exclude 'cli/additional/*'`. Compare each supplement separately by passing
its glob to `--select` and using the corresponding same-backend baseline. For
a fresh baseline, capture all cases together. Keep the original artifacts
unchanged when extending coverage.

Each completed run has an `index.json` with the recorded exception classes and
artifact digests, `messages.json` with exception wording, and `timings.json`
with informational wall-clock timings. `metadata.json` records the interpreter,
backend configuration, and hashes of the release extension and CLI; it is not
part of the behavior comparison. The comparator checks indexed artifact
bytes and reports the first structural JSON difference or first differing line.
Use `--allow 'case/output'` for a specific reviewed delta, or
`--messages-informational` to make exception wording non-gating without relaxing
exception class checks. CLI stderr and warning records are separate artifacts.

The worker sets its own UTC locale, home, and backend settings. Subject calls
use fixed dates, coordinates, and time zones; no cases perform location lookup.
On hosts without a TZif tree (such as Windows), pass `--tzpath` to use an
explicit directory for both Python and the CLI via `PYTHONTZPATH`. Windows
wheel CI uses the `tzdata` package pinned by the 6.0.3 oracle as a test fixture;
this is not bundled into either wheel.
Native CLI cases use explicit historical moments and local profiles. Only the
wall-clock value in envelope and profile timestamps, machine-specific paths in
selected status and profile outputs, and process-local addresses in known API
defaults are normalized. The clock-dependent `now` command is covered by its
help and the CLI's separate injected-clock tests, not by a live chart snapshot.

The API surface includes importable, non-private Python modules and their lazy
exports, public package-owned callables and methods, constant values, generated
Pydantic schemas, and attributes of representative factory and drawer objects.
Importing executable `__main__` modules is excluded; third-party and private
callable implementations are not part of this inventory. Coverage reports count
calls to shared implementations under each of their public aliases. They list
uncovered and opaque methods separately, and identify the named live-clock,
GeoNames, and data-download exclusions with reasons. Other unreached names
remain reported as gaps. A recorded signature is not proof that any behavioral
case called that method.

## Historical performance workloads

`bench.py` compares release revisions using the historical recipes, not the
7.x scoring default. Synastry uses explicit V1 on 7.x, including the prepared
chart for SVG measurement. Compare only receipts with the same manifest and
`workloads.py` hashes. Older receipts without a workload hash require a fresh
baseline; do not edit their metadata.

Each measurement requires at least three warmup calls and two seconds of
warmup, followed by at least 30 calibrated batches (100 ms target) and two
seconds of measurement. A p10–p90 spread above 10% of the median triggers
one retry. Capture retains both attempts and returns nonzero if any case
remains unstable. Compare rejects unstable or incomplete measurements and
flags any slowdown above 5%. One comparison is a screening result: investigate
with at least three alternating pairs, matching output checks and separate
memory measurements before drawing a conclusion.

The `perf_core` example verifies the cumulative LEB files against the pinned
SDK manifest before measurement. Unrecognized or altered images fail setup.
This does not change the default validation policy for Rust applications.
The benchmark needs the selected data tier on disk, unlike bundled Base
behavior snapshots. A successful smoke call is not a timing result.
