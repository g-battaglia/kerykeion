"""Cross-interface contracts for longitude events, using the installed data tier."""

import json
import shutil
import subprocess

import pytest
from kerykeion import LongitudeArc, LongitudeAspect, LongitudeCrossing, LongitudeEventsFactory


def test_mercury_crossings_and_julian_replay():
    """The April reversal must not collapse three visits into one result."""
    condition = LongitudeCrossing(longitude=20)
    result = LongitudeEventsFactory.from_iso_range("2024-01-01", "2024-12-31", "Mercury", condition)
    assert [c.speed < 0 for c in result.contacts] == [False, True, False]
    assert [c.at.iso_utc[:10] for c in result.contacts] == ["2024-03-21", "2024-04-15", "2024-05-05"]
    assert result == LongitudeEventsFactory.from_julian_day(result.start_jd, result.end_jd, "Mercury", condition)


def test_reject_invalid_geometry():
    """Never reinterpret invalid numbers as an empty successful result."""
    with pytest.raises(ValueError):
        LongitudeCrossing(longitude=360)
    with pytest.raises(ValueError):
        LongitudeAspect(target="Mars", angle=90, orb=-1)


@pytest.mark.cli
@pytest.mark.parametrize(
    "leaf,source,query,args",
    [
        ("crossings", "Saturn", LongitudeCrossing(longitude=15.5), ["--target", "15.5"]),
        ("crossings", "Mercury", LongitudeCrossing(longitude=20), ["--target", "20"]),
        ("longitude-windows", "Mars", LongitudeArc(start=358, end=2), ["--target", "358", "--end-longitude", "2"]),
        ("aspect-windows", "Jupiter", LongitudeAspect(target="Saturn", angle=90, orb=2),
         ["--target", "Saturn", "--angle", "90", "--orb", "2"]),
        ("aspect-windows", "Saturn", LongitudeAspect(target=255, angle=90, orb=1),
         ["--target", "255", "--angle", "90", "--orb", "1"]),
    ],
)
def test_cli_matches_model(leaf, source, query, args):
    """Compare every field with the model, not just displayed times."""
    cli = shutil.which("kerykeion")
    if not cli:
        pytest.skip("Install the native CLI to run parity tests")
    start, end = "2024-01-01", "2024-12-31"
    model = LongitudeEventsFactory.from_iso_range(start, end, source, query)
    raw = subprocess.check_output(
        [cli, "sky", leaf, "--from", start, "--to", end, "--source", source, *args, "-f", "json"]
    )
    assert json.loads(raw) == json.loads(model.model_dump_json())
