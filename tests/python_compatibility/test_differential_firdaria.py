"""Typed Firdaria outputs against immutable 6.0.3 in separate runtimes.

Only supplied civil subjects and calendar services are used. Timeline values
stay in child pipes and RAM; failures identify the case, never dump a vector.
"""

from __future__ import annotations

import contextlib
import importlib
import io
import json
import logging
import os
from pathlib import Path
import sys
from types import SimpleNamespace
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
from failures import qualified_exception_class
from compatibility_paths import real_backend, EPHE_DIR, SOURCE_PYTHON, SOURCE_REPOSITORY, SOURCE_ROOT

from installed_differential import installed_observations

ROOT = Path(__file__).resolve().parents[2]


def snapshot():
    from kerykeion import FirdariaFactory
    from kerykeion.schemas.models import AstrologicalSubjectModel
    backend = importlib.import_module("kerykeion.ephemeris_backend.backend")
    groups = {name: {} for name in ("values", "bce_iso", "boundaries", "mutations", "errors", "callbacks_now")}

    def subject(**updates):
        fields = dict(name="Civil", is_diurnal=True, year=1990, month=6, day=15,
                      hour=14, minute=30, iso_formatted_local_datetime="1990-06-15T14:30:00",
                      tz_str="Europe/Rome")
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

    def observe(group, name, invoke):
        messages = []
        class Capture(logging.Handler):
            def emit(self, record):
                messages.append([record.name, record.levelname, record.getMessage()])
        logger = logging.getLogger("kerykeion.utilities")
        handler = Capture()
        logger.addHandler(handler)
        try:
            try:
                model = invoke()
                current = next((i for i, item in enumerate(model.periods) if item is model.current), None)
                current_sub = None if current is None else next((i for i, item in enumerate(model.current.sub_periods)
                                                               if item is model.current_sub), None)
                result = {"model": canonical(model), "aliases": [current, current_sub]}
            except Exception as error:
                result = {"error": qualified_exception_class(type(error))}
            result["logs"] = messages
            groups[group][name] = result
        finally:
            logger.removeHandler(handler)

    def timeline(data=None, **options):
        return FirdariaFactory.from_subject(subject() if data is None else data,
            target_date=options.pop("target_date", "2026-06-04"), **options)

    for sect in (True, False):
        for cap in (-3, 0, 1, 10, 11, 75, 76, 120, 150):
            observe("values", f"{sect}/{cap}", lambda sect=sect, cap=cap:
                    timeline(subject(is_diurnal=sect), life_cap_years=cap))
    for year, target in ((-550, "-0500-01-01"), (0, "0050-01-01"), (1, "0051-01-01"), (1900, "1950-01-01")):
        observe("bce_iso", str(year), lambda year=year, target=target:
                timeline(subject(year=year), target_date=target))
    for field in ("iso_formatted_local_datetime", "iso_formatted_utc_datetime"):
        observe("bce_iso", field, lambda field=field:
                timeline(SimpleNamespace(is_diurnal=False, **{field: "-0550-10-07T12:34:17.25Z"}),
                         target_date="-0500-01-01"))
    reference = timeline(life_cap_years=150)
    for index in (0, 1, 7, 9):
        for field in ("start", "end"):
            value = getattr(reference.periods[index], field)
            observe("boundaries", f"period/{index}/{field}", lambda value=value:
                    timeline(target_date=value, life_cap_years=150))
    for index, sub in enumerate(reference.periods[0].sub_periods):
        observe("boundaries", f"sub/{index}", lambda sub=sub: timeline(target_date=sub.start))
    data = subject()
    observe("mutations", "before", lambda: timeline(data))
    data.is_diurnal, data.hour, data.minute = False, 7, 12
    data.iso_formatted_local_datetime = "1990-06-15T07:12:17.25"
    observe("mutations", "after", lambda: timeline(data))
    for sect in (None, 1, "day"):
        observe("errors", f"sect/{sect}", lambda sect=sect: timeline(subject(is_diurnal=sect), target_date="bad"))
    for target in ("bad", "2025-02-29", "2026-06-04T12:00:00Z", "2026-06-04T25:00:00"):
        observe("errors", target, lambda target=target: timeline(target_date=target))
    for data, label in ((SimpleNamespace(is_diurnal=True), "missing"),
                        (SimpleNamespace(is_diurnal=True, iso_formatted_local_datetime="bad"), "bad_iso")):
        observe("errors", label, lambda data=data: timeline(data))

    class Calendar:
        JUL_CAL, GREG_CAL = 0, 1
        def __init__(self):
            self.calls = []
        def julday(self, year, month, day, hour, calendar):
            self.calls.append(["julday", year, month, day, hour, calendar])
            return 2451545.0 + (year - 1990) * 365.25 + month * 31 + day + hour / 24
        def revjul(self, jd, calendar):
            self.calls.append(["revjul", jd, calendar])
            return (2000, 1, 1, 0.0)
    provider = Calendar()
    with patch.object(backend, "ephe", provider):
        observe("callbacks_now", "calendar", lambda: timeline(life_cap_years=150))
    groups["callbacks_now"]["calendar"]["calls"] = provider.calls
    error = RuntimeError("calendar callback")
    def fail(*_args):
        raise error
    with patch.object(backend.ephe, "revjul", fail):
        try:
            timeline()
        except RuntimeError as caught:
            groups["callbacks_now"]["callback_identity"] = caught is error
    class CurrentCalendar(Calendar):
        # Default-target tests sample the real native/Source clock but map both
        # anchor calls onto fixed synthetic epochs. Private clock state is never
        # patched, and no assertion depends on the wall clock's current fields.
        def __init__(self):
            super().__init__()
            self.anchors = 0
        def julday(self, year, month, day, hour, calendar):
            self.anchors += 1
            return 2451545.0 if self.anchors == 1 else 2451545.0 + 36 * 365.25
    for key in ("UTC", "Europe/Rome", "missing/firdaria-timezone"):
        with patch.object(backend, "ephe", CurrentCalendar()):
            observe("callbacks_now", key, lambda key=key: timeline(subject(tz_str=key), target_date=None))
    return groups


class FirdariaDifferential(unittest.TestCase):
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
                                f"Firdaria public mismatch: {group}/{case}")

    def test_day_night_caps(self):
        self.compare_group("values")

    def test_bce_and_iso_anchors(self):
        self.compare_group("bce_iso")

    def test_period_and_subperiod_boundaries(self):
        self.compare_group("boundaries")

    def test_public_model_mutations(self):
        self.compare_group("mutations")

    def test_kerykeion_errors(self):
        self.compare_group("errors")

    def test_documented_calendar_and_current_target(self):
        self.compare_group("callbacks_now")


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
