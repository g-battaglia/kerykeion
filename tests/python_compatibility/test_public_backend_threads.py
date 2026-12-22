"""Installed serialized shared-backend thread regressions.

The configured reads use the installed native owner. A worker attempts a read
while another thread owns a USER/Topocentric session. The completed result
must match the default frame after the session closes. Same-thread inheritance
and explicit overrides are checked against results computed in the same process.

The native cases exercise main -> worker -> main identity, subject and
close/reset/reopen handoffs. LEB cases require an explicit ``--leb-file``;
without it they skip, and a supplied unusable file fails rather than selecting
another engine. Subject projections are compared only in memory, with no
astronomical vectors or residuals printed or saved on comparison failure.

These native tests require a GIL-enabled CPython runtime. Native calls retain
the GIL for ordinary calculation. Contended session acquisition releases it
while waiting. The checks exercise the shared Python facade on GIL-enabled
CPython with the installed native engines. Run in an isolated
environment containing the experimental wheel, for example::

    python test_public_backend_threads.py --leb-file /path/to/core.leb2 -v
"""

import argparse
from concurrent.futures import ThreadPoolExecutor
import importlib.abc
import os
from pathlib import Path
import sys
from threading import Event
import unittest


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    """Reject Python astronomy imports instead of permitting a hidden fallback."""

    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(f"forbidden Python engine import: {fullname}")
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
from kerykeion import AstrologicalSubjectFactory  # noqa: E402
from kerykeion import _native  # noqa: E402
from kerykeion.ephemeris_backend import backend  # noqa: E402
from kerykeion.schemas import KerykeionException  # noqa: E402
from kerykeion.schemas.models import AstrologicalSubjectModel  # noqa: E402
from failures import expect_public_failure  # noqa: E402

LEB_FILE = os.environ.get("KERYKEION_LEB_FILE")
if LEB_FILE:
    LEB_FILE = str(Path(LEB_FILE).resolve(strict=True))
THREAD_TIMEOUT = 30.0
GIL_ENABLED = getattr(sys, "_is_gil_enabled", lambda: True)()
SWISS_AVAILABLE = hasattr(_native, "native_swiss_version")

# Inputs are arbitrary dispatch probes, not astronomical reference vectors.
OPERATIONS = (
    ("houses_ring", (2451545.0, 41.9, 12.5)),
    ("calc_ut", (2451545.0, 1)),
    ("star", (2451545.0, "Regulus")),
    ("solar_crossing", (2451545.0, 90.0)),
    ("lunar_crossing", (2451545.0, 90.0)),
    ("heliocentric_crossing", (2451545.0, 4, 90.0)),
)
SESSION_CONFIG = dict(
    zodiac_type="Sidereal",
    sidereal_mode="USER",
    custom_ayanamsa_t0=2451545.0,
    custom_ayanamsa_ayan_t0=30.0,
    perspective_type="Topocentric",
    topo=(12.5, 41.9, 100.0),
)



def birth_input():
    """Complete offline CE input: no ambient clock, network or timezone defaults."""
    return dict(
        name="Thread contract", year=2023, month=6, day=15, hour=14, minute=30,
        lng=12.5, lat=41.9, tz_str="Europe/Rome", online=False,
        active_points=["Sun", "Moon"],
    )


def check_waiting_reads(test, operations, options):
    """Keep the complete result in memory while checking the session handoff."""
    for method, args in operations:
        with test.subTest(method=method):
            read = getattr(backend.ephe, method)
            default = read(*args)
            started = Event()
            finished = Event()

            def worker():
                started.set()
                try:
                    return read(*args)
                finally:
                    finished.set()

            with ThreadPoolExecutor(max_workers=1) as pool:
                with backend.ephemeris_session(**options):
                    test.assertTrue(read(*args) != default, "session must change the result")
                    future = pool.submit(worker)
                    test.assertTrue(started.wait(THREAD_TIMEOUT))
                    test.assertFalse(finished.wait(0.1), "worker read used an open session")
                test.assertTrue(future.result(timeout=THREAD_TIMEOUT) == default,
                                "worker read inherited another thread's configuration")
            test.assertIsNone(backend.ephe.current_config)


@unittest.skipUnless(SWISS_AVAILABLE, "requires installed native Swiss support")
class SharedConfigurationThreadTests(unittest.TestCase):
    """Exercise configured and raw reads on the actual Swiss owner."""

    def setUp(self):
        backend.ephe.select_analytical()
        self.swiss_path = os.environ.get("SWISSEPH_EPHE_DIR", backend.EPHE_DATA_PATH)
        backend.ephe.set_ephe_path(self.swiss_path)

    def tearDown(self):
        backend.ephe.select_analytical()

    def test_waiting_calls_do_not_inherit_another_threads_configuration(self):
        check_waiting_reads(self, OPERATIONS, SESSION_CONFIG)

    def test_raw_reads_wait_before_capturing_sidereal_mode(self):
        backend.ephe.select_swiss()
        backend.ephe.set_ephe_path(self.swiss_path)
        day = 2451545.0
        flags = backend.ephe.FLG_SWIEPH | backend.ephe.FLG_SPEED | backend.ephe.FLG_SIDEREAL
        operations = (
            ("calc", (day, 4, flags)),
            ("calc_pctr", (day, 4, 5, flags)),
            ("get_ayanamsa", (day,)),
            ("get_ayanamsa_ex_ut", (day, flags)),
            ("fixstar2_ut", ("Spica", day, flags)),
            ("star", (day, "Regulus")),
            ("houses_ex2", (day, 41.9, 12.5, b"P", backend.ephe.FLG_SIDEREAL)),
            ("solcross_ut", (90.0, day, flags)),
        )
        options = dict(zodiac_type="Sidereal", sidereal_mode="USER",
                       custom_ayanamsa_t0=day, custom_ayanamsa_ayan_t0=30.0)
        check_waiting_reads(self, operations, options)

    def test_same_thread_defaults_inheritance_and_overrides_are_preserved(self):
        for method, args in OPERATIONS:
            with self.subTest(method=method):
                read = getattr(backend.ephe, method)
                explicit = dict(zodiac_type="Tropical", sidereal_mode="LAHIRI",
                                perspective_type="True Geocentric")
                if method != "star":
                    explicit["topo"] = (0.0, 0.0, 0.0)
                default = read(*args)
                override = read(*args, **explicit)
                with backend.ephemeris_session(**SESSION_CONFIG):
                    active = read(*args)
                    self.assertTrue(active != default, "configured read ignored the active session")
                    self.assertTrue(read(*args, **explicit) == override, "explicit frame was not applied")
                    self.assertTrue(read(*args) == active, "the override changed the active session")
                self.assertTrue(read(*args) == default, "the default frame was not restored")


@unittest.skipUnless(GIL_ENABLED, "native shared-boundary thread tests require the GIL")
class NativeBackendThreadTests(unittest.TestCase):
    """Real serialized native handoffs, not generalized C API isolation proof."""

    def setUp(self):
        backend.ephe.select_leb(LEB_FILE)

    def tearDown(self):
        backend.ephe.select_leb(LEB_FILE)

    def _select(self, kind):
        """Select exactly the named source; absent explicit LEB input skips its case."""
        if kind == "leb":
            if LEB_FILE is None:
                self.skipTest("supply --leb-file for explicit LEB thread checks")
            backend.ephe.select_leb(LEB_FILE)
        else:
            if not SWISS_AVAILABLE:
                self.skipTest("requires installed native Swiss support")
            backend.ephe.select_analytical()
        self.assertEqual(backend.ephe.selected_backend, kind)
        identity = backend.ephe.data_identity()
        source = "leb" if kind == "leb" else "analytical"
        self.assertEqual(identity["source"], source if kind == "leb" else "other")
        self.assertEqual(identity["requested_source"], source)
        self.assertEqual(identity["source_is_requested"], kind == "leb")
        if kind == "leb":
            self.assertEqual(identity["engine"], "libephemeris")
            self.assertEqual(identity["data_path"], str(Path(LEB_FILE).resolve()))
        else:
            self.assertIsNone(identity["data_path"])
        return identity

    def _worker(self, call):
        """Complete one actual worker-thread call before the next main-thread read."""
        with ThreadPoolExecutor(max_workers=1) as pool:
            return pool.submit(call).result(timeout=THREAD_TIMEOUT)

    def _subject_document(self):
        """Calculate a real public subject; keep its projection only in memory."""
        subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        self.assertIsInstance(subject, AstrologicalSubjectModel)
        self.assertEqual(subject.iso_formatted_local_datetime, "2023-06-15T14:30:00+02:00")
        self.assertIsNotNone(subject.sun)
        self.assertIsNotNone(subject.moon)
        return subject.model_dump()

    def _identity_round_trip(self, kind):
        """Reuse one native owner across main, worker and main identity reads."""
        identity = self._select(kind)
        self.assertEqual(self._worker(backend.ephe.data_identity), identity)
        self.assertEqual(backend.ephe.data_identity(), identity)
        self.assertEqual(backend.ephe.selected_backend, kind)

    def _subject_round_trip(self, kind):
        """Recalculate identical complete input on three serialized thread handoffs."""
        identity = self._select(kind)
        reference = self._subject_document()
        identity = backend.ephe.data_identity()
        worker_document = self._worker(self._subject_document)
        self.assertTrue(worker_document == reference, "worker subject differs from main subject")
        self.assertTrue(self._subject_document() == reference, "main subject changed after worker")
        self.assertEqual(backend.ephe.data_identity(), identity)
        self.assertIsNone(backend.ephe.current_config)

    def _lifecycle_round_trip(self, kind):
        """Reset then close/reopen on a worker without losing selection or public errors."""
        identity = self._select(kind)
        reference = self._subject_document()
        identity = backend.ephe.data_identity()

        def lifecycle():
            with backend.ephemeris_session(zodiac_type="Sidereal", sidereal_mode="LAHIRI"):
                current = backend.ephe.data_identity()
                self.assertEqual(current["engine"], identity["engine"])
                self.assertEqual(current["requested_source"], identity["requested_source"])
            self.assertIsNone(backend.ephe.current_config)
            self.assertEqual(backend.ephe.selected_backend, kind)
            backend.ephe.close()
            self.assertTrue(backend.ephe.is_closed)
            with expect_public_failure(self, backend.EpheSessionClosedError):
                backend.ephe.data_identity()
            with expect_public_failure(self, backend.EpheSessionClosedError):
                with backend.ephemeris_session():
                    pass
            with expect_public_failure(self, KerykeionException):
                AstrologicalSubjectFactory.from_birth_data(**birth_input())
            backend.ephe.reopen()
            self.assertFalse(backend.ephe.is_closed)
            self.assertEqual(backend.ephe.selected_backend, kind)
            reopened_identity = backend.ephe.data_identity()
            self.assertEqual(reopened_identity['requested_source'], identity['requested_source'])
            self.assertEqual(reopened_identity['source'], 'leb' if kind == 'leb' else 'other')
            return self._subject_document()

        worker_document = self._worker(lifecycle)
        self.assertTrue(worker_document == reference, "subject changed after worker reopen")
        self.assertFalse(backend.ephe.is_closed)
        self.assertEqual(backend.ephe.selected_backend, kind)
        self.assertEqual(backend.ephe.data_identity(), identity)
        self.assertIsNone(backend.ephe.current_config)
        self.assertTrue(self._subject_document() == reference, "main cannot reuse reopened session")

    def test_analytical_identity_main_worker_main(self):
        self._identity_round_trip("analytical")

    def test_leb_identity_main_worker_main(self):
        self._identity_round_trip("leb")

    def test_analytical_subject_main_worker_main(self):
        self._subject_round_trip("analytical")

    def test_leb_subject_main_worker_main(self):
        self._subject_round_trip("leb")

    def test_analytical_lifecycle_main_worker_main(self):
        self._lifecycle_round_trip("analytical")

    def test_leb_lifecycle_main_worker_main(self):
        self._lifecycle_round_trip("leb")

    def test_leb_raw_reads_wait_before_capturing_sidereal_mode(self):
        self._select("leb")
        day = 2451545.0
        flags = backend.ephe.FLG_SWIEPH | backend.ephe.FLG_SPEED | backend.ephe.FLG_SIDEREAL
        operations = (
            ("get_ayanamsa", (day,)),
            ("houses_ex2", (day, 41.9, 12.5, b"P", backend.ephe.FLG_SIDEREAL)),
            ("calc", (day, 4, flags)),
        )
        options = dict(zodiac_type="Sidereal", sidereal_mode="USER",
                       custom_ayanamsa_t0=day, custom_ayanamsa_ayan_t0=30.0)
        check_waiting_reads(self, operations, options)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--leb-file", type=Path, help="explicit local LEB input")
    args, rest = parser.parse_known_args()
    if args.leb_file is not None:
        LEB_FILE = str(args.leb_file.resolve(strict=True))
    unittest.main(argv=[sys.argv[0], *rest])
