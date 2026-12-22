"""Public subject nakshatra metadata and diagnostics with synthetic ephe."""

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
    from kerykeion.vedic import nakshatra_utils

    ephe = importlib.import_module('kerykeion.ephemeris_backend.backend').ephe
    output = {}

    def birth(**options):
        arguments = dict(name='Synthetic mansion division', year=2000, month=1, day=3,
                         hour=12, minute=34, seconds=17, city='Manual', nation='XX',
                         lng=0.0, lat=45.0, tz_str='UTC', online=False,
                         active_points=['Sun', 'Moon', 'Ascendant'],
                         calculate_lunar_phase=False, calculate_nakshatra=True)
        arguments.update(options)
        return factory.AstrologicalSubjectFactory.from_birth_data(**arguments)

    def project(model):
        points = [model.sun, model.moon, model.ascendant, *model.fixed_stars]
        return {'mode': model.nakshatra_ayanamsa,
                'offset': model.nakshatra_ayanamsa_value,
                'zodiac': model.zodiac_type,
                'points': [{'name': point.name, 'longitude': point.abs_pos,
                            'nakshatra': point.nakshatra, 'number': point.nakshatra_number,
                            'pada': point.nakshatra_pada, 'lord': point.nakshatra_lord,
                            'fields_set': sorted(point.model_fields_set)}
                           for point in points]}

    @contextlib.contextmanager
    def recording(abort=None):
        logs = []

        class Capture(logging.Handler):
            def emit(self, record):
                message = record.getMessage()
                if message.startswith(('Nakshatras ', 'calculate_nakshatra=')):
                    logs.append([record.levelname, message])
                    if abort is not None:
                        raise abort

        logger = logging.getLogger('kerykeion.astrological_subject.factory')
        previous = logger.level
        handler = Capture()
        logger.setLevel(logging.DEBUG)
        logger.addHandler(handler)
        try:
            yield logs
        finally:
            logger.removeHandler(handler)
            logger.setLevel(previous)

    def observe(label, **options):
        with subject_provider(SubjectEphe()), recording() as logs:
            try:
                result = {'value': project(birth(**options))}
            except BaseException as error:
                result = {'error': qualified_exception_class(type(error))}
            result['logs'] = logs
            output[label] = result

    observe('disabled', calculate_nakshatra=False)
    observe('tropical/default')
    observe('tropical/legacy', nakshatra_ayanamsa=None)
    observe('tropical/selected', nakshatra_ayanamsa='RAMAN')
    observe('tropical/user', nakshatra_ayanamsa='USER',
            custom_ayanamsa_t0=2451545.0, custom_ayanamsa_ayan_t0=24.25)
    observe('sidereal/default', zodiac_type='Sidereal', sidereal_mode='LAHIRI')
    observe('sidereal/ignored', zodiac_type='Sidereal', sidereal_mode='RAMAN', nakshatra_ayanamsa=None)

    configured = [(f'Configured mansion {index}', f'Configured deity {index}') for index in range(27)]
    with patch.object(nakshatra_utils, 'NAKSHATRAS', configured):
        observe('table/first')
        configured[:] = [(f'Renamed mansion {index}', f'Renamed deity {index}') for index in range(27)]
        observe('table/between-calls')
    for table in ([], [('Only mansion', 'Only deity')]):
        with patch.object(nakshatra_utils, 'NAKSHATRAS', table):
            observe('table/short/' + str(len(table)))
            observe('table/disabled/' + str(len(table)), calculate_nakshatra=False)

    def star(name, jd, flags):
        return (33.25, 4.5, 10.0, 0.125, 0.0, 0.0), name, flags

    with patch.object(ephe, 'fixstar_ut', star), patch.object(ephe, 'fixstar2_mag', lambda name: (1.75, name)):
        observe('stars/selected', active_fixed_stars=['Regulus'])
        observe('stars/sidereal', active_fixed_stars=['Regulus'], zodiac_type='Sidereal')

    for mode, operands in (('LAHIRI', (ephe.SIDM_LAHIRI,)), ('USER', (ephe.SIDM_USER, 2451545.0, 24.25))):
        calls = []

        def set_mode(*arguments):
            calls.append(['set', *arguments])

        def extended(day, flags):
            calls.append(['extended', flags])
            return flags, 24.25

        def mean(day):
            calls.append(['mean'])
            return 17.0

        with (subject_provider(SubjectEphe()), patch.object(ephe, 'set_sid_mode', set_mode),
              patch.object(ephe, 'get_ayanamsa_ut', mean), patch.object(ephe, 'get_ayanamsa_ex_ut', extended)):
            model = birth(nakshatra_ayanamsa=mode, custom_ayanamsa_t0=2451545.0,
                          custom_ayanamsa_ayan_t0=24.25)
        expected_flags = ephe.FLG_SWIEPH | ephe.FLG_SIDEREAL
        if calls != [['set', *operands], ['extended', expected_flags]]:
            raise AssertionError(f'{mode} rotation operation order differs: {calls!r}')
        if model.nakshatra_ayanamsa_value != 24.25:
            raise AssertionError(f'{mode} used the wrong ayanamsa value')
        output['rotation/operations/' + mode] = calls

    class CallerCancellation(BaseException):
        pass

    for label, options in [('selected', {}), ('legacy', {'nakshatra_ayanamsa': None}),
                           ('sidereal', {'zodiac_type': 'Sidereal'})]:
        for cancellation in (False, True):
            marker = CallerCancellation('caller logging cancelled') if cancellation else LookupError('caller logging failed')
            with subject_provider(SubjectEphe()), recording(marker) as logs:
                try:
                    birth(**options)
                except BaseException as error:
                    output['logging/error/' + label + '/' + str(cancellation)] = {
                        'same_error': error is marker,
                        'error': qualified_exception_class(type(error)), 'logs': logs,
                    }
                else:
                    raise AssertionError('caller logger failure was lost')

    for operation in ('set_sid_mode', 'get_ayanamsa_ex_ut'):
        for cancellation in (False, True):
            marker = CallerCancellation('caller rotation cancelled') if cancellation else ValueError('caller rotation failed')

            def fail(*arguments):
                raise marker

            with subject_provider(SubjectEphe()), patch.object(ephe, operation, fail), recording() as logs:
                try:
                    birth()
                except BaseException as error:
                    output[f'rotation/error/{operation}/{cancellation}'] = {
                        'same_error': error is marker,
                        'error': qualified_exception_class(type(error)), 'logs': logs,
                    }
                else:
                    raise AssertionError('caller rotation failure was lost')
    return output


class PublicSubjectNakshatrasDifferential(unittest.TestCase):
    def test_public_metadata_table_and_diagnostics_match_reference(self):
        def table_differences(reference):
            default = reference["tropical/default"]
            differences = {}
            for label, prefix in (("first", "Configured"), ("between-calls", "Renamed")):
                selected = default["value"]
                points = [
                    {**point, "nakshatra": f"{prefix} mansion {point['number'] - 1}"}
                    for point in selected["points"]
                ]
                altered = {**default, "value": {**selected, "points": points}}
                differences["table/" + label] = (altered, default)
            for size in (0, 1):
                before = {"error": "builtins.IndexError", "logs": default["logs"]}
                differences[f"table/short/{size}"] = (before, default)
            return differences

        differential(self, Path(__file__), expected_differences=table_differences)


if __name__ == '__main__':
    if '--snapshot' in sys.argv:
        sys.path.insert(0, sys.argv[-1])
        print(json.dumps(snapshot(), ensure_ascii=True))
    else:
        unittest.main()
