# Typed backend contract

Kerykeion Core owns calculations, application rules, searches, rendering and
I/O policy. Backend traits use Rust values without Python or vendor types.
LibEphemeris is the default and recommended engine for Rust, Python and the
CLI. Missing data never triggers a switch. Official builds contain only
LibEphemeris.

## Authority and versions

The application reference is Kerykeion 6.1.1 at
`6ed3438f9ac9bb5b3bef1d3e1386923b3caef292`. Numerical comparisons use the same
selected engine and configuration on both sides. The default adapter pins
`libephemeris-core` 2.1.0 at packaged revision
`ba77497023a5aed7a7da2d84e1bb47c142df0de8`. The default build enables `bundled-data`,
`nbody` and `analytical`. With no mode override, supported planetary positions
try LEB, local JPL and then DE441-H1. Other calculations, including fixed-star
and planetocentric places, keep the sealed LEB path. Explicitly setting
`KERYKEION_LEB_MODE=auto` requests the SDK's full Auto routing, which can require
a local main SPK even within Base coverage. Neither route consults the Horizons
cache. Rust imports use `libephemeris_core`. The native `Runtime`
captures configuration and retains resources. The primary `Session` dispatches
`calc` and `calc_ut` synchronously. The adapter carries the selected SDK's
result and typed diagnostics across the Core boundary.

Complete subject calculations issue their ecliptic and tropical-equatorial
SPEED reads through the selected adapter. Reusable provider and file handles
are scoped by configuration as described below.

A host logger can call the same backend while handling an optional-file
warning. During session acquisition the adapter uses
`libephemeris_core::config::with_deferred_warnings` to delay delivery until
its preparation lock has been released, including on an error path. This
keeps session creation synchronized with path changes without invoking host
code under that lock. A later independent request can still report the same
warning. This Rust callback contract does not permit nesting Python
`ephemeris_session` contexts.

Actual returned sources, flags and consumed resources are separate from software
identity. A version string alone does not prove numerical transport. See the
[release guide](release-7.0.0.md#backend-compositions-and-numerical-preservation)
for the product requirements.

## Implementing a backend adapter

Start with the operation you need. The [Rust service traits](../src/backend/mod.rs)
let a caller supply a backend without passing vendor types into the application.
For example, a position reader implements `PositionService`; an event search
uses the services required by that technique. For complete subject construction,
implement the services listed on `EphemerisBackend`. The blanket implementation
then lets you pass the adapter to `AstrologicalSubjectFactory::new(&adapter)`.

Keep the same adapter for the calculation. Report its actual data identity,
units, supported operations and errors. If the provider has no coverage or
trace channel, report that absence rather than inventing a range or trace.
Do not delegate a failed request to another provider.

## Manual integration

Keep the implementation and its tests in your own project. Depend on Core
and the relevant frontend library at the same revision. Use a path dependency
on `crates/cli` or `crates/python` from your local checkout. Neither frontend
library is published separately as a Rust crate. No Kerykeion manifest
should depend on your adapter.

Return `EngineId::External("example")` for your own provider, with the same
identity on every service. The label is stable and case-sensitive.
Construct `kerykeion_core::backend::adapter::Adapter::Positions(Box::new(provider))`
for a position reader or `Adapter::Subjects(Box::new(provider))` for a full
backend. Pass this handle to your own entry point.

- In Rust, call `adapter.position("example", 2451545.0, "Sun")` or
  `adapter.natal("example", "2000-01-01T12:00:00Z", 41.9, 12.5)`.
- In a custom binary, pass the handle and arguments excluding argv[0] to
  `kerykeion_cli::adapter::run(&adapter, &args)`. Forward the returned stdout,
  stderr and exit code. Invoke it as `custom --backend example position 2451545 Sun`
  or `custom --backend example natal 2000-01-01T12:00:00Z 41.9 12.5`.
- In a downstream PyO3 module initializer, call
  `_native::adapter::register(module, adapter)`. Use the same PyO3 version
  as the checkout and its extension-module build settings. On the creating
  thread call `custom.adapter.position(backend="example", julian_day=2451545., point="Sun")`
  or `custom.adapter.natal(backend="example", utc="2000-01-01T12:00:00Z", latitude=41.9, longitude=12.5)`.
  These methods return dictionaries. The custom CLI emits JSON.

Positions are tropical and apparent geocentric at JD UT. Distances use AU,
angles use degrees and speeds are per day. Natal calculations use UTC,
latitude north and longitude east in degrees, offline and with Core defaults.
The position handle refuses natal requests. A missing engine, an unsupported
point or a failed operation never retries with LibEphemeris. These entry
points cover positions and offline subjects only. They do not replace
`kerykeion.ephe`, public Python factories or the standard CLI command tree.

A Swiss adapter would require a separate manual build outside Kerykeion.
The author of a custom build must review the specific
engine, bindings, data, notices and distribution terms, including network
use, before deployment. Building separately does not settle licensing.
Kerykeion retains its existing AGPL-3.0-only license.

## Boundary and extension points

Each public Python call flows through explicit arguments, typed Rust values,
a typed Core call, typed results and public Python objects. Python retains
canonical Pydantic models, declarations and named native delegates. Core and CLI
need no Python interpreter or Pydantic.

Public mutable settings and declared configuration are captured once at entry.
The exact public `zoneinfo.TZPATH` read is restricted to timezone-resolving
calls. Discover the installed `tzdata` directory, or its absence, once per
process; Rust reads host timezone rules.
Successful TZif parses may share immutable ownership. Search order is evaluated
for every resolution; selected-file and database-version identities govern
reuse. Missing files, replacement, permission changes and path changes do not
reuse a stale parse, and failed resolutions are never cached.

The shared `ephe` provider is captured once per public call. Unchanged built-in
operations use the selected native SDK with zero Python calculation calls.
Replacements use the
one typed adapter. Documented callbacks, dominant strategies and renderer
protocols retain typed adapters and original error propagation. The callback adapters accept the declared arguments and retain actual failures.

`AstroCartographyFactory.compute` opens no session for an empty selection.
Otherwise it reads `sidtime` in hours, then calls `calc_ut` once per active
planet in selection order. It takes the coordinate sequence from each result
inside the session, but reads right ascension and declination in degrees only
after cleanup. A later provider refusal therefore takes precedence over an
invalid earlier coordinate. Rust callers using `compute_prepared` instead
stream each position directly into the same `AcgPrepared::project` geometry;
a projection error stops the stream before the next read.

For a LibEphemeris subject with the native trace lifecycle, the captured
`ephe.get_trace_results` replacement is called once for the planetary group
while its native scope is active. A contributing fixed star has its own read.
Its body-to-source map feeds the same provenance and logger projection as the
original native read. The captured `ephe.get_body_coverage` replacement receives
each served `LEB` body identifier and the unchanged UT Julian day in trace-map
order. A returned record supplies the advisory window, precision class and
review flag. A returned `None` leaves the window absent. Debug rows retain
canonical point order. An unavailable trace read leaves the map absent.
Other callback exceptions retain their original object, cause and notes, and
the enclosing trace scope is restored on return or failure.

## Units, results and failures

Each operation documents its time scale, calendar, frame, centre and units.
Positions retain complete native components and real returned flags. Default
ecliptic angles are degrees, distances AU and rates per day. Searches distinguish
UT from TT. Observer coordinates use east-positive longitude, north-positive
latitude and metres of height. Astronomical year zero denotes 1 BCE.

Absence, optional results, warnings and mandatory failures are distinct.
Preserve Kerykeion exception/warning classes and messages. Unsupported requests
fail explicitly; no substitute engine or fabricated zero replaces a failure.
Native provider/source fallback retains the actual SDK provenance, returned
flags and diagnostics. It never means switching Kerykeion's selected engine.

## Engine names and current selection

A successful official Python import reports `BACKEND_NAME == "libephemeris"`.
The facade reports `ephe.selected_backend == "leb"`. The calculation mode
returned by `get_calc_mode()` is independent of this identifier. Legacy
selectors are recognized for explicit refusal before replacing the owner.

## State and data

LibEphemeris Runtime setters update native configuration without opening a
calculation Session. Default discovery is lazy; the first operation requiring
data obtains the actual native Session. An explicit file constructor retains
its file/size/storage admission. Acquired immutable images may outlive the
configuration that selected them, so an in-flight request keeps its own snapshot.
No astronomical result is cached by the adapter.

### Offline IERS input for cumulative LEB owners

`LibEphemerisBackend::with_cumulative_leb_and_iers` accepts the cumulative
image selection and validation policy, an IERS directory and a trusted
`backend::libephemeris::IersManifest`. The three table entries (`finals`,
`leap_seconds`, `delta_t`) each specify `sha256` of the uncompressed bytes
and a positive `rows` count after SDK parsing. Supply `finals2000A.data`,
IERS-format `leap_seconds.dat` and `deltat.data` as regular files, each at
most 16 MiB. No download or implicit cache search supplies missing rows.

The adapter authenticates and parses the same bytes and rejects missing,
unreadable, mismatched or incomplete inputs. It compares leap seconds with
the SDK's IERS-only parser because the general loader can supply built-in
rows. The admitted context shares its time tables across requests. Closing
drops the preparation; reopening checks the files against the same manifest.
To change the reviewed release, construct a new owner. Age policy belongs
to the caller. File identity is not evidence of coverage at every epoch:
LibEphemeris still selects the applicable Delta-T model outside table ranges.
Existing constructors retain their original selection behavior.

For immutable releases, `LibEphemerisBackend::with_indexed_cumulative_leb_and_iers`
takes a `BTreeMap<PathBuf, String>` of SHA-256 digests instead of an optional
validation policy. It requires the exact path of every selected image and
streams each digest through the same file descriptor used for positional
reads. No complete image buffer or mapping is retained. Each file has its
own 3 MiB decoded cache ceiling, 8 MiB metadata budget and 64 MiB working
budget. The SDK limits compressed reads to 4 MiB and decoded frames and
windows to 8 MiB. These limits are not reservations or a process RAM cap.

Keep the backing storage available and every selected inode unchanged until
all derived contexts have been dropped. Never truncate or overwrite live
files. Atomic replacement with a different inode leaves existing readers on
the old generation. Reopen checks both manifests again. Admission reads the
entire image for authentication, but later block reads can still fail, for
example after a volume disconnect. There is no retry with another reader.
Use the owned constructor for mutable or removable inputs that cannot meet
this lifetime requirement.

### Reader selection and Windows timezone lookup

SDK discovery defaults to `indexed` on Unix and `owned` on Windows. Set
`LIBEPHEMERIS_LEB_READER=owned` for mutable sources or `indexed` for positional
reads of immutable files. Neither reader requires POSIX `mmap`. The bundled Base
image uses static bytes. On Unix, files selected with `KERYKEION_LEB_FILE`, the CLI
`--leb-file` option or an explicit directory normally use block reads too.
For explicit selections, four cases keep the whole-file copy: Windows,
`LIBEPHEMERIS_LEB_READER=owned`, a strict manifest, and a file that cannot be
opened by blocks or whose rows, frames or directories exceed the reader's limits.
The platform and the environment are consulted when the backend is created, and
`reopen` keeps that selection policy. It does not keep the reader itself: the last
case is checked again on each opened file, so a replacement may be read by blocks
where its predecessor was copied, or the opposite. A file read by blocks must not be rewritten in
place; replace it with a new file, or select `owned`. Its size and modification
time are part of the check: after a `touch`, or a copy tool that resets the time of
the same file, the next block read fails with `immutable file changed`. To read the
file again, call `close()` and then `reopen()`: `reopen` alone does nothing while the
backend is open. Select `owned` for files whose metadata change.
Discovery with an injected `LebDiscoveryEnv` does not read this variable from the
process: pass its value to `with_discovered_setup_in_with_reader` or
`with_discovered_cumulative_setup_in_with_reader`. The separately opt-in immutable mapping API delegates to
the SDK and does not fall back to owned storage after a mapping failure.
Neither storage choice changes the selected engine or the available coverage.

The standalone CLI reads IANA TZif files. On Windows, set `PYTHONTZPATH` to an
absolute TZif directory, such as the `tzdata/zoneinfo` directory from an
installed `tzdata` package, to use IANA names such as `Europe/Rome`. The CLI
reads the files directly and does not require a Python interpreter at runtime.
The Windows wheel tests supply a pinned copy of this data separately from the
wheels.

### Reuse and invalidation

An unchanged Runtime-backed or explicit-image LEB owner may reuse its acquired base
configuration and image handles. A path, filename or effective provider-mode edit
retires this preparation. The native mode setter still runs for every request,
including validation and explicit-mode provenance; selecting the same effective
mode preserves the admitted provider. Reset clears observer, sidereal and angle
state through the SDK, while retaining immutable resources and dispatch. Close
releases preparation and refuses calculations until reopen. A shared path edit
serializes with acquisition so an older acquisition cannot restore stale
preparation afterwards. Raw and request-specific observer/sidereal settings still
apply to a fresh context clone before each calculation. Other provider modes keep
native acquisition on each call. The last diagnostic snapshot is separate.
Explicit cumulative owners also retain immutable coverage dispatch; each body/date
lookup, closed-image admission and native file priority/review policy still runs.
An explicit LEB selection keeps its coverage review policy when native
configuration uses the same admitted images, including across close and reopen.
No calculated position or body/date outcome is retained.

The backend-neutral `HouseService::begin_preparation_scope` optionally owns pure
provider/date preparation across a synchronous house/observer sequence. Its guard
has no backend borrow, allowing documented callbacks to mutate the same session.
Relocation uses it across houses and the Sun's altitude; all original numerical
calls and configuration/error ordering remain. The LibEphemeris guard is independent
of source tracing, so explicit caller traces keep accumulating in their original
scope. Default custom backends return no guard and retain their existing behavior.

The public LibEphemeris `set_ephe_path` and `HeliacalFactory(ephe_path=...)`
select the native JPL/SPK search directory. They preserve the selected LEB
images, provider and registered SPKs; they do not select a different LEB file.
The CLI applies this constructor option to its existing invocation owner.
Setting a directory scans local SPKs; the main kernel opens only when needed.
`ephe.close()` releases the loaded kernels. `ephe.reopen()` scans the retained
explicit directory again and restores the filename selected by `set_jpl_file`.
A path set while closed replaces the previous directory. Registrations from
other directories are not carried across close. The operation needing data
reports missing coverage. Resource identity describes acquired native owners,
never a future search path.

The Python import mode (`KERYKEION_LEB_MODE`, default `auto`) is distinct from
the current native `set_calc_mode` value. Public ephemeris-session cleanup resets
the captured provider and re-applies that import mode, including on errors.
Original built-in operations use typed native calls; replaced public setters
retain their captured callback and error precedence. Close/reopen preserves
the selected native configuration and its documented resource lifecycle.
For an import-created sealed LEB owner with an implicit path, a built-in
factory may keep the SDK directory after a successful call when it matches
the effective discovery directory. The public path remains logically
implicit. An explicit temporary override restores the prior native directory
even when the call fails. User callbacks still see the original scope and
restore sequence.

When a caller replaces the path setter, a nonempty directory is applied before
observer and sidereal callbacks. A blank LibEphemeris directory leaves the
provider's external selection alone. Replacement providers need not implement the Python SDK's directory
readback (`get_library_path`). A LibEphemeris provider must still implement
`set_calc_mode`: its absence surfaces after reset, not during path selection.

The LibEphemeris dependency enables `bundled-data` and `nbody`; the former supplies
its base coefficient image. Wider installed LEB groups, SPK and ASSIST datasets
remain external, with their own coverage. Configure existing local groups as
described in [the data guide](migration.md#real-offline-libephemeris-library-paths).
Required external inputs are admitted by filename and exact byte size; a hash
difference alone is not rejection. A path request is not an observation of use.
Positive DE440 qualification must show the actual selected source and file use
under that SDK's contract. Preserve licenses, fonts, notices and data provenance.
Never save numerical reference vectors,
reconstructible residuals or calculated SVG goldens.

## Qualification

Binding guards, public differentials, direct SDK checks, installed ABI3 tests
and performance measurements cover different contracts. Check the
[release guide](release-7.0.0.md) for scope and historical evidence. A new build
requires its own evidence; build success alone does not establish parity or
scientific certification.
