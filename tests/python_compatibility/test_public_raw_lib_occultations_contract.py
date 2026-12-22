"""Compare complete public Lib occultation results with the pinned SDK."""
import json
import os
from pathlib import Path
import subprocess
import sys
import unittest

from compatibility_paths import SOURCE_PYTHON, real_backend, select_real_backend
from kerykeion.ephemeris_backend import backend
from test_public_eclipse_extensions_contract import SDK_WORKER
from test_public_native_geometry_default import exact_words
from utc_sdk_support import DATA


SEED = 2460310.5
SITE = (12.5, 41.9, 1250.0)
REQUESTS = [
    ("lun_occult_when_glob", (SEED, 3, 2, 0, False)),
    ("lun_occult_when_loc", (2460390.0, 0, (-96.797, 32.7767, 0.0), 2, False)),
    ("lun_occult_where", (2460409.28,)),
]
for target in (3, 5, "Regulus"):
    REQUESTS.append(("lun_occult_where", (SEED, target, 2)))
    for direction in (32768, 32769):
        REQUESTS.extend((
            ("lun_occult_when_glob", (SEED, target, 2, 0, direction)),
            ("lun_occult_when_loc", (SEED, target, SITE, 2, direction)),
        ))


@unittest.skipUnless(real_backend() == "libephemeris", "Lib SDK raw contract")
class PublicRawLibOccultationsContractTests(unittest.TestCase):
    def setUp(self):
        select_real_backend(backend.ephe)
        self.addCleanup(backend.ephe.reopen)

    def test_complete_raw_result_words_match_same_profile_sdk(self):
        sdk_digest = os.environ["KERYKEION_TEST_SDK_NATIVE_SHA256"]
        directory = Path(os.environ.get("KERYKEION_TEST_LEB_DIRECTORY", str(DATA.parent)))
        result = subprocess.run(
            [str(SOURCE_PYTHON), "-I", "-B", "-c", SDK_WORKER,
             sdk_digest, str(directory.parent), json.dumps(REQUESTS)],
            capture_output=True, text=True, timeout=240,
        )
        self.assertEqual(result.returncode, 0, "identified occultation SDK worker failed")
        expected_results = json.loads(result.stdout)
        for (name, args), expected in zip(REQUESTS, expected_results, strict=True):
            with self.subTest(operation=name, request=args):
                self.assertTrue(exact_words(getattr(backend.ephe, name)(*args)) == expected,
                                "selected-SDK occultation result words differ")

    def test_catalog_failure_keeps_query_and_open_owner(self):
        ephe = backend.ephe
        baseline = ephe.lun_occult_when_glob(SEED, 3, backwards=32768)
        query = "missing_star_unsupported"
        for name, args in (
            ("lun_occult_when_glob", (SEED, query, 2, 0, 32768)),
            ("lun_occult_when_loc", (SEED, query, SITE, 2, 32768)),
            ("lun_occult_where", (SEED, query, 2)),
        ):
            with self.subTest(operation=name):
                with self.assertRaises(backend.StarNotFoundError) as caught:
                    getattr(ephe, name)(*args)
                self.assertEqual(caught.exception.star_id, query)
                self.assertEqual(ephe.lun_occult_when_glob(SEED, 3, backwards=32768), baseline)

    def test_close_and_reopen_keep_the_same_occultation_owner(self):
        ephe = backend.ephe
        ephe.close()
        ephe.reopen()
        unopened = ephe.data_identity()
        baseline = ephe.lun_occult_where(SEED, 3)
        acquired = ephe.data_identity()
        ephe.close()
        with self.assertRaises(backend.EpheSessionClosedError):
            ephe.lun_occult_where(SEED, 3)
        ephe.reopen()
        self.assertEqual(ephe.data_identity(), unopened)
        self.assertEqual(ephe.lun_occult_where(SEED, 3), baseline)
        self.assertEqual(ephe.data_identity(), acquired)

    def test_chart_scope_and_reopen_keep_explicit_leb_selection(self):
        # Use the same installed package in a separate process so the explicit
        # selection cannot replace the other methods' native discovery owner.
        directory = os.environ.get("KERYKEION_TEST_LEB_DIRECTORY", str(DATA.parent))
        result = subprocess.run(
            [sys.executable, "-I", "-B", "-c", """
from pathlib import Path
import struct
import sys

from kerykeion.ephemeris_backend import backend

ephe = backend.ephe
directory = Path(sys.argv[1])
seed = float(sys.argv[2])

def result_words():
    status, times = ephe.lun_occult_when_glob(seed, 3, backwards=32768)
    return status, struct.pack(">10d", *times)

for grouped in (False, True):
    if grouped:
        ephe.select_leb_directory(directory, "base")
    else:
        ephe.select_leb(directory / "base_core.leb2")
    inventory = ephe.get_leb_inventory()
    assert inventory["ready"] and len(inventory["files"]) == (4 if grouped else 1)
    expected = result_words()
    identity = ephe.data_identity()
    assert identity["data_path"] == str(directory if grouped else directory / "base_core.leb2")
    with backend.ephemeris_session(zodiac_type="Sidereal", sidereal_mode="LAHIRI",
                                   perspective_type="Topocentric", topo=(80, -20, 100)):
        assert result_words() == expected
    assert ephe.data_identity() == identity
    ephe.close()
    try:
        result_words()
    except backend.EpheSessionClosedError:
        pass
    else:
        raise AssertionError("closed owner served an occultation")
    ephe.reopen()
    assert ephe.data_identity() == identity
    assert ephe.get_leb_inventory() == inventory
    assert result_words() == expected
""", directory, str(SEED)],
            capture_output=True, text=True, timeout=90,
        )
        self.assertEqual(result.returncode, 0, result.stderr)
