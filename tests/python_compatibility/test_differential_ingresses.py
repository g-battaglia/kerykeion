"""Public ingress events/periods with identical synthetic positions on both sides."""
from __future__ import annotations

from pathlib import Path
import sys
import unittest
import warnings

sys.path.insert(0, str(Path(__file__).resolve().parent))
from failures import qualified_exception_class

from test_differential_moon_phase_details import compare_snapshot, print_snapshot, BASE, ROOT, EventEphe, normalized, synthetic


class IngressEphe(EventEphe):
    """Manual linear, backward and there-and-back boundary crossings."""
    def __init__(self, *, scenario='linear', **kwargs):
        super().__init__(**kwargs)
        self.scenario = scenario
        self.flags = set()
        self.error = RuntimeError('synthetic ingress unavailable')

    def calc_ut(self, jd, body, flags=2):
        self.calculations += 1
        self.flags.add(flags)
        if self.fail:
            raise self.error
        t = jd - BASE
        if self.scenario == 'backward':
            raw = 61.0 - 7.0 * t + body * 30.0
        elif self.scenario == 'excursion':
            raw = 31.0 - 4.0 * (t - 3.0) ** 2 + body * 30.0
        else:
            raw = 29.0 + (t if t <= 2 else 4 - t if t <= 4 else t - 4) + body * 30.0
        if flags & self.FLG_SIDEREAL:
            raw -= 24.0
        return (raw % 360.0, 0.0, 1.25, 1.0, 0.0, 0.0), flags


def snapshot():
    from kerykeion.sign_ingresses.factory import SignIngressFactory as Factory
    result = {}

    def observe(label, invoke, *, scenario='linear', fail=False, calendar_error=False):
        provider = IngressEphe(scenario=scenario, fail=fail)
        if calendar_error:
            def refuse(*args):
                raise ValueError('supplied ingress calendar unavailable')
            provider.revjul = refuse
        with synthetic(provider), warnings.catch_warnings(record=True) as caught:
            warnings.simplefilter('always')
            try:
                value = invoke()
                records = value.periods if hasattr(value, 'periods') else value.ingresses
                answer = {'result': normalized(value), 'fields_set': sorted(value.model_fields_set),
                          'nested_fields_set': [sorted(record.model_fields_set) for record in records]}
                if records:
                    records[0].sign = 'mutable result'
                    answer['mutable_sign'] = records[0].sign
            except Exception as error:
                answer = {'error': qualified_exception_class(type(error)),
                          'same_callback_error': error is provider.error}
            answer['warnings'] = [[type(item.message).__name__, str(item.message)] for item in caught]
            answer['flags'] = sorted(provider.flags)
        result[label] = answer

    for periods in [False, True]:
        method = Factory.sign_periods_from_julian_day if periods else Factory.from_julian_day
        iso_method = Factory.sign_periods_from_iso_range if periods else Factory.from_iso_range
        for start, end in [(BASE, BASE + 6), (BASE + 1, BASE + 5), (BASE + 2.5, BASE + 3.5),
                           (BASE, BASE), (BASE + 1, BASE)]:
            observe('julian/' + repr((periods, start, end)), lambda method=method, start=start, end=end:
                    method(start, end, ['Mercury', 'Venus', 'Mercury']))
        for scenario in ['backward', 'excursion']:
            observe('scenario/' + repr((periods, scenario)), lambda method=method:
                    method(BASE, BASE + 6, ['Mercury']), scenario=scenario)
        observe('iso/' + str(periods), lambda method=iso_method:
                method('2000-01-01', '2000-01-06', ['Mercury']))
        observe('iso/offset/' + str(periods), lambda method=iso_method:
                method('2000-01-01T01:00:00+01:00', '2000-01-06T00:00:00Z', ['Mercury']))
        observe('iso/microseconds/' + str(periods), lambda method=iso_method:
                method('2000-01-01T00:00:00.123456Z', '2000-01-06T01:02:03.456789+01:00', ['Mercury']))
        observe('empty-planets/' + str(periods), lambda method=method: method(BASE, BASE + 6, []))
        observe('default-planets/' + str(periods), lambda method=method: method(BASE, BASE + 6))
        observe('sidereal/' + str(periods), lambda method=method:
                method(BASE, BASE + 6, ['Sun', 'Mercury'], 'Sidereal', 'LAHIRI'))
        observe('provider/failure/' + str(periods), lambda method=method:
                method(BASE, BASE + 6, ['Mercury']), fail=True)
        observe('calendar/failure/' + str(periods), lambda method=method:
                method(BASE, BASE + 6, ['Mercury']), calendar_error=True)
        observe('invalid/iso/' + str(periods), lambda method=iso_method:
                method('bad-date', '2000-01-06', ['Mercury']))
    for zodiac, mode in [('Bad', None), ('Sidereal', None), ('Sidereal', 'USER'), ('Sidereal', 'BAD')]:
        observe('invalid/zodiac/' + repr((zodiac, mode)), lambda zodiac=zodiac, mode=mode:
                Factory.from_julian_day(BASE, BASE + 6, ['Mercury'], zodiac, mode))
    observe('invalid/planets', lambda: Factory.from_julian_day(BASE, BASE + 6, ['Z', 'Unknown', 'Z']))
    return result


class IngressDifferential(unittest.TestCase):
    def test_public_group_matches_reference(self):
        compare_snapshot(self, Path(__file__))


if __name__ == '__main__':
    if len(sys.argv) > 1 and sys.argv[1] == '--snapshot':
        print_snapshot(snapshot)
    else:
        unittest.main()
