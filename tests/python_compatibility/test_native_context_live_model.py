"""Canonical public context fields and extraction errors remain observable."""

import unittest
from kerykeion.context import serializer
from kerykeion.schemas.models import KerykeionPointModel


class NativeContextLiveModelEssential(unittest.TestCase):
    def test_public_point_xml_strips_controls_and_remains_live(self):
        class LivePoint(KerykeionPointModel):
            def model_dump(self, *args, **kwargs):
                raise AssertionError("model snapshot")

        point = LivePoint.model_construct(
            name="A\0\x01<&\t\n\r", quality="Cardinal", element="Fire",
            sign="Ari", sign_num=0, position=1.0, abs_pos=1.0,
            point_type="AstrologicalPoint",
        )
        first = serializer.kerykeion_point_to_context(point)
        self.assertTrue(first.startswith('<point name="A&lt;&amp;&#9;&#10;&#13;"'))
        point.name = "Changed & live"
        self.assertTrue(serializer.to_context(point).startswith('<point name="Changed &amp; live"'))


    def test_public_field_extraction_preserves_original_error(self):
        marker = ValueError("caller point field")
        cause = KeyError("caller cause")
        marker.__cause__ = cause
        marker.add_note("caller note")

        class SuppliedPoint(KerykeionPointModel):
            def __getattribute__(self, name):
                if name == "position":
                    raise marker
                return super().__getattribute__(name)

        point = SuppliedPoint.model_construct(
            name="Sun", quality="Cardinal", element="Fire", sign="Ari",
            sign_num=0, position=1.0, abs_pos=1.0, point_type="AstrologicalPoint",
        )
        with self.assertRaises(ValueError) as caught:
            serializer.kerykeion_point_to_context(point)
        self.assertIs(caught.exception, marker)
        self.assertIs(caught.exception.__cause__, cause)
        self.assertEqual(caught.exception.__notes__, ["caller note"])

    def test_public_xml_aliases(self):
        from xml.sax.saxutils import escape, quoteattr
        self.assertIs(serializer.escape, escape)
        self.assertIs(serializer.quoteattr, quoteattr)


if __name__ == "__main__":
    unittest.main()
