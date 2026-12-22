"""Optional ephemeris channels on matched explicitly selected backends."""
import contextlib
import io
import json
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from installed_charts_support import differential


def snapshot():
    from kerykeion.ephemeris_backend import backend
    result = {}
    for name, arguments in (
        ('get_saros_number', (2451545.0,)),
        ('sol_eclipse_max_time', (2451545.0,)),
        ('calc_solar_eclipse_duration', (2451545.0,)),
    ):
        try:
            getattr(backend.ephe, name)(*arguments)
        except AttributeError as error:
            result[name] = [type(error).__name__, bool(str(error))]
        else:
            raise AssertionError('Swiss invented an optional LEB channel: ' + name)
    assert len(result) == 3
    assert all(value == ['AttributeError', True] for value in result.values())
    return result


class OptionalChannelsDifferential(unittest.TestCase):
    def test_optional_channel_unavailability_matches_source_swiss(self):
        differential(self, Path(__file__))


def lib_snapshot(root):
    """Compare all three original inputs with the selected native SDK owner."""
    from kerykeion.ephemeris_backend import backend

    from installed_differential import admit_lib_snapshot

    admit_lib_snapshot(backend, root)
    result = {}
    for name, arguments in (
        ('get_saros_number', (2451545.0,)),
        ('sol_eclipse_max_time', (2451545.0,)),
        ('calc_solar_eclipse_duration', (2451545.0,)),
    ):
        method = getattr(backend.ephe, name)
        assert callable(method)
        try:
            value = method(*arguments)
        except Exception as error:
            result[name] = ["error", type(error).__name__, str(error)]
        else:
            result[name] = ["ok", type(value).__name__, value]
    assert len(result) == 3
    return result


class LibOptionalChannelsDifferential(unittest.TestCase):
    def test_optional_channels_match_native_lib_source(self):
        differential(self, Path(__file__), snapshot="--snapshot-lib")


if __name__ == '__main__':
    if '--snapshot-lib' in sys.argv:
        sys.path.insert(0, sys.argv[-1])
        with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
            value = lib_snapshot(Path(sys.argv[-1]))
        print(json.dumps(value))
    elif '--snapshot' in sys.argv:
        sys.path.insert(0, sys.argv[-1])
        with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
            value = snapshot()
        print(json.dumps(value))
    else:
        from compatibility_paths import real_backend
        selected = "LibOptionalChannelsDifferential" if real_backend() == "libephemeris" else "OptionalChannelsDifferential"
        unittest.main(defaultTest=selected)
