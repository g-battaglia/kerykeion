//! Exhaustive report kinds used by typed model dispatch.

/// Existing report model kind, also selecting the canonical builder name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Natal, composite or return subject.
    Subject,
    /// Single-subject chart.
    SingleChart,
    /// Dual chart and the original dispatch fallback.
    DualChart,
    /// Moon-phase overview.
    MoonPhaseOverview,
    /// Annual profections.
    Profections,
    /// Firdaria periods.
    Firdaria,
    /// Horary indicators.
    HoraryIndicators,
    /// Mutual receptions.
    MutualReceptions,
    /// Dominant planets/elements/modalities.
    Dominants,
    /// Zodiacal releasing periods.
    ZodiacalReleasing,
}
impl Kind {
    /// Stable report-kind literal.
    pub const fn key(self) -> &'static str {
        match self {
            Self::Subject => "subject",
            Self::SingleChart => "single_chart",
            Self::DualChart => "dual_chart",
            Self::MoonPhaseOverview => "moon_phase_overview",
            Self::Profections => "profections",
            Self::Firdaria => "firdaria",
            Self::HoraryIndicators => "horary_indicators",
            Self::MutualReceptions => "mutual_receptions",
            Self::Dominants => "dominants",
            Self::ZodiacalReleasing => "zodiacal_releasing",
        }
    }
    /// Historical builder key retained for existing native callers.
    pub const fn builder(self) -> &'static str {
        match self {
            Self::Subject => "_build_subject_report",
            Self::SingleChart => "_build_single_chart_report",
            Self::DualChart => "_build_dual_chart_report",
            Self::MoonPhaseOverview => "_build_moon_phase_overview_report",
            Self::Profections => "_build_profections_report",
            Self::Firdaria => "_build_firdaria_report",
            Self::HoraryIndicators => "_build_horary_indicators_report",
            Self::MutualReceptions => "_build_mutual_receptions_report",
            Self::Dominants => "_build_dominants_report",
            Self::ZodiacalReleasing => "_build_zodiacal_releasing_report",
        }
    }
    /// Only chart builders consume the aspect inclusion and limit operands.
    pub const fn takes_aspect_options(self) -> bool {
        matches!(self, Self::SingleChart | Self::DualChart)
    }
}
