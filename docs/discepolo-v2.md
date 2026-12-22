# Relationship scoring: default V2 and explicit V1

Relationship scoring now defaults to the fixed Discepolo V2 profile. This is an
intentional change to astrological application rules, not an astronomical engine
or precision change. LibEphemeris configuration, numerical kernels and LEB
assets are unaffected. The scoring algorithm needs only ten stored longitudes.

```python
from kerykeion import RelationshipScoreFactory, RelationshipScoreFactoryV1
from kerykeion.relationship_score.v2 import score_positions

# first and second are existing natal AstrologicalSubjectModel instances.
score = RelationshipScoreFactory(first, second).get_relationship_score()
legacy = RelationshipScoreFactoryV1(first, second).get_relationship_score()
# Equivalent explicit selection through the common entry point:
legacy = RelationshipScoreFactory(first, second, score_version="v1").get_relationship_score()

a = {"Sun": 10.0, "Moon": 53.0, "Ascendant": 101.0, "Venus": 203.0, "Mars": 254.0}
b = {"Sun": 47.0, "Moon": 167.0, "Ascendant": 283.0, "Venus": 321.0, "Mars": 15.0}
numerical = score_positions(a, b, subject_names=("A", "B"))
assert numerical.score_value == sum(row.points for row in numerical.score_breakdown)
```

The pure API requires all five positions per subject, finite decimal degrees in
`[0, 360)`. Missing values, booleans and invalid numbers fail; positions are not
silently normalized. Extra points do not score. The subject factory additionally
requires matching Tropical/Apparent Geocentric natal subjects. It snapshots its
inputs; exposed subject/result values are independent copies on every call.

V1 retains its configurable major-aspect filter, axis-orb limit, live subject
references and original scoring rules. Request `score_version="v1"` before
passing those options to the common factory. V2 rejects those options because
its profile is fixed; it never chooses V1 implicitly.

## Numerical policy and ordered stages

1. Validate positions and the subject frame.
2. Measure `raw = abs(a - b)`. Physical distance is `min(raw, 360 - raw)` and
   remains binary64. For scoring only, compute `floor(raw)` and, if that integer
   exceeds 190, replace it with `360 - integer`. Preserve this operation order.
3. Recognize the first qualifying aspect in the following table, inclusively.
4. Assign one award per pair, apply the destiny exception and sum the breakdown.

| Aspect | Angle | Orb, degrees |
| --- | ---: | ---: |
| conjunction | 0 | 8 |
| semi-sextile | 30 | 2 |
| semi-square | 45 | 2 |
| sextile | 60 | 3 |
| square | 90 | 5 |
| trine | 120 | 7 |
| sesquiquadrate | 135 | 2 |
| opposition | 180 | 8 |

Nine A-to-B Sun/Moon/Ascendant pairs are evaluated, then Venus(A)/Mars(B) and
Mars(A)/Venus(B). Sun/Sun square or opposition and Sun/Moon conjunction in either
direction earn 11 at scoring orb <=2°, otherwise 8. Every other recognized
luminary contact earns 4, including Sun/Sun conjunction. Each Venus/Mars direction
earns 4. Special awards replace the ordinary four points.

Matching solar modalities normally add five points, once. A scored special
Sun/Sun square/opposition suppresses that bonus. `is_destiny_sign` records the
match; separate flags record actual award/suppression. Contacts retain evaluation
order, and an awarded destiny row is last. The total has no arbitrary cap; six
existing description categories remain half-open at 5, 10, 15, 20 and 30.

`aspects[].orbit` and each contact's physical distance/orbit are unrounded.
`contacts[].scoring_distance` and `scoring_orbit` expose the geometry used for
points. Thus a physical 2.99° conjunction can earn 11 points from scoring orb 2°;
raw 359.9° scores as 1°, not 0°. This quantization is a declared scoring policy,
not a reduction of ephemeris precision or a modification of general aspects.

The rules follow the implementation in upstream [PR #272](https://github.com/g-battaglia/kerykeion/pull/272)
at `8b4c252c6f77e0fe99767fb0a32e5f97d1aa19b8`. That profile makes choices not
unambiguously specified by every published edition of Discepolo's method.
`metadata.reference_verified` remains false: port tests are not independent
published-output verification or a scientific compatibility claim.

## Chart data, CLI and stored results

`ChartDataFactory.create_chart_data` and `create_synastry_chart_data` accept the
same `score_version="v2"` selector. Score-inclusion defaults are unchanged;
`include_relationship_score=False` avoids all scoring validation/calculation.
If a requested V2 score lacks its required frame/points, select V1 or disable
the score explicitly. No positions are added and no backend/version fallback
runs. The chart's own general aspect/orb options do not change the V2 profile.

```sh
kerykeion relationship-score -s first -S second -f json
kerykeion relationship-score -s first -S second --score-version v1 --all-aspects -f json
kerykeion call RelationshipScoreFactory.get_relationship_score -s first -S second --param score_version=v1 -f json
kerykeion call ChartDataFactory.create_synastry_chart_data -s first -S second --param score_version=v2 -f json
```

V2 preserves the six common score fields and adds contacts, ordered input
positions/names, bonus flags and policy metadata. Nested model/JSON output keeps
these fields. Reports, context and SVG summaries read the selected result; they
do not independently rescore it. Legacy stored V1 results stay legacy and are
not upgraded or recalculated when read.

A document carrying V2 fields must validate as V2; incomplete policy metadata
is rejected instead of falling through to the V1 model. Recorded metadata maps
and lists retain the canonical models' types/defaults without imposing factory
input cardinality or using supplied metadata to configure a new calculation.

Rust uses `relationship::RelationshipScoreFactory` (the V2 factory alias),
`RelationshipScoreFactoryV2` and explicit `RelationshipScoreFactoryV1`.
`ChartDataOptions::score_version` defaults to `ScoreVersion::V2`; use V1 for old
reference comparisons. The existing common result has optional flattened `v2`
details in Rust; V1 serialization emits only its original six fields.

## Bounded validation

Use one heavy command at a time. `tools/run_resource_limited.py --rss-limit-mib
N -- COMMAND ...` supervises the command's process-tree RSS, preserves output
and exit status, and cleans up owned descendants on limits/cancellation. It is
a sampled watchdog, not an OS allocation ceiling. Install development tooling
with `uv sync --group dev`; monitoring is not a shipped library dependency.
Set a suitable explicit budget for each build/test workload rather than using
the upstream Python task's 1 GiB ceiling for Rust compilation.

Native method runners are serial by default; `--jobs` is an explicit opt-in.
Application differentials also require an explicit parallel request and reviewed
independent resources. Deliberate thread-safety tests remain intact. Indexed
reading, where supported, is a test setting with the same dataset and precision,
not a runtime-default or owner-data change.
