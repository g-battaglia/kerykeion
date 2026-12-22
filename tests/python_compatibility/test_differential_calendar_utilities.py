"""Public calendar utilities against independent immutable 6.0.3 children."""
from __future__ import annotations

import contextlib
import inspect
import io
import json
import os
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from failures import qualified_exception_class
from compatibility_paths import real_backend, SOURCE_PYTHON, SOURCE_REPOSITORY, SOURCE_ROOT

ROOT = Path(__file__).resolve().parents[2]
ENTRIES = {
    "resolve_subject_birth_datetime": "calendar_subject_birth",
    "resolve_subject_local_moment": "calendar_subject_local",
    "format_astronomical_iso_date": "calendar_date", "civil_leap_year": "calendar_leap",
    "jd_to_iso_date": "calendar_jd_date", "jd_to_iso_datetime": "calendar_jd_datetime",
    "civil_jd": "calendar_civil_jd", "parse_astronomical_iso_moment": "calendar_parse",
    "format_iso_display": "calendar_display", "extract_year_from_iso": "calendar_year",
    "format_timedelta_hhmm": "calendar_duration", "format_ancient_iso": "calendar_ancient",
    "datetime_to_julian": "calendar_datetime_jd", "julian_to_datetime": "calendar_jd_python_datetime",
}


def snapshot(group):
    import math
    from datetime import datetime, timedelta, timezone
    from types import SimpleNamespace
    from unittest.mock import patch
    from zoneinfo import ZoneInfo
    from kerykeion.ephemeris_backend import backend
    from kerykeion.utilities import core

    results = {}

    def canonical(value):
        if isinstance(value, datetime):
            return ["datetime", value.isoformat(), value.fold]
        if isinstance(value, float):
            return ["float", value.hex()]
        if isinstance(value, (list, tuple)):
            return [canonical(item) for item in value]
        return [type(value).__name__, value]

    def observe(label, function, *args):
        try:
            results[label] = {"value": canonical(function(*args))}
        except Exception as error:
            # Ordinary errors emitted by Kerykeion stay exact. C argument/type
            # protocol wording and runtime-version diagnostics are not an oracle.
            results[label] = {"error": qualified_exception_class(type(error))}

    if group == "civil":
        for name in ENTRIES:
            results["declaration/" + name] = [str(inspect.signature(getattr(core, name))), inspect.getdoc(getattr(core, name))]
        for year in [-400, -100, -4, -1, 0, 1, 1900, 2000, 2026, True, False]:
            observe("leap/" + repr(year), core.civil_leap_year, year)
            observe("date/" + repr(year), core.format_astronomical_iso_date, year, 2, 29)
        for fields in [(0,-1,0),(-550,10,7),(1,13,50),(9223372036854775807,1,1),(-9223372036854775808,1,1)]:
            observe("date/" + repr(fields), core.format_astronomical_iso_date, *fields)
        for fields in [(-550,10,7,12.5),(0,2,29,0.0),(1,1,1,0.0),(2025,2,29,0.0),(2026,13,1,0.0),(2026,-1,1,0.0),(2026,1,-2,24.0),(2026,1,0,24.0)]:
            observe("civil-jd/"+repr(fields),core.civil_jd,*fields)
        for value in ["2026-06-04", "-0550-10-07", "0000-02-29", "0001-02-29", "-0001-02-29", "-0004-02-29",
                      "2026-03-04T12:30:59.123456789", "2026-03-04T12:30:22.99999999999", "2026-03-04T12:30:59.99999999999999999",
                      "2026-03-04T12:30Z", "2026-03-04+01:00", "2026-03-04T12:xx", "2026-03-04T12:30:5Z",
                      "2026-03-04T12:30:59.", "2026-03-04T12:30:59.5tail", "2026-03-04T24:00", "2026-13-04",
                      "2026-02-31", "2026-01-00", "1234567-01-01", " ٢٠٢٦-٠٦-٠٤ ١٢:٣٠:٠٠.٥  ",
                      "\x1c2026-06-04\x1f", "2026-1-01", "2026-01-01t12:00", "'bad'"]:
            observe("parse/" + value, core.parse_astronomical_iso_moment, value)
        for hour in [-48.5, -1.5/3600, -0.5/3600, 0, 0.5/3600, 1.5/3600, 86399.49/3600, 86399.5/3600, 24, 49]:
            for offset in [0.0, -0.0, 1.5/3600, -0.5/3600, -0.01, 1.99999999]:
                observe("ancient/" + repr((hour,offset)), core.format_ancient_iso, -1,12,31,hour,offset)
        for seconds in [-100000,-91,-60.5,-31,-30.5,-29.5,0,29.999999,30,30.000001,90,150,86400]:
            observe("duration/" + repr(seconds), core.format_timedelta_hhmm, timedelta(seconds=seconds))
        for days in [-999999999, -500000000, -104250, 104250, 500000000, 999999999]:
            for seconds in [0,29,30,86399]:
                for micros in [0,1,499999,999999]:
                    value = timedelta(days=days, seconds=seconds, microseconds=micros)
                    observe("duration/" + repr((days,seconds,micros)), core.format_timedelta_hhmm, value)
        subjects = [SimpleNamespace(), SimpleNamespace(year=2026,month=6,day=4,hour=12,minute=30),
                    SimpleNamespace(year=-550,month=10,day=7,hour=12,minute=30,iso_formatted_local_datetime="-0550-10-07T12:30:59.5tail"),
                    SimpleNamespace(year=2026,month=2,day=31,hour=12,minute=0),
                    SimpleNamespace(year=2026,month=1,day=1,hour=24,minute=0),
                    SimpleNamespace(iso_formatted_local_datetime="2026-06-04T12:30:59.5+02:00"),
                    SimpleNamespace(iso_formatted_local_datetime="-0550-10-07T12:30:59.5+02:00"),
                    SimpleNamespace(iso_formatted_local_datetime="",iso_formatted_utc_datetime="2026-06-04T10:30:59Z"),
                    SimpleNamespace(iso_formatted_local_datetime="bad-date")]
        for index, subject in enumerate(subjects):
            for name in ["resolve_subject_birth_datetime","resolve_subject_local_moment"]:
                observe("subject/" + name + "/" + str(index), getattr(core,name), subject)
    elif group == "display":
        modern = ["2023-06-15 14:30:12+01:30", "2023-06-15T00:30:12-01:30", "0001-01-01T00:00:00+23:00",
                  "9999-12-31T23:59:59-23:00", "2023-06-15T14:30+01:30", "2023-06-15T14+01", "2023-06-15T14Z", "2023-06-15",
                  "0001-01-01T02:03:04", "1900-02-28T12:34:56", "2023-06-15 14:30:12",
                  "2023-06-15T14:30:12.123456789+01:30:15", "2023-06-15T14:30:12+01:30:15.125",
                  "2023-06-15T14:30:12-00:00:15.000001", "2023-06-15T14:30:12+00:00:00.5",
                  "2023-06-15T14:30:12+01:99", "2023-06-15T14:30:12Z", "2023-06-15T14:30:12", "2023-01-01T24:00:00",
                  "20230615","00010101","99991231","20000229","20240229","2023-W24-4","2020-W53-7","2021-W01-1","0001-W01-1","9999-W52-1"]
        for separator in ["é", "☃", "🌓", "\u200b"]:
            modern += [f"2023-06-15{separator}14:30:12.123456+01:30:15.5", f"2023-06-15{separator}14"]
        formats = ["%Y-%m-%d %H:%M:%S|%z|%:z|%Z", "%Y|%C|%y|%a|%A|%b|%B|%c|%x|%X|%j|%U|%W|%G|%V|%u|%w|%s",
                   "%%Y|%%f|%%z|%%:z|%%Z|%Q|%", "🌓 prefix\0%Y\0%m", "", "%f|%z|%:z|%Z|%%f|%%z|%%Y"]
        ancient = ["-0500-3-2T1:2:3.4+01:30", "0000-3", "-raw-month-dayThour:minute:second+tail", "0000-99-88T77:66:55Z",
                   "-0500-03-21 12:00:00", "-0500-03-21T", "-0500-03-21T12:00:00+01-02", "-0500-03-21T1:%M:%S",
                   "0000-W24-4", "0000-01-01T12", "0000-01-01 12:30"]
        for value in modern + ancient:
            for fmt in formats + ["%Y|%m|%d|%H|%M|%S|%%Y|%A"]:
                observe("format/" + repr((value,fmt)), core.format_iso_display, value, fmt)
        for value in ["2026-06-04T12:30:59+02:00", "0001-01-01", "-0500-03-21T12:00:00+01:35", "0000-02-29T12:30:59.5-04:30", "-0000-01-01", "-2_026-01-01", "-٢٠٢٦-٠٢-٠٣T١٢:٣٠:٥٩", "0000bad"]:
            observe("year/"+value,core.extract_year_from_iso,value)
        # Parser error text belongs to the runtime's primitive diagnostics. The
        # public operation must still reject every invalid modern date/shape.
        for value in ["2023-02-30T00:00:00","2023-13-01T00:00:00","2023-01-01T00:00:60","not-a-date",
                      "2023-01-01T00:00:00z","2023-01-01T00:00:00+99:00","2023-01-01T00:00:00+é01","2023-01-01T00:00:00+0100rogue",
                      "20230229","20231301","20230000","00000101","2021-W53-1","2023-W00-1","2023-W24-0","2023-W24-8",
                      "2023-06-15🌓🌓14:30:12"]:
            try:
                core.format_iso_display(value,"%Y")
            except ValueError:
                results["invalid/"+value] = True
            else:
                results["invalid/"+value] = False
    elif group == "julian":
        for year in [1,4,100,400,1500,1582,1900,2000,9999]:
            for month,day in [(1,1),(2,28),(3,1),(12,31)]:
                for clock in [(0,0,0,0),(1,2,3,1),(12,30,59,999999),(23,59,59,999999)]:
                    value=datetime(year,month,day,*clock)
                    label=repr((year,month,day,clock))
                    observe("to-jd/"+label,core.datetime_to_julian,value)
                    observe("from-jd/"+label,core.julian_to_datetime,core.datetime_to_julian(value))
        for offset in [0,0.5,-0.5,3600,-3600,86399,-86399]:
            for value in [datetime(1,1,1,tzinfo=timezone(timedelta(seconds=offset))),
                          datetime(2026,10,12,12,30,59,123456,tzinfo=timezone(timedelta(seconds=offset))),
                          datetime(9999,12,31,23,59,59,tzinfo=timezone(timedelta(seconds=offset)))]:
                observe("offset/"+repr((value.isoformat(),offset)),core.datetime_to_julian,value)
        for fold in [0,1]:
            observe("zone/fold/"+str(fold),core.datetime_to_julian,datetime(2026,10,25,2,30,fold=fold,tzinfo=ZoneInfo("Europe/Rome")))
        for jd in [-100000.5,-0.5,0.0,0.5,1721424.5,0,True,False,math.nextafter(1721425.5,-math.inf),1721425.5,math.nextafter(1721425.5,math.inf),
                   1721484.5,2299159.5,2299160.5,2451544.5,2451544.9999999995,2451545.4999999995,2451545.5,5373483.5,5373484.499999999]:
            observe("jd/"+repr(jd),core.julian_to_datetime,jd)
    elif group == "provider":
        class Calendar:
            JUL_CAL=0
            GREG_CAL=1
            def __init__(self,fields=(-550,10,7,12.5),error=None):
                self.fields,self.error,self.calls=fields,error,[]
            def julday(self,*args):
                self.calls.append(["julday",list(args)])
                if self.error is not None: raise self.error
                return 123.5
            def revjul(self,*args):
                self.calls.append(["revjul",list(args)])
                if self.error is not None: raise self.error
                return self.fields
        for name,args in [("civil_jd",(-550,10,7,12.5)),("civil_jd",(0,2,29,0.0)),("civil_jd",(1,1,1,0.0)),
                          ("jd_to_iso_date",(1721425.0,)),("jd_to_iso_date",(1721425.5,)),("jd_to_iso_datetime",(1721425.5-0.25/86400,))]:
            calendar=Calendar()
            with patch.object(backend,"ephe",calendar):
                observe("provider/"+repr((name,args)),getattr(core,name),*args)
            results["calls/"+repr((name,args))]=calendar.calls
            for failure_class in [ValueError, KeyboardInterrupt]:
                failure=failure_class("calendar callback failed")
                calendar=Calendar(error=failure)
                with patch.object(backend,"ephe",calendar):
                    try: getattr(core,name)(*args)
                    except BaseException as error:
                        results["identity/"+repr((name,args,failure_class.__name__))]=error is failure
        # A provider replacement during the public calendar callback cannot
        # change the already-captured provider for that operation.
        calendar=Calendar()
        original=calendar.revjul
        def replacing(*args):
            backend.ephe=Calendar(fields=(1,1,1,0.0))
            return original(*args)
        calendar.revjul=replacing
        with patch.object(backend,"ephe",calendar):
            observe("capture-once",core.jd_to_iso_datetime,123.5)
    return results


class CalendarUtilitiesDifferential(unittest.TestCase):
    def compare_group(self,group):
        sys.path.insert(0,str(ROOT))
        from tools.run_python_tests import installed_native
        from tools.rust_core.differential import run_children
        file = str(Path(__file__).resolve())
        candidate = [sys.executable, "-I", "-B", file, "--snapshot", group]
        if installed_native() is not None:
            candidate.append("--installed")
        commands = {
            "source": [str(SOURCE_PYTHON), "-I", "-B", file, "--snapshot", group, str(SOURCE_ROOT)],
            "candidate": candidate,
        }
        output=run_children(commands,dict(os.environ,KERYKEION_BACKEND=real_backend()),parallel=False)
        source,candidate=[json.loads(output[name]) for name in ["source","candidate"]]
        self.assertEqual(set(source),set(candidate))
        non_iso_spellings = {
            "parse/ ٢٠٢٦-٠٦-٠٤ ١٢:٣٠:٠٠.٥  ": 12.50013888888889,
            "parse/\x1c2026-06-04\x1f": 0.0,
        }
        for name in source:
            with self.subTest(case=name):
                if name == "from-jd/(9999, 12, 31, (23, 59, 59, 999999))":
                    self.assertEqual(source[name], {"error": "builtins.ValueError"})
                if name in non_iso_spellings:
                    self.assertEqual(source[name], {"value": [
                        ["int", 2026], ["int", 6], ["int", 4],
                        ["float", non_iso_spellings[name].hex()],
                    ]})
                    self.assertEqual(candidate[name], {
                        "error": "kerykeion.schemas.exceptions.KerykeionException",
                    })
                    continue
                self.assertEqual(source[name], candidate[name])
                if name.startswith(("invalid/","identity/")): self.assertTrue(candidate[name])

    def test_civil_anchors_parsing_and_exact_durations(self): self.compare_group("civil")
    def test_public_iso_display_and_years(self): self.compare_group("display")
    def test_gregorian_julian_conversion_and_timezone_offsets(self): self.compare_group("julian")
    def test_capture_once_calendar_provider_and_original_errors(self): self.compare_group("provider")



if __name__=="__main__":
    if len(sys.argv)>1 and sys.argv[1]=="--snapshot":
        sys.path.insert(0,str(ROOT))
        if len(sys.argv) == 3:
            sys.path.insert(0, str(ROOT / "python"))
        elif sys.argv[3] == "--installed":
            from tools.run_python_tests import installed_native
            if installed_native() is None:
                raise ValueError("installed snapshot requires native admission")
        else:
            from tools.rust_core.differential import verify_source
            source=Path(sys.argv[3]);verify_source(source,SOURCE_REPOSITORY);sys.path.insert(0,str(source))
        with contextlib.redirect_stdout(io.StringIO()),contextlib.redirect_stderr(io.StringIO()):
            value=snapshot(sys.argv[2])
        print(json.dumps(value,ensure_ascii=True))
    else:unittest.main()
