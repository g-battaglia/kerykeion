"""Complete public solar models from a global search."""

import unittest

from eclipse_factory_oracle_support import compare_factory


class OracleSolarFactoryTests(unittest.TestCase):
    def test_complete_tropical_and_sidereal_models(self):
        compare_factory(self, 'global', 'solar_eclipses')


if __name__ == '__main__':
    unittest.main()
