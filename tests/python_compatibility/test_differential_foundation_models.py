"""Public settings, exports and utilities against immutable 6.0.3, without astronomy."""

from __future__ import annotations

import contextlib
import importlib
import io
import json
import logging
import os
from pathlib import Path
import sys
import unittest
import warnings

sys.path.insert(0, str(Path(__file__).resolve().parent))
from failures import qualified_exception_class
from compatibility_paths import prepare_differential_candidate, real_backend, SOURCE_PYTHON, SOURCE_REPOSITORY, SOURCE_ROOT

ROOT = Path(__file__).resolve().parents[2]


def snapshot():
    import kerykeion
    from kerykeion import schemas
    from kerykeion.aspects.utils import difdeg2n
    from kerykeion.motion.state import classify_motion_state
    from kerykeion.settings import loader, translations
    from kerykeion.utilities import core

    results = {}

    def observe(label, operation):
        with warnings.catch_warnings(record=True) as caught:
            warnings.simplefilter('always')
            try:
                value = {'result': operation()}
            except Exception as error:
                value = {'error': qualified_exception_class(type(error))}
            value['warnings'] = [[type(item.message).__name__, str(item.message)] for item in caught]
        results[label] = value

    for name in ['AstrologicalSubject', 'KerykeionChartSVG', 'MakeSvgInstance', 'missing_public_export']:
        observe('package/' + name, lambda name=name: kerykeion.__getattr__(name))
    for name in ['LunationModel', 'OccultationModel', 'ACGLinePointModel', 'missing_public_export']:
        def model(name=name):
            value = schemas.__getattr__(name)
            return [value.__module__, value.__qualname__, list(value.model_fields)]
        observe('schemas/' + name, model)
    observe('schemas/dir', lambda: [name for name in schemas.__dir__() if not name.startswith('_')])

    overrides = [None, {}, {'EN': {'info': 'Changed', 'new': {'nested': 'value'}}},
                 {'language_settings': {'FR': {'info': 'Changed'}}}]
    for index, override in enumerate(overrides):
        observe('settings/load/' + str(index), lambda override=override: loader.load_settings_mapping(override))
        observe('translations/load/' + str(index), lambda override=override: translations.load_language_settings(override))
        for language in ['EN', 'FR', 'IT', 'XX', '']:
            observe('translations/pair/' + str(index) + '/' + language,
                    lambda language=language, override=override: translations.load_language_pair(language, override))
    for key, default, options in [
        ('celestial_points.Sun', '?', {'language': 'IT'}),
        ('missing.value', ['fallback'], {}),
        ('info', '?', {'language': 'XX'}),
        ('nested.key', '?', {'language_dict': {'nested': {'key': 'custom'}}}),
        ('nested.key', '?', {'language_dict': {}, 'fallback_dict': {'nested': {'key': 'fallback'}}}),
        ('info', '?', {'language_dict': {'info': None}}),
    ]:
        observe('translations/get/' + repr((key, options)),
                lambda key=key, default=default, options=options: translations.get_translations(key, default, **options))
    def independent():
        value = translations.load_language_settings()
        value['EN']['info'] = 'Modified by caller'
        return translations.load_language_settings()['EN']['info']
    observe('translations/independent', independent)

    for point in ['Sun', 'Moon', 'Mercury', 'Pluto', 'Mean_Node', 'unknown']:
        for speed in [None, -2.0, -0.01, 0.0, 0.01, 0.5, 1.0, 20.0]:
            observe('motion/' + repr((point, speed)),
                    lambda point=point, speed=speed: classify_motion_state(point, speed))
    for sample in [None, -0.1, 0.05, 0.2]:
        observe('motion/sampler/' + repr(sample),
                lambda sample=sample: classify_motion_state('Mercury', 0.05, speed_sampler=lambda _day: sample))
    for first, second in [(0, 0), (350, 10), (10, 350), (-360, 360), (180, 0), (0, 180)]:
        observe('geometry/' + repr((first, second)), lambda first=first, second=second: difdeg2n(first, second))
    for svg in ['', '<svg><path fill="red"/></svg>',
                '<svg><style>:root{--ink: red; --paper:#fff}</style><path fill="var(--ink)"/></svg>',
                '<svg><style>:root{--ink:red}</style><path fill="var(--missing, blue)"/></svg>']:
        observe('css/' + svg, lambda svg=svg: core.inline_css_variables_in_svg(svg))
    for level in ['debug', 'INFO', 'warning', 'error', 'critical', 'unknown']:
        def logging_level(level=level):
            root = logging.getLogger()
            previous, handlers = root.level, list(root.handlers)
            try:
                root.handlers.clear()
                core.setup_logging(level)
                return root.level
            finally:
                root.handlers[:] = handlers
                root.setLevel(previous)
        observe('logging/' + level, logging_level)
    return results


class FoundationsDifferential(unittest.TestCase):
    def test_public_delegation_and_shared_geometry_alias(self):
        from unittest.mock import patch

        sys.path.insert(0, str(ROOT / 'python'))
        from kerykeion import _native, schemas
        import kerykeion
        from kerykeion.aspects import utils
        from kerykeion.ephemeris_backend.backend import ephe
        from kerykeion.motion.state import classify_motion_state
        from kerykeion.settings import loader, translations
        from kerykeion.utilities import core

        for first, second in ((350.0, 10.0), (10.0, 350.0), (180.0, 0.0)):
            self.assertEqual(utils.difdeg2n(first, second), ephe.difdeg2n(first, second))
        for entry, method, args in [
            ('package_export_getattr', kerykeion.__getattr__, ('missing_public_export',)),
            ('schema_export', schemas.__getattr__, ('missing_public_export',)),
            ('schema_exports', schemas.__dir__, ()),
            ('settings_load_settings_mapping', loader.load_settings_mapping, ()),
            ('settings_load_language_settings', translations.load_language_settings, ()),
            ('settings_load_language_pair', translations.load_language_pair, ('EN',)),
            ('settings_get_translations', translations.get_translations, ('info', '?')),
            ('motion_policy', classify_motion_state, ('Sun', 1.0)),
            ('utility_inline_css_variables_in_svg', core.inline_css_variables_in_svg, ('<svg/>',)),
            ('utility_setup_logging', core.setup_logging, ('INFO',)),
        ]:
            with self.subTest(entry=entry), patch.object(_native, entry, side_effect=RuntimeError('native path')):
                with self.assertRaisesRegex(RuntimeError, 'native path'):
                    method(*args)

    def test_public_group_matches_reference(self):
        sys.path.insert(0, str(ROOT))
        from tools.rust_core.differential import run_children
        commands = {
            'source': [str(SOURCE_PYTHON), '-B', str(Path(__file__).resolve()), '--snapshot', str(SOURCE_ROOT)],
            'candidate': [sys.executable, '-B', str(Path(__file__).resolve()), '--snapshot'],
        }
        output = run_children(commands, dict(os.environ, KERYKEION_BACKEND=real_backend()), parallel=False)
        source, candidate = [json.loads(output[name]) for name in ['source', 'candidate']]
        self.assertEqual(set(source), set(candidate))
        for name in source:
            with self.subTest(case=name):
                self.assertEqual(source[name], candidate[name])


if __name__ == '__main__':
    if len(sys.argv) > 1 and sys.argv[1] == '--snapshot':
        sys.path.insert(0, str(ROOT))
        if len(sys.argv) > 2:
            from tools.rust_core.differential import verify_source
            source = Path(sys.argv[2])
            verify_source(source, SOURCE_REPOSITORY)
            sys.path.insert(0, str(source))
        else:
            prepare_differential_candidate()
        with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
            import kerykeion
            value = snapshot()
        print(json.dumps(value, ensure_ascii=False))
    else:
        unittest.main()
