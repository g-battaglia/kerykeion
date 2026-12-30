# Longitude events

Search apparent geocentric positions without constructing a chart. The moving
body selection is the same as for mundane aspects. Use degrees in `[0, 360)`;
there is no sign offset in the returned longitude. The target of an aspect is
a second body name or a number in the **same zodiac** as the source.

## Python

```python
from kerykeion import (
    LongitudeArc, LongitudeAspect, LongitudeCrossing, LongitudeEventsFactory,
)

find = LongitudeEventsFactory.from_iso_range
period = ('2024-01-01', '2024-12-31')
passes = find(*period, 'Mercury', LongitudeCrossing(longitude=20))
assert [hit.speed < 0 for hit in passes.contacts] == [False, True, False]
stay = find(*period, 'Mars', LongitudeArc(start=358, end=2))
assert stay.windows[0].start.iso_utc.startswith('2024-04-28')
pair = find(*period, 'Jupiter', LongitudeAspect(target='Saturn', angle=90, orb=2))
fixed = find(*period, 'Saturn', LongitudeAspect(target=255, angle=90, orb=1))
```

`from_julian_day(start_jd, end_jd, source, condition)` accepts UT Julian days.
Both methods also accept `zodiac_type` and `sidereal_mode`. Time intervals are
half-open. A date-only end includes that entire UTC day. Use an explicit UTC
instant for the exclusive boundary when joining adjacent searches.

## CLI

```sh
kerykeion sky crossings --source Saturn --target 15.5 --from 2027-01-01 --to 2027-12-31 -f json
kerykeion sky longitude-windows --source Mars --target 358 --end-longitude 2 --from 2024-01-01 --to 2024-12-31 -f json
kerykeion sky aspect-windows --source Jupiter --target Saturn --angle 90 --orb 2 --from 2024-01-01 --to 2024-12-31 -f json
kerykeion sky aspect-windows --source Saturn --target 255 --angle 90 --orb 1 --from 2024-01-01 --to 2024-12-31 -f json
```

Use the usual sky `--zodiac`, `--sidereal-mode`, output and envelope options.
An empty result is a success. Missing operands are usage errors; an unsupported
body, invalid arc or ephemeris failure is an error, not an empty collection.

## Rust

```rust
use kerykeion_core::sky::longitude_events::{Condition, LongitudeEvents, Target};
use kerykeion_core::sky::mundane_aspects::MundaneEphemeris;

fn find(sky: &impl MundaneEphemeris) -> kerykeion_core::Result<LongitudeEvents> {
    Condition::Aspect { target: Target::Moving("Saturn".into()), angle: 90., orb: 2. }
        .from_iso_range(sky, "Jupiter", "2024-01-01", "2024-12-31")
}
```

Use `BackendPairSpeeds` with a validated zodiac to query a `PositionService`.
The scanner assumes planetary motion, with no more than one relative reversal
in each six-hour cell. It brackets levels on each side of a reversal, tests
both aspect orientations and verifies residuals to 1e-7 degrees. This is a
solver threshold, **not** a claim of absolute ephemeris accuracy. Searches are
limited to 36,525 days and the selected backend's actual coverage.

## Reading the result

- Use `jd` for comparisons and `iso_utc` for nearest-second display. Speeds are
  degrees per day. Negative source speed means retrograde, not necessarily
  decreasing separation from the other point.
- `contacts` are independent of `windows`. An orb of zero requests only the
  exact contacts. A nonzero orb can contain zero or multiple contacts. Closest
  approach is measured on the closure, so it can be at the excluded right edge.
- `clipped_start` and `clipped_end` distinguish range limits from actual edges.
  The `phases` list partitions aspect windows at changes between applying and
  separating. A stay inside an arc has no central aspect or associated phase.
