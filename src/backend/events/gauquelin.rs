//! Typed raw Gauquelin selection on the existing configured backend.
/// Preserve the raw UT seed, native method and explicit geographic site.
/// Configuration and numerical sector searches belong to the existing adapter;
/// no host object, sector interpolation or event retry is used.
#[derive(Debug, Clone, Copy)]
pub struct Request {
    /// UT Julian day.
    pub day: f64,
    /// Method 0/1 geometric, 2/3 disc center, 4/5 disc edge.
    pub method: i32,
    /// East longitude/north latitude degrees and metre height.
    pub observer: [f64; 3],
    /// Atmospheric pressure in mbar; zero asks for the native default.
    pub pressure: f64,
    /// Temperature in degrees Celsius.
    pub temperature: f64,
    /// Native raw flag word.
    pub flags: i32,
}
