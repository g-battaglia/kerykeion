"""Node output projection retains the public point producer's exact contract."""

import unittest

from kerykeion.planetary_nodes.factory import PlanetaryNodesFactory
from kerykeion.schemas.models import KerykeionPointModel
from kerykeion.utilities.core import get_kerykeion_point_from_degree
from tests.python_compatibility.test_differential_planetary_events import (
    PlanetaryEphe,
    planetary_provider,
)


POINT_FIELDS = {
    "name", "quality", "element", "sign", "sign_num", "position", "abs_pos",
    "emoji", "point_type", "speed", "declination", "magnitude", "ecliptic_latitude",
}


class NativeNodePointProjectionTests(unittest.TestCase):
    def test_points_retain_literal_fields_and_independent_public_projection(self):
        # The existing synthetic provider exercises application-only projection;
        # no astronomy values or saved reference vectors are introduced here.
        for method in ("mean", "osculating"):
            provider = PlanetaryEphe()
            with planetary_provider(provider):
                result = PlanetaryNodesFactory.from_julian_day(
                    2451545.0, method=method, planets=["Mars", "Moon", "Mars"],
                )
            self.assertEqual([row.planet_name for row in result.nodes], ["Moon", "Mars"])
            self.assertEqual(provider.cleaned, 1)
            self.assertEqual(result.model_fields_set, {"iso_datetime", "julian_day", "method", "nodes"})
            for row in result.nodes:
                self.assertEqual(row.model_fields_set, {
                    "planet_name", "ascending_node", "descending_node", "perihelion",
                    "aphelion", "periapsis", "apoapsis", "apsis_kind",
                })
                self.assertIs(row.periapsis, row.perihelion)
                self.assertIs(row.apoapsis, row.aphelion)
                for name in ("ascending_node", "descending_node", "periapsis", "apoapsis"):
                    with self.subTest(method=method, planet=row.planet_name, point=name):
                        point = getattr(row, name)
                        # This existing public helper follows its independent
                        # canonical point-construction boundary, not Nodes'
                        # private output converter. Comparisons remain in RAM.
                        reference = get_kerykeion_point_from_degree(
                            point.abs_pos, row.planet_name, "AstrologicalPoint",
                        )
                        self.assertIs(type(point), KerykeionPointModel)
                        self.assertIs(type(reference), KerykeionPointModel)
                        self.assertEqual(point.model_fields_set, POINT_FIELDS)
                        self.assertEqual(reference.model_fields_set, POINT_FIELDS)
                        for operand in ("speed", "declination", "magnitude", "ecliptic_latitude"):
                            self.assertIsNone(getattr(point, operand))
                        self.assertTrue(
                            point.model_dump(mode="python") == reference.model_dump(mode="python"),
                            "node point differs from the public point projection",
                        )
                        self.assertTrue(
                            point.model_dump_json() == reference.model_dump_json(),
                            "node point JSON differs from the public point projection",
                        )
                        self.assertTrue(
                            point.model_dump_json(exclude_unset=True)
                            == reference.model_dump_json(exclude_unset=True),
                            "node point explicit-field JSON differs from the public point projection",
                        )
                # Both aliases must remain one mutable public model.
                row.periapsis.name = "updated apsis"
                self.assertEqual(row.perihelion.name, "updated apsis")


if __name__ == "__main__":
    unittest.main()
