"""Installed factory trace-view parity checks (step-2 tail).

Exercises the pinned source rule that the public subject factory renders
the ``Ephemeris trace`` DEBUG table on the factory logger after a
LibEphemeris calculation (one header plus one row per traced ephemeris
body in canonical order), while the analytical selection stays silent.
Runs against the installed wheel with an explicit LEB file; no Python
astronomy engine is imported.
"""

import importlib.abc
import logging
import os
import sys
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch


class RejectPythonAstronomy(importlib.abc.MetaPathFinder):
    """A Python engine import is an error, not a permitted hidden fallback."""

    def find_spec(self, fullname, path=None, target=None):
        if fullname.partition(".")[0] in {"libephemeris", "swisseph", "skyfield"}:
            raise AssertionError(f"forbidden Python engine import: {fullname}")
        return None


sys.meta_path.insert(0, RejectPythonAstronomy())
from kerykeion import AstrologicalSubjectFactory  # noqa: E402
from kerykeion.ephemeris_backend.backend import ephe, ephemeris_trace  # noqa: E402

LEB_FILE = os.environ.get("KERYKEION_LEB_FILE")

LOGGER = "kerykeion.astrological_subject.factory"


def birth_input(**overrides):
    base = dict(
        name="TraceView",
        year=2023,
        month=6,
        day=15,
        hour=12,
        minute=0,
        lng=12.5,
        lat=41.9,
        tz_str="Europe/Rome",
        online=False,
    )
    base.update(overrides)
    return base


def capture_records(level):
    """Attach a recording handler at ``level``, returning (records, restore)."""
    target = logging.getLogger(LOGGER)
    records = []

    class Recorder(logging.Handler):
        def emit(self, record):
            records.append(record)

    handler = Recorder()
    old_level = target.level
    target.addHandler(handler)
    target.setLevel(level)
    def restore():
        target.removeHandler(handler)
        target.setLevel(old_level)
    return records, restore


@unittest.skipUnless(LEB_FILE and Path(LEB_FILE).is_file(), "explicit LEB file unavailable")
class FactoryTraceViewTests(unittest.TestCase):
    """Source-exact DEBUG trace view on the LEB selection, silence elsewhere."""

    def test_leb_selection_logs_trace_header_and_sun_row(self):
        ephe.select_leb(LEB_FILE)
        with self.assertLogs(LOGGER, level="DEBUG") as logs:
            subject = AstrologicalSubjectFactory.from_birth_data(**birth_input())
        text = "\n".join(logs.output)
        self.assertIn("Ephemeris trace [TraceView]", text)
        expected_header = "  %-24s %8s  %s" % ("point", "deg", "backend")
        self.assertIn(expected_header, text)
        expected_sun = "  %-24s %8.2f  %s" % ("Sun", subject.sun.abs_pos, subject.sun.source)
        self.assertIn(expected_sun, text)
        self.assertEqual(subject.sun.source, "LEB")

    def test_trace_rows_follow_canonical_order(self):
        ephe.select_leb(LEB_FILE)
        with self.assertLogs(LOGGER, level="DEBUG") as logs:
            AstrologicalSubjectFactory.from_birth_data(**birth_input())
        text = "\n".join(logs.output)
        sun_at = text.index("  %-24s" % "Sun")
        moon_at = text.index("  %-24s" % "Moon")
        mars_at = text.index("  %-24s" % "Mars")
        self.assertLess(sun_at, moon_at)
        self.assertLess(moon_at, mars_at)

    def test_trace_records_preserve_format_operands_and_owner(self):
        ephe.select_leb(LEB_FILE)
        records, restore = capture_records(logging.DEBUG)
        try:
            with ephemeris_trace():
                ephe.calc_ut(2460111.0, 1)
                parent = ephe.get_trace_results()
                subject = AstrologicalSubjectFactory.from_birth_data(
                    **birth_input(name="Tracé Ω", active_points=["Moon", "Sun"])
                )
                self.assertEqual(ephe.get_trace_results(), parent)
        finally:
            restore()
        formats = {"Ephemeris trace [%s]", "  %-24s %8s  %s", "  %-24s %8.2f  %s"}
        rows = [(record.name, record.levelno, record.msg, record.args)
                for record in records if record.msg in formats]
        expected = [
            ("Ephemeris trace [%s]", ("Tracé Ω",)),
            ("  %-24s %8s  %s", ("point", "deg", "backend")),
            ("  %-24s %8.2f  %s", ("Sun", subject.sun.abs_pos, subject.sun.source)),
            ("  %-24s %8.2f  %s", ("Moon", subject.moon.abs_pos, subject.moon.source)),
        ]
        self.assertEqual(rows, [(LOGGER, logging.DEBUG, template, args)
                                for template, args in expected])

    def test_derived_and_geometry_points_have_no_rows(self):
        ephe.select_leb(LEB_FILE)
        with self.assertLogs(LOGGER, level="DEBUG") as logs:
            AstrologicalSubjectFactory.from_birth_data(
                **birth_input(active_points=["Sun", "Pars_Fortunae", "Descendant"])
            )
        row_lines = [
            line for line in "\n".join(logs.output).splitlines()
            if line.startswith("DEBUG:" + LOGGER + ":  ")
        ]
        self.assertTrue(any("Sun" in line for line in row_lines))
        self.assertFalse(any("Pars_Fortunae" in line for line in row_lines))
        self.assertFalse(any("Descendant" in line for line in row_lines))
        self.assertFalse(any("Ascendant" in line for line in row_lines))

    def test_analytical_selection_stays_silent_at_debug(self):
        ephe.select_analytical()
        records, restore = capture_records(logging.DEBUG)
        try:
            AstrologicalSubjectFactory.from_birth_data(**birth_input())
        finally:
            restore()
        self.assertFalse(
            [r for r in records if "Ephemeris trace" in r.getMessage()]
        )

    def test_leb_selection_stays_silent_when_debug_disabled(self):
        ephe.select_leb(LEB_FILE)
        records, restore = capture_records(logging.WARNING)
        try:
            AstrologicalSubjectFactory.from_birth_data(**birth_input())
        finally:
            restore()
        self.assertFalse(
            [r for r in records if "Ephemeris trace" in r.getMessage()]
        )

    def test_logger_failure_restores_outer_trace_and_allows_another_birth(self):
        ephe.select_leb(LEB_FILE)
        logger = logging.getLogger(LOGGER)
        failure = LookupError("original trace logger failure")
        failure.add_note("original logger note")

        class FailingTraceHandler(logging.Handler):
            def emit(self, record):
                if record.msg == "Ephemeris trace [%s]":
                    raise failure

        with ephemeris_trace():
            ephe.calc_ut(2460111.0, 1)
            expected = ephe.get_trace_results()
            self.assertEqual(expected, {1: "LEB"})
            handler = FailingTraceHandler()
            old_level = logger.level
            logger.addHandler(handler)
            logger.setLevel(logging.DEBUG)
            try:
                with self.assertRaises(LookupError) as caught:
                    AstrologicalSubjectFactory.from_birth_data(**birth_input(active_points=["Sun"]))
            finally:
                logger.removeHandler(handler)
                logger.setLevel(old_level)
            self.assertIs(caught.exception, failure)
            self.assertEqual(failure.__notes__, ["original logger note"])
            self.assertIsNone(failure.__cause__)
            self.assertIsNone(failure.__context__)
            self.assertEqual(ephe.get_trace_results(), expected)
            with self.assertLogs(LOGGER, level="DEBUG") as logs:
                subject = AstrologicalSubjectFactory.from_birth_data(**birth_input(active_points=["Sun"]))
            self.assertEqual(subject.sun.source, "LEB")
            self.assertTrue(any(record.msg == "Ephemeris trace [%s]" for record in logs.records))
            self.assertEqual(ephe.get_trace_results(), expected)
        self.assertEqual(ephe.get_trace_results(), {})

    def test_captured_planetary_trace_is_read_once_and_labels_the_result(self):
        ephe.select_leb(LEB_FILE)
        with ephemeris_trace():
            ephe.calc_ut(2460111.0, 1)
            parent = ephe.get_trace_results()
            with patch.object(ephe, 'get_trace_results', return_value={0: 'caller-trace'}) as read:
                subject = AstrologicalSubjectFactory.from_birth_data(**birth_input(active_points=['Sun']))
            read.assert_called_once_with()
            self.assertEqual(subject.sun.source, 'caller-trace')
            self.assertEqual(ephe.get_trace_results(), parent)
        self.assertEqual(ephe.get_trace_results(), {})

    def test_captured_planetary_trace_failure_preserves_cause_and_restores_owner(self):
        ephe.select_leb(LEB_FILE)
        failure = LookupError('original captured trace failure')
        failure.__cause__ = ValueError('original captured trace cause')
        failure.add_note('original captured trace note')
        with ephemeris_trace():
            ephe.calc_ut(2460111.0, 1)
            parent = ephe.get_trace_results()
            with patch.object(ephe, 'get_trace_results', side_effect=failure) as read:
                with self.assertRaises(LookupError) as caught:
                    AstrologicalSubjectFactory.from_birth_data(**birth_input(active_points=['Sun']))
            read.assert_called_once_with()
            self.assertIs(caught.exception, failure)
            self.assertIs(caught.exception.__cause__, failure.__cause__)
            self.assertEqual(caught.exception.__notes__, ['original captured trace note'])
            self.assertEqual(ephe.get_trace_results(), parent)
        self.assertEqual(ephe.get_trace_results(), {})

    def test_served_leb_coverage_retains_caller_order_and_metadata(self):
        ephe.select_leb(LEB_FILE)
        arguments = birth_input(active_points=['Sun', 'Moon', 'Mars'])
        original = AstrologicalSubjectFactory.from_birth_data(**arguments)
        window = SimpleNamespace(precision_class='caller-coverage', jd_start=2400000.0,
                                 jd_end=2500000.0, reviewed=False)
        events = []

        def trace():
            events.append('trace')
            return {1: 'LEB', 0: 'LEB', 999_999: 'LEB', 4: 'analytical'}

        def coverage(body, day):
            events.append((body, day.hex()))
            return window if body == 1 else None

        with (patch.object(ephe, 'get_trace_results', side_effect=trace),
              patch.object(ephe, 'get_body_coverage', side_effect=coverage),
              self.assertLogs(LOGGER, level='DEBUG') as logs):
            subject = AstrologicalSubjectFactory.from_birth_data(**arguments)

        day = original.julian_day.hex()
        self.assertEqual(events, ['trace', (1, day), (0, day)])
        self.assertEqual(subject.moon.precision_class, window.precision_class)
        self.assertEqual(subject.moon.ephemeris_coverage_start_jd, window.jd_start)
        self.assertEqual(subject.moon.ephemeris_coverage_end_jd, window.jd_end)
        self.assertIs(subject.moon.source_reviewed, False)
        self.assertEqual(subject.sun.precision_class, 'ephemeris')
        self.assertIsNone(subject.sun.ephemeris_coverage_start_jd)
        self.assertIsNone(subject.sun.ephemeris_coverage_end_jd)
        self.assertIsNone(subject.sun.source_reviewed)
        self.assertEqual([row.args[0] for row in logs.records if row.msg == '  %-24s %8.2f  %s'],
                         ['Sun', 'Moon', 'Mars'])
        for name in ('sun', 'moon', 'mars'):
            self.assertEqual(getattr(subject, name).abs_pos.hex(),
                             getattr(original, name).abs_pos.hex())

    def test_served_leb_coverage_error_exits_before_logging_and_restores_outer_trace(self):
        ephe.select_leb(LEB_FILE)
        failure = LookupError('original covered-body callback failure')
        cause = ValueError('original coverage cause')
        failure.__cause__ = cause
        failure.add_note('original coverage note')
        records, restore = capture_records(logging.DEBUG)
        try:
            with ephemeris_trace():
                ephe.calc_ut(2460111.0, 1)
                parent = ephe.get_trace_results()
                with patch.object(ephe, 'get_body_coverage', side_effect=failure) as coverage:
                    with self.assertRaises(LookupError) as caught:
                        AstrologicalSubjectFactory.from_birth_data(**birth_input(active_points=['Sun']))
                self.assertEqual(ephe.get_trace_results(), parent)
        finally:
            restore()
        coverage.assert_called_once()
        self.assertEqual(coverage.call_args.args[0], 0)
        self.assertIs(caught.exception, failure)
        self.assertIs(caught.exception.__cause__, cause)
        self.assertEqual(caught.exception.__notes__, ['original coverage note'])
        self.assertFalse([record for record in records if record.msg == 'Ephemeris trace [%s]'])
        self.assertEqual(ephe.get_trace_results(), {})


if __name__ == "__main__":
    unittest.main()
