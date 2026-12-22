# Native resources and local time in the CLI

The standalone CLI uses Core with LibEphemeris. Resource loading preserves
the selected calculation mode and reports failures without changing engines.

## macOS optional framework loading

The macOS executable acquires the system Accelerate framework when an operation
first calls one of its three existing CBLAS entry points:

| Entry point | System operation and argument units |
| --- | --- |
| `cblas_ddot` | Double-precision dot product; length counts elements, and each vector increment is measured in elements. The system function returns the scalar result. |
| `cblas_dgemv` | Double-precision matrix/vector operation; dimensions and leading dimensions count elements, layout and transpose use the system C enums, and vector increments count elements. The system function writes the caller's output buffer. |
| `cblas_dgemm` | Double-precision matrix/matrix operation; dimensions and leading dimensions count elements, and layout/transposes use the system C enums. The system function writes the caller's output buffer. |

The private forwarding layer preserves the legacy LP64 C ABI from Apple's public
`cblas.h`: C `int` dimensions and increments, C enum operands, `double` scalars,
and the original buffer pointers. It performs no matrix arithmetic, argument
conversion, buffer copying, input validation or numerical fallback. Every call
forwards the same arguments in the same order to the corresponding system
implementation, including the original output buffer and return bits.

First use opens this exact resource:

```text
/System/Library/Frameworks/Accelerate.framework/Versions/A/Accelerate
```

The loader uses `RTLD_NOW | RTLD_LOCAL | RTLD_FIRST` and resolves the three exact
symbol names through that handle. It refuses an address belonging to one of its
own forwarding functions. `dladdr` must identify a provider under the system
Accelerate framework; this includes its nested vecLib/libBLAS implementation.
There is no global-scope lookup, alternate library search or user-configurable
resource path.

Initialization publishes one immutable table of native function addresses. The
framework handle remains open for the process lifetime so those addresses stay
valid. Concurrent callers share that table; no calculation results are cached.
Same-thread reentry during acquisition is refused rather than waiting on itself.

This behavior belongs to the standalone binary. Its safe link anchor retains the
forwarding definitions through LTO, and its macOS link step removes unused
dynamic-library dependencies. The public CLI library and Core interfaces retain
their existing linkage and backend behavior. Other platforms do not install the
macOS forwarding functions or receive this binary link flag.

For example, this offline metadata command needs no ephemeris data, network
access or optional BLAS resource:

```sh
kerykeion info houses -f json
```

## Resource errors and limits

An open failure, missing symbol, unidentified or unexpected provider, self
resolution, or reentrant acquisition writes a message beginning with
`kerykeion: unsupported native resource:` and aborts the process. This is a fatal
native-resource failure: it does not become an ordinary CLI validation exit code,
unwind through the C ABI, return a fabricated scalar or switch engines.

The forwarding functions retain the caller's system CBLAS safety obligations for
dimensions, layouts, strides and buffer validity. System parameter handling and
numerical behavior remain with Accelerate. Deferred acquisition does not qualify
the optional SDK's calculations, supported dates, precision or readiness.

## Current instant and implicit host local time

Calls with a selected timezone retain the existing configured TZif resolution
and clock service. An explicit or injected instant stays in its existing branch
and sampling position. The optional BLAS resource has no role in clock or
timezone selection.

The separate current-subject branch without a captured timezone reads a fresh
system instant at its existing call site. On macOS and Linux, it then projects
that instant through the host C `localtime_r` service. That service retains the
host's implicit local-zone behavior, including process-local `TZ` forms such as
POSIX rules and absolute timezone-file paths. The call does not modify `TZ`,
change a timezone setting or perform a named-zone lookup.

The native primitive takes integral Unix seconds and returns local civil seconds
encoded relative to 1970-01-01. This encoding is a Gregorian wall coordinate,
not an assertion that the local civil tuple is UTC. The caller retains the
original nanosecond fraction. Subsequent subject field selection and validation
remain unchanged; a missing required timezone is still refused downstream.
The fresh host-wall read is not replaced with an earlier selected or injected
subject instant.

The host observer checks the native timestamp representation and civil year
range 1 through 9999. Its original native failure, unsupported-platform error or
range error propagates through the existing checked datetime error boundary.
A failure does not trigger another clock, timezone database or backend.

On targets other than macOS and Linux, current local-wall conversion retains
the existing Chrono `Local` implementation and default features. This is a
target-specific implementation choice, not a retry after a native failure.
On macOS and Linux, Chrono's UTC clock support remains enabled without requiring
its separate local-zone discovery stack.

An explicit timezone remains independent of implicit host-zone selection. For
example, with LibEphemeris data configured as described in the
[installation guide](install.md), this command uses the selected UTC zone:

```sh
kerykeion now --offline --lat 0 --lng 0 --tz UTC --points Sun -f json
```

## Implementation and provenance

The private acquisition and C ABI capsule lives in
[`crates/cli-accelerate-loader`](../crates/cli-accelerate-loader/src/lib.rs).
[`crates/cli/build.rs`](../crates/cli/build.rs) scopes the linker option to the
standalone executable. The native ABI capsule owns the unsafe calls that
acquire Accelerate and forward its matrix operation.

The declarations follow the installed macOS SDK's public
`Accelerate.framework/Frameworks/vecLib.framework/Headers/cblas.h`, and the
resource APIs and flags follow its public `usr/include/dlfcn.h`. The SDK headers
are development references; the runtime resource is the operating system's
framework. The forwarding layer does not copy a vendor numerical implementation.

The host-wall projection reuses
[the local-time host adapter](../src/platform/ffi/local_time.rs).
[Subject preparation](../src/subjects/subject/creation.rs) controls when a
request reads the clock.
