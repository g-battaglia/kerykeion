"""Compare the public raw Lib eclipse buffers against the same-profile pinned SDK."""
import json
import os
from pathlib import Path
import subprocess
import unittest

from compatibility_paths import EPHE_DIR, SOURCE_PYTHON, real_backend
from kerykeion.ephemeris_backend import backend
from test_public_eclipse_extensions_contract import SDK_WORKER
from test_public_native_geometry_default import exact_words


SEED = 2460310.5
SITE = (12.5, 41.9, 0.0)
REQUESTS = [
    ("sol_eclipse_when_glob", (SEED, 2, 0, False)),
    ("sol_eclipse_when_glob", (SEED, 2, 4, True)),
    ("lun_eclipse_when", (SEED, 2, 84, False)),
    ("lun_eclipse_when", (SEED, 2, 64, True)),
    ("sol_eclipse_where", (2460409.28, 2)),
    ("sol_eclipse_where", (SEED, 2)),
    ("sol_eclipse_how", (2460409.28, (-96.797, 32.7767, 0.0), 2)),
    ("sol_eclipse_how", (SEED, SITE, 2)),
    ("lun_eclipse_how", (2460394.5, SITE, 2)),
    ("lun_eclipse_how", (SEED, SITE, 2)),
]
REQUESTS += [
    (operation, (SEED, site, 2, backwards))
    for operation in ("sol_eclipse_when_loc", "lun_eclipse_when_loc")
    for site in (SITE, (12.5, 41.9, 1250.0))
    for backwards in (False, True)
]


@unittest.skipUnless(real_backend() == "libephemeris", "Lib SDK raw contract")
class PublicRawLibEclipsesContractTests(unittest.TestCase):
    def test_complete_raw_result_words_match_same_profile_sdk(self):
        image = Path(os.environ["KERYKEION_LEB_FILE"]).resolve(strict=True)
        backend.ephe.select_leb(image)
        native_sha256 = os.environ["KERYKEION_TEST_SDK_NATIVE_SHA256"]
        result = subprocess.run(
            [str(SOURCE_PYTHON), "-I", "-B", "-c", SDK_WORKER,
             native_sha256, EPHE_DIR, json.dumps(REQUESTS), str(image)],
            capture_output=True, text=True, timeout=240,
        )
        self.assertEqual(result.returncode, 0, "identified raw eclipse SDK worker failed")
        for (name, args), expected in zip(REQUESTS, json.loads(result.stdout), strict=True):
            with self.subTest(operation=name, request=args):
                self.assertTrue(exact_words(getattr(backend.ephe, name)(*args)) == expected,
                                "selected-SDK raw eclipse result words differ")
