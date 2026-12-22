"""Numerical values and public exception classes from chart scalar helpers."""
import datetime
import inspect
import json
from pathlib import Path
import subprocess
from unittest import TestCase, main

from kerykeion.charts import utils
from oracle_inputs import oracle_python, oracle_repository, oracle_source
from tests.python_compatibility.failures import qualified_exception_class

PIN = "f7608a1dee404afc16a440e4bf565eeeec46bcbd"
MODULE = "kerykeion/charts/utils.py"


def observe(chart_utils):
    """Call the installed helpers with ordinary numeric and timedelta operands."""
    cases = (
        ("hms_to_decimal_hours", (12, 30, 15)),
        ("hms_to_decimal_hours", (-5, 30, 0)),
        ("degree_difference", (350, 10)),
        ("degree_difference", (float("inf"), 0)),
        ("degree_difference", (float("inf"), float("inf"))),
        ("degree_difference", (float("nan"), 20)),
        ("degree_sum", (-1e-15, 0)),
        ("timedelta_to_decimal_hours", (datetime.timedelta(microseconds=-1),)),
        ("timedelta_to_decimal_hours", (datetime.timedelta(days=2, seconds=3, microseconds=999999),)),
        ("timedelta_to_decimal_hours", (None,)),
    )
    results = []
    for name, arguments in cases:
        try:
            value = getattr(chart_utils, name)(*arguments)
        except Exception as error:
            record = {"error": qualified_exception_class(type(error))}
        else:
            record = {"value": value.hex()}
        results.append([name, record])
    return results


class NativeChartScalarHelpers(TestCase):
    def test_normal_values_and_math_domain_errors_match_source(self):
        source = oracle_source()
        expected_module = subprocess.check_output(
            ["git", "-C", str(oracle_repository()), "show", f"{PIN}:{MODULE}"],
        )
        self.assertEqual((source / MODULE).read_bytes(), expected_module)
        driver = (
            "import datetime, json, sys\n"
            "sys.path.insert(0, sys.argv[1])\n"
            "from kerykeion.charts import utils\n"
            + inspect.getsource(qualified_exception_class)
            + "\n"
            + inspect.getsource(observe)
            + "\nprint(json.dumps(observe(utils)))\n"
        )
        reference = subprocess.run(
            [oracle_python(), "-I", "-B", "-c", driver, str(source)],
            cwd=Path(source),
            capture_output=True,
            text=True,
            timeout=30,
        )
        self.assertEqual(reference.returncode, 0, reference.stderr)
        actual = observe(utils)
        expected = json.loads(reference.stdout)
        for index, (candidate, oracle) in enumerate(zip(actual, expected, strict=True)):
            with self.subTest(case=index, operation=oracle[0]):
                self.assertEqual(candidate, oracle)


if __name__ == "__main__":
    main()
