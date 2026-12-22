"""Essential native SVG metadata parser entry and application-only error parity."""

import ast
import builtins
import dataclasses
import subprocess
import unittest
from pathlib import Path
from unittest.mock import patch

from kerykeion import _native
from compatibility_paths import SOURCE_REPOSITORY
from kerykeion.charts import svg_metadata as metadata


class MetadataParsing(unittest.TestCase):
    def test_public_parsers_are_native(self):
        marker = object()
        for name in ("svg_metadata_points", "svg_metadata_indicators"):
            with patch.object(_native, name, return_value=marker):
                function = (metadata.parse_chart_points if name == "svg_metadata_points"
                            else metadata.parse_indicators)
                self.assertIs(function("<svg/>"), marker)

    def test_manual_tags_and_errors_match_source(self):
        source = subprocess.check_output(
            [
                "git",
                "-C",
                SOURCE_REPOSITORY,
                "show",
                "f7608a1dee404afc16a440e4bf565eeeec46bcbd:kerykeion/charts/svg_metadata.py",
            ],
            text=True,
        )
        candidate = Path(metadata.__file__).read_text()
        snapshots = []
        for text in (source, candidate):
            ns = {"__name__": metadata.__name__}
            exec(compile(text, "<metadata>", "exec"), ns)
            results = []
            for body in [
                '<g kr:node="ChartPoint" kr:slug="sun" kr:speed="0" kr:angularity="Ascendant:1.5" transform="rotate(-12 50.0 50.0)">',
                '<g kr:node="ChartPoint" kr:slug="sun" kr:speed="bad" transform="rotate(-12 50.0 50.0)">',
                '<g kr:node="ChartPoint" kr:slug="sun" kr:angularity="Ascendant:bad" transform="rotate(-12 50.0 50.0)">',
                '<g kr:node="Indicator" kr:slug="moon" transform="rotate(-10 50.0 50.0)">',
                '<g\u2003kr:node="ChartPoint" kr:slug="sun" kr:speed="1_0" transform="rotate(-12\u200350.0\u200350.0)">',
            ]:
                for name in ["parse_chart_points", "parse_indicators"]:
                    try:
                        results.append(
                            ("return", [dataclasses.asdict(v) for v in ns[name](body)])
                        )
                    except BaseException as error:
                        results.append(
                            (
                                "error",
                                type(error).__name__,
                                str(error),
                                error.__cause__,
                                error.__context__,
                                error.__suppress_context__,
                            )
                        )
            snapshots.append(results)
        self.assertEqual(*snapshots)
