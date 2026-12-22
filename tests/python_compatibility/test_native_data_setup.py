"""Public typed setup routes and original console failure transport."""
import io
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

from kerykeion import _native
from kerykeion.swisseph_setup import download

FILES = ("seas_18.se1", "semo_18.se1", "sepl_18.se1", "sefstars.txt")


class DataSetupEssentials(unittest.TestCase):
    def test_both_public_bodies_enter_native(self):
        for entry, function, args in (
            ("data_setup_download", download.download_swisseph_data, (Path("unused"),)),
            ("data_setup_main", download.main, ()),
        ):
            with self.subTest(entry=entry), patch.object(_native, entry, side_effect=RuntimeError("native path")):
                with self.assertRaisesRegex(RuntimeError, "native path"):
                    function(*args)

    def test_original_output_error_escapes_without_reconstruction(self):
        failure = RuntimeError("setup output unavailable")
        class Writer(io.StringIO):
            def write(self, text):
                raise failure
        with tempfile.TemporaryDirectory() as directory:
            target = Path(directory)
            for name in FILES:
                (target / name).write_bytes(b"fixture")
            with patch.object(download.sys, "stdout", Writer()):
                with self.assertRaises(RuntimeError) as caught:
                    download.download_swisseph_data(target, skip_asteroids=True)
            self.assertIs(caught.exception, failure)

    def test_original_input_error_escapes_without_download(self):
        failure = RuntimeError("setup input unavailable")
        class Reader(io.StringIO):
            def readline(self, *args):
                raise failure
        with tempfile.TemporaryDirectory() as directory:
            target = Path(directory) / "uncreated"
            with patch.object(download.sys, "argv", ["setup", "--target", str(target)]), \
                    patch.object(download.sys, "stdin", Reader()), \
                    patch.object(download.sys, "stdout", io.StringIO()):
                with self.assertRaises(RuntimeError) as caught:
                    download.main()
            self.assertIs(caught.exception, failure)
            self.assertFalse(target.exists())


if __name__ == "__main__":
    unittest.main()
