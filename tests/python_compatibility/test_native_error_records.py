"""Public ephemeris error fields and inheritance."""

import unittest

from kerykeion.ephemeris_backend import backend

CLASSES = {
    "Error", "ConfigurationError", "DataNotFoundError", "UnknownBodyError",
    "IllegalBodyError", "StarNotFoundError", "InputValidationError", "CoordinateError",
}


def namespace():
    """Use the actual installed public classes, not reconstructed declarations."""
    return {name: getattr(backend, name) for name in CLASSES}


class RecordTests(unittest.TestCase):
    def test_public_error_fields(self):
        ns = namespace()
        cases = (
            ("ConfigurationError", ("missing observer", "observer_location", "set_topo"),
             {"message": "missing observer", "missing_config": "observer_location", "suggestion": "set_topo"}),
            ("UnknownBodyError", ("bad body", 99999),
             {"body_id": 99999, "message": "bad body"}),
            ("StarNotFoundError", ("missing star", "unknown", "name"),
             {"message": "missing star", "star_id": "unknown", "search_type": "name"}),
            ("CoordinateError", ("bad latitude", "latitude", 91.0, -90.0, 90.0),
             {"message": "bad latitude", "coordinate_name": "latitude", "value": 91.0, "min_value": -90.0, "max_value": 90.0}),
        )
        for name, arguments, fields in cases:
            with self.subTest(name=name):
                error = ns[name](*arguments)
                for field, value in fields.items():
                    self.assertEqual(getattr(error, field), value, field)
                self.assertIsInstance(error, ns["Error"])

    def test_optional_fields_and_inherited_body_category(self):
        ns = namespace()
        for name, fields in (
            ("ConfigurationError", ("missing_config", "suggestion")),
            ("UnknownBodyError", ("body_id",)),
            ("StarNotFoundError", ("star_id", "search_type")),
            ("CoordinateError", ("coordinate_name", "value", "min_value", "max_value")),
        ):
            error = ns[name]("message")
            for field in fields:
                self.assertIsNone(getattr(error, field))
        identifier = ["caller identifier"]
        error = ns["IllegalBodyError"]("bad body", identifier)
        self.assertIs(error.body_id, identifier)
        self.assertIsInstance(error, ValueError)
        self.assertIsInstance(error, ns["UnknownBodyError"])


if __name__ == "__main__":
    unittest.main()
