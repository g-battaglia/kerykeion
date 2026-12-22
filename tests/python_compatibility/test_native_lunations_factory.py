"""Typed Lunations public routes and canonical construction contracts."""

import inspect
import unittest
from unittest.mock import patch

from kerykeion import LunationFinderFactory, _native
from kerykeion.lunations.factory import LunationModel, LunationsCollectionModel
from kerykeion.schemas.models import KerykeionPointModel


class NativeLunationFactoryTests(unittest.TestCase):
    def test_public_methods_use_distinct_typed_entries(self):
        for name, args in [("from_iso_range", ("2000-01-01", "2000-02-01")),
                           ("from_julian_day", (2451544.5, 2451575.5))]:
            marker = object()
            with self.subTest(name=name), patch.object(_native, "lunations_" + name, return_value=marker) as call:
                self.assertIs(getattr(LunationFinderFactory, name)(*args), marker)
                actual = call.call_args.kwargs
                self.assertEqual((actual["start"], actual["end"], actual["phases"], actual["zodiac"], actual["mode"]),
                                 (*args, None, "Tropical", None))
                self.assertIs(actual["event_class"], LunationModel)
                self.assertIs(actual["collection_class"], LunationsCollectionModel)

    def test_declared_model_fields_defaults_and_mutability(self):
        self.assertEqual(list(LunationModel.model_fields), ["phase", "julian_day", "iso_utc", "sun", "moon"])
        self.assertEqual(list(LunationsCollectionModel.model_fields), ["start_jd", "end_jd", "lunations"])
        point = KerykeionPointModel(name="Sun", quality="Cardinal", element="Fire", sign="Ari",
                                   sign_num=0, position=0.0, abs_pos=0.0, emoji="♈", point_type="AstrologicalPoint")
        event = LunationModel(phase="new", julian_day=2451544.5, iso_utc="2000-01-01T00:00:00Z", sun=point, moon=point)
        value = LunationsCollectionModel(start_jd=2451544.5, end_jd=2451575.5, lunations=[event])
        value.lunations[0].phase = "recorded"
        self.assertEqual(value.lunations[0].phase, "recorded")
        for method in (LunationFinderFactory.from_iso_range, LunationFinderFactory.from_julian_day):
            parameters = inspect.signature(method).parameters
            self.assertIsNone(parameters["phases"].default)
            self.assertEqual(parameters["zodiac_type"].default, "Tropical")
            self.assertIsNone(parameters["sidereal_mode"].default)


if __name__ == "__main__":
    unittest.main()
