//! Shared native engine inputs for observers, events and civil clocks.

/// Signed civil label supplied to a native calendar before its domain checks.
#[derive(Clone, Copy, Debug)]
pub struct RawCivilLabel {
    /// Year with astronomical numbering, including zero and negative years.
    pub year: i32,
    /// Native calendar month label.
    pub month: i32,
    /// Native calendar day label.
    pub day: i32,
    /// Integral hour of the civil label.
    pub hour: i32,
    /// Integral minute of the civil label.
    pub minute: i32,
    /// Fractional seconds, including a leap-second label where supported.
    pub second: f64,
}

/// Observer coordinate declaration, in east/north degrees.
#[derive(Clone, Copy)]
pub enum ObserverCoordinate {
    /// East longitude; the source observer setter also admits 180–360 degrees.
    Longitude,
    /// North latitude, bounded by the geographic poles.
    Latitude,
}

impl ObserverCoordinate {
    /// Inclusive declared bounds, without choosing host comparison operators.
    /// Source setters and session admission retain their separate callback
    /// order and strict-versus-closed comparisons. No normalization is applied.
    pub const fn bounds(self, source_longitude: bool) -> (f64, f64) {
        match self {
            Self::Longitude => (-180.0, if source_longitude { 360.0 } else { 180.0 }),
            Self::Latitude => (-90.0, 90.0),
        }
    }
}

/// Raw target and controls for a global or local lunar occultation search.
#[derive(Clone, Copy, Debug)]
pub struct RawOccultationQuery<'a> {
    /// Search seed as a UT Julian day.
    pub julian_day: f64,
    /// Native body number.
    pub body: i32,
    /// Optional unchanged fixed-star query.
    pub star_name: Option<&'a str>,
    /// Native calculation flags.
    pub flags: i32,
    /// Search toward earlier times when enabled.
    pub backward: bool,
    /// Limit the search to one conjunction when enabled.
    pub one_try: bool,
}

/// Raw rise, set or meridian transit request.
#[derive(Clone, Copy, Debug)]
pub struct RawRiseTransitQuery<'a> {
    /// Search seed as a UT Julian day.
    pub julian_day: f64,
    /// Native body number.
    pub body: i32,
    /// Optional unchanged fixed-star query.
    pub star_name: Option<&'a str>,
    /// Native event selector and disc, twilight or refraction flags.
    pub rsmi: i32,
    /// East longitude and north latitude in degrees, then altitude in metres.
    pub geopos: [f64; 3],
    /// Pressure in millibars, with zero retaining the native default.
    pub pressure: f64,
    /// Temperature in degrees Celsius.
    pub temperature: f64,
    /// Native calculation flags.
    pub flags: i32,
}

/// Raw observing inputs for a heliacal event or visibility calculation.
#[derive(Clone, Copy, Debug)]
pub struct RawHeliacalObservation<Viewer> {
    /// East longitude and north latitude in degrees, then altitude in metres.
    pub geopos: [f64; 3],
    /// Pressure in millibars, temperature in Celsius, humidity in percent and extinction.
    pub atmosphere: [f64; 4],
    /// Raw viewing and optical settings in the selected engine's declared order.
    pub viewer: Viewer,
}

/// Observing conditions for the typed LibEphemeris heliacal event search.
#[derive(Clone, Copy, Debug)]
pub struct HeliacalObservingConditions<'a> {
    /// Geographic coordinates of the observer.
    pub observer: super::HeliacalObserver,
    /// Atmosphere and visibility inputs for that site.
    pub atmosphere: super::HeliacalAtmosphere,
    /// Raw viewing settings in the native API's declared order.
    pub viewer_words: &'a [f64],
}

/// Position and observer settings shared by native sessions.
pub mod configuration;

/// Coverage and capabilities of the selected ephemeris session.
pub mod metadata;

/// Checks for optional file-backed services.
pub mod optional_services;

/// Ephemeris data path configuration.
pub mod paths;

/// Native ephemeris selection.
pub mod selection;

/// Changes to observer and sidereal settings.
pub mod updates;
