"""Deterministic, offline end-to-end CLI workloads shared by both engines.

Only synthetic birth inputs are stored. All calculated output stays transient.
The v6 application pin is the baseline; V1 is explicitly selected only on Rust
where the newer default would otherwise compare two different scoring rules.
"""
from __future__ import annotations


PROFILES = {
    "first": {"name": "Benchmark Ada", "date": "1990-07-15", "time": "18:00",
              "lat": 51.5074, "lng": -0.1278, "tz_str": "Europe/London", "online": False},
    "second": {"name": "Benchmark Bob", "date": "1985-03-20", "time": "09:30",
               "lat": 41.9028, "lng": 12.4964, "tz_str": "Europe/Rome", "online": False},
}

# These routes intentionally have no deterministic, equivalent benchmark here.
# This is a workload matrix, not a claim to exercise every option combination.
EXCLUSIONS = {
    "now": "Wall-clock inputs differ between process launches.",
    "status": "Version, installation and backend provenance intentionally differ.",
    "subject save/list/path/show/verify": "Profile administration and persistent writes are outside calculation timings.",
    "call --list": "The Rust public surface includes the intentional V2 API extension.",
    "online GeoNames": "Network/service latency is not a reproducible local engine comparison.",
    "V2 scoring": "Python 6.0.3 has no equivalent; compare explicit legacy V1 instead.",
}


def cases() -> list[dict]:
    """Return fresh argv lists with profile placeholders resolved by the runner."""
    rows = []

    def add(name, family, argv, fmt="json", candidate_extra=()):
        """Append one workload; candidate-only flags select equivalent legacy rules."""
        rows.append({"id": name, "family": family, "argv": [*argv, "-f", fmt],
                     "format": fmt, "candidate_extra": list(candidate_extra)})

    birth = ["--name", "Benchmark Ada", "--date", "1990-07-15", "--time", "18:00",
             "--lat", "51.5074", "--lng", "-0.1278", "--tz", "Europe/London", "--offline"]
    location = ["--lat", "51.5074", "--lng", "-0.1278", "--tz", "Europe/London"]
    subject = ["-s", "{first}"]
    pair = [*subject, "-S", "{second}"]
    month = ["--from", "2026-01-01", "--to", "2026-02-01"]

    for fmt in ("json", "text", "xml", "svg"):
        add(f"natal.{fmt}", "natal", ["natal", *birth], fmt)
    # Each variant replaces the relevant argument rather than relying on a
    # parser's duplicate-option precedence. BCE needs extended data coverage.
    variants = {
        "bce": {"--date": "-0044-07-15", "--tz": "Etc/UTC"},
        "polar": {"--lat": "78.2232", "--lng": "15.6469", "--tz": "Arctic/Longyearbyen"},
        "sidereal": {"--zodiac": "Sidereal", "--sidereal-mode": "LAHIRI"},
        "whole_sign": {"--houses": "W"},
        "topocentric": {"--perspective": "Topocentric", "--altitude": "250"},
        "heliocentric": {"--perspective": "Heliocentric"},
        "ten_points": {"--points": "Sun,Moon,Mercury,Venus,Mars,Jupiter,Saturn,Uranus,Neptune,Pluto"},
    }
    for name, replacements in variants.items():
        args = birth.copy()
        for key, value in replacements.items():
            if key in args:
                args[args.index(key) + 1] = value
            else:
                args.extend([key, value])
        if name == "bce":
            # An equals-form value cannot be mistaken for a new option by
            # argparse when the astronomical year starts with a minus sign.
            index = args.index("--date")
            args[index:index + 2] = ["--date=" + args[index + 1]]
        add("natal." + name, "natal", ["natal", *args])
    for name, extra in {
        "classic": ["--style", "classic"],
        "dark": ["--theme", "dark"],
        "italian": ["--chart-language", "IT"],
        "wheel": ["--svg-variant", "wheel"],
        "aspect_grid": ["--svg-variant", "aspect-grid"],
    }.items():
        add("svg." + name, "rendering", ["natal", *birth, *extra], "svg")

    charts = {
        "synastry": ["synastry", *pair],
        "composite": ["composite", *pair],
        "transit": ["transit", *subject, *location, "--offline", "--to-date", "2026-06-04", "--to-time", "12:00"],
        "solar_return": ["return", *subject, "--type", "Solar", "--year", "2026"],
        "lunar_return": ["return", *subject, "--type", "Lunar", "--year", "2026"],
        "progression": ["progression", *subject, "--target-year", "2026"],
    }
    for name, args in charts.items():
        # The reference's synastry convenience computes a legacy relationship
        # score even when SVG output does not display it. Match that work too.
        candidate_extra = ("--score-version", "v1") if name == "synastry" else ()
        for fmt in ("json", "svg"):
            add(f"{name}.{fmt}", "charts", args, fmt, candidate_extra)

    for name, args in {
        "aspects.natal": ["aspects", *subject],
        "aspects.synastry": ["aspects", *pair],
        "aspects.declinations": ["aspects", *subject, "--declinations"],
        "dominants.default": ["dominants", *subject],
        "dominants.breakdown": ["dominants", *subject, "--score-breakdown"],
        "moon.context": ["moon", *subject],
    }.items():
        add(name, "analysis", args)
    add("relationship.v1", "analysis", ["relationship-score", *pair],
        candidate_extra=["--score-version", "v1"])

    techniques = {
        "profections": ["--target-date", "2026-06-04", "--years-before", "3", "--years-after", "4"],
        "firdaria": ["--target-date", "2026-06-04", "--life-cap-years", "100"],
        "zr": ["--target-date", "2026-06-04", "--life-cap-years", "100", "--levels", "2"],
        "receptions": [], "horary": [], "midpoints": [],
        "directions": ["--max-years", "100", "--rate", "ptolemy"],
        "acg": ["--step", "1"],
        "heliacal": ["--count", "1", "--planets", "Venus"],
        "relocate": ["--new-lat", "40.7128", "--new-lng", "-74.006", "--new-city", "New York", "--new-tz", "America/New_York"],
        "nodes": ["--planets", "Mars,Jupiter"],
        "house-comparison": ["-S", "{second}"],
        "solar-arc": ["--target-year", "2026"],
        "fixed-stars": [],
    }
    for name, extra in techniques.items():
        add("technique." + name, "techniques", ["technique", name, *subject, *extra])
    add("directions.naibod", "techniques", ["technique", "directions", *subject, "--rate", "naibod", "--max-years", "100"])
    add("solar_arc.aspects", "techniques", ["technique", "solar-arc", *subject, "--target-year", "2026", "--compute-aspects"])

    searches = {
        "sun-times": [*location, "--from", "2026-06-04"],
        "hours": [*location, "--from", "2026-06-04"],
        "voc": ["--from", "2026-01-01", "--to", "2026-01-03", "--tz", "Europe/London"],
        "eclipses": [*subject, "--start-year", "2026", "--count", "2"],
        "lunations": month,
        "ingresses": [*month, "--planets", "Sun,Moon,Mercury"],
        "stations": ["--from", "2026-01-01", "--to", "2027-01-01", "--planets", "Mercury"],
        "mundane": [*month, "--planets", "Sun,Moon,Mercury"],
        "phenomena": [*subject, "--planets", "Mercury,Venus,Mars"],
        "occultations": [*subject, "--planet", "Venus", "--count", "1"],
    }
    for name, extra in searches.items():
        add("sky." + name, "sky", ["sky", name, *extra])
    add("sky.ingress_periods", "sky", ["sky", "ingresses", *month, "--planets", "Moon", "--periods"])
    add("sky.station_periods", "sky", ["sky", "stations", "--from", "2026-01-01", "--to", "2027-01-01", "--planets", "Mercury", "--periods"])

    add("ephemeris.month", "series", ["ephemeris", *location, *month])
    add("ephemeris.hourly", "series", ["ephemeris", *location, "--from", "2026-01-01", "--to", "2026-01-02", "--step-type", "hours"])
    add("ephemeris.dignities", "series", ["ephemeris", *location, *month, "--calculate-dignities"])
    for name, extra in {"month": [], "subjects": ["--include-subjects"],
                        "dignities": ["--include-subjects", "--calculate-dignities"], "events": ["--events", "--refine"]}.items():
        add("transits." + name, "series", ["transits", *subject, *month, *extra])
    for name in ("houses", "points", "stars", "methods"):
        add("info." + name, "discovery", ["info", name])
    add("info.sidereal_modes", "discovery", ["info", "literals", "SiderealMode"])
    add("call.profections", "dispatch", ["call", "ProfectionsFactory.from_subject", *subject,
                                           "--param", "target_date=2026-06-04"])
    add("call.davison", "dispatch", ["call", "CompositeSubjectFactory.get_davison_composite_subject_model", *pair])
    return rows
