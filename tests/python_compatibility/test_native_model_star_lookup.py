"""Public fixed-star matching and original result objects against Source 6.0.3."""

import json
from pathlib import Path
import sys
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
from installed_charts_support import differential, subject


def snapshot():
    owner = subject()
    first = owner.sun.model_copy(update={"name": "Regulus"})
    second = first.model_copy()
    owner.fixed_stars = [first, second]
    result = {query: (owner.find_fixed_star(query) is first)
              for query in ("Regulus", "REGULUS", " Regulus ", "\x1cRegulus\x1f")}
    result["absent"] = owner.find_fixed_star("not-a-star") is None
    first.name = "Spica"
    result["changed_first"] = owner.find_fixed_star("Spica") is first
    result["remaining_second"] = owner.find_fixed_star("regulus") is second
    for name, query in (
        ("  Alpha-Centauri  ", "alpha centauri"),
        ("  İ-CENTAURI  ", "i\u0307 centauri"),
        ("ΟΣ-CENTAURI", "ος centauri"),
        ("Straße", "STRASSE"),
        ("Alpha--Centauri", "alpha_centauri"),
        ("", ""),
    ):
        owner.fixed_stars = [first.model_copy(update={"name": name})]
        result["alias/" + name] = owner.find_fixed_star(query) is owner.fixed_stars[0]
    owner.fixed_stars = []
    result["empty"] = owner.find_fixed_star("Regulus") is None
    return result


class ModelStarLookup(unittest.TestCase):
    def test_public_lookup_matches_source(self):
        # ASCII information separators are outside the documented slug separators.
        differential(self, Path(__file__), expected_differences={"\x1cRegulus\x1f": (True, False)})

    def test_public_delegate_keeps_the_original_model_and_name(self):
        from kerykeion import _native
        owner = subject()
        token = object()
        with patch.object(_native, "model_find_fixed_star", return_value=token) as native:
            self.assertIs(owner.find_fixed_star("Regulus"), token)
            native.assert_called_once_with(stars=owner.fixed_stars, name="Regulus")


if __name__ == "__main__":
    if "--snapshot" in sys.argv:
        if sys.argv[-1]:
            sys.path.insert(0, sys.argv[-1])
        print(json.dumps(snapshot(), ensure_ascii=True))
    else:
        unittest.main()
