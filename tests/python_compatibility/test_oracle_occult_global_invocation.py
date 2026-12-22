"""Complete lun_occult_when_glob invocation against the selected pinned SDK."""

import unittest

from occult_oracle_support import OccultInvocationOracle

DAY = 2460310.5
CASES = [
    ([], {}), ([], {'bad': 0}), ([DAY, 0], {'tjdut': DAY}),
    ([DAY, 0, 2, 0, False, 0], {}), ([DAY, 0], {'bad': 0}),
    ([], {'flags': 2}), ([], {'body': 0}), ([DAY], {}),
    ([], {'tjdut': DAY, 'body': 0, 'bad': 0}),
    ([None, 0], {'backwards': 32768}),
    (['date', 0], {'backwards': 32768}),
    ([[], 0], {'backwards': 32768}),
    ([None, None, None], {}), ([DAY, None], {'backwards': 32768}),
    ([DAY, 3.5], {'backwards': 32768}), ([DAY, []], {'backwards': 32768}),
    ([DAY, {'kind': 'callback'}], {'backwards': 32768}),
    ([DAY, 0], {'flags': None}), ([DAY, 0], {'flags': 'flags'}),
    ([DAY, 0], {'flags': 2.5}), ([DAY, 0], {'flags': 2**65, 'ecltype': 17}),
    ([DAY, 0], {'flags': 2**31, 'ecltype': 17}),
    ([{'kind': 'callback'}, 0], {'bad': 0}),
    ([DAY, None], {'flags': {'kind': 'callback'}, 'bad': 0}),
    ([DAY, None], {'bad': 0}), ([DAY, 1], {'bad': 0}),
    ([{'kind': 'callback'}, 0], {}),
    ([DAY, 0], {'flags': {'kind': 'callback'}}),
    ([DAY, 0, 2], {'flags': None}), ([DAY, 0], {'body': None}),
    ([DAY, 0], {'tjdut': None}), ([DAY], {'flags': None}),
    ([DAY, 1], {'flags': None}), ([DAY, 3], {'ecltype': None}),
    ([DAY, 3], {'ecltype': {'kind': 'callback'}}),
    ([DAY, 3], {'backwards': None}),
    ([DAY, 3], {'backwards': {'kind': 'callback'}}),
    ([DAY, 3], {'ecltype': 17}),
    ([], {'tjdut': DAY, 'body': 3, 'flags': 2, 'backwards': 32768}),
    ([DAY, 3], {'flags': 4, 'backwards': 32768}),
    ([DAY, 3], {'flags': 2, 'backwards': 32769}),
    ([DAY, 0], {'flags': 2, 'backwards': 32768}),
    ([DAY, 3], {'flags': 1, 'backwards': 32768}),
]


class OracleOccultGlobalInvocationTests(OccultInvocationOracle, unittest.TestCase):
    operation = 'lun_occult_when_glob'
    label = 'global occultation'

    def test_selected_leb_invocation(self):
        self.compare_cases('libephemeris', CASES)

    def test_selected_swiss_invocation(self):
        self.compare_cases('swisseph', CASES)


if __name__ == '__main__':
    unittest.main()
