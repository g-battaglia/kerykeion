# Native ephemeris, coverage and provenance in v7

Kerykeion 7 beta 2 ships **LibEphemeris Core 2.1.0** in its Python extension
and standalone CLI. `BACKEND_NAME` is `"libephemeris"`. The Python SDK is a
separate product, not the calculation engine imported by the wheel. Do not
install the old Swiss extra or configure `.se1` files. Compatibility flag names
such as `FLG_SWIEPH` do not identify the provider that returned a position.

## Choose the calculation mode before import

| `KERYKEION_LEB_MODE` | What it requests |
|---|---|
| Unset | Default offline route: supported planetary positions try LEB, local JPL and then DE441-H1. Other operations, including fixed-star and planetocentric positions, keep their LEB requirements. |
| `leb` | Require LEB for planets too. Use this when an analytical fallback is not acceptable. |
| `auto` explicitly | Full SDK Auto routing. This can require a local main SPK even within Base coverage. It is not equivalent to leaving the variable unset. |
| `skyfield`, `horizons` | Explicit SDK provider modes with their own data and network requirements. The historical mode names do not install Python dependencies. |

`online=False` (CLI `--offline`) controls **location lookup**. Supply coordinates
and an IANA timezone. For a strict offline calculation, set
`LIBEPHEMERIS_NETWORK_POLICY=sealed` and `KERYKEION_LEB_MODE=leb` before starting
the process. Avoid changing these variables mid-session. An import or a successful
Sun position does not check every resource needed by a search.

## Select data, not a second engine

- The wheel includes Base data. For wider coverage, select an installed tier
  with `LIBEPHEMERIS_PRECISION=medium` or `extended`. `LIBEPHEMERIS_DATA_DIR`
  names the parent of `leb/`, **not** the `leb/` directory. A tier name is not
  a download request. If a download is requested, the separate `libephemeris`
  Python SDK provides `download_leb_for_tier("medium")` and
  `download_leb_for_tier("extended")`. Provision data before the offline run.
- `LIBEPHEMERIS_LEB` uses SDK companion-group resolution. In contrast,
  `KERYKEION_LEB_FILE`, `ephe.select_leb(path)` or CLI
  `--backend libephemeris --leb-file PATH` select a **single image**. Do not
  force a core-only file when the requested objects need other groups.
- Do not depend on `.bsp` files in the working directory being discovered.
  Select local resources explicitly. On Unix, eligible external LEB files use
  indexed reads by default. Keep the selected file and its timestamps unchanged.
  For mutable storage set `LIBEPHEMERIS_LEB_READER=owned` before startup.
  Changing reader does not extend coverage or raise admission limits.

## Inspect the actual result

```python
from kerykeion import AstrologicalSubjectFactory, BACKEND_NAME
from kerykeion.ephemeris_backend import ephe

subject = AstrologicalSubjectFactory.from_birth_data(
    name="Example Person", year=1990, month=7, day=15, hour=10, minute=30,
    lng=12.4964, lat=41.9028, tz_str="Europe/Rome", city="Rome", nation="IT",
    online=False,
)
print(BACKEND_NAME, ephe.__version__)  # native SDK version, not Python package version
print(ephe.get_body_coverage(ephe.SUN, 2451545.0))  # body and requested Julian day
sun = subject.sun
print(sun.source, sun.precision_class, sun.source_reviewed)
print(sun.ephemeris_coverage_start_jd, sun.ephemeris_coverage_end_jd)
for warning in subject.ephemeris_warnings:
    print(warning.code, warning.point_name, warning.requested_jd, warning.message)
```

Coverage is per body, operation and date. The Base solar image ends at JD
2506332.5. A calculation near that boundary may require the following sunrise
or another sample beyond it. Plan for the whole interval, not just its start.
A missing required Sun or Moon can raise `KerykeionException`; an unavailable
optional point can be omitted and recorded in `subject.ephemeris_warnings`.
Do not treat every error as a coverage failure or retry a corrupt file with
looser limits.

Each `EphemerisWarningModel` carries `code`, `point_name`, `body_id`,
`requested_jd`, `message` and advisory `coverage_start_jd` / `coverage_end_jd`.
Check for `date_outside_ephemeris_coverage`, `ephemeris_calculation_failed`
and `unsupported_by_backend`. Use `ChartDrawer(chart_data, show_ephemeris_notes=True)`
or `--show-ephemeris-notes` to display omissions and approximate positions.
This changes the rendering, not the calculation or the CLI exit policy.

## Provenance on `KerykeionPointModel`

- `source` describes the source actually used. It is an open set. Do not infer
  `precision_class` from the backend name or assume every LEB entry is equally
  precise. Read the fields together with `source_reviewed` and both coverage
  bounds. A missing review flag is not an affirmative review.
- Antipodes such as the Descendant inherit provenance from a primary and
  report `source="Derived"`. Arabic parts combine their primaries; their class
  can be `mixed`, and the common coverage is the intersection of input ranges.
- House geometry can lack body provenance. Inspect `polar_house_fallbacks`
  separately. Fixed stars may carry a source and precision class without
  coverage bounds or a review flag. Never assume every field is populated.

## The ephemeris_backend package facade

**Subpackage import:** `from kerykeion.ephemeris_backend import ephe, BACKEND_NAME, EPHE_DATA_PATH, EPHEMERIS_LOCK, ephemeris_session, reset_ephemeris_session, DEFAULT_SWEPH_DOWNLOAD_DIR, POLAR_HOUSES_ERROR_TYPES, houses_ex2_with_polar_fallback, houses_ex2_with_polar_fallback_ex, houses_ring_with_polar_fallback, HouseRing`

`ephe` exposes the native compatibility API, including `calc_ut` and `houses_ex2`.
`EPHE_DATA_PATH` and `DEFAULT_SWEPH_DOWNLOAD_DIR` are compatibility exports,
not instructions to install a second engine. Use the data settings above.

`houses_ex2_with_polar_fallback` returns cusps, axes and their two speed arrays.
The `_ex` variant adds the fallback record. `houses_ring_with_polar_fallback`
returns a `HouseRing` with those fields plus `angle_houses` and
`coincident_cusps`. Prefer it to recomputing house membership from longitudes:
several cusps can coincide and the house calculation knows which angle opens
which house. See `references/zodiac-houses-perspectives.md`.

## Sessions (advanced)

Factories open their own sessions. For direct calls, `ephemeris_session`
serializes state changes with `EPHEMERIS_LOCK`, yields calculation flags and
resets the state at exit. Same-thread nesting raises `RuntimeError`: do not
build another subject inside the context. Leave `reset_ephemeris_session` to
the session manager. Planetocentric calls use `ephe.calc_pctr` and TT, not
an extra flag on `calc_ut`.

```python
from kerykeion.ephemeris_backend import ephe, ephemeris_session
with ephemeris_session(zodiac_type="Sidereal", sidereal_mode="LAHIRI") as flags:
    longitude = ephe.calc_ut(2448088.0, ephe.SUN, flags)[0][0]
print(round(longitude, 3))
```

[Native backend contract](https://github.com/g-battaglia/kerykeion/blob/v7/docs/backend-contract.md)
