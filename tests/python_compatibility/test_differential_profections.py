"""Annual-profection parity in isolated pinned Source and candidate runtimes.

Only civil subjects and cusp signs are supplied. Outputs remain in child pipes
and RAM; failures identify a case without dumping report or numerical payloads.
"""

from __future__ import annotations

import contextlib
from datetime import datetime, timezone
import io
import json
import logging
import os
from pathlib import Path
import sys
from types import SimpleNamespace
import unittest
from unittest.mock import patch
from zoneinfo import ZoneInfo

sys.path.insert(0, str(Path(__file__).resolve().parent))
from failures import qualified_exception_class
from compatibility_paths import real_backend, EPHE_DIR, SOURCE_PYTHON, SOURCE_REPOSITORY, SOURCE_ROOT

from installed_differential import installed_observations

ROOT = Path(__file__).resolve().parents[2]


def snapshot():
    from kerykeion import ProfectionsFactory
    from kerykeion.profections.factory import HOUSE_CUSP_FIELDS
    from kerykeion.schemas.models import AstrologicalSubjectModel, KerykeionPointModel

    groups = {name: {} for name in ("windows", "civil", "cycles", "mutations", "errors", "current")}
    signs = ("Ari", "Tau", "Gem", "Can", "Leo", "Vir", "Lib", "Sco", "Sag", "Cap", "Aqu", "Pis")

    def subject(**updates):
        fields = dict(name="Civil", year=1990, month=6, day=15, hour=14, minute=30,
            iso_formatted_local_datetime="1990-06-15T14:30:00",
            iso_formatted_utc_datetime="1990-06-15T12:30:00Z", tz_str="Europe/Rome")
        fields.update({name: KerykeionPointModel.model_construct(sign=sign)
                       for name, sign in zip(HOUSE_CUSP_FIELDS, signs)})
        fields.update(updates)
        return AstrologicalSubjectModel.model_construct(**fields)

    def canonical(value):
        if hasattr(type(value), "model_fields"):
            return {"type": type(value).__module__ + "." + type(value).__name__,
                    "fields": {name: canonical(getattr(value, name)) for name in type(value).model_fields},
                    "fields_set": sorted(value.model_fields_set)}
        if isinstance(value, list):
            return [canonical(item) for item in value]
        return value

    def model_record(value):
        return {"model": canonical(value),
                "alias": next((index for index, row in enumerate(value.years) if row is value.current), None)}

    def observe(group, name, invoke, normalize=model_record):
        messages = []
        class Capture(logging.Handler):
            def emit(self, record):
                messages.append([record.name, record.levelname, record.getMessage()])
        logger = logging.getLogger("kerykeion.utilities")
        handler = Capture()
        logger.addHandler(handler)
        try:
            try:
                result = normalize(invoke())
            except Exception as error:
                result = {"error": qualified_exception_class(type(error))}
            result["logs"] = messages
            groups[group][name] = result
        finally:
            logger.removeHandler(handler)

    def compute(data=None, target="2026-06-04", before=3, after=4):
        return ProfectionsFactory.from_subject(subject() if data is None else data,
            target_date=target, years_before=before, years_after=after)

    for before in (-3, 0, 3):
        for after in (-4, 0, 4):
            observe("windows", f"{before}/{after}", lambda before=before, after=after:
                    compute(before=before, after=after))
    observe("windows", "birth", lambda: compute(target="1990-06-15"))
    for birth, target in (((2000, 2, 29), "2001-02-28"), ((2000, 2, 29), "2001-03-01"),
                           ((2000, 2, 29), "2004-02-29"), ((-550, 10, 7), "-0500-01-01"),
                           ((0, 2, 29), "0001-03-01"), ((-2, 2, 28), "0002-02-28")):
        observe("civil", f"{birth}/{target}", lambda birth=birth, target=target:
                compute(subject(year=birth[0], month=birth[1], day=birth[2]), target))
    for field in ("iso_formatted_local_datetime", "iso_formatted_utc_datetime"):
        data = SimpleNamespace(**{name: SimpleNamespace(sign=sign) for name, sign in zip(HOUSE_CUSP_FIELDS, signs)},
                               **{field: "-0550-10-07T12:34:17.25Z"})
        observe("civil", field, lambda data=data: compute(data, "-0500-01-01"))
    observe("cycles", "two_cycles", lambda: compute(before=0, after=24))
    data = subject()
    observe("mutations", "before", lambda: compute(data, "2026-06-15", 0, 1))
    data.first_house.sign = "Sco"
    observe("mutations", "cusp", lambda: compute(data, "2026-06-15", 0, 1))
    data.year = 2000
    observe("mutations", "birth", lambda: compute(data, "2026-06-15", 0, 1))
    for field in HOUSE_CUSP_FIELDS:
        observe("errors", field, lambda field=field: compute(subject(**{field: None}), "bad"))
    for target in ("bad", "2025-02-29", "2026-06-04T12:00:00Z", "1980-01-01"):
        observe("errors", target, lambda target=target: compute(target=target))
    for updates, label in ((dict(year=None, iso_formatted_local_datetime=None, iso_formatted_utc_datetime=None), "missing"),
                           (dict(year=None, iso_formatted_local_datetime="bad"), "bad_iso")):
        observe("errors", label, lambda updates=updates: compute(subject(**updates)))

    for key in (None, "", "UTC", "Europe/Rome", "missing/profection-timezone"):
        # Public default time is compared with explicit public date calls in the
        # same runtime. Bracketing the call handles a real midnight transition;
        # no private clock or module global is patched, and no clock is exported.
        zone = ZoneInfo(key) if key in ("UTC", "Europe/Rome") else timezone.utc
        data = subject(tz_str=key)
        def current(data=data, zone=zone):
            before = datetime.now(zone).date()
            actual = compute(data, None)
            after = datetime.now(zone).date()
            expected = [compute(data, day.isoformat()) for day in {before, after}]
            actual = model_record(actual)
            return {"matches_explicit": any(actual == model_record(value) for value in expected),
                    "has_current_alias": actual["alias"] is not None}
        observe("current", str(key), current, normalize=lambda value: value)
    return groups


class ProfectionsDifferential(unittest.TestCase):
    def observations(self):
        file = Path(__file__).resolve()
        environment = dict(KERYKEION_BACKEND=real_backend(), KERYKEION_EPHE_PATH=EPHE_DIR,
                           SWISSEPH_EPHE_DIR=EPHE_DIR)
        with patch.dict(os.environ, environment):
            installed = installed_observations(self, file)
        if installed is not None:
            return installed

        sys.path.insert(0, str(ROOT))
        from tools.rust_core.differential import run_children, verify_source

        commands = {
            "source": [str(SOURCE_PYTHON), "-I", "-B", str(file), "--snapshot", str(SOURCE_ROOT)],
            "candidate": [sys.executable, "-I", "-B", str(file), "--snapshot"],
        }
        verify_source(SOURCE_ROOT, SOURCE_REPOSITORY)
        observations = run_children(commands, dict(os.environ, **environment), parallel=False)
        verify_source(SOURCE_ROOT, SOURCE_REPOSITORY)
        return json.loads(observations["source"]), json.loads(observations["candidate"])

    def compare_group(self, group):
        cls = type(self)
        if "source" not in vars(cls):
            cls.source, cls.candidate = self.observations()
        self.assertEqual(set(self.source[group]), set(self.candidate[group]))
        for case, expected in self.source[group].items():
            with self.subTest(case=case):
                self.assertTrue(self.candidate[group][case] == expected,
                                f"Profections public mismatch: {group}/{case}")

    def test_clamped_windows(self):
        self.compare_group("windows")

    def test_civil_anniversaries_and_bce_iso_anchors(self):
        self.compare_group("civil")

    def test_twelve_year_cycles_and_canonical_models(self):
        self.compare_group("cycles")

    def test_public_subject_mutations(self):
        self.compare_group("mutations")

    def test_kerykeion_errors_and_missing_cusp_priority(self):
        self.compare_group("errors")

    def test_default_local_date_and_warnings(self):
        self.compare_group("current")
        for side in (self.source, self.candidate):
            for result in side["current"].values():
                self.assertTrue(result.get("matches_explicit"))
                self.assertTrue(result.get("has_current_alias"))


if __name__ == "__main__":
    if len(sys.argv) > 1 and sys.argv[1] == "--snapshot":
        library = Path(sys.argv[2]).resolve() if len(sys.argv) > 2 else ROOT / "python"
        sys.path.insert(0, str(library))
        with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
            import kerykeion

            assert Path(kerykeion.__file__).resolve().is_relative_to(library)
            values = snapshot()
        print(json.dumps(values, ensure_ascii=False))
    else:
        unittest.main()
