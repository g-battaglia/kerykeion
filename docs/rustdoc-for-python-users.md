# Reading the Rust API from Python

Rustdoc plays the role of Python docstrings and generated API reference pages.
The primary references are the [Rust Style Guide](https://doc.rust-lang.org/stable/style-guide/)
and [Rust API Guidelines](https://rust-lang.github.io/api-guidelines/documentation.html).
The project's [documentation contract](documentation-contract.md) adds astronomy,
transport and compatibility requirements.

## What the signature tells you—and what the prose must add

| Rust notation | How to read it |
| --- | --- |
| `&T` / `&mut T` | A borrowed value, not an implicit deep copy. The latter permits mutation for the borrow's duration. |
| `Option<T>` | A value or `None`; the documentation must explain what absence means here. |
| `Result<T, E>` | A successful value or a typed error. `?` propagates an error. Python bindings map [Core error kinds](../src/foundation/error.rs) to documented exceptions. |
| `Vec<T>` / `[T; N]` | A variable-length collection or a fixed-length array; component order and units still need documentation. |
| `f64` | A floating-point representation, not a unit, coordinate frame or accuracy guarantee. |
| `'call`, `'a` | Relationships between borrows, not runtime timeout or cache settings. |

Rust does not encode Python-style keyword defaults in ordinary function
signatures. Defaults may belong to an options type's `Default` implementation,
a constructor or a selected configuration. The API docs must name that owner
rather than inventing another default.

## A useful function page

Start with a sentence describing the user-visible operation. Add sections when
they carry information that a caller needs:

- **Arguments:** use the exact parameter names in backticks. Explain accepted
  domains, optional/default behavior, units, time scale, calendar, frame, center
  and sign convention where relevant.
- **Returns:** explain the value, component order, units and the distinction
  between absent, empty and explicitly supplied defaults. Do not merely repeat
  `Result<T, E>` or the type name.
- **Errors:** document actual failure conditions and categories, including data
  requirements and unsupported combinations. Do not claim every SDK operation
  has identical errors across engines.
- **Panics:** state meaningful invariant/precondition violations when the API
  can panic. Do not conceal a recoverable error with `unwrap` in an example.
- **Safety:** required for unsafe caller obligations; safe wrappers should
  explain relevant internal invariants without suggesting extra caller duties.
- **Examples:** demonstrate why the API is useful, using real public paths and
  `?` for fallible work. Link to a shared example instead of repeating it on
  every related method.

`///` documents the following item; `//!` documents its module or crate.
Descriptions should be readable in source as well as in generated Rustdoc.
An `# Arguments` or `# Returns` heading is useful when its content adds meaning;
empty headings and repeated signature descriptions are not completeness.

## Astronomy and ownership details matter

“Julian day” alone is incomplete when UT, TT or another scale changes the call.
“Position in degrees” is incomplete for a result containing distance, angular
rates, a reference frame or an observer-dependent center. Document each relevant
component using the selected operation's real contract; do not infer units from
another backend's similarly named method.

Describe whether a constructor captures configuration, opens data immediately
or acquires it lazily. Distinguish `close`, `reset` and `reopen`, and say whether
callbacks run with native borrows released. Shared immutable resources do not
imply cached astronomical results.

Data-dependent examples may be compile-only only with a stated reason and a
separately identified execution check. A compiled example is not evidence that
the required local dataset was present, that an algorithm converged or that
scientific accuracy was certified.

## Compatibility boundary

This refactoring improves Rust/API documentation without changing calculations,
validation order, signatures or Python's canonical public model/delegate layer.
Existing Python docstrings that are part of its compatibility contract are not
silently rewritten. Prose/code disagreements are recorded and resolved explicitly,
not repaired by changing the algorithm to fit the prose.
