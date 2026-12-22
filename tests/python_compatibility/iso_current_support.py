"""Offline inputs for the installed ISO and current-time factories."""

from contextlib import contextmanager
from datetime import datetime, timezone
import json
import os
from pathlib import Path
from tempfile import TemporaryDirectory
import time
from unittest.mock import patch
from zoneinfo import ZoneInfo

from kerykeion import AstrologicalSubjectFactory

CITY = {"name": "Rome", "lat": "41.9028", "lng": "12.4964", "countryCode": "IT"}
NAMESPACE = json.dumps(["https://secure.geonames.org/searchJSON",
                        "https://secure.geonames.org/timezoneJSON"], separators=(",", ":"))


def _store(directory, key_parts, body):
    """Seed an existing native cache record using synthetic service data."""
    key = json.dumps(key_parts, separators=(",", ":"))
    digest = 0xcbf29ce484222325
    for byte in key.encode():
        digest = ((digest ^ byte) * 0x100000001b3) & ((1 << 64) - 1)
    record = {"version": 1, "key": key, "written_unix": int(time.time()),
              "ttl_days": 30, "body": body}
    (directory / f"{digest:016x}.json").write_text(json.dumps(record))


@contextmanager
def cached_geonames(*, city="Rome", nation="IT", username="custom-user",
                    payload=CITY, coordinates=("41.9028", "12.4964"),
                    timezone_payload=None, environment_username=None):
    """Use an invocation-local cache with distinct search and timezone keys."""
    if timezone_payload is None:
        timezone_payload = {"timezoneId": "Europe/Rome"}
    with TemporaryDirectory(prefix="kerykeion-iso-current-") as temp:
        base = Path(temp) / "locations"
        directory = base.with_name("locations_30d")
        directory.mkdir()
        if payload is not None:
            _store(directory, ["search", NAMESPACE, city, nation, username], {"geonames": [payload]})
        if coordinates is not None:
            _store(directory, ["timezone", NAMESPACE, *coordinates, username], timezone_payload)
        with patch.dict(os.environ, {"KERYKEION_GEONAMES_CACHE_NAME": str(base),
                                     "KERYKEION_GEONAMES_USERNAME": (username if environment_username is None
                                                                      else environment_username)}):
            yield directory


def current_at_local_time(test, **arguments):
    """Verify one sampled UTC instant and all published local calendar fields."""
    before = datetime.now(timezone.utc).replace(microsecond=0)
    subject = AstrologicalSubjectFactory.from_current_time(**arguments)
    after = datetime.now(timezone.utc)
    utc = datetime.fromisoformat(subject.iso_formatted_utc_datetime)
    local = datetime.fromisoformat(subject.iso_formatted_local_datetime)
    test.assertLessEqual(before, utc)
    test.assertLessEqual(utc, after)
    expected = utc.astimezone(ZoneInfo(subject.tz_str))
    test.assertEqual(local.isoformat(), expected.isoformat())
    test.assertEqual((subject.year, subject.month, subject.day, subject.hour, subject.minute),
                     (local.year, local.month, local.day, local.hour, local.minute))
    return subject, local
