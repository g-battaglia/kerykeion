//! Typed raw input to the existing native rise/transit event service.

/// Raw rise/transit input for the existing backend event service.
#[derive(Debug, Clone, Copy)]
pub struct Request {
    /// UT Julian day.
    pub day: f64,
    /// Native event/disc/refraction selector.
    pub event: i32,
    /// East longitude/north latitude degrees and metre height.
    pub observer: [f64; 3],
    /// Atmospheric pressure in mbar; zero requests the native default.
    pub pressure: f64,
    /// Atmospheric temperature in degrees Celsius.
    pub temperature: f64,
    /// Native raw calculation flags.
    pub flags: i32,
}
