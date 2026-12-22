"""Check snapshot selection against older public package surfaces."""

import json
import sys
import unittest
from types import ModuleType, SimpleNamespace
from unittest.mock import patch

from cases import utilities


class UtilityCaseTests(unittest.TestCase):
    def test_calendar_can_run_without_the_optional_star_export(self):
        package = ModuleType("kerykeion")
        package.__path__ = []
        package.dignities = ModuleType("kerykeion.dignities")
        package.utilities = ModuleType("kerykeion.utilities")
        stars = ModuleType("kerykeion.fixed_stars")
        backend_package = ModuleType("kerykeion.ephemeris_backend")
        backend_package.__path__ = []
        backend = ModuleType("kerykeion.ephemeris_backend.backend")
        backend.BACKEND_NAME = "swisseph"

        def julday(year, month, day, hour):
            """Convert the fixed test date to a Julian day."""
            self.assertEqual((year, month, day, hour), (2000, 1, 1, 12.0))
            return 2451545.0

        # The oracle exposes an instance callable without a class declaration.
        backend.ephe = SimpleNamespace(julday=julday)
        modules = {module.__name__: module for module in (package, stars, backend_package, backend)}
        with patch.dict(sys.modules, modules):
            cases = {case.id: case for case in utilities(package, None, None)}
            calendar = json.loads(cases["utility/backend-calendar"].call()["model.json"])
            self.assertEqual(calendar["j2000"], 2451545.0)
            self.assertEqual(calendar["instance_julday"]["signature"], "(year, month, day, hour)")
            self.assertIsNone(calendar["class_julday"])
            with self.assertRaises(ImportError):
                cases["utility/fixed-star-lookup"].call()
