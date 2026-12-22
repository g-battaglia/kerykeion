"""Shared manual chart inputs and isolated oracle admission."""

import json
import logging
import os
from pathlib import Path
import subprocess
import sys
import warnings

sys.path.insert(0, str(Path(__file__).resolve().parent))
from compatibility_paths import real_backend, SOURCE_PYTHON, SOURCE_REPOSITORY, SOURCE_ROOT
from failures import qualified_exception_class

ROOT = Path(__file__).resolve().parents[2]
SOURCE = SOURCE_ROOT


def observe(operation):
    """Compare public results and Kerykeion warnings without runtime detail."""
    messages = []

    class LogMessages(logging.Handler):
        def emit(self, record):
            if record.levelno >= logging.WARNING:
                messages.append([record.levelname, record.getMessage()])

    handler = LogMessages()
    logger = logging.getLogger()
    logger.addHandler(handler)
    try:
        with warnings.catch_warnings(record=True) as captured:
            warnings.simplefilter("always")
            try:
                result = {"value": normalize(operation())}
            except Exception as error:
                result = {"error": qualified_exception_class(type(error))}
            result["warnings"] = [[type(item.message).__name__, str(item.message)] for item in captured]
            result["logs"] = messages
            return result
    finally:
        logger.removeHandler(handler)


def normalize(value):
    if hasattr(value, "model_dump"):
        return value.model_dump(mode="json")
    if isinstance(value, (list, tuple)):
        return [normalize(item) for item in value]
    if isinstance(value, dict):
        return {key: normalize(item) for key, item in value.items()}
    return value


def subject(name="Manual <Name> & Co", *, latitude=41.9, longitude=12.5):
    """Supply dated labels and fixed manual points; never call a subject factory."""
    from kerykeion.schemas import models as m

    def point(name, absolute, sign, number, position, quality, element, emoji, kind="AstrologicalPoint"):
        return m.KerykeionPointModel.model_construct(
            name=name, abs_pos=absolute, sign=sign, sign_num=number, position=position,
            quality=quality, element=element, emoji=emoji, point_type=kind,
            house=None, retrograde=False, speed=1.0, declination=0.0,
        )

    cusps = (
        ("First_House", 120.0, "Leo", 4, "Fixed", "Fire", "♌"),
        ("Second_House", 150.0, "Vir", 5, "Mutable", "Earth", "♍"),
        ("Third_House", 180.0, "Lib", 6, "Cardinal", "Air", "♎"),
        ("Fourth_House", 210.0, "Sco", 7, "Fixed", "Water", "♏"),
        ("Fifth_House", 240.0, "Sag", 8, "Mutable", "Fire", "♐"),
        ("Sixth_House", 270.0, "Cap", 9, "Cardinal", "Earth", "♑"),
        ("Seventh_House", 300.0, "Aqu", 10, "Fixed", "Air", "♒"),
        ("Eighth_House", 330.0, "Pis", 11, "Mutable", "Water", "♓"),
        ("Ninth_House", 0.0, "Ari", 0, "Cardinal", "Fire", "♈"),
        ("Tenth_House", 30.0, "Tau", 1, "Fixed", "Earth", "♉"),
        ("Eleventh_House", 60.0, "Gem", 2, "Mutable", "Air", "♊"),
        ("Twelfth_House", 90.0, "Can", 3, "Cardinal", "Water", "♋"),
    )
    data = dict(
        name=name, city="Rome", nation="IT", lng=longitude, lat=latitude,
        tz_str="Europe/Rome", iso_formatted_local_datetime="2000-01-01T12:00:00+01:00",
        iso_formatted_utc_datetime="2000-01-01T11:00:00+00:00", julian_day=2451545.0,
        day_of_week="Saturday", year=2000, month=1, day=1, hour=12, minute=0,
        zodiac_type="Tropical", houses_system_identifier="P", houses_system_name="Placidus",
        perspective_type="Apparent Geocentric", is_diurnal=True,
        houses_names_list=[item[0] for item in cusps],
        active_points=["Sun", "Moon", "Mercury", "Venus", "Mars"],
        fixed_stars=[], active_midpoints=[], ephemeris_warnings=[], polar_house_fallbacks=[],
        coincident_house_cusps=[],
    )
    for key, absolute, sign, number, quality, element, emoji in cusps:
        data[key.lower()] = point(key, absolute, sign, number, 0.0, quality, element, emoji, "House")
    for key, absolute, sign, number, position, quality, element, emoji in (
        ("Sun", 280.0, "Cap", 9, 10.0, "Cardinal", "Earth", "♑"),
        ("Moon", 10.0, "Ari", 0, 10.0, "Cardinal", "Fire", "♈"),
        ("Mercury", 281.5, "Cap", 9, 11.5, "Cardinal", "Earth", "♑"),
        ("Venus", 300.0, "Aqu", 10, 0.0, "Fixed", "Air", "♒"),
        ("Mars", 100.0, "Can", 3, 10.0, "Cardinal", "Water", "♋"),
        ("Ascendant", 120.0, "Leo", 4, 0.0, "Fixed", "Fire", "♌"),
        ("Descendant", 300.0, "Aqu", 10, 0.0, "Fixed", "Air", "♒"),
        ("Medium_Coeli", 30.0, "Tau", 1, 0.0, "Fixed", "Earth", "♉"),
        ("Imum_Coeli", 210.0, "Sco", 7, 0.0, "Fixed", "Water", "♏"),
    ):
        data[key.lower()] = point(key, absolute, sign, number, position, quality, element, emoji)
    return m.AstrologicalSubjectModel.model_construct(**data)


def chart(dual=False):
    """Build canonical chart declarations with supplied fields, not an ephemeris."""
    from kerykeion.schemas import models as m
    fields = dict(
        chart_type="Synastry" if dual else "Natal", aspects=[],
        element_distribution=m.ElementDistributionModel(fire=2, earth=1, air=1, water=1,
            fire_percentage=40, earth_percentage=20, air_percentage=20, water_percentage=20),
        quality_distribution=m.QualityDistributionModel(cardinal=2, fixed=2, mutable=1,
            cardinal_percentage=40, fixed_percentage=40, mutable_percentage=20),
        active_points=["Sun", "Moon", "Mercury", "Venus", "Mars"], active_aspects=[],
    )
    if dual:
        fields.update(first_subject=subject(), second_subject=subject("Second <Name> & Co"))
        return m.DualChartDataModel.model_construct(**fields)
    fields["subject"] = subject()
    return m.SingleChartDataModel.model_construct(**fields)


def chart_kind(kind):
    """Retain each public wheel class using manually supplied subject geometry."""
    from kerykeion.schemas import models as m
    dual = kind in ("Synastry", "Transit", "Progression", "DualReturnChart")
    data = chart(dual)
    if kind == "Composite":
        first, second = subject(), subject("Second")
        owner = m.CompositeSubjectModel.model_construct(
            **first.__dict__, first_subject=first, second_subject=second,
            composite_chart_type="Midpoint",
        )
        return data.model_copy(update={"chart_type": kind, "subject": owner})
    if kind in ("SingleReturnChart", "DualReturnChart"):
        owner = m.PlanetReturnModel.model_construct(**subject().__dict__, return_type="Solar")
        return data.model_copy(update={"chart_type": kind, "second_subject" if dual else "subject": owner})
    return data.model_copy(update={"chart_type": kind})


def differential(test, file, *, snapshot="--snapshot", expected_differences=None):
    """Run one group in separate matched runtimes after immutable Source admission."""
    sys.path.insert(0, str(ROOT))
    from tools.run_python_tests import installed_native
    from tools.rust_core.differential import verify_source
    verify_source(SOURCE, SOURCE_REPOSITORY)
    admitted = installed_native()
    candidate = Path(admitted[1]["path"]).parent.parent if admitted is not None else ROOT / "python"
    outputs = []
    environment = dict(os.environ, PYTHONDONTWRITEBYTECODE="1", KERYKEION_BACKEND=real_backend())
    for interpreter, library in ((SOURCE_PYTHON, SOURCE), (Path(sys.executable), candidate)):
        result = subprocess.run([str(interpreter), "-I", "-B", str(file), snapshot, str(library)],
                                cwd=ROOT, env=environment, capture_output=True, text=True, timeout=180)
        test.assertEqual(result.returncode, 0, "group child failed: " + result.stderr)
        outputs.append(json.loads(result.stdout))
    verify_source(SOURCE, SOURCE_REPOSITORY)
    test.assertEqual(list(outputs[0]), list(outputs[1]))
    if callable(expected_differences):
        expected_differences = expected_differences(outputs[0])
    expected_differences = expected_differences or {}
    test.assertLessEqual(expected_differences.keys(), outputs[0].keys())
    for key in outputs[0]:
        with test.subTest(case=key):
            if key in expected_differences:
                test.assertEqual((outputs[0][key], outputs[1][key]), expected_differences[key])
            else:
                test.assertTrue(outputs[0][key] == outputs[1][key], "public group output differs")
