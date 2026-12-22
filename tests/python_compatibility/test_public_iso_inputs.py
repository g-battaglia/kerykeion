"""Public ISO timestamp admission and civil-time outputs against pinned Python."""

import json
from pathlib import Path
import sys
import unittest

ROOT = Path(__file__).resolve().parents[2]
CASES = ROOT / "validation/manifests/rust-core/iso-grammar-cases.json"

sys.path.insert(0, str(Path(__file__).resolve().parent))
from installed_charts_support import differential, observe


def snapshot():
    from kerykeion import AstrologicalSubjectFactory

    def project(timestamp):
        subject = AstrologicalSubjectFactory.from_iso_utc_time(
            name="ISO grammar",
            iso_utc_time=timestamp,
            city="Rome",
            nation="IT",
            lng=12.5,
            lat=41.9,
            tz_str="Europe/Rome",
            online=False,
            active_points=["Sun", "Moon"],
        )
        return {
            "utc": subject.iso_formatted_utc_datetime,
            "local": subject.iso_formatted_local_datetime,
            "julian_day": subject.julian_day,
        }

    cases = json.loads(CASES.read_bytes())["cases"]
    return {f"{index}: {case['input']!r}": observe(lambda: project(case["input"]))
            for index, case in enumerate(cases)}


class PublicIsoInputsTests(unittest.TestCase):
    def test_public_timestamps_match_pinned_python(self):
        differential(self, Path(__file__).resolve())


if __name__ == "__main__":
    if "--snapshot" in sys.argv:
        sys.path.insert(0, sys.argv[-1])
        print(json.dumps(snapshot()))
    else:
        unittest.main()
