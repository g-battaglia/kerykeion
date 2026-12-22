# Reading subject creation and calculation

Start with the public factory, then follow preparation, calculation and assembly.
Python and the CLI use the same Rust Core calculation flow. LibEphemeris
provides positions and events by default. Core requests these capabilities
through [typed backend services](backend-contract.md#implementing-a-backend-adapter).

## From a request to a prepared instant

[`AstrologicalSubjectFactory`](../src/subjects/builder.rs) collects
birth, ISO-UTC or current-time inputs. Call `build` to prepare those inputs and calculate the subject. The
[Python factory bindings](../crates/python/src/subjects/factory.rs) convert
public arguments into the same Core request types.

[`creation.rs`](../src/subjects/subject/creation.rs) validates chart configuration
and resolves the location. Complete birth fields go directly to calculation
through the Python birth-data route.
Missing fields come from one clock sample in the subject's timezone. The
standalone convenience resolver samples the clock even for complete fields.
The ISO and current-time routes resolve their instants before starting
calculation. This order determines when lookups, callbacks and errors occur.

[`resolve.rs`](../src/subjects/subject/resolve.rs) produces a complete
request. Coordinates use degrees north/east, altitude uses meters and the
calculation instant is a Julian day in UT. Civil labels remain separate from the
instant. Years below 1 use the Julian calendar and longitude-based local mean time;
CE civil input uses its resolved timezone or explicit offset. A prepared request
does not certify that the selected engine has data for that date.

[`PreparedSubject`](../src/subjects/subject/prepared.rs) owns those inputs. Each
calculation borrows the configured backend and runs the same executor; it does
not retain calculated positions between calls or switch engines.

## The numerical sequence

Read `execute_configured` in
[`pipeline.rs`](../src/subjects/subject/pipeline.rs) as five stages:

1. Establish houses and day/night. Sect precedes positions because day/night
   selects the appropriate Arabic-Part formula.
2. Calculate planets, derived points and fixed stars. The declared point tables
   determine acquisition order; a hash map's iteration order never selects it.
3. Complete the exposed callbacks at their existing boundaries. An entered
   producer trace receives the point-stage result before later callbacks run.
4. Enrich those positions: provenance, dignities, nakshatras, selection, sidereal
   rotation, Gauquelin sectors, local-space geometry, motion, nutation and lunar
   phase, subject to their existing options and presentation ownership. The
   motion helper preserves model copying between classification and nutation.
5. Finish outstanding motion classification, apply the provenance presentation
   contract and assemble the owned subject once.

[`points.rs`](../src/subjects/subject/points.rs) owns point requests, optional-body
omissions and derived-point prerequisites.
[`enrichment.rs`](../src/subjects/subject/enrichment.rs) owns additional fields.
[`assembly.rs`](../src/subjects/subject/assembly.rs) constructs the final model.
Each concrete adapter calls its SDK's primary `Session` for supported operations
and performs only the required public input/result/error projection. See the
[backend contract](backend-contract.md) for common and SDK-specific operations.

## Python configuration, callbacks and failures

The [Python factory bindings](../crates/python/src/subjects/factory.rs) read
documented configuration once per call. They prepare the Core request, pass one
backend view to Core and map failures to Python exceptions. They construct
the public Pydantic model from the result. The ISO route checks the civil-time
round trip before model construction.

The documented `ephe` extension remains intentional: built-in methods execute
natively; explicitly replaced methods receive typed arguments and their results
are extracted at the boundary. No backend lock spans a caller callback.

Required failures stop creation. Optional omissions retain their established
warning rules. `CalculationOutcome` keeps ordered degradation effects even when
a later operation fails. Effects are recorded before observer notification;
trace completion may suppress a point-stage failure without replaying skipped
work. No missing resource silently selects the other engine.

The [subject pipeline tests](../src/subjects/subject/pipeline_contract.rs)
cover calculation ordering, callback failures, trace restoration, incomplete
stars and optional fields. Backend tests verify the call and result mapping
against the corresponding SDK.
