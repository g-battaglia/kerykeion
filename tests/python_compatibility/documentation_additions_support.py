"""Exact comparisons for public documentation additions and v7 wording.

The manifest identifies formerly absent documents and exact anchored insertions
in existing prose. Other documents are returned verbatim.
This helper imports no Kerykeion module and performs no calculation.
"""
import ast
from functools import cache
import hashlib
import inspect
import json
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]


@cache
def documentation_manifest():
    return json.loads((ROOT / "validation/references/python-documentation-additions.json").read_text())


@cache
def approved_documents():
    """Load reviewed text and require the manifest's immutable content digest."""
    manifest = documentation_manifest()
    documents = {}
    for path, symbols in manifest["files"].items():
        tree = ast.parse((ROOT / path).read_text())
        documents[path] = {}
        for symbol in symbols:
            node = tree
            for name in symbol.split("."):
                node = next(child for child in node.body
                            if isinstance(child, (ast.ClassDef, ast.FunctionDef)) and child.name == name)
            document = ast.get_docstring(node, clean=False)
            if not document:
                raise AssertionError("approved documentation is missing: " + symbol)
            documents[path][symbol] = document
    digest = hashlib.sha256(json.dumps(documents, sort_keys=True, ensure_ascii=True).encode()).hexdigest()
    if digest != manifest["added_documentation_sha256"]:
        raise AssertionError("approved documentation content changed without review")
    return documents


def reference_docstring(path, symbol, actual):
    """Project an exact approved addition to its original document.

    Runtime compilers may dedent docstrings. That whitespace normalization is
    used only to recognize an approved new document, never for existing prose.
    All other source/candidate documents retain the ordinary exact comparator.
    """
    if actual is None:
        return actual
    insertion = documentation_manifest()["existing_doc_insertions"].get(path, {}).get(symbol)
    if insertion is not None:
        anchor = insertion["after"]
        inserted = anchor + insertion["text"]
        return actual.replace(inserted, anchor, 1) if actual.count(inserted) == 1 else actual
    expected = approved_documents().get(path, {}).get(symbol)
    if expected is None:
        return actual
    if inspect.cleandoc(actual) != inspect.cleandoc(expected):
        raise AssertionError("unapproved documentation at " + path + ":" + symbol)
    return None


# Apply only to the pinned text, after its source identity is checked. A
# changed or missing phrase must fail before comparing the installed product.
_PRODUCT_WORDING = {
    "astrological_subject/factory.py": (
        ("Context manager that isolates Swiss Ephemeris configuration.",
         "Context manager that isolates ephemeris session configuration.", 1),
        ("The Swiss Ephemeris extrapolates for other dates using its",
         "The engine extrapolates for other dates using its", 1),
        ("with Swiss Ephemeris calculations. This includes handling special cases",
         "with the house calculations. This includes handling special cases", 1),
        ("The factory handles complex astrological calculations using the Swiss Ephemeris library,",
         "The factory handles complex astrological calculations using LibEphemeris,", 1),
        ("""    Thread Safety:
        This factory is not thread-safe due to its use of the Swiss Ephemeris library
        which maintains global state. Use separate instances in multi-threaded applications
        or implement appropriate locking mechanisms.""",
         """    Session state:
        The factory scopes observer and sidereal settings to the calculation.
        Avoid changing shared configuration during a request.""", 1),
    ),
    "heliacal/factory.py": (
        ("Swiss Ephemeris order: longitude FIRST, then latitude, then",
         "Supply longitude first, then latitude, then", 2),
    ),
    "occultations/factory.py": (
        ("It wraps the Swiss Ephemeris functions", "It wraps the native functions", 1),
        ("Search for lunar occultation events using the Swiss Ephemeris.",
         "Search for lunar occultation events using LibEphemeris.", 1),
        ("planet_id: Swiss Ephemeris planet identifier", "planet_id: planet identifier", 2),
    ),
    "planetary_returns/factory.py": (
        ("This class specializes in computing precise planetary return moments using the Swiss\n"
         "    Ephemeris library and creating complete astrological charts for those calculated times.",
         "This class uses LibEphemeris to compute return times and create charts at those instants.", 1),
        ("If True, search backward in time. Requires the\n"
         "                libephemeris backend; pyswisseph does not support this.",
         "If True, search backward in time.", 2),
    ),
    "moon_phase_details/utils.py": (
        ("Map Swiss Ephemeris eclipse flags", "Map eclipse flags", 2),
        ("Swiss Ephemeris receives its configured path on every call. Native defaults\n"
         "    preserve discovery and warm readers rather than forwarding an empty path.",
         "Native defaults preserve discovery and reuse open readers.", 1),
        ("Uses Swiss Ephemeris to find the next", "Uses LibEphemeris to find the next", 2),
        ("Uses binary search with Swiss Ephemeris", "Uses binary search with LibEphemeris", 1),
        ("distance using Swiss Ephemeris.", "distance using LibEphemeris.", 1),
    ),
    "utilities/core.py": (
        ("The numerical identifier used in Swiss Ephemeris calculations",
         "The numerical identifier used in ephemeris calculations", 1),
    ),
    "schemas/literals.py": (
        ("The Swiss Ephemeris extrapolates", "The engine extrapolates", 1),
    ),
    "schemas/models.py": (
        ("270=East (Swiss Ephemeris convention).", "270=East.", 1),
        ("Data comes from Swiss Ephemeris ``ephe.pheno_ut()``.", "Data comes from ``ephe.pheno_ut()``.", 1),
    ),
    "schemas/settings_models.py": (
        ("Celestial Point ID according to Pyswisseph", "Numeric identifier for the celestial point", 1),
    ),
    "eclipses/factory.py": (
        ("Saros series number (None on the swisseph backend or when the eclipse",
         "Saros series number (None when the eclipse", 2),
    ),
    "swisseph_setup/download.py:download_swisseph_data": (
        ("Download Swiss Ephemeris data files to *target*.", "Download the external data files to *target*.", 1),
    ),
    "swisseph_setup/download.py:main": (
        ("CLI entry point: download Swiss Ephemeris data files with license confirmation.",
         "Download external data files with license confirmation.", 1),
    ),
}


def expected_product_wording(relative, source):
    """Derive the exact v7 text from a verified Python reference file."""
    for original, updated, count in _PRODUCT_WORDING[relative]:
        if source.count(original) != count:
            raise AssertionError(f"Unexpected reference wording in {relative}: {original!r}")
        source = source.replace(original, updated)
    return source
