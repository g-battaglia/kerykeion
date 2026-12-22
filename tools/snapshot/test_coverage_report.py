"""Verify exclusions do not hide deterministic public coverage gaps."""

import unittest

from coverage_report import partition_unreached


class CoverageReportTests(unittest.TestCase):
    def test_only_named_live_time_and_network_targets_are_excluded(self):
        names = [
            "kerykeion.AstrologicalSubjectFactory.from_current_time",
            "kerykeion.astrological_subject.factory.AstrologicalSubjectFactory.from_current_time",
            "kerykeion.geonames.FetchGeonames.get_timezone_for_coordinates",
            "kerykeion.swisseph_setup.download_swisseph_data",
            "kerykeion.AstrologicalSubjectFactory.from_birth_data",
            "kerykeion.planetary_returns.factory.PlanetaryReturnFactory.next_return_from_year",
        ]
        remaining, excluded = partition_unreached(names)
        self.assertEqual(remaining, names[4:])
        self.assertEqual([name for name, _ in excluded], names[:4])
        self.assertTrue(all(reason for _, reason in excluded))
