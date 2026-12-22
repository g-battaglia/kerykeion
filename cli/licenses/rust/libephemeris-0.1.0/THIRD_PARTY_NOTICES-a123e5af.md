# Third-Party Notices

This file inventories third-party software and data contained in this
crate, with their licenses. Everything not listed here is project-owned
code under the crate license (`Cargo.toml`).

## Code and data shipped inside the crate

| Component | Path | Upstream | License |
|---|---|---|---|
| TASS 1.7 periodic-term tables (generated, do not edit) | `src/tables/tass17_tables.rs` | Johannes Gajdosik's Stellarium implementation of the Vienne–Duriez TASS theory | MIT |
| Native long-term pole/precession evaluation and first-order frame bias | `src/time/erfa.rs` | ERFA v2.0.1, Vondrák 2011/2012 realization | BSD-3-Clause (ERFA terms below) |

Provenance: the tables are transcribed word-for-word from the pinned
release v3.2.1 (`37ffb05`, `libephemeris/moon_theories/tass17_data.py`)
by `tools/generators/gen_tass17_tables.py` (compatible wrapper:
`validation/gen_tass17_tables.py`; `--check` regenerates
byte-identical output). The release files identify this data as the
MIT-licensed Stellarium TASS implementation: auto-generated from
Stellarium `tass17.c` by Johannes Gajdosik, implementing the published
theory (Vienne & Duriez 1995, A&A 297, 588–605; TASS 1.7 is the later
IMCCE revision of that solution). The native evaluation kernel in
`src/bodies/planetary_moons.rs` reproduces the release operation order against
these tables; it carries the same SPDX header. This data is **not**
covered by the crate license; it remains under its permissive (MIT)
license, whose text follows.

Retained upstream copyright notice:

- Stellarium TASS 1.7 implementation: Copyright (c) 2005 Johannes
  Gajdosik.

### MIT license text (TASS 1.7 tables)

> Permission is hereby granted, free of charge, to any person obtaining a
> copy of this software and associated documentation files (the
> "Software"), to deal in the Software without restriction, including
> without limitation the rights to use, copy, modify, merge, publish,
> distribute, sublicense, and/or sell copies of the Software, and to
> permit persons to whom the Software is furnished to do so, subject to
> the following conditions:
>
> The above copyright notice and this permission notice shall be included
> in all copies or substantial portions of the Software.
>
> THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS
> OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF
> MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT.
> IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
> CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT,
> TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE
> SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.

## ERFA long-term precession

The native long-term pole and precession routines incorporate the operation
sequence of ERFA `ltpecl`, `ltpequ`, `ltp` and `ltpb` v2.0.1 (peeled commit
`9915ba38c9365f8b0738269b8c2ac1fdd5f8dee3`), whose source is at
<https://github.com/liberfa/erfa/tree/9915ba38c9365f8b0738269b8c2ac1fdd5f8dee3/src>.
The same published Vondrák coefficients already used by the independent
scalar-JD series are shared without modification. Rust-specific validation
and explicit fused operations are adaptations; ERFA is not linked at runtime.
This is a library derived from ERFA/SOFA, not SOFA itself or an endorsed
standards implementation. Existing project-owned code retains the crate license.

### Retained ERFA copyright, conditions and disclaimer

Copyright (C) 2013-2023, NumFOCUS Foundation. All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are met:

1. Redistributions of source code must retain the above copyright notice,
   this list of conditions and the following disclaimer.
2. Redistributions in binary form must reproduce the above copyright
   notice, this list of conditions and the following disclaimer in the
   documentation and/or other materials provided with the distribution.
3. Neither the name of the Standards Of Fundamental Astronomy Board, the
   International Astronomical Union nor the names of its contributors may
   be used to endorse or promote products derived from this software
   without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE
ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE
LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR
CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF
SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS
INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN
CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE)
ARISING IN ANY WAY OUT OF THE USE OF THIS SOFTWARE, EVEN IF ADVISED OF THE
POSSIBILITY OF SUCH DAMAGE.

## Direct Python binding dependency texts

The local PyO3 wheel retains the dependency license texts in
`bindings/pyo3/licenses/`, alongside the texts above and the project license.
`inventory.json` records each package's version, original SPDX expression,
copied member and exact bytes/SHA-256. The current bundle contains59 external
packages and124 license/notice texts from the locked macOS ARM64 dependency
graph, including PyO30.29.3. Build-time and runtime dependency texts are both
retained. The dependency declarations keep their original license choices;
these copies do not change the project license.

Reconstruct from target-filtered offline Cargo metadata with
`tools/prepare_pyo3_notices.py --metadata /absolute/owned/metadata.json`.
`--check` verifies the retained bundle without reading Cargo or reference
caches. A different target or dependency graph requires its own notice bundle
and artifact validation. The local wheel's `.dist-info/licenses/` directory
contains these texts; the source archive preserves their original paths.

## Deliberately not vendored

- The native DAF/SPK reader (`src/providers/spk/`) is project-owned code written
  against the public NAIF DAF/SPK Required Reading; no third-party SPK
  code is copied into the crate.

## Optional REBOUND4.6 public header and runtime image

The opt-in `native-rebound` build uses the upstream REBOUND4.6.0 public C header
under GPL-3.0-or-later, with its exact GPLv3 text in
`native/rebound/LICENSE-REBOUND`. Copyright belongs to the REBOUND authors as
recorded in the unchanged header. The owned AGPL-3.0-only shim compiles against
that header and dynamically acquires an explicit caller-supplied native image.
No REBOUND implementation source, Python runtime or native shared library is
vendored in the Rust source package or Python wheel. The admitted current
macOS arm64 image is522608B SHA256
`67a92802d8eaddf478629deffa9a853e26f2aecf3fd44fa91cc8de5a89f0f0d1`;
headerSHA256 `4444a4b6d8f36f911d8b55bfa28790c8c005a3520c4752eed397f503b01b42c1`.
Dependency/source acquisition and unchanged installed RECORD identities are
recorded separately in the native dependency validation record. Enabling the
feature does not select a reference-environment path or supply ASSIST data.


## Optional ASSIST1.2.3 native API

`native/assist/assist_api.h` contains project-owned declarations transcribed
from the separately admitted installed ASSIST1.2.3 ctypes wrapper layouts. It
is not an upstream assist.h or an ASSIST force/ephemeris implementation. The
AGPL-3.0-only shim dynamically loads explicitly selected caller-owned native
ASSIST/REBOUND images. ASSIST is GPL-3.0-or-later; its exact installed GPLv3
license is retained in `native/assist/LICENSE-ASSIST`. No shared library,
ASSIST implementation code, planetary binary or asteroid SPK is shipped in
this source package/wheel. The separately recorded wrapper/API/license and
actual admitted library/data identities govern optional runtime configuration.
