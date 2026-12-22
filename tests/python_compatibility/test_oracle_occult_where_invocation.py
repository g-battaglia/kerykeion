"""Complete lun_occult_where invocation against the selected pinned SDK."""

import unittest

from occult_oracle_support import OccultInvocationOracle

DAY = 2451545.0
CASES = [
    ([], {}), ([], {'bad': 0}), ([DAY], {'tjdut': DAY}),
    ([DAY, 0, 2, 0], {}), ([DAY], {'bad': 0}),
    ([], {'flags': 2}), ([], {'body': 0}), ([DAY], {}),
    ([], {'tjdut': DAY, 'body': 0, 'bad': 0}),
    ([None, 0], {}), (['date', 0], {}), ([[], 0], {}),
    ([None, None, None], {}),
    ([DAY, None], {}), ([DAY, 2.5], {}), ([DAY, []], {}),
    ([DAY, {'kind': 'callback'}], {}),
    ([DAY, 0], {'flags': None}), ([DAY, 0], {'flags': 'flags'}),
    ([DAY, 0], {'flags': 2.5}), ([DAY, 0], {'flags': 2**65}),
    ([DAY, 0], {'flags': 2**31}),
    ([{'kind': 'callback'}, 0], {'bad': 0}),
    ([DAY, None], {'flags': {'kind': 'callback'}, 'bad': 0}),
    ([DAY, None], {'bad': 0}), ([DAY, 1], {'bad': 0}),
    ([{'kind': 'callback'}, 0], {}),
    ([DAY, 0], {'flags': {'kind': 'callback'}}),
    ([DAY, 0, 2], {'flags': None}), ([DAY, 0], {'body': None}),
    ([DAY, 0], {'tjdut': None}),
    ([DAY], {'flags': None}),
    ([DAY, 1], {}), ([DAY, -1], {}),
    ([], {'tjdut': DAY, 'body': 0, 'flags': 2}),
    ([DAY, 0], {}), ([DAY, 0], {'flags': 4}),
    ([2460310.5, 3], {'flags': 2}),
]


class OracleOccultWhereInvocationTests(OccultInvocationOracle, unittest.TestCase):
    operation = 'lun_occult_where'
    label = 'occultation geography'

    def test_selected_leb_invocation(self):
        self.compare_cases('libephemeris', CASES)

    def test_selected_swiss_invocation(self):
        self.compare_cases('swisseph', CASES)


if __name__ == '__main__':
    unittest.main()
