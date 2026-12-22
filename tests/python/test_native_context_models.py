"""Public context boundaries convert canonical model fields once."""

import ast
import inspect
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "python_compatibility"))
from installed_charts_support import subject
from kerykeion.context import serializer
from kerykeion.schemas.models import AstrologicalSubjectModel


class NativeContextModelsTests(unittest.TestCase):
    def test_leaf_family_has_only_direct_signature_delegates(self):
        from tools.rust_core.architecture import inspect_python

        names = (
            "kerykeion_point_to_context", "lunar_phase_to_context", "aspect_to_context",
            "point_in_house_to_context", "element_distribution_to_context",
            "quality_distribution_to_context",
        )
        for name in names:
            text = inspect.getsource(getattr(serializer, name))
            with self.subTest(name=name):
                self.assertEqual(inspect_python(text, "python/kerykeion/context/serializer.py", {}), [])
                node = ast.parse(text).body[0]
                self.assertEqual(len(node.body), 2)
                self.assertIsInstance(node.body[1], ast.Return)


    def test_declared_subject_changes_between_calls_without_model_dump(self):
        class SuppliedSubject(AstrologicalSubjectModel):
            def model_dump(self, *args, **kwargs):
                raise AssertionError("Python serializer is not a native input path")

        supplied = SuppliedSubject.model_construct(**subject().__dict__)
        first = serializer.astrological_subject_to_context(supplied)
        self.assertIn('<point name="Sun"', first)
        supplied.name = "Changed & supplied"
        supplied.sun.abs_pos = 281.25
        changed = serializer.to_context(supplied)
        self.assertIn('<chart name="Changed &amp; supplied">', changed)
        self.assertNotEqual(changed, first)
        self.assertEqual(changed, serializer.astrological_subject_to_context(supplied))


if __name__ == "__main__":
    unittest.main()
