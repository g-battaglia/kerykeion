"""Explicit real-LEB integration job, isolated from the importing process.

Set KERYKEION_TEST_LEB_DIRECTORY to admitted cumulative LEB groups. Missing
configuration is a setup failure, not a passing or skipped integration check.
Each case selects its own native owner before importing Kerykeion. Expected
astronomical values come from the identified SDK and stay in memory.
"""

import os
import subprocess
import sys
import tempfile
import textwrap
import unittest

from compatibility_paths import INTEGRATION_DATA_ROOT, LEB_FILE


NATIVE_ADMISSION = """
import hashlib
import json
import os
from pathlib import Path
import sys
from kerykeion import AstrologicalSubjectFactory, _native
from kerykeion.ephemeris_backend import ephe, ephemeris_session, EpheSessionClosedError
prefix = os.environ.get('KERYKEION_TEST_INSTALLED_PREFIX')
expected = os.environ.get('KERYKEION_TEST_NATIVE_SHA256')
if prefix is not None or expected is not None:
    assert prefix and expected
    assert Path(prefix).resolve() == Path(sys.prefix).resolve()
    extension = Path(_native.__file__).resolve(strict=True)
    assert extension.is_relative_to(Path(prefix).resolve())
    with extension.open('rb') as stream:
        assert hashlib.file_digest(stream, 'sha256').hexdigest() == expected
"""

SETUP = NATIVE_ADMISSION + """
ephe.select_leb_setup(
    directory=os.environ['KERYKEION_TEST_LEB_DIRECTORY'],
    precision_tier=os.environ['KERYKEION_TEST_LEB_TIER'], cumulative=True,
)
"""

# Both processes encode the type and every original float word. The reference
# values stay in memory and the installed runner retains only test outcomes.
EXACT_WORDS = """
import struct
def exact_words(value):
    if type(value) is float:
        return ['f64', struct.pack('>d', value).hex()]
    if type(value) is int:
        return ['int', value]
    assert type(value) is tuple
    return ['tuple', [exact_words(word) for word in value]]
"""

SDK_POSITION_WORKER = EXACT_WORDS + """
import hashlib
import json
import os
from pathlib import Path
import sys

expected, directory, tier, selection, request = sys.argv[1:]
if selection == 'leb':
    # The SDK discovers cumulative groups under <data root>/leb at import.
    # An explicit image would restrict discovery to its own tier instead.
    os.environ['LIBEPHEMERIS_DATA_DIR'] = str(Path(directory).parent)
    os.environ.pop('LIBEPHEMERIS_LEB', None)

import libephemeris as sdk
from libephemeris import _core

native = Path(_core.__file__).resolve(strict=True)
assert native.is_relative_to(Path(sys.prefix).resolve())
with native.open('rb') as stream:
    assert hashlib.file_digest(stream, 'sha256').hexdigest() == expected
sdk.set_calc_mode(selection)
sdk.set_ephe_path(directory)
sdk.set_precision_tier(tier)
sdk.set_network_policy('sealed')
sdk.set_auto_spk_download(False)
if selection == 'skyfield':
    kernel = Path(directory) / 'de440.bsp'
    assert kernel.stat().st_size == 119_799_808
    sdk.set_leb_file(None)
    sdk.set_ephemeris_file(kernel.name)
    files = [str(kernel)]
else:
    inventory = sdk.get_leb_inventory()
    assert inventory['ready'] and inventory['network_policy_effective'] == 'sealed'
    files = [row['path'] for row in inventory['files']]
result = []
for mode, arguments in json.loads(request):
    sdk.set_sid_mode(mode)
    result.append(exact_words(sdk.calc_ut(*arguments)))
print(json.dumps({'files': files, 'result': result}))
"""

READ_SDK = EXACT_WORDS + """
import subprocess

def selected_sdk_positions(request, *, selection="leb"):
    receipt = Path(os.environ['KERYKEION_TEST_SDK_ADMISSION'])
    authority = json.loads(receipt.read_text())['source_backend']
    assert authority['backend'] == 'libephemeris'
    source = subprocess.run(
        [os.environ['KERYKEION_SOURCE_PYTHON'], '-I', '-B', '-c',
         os.environ['KERYKEION_TEST_LEB_SDK_WORKER'], authority['native_sha256'],
         os.environ['KERYKEION_TEST_LEB_DIRECTORY'], os.environ['KERYKEION_TEST_LEB_TIER'],
         selection, json.dumps(request)],
        capture_output=True, text=True, timeout=60,
    )
    assert source.returncode == 0, 'identified SDK position worker failed'
    result = json.loads(source.stdout)
    if selection == 'skyfield':
        assert result['files'] == [str(Path(os.environ['LIBEPHEMERIS_DATA_DIR']) / 'de440.bsp')]
    else:
        files = ephe.get_leb_inventory()['files']
        assert result['files'] == files, (result['files'], files)
    return result['result']
"""


class NativeLebIntegration(unittest.TestCase):
    """Exercise the installed native owner with explicitly supplied real data."""

    def run_native(self, code, *, tier="base", sdk=False):
        """Run one bounded child; backend selection never changes parent state."""
        directory = os.environ.get("KERYKEION_TEST_LEB_DIRECTORY")
        self.assertTrue(directory, "KERYKEION_TEST_LEB_DIRECTORY is required")
        env = dict(os.environ)
        env.update(
            KERYKEION_BACKEND="libephemeris",
            KERYKEION_LEB_MODE="leb",
            KERYKEION_TEST_LEB_DIRECTORY=directory,
            KERYKEION_TEST_LEB_TIER=tier,
        )
        if sdk:
            env.update(KERYKEION_TEST_LEB_SDK_WORKER=SDK_POSITION_WORKER)
        result = subprocess.run(
            [sys.executable, "-I", "-B", "-c", SETUP + (READ_SDK if sdk else "") + textwrap.dedent(code)],
            env=env, capture_output=True, text=True, timeout=90,
        )
        self.assertEqual(result.returncode, 0, result.stderr)

    def test_coverage_preserves_dictionary_and_attribute_protocols(self):
        self.run_native("""
            coverage = ephe.get_body_coverage(0, 2451545.0)
            assert isinstance(coverage, dict)
            assert coverage.precision_class
            assert coverage['precision_class'] == coverage.precision_class
            assert dict(coverage) == coverage
            assert coverage.contains(2451545.0)
            assert not coverage.contains(coverage.jd_end + 1)
            assert isinstance(coverage.reviewed, bool)
            coverage['precision_class'] = 'caller-update'
            assert coverage.precision_class == 'caller-update'
            assert ephe.get_body_coverage(9999999, 2451545.0) is None
        """)

    def test_subject_keeps_coverage_and_restores_parent_trace(self):
        self.run_native("""
            outer = ephe.start_tracing()
            try:
                ephe.calc_ut(2451545.0, 0)
                before = ephe.get_trace_results()
                subject = AstrologicalSubjectFactory.from_birth_data(
                    name='Native coverage', year=2000, month=1, day=1,
                    hour=12, minute=0, lat=51.48, lng=0.01,
                    tz_str='Etc/UTC', online=False,
                    suppress_geonames_warning=True,
                    active_points=['Sun', 'Moon'],
                )
                assert subject.sun.source == 'LEB'
                assert subject.sun.ephemeris_coverage_start_jd is not None
                assert ephe.get_trace_results() == before
            finally:
                assert ephe.reset_tracing(outer)
        """)

    def test_ecliptic_nutation_preserves_raw_layout_and_flags(self):
        self.run_native("""
            arguments = (2451545.0, ephe.ECL_NUT, ephe.FLG_SPEED)
            expected, = selected_sdk_positions([(0, arguments)])
            actual = ephe.calc_ut(*arguments)
            assert exact_words(actual) == expected, 'raw nutation dispatch mismatch'
            assert len(actual[0]) == 6
            assert 20 < actual[0][0] < 30
            try:
                ephe.calc_ut(2451545.0, ephe.ECL_NUT,
                             perspective_type='invalid-perspective')
            except ValueError:
                pass
            else:
                raise AssertionError('nutation bypassed configuration admission')
        """, sdk=True)

    def test_integer_token_supports_factory_cleanup(self):
        self.run_native("""
            outer = ephe.start_tracing()
            try:
                ephe.calc_ut(2451545.0, 0)
                before = ephe.get_trace_results()
                inner = ephe.start_tracing()
                assert isinstance(inner, int)
                ephe.calc_ut(2451545.0, 1)
                assert ephe.get_trace_results() == {1: 'LEB'}
                assert ephe.reset_tracing(outer) is False
                assert ephe.reset_tracing(inner) is True
                assert ephe.get_trace_results() == before
            finally:
                assert ephe.reset_tracing(outer)
        """)

    def test_abandoned_scopes_survive_thread_teardown(self):
        self.run_native("""
            from concurrent.futures import ThreadPoolExecutor
            def work():
                # Reset may be the first access to the public scope registry.
                ephe.reset_tracing(0)
                ephe.start_tracing()
                ephe.calc_ut(2451545.0, 0)
                ephe.start_tracing()
                ephe.calc_ut(2451545.0, 1)
            with ThreadPoolExecutor(max_workers=1) as executor:
                executor.submit(work).result()
        """)

    def test_nakshatra_selected_modes_reenter_live_owner(self):
        self.run_native("""
            base = dict(
                name='Native option witness', year=1990, month=6, day=15,
                hour=14, minute=30, lat=41.9028, lng=12.4964,
                tz_str='Europe/Rome', online=False,
                suppress_geonames_warning=True,
                active_points=['Sun', 'Moon'], calculate_nakshatra=True,
            )
            for options in ({}, {'nakshatra_ayanamsa': 'LAHIRI'},
                            {'nakshatra_ayanamsa': 'RAMAN'},
                            {'nakshatra_ayanamsa': None},
                            {'zodiac_type': 'Sidereal', 'sidereal_mode': 'LAHIRI'},
                            {'calculate_dignities': True, 'calculate_nutation': True,
                             'calculate_gauquelin': True, 'calculate_local_space': True,
                             'active_fixed_stars': ['Sirius']}):
                subject = AstrologicalSubjectFactory.from_birth_data(**(base | options))
                assert subject.sun.nakshatra is not None
                assert subject.moon.nakshatra is not None
                json.dumps(subject.model_dump(mode='json'))
                assert subject.sun.source == 'LEB'
            # A later ordinary request must not inherit the enrichment override.
            plain = AstrologicalSubjectFactory.from_birth_data(
                **(base | {'calculate_nakshatra': False}))
            assert plain.sun.source == 'LEB'
        """, tier="extended")

    def test_explicit_tropical_flags_ignore_sidereal_session_frame(self):
        self.run_native("""
            jd, body, flags = 2461120.3145, 2, 258
            sidereal_flags = flags | ephe.FLG_SIDEREAL
            tropical, explicit_tropical, explicit_sidereal = selected_sdk_positions([
                (0, (jd, body, flags)),
                (1, (jd, body, flags)),
                (1, (jd, body, sidereal_flags)),
            ])
            outside = ephe.calc_ut(jd, body, flags)
            assert exact_words(outside) == tropical
            with ephemeris_session(zodiac_type='Sidereal', sidereal_mode='LAHIRI'):
                positional = ephe.calc_ut(jd, body, flags)
                keyword = ephe.calc_ut(jd, body, flags=flags)
                assert exact_words(positional) == explicit_tropical, 'explicit tropical positional mismatch'
                assert exact_words(keyword) == explicit_tropical, 'explicit tropical keyword mismatch'
                assert tropical == explicit_tropical, 'session changed explicit tropical result'
                sidereal = ephe.calc_ut(jd, body, sidereal_flags)
                assert exact_words(sidereal) == explicit_sidereal
                assert sidereal[0][0] != outside[0][0], 'SIDEREAL flag lost its frame'
            assert exact_words(ephe.calc_ut(jd, body, flags)) == tropical
        """, tier="extended", sdk=True)


    def test_inventory_and_release_observe_same_bound_owner(self):
        self.run_native("""
            identity = ephe.data_identity()
            inventory = ephe.get_leb_inventory()
            assert list(inventory) == ['ready', 'error', 'files', 'body_count']
            assert inventory['ready'] is True
            assert inventory['error'] is None
            assert isinstance(inventory['files'], list) and inventory['files']
            assert all(isinstance(path, str) for path in inventory['files'])
            assert len(inventory['files']) == len(set(inventory['files']))
            assert type(inventory['body_count']) is int and inventory['body_count'] > 0
            assert ephe.get_leb_inventory() == inventory
            changed = ephe.get_leb_inventory()
            changed['files'].clear()
            assert ephe.get_leb_inventory() == inventory
            assert ephe.release_data_cache() is None
            assert ephe.data_identity() == identity
            assert ephe.get_leb_inventory() == inventory
            ephe.close()
            for operation in (ephe.get_leb_inventory, ephe.data_identity, ephe.release_data_cache):
                try:
                    operation()
                except EpheSessionClosedError:
                    pass
                else:
                    raise AssertionError('closed facade admitted ' + operation.__name__)
            ephe.reopen()
            assert ephe.get_leb_inventory() == inventory
            assert ephe.data_identity() == identity
        """)


    def run_mode(self, mode, directory, code, *, sdk=False):
        """Admit a fresh process with explicit startup mode and data root."""
        # Pass the later manual selection separately so it cannot affect startup.
        env = dict(os.environ)
        for variable in ("KERYKEION_LEB_CONFIG", "KERYKEION_LEB_FILE"):
            env.pop(variable, None)
        env.update(
            KERYKEION_BACKEND="libephemeris", KERYKEION_LEB_MODE=mode,
            LIBEPHEMERIS_PRECISION="medium", LIBEPHEMERIS_DATA_DIR=directory,
            KERYKEION_TEST_LEB_DIRECTORY=directory, KERYKEION_TEST_LEB_TIER="medium",
            LIBEPHEMERIS_NETWORK_POLICY="sealed",
        )
        if sdk:
            env.update(KERYKEION_TEST_LEB_SDK_WORKER=SDK_POSITION_WORKER)
        completed = subprocess.run(
            [sys.executable, "-I", "-B", "-c",
             NATIVE_ADMISSION + (READ_SDK if sdk else "") + textwrap.dedent(code), str(LEB_FILE)],
            env=env, capture_output=True, text=True, timeout=90,
        )
        self.assertEqual(completed.returncode, 0, completed.stderr)

    def test_skyfield_first_bind_uses_local_spk_and_preserves_subject_trace(self):
        directory = str(INTEGRATION_DATA_ROOT)
        self.assertEqual(os.stat(os.path.join(directory, "de440.bsp")).st_size, 119_799_808)
        self.run_mode("skyfield", directory, """
            assert ephe.get_calc_mode() == 'skyfield'
            assert ephe.get_network_policy() == 'allow'
            arguments = (2451545.0, 0, ephe.FLG_SWIEPH | ephe.FLG_SPEED)
            first = ephe.calc_ut(*arguments)
            reference, = selected_sdk_positions([(0, arguments)], selection='skyfield')
            assert exact_words(first) == reference, 'local SPK words differ from the pinned SDK'
            identity = ephe.data_identity()
            assert identity['source'] == identity['requested_source'] == 'jpl'
            assert identity['source_is_requested'] is True
            inventory = ephe.get_leb_inventory()
            assert inventory['ready'] is False and inventory['files'] == []
            assert ephe.get_body_coverage(0, 2451545.0) is None
            outer = ephe.start_tracing()
            try:
                ephe.calc_ut(2451545.0, 1, arguments[2])
                before = ephe.get_trace_results()
                assert before == {1: 'Skyfield'}
                subject = AstrologicalSubjectFactory.from_birth_data(
                    name='Native local SPK', year=2000, month=1, day=1, hour=12, minute=0,
                    lat=51.48, lng=0.01, tz_str='Etc/UTC', online=False,
                    suppress_geonames_warning=True, active_points=['Sun', 'Moon'],
                )
                assert subject.sun.source == subject.moon.source == 'Skyfield'
                assert isinstance(subject.model_dump_json(), str)
                assert ephe.get_trace_results() == before
            finally:
                assert ephe.reset_tracing(outer)
            ephe.close()
            assert ephe.is_closed
            ephe.reopen()
            assert exact_words(ephe.calc_ut(*arguments)) == reference
            leb = Path(os.environ['LIBEPHEMERIS_DATA_DIR']) / 'leb' / 'base_core.leb2'
            ephe.select_leb(str(leb))
            assert ephe.get_calc_mode() == 'leb'
            assert ephe.get_network_policy() == 'sealed'
            assert ephe.data_identity()['source'] == 'leb'
            assert ephe.data_identity()['data_path'] == str(leb)
            assert ephe.get_leb_inventory()['ready'] is True
            ephe.close()
            ephe.reopen()
            assert ephe.get_calc_mode() == 'leb'
            assert ephe.get_network_policy() == 'sealed'
            assert ephe.data_identity()['source'] == 'leb'
        """, sdk=True)

    def test_skyfield_exposes_the_actual_local_spk_path(self):
        directory = str(INTEGRATION_DATA_ROOT)
        self.assertEqual(os.stat(os.path.join(directory, "de440.bsp")).st_size, 119_799_808)
        self.run_mode("skyfield", directory, """
            kernel = Path(os.environ['LIBEPHEMERIS_DATA_DIR']) / 'de440.bsp'
            flags = ephe.FLG_SWIEPH | ephe.FLG_SPEED
            assert ephe.data_identity()['data_path'] is None
            ephe.calc_ut(2451545.0, ephe.ECL_NUT, flags)
            assert ephe.data_identity()['data_path'] is None
            arguments = (2451545.0, 0, flags)
            first = ephe.calc_ut(*arguments)
            reference, = selected_sdk_positions([(0, arguments)], selection='skyfield')
            assert exact_words(first) == reference
            identity = ephe.data_identity()
            assert identity['data_path'] == identity['requested_data_path'] == str(kernel)
            ephe.close()
            ephe.reopen()
            assert ephe.data_identity()['data_path'] is None
            assert exact_words(ephe.calc_ut(*arguments)) == reference
            assert ephe.data_identity()['data_path'] == str(kernel)
            ephe.set_ephe_path(str(kernel.parent))
            assert ephe.data_identity()['data_path'] is None
            assert exact_words(ephe.calc_ut(*arguments)) == reference
            assert ephe.data_identity()['data_path'] == str(kernel)
        """, sdk=True)

    def run_horizons(self, startup_mode, initialize, network):
        """Observe the public no-HTTP surface with no optional local file."""
        with tempfile.TemporaryDirectory() as directory:
            absent = os.path.join(directory, "absent-optional-spk")
            self.run_mode(startup_mode, absent, initialize + textwrap.dedent(f"""
                assert ephe.get_calc_mode() == 'horizons'
                assert ephe.get_network_policy() == {network!r}
                identity = ephe.data_identity()
                assert identity['source'] == identity['requested_source'] == 'other'
                assert identity['data_path'] is identity['requested_data_path'] is None
                assert identity['source_is_requested'] is True
                inventory = ephe.get_leb_inventory()
                assert inventory['ready'] is False and inventory['files'] == []
                assert ephe.get_body_coverage(4, 2451545.0) is None
                sidereal = ephe.sidtime(2451545.0)
                assert type(sidereal) is float and 0.0 <= sidereal < 24.0
                try:
                    ephe.phenomena(2451545.0, 4)
                except _native.NativeCalculationError as error:
                    assert error.args[0] == 'unsupported_capability', error.args[0]
                else:
                    raise AssertionError('unbound Horizons phenomena unexpectedly succeeded')
                ephe.close()
                assert ephe.is_closed
                ephe.reopen()
                assert ephe.get_calc_mode() == 'horizons'
                assert ephe.get_network_policy() == {network!r}
                assert ephe.data_identity() == identity
                leb = Path(sys.argv[1])
                assert leb.is_file()
                ephe.select_leb(str(leb))
                assert ephe.get_calc_mode() == 'leb'
                assert ephe.get_network_policy() == 'sealed'
                assert ephe.data_identity()['source'] == 'leb'
                ephe.close()
                ephe.reopen()
                assert ephe.get_calc_mode() == 'leb'
                assert ephe.get_network_policy() == 'sealed'
                assert ephe.data_identity()['source'] == 'leb'
            """))
            self.assertEqual(os.listdir(directory), [])

    def test_additive_horizons_setup_exposes_metadata_and_refuses_typed_reads(self):
        self.run_horizons("leb", "ephe.set_calc_mode('horizons')\n", "sealed")

    def test_horizons_import_first_bind_keeps_lazy_setup_and_reselection(self):
        self.run_horizons("horizons", "", "allow")


if __name__ == "__main__":
    unittest.main()
