# Documentation parity and quality

Document behavior alongside implementation changes. Use Rustdoc and public
Python docstrings for API contracts, and the migration guide for user-visible
changes.

## Content required where applicable

1. Purpose and user-visible behavior; scientifically precise language.
2. Inputs, defaults and validation rules; domain and unsupported combinations.
3. Every unit, time scale, calendar, reference frame, center and sign convention.
4. Output components, ordering, optional values, warnings and exact error cases.
5. Algorithm/method, formulas with defined symbols and numerical assumptions.
6. Iteration bracket/stopping rule, convergence/failure and boundary conventions.
7. Accuracy claims justified by evidence; known model/data limits stated clearly.
8. Short examples that exercise the public API and explain the result.
9. Authoritative scientific references and required attribution where present.

Match equivalent source levels: a full private helper docstring is not replaced
by one sentence from the parent factory. Preserve substantive explanation while
adapting Rust types/ownership/errors. Do not paste Python signatures, version-pin
notes, task IDs or migration history into function docs. If the reference prose
contradicts observed behavior, describe the verified behavior and record any
intentional divergence in the PR or migration guide.

## Family-specific expectations

- Models/settings: field meanings, missing vs null, aliases/coercion, defaults,
  serialization order where observable, and all allowed values.
- Numeric/time/search helpers: units, scales, wrap, endpoints, precision and
  failure conditions; avoid undocumented constants and unexplained tolerances.
- Factories: end-to-end usage, options, supported modes, backend/data needs,
  optional-point warnings, filtering and deterministic result ordering.
- SVG/report: visual choices, options, localization, escaping, output lifecycle,
  font/glyph attribution and compatibility of generated artifacts.
- CLI: runnable command examples, input/output schema, exit codes, environment,
  profile paths, explicit network/data requirements and offline usage.
- Backend adapters: what is supported, actual source reporting and configuration
  lifecycle; never claim 'drop-in' or 'same precision' before conformance evidence.

## Rustdoc reader profile and structure

Write concise API documentation that readers can follow from Python. Use the
Rust Style Guide and Rust API Guidelines for Rust conventions. See
[Reading the Rust API from Python](rustdoc-for-python-users.md).

Use `///` item docs and `//!` module/crate docs. Add `# Arguments` and `# Returns`
when they explain exact parameter names, units/domain/defaults, component order,
absence or ownership beyond the signature. Include applicable `# Errors`,
`# Panics` and `# Safety` contracts and useful public examples/links. Completeness
means accurate coverage, not an identical boilerplate template on every item.
Examples should favor `?`; data-dependent compile-only examples require a reason
and a separately identified execution check. Preserve meaningful science and
attribution while removing development-history noise. Canonical Python API
text is not silently changed under a Rust documentation cleanup.

## Checks and cadence

During implementation: compile the affected crate and check its public examples
once usable. When changing a public API, review its documentation and run:

```sh
RUSTDOCFLAGS="-D warnings" .venv/bin/python tools/run_resource_limited.py --rss-limit-mib 12288 -- \
  cargo doc -p kerykeion-core --no-deps --document-private-items --locked --offline -j 2
.venv/bin/python tools/run_resource_limited.py --rss-limit-mib 12288 -- \
  cargo test -p kerykeion-core --doc --locked --offline -j 2
```

Substitute the adapter/CLI package when relevant. At integration use `--workspace`
for the documentation build and library doctests. Core denies `missing_docs`
through Cargo lints. Review the examples and any relevant private code comments
as well.
Data-dependent examples may be `no_run` with a stated reason and a separately
executed integration example once the dataset is available. Offline pure examples
must execute. Shell CLI examples need a scoped smoke script when the CLI exists.

## Required guide set by release

- README: truthful status, installation, first offline chart and backend choice.
- Architecture/backend guide: dependency direction and extension contract.
- Numerical/data guide: units, time, supported coverage, fallback/error behavior.
- Python-to-Rust migration guide: factory/type/error/CLI adaptations and examples.
- Reference docs: all implemented public surfaces and meaningful private science.
- Rendering/report guide, local validation commands and dependency/asset notices.

Source references and examples must work in the shipped package context; a local
checkout hiding missing templates, notices or assets does not satisfy this gate.
