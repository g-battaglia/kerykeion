"""Check that complete subject requests distinguish omission from explicit None."""

import inspect
import unittest

from kerykeion import AstrologicalSubjectFactory, _native


class SubjectRequestTests(unittest.TestCase):
    def requests(self):
        """Use the installed public defaults, not a second list of request keys."""
        factory = AstrologicalSubjectFactory
        for method, native, args in (
            (factory.from_birth_data, _native.subject_from_birth_data, ("Ada", 1990, 6, 15, 12, 30)),
            (factory.from_iso_utc_time, _native.subject_from_iso_typed, ("Ada", "1990-06-15T12:30:00Z")),
            (factory.from_current_time, _native.subject_from_current_typed, ("Ada",)),
        ):
            bound = inspect.signature(method).bind(
                *args, lat=0.0, lng=0.0, tz_str="Etc/UTC", online=False, calculate_lunar_phase=False
            )
            bound.apply_defaults()
            if "_lmt_offset_seconds" in bound.arguments:
                bound.arguments["lmt_offset_seconds"] = bound.arguments.pop("_lmt_offset_seconds")
            yield method, native, bound.arguments

    def test_complete_requests_accept_null_and_falsy_fields(self):
        for method, native, values in self.requests():
            with self.subTest(method=method.__name__):
                self.assertIsNone(values["sidereal_mode"])
                subject = native(**values)
                self.assertEqual(subject.name, "Ada")
                self.assertEqual((subject.lat, subject.lng), (0.0, 0.0))
                self.assertIsNone(subject.lunar_phase)

    def test_native_boundary_requires_every_forwarded_keyword(self):
        for method, native, values in self.requests():
            for key in values:
                with self.subTest(method=method.__name__, key=key):
                    incomplete = values.copy()
                    del incomplete[key]
                    with self.assertRaisesRegex(TypeError, f'Missing required keyword "{key}"'):
                        native(**incomplete)
            with self.subTest(method=method.__name__):
                with self.assertRaisesRegex(TypeError, 'Unexpected keyword "invalid"'):
                    native(**values, invalid=True)
                with self.assertRaises(TypeError):
                    native(**dict(values, active_points=42))
