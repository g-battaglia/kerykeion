# Model-specific scientific references

`libephemeris-4.0.0b1/` contains a separate native-v4 overlay. It does **not**
replace the legacy Python fixtures, SVGs or reports, and does not relax their
comparators. Unknown future engine versions fail rather than inheriting a
scientifically incompatible reference set.

- `positions.json`: angle/house and Arabic Parts records for all 41 existing
  subjects. Planetary and lunar reference data remain inherited from the legacy
  set and are still tested against their original budgets.
- `svg/`, `reports/`: 28 changed SVGs and the ancient-Rome report. The manifest
  explicitly shares the other 326 SVGs with their unchanged legacy files.
- `manifest.json`: hashes of all 398 legacy reference files, 12 input LEB2
  images, frozen-reference hashes, producer identity and independent checks.

The independent orientation control uses Skyfield 1.54 UT1 GAST and date-frame
poles, then closed-form horizon/meridian geometry. All 12 Placidus cusps also
use a separate LibEphemeris 3.2.2 `houses_armc` control with those independent
inputs. Central differences check rates against the existing report budget.
All 38 non-polar subjects are covered; the three polar subjects retain their
separate fallback/identity regression coverage. These are consumer-budget
checks, not absolute ephemeris accuracy certification or independent SVG
geometry certification.

With the complete extended input inventory and a preserved v3 environment:

```bash
LIBEPHEMERIS_PRECISION=extended LIBEPHEMERIS_NETWORK_POLICY=sealed \
  python scripts/generate_v4_model_baselines.py --check \
  --geometry-python /path/to/v3-environment/bin/python
```

The generator runs the real pytest recipes (including fixtures and setup),
requires their success and complete reachable SVG coverage, and never overwrites
an existing model set. `--check` recomputes in a temporary directory: reference
bytes and scientific/input qualification must agree exactly. Original producer
provenance stays frozen; a compatible consumer's source identity is printed
separately, not substituted into the original attestation. Legacy regeneration
commands refuse v4 output so they cannot overwrite v3 references accidentally.

The Galileo/Newton SVGs also require the **coefficient-routing configuration**
used by their producer. With the qualified inventory and automatic LEB selection,
the native engine serves those dates from medium/DE440 coefficients. Selecting
an extended date profile does not force every date onto DE441. An explicit
`LIBEPHEMERIS_LEB=.../extended_core.leb2` changes that selection and is not the
input configuration of those two images. Their tests now check the primary
reader and the relevant manifest hashes before rendering, without changing
backend state. Run the reference suite with `LIBEPHEMERIS_LEB` unset and the
qualified owner-provided inventory; explicit-file scientific checks are separate.

The 4.1.0 qualification binds the candidate wheel to the reviewed 4.0.0
source and bundled LEB2 tree. The check above reproduced the frozen native
LEB references with the indexed reader, automatic file selection and all
12 coefficient files. The qualification record includes the candidate
commit and wheel digest in `tests/data/model_qualifications/libephemeris-4.1.0.json`.

## LibEphemeris 4.2.0

The 4.2.0 clock includes the IERS complementary terms. The earlier reference
set stays frozen. The new archive holds the 41 numeric cases, one report and
32 versioned charts. The other 322 charts retain their verified legacy files.
Four charts cross a displayed whole-second boundary for the interpolated
perigee square to the MC and IC. The underlying change is about 0.000879″.

The [qualification record](../model_qualifications/libephemeris-4.2.0.json)
identifies the locally built Kerykeion and CLI 6.1.2 wheels and the 4.2.0
wheel.

The release check replayed the same references with the published macOS
arm64 wheel from [python-v4.2.0](https://github.com/g-battaglia/libephemeris/releases/tag/python-v4.2.0).
The release commit is `bec02dc0828f748be0846f0f979cddfef87b5a84`.
The five PyPI file hashes are pinned in `uv.lock`.

Run the same `--check` command above with `LIBEPHEMERIS_LEB_READER=indexed`
and the complete 12-file inventory. It verifies the archive, regenerates
every recipe in temporary storage and checks the reference bytes, geometry
and input inventory.

## LibEphemeris 5.1.0

The 6.1.3 candidate uses 5.1.0 as its regression target. The check-only
replay with all 12 coefficient files, the indexed reader and the independent
3.2.2 geometry interpreter reproduced the 4.2.0 archive byte for byte.
The generator ran 581 recipe tests and checked the scientific inputs and
geometry budgets against the original manifest. The model reader accepts
this exact version, not a 5.x range. No archived output or tolerance changed.
This verifies those recipes, not general equivalence of the two engines.
