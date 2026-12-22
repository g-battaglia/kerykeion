"""Typed horary/reception rules against pinned Source; no astronomy runs."""
from __future__ import annotations
import contextlib
import io
import json
import os
from pathlib import Path
import sys
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
from failures import qualified_exception_class
from compatibility_paths import real_backend, EPHE_DIR, SOURCE_PYTHON, SOURCE_REPOSITORY, SOURCE_ROOT

from installed_differential import installed_observations

ROOT = Path(__file__).resolve().parents[2]


def snapshot():
    from types import SimpleNamespace
    from unittest.mock import patch
    from kerykeion.horary import HoraryIndicatorsFactory
    from kerykeion.horary import factory as horary
    from kerykeion.receptions import MutualReceptionsFactory
    from kerykeion.receptions import factory as receptions
    from kerykeion.schemas.models import AstrologicalSubjectModel
    from kerykeion.utilities import core as utilities
    from kerykeion.ephemeris_backend.backend import ephe
    fixture = json.loads((ROOT / "validation/references/reference-chartdata/first_subject.json").read_text())
    groups = {key: {} for key in ("horary", "receptions", "settings", "frame")}
    def forbidden(*args, **kwargs): raise AssertionError("unexpected ephemeris call")
    for name in ("calc_ut", "houses", "houses_ex", "difdeg2n"): setattr(ephe, name, forbidden)
    def subject(perspective="Apparent Geocentric", degree=15.0, saturn_house=None):
        value = AstrologicalSubjectModel.model_validate(fixture)
        value.perspective_type = perspective
        if degree is None: value.ascendant = None
        else: value.ascendant.position = degree
        value.first_house.position = 15.0
        for name, sign in zip(receptions.CLASSICAL_PLANET_FIELDS, ("Can", "Leo", "Gem", "Tau", "Ari", "Sag", "Ari")):
            point = getattr(value, name)
            point.sign = sign
            point.house = saturn_house if name == "saturn" else "First_House"
            point.essential_dignity = "Domicile"
        return value
    def canonical(value):
        if hasattr(type(value), "model_fields"):
            return {"type": type(value).__module__ + "." + type(value).__name__,
                    "fields": {key: canonical(getattr(value, key)) for key in type(value).model_fields},
                    "fields_set": sorted(value.model_fields_set)}
        if isinstance(value, (list, tuple)): return [canonical(item) for item in value]
        if isinstance(value, dict): return {key: canonical(item) for key, item in value.items()}
        return value
    def observe(group, case, call):
        try: result = {"value": canonical(call())}
        except Exception as error: result = {"error": qualified_exception_class(type(error))}
        groups[group][case] = result
    # Keep all public cases of the prior manual matrix whose Subject fields
    # meet their declared types; only private routes and invalid None frames go.
    for perspective in ("Apparent Geocentric", "Topocentric", "Heliocentric"):
        for degree in (None, 2.999, 3.0, 26.999, 27.0):
            for house in (None, "First_House", "Seventh_House"):
                value = subject(perspective, degree, house)
                for flag in (None, False, True):
                    observe("horary", str((perspective, degree, house, flag)), lambda value=value, flag=flag:
                        HoraryIndicatorsFactory.from_subject(value, is_moon_void=flag))
                observe("receptions", str((perspective, degree, house)), lambda value=value:
                    MutualReceptionsFactory.from_subject(value))
    for perspective in (None, "True Geocentric", "Heliocentric", "Planetocentric"):
        observe("frame", str(perspective), lambda perspective=perspective:
            utilities.has_terrestrial_frame(SimpleNamespace(perspective_type=perspective)))
    observe("frame", "missing", lambda: utilities.has_terrestrial_frame(SimpleNamespace()))
    for name, replacement in (("EARLY_ASC_DEGREE", 16.0), ("LATE_ASC_DEGREE", 14.0),
            ("HOUSE_NAME_TO_NUMBER", {"First_House": 7, "Seventh_House": 1}),
            ("HOUSE_CUSP_FIELDS", tuple(reversed(horary.HOUSE_CUSP_FIELDS)))):
        with patch.object(horary, name, replacement):
            observe("settings", name, lambda: HoraryIndicatorsFactory.from_subject(subject(saturn_house="First_House")))
    with patch.object(receptions, "CLASSICAL_PLANET_FIELDS", tuple(reversed(receptions.CLASSICAL_PLANET_FIELDS))):
        observe("settings", "reception_order", lambda: MutualReceptionsFactory.from_subject(subject()))
    value = subject()
    value.mercury = None
    observe("settings", "missing_optional_planet", lambda: MutualReceptionsFactory.from_subject(value))
    value = subject()
    fields = ("perspective_type", "ascendant", "first_house", "seventh_house", *receptions.CLASSICAL_PLANET_FIELDS)
    geometry = AstrologicalSubjectModel.model_construct(**{field: getattr(value, field) for field in fields})
    observe("settings", "geometry_without_unused_civil_fields", lambda: HoraryIndicatorsFactory.from_subject(geometry))
    observe("settings", "receptions_without_unused_civil_fields", lambda: MutualReceptionsFactory.from_subject(geometry))
    with patch.object(receptions, "CLASSICAL_PLANET_FIELDS", ("SUN", "moon")):
        observe("settings", "case_sensitive_public_fields", lambda: MutualReceptionsFactory.from_subject(value))
    with patch.object(utilities, "TERRESTRIAL_PERSPECTIVES", frozenset({"Heliocentric"})):
        observe("frame", "public_allowed_table", lambda: utilities.has_terrestrial_frame(subject("Heliocentric")))
    return groups


class HoraryReceptionsDifferential(unittest.TestCase):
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
        output = run_children(commands, dict(os.environ, **environment), parallel=False)
        verify_source(SOURCE_ROOT, SOURCE_REPOSITORY)
        return json.loads(output["source"]), json.loads(output["candidate"])

    def compare(self, group, count=None):
        cls = type(self)
        if "source" not in vars(cls):
            cls.source, cls.candidate = self.observations()
        if count is not None:
            self.assertEqual(len(self.source[group]), count)
        self.assertEqual(set(self.source[group]), set(self.candidate[group]))
        for case, expected in self.source[group].items():
            with self.subTest(case=case):
                self.assertTrue(self.candidate[group][case] == expected, f"Horary/Receptions public mismatch: {group}/{case}")
    def test_horary_boundaries_moon_and_saturn(self):
        self.compare("horary", count=135)
    def test_ordered_reception_pairs(self):
        self.compare("receptions", count=45)
    def test_public_settings_and_optional_points(self): self.compare("settings")
    def test_public_frame_helper(self): self.compare("frame")

if __name__ == "__main__":
    if len(sys.argv) > 1 and sys.argv[1] == "--snapshot":
        sys.path.insert(0, str(ROOT))
        library = Path(sys.argv[2]).resolve() if len(sys.argv) > 2 else ROOT / "python"
        sys.path.insert(0, str(library))
        with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
            import kerykeion

            assert Path(kerykeion.__file__).resolve().is_relative_to(library)
            values = snapshot()
        print(json.dumps(values, ensure_ascii=False))
    else: unittest.main()
