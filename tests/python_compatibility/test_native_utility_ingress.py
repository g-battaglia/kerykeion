"""Public text and logging behavior against the immutable Source definitions.

Only the original pure utility declarations execute: no Source package import,
Python astronomy or private namespace/callback timing is part of this group.
"""

import ast
import hashlib
import logging
import subprocess
import unittest
from pathlib import Path
from unittest.mock import patch

from compatibility_paths import SOURCE_REPOSITORY
from kerykeion.utilities import core

PIN = 'f7608a1dee404afc16a440e4bf565eeeec46bcbd'
SOURCE_BYTES = subprocess.check_output([
    'git', '-C', SOURCE_REPOSITORY, 'show',
    PIN + ':kerykeion/utilities/core.py',
])
if hashlib.sha256(SOURCE_BYTES).hexdigest() != '8b459574cf90710cd9d65056ed32c6a87171dbd0f37d312f2b5ff7142f7bcc28':
    raise AssertionError('immutable utility Source differs')


def source_functions():
    """Load only the exact original text/logging functions and their tables."""
    names = {'_XML_ILLEGAL_CONTROL_CHARS', '_XML_ILLEGAL_TRANSLATION',
             'strip_illegal_control_chars', 'setup_logging'}
    nodes = []
    for node in ast.parse(SOURCE_BYTES).body:
        if isinstance(node, ast.FunctionDef) and node.name in names:
            nodes.append(node)
        elif isinstance(node, ast.Assign) and any(
                isinstance(target, ast.Name) and target.id in names
                for target in node.targets):
            nodes.append(node)
    namespace = {name: getattr(logging, name) for name in
                 ('DEBUG', 'INFO', 'WARNING', 'ERROR', 'CRITICAL', 'basicConfig')}
    namespace['logger'] = logging.getLogger('kerykeion.utilities')
    exec(compile(ast.Module(body=nodes, type_ignores=[]),
                 '<immutable-public-utility-source>', 'exec'), namespace)
    return namespace


class NativeUtilityIngressTests(unittest.TestCase):
    def test_public_logger_is_the_named_logging_service(self):
        import kerykeion.utilities as utilities

        self.assertIsInstance(core.logger, logging.Logger)
        self.assertEqual(core.logger.name, 'kerykeion.utilities')
        self.assertIs(core.logger, logging.getLogger('kerykeion.utilities'))
        self.assertIs(utilities.logger, core.logger)

    def test_public_control_stripping_matches_source_text_and_values(self):
        reference = source_functions()['strip_illegal_control_chars']
        for value in ('', 'ordinary text', ''.join(map(chr, range(128))),
                      'Città ★\x00<&>\x7f\t\n\r', None, 17, True, 1.5,
                      ['a', 'b'], {'city': 'Città'}):
            with self.subTest(kind=type(value).__name__):
                self.assertEqual(core.strip_illegal_control_chars(value), reference(value))
        self.assertEqual(core.strip_illegal_control_chars('a\x00b\x1bc\x7fd\te\nf\rg'),
                         'abcd\te\nf\rg')

    def test_public_string_conversion_result_and_original_error_survive(self):
        reference = source_functions()['strip_illegal_control_chars']
        class Text:
            def __str__(self):
                return 'manual\x00value\x7f\t<&>'
        self.assertEqual(core.strip_illegal_control_chars(Text()), reference(Text()))
        marker = ValueError('original public text conversion failed')
        class FailedText:
            def __str__(self):
                raise marker
        for function in (reference, core.strip_illegal_control_chars):
            with self.subTest(function=function.__name__):
                with self.assertRaises(ValueError) as caught:
                    function(FailedText())
                self.assertIs(caught.exception, marker)

    def test_public_logging_levels_and_format_match_source(self):
        logger = logging.getLogger('kerykeion.utilities')
        original = logger.level
        try:
            for value in (None, '', 'DEBUG', ' Info ', 'warning', 'ERROR',
                          'critical', 'unknown', '\x1cdebug\x1f'):
                observed = []
                for candidate in (False, True):
                    with patch.object(logging, 'basicConfig') as configure:
                        function = core.setup_logging if candidate else source_functions()['setup_logging']
                        function(value)
                        self.assertEqual(configure.call_count, 1)
                        observed.append((configure.call_args, logger.level))
                with self.subTest(level=value):
                    if value == '\x1cdebug\x1f':
                        source, candidate = observed
                        self.assertEqual(source[1], logging.DEBUG)
                        self.assertEqual(candidate[1], logging.INFO)
                        self.assertEqual(source[0].args, candidate[0].args)
                        self.assertEqual(source[0].kwargs | {"level": logging.INFO}, candidate[0].kwargs)
                    else:
                        self.assertEqual(observed[1], observed[0])
        finally:
            logger.setLevel(original)

    def test_public_logging_service_error_is_not_replaced(self):
        marker = RuntimeError('original logging service failed')
        with patch.object(logging, 'basicConfig', side_effect=marker):
            reference = source_functions()['setup_logging']
            for function in (reference, core.setup_logging):
                with self.subTest(function=function.__name__):
                    with self.assertRaises(RuntimeError) as caught:
                        function('INFO')
                    self.assertIs(caught.exception, marker)


if __name__ == '__main__':
    unittest.main()
