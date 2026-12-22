"""Public occultation searches against 6.0.3 using fixed synthetic events."""

from __future__ import annotations

import contextlib
import importlib
import logging
import sys
import unittest
import warnings
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
from failures import qualified_exception_class
from test_differential_moon_phase_details import compare_snapshot, print_snapshot


from test_differential_moon_phase_details import (
    ROOT, EventEphe, normalized, synthetic,
)


class OccultationEphe(EventEphe):
    """Fixed next occultations, with explicit empty and failing channels."""

    def __init__(self, *, kind=4, missing=False, fail=False):
        super().__init__(missing=missing, fail=fail)
        self.kind = kind

    def event(self, jd):
        self.calculations += 1
        if self.fail:
            raise RuntimeError('synthetic occultation unavailable')
        return (0 if self.missing else self.kind), (0.0 if self.missing else jd + 10.0,) + (0.0,) * 9

    def lun_occult_when_glob(self, jd, *args):
        return self.event(jd)

    def lun_occult_when_loc(self, jd, *args):
        flags, times = self.event(jd)
        return flags, times, (0.0,) * 20

    def get_planet_name(self, body):
        return {0: 'Sun', 2: 'Mercury', 3: 'Venus', 4: 'Mars', 5: 'Jupiter', 6: 'Saturn'}[body]


@contextlib.contextmanager
def occultation_provider(provider):
    with contextlib.ExitStack() as cleanup, synthetic(provider):
        ephe = importlib.import_module('kerykeion.ephemeris_backend.backend').ephe
        for name in ('lun_occult_when_glob', 'lun_occult_when_loc', 'get_planet_name'):
            cleanup.enter_context(patch.object(ephe, name, getattr(provider, name)))
        yield


def snapshot():
    from kerykeion.occultations.factory import OccultationFactory
    factory = OccultationFactory()

    result = {}

    def observe(label, invoke, **state):
        logs = []

        class Capture(logging.Handler):
            def emit(self, record):
                if record.levelno >= logging.WARNING:
                    logs.append([record.levelname, record.getMessage()])

        handler = Capture()
        logger = logging.getLogger('kerykeion')
        logger.addHandler(handler)
        with contextlib.ExitStack() as cleanup, occultation_provider(OccultationEphe(**state)), warnings.catch_warnings(record=True) as caught:
            cleanup.callback(logger.removeHandler, handler)
            warnings.simplefilter('always')
            try:
                value = {'result': normalized(invoke())}
            except Exception as error:
                value = {'error': qualified_exception_class(type(error))}
            value['warnings'] = [[type(item.message).__name__, str(item.message)] for item in caught]
            value['logs'] = logs
        result[label] = value

    for kind in [0, 4, 8, 16, 4 | 16]:
        for local in [False, True]:
            observe('kind/' + repr((kind, local)), lambda local=local:
                    factory.search_local(2451544.5, 'Venus', 41.0, 12.0, count=2)
                    if local else factory.search_global(2451544.5, 3, count=2), kind=kind)
    for local in [False, True]:
        for state in ['missing', 'failure']:
            observe(state + '/' + str(local), lambda local=local:
                    factory.search_local(2451544.5, 'Mercury', 90.0, -180.0, count=1)
                    if local else factory.search_global(2451544.5, 'Saturn', count=1),
                    missing=state == 'missing', fail=state == 'failure')
        observe('empty/' + str(local), lambda local=local:
                factory.search_local(2451544.5, 'Venus', -90.0, 180.0, count=0)
                if local else factory.search_global(2451544.5, 'Venus', count=0))
    observe('default/count', lambda: factory.search_global(2451544.5, 'Mars'))
    for count in [-1, 1001]:
        observe('invalid/count/' + str(count), lambda count=count:
                factory.search_global(2451544.5, 'Venus', count=count))
    for body in ['Missing', 'Moon', 'Mean_Node', 1, 999, True, None]:
        observe('invalid/body/' + repr(body), lambda body=body:
                factory.search_global(2451544.5, body, count=0))
    for lat, lon in [(91.0, 0.0), (0.0, 181.0)]:
        observe('invalid/location/' + repr((lat, lon)), lambda lat=lat, lon=lon:
                factory.search_local(2451544.5, 'Venus', lat, lon, count=0))
    observe('invalid/julian', lambda: factory.search_global('bad', 'Venus', count=0))
    return result


class OccultationDifferential(unittest.TestCase):
    def test_public_group_matches_reference(self):
        compare_snapshot(self, Path(__file__))


if __name__ == "__main__":
    if len(sys.argv) > 1 and sys.argv[1] == "--snapshot":
        print_snapshot(snapshot)
    else:
        unittest.main()
