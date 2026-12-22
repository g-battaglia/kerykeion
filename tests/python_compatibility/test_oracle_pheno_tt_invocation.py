"""Compare the complete original pheno invocation with its pinned SDK."""

import unittest

from pheno_invocation_sdk_support import compare

JD = 2451545.0
BASE = [2451545.0, 0]
INVOCATIONS = [
    (BASE, {}),
    (BASE + [2], {}),
    ([], {"tjdet": JD, "planet": 0}),
    ([], {}),
    ([JD], {}),
    (BASE + [2, 0], {}),
    ([], {"bad": 0}),
    (BASE, {"tjdet": JD}),
    (BASE, {"planet": 0}),
    (BASE + [2], {"flags": 2}),
    ([JD], {"planet": 0}),
    ([JD], {"bad": 0}),
    (BASE, {"bad": 0}),
    ([None, 0], {}),
    ([JD, None], {}),
    ([JD, 0.5], {}),
    (BASE, {"flags": None}),
    (BASE, {"flags": 0.5}),
    ([{"kind": "float_error"}, 0], {}),
    ([JD, {"kind": "index"}], {}),
    (BASE, {"flags": {"kind": "index"}}),
]

INVOCATIONS += [
    ([JD, 0.0], {}),
    ([None, 14], {"flags": None}),
    ([None, -1], {"flags": None}),
    ([None, None], {}),
    ([None, None], {"flags": None}),
    ([JD, None], {"flags": None}),
    ([None, 0.5], {}),
    ([None, 0], {"flags": None}),
    ([{"kind": "float_error"}, None], {}),
    (BASE, {"flags": 2**65}),
    ([None, 14.0], {"flags": None}),
    ([None, -1.0], {"flags": None}),
]


class OraclePhenoTtInvocationTests(unittest.TestCase):
    def test_selected_swiss_invocation(self):
        compare(self, "swisseph", "pheno", INVOCATIONS)

    def test_original_leb_invocation(self):
        compare(self, "libephemeris", "pheno", INVOCATIONS)


if __name__ == "__main__":
    unittest.main()
