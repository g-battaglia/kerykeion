"""Public optional-star acquisition, metadata and warnings with synthetic ephe.

The same public provider supplies every position and house on both sides.
Only application results and caller errors are observed; no astronomy is used.
"""

import contextlib
import importlib
import json
import logging
from pathlib import Path
import sys
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
from failures import qualified_exception_class
from installed_charts_support import differential
from test_differential_subjects import SubjectEphe, subject_provider


def snapshot():
    from kerykeion.astrological_subject import factory

    ephe = importlib.import_module('kerykeion.ephemeris_backend.backend').ephe
    output = {}

    def birth(names, **options):
        arguments = dict(name='Synthetic fixed stars', year=2000, month=1, day=3,
                         hour=12, minute=34, seconds=17, city='Manual', nation='XX',
                         lng=0.0, lat=45.0, tz_str='UTC', online=False,
                         active_points=['Sun', 'Moon', 'Ascendant'],
                         active_fixed_stars=names, calculate_lunar_phase=False)
        arguments.update(options)
        return factory.AstrologicalSubjectFactory.from_birth_data(**arguments)

    def project(model):
        return {'active_points': model.active_points,
                'stars': [{'value': star.model_dump(mode='json'),
                           'fields_set': sorted(star.model_fields_set)}
                          for star in model.fixed_stars]}

    def positions(name, jd, flags):
        if flags & 2048:
            return (123.0, -7.25, 10.0, 88.0, 0.0, 0.0), name, flags
        return (33.25, 4.5, 10.0, -0.125, 0.0, 0.0), name, flags

    def magnitude(name):
        return 1.75, name

    def observe(label, names, read=positions, mag=magnitude, **options):
        logs = []

        class Capture(logging.Handler):
            def emit(self, record):
                if record.levelno >= logging.WARNING:
                    logs.append([record.levelname, record.getMessage()])

        logger = logging.getLogger('kerykeion.astrological_subject.factory')
        previous = logger.level
        handler = Capture()
        logger.setLevel(logging.WARNING)
        logger.addHandler(handler)
        with contextlib.ExitStack() as cleanup:
            cleanup.callback(logger.removeHandler, handler)
            cleanup.callback(logger.setLevel, previous)
            cleanup.enter_context(subject_provider(SubjectEphe()))
            cleanup.enter_context(patch.object(ephe, 'fixstar_ut', read))
            cleanup.enter_context(patch.object(ephe, 'fixstar2_mag', mag))
            cleanup.enter_context(patch.object(factory, 'EPHE_DATA_PATH', '/synthetic/ephe'))
            try:
                result = {'value': project(birth(names, **options))}
            except BaseException as error:
                result = {'error': qualified_exception_class(type(error))}
            result['logs'] = logs
            output[label] = result

    # The first incomplete result is partial, so its first-only warning is
    # exercised without changing or inspecting any private warning flag.
    def partial(name, jd, flags):
        if name == 'Missing':
            raise ValueError('synthetic missing catalog entry')
        return positions(name, jd, flags)

    observe('partial/first', ['Regulus', 'Missing'], partial)
    observe('partial/repeat', ['Regulus', 'Missing'], partial)
    observe('full/names', [' Regulus ', 'regulus', 'Alpha_Star', 'alpha-star', '', '  ', 'Sirius'])
    observe('full/empty', [])
    observe('full/blank', ['', '  '])

    def short(name, jd, flags):
        return (33.25,), name, flags

    observe('full/short', ['Short'], short)
    for sidereal in (False, True):
        events = []

        def flags_read(name, jd, flags):
            events.append([name, bool(flags & 2048), bool(flags & 65536)])
            return positions(name, jd, flags)

        observe('full/flags/' + str(sidereal), ['Regulus'], flags_read,
                **({'zodiac_type': 'Sidereal', 'sidereal_mode': 'LAHIRI'} if sidereal else {}))
        output['full/flags/' + str(sidereal)]['flags'] = events

    for stage in ('ecliptic', 'equatorial'):
        def failed_position(name, jd, flags):
            if bool(flags & 2048) == (stage == 'equatorial'):
                raise ValueError('synthetic ' + stage + ' unavailable')
            return positions(name, jd, flags)
        observe('empty/' + stage, ['Regulus', 'Sirius'], failed_position)
        observe('empty/repeat/' + stage, ['Regulus', 'Sirius'], failed_position)

    def failed_magnitude(name):
        raise LookupError('synthetic magnitude unavailable')

    observe('magnitude/ordinary-error', ['Regulus', 'Sirius'], mag=failed_magnitude)

    for value in (2.25, None):
        def supplied_magnitude(name):
            return value, name
        observe('magnitude/value/' + str(value), ['Regulus'], mag=supplied_magnitude)

    class StarCancellation(BaseException):
        pass

    for stage in ('ecliptic', 'equatorial', 'magnitude', 'logger'):
        marker = LookupError('caller logger failure') if stage == 'logger' else StarCancellation('caller star cancellation')
        logs = []

        def cancel_position(name, jd, flags):
            if stage == 'logger':
                raise ValueError('synthetic failed place')
            if stage == 'ecliptic' or (stage == 'equatorial' and flags & 2048):
                raise marker
            return positions(name, jd, flags)

        def cancel_magnitude(name):
            if stage == 'magnitude':
                raise marker
            return magnitude(name)

        class Abort(logging.Handler):
            def emit(self, record):
                if record.levelno >= logging.WARNING:
                    logs.append([record.levelname, record.getMessage()])
                    if stage == 'logger':
                        raise marker

        logger = logging.getLogger('kerykeion.astrological_subject.factory')
        handler = Abort()
        previous = logger.level
        logger.setLevel(logging.WARNING)
        logger.addHandler(handler)
        with contextlib.ExitStack() as cleanup:
            cleanup.callback(logger.removeHandler, handler)
            cleanup.callback(logger.setLevel, previous)
            cleanup.enter_context(subject_provider(SubjectEphe()))
            cleanup.enter_context(patch.object(ephe, 'fixstar_ut', cancel_position))
            cleanup.enter_context(patch.object(ephe, 'fixstar2_mag', cancel_magnitude))
            try:
                birth(['Regulus'])
            except BaseException as error:
                output['identity/' + stage] = {
                    'same_error': error is marker,
                    'error': qualified_exception_class(type(error)),
                    'logs': logs,
                }
            else:
                raise AssertionError('caller error was lost: ' + stage)
    return output


class PublicSubjectFixedStarsDifferential(unittest.TestCase):
    def test_public_ephe_star_results_and_warnings_match_reference(self):
        differential(self, Path(__file__))


if __name__ == '__main__':
    if '--snapshot' in sys.argv:
        sys.path.insert(0, sys.argv[-1])
        print(json.dumps(snapshot(), ensure_ascii=True))
    else:
        unittest.main()
