//! Typed subject section names and canonical report ordering.

/// One section of the canonical subject report, in presentation order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SubjectSection {
    /// Civil and chart settings data.
    Data,
    /// Ordered celestial points.
    Points,
    /// Active Arabic Parts.
    Lots,
    /// Attached catalog stars.
    Stars,
    /// Active midpoint drawer.
    Midpoints,
    /// Stored house cusps.
    Houses,
    /// Essential dignities.
    Dignities,
    /// Lunar mansions.
    Nakshatras,
    /// Gauquelin sectors.
    Gauquelin,
    /// Stored lunar phase.
    LunarPhase,
}

impl SubjectSection {
    /// Historical section key retained for existing native callers.
    pub fn helper(self) -> &'static str {
        match self {
            Self::Data => "_subject_data_report",
            Self::Points => "_celestial_points_report",
            Self::Lots => "_lots_report",
            Self::Stars => "_fixed_stars_report",
            Self::Midpoints => "_midpoints_report",
            Self::Houses => "_houses_report",
            Self::Dignities => "_dignities_report",
            Self::Nakshatras => "_nakshatra_report",
            Self::Gauquelin => "_gauquelin_report",
            Self::LunarPhase => "_lunar_phase_report",
        }
    }
    /// Source section label, absent for the no-label lunar phase helper.
    pub fn title(self) -> Option<&'static str> {
        match self {
            Self::Data => Some("Astrological Subject"),
            Self::Points => Some("Celestial Points"),
            Self::Lots => Some("Arabic Parts"),
            Self::Stars => Some("Fixed Stars"),
            Self::Midpoints => Some("Midpoints"),
            Self::Houses => Some("Houses"),
            Self::Dignities => Some("Essential Dignities"),
            Self::Nakshatras => Some("Nakshatras"),
            Self::Gauquelin => Some("Gauquelin Sectors"),
            Self::LunarPhase => None,
        }
    }
}

/// Compose all subject sections through their existing owners in source order.
/// Empty sections retain their positions; the first rendering failure stops
/// subsequent sections. The callback receives only this typed section enum.
pub fn compose<V, E>(mut render: impl FnMut(SubjectSection) -> Result<V, E>) -> Result<Vec<V>, E> {
    [
        SubjectSection::Data,
        SubjectSection::Points,
        SubjectSection::Lots,
        SubjectSection::Stars,
        SubjectSection::Midpoints,
        SubjectSection::Houses,
        SubjectSection::Dignities,
        SubjectSection::Nakshatras,
        SubjectSection::Gauquelin,
        SubjectSection::LunarPhase,
    ]
    .into_iter()
    .map(&mut render)
    .collect()
}
