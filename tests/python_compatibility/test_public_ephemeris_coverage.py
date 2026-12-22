"""Public coverage preserves the backend result and releases the shared lock."""

import unittest
from unittest.mock import patch

from kerykeion.ephemeris_backend import backend, coverage


class EphemerisCoverageTests(unittest.TestCase):
    def test_selected_backend_owns_coverage(self):
        if backend.BACKEND_NAME == "swisseph":
            with self.assertRaises(AttributeError):
                coverage.get_body_coverage(0, 2451545.0)
        else:
            expected = backend.ephe.get_body_coverage(0, 2451545.0)
            self.assertEqual(coverage.get_body_coverage(0, 2451545.0), expected)
        self.assertIsNone(coverage.clear_coverage_cache())

    def test_custom_coverage_callback_uses_shared_scope_and_preserves_errors(self):
        calls = []
        record = object()
        marker = ValueError("coverage unavailable")

        class Lock:
            def __enter__(self):
                calls.append("acquire")

            def __exit__(self, _type, error, _traceback):
                calls.append(("release", error))

        class Provider:
            def get_body_coverage(self, body_id, jd):
                calls.append((body_id, jd))
                if body_id == 15:
                    raise marker
                return record

        with patch.object(coverage, "EPHEMERIS_LOCK", Lock()), patch.object(coverage, "ephe", Provider()):
            self.assertIs(coverage.get_body_coverage(0, 2451545.0), record)
            with self.assertRaises(ValueError) as caught:
                coverage.get_body_coverage(15, 2451545.0)
        self.assertIs(caught.exception, marker)
        self.assertEqual(calls, [
            "acquire", (0, 2451545.0), ("release", None),
            "acquire", (15, 2451545.0), ("release", marker),
        ])
