"""Identical public-API workloads for the two isolated performance processes.

Setup is outside the measured interval. Inputs are ordinary declared values;
searches use each process's explicitly selected native backend. Results never leave the worker.
This is measurement code, not another implementation of an application rule.
"""

from datetime import datetime
from importlib import import_module


def build(case, defaults, *, candidate):
    """Return one zero-argument public call, preparing its immutable operands.

    Missing public APIs and invalid inputs propagate to the runner as errors.
    No fallback, synthetic ephemeris or cached result substitutes for a call.
    """
    k = import_module("kerykeion")
    operation, args = case["operation"], case["inputs"]
    # These recipes predate V2. Request V1 explicitly on 7.x, without passing
    # a keyword that the pinned 6.x API does not accept.
    legacy_score = {"score_version": "v1"} if candidate else {}

    def subject(second=False):
        """Cast the selected input recipe once for setup, without retaining a result cache."""
        inputs = dict(defaults["second_subject" if second else "subject"])
        if not second:
            inputs.update(args.get("subject", {}))
        return k.AstrologicalSubjectFactory.from_birth_data(**inputs)

    if operation == "subject":
        inputs = dict(defaults["subject"], **args.get("subject", {}))
        return lambda: k.AstrologicalSubjectFactory.from_birth_data(**inputs)
    if operation == "motion":
        classify = import_module("kerykeion.motion.state").classify_motion_state
        return lambda: classify(args["point_name"], args["speed"])
    if operation.startswith("ephe_"):
        ephe = import_module("kerykeion.ephemeris_backend.backend").ephe
        if operation == "ephe_calc_ut":
            return lambda: ephe.calc_ut(args["jd"], args["body"], args["flags"])
        if operation == "ephe_houses_ex2":
            return lambda: ephe.houses_ex2(args["jd"], args["latitude"], args["longitude"],
                                           args["house_system"].encode("ascii"), args["flags"])
        if operation == "ephe_julday":
            return lambda: ephe.julday(args["year"], args["month"], args["day"],
                                      args["hour"], args["calendar"])
        raise ValueError("unknown ephe operation")

    # Only operations that consume a subject prepare one. Pure search cases
    # should not acquire natal data or inherit state from an unrelated call.
    subject_operations = {"composite", "relocated", "chart_data", "svg", "report", "context",
                          "aspects", "dominants", "fixed_stars", "phenomena", "nodes",
                          "moon_phase", "transits", "astrocartography", "returns",
                          "progressions", "directions", "firdaria", "profections",
                          "relationship_score", "house_comparison", "horary", "receptions"}
    first = subject() if operation in subject_operations else None
    if operation == "composite":
        second = subject(True)
        return lambda: k.CompositeSubjectFactory(first, second).get_midpoint_composite_subject_model()
    if operation == "relocated":
        return lambda: k.RelocatedChartFactory.relocate(first, args["lat"], args["lng"],
            new_city=args["city"], new_nation=args["nation"], new_tz_str=args["tz_str"])

    def return_factory():
        """Bind the natal chart and explicit offline observer for return workloads."""
        location = defaults["subject"]
        return k.PlanetaryReturnFactory(first, lat=location["lat"], lng=location["lng"],
                                        tz_str=location["tz_str"], online=False)

    def chart_call():
        """Prepare chart operands and return the actual zero-argument public factory call.

        Recasts belong to setup for chart-only measurements; no rendered output
        or calculated chart-data result is substituted inside the timed call.
        Unknown chart kinds raise ValueError rather than choosing another layout.
        """
        chart = args.get("chart_type", "Natal")
        factory = k.ChartDataFactory
        if chart == "Natal":
            return lambda: factory.create_natal_chart_data(first)
        if chart == "Composite":
            composite = k.CompositeSubjectFactory(first, subject(True)).get_midpoint_composite_subject_model()
            return lambda: factory.create_composite_chart_data(composite)
        if chart in {"DualReturnChart", "SingleReturnChart"}:
            returned = return_factory().next_return_from_year(defaults["return_year"], "Solar")
            if chart == "DualReturnChart":
                return lambda: factory.create_return_chart_data(first, returned)
            return lambda: factory.create_single_wheel_return_chart_data(returned)
        if chart == "Progression":
            progressed = k.SecondaryProgressionFactory.compute(first, target_year=defaults["return_year"])
            return lambda: factory.create_progression_chart_data(first, progressed)
        second = subject(True)
        if chart == "Synastry":
            return lambda: factory.create_synastry_chart_data(first, second, **legacy_score)
        if chart == "Transit":
            return lambda: factory.create_transit_chart_data(first, second)
        raise ValueError("unknown chart type")

    if operation == "chart_data":
        return chart_call()
    if operation == "svg":
        data = chart_call()()
        return lambda: k.ChartDrawer(data, style=args["style"]).generate_svg_string()
    if operation == "report":
        data = k.ChartDataFactory.create_natal_chart_data(first)
        return lambda: k.ReportGenerator(data).generate_report()
    if operation == "context":
        data = k.ChartDataFactory.create_natal_chart_data(first)
        to_context = import_module("kerykeion.context").to_context
        return lambda: to_context(data)
    if operation == "aspects":
        return lambda: k.AspectsFactory.single_chart_aspects(first)
    if operation == "dominants":
        return lambda: k.DominantsFactory.from_subject(first)
    if operation == "relationship_score":
        second = subject(True)
        return lambda: k.RelationshipScoreFactory(first, second, **legacy_score).get_relationship_score()
    if operation == "house_comparison":
        second = subject(True)
        return lambda: k.HouseComparisonFactory(first, second).get_house_comparison()
    if operation == "horary":
        return lambda: k.HoraryIndicatorsFactory.from_subject(first)
    if operation == "receptions":
        return lambda: k.MutualReceptionsFactory.from_subject(first)
    if operation == "lunations":
        return lambda: k.LunationFinderFactory.from_iso_range(args["start"], args["end"], phases=args["phases"])
    if operation == "ingresses":
        return lambda: k.SignIngressFactory.from_iso_range(args["start"], args["end"], planets=args["planets"])
    if operation == "stations":
        return lambda: k.RetrogradeStationFactory.from_iso_range(args["start"], args["end"], planets=args["planets"])
    if operation == "eclipses":
        return lambda: k.EclipseFactory.search_global(**args)
    if operation == "occultations":
        factory = k.OccultationFactory()
        return lambda: factory.search_global(args["jd"], args["planet_id"], count=args["count"])
    if operation == "void_of_course":
        return lambda: k.VoidOfCourseMoonFactory.from_iso_range(args["start"], args["end"])
    if operation == "heliacal":
        factory = k.HeliacalFactory()
        return lambda: factory.next_heliacal_rising(args["jd"], args["planet"], lat=args["lat"], lng=args["lng"])
    if operation == "fixed_stars":
        return lambda: k.FixedStarDiscoveryFactory.find_prominent_stars(first)
    if operation == "mundane_aspects":
        return lambda: k.MundaneAspectFactory.from_iso_range(args["start"], args["end"],
                                                            points=args["points"], aspects=args["aspects"])
    if operation == "planetary_hours":
        return lambda: k.PlanetaryHoursFactory.from_datetime(**args)
    if operation == "phenomena":
        return lambda: k.PlanetaryPhenomenaFactory.from_subject(first, **args)
    if operation == "nodes":
        return lambda: k.PlanetaryNodesFactory.from_subject(first, **args)
    if operation == "sun_times":
        return lambda: k.SunTimesFactory.from_date(**args)
    if operation == "moon_phase":
        return lambda: k.MoonPhaseDetailsFactory.from_subject(first)
    if operation in {"ephemeris", "transits"}:
        location = defaults["subject"]
        def factory():
            """Construct a fresh series over manifest ISO bounds and the explicit observer."""
            return k.EphemerisDataFactory(datetime.fromisoformat(args["start"]),
                datetime.fromisoformat(args["end"]), lat=location["lat"], lng=location["lng"],
                tz_str=location["tz_str"], active_points=location["active_points"])
        if operation == "ephemeris":
            return lambda: factory().get_ephemeris_data_as_astrological_subjects()
        points = factory().get_ephemeris_data_as_astrological_subjects()
        return lambda: k.TransitsTimeRangeFactory(first, points).get_transit_events()
    if operation == "astrocartography":
        return lambda: k.AstroCartographyFactory.compute(first, **args)
    if operation == "returns":
        factory = return_factory()
        return lambda: factory.next_return_from_year(args["year"], args["return_type"])
    if operation == "progressions":
        return lambda: k.SecondaryProgressionFactory.compute(first, **args)
    if operation == "profections":
        return lambda: k.ProfectionsFactory.from_subject(first, **args)
    if operation == "firdaria":
        return lambda: k.FirdariaFactory.from_subject(first, **args)
    if operation == "directions":
        return lambda: k.PrimaryDirectionsFactory.compute(first, **args)
    raise ValueError("unknown workload operation: " + operation)
