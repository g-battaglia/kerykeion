"""Selected path binding and actual native catalog-path effects."""

import importlib.abc
import os
from pathlib import Path
import subprocess
import sys
import unittest
from tempfile import TemporaryDirectory
from unittest.mock import patch


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition('.')[0] in {'libephemeris', 'swisseph', 'skyfield'}:
            raise AssertionError(fullname)


sys.meta_path.insert(0, RejectPythonAstronomy())
from compatibility_paths import LEB_FILE as DATA, SWISS_DIR, real_backend  # noqa: E402
from kerykeion.ephemeris_backend import backend  # noqa: E402

CATALOG = Path(SWISS_DIR)


def wraps_provider(handle, calls):
    """Supply the public provider operations for the session-order witness."""
    from types import SimpleNamespace

    provider = SimpleNamespace(
        FLG_SWIEPH=handle.FLG_SWIEPH, FLG_SPEED=handle.FLG_SPEED,
        FLG_TOPOCTR=handle.FLG_TOPOCTR, FLG_SIDEREAL=handle.FLG_SIDEREAL,
        SIDM_LAHIRI=handle.SIDM_LAHIRI,
        set_ephe_path=lambda path: calls.append(("path", path)),
        set_topo=lambda *site: calls.append(("topo", site)),
        set_sid_mode=lambda *mode: calls.append(("mode", mode)),
        reset_session=lambda: calls.append(("reset",)),
    )
    if real_backend() == "libephemeris":
        provider.set_calc_mode = lambda mode: calls.append(("calc_mode", mode))
    return provider


class PublicEphePathInvocationTests(unittest.TestCase):
    def tearDown(self):
        backend.ephe.select_leb(DATA)
        backend.ephe.set_ephe_path(None)

    def test_omitted_and_none_path_are_admitted(self):
        engines = ("leb", "analytical") if real_backend() == "swisseph" else ("leb",)
        for engine in engines:
            if engine == 'leb':
                backend.ephe.select_leb(str(DATA))
            else:
                backend.ephe.select_analytical()
            self.assertIsNone(backend.ephe.set_ephe_path())
            self.assertIsNone(backend.ephe.set_ephe_path(None))
            self.assertIsNone(backend.ephe.set_ephe_path(path=None))

    def test_native_legacy_path_preserves_active_and_external_selections(self):
        from kerykeion.moon_phase_details import utils

        # Path ownership follows the selected handle, not the import default.
        handle = backend.ephe
        handle.select_leb(DATA)
        self.assertEqual(handle.selected_backend, 'leb')
        with TemporaryDirectory() as directory:
            base = Path(directory)
            manual, scoped, legacy = (base / name for name in ("manual", "scoped", "legacy"))
            for path in (manual, scoped, legacy):
                path.mkdir()
            try:
                handle.set_ephe_path(str(manual))
                with patch.object(utils, "EPHE_DATA_PATH", ""):
                    self.assertEqual(utils.configure_ephemeris_path(), handle.FLG_SWIEPH)
                    self.assertEqual(handle.ephe_path, str(manual))
                with backend.ephemeris_session(ephe_path=str(scoped)):
                    with patch.object(utils, "EPHE_DATA_PATH", str(legacy)):
                        utils.configure_ephemeris_path()
                    self.assertEqual(handle.ephe_path, str(scoped))
                self.assertEqual(handle.ephe_path, str(manual))
                with patch.object(utils, "EPHE_DATA_PATH", str(legacy)):
                    utils.configure_ephemeris_path()
                self.assertEqual(handle.ephe_path, str(legacy))
                handle.set_ephe_path(str(manual))
                with patch.object(utils, "EPHE_DATA_PATH", ""):
                    utils.configure_ephemeris_path()
                self.assertEqual(handle.ephe_path, str(manual))
            finally:
                handle.set_ephe_path(None)

    def test_free_leb_errors_and_original_callback_identity(self):
        backend.ephe.select_leb(str(DATA))
        with self.assertRaises(TypeError) as caught:
            backend.ephe.set_ephe_path(bad=0)
        self.assertTrue(str(caught.exception).endswith("set_ephe_path() got an unexpected keyword argument 'bad'"))
        failure = RuntimeError('original path failure')
        failure.add_note('original path note')

        class Refuse:
            def __fspath__(self):
                raise failure

        value = Refuse()
        before = backend.ephe.ephe_path
        with self.assertRaises(RuntimeError) as caught:
            backend.ephe.set_ephe_path(value)
        self.assertIs(caught.exception, failure)
        self.assertEqual(failure.__notes__, ['original path note', "while processing 'path'"])
        self.assertEqual(backend.ephe.ephe_path, before)

    def test_leb_equal_path_keeps_owner_after_conversion(self):
        backend.ephe.select_leb(str(DATA))
        identity = backend.ephe.data_identity()
        calls = []

        class Directory:
            def __fspath__(self):
                calls.append('fspath')
                return '/tmp/kerykeion-ephe-path-missing-directory'

        value = Directory()
        backend.ephe.set_ephe_path(value)
        self.assertEqual(calls, ['fspath'])
        backend.ephe.set_ephe_path(value)
        self.assertEqual(calls, ['fspath', 'fspath'])
        self.assertEqual(backend.ephe.data_identity(), identity)
        backend.ephe.close()
        backend.ephe.set_ephe_path('/tmp/kerykeion-ephe-path-while-closed')
        self.assertTrue(backend.ephe.is_closed)
        with self.assertRaises(backend.EpheSessionClosedError):
            backend.ephe.data_identity()
        backend.ephe.reopen()
        self.assertEqual(backend.ephe.ephe_path, '/tmp/kerykeion-ephe-path-while-closed')
        self.assertEqual(backend.ephe.data_identity(), identity)

    @unittest.skipUnless(DATA.is_file(), "existing Base LEB image required")
    def test_implicit_leb_factory_path_survives_explicit_scope_and_reopen(self):
        import kerykeion

        package = Path(kerykeion.__file__).resolve().parent.parent
        data = str(DATA.parent.parent)
        code = """
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from struct import pack
import sys
from tempfile import TemporaryDirectory

sys.path.insert(0, sys.argv[1])
from kerykeion import AstroCartographyFactory, AstrologicalSubjectFactory, OccultationFactory, PlanetaryNodesFactory
from kerykeion.ephemeris_backend import backend

owner = backend.ephe
directory = sys.argv[2]
assert backend.EPHE_DATA_PATH == directory

def nodes():
    return PlanetaryNodesFactory.from_julian_day(
        2451545.0, method="mean", planets=["Mercury"],
    ).model_dump_json()

expected = nodes()
assert owner.current_config is None and owner.ephe_path == directory
with ThreadPoolExecutor(max_workers=2) as pool:
    assert list(pool.map(lambda _: nodes(), range(2))) == [expected, expected]

subject = AstrologicalSubjectFactory.from_birth_data(
    "Scope", 2000, 1, 1, 12, 0, city="Rome", nation="IT",
    lng=12.5, lat=41.9, tz_str="Europe/Rome", online=False,
)

def events():
    lines = AstroCartographyFactory.compute(subject, planets=["Sun"], lat_range=(-2, 2))
    occultations = OccultationFactory().search_global(subject.julian_day, "Venus", count=1)
    assert len(lines) == 4 and len(occultations) == 1
    return [[item.model_dump_json() for item in output] for output in (lines, occultations)]

def raw_position():
    values, flags = owner.calc_ut(subject.julian_day, owner.SUN, owner.FLG_SWIEPH)
    return pack("!6d", *values), flags

expected_events = events()
expected_raw = raw_position()
identity = owner.data_identity()
assert identity["data_path"] == identity["requested_data_path"] == sys.argv[3]
assert events() == expected_events and owner.data_identity() == identity
owner.set_ephe_path(directory)
assert events() == expected_events
owner.set_ephe_path(None)
unloaded = dict(identity, data_path=None, requested_data_path=None)
assert owner.data_identity() == unloaded
assert events() == expected_events
assert owner.data_identity() == unloaded
assert raw_position() == expected_raw
assert owner.data_identity() == identity and owner.ephe_path == directory

with TemporaryDirectory() as temporary:
    alternate = Path(temporary)
    sentinel = RuntimeError("explicit scope failure")
    try:
        with backend.ephemeris_session(ephe_path=alternate):
            assert owner.current_config.ephe_path == str(alternate)
            assert owner.ephe_path == str(alternate)
            raise sentinel
    except RuntimeError as raised:
        assert raised is sentinel
    assert owner.current_config is None and owner.ephe_path == directory
    assert nodes() == expected
    owner.set_ephe_path(alternate)
    assert owner.ephe_path == str(alternate)
    owner.set_ephe_path(None)
    assert owner.ephe_path == directory

owner.close()
assert owner.is_closed
owner.reopen()
assert not owner.is_closed
assert nodes() == expected
assert events() == expected_events
"""
        for configured_path in (data, ""):
            with self.subTest(configured_path=configured_path):
                result = subprocess.run(
                    [sys.executable, "-I", "-B", "-c", code, str(package), configured_path, str(DATA)],
                    cwd="/tmp",
                    env=dict(
                        {key: value for key, value in os.environ.items()
                         if not key.startswith(("KERYKEION_LEB_", "LIBEPHEMERIS_"))},
                        KERYKEION_BACKEND="libephemeris",
                        KERYKEION_EPHE_PATH=configured_path,
                        KERYKEION_LEB_MODE="leb",
                        LIBEPHEMERIS_MODE="leb",
                        LIBEPHEMERIS_DATA_DIR=data,
                        LIBEPHEMERIS_PRECISION="base",
                        LIBEPHEMERIS_NETWORK_POLICY="sealed",
                    ),
                    capture_output=True, text=True, timeout=120,
                )
                self.assertEqual(result.returncode, 0, result.stderr)

    @unittest.skipUnless((CATALOG/'sefstars.txt').is_file(), 'existing native catalog required')
    def test_live_swiss_catalog_path_changes_and_survives_reopen(self):
        backend.ephe.select_analytical()
        backend.ephe.set_ephe_path(str(CATALOG))
        value = backend.ephe.fixstar2_mag('Spica')
        self.assertEqual(type(value), tuple)
        self.assertEqual(type(value[0]), float)
        self.assertEqual(type(value[1]), str)
        backend.ephe.close()
        backend.ephe.set_ephe_path(str(CATALOG))
        self.assertTrue(backend.ephe.is_closed)
        backend.ephe.reopen()
        self.assertEqual(backend.ephe.fixstar2_mag('Spica'), value)
        backend.ephe.set_ephe_path(None)
        with self.assertRaises(Exception):
            backend.ephe.fixstar2_mag('Spica')

    def test_native_missing_path_is_used_by_catalog_read(self):
        backend.ephe.select_analytical()
        path = '/tmp/kerykeion-ephe-path-missing-directory'
        backend.ephe.set_ephe_path(path)
        with self.assertRaises(backend.Error) as caught:
            backend.ephe.fixstar2_mag('Spica')
        self.assertTrue(str(caught.exception).startswith('swisseph.fixstar2_mag: '))
        self.assertIn('sefstars.txt', str(caught.exception))
        self.assertIn(path, str(caught.exception))
        self.assertIsNone(caught.exception.__context__)
        backend.ephe.set_ephe_path(str(CATALOG))
        self.assertEqual(type(backend.ephe.fixstar2_mag('Spica')[0]), float)

    @unittest.skipUnless(
        real_backend() == "swisseph" and (CATALOG / "sefstars.txt").is_file(),
        "selected Swiss engine and existing native catalog required",
    )
    def test_swiss_catalog_miss_keeps_all_six_c_diagnostics(self):
        import json
        import os
        import subprocess

        methods = ("fixstar_mag", "fixstar2_mag", "fixstar", "fixstar2",
                   "fixstar_ut", "fixstar2_ut")
        oracle = """
import hashlib
import json
import sys
from pathlib import Path
import swisseph

catalog, digest, methods = sys.argv[1:]
native = Path(swisseph.__file__).resolve()
assert native.is_relative_to(Path(sys.prefix).resolve())
assert hashlib.sha256(native.read_bytes()).hexdigest() == digest
assert swisseph.version == "2.10.03"
swisseph.set_ephe_path(catalog)
result = []
for method in json.loads(methods):
    args = ("unmatched-witness",)
    if not method.endswith("_mag"):
        args += (2451545.0, 4)
    try:
        getattr(swisseph, method)(*args)
    except swisseph.Error as error:
        result.append(str(error))
    else:
        raise AssertionError(method)
print(json.dumps(result))
"""
        result = subprocess.run(
            [os.environ["KERYKEION_SWISS_ORACLE_PYTHON"], "-I", "-B", "-c", oracle,
             str(CATALOG), os.environ["KERYKEION_SWISS_ORACLE_SHA256"], json.dumps(methods)],
            capture_output=True, text=True, check=True, timeout=60,
        )
        expected = json.loads(result.stdout)
        backend.ephe.select_analytical()
        backend.ephe.set_ephe_path(str(CATALOG))
        for method, message in zip(methods, expected, strict=True):
            args = ("unmatched-witness",)
            if not method.endswith("_mag"):
                args += (2451545.0, 4)
            with self.subTest(method=method), self.assertRaises(backend.Error) as caught:
                getattr(backend.ephe, method)(*args)
            self.assertEqual(str(caught.exception), message)
            self.assertIsNone(caught.exception.__cause__)
            self.assertIsNone(caught.exception.__context__)

    def test_session_calls_shared_setter_before_observer_and_mode(self):
        calls = []
        original = backend.ephe
        with patch.object(backend, "ephe", wraps_provider(original, calls)):
            with backend.ephemeris_session(ephe_path="/tmp/caller-search-path",
                                          perspective_type="Topocentric", topo=(12.5, 41.9, 0),
                                          zodiac_type="Sidereal", sidereal_mode="LAHIRI"):
                self.assertEqual(calls, [("path", "/tmp/caller-search-path"),
                                         ("topo", (12.5, 41.9, 0.0)), ("mode", (1,))])
        expected_cleanup = [("reset",)]
        if real_backend() == "libephemeris":
            expected_cleanup.append(("calc_mode", "leb"))
        self.assertEqual(calls[3:], expected_cleanup)

    @unittest.skipUnless((CATALOG/'sefstars.txt').is_file(), 'existing native catalog required')
    def test_session_path_serves_catalog_and_restores_persistent_path(self):
        backend.ephe.select_analytical()
        backend.ephe.set_ephe_path('/tmp/kerykeion-ephe-path-missing-directory')
        with self.assertRaises(backend.Error) as before:
            backend.ephe.fixstar2_mag('Spica')
        with backend.ephemeris_session(ephe_path=str(CATALOG)):
            self.assertEqual(type(backend.ephe.fixstar2_mag('Spica')[0]), float)
        self.assertEqual(backend.ephe.ephe_path, '/tmp/kerykeion-ephe-path-missing-directory')
        with self.assertRaises(backend.Error) as after:
            backend.ephe.fixstar2_mag('Spica')
        self.assertEqual(str(after.exception), str(before.exception))

    @unittest.skipUnless((CATALOG/'sefstars.txt').is_file(), 'existing native catalog required')
    def test_path_reset_preserves_actual_mode_and_observer_reads(self):
        backend.ephe.select_analytical()
        backend.ephe.set_ephe_path(str(CATALOG))
        backend.ephe.set_sid_mode(1)
        backend.ephe.set_topo(12.5, 41.9, 100.0)
        day = 2451545.0
        before_mean = backend.ephe.get_ayanamsa_ut(day)
        flags = 258 | backend.ephe.FLG_TOPOCTR | backend.ephe.FLG_SIDEREAL
        before_place = backend.ephe.calc_ut(day, backend.ephe.SUN, flags)
        backend.ephe.set_ephe_path(None)
        backend.ephe.set_ephe_path(str(CATALOG))
        self.assertEqual(backend.ephe.get_ayanamsa_ut(day), before_mean)
        after_place = backend.ephe.calc_ut(day, backend.ephe.SUN, flags)
        self.assertTrue(after_place == before_place, 'native mode/site result changed across path reset')


if __name__ == '__main__':
    unittest.main()
