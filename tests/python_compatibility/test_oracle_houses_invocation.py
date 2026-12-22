"""Original house invocation inputs against the selected pinned SDK."""

import unittest

from house_sdk_support import compare

BASE = [2451545.0, 41.9, 12.5]
INVOCATIONS = [
    (BASE, {}),
    ([], dict(zip(("tjdut", "lat", "lon"), BASE))),
    *[(BASE[:count], {}) for count in range(3)],
    (BASE + [{"kind": "bytes", "value": "P"}, 0, 0], {}),
    ([], {"bad": 0}),
    (BASE, {"tjdut": 2451545.0}),
    (BASE[:2], {"lon": 12.5}),
    (BASE[:2], {"bad": 12.5}),
    (BASE, {"hsys": {"kind": "bytes", "value": "P"}}),
    (BASE, {"hsys": 80}),
    (BASE, {"hsys": "P"}),
    (BASE, {"hsys": None}),
    (BASE, {"hsys": {"kind": "bytes", "value": "XX"}}),
    (BASE, {"hsys": {"kind": "bytes", "value": "g"}}),
    (BASE, {"iflag": 0}),
    (BASE, {"iflag": 8192}),
    (BASE, {"iflag": 512}),
    (BASE, {"hsys": {"kind": "bytes", "value": "I"}, "iflag": None}),
    (BASE, {"hsys": {"kind": "bytes", "value": "P"}, "iflag": 0}),
    (BASE, {"bad": 0}),
    ([None, 41.9, 12.5], {}),
    ([2451545.0, None, 12.5], {}),
    ([2451545.0, 41.9, None], {}),
    ([2451545.0, 41.9, 12.5, {"kind": "bytes", "value": "P"}, None], {}),
    *[
        (
            [day, 41.9, 12.5],
            {"hsys": {"kind": "bytes", "value": selector}, "iflag": None},
        )
        for day, selector in (
            (2451545.0, "i"),
            (2460111.0208333335, "I"),
            (2460111.0208333335, "i"),
        )
    ],
    (BASE, {"hsys": {"kind": "bytes", "value": "I"}, "iflag": {"kind": "and_once"}}),
]

class OracleHousesInvocationTests(unittest.TestCase):
    def test_selected_swiss_invocation(self):
        compare(self, "swisseph", "houses", INVOCATIONS)

    def test_original_leb_invocation(self):
        compare(self, "libephemeris", "houses", INVOCATIONS)


if __name__ == "__main__":
    unittest.main()
