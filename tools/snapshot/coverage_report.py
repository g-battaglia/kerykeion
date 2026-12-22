"""List public Python callables not reached by a snapshot run.

Usage: python tools/snapshot/coverage_report.py DIR [--select 'kerykeion.charts.*']
"""

import argparse
import fnmatch
import json
from pathlib import Path


# These narrowly named exclusions reflect the offline and fixed-clock scope.
# Other unreached names remain visible, even inside the same modules.
EXCLUSIONS = (
    ("kerykeion*.AstrologicalSubjectFactory.from_current_time", "reads the live wall clock"),
    ("kerykeion.*.resolve_subject_local_now", "reads the live wall clock"),
    ("kerykeion.*.FetchGeonames", "live geolocation provider"),
    ("kerykeion.*.FetchGeonames.*", "live geolocation provider lifecycle"),
    ("kerykeion.swisseph_setup.download_swisseph_data", "requires downloading external data"),
    ("kerykeion.swisseph_setup.download.download_swisseph_data", "requires downloading external data"),
    ("kerykeion.swisseph_setup.main", "entry point for downloading external data"),
    ("kerykeion.swisseph_setup.download.main", "entry point for downloading external data"),
    ("kerykeion.astrological_subject.factory.LocationData.fetch_from_geonames", "queries the live GeoNames service"),
    ("kerykeion.DominantStrategy", "structural protocol declaration exercised through concrete strategies"),
    ("kerykeion.DominantStrategy.compute", "structural protocol stub exercised through concrete strategies"),
    ("kerykeion.dominants*.DominantStrategy", "structural protocol declaration exercised through concrete strategies"),
    ("kerykeion.dominants*.DominantStrategy.compute", "structural protocol stub exercised through concrete strategies"),
    ("kerykeion.charts.drawer.ChartRendererProtocol", "structural protocol declaration exercised through concrete renderers"),
    ("kerykeion.charts.drawer.ChartRendererProtocol.*", "structural protocol stub exercised through concrete renderers"),
)


def partition_unreached(names):
    """Keep unexplained coverage gaps separate from documented exclusions."""
    remaining, excluded = [], []
    for name in names:
        reason = next((reason for pattern, reason in EXCLUSIONS if fnmatch.fnmatchcase(name, pattern)), None)
        if reason is None:
            remaining.append(name)
        else:
            excluded.append((name, reason))
    return remaining, excluded


def main() -> None:
    """Print names, distinguishing uncovered Python code from opaque callables."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("snapshot", type=Path)
    parser.add_argument("--select", default="*")
    args = parser.parse_args()
    coverage = json.loads((args.snapshot / "coverage.json").read_bytes())
    exclusions = []
    for status in ("called", "uncalled", "untraceable"):
        names = [name for name in coverage[status] if fnmatch.fnmatchcase(name, args.select)]
        if status != "called":
            names, excluded = partition_unreached(names)
            exclusions.extend(excluded)
        print(f"{status}: {len(names)}")
        if status != "called":
            for name in names:
                print(f"  {name}")
    inherited = [name for name in coverage.get("inherited_constructors", ()) if fnmatch.fnmatchcase(name, args.select)]
    for name in inherited:
        exclusions.append((name, "constructor inherited from Python, with public methods and API surface checked separately"))
    print(f"excluded: {len(exclusions)}")
    for name, reason in sorted(exclusions):
        print(f"  {name}: {reason}")


if __name__ == "__main__":
    main()
