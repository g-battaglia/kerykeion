# Local 7.0.0 dependency and attribution review

Check package versions, declared license expressions and source identities
against the locked inventory. Use the [release guide](../../docs/release-7.0.0.md)
for the current SDK and packaging checks. Retain all original grants in the
distributions. Historical records below apply only to the specific dependency
sets they describe.

## Dependency review records

The original inventory included packages under permissive grants. MIT/Apache OR
expressions allow either grant; the r-efi MIT OR Apache OR LGPL expression is
admitted through its MIT/Apache alternatives, not silently treated as an
LGPL-only dependency. ring's Apache AND ISC expression retains both grants.
Unicode3 licenses cover ICU/Unicode data, CDLA-Permissive2 covers the two root
certificate packages; LLVM exceptions, BSD3, ISC, Zlib and 0BSD alternatives
are explicitly named in the policy rather than inferred from a substring.

Roles: chrono/chrono-tz provide civil time; serde/JSON model transport; PyO3 and
its build/FFI support provide the Python boundary. quick-xml/bigdecimal provide
XML and decimal rendering. Compression, hashing, ERFA/configuration support
come through the explicit native image adapter. ureq/rustls/ring provide the
injectable GeoNames HTTP adapter and producer's explicit setup capabilities.
Their presence does not authorize automatic runtime downloads or a Python
astronomy fallback. Existing reqwest/hyper/cached/scour prohibition remains.

Original source NOTICE/OFL bytes remain unchanged. The local notice distinguishes
historical source descriptions from actual runtime dependencies. The original grants and
svg_polish Apache grant/NOTICE ship with wheel and source archives.
The derivative Rust optimizer retains its original copyright attribution. No
astronomical files or reference outputs are added.

Focused before checks: REL05a6 failures/REL05c2 failures, obsolete52-package
inventory and8 direct-dependency view. The updated check keeps the original
11 direct-manifest assertions and exact150-package metadata/source coverage;
package versions and CLI description follow the approved7.0.0 delivery.

The original local artifact included available license/notice texts for all
150 declared external Rust packages, with file SHA256 identities in
`packaged-license-files.json`;148 provided standalone texts. Its r-efi README
grant declaration and AUTHORS remain, and r-efi is not compiled for this Mac
target. The historical LibEphemeris673e7e7 README-only attribution and absent
standalone grant remain recorded without rewriting their bytes.

Current consumed LibEphemeris cc8bc784 includes its original full COPYING,
THIRD_PARTY_NOTICES.md and current README License section. All three are
retained under revision-specific asset names with exact hashes; the current
package source and standalone-grant flag identify those actual inputs. The
previous a123e5af attribution and all three original files remain historical
under their actual revision and byte identities, alongside the unchanged
673e7e7 record. Neither those records nor earlier runtime proofs are relabelled
as the current dependency. The unchanged AGPL-3.0-only declaration is not a new
license or upstream release acceptance. Python runtime dependencies install
separately with their own notices.

The linked standard library is not a Cargo package. Its original full
COPYRIGHT-library.html from the exact1.98.1 toolchain is shipped separately
with a checked byte/SHA256 identity. The Rust prefix receives the same notices
beside the standalone executable. This does not add a compiler runtime dependency.

## SVG optimizer compatibility import

The Python distribution retains the source requirement `svg-polish>=1.0.0`
for the original imported callable identity and caller replacement protocol
used by chart rendering. The focused compatibility environment uses1.0.0
with defusedxml0.7.1; their original attribution remains unchanged. This is a
Python boundary dependency only. Default optimization is owned by the existing
Rust optimizer, and the standalone library/CLI has no Python dependency. The
rendering bridge must distinguish the original declaration token from a supplied
replacement without executing the original Python application implementation.

## Retained Python compatibility dependencies

The native core and standalone command service do not depend on Python. The
Python distribution still consumes these specific compatibility surfaces:

- `numpy`: current `asarray`, `can_cast`, `dtype` and casting-error objects in
  the observer-height and UTC-inverse bridges. The neutral native owners select
  admission and operation order; these array/cast primitives preserve accepted
  objects and error protocols.
- `pyerfa`: `gd2gc` is retained as ufunc metadata inside the canonical NumPy
  casting error. The observer-height bridge does not invoke it for geometry.
- `simple-ascii-tables`: the canonical `AsciiTable` class, descriptors and
  mutable defaults support the public report protocol and caller replacements.
  `report_table_admission` selects the existing native `table::initialize` and
  `table::render_current` owners for the admitted default declaration.
- `svg-polish`: current `OptimizeOptions`, warning types, imported callable
  identity and resource callbacks remain public compatibility inputs. Default
  optimization uses the native resource-aware SVG engine; caller replacements
  remain extensions.
- `requests` and `requests-cache`: canonical request/response/session/cache
  classes, errors, serialization schemas and current callback protocols remain
  consumed by the GeoNames boundary. Admitted default transport/cache policy
  has native owners; removing the packages would change those public objects.

These uses justify retaining the current dependency declarations. They do not
allow arbitrary third-party application bodies or establish complete SDK,
mutable-default, error, IO, formatting or installed-runtime parity. Unknown
profiles and the existing route-map proof obligations remain open. The three
NumPy/ERFA import factories contain only fixed imports and returned primitive
objects, with no calendar, geometry or other Kerykeion executor.

## Host TZif reader dependency amendment

The W2 native host reader adds only tz-rs0.7.3, consumed from the locked
crates.io source with the declared MIT OR Apache-2.0 grant. Both original
LICENSE-MIT and LICENSE-Apache texts are shipped under assets/licenses/rust/
tz-rs-0.7.3 and verified byte-for-byte against the identified registry source.
The exact dependency and license-file snapshots add this single reviewed row;
all pre-existing source/license identities and copy-left boundary rules remain.
No embedded timezone database or numerical backend/pin is added or changed.

## Standalone Unicode name replacement

The CLI alone pins unicode_names2 3.1.0 for Unicode 17 character names. Its
original MIT/Apache alternatives and Unicode-DFS-2016 data grant are retained
in assets/licenses/rust. The generated perfect-hash support and build-only
randomness dependencies have unchanged permissive grants; exact versions,
sources and original license bytes extend the existing dependency inventories.
Existing packages and numerical backend revisions are unchanged. Native Unicode
version behavior remains explicit; Python bindings keep interpreter behavior.

## Host console character maps

The existing platform primitive crate now reads admitted stateless code pages
through system iconv, independently of Python. On native macOS the standalone
binary links /usr/lib/libiconv.2.dylib; the service is supplied by the host, not
copied into this source distribution. It adds no Cargo package, vendored table
archive or numerical dependency. Undefined bytes and converter failures remain
explicit; transliteration and UTF-8 substitution are not enabled. Console alias,
replacement and delivery rules remain in the Rust CLI. Other platform/service
requirements and unimplemented codec families are still open.

The same host service also converts independently admitted stateless JIS/GB
Unicode scalars. Console policy supplies the exact reviewed punctuation/ASCII
compatibility entries, keeps lossy host mappings unencodable, and shares the
existing replacement policy. This adds no package, copied codec table or Python
runtime. Independent standard-library controls cover all Unicode scalars; other
multibyte/stateful families and general codec startup remain separate work.

Native TLS capabilities add exact openssl0.10.81 and its locked safe-FFI support graph (openssl-sys0.9.117, openssl-macros0.1.1, foreign-types0.3.2, foreign-types-shared0.1.1 and build-only vcpkg0.2.15). Their declared Apache-2.0/MIT alternatives and complete original grant files are retained in the same snapshots. No vendored OpenSSL, new HTTP client or OS installation is introduced. The current macOS adapter links the already-installed host OpenSSL 3.6.4; its original Apache grant is copied separately. Host linkability does not establish portable wheel/bundling/runtime coverage, which remains required.


## Selected native TCP socket configuration

The existing HTTP adapter pins socket2 0.6.5 for safe creation, bind and timed
connect on the same native socket. Its registry archive SHA256 is
`c3d1e2c7f27f8d4cb10542a02c49005dbd6e93095799d6f3be745fae9f8fedd4`
and packaged revision is `239dd83a4ced08e514d2c38942aab99791119f0d`.
The exact MIT/Apache original grants are included in the existing inventory.
Its target-only windows-sys 0.61.2 dependency has registry archive SHA256
`ae137229bcbd6cdf0f7b80a31df61766145077ddf49416a728b02cb3921ff3fc`
and its original alternative grants are retained too; this is no Windows runtime
verification claim. The adapter adds a direct edge to the already locked
libc 0.2.189 solely for checked arbitrary setsockopt payloads in one isolated
ABI capsule. It does not add another connect/poll algorithm or HTTP engine.
Existing packages, source and LEB pins and scientific inputs are unchanged.


## Native SQLite cache primitives

The HTTP adapter pins rusqlite 0.38.0 without its optional statement cache and
uses bundled SQLite through libsqlite3-sys 0.36.0 (SQLite 3.51.1). Its SQL/value,
connection/cursor and native error primitives do not select cache schema,
serialization, expiry or keys. No host SQLite installation is required.
The locked wasm-only support packages are source/license coverage, not an
additional-platform verification claim. rsqlite-vfs 0.1.1 omits LICENSE from
its registry archive: its original containing-workspace MIT grant is retained
from commit 1bb309784f25c401ddf95131dcde4c4cdad7aee7, byte-identical to the
sqlite-wasm-rs 0.5.5 upstream grant.

RustCrypto blake2 0.10.6 supplies variable-output BLAKE2b; an eight-byte digest
is a configured BLAKE2 operation, not a truncation of BLAKE2b-512. Its support
graph retains original MIT/Apache grants. Existing SHA256 and chrono pins are
reused directly with their existing feature selections. The existing workspace
platform-time owner supplies native home-directory lookup without another host
resolver. All pre-existing
package versions, source/checksum identities and dependency edges are preserved;
lock references gain version disambiguation only where the new graph requires it.
The integration lock was composed from immutable registry archives/manifests;
Cargo must validate it with --locked during the integrated build. The isolated
primitive unit lock remains separately identified and is not relabeled as this
full workspace dependency profile.


## Canonical TOML 1.0 configuration parsing

The standalone canonical configuration reader uses toml 0.9.8 with default
features disabled and only `std` and `parse` enabled. The parser dependency is
constrained to toml_parser 1.0.4 so a later TOML 1.1 grammar is not selected by
its otherwise compatible version range. The reviewed minimum graph also adds
serde_spanned 1.0.3, toml_datetime 0.7.3 and winnow 0.7.13. These five entries
extend the preceding exact inventory of 198 packages to 203; the older 173
summary count had not reflected the intervening reviewed additions.

The public DeTable/DeValue parse interface retains typed TOML values and raw
integer/float representations without a Serde value conversion or an unrelated
fixed-width integer admission. No TOML serialization, writer, display, ordered
map, debug or new Serde feature is requested. Configuration field selection,
validation and warning policy remain with the application owner rather than
this parser dependency. Cargo's integrated locked checks must retain this
reviewed version and feature graph.

The four TOML-family packages declare MIT OR Apache-2.0; winnow declares MIT.
All nine original upstream grant files are copied without modification under
assets/licenses/rust and recorded by exact SHA256 in packaged-license-files.json.
Each exact crates.io archive was checked against its official registry checksum
before its manifest, public API and license files were inspected. Existing
package entries, source Git revisions, backend/data defaults and grants remain
unchanged. This dependency review is not runtime parity, legal certification
or a claim that the complete vendor configuration surface has been verified.


## Optional TOML lockfile closure

The integrated lock also records equivalent 1.0.2, hashbrown 0.17.1,
indexmap 2.14.2 and toml_writer 1.1.3+spec-1.1.0 through the TOML package's
optional dependency closure. These four additional exact registry identities
extend the preceding 203-package inventory to 207, including the five
reviewed parser packages above. All four declare MIT/Apache-2.0 alternatives;
eight unchanged original grant files accompany their exact inventory entries.
Their archives were checked against official registry metadata and the
integrated Cargo.lock checksums.

A lockfile entry is not evidence that its feature is activated or that its code
is used by this configuration reader. The requested TOML features remain only
`std` and `parse`, with the parser pinned to 1.0.4. The optional writer's
`spec-1.1.0` version suffix does not replace that TOML 1.0 parser. Existing
serde_core lock edges and these optional map/writer packages are retained in
the complete policy inventory rather than dropped to describe a smaller
activated graph. Feature activation still belongs to the integrated build
checks. The existing hashbrown 0.16.1 entry is preserved alongside 0.17.1;
lockfile version disambiguation does not upgrade that existing dependency.
No pre-existing package metadata, license bytes or source Git pin is changed.
