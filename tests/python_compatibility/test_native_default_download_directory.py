"""The public OS-derived download directory remains a string and shared alias."""
import os
import unittest
from kerykeion.settings.config_constants import DEFAULT_SWEPH_DOWNLOAD_DIR


class DefaultDirectoryTests(unittest.TestCase):
    def test_public_value_matches_native_host_home_and_package_aliases(self):
        from kerykeion import swisseph_setup
        from kerykeion.ephemeris_backend import DEFAULT_SWEPH_DOWNLOAD_DIR as backend_default
        self.assertIsInstance(DEFAULT_SWEPH_DOWNLOAD_DIR,str)
        self.assertEqual(DEFAULT_SWEPH_DOWNLOAD_DIR,os.path.join(os.path.expanduser('~'),'.kerykeion','sweph'))
        self.assertIs(swisseph_setup.DEFAULT_SWEPH_DOWNLOAD_DIR,DEFAULT_SWEPH_DOWNLOAD_DIR)
        self.assertIs(backend_default,DEFAULT_SWEPH_DOWNLOAD_DIR)


if __name__=='__main__':unittest.main()
