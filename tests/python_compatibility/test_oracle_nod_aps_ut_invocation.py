"""Original nod_aps_ut invocations against the admitted native SDK."""
import unittest

import nod_aps_sdk_support as sdk


JD = 2451545.0
BASE = [2451545.0, 1]
FULL = BASE + [1, 258]
NAMES = ("tjdut", "planet", "method", "flags")
INVOCATIONS = [
    (BASE, {}),
    (FULL, {}),
    ([], dict(zip(NAMES, FULL))),
    ([], {}),
    ([JD], {}),
    (FULL + [0], {}),
    ([], {"bad": 0}),
    *[(FULL, {name: value}) for name, value in zip(NAMES, FULL)],
    ([JD], {"planet": 1}),
    ([JD], {"bad": 0}),
    (BASE, {"bad": 0}),
    ([None, 1], {}),
    ([JD, None], {}),
    ([JD, 0.5], {}),
    (BASE, {"method": None}),
    (BASE, {"method": 0.5}),
    (BASE, {"flags": None}),
    (BASE, {"flags": 0.5}),
    ([{"kind": "float_error"}, 1], {}),
    ([None, None, None, None], {}),
    ([JD, None, None, None], {}),
    ([JD, 0.5, None, None], {}),
    ([JD, 1, None, None], {}),
    ([None, 1], {"flags": None}),
    ([JD, None], {"method": None}),
    ([JD, 1.0], {}),
    (BASE, {"method": 2**40 + 1}),
    (BASE, {"method": -(2**40) + 1}),
    (BASE, {"flags": 2**65}),
]


class OracleNodApsUtInvocationTests(unittest.TestCase):
    @unittest.skipUnless(sdk.SWISS_AVAILABLE, "requires the admitted Swiss SDK")
    def test_selected_swiss_invocation(self):
        sdk.compare(self, "nod_aps_ut", INVOCATIONS)

    @unittest.skipUnless(sdk.LIB_AVAILABLE, "requires the admitted LibEphemeris SDK")
    def test_original_leb_invocation(self):
        sdk.compare(self, "nod_aps_ut", INVOCATIONS)


if __name__ == "__main__":
    unittest.main()
