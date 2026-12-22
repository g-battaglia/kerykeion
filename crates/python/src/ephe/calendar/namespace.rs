//! Direct construction of the real typed public ephemeris handle.
use crate::convert::ephe::{EphemerisHandle, create_handle, publish_optional_methods};
use kerykeion_core::backend::session::selection::Selection;
use pyo3::prelude::*;
use pyo3::sync::PyOnceLock;
use pyo3::types::PyDict;
use std::path::PathBuf;

/// Project the SDK severity onto its standard Python logging channel once.
pub(crate) fn configure_libephemeris_logger<'py>(
    py: Python<'py>,
    configuration: &kerykeion_core::backend::libephemeris::CapturedNativeConfiguration,
    finish_logging: impl FnOnce(Bound<'py, PyAny>) -> PyResult<()>,
) -> PyResult<()> {
    static CONFIGURED: PyOnceLock<()> = PyOnceLock::new();
    CONFIGURED.get_or_try_init(py, || {
        let logging = py.import("logging")?;
        let logger = crate::diagnostics::python_logger(py, "libephemeris")?;
        let level = configuration.initialize_log_threshold();
        logger.call_method1("setLevel", (level,))?;
        let stream = py.import("sys")?.getattr("stderr")?;
        let handler = logging.getattr("StreamHandler")?.call1((stream,))?;
        handler.call_method1("setLevel", (level,))?;
        let formatter = logging
            .getattr("Formatter")?
            .call1(("[libephemeris] %(levelname)s: %(message)s",))?;
        handler.call_method1("setFormatter", (formatter,))?;
        logger.call_method1("addHandler", (handler,))?;
        finish_logging(logger)
    })?;
    Ok(())
}

/// Publish only declarations shared by every selection on the mutable handle.
#[pyfunction]
fn ephe_declarations(py: Python<'_>) -> PyResult<Bound<'_, PyDict>> {
    let fields = PyDict::new(py);
    for (name, value) in [
        ("JUL_CAL", 0),
        ("GREG_CAL", 1),
        ("ECL2HOR", 0),
        ("EQU2HOR", 1),
        ("ECL_NUT", -1),
        ("AST_OFFSET", 10000),
        ("SUN", 0),
        ("MOON", 1),
        ("MERCURY", 2),
        ("VENUS", 3),
        ("MARS", 4),
        ("JUPITER", 5),
        ("SATURN", 6),
        ("URANUS", 7),
        ("NEPTUNE", 8),
        ("PLUTO", 9),
        ("FLG_SWIEPH", 2),
        ("FLG_SPEED", 256),
        ("FLG_EQUATORIAL", 2048),
        ("FLG_HELCTR", 8),
        ("FLG_TRUEPOS", 16),
        ("FLG_BARYCTR", 16384),
        ("FLG_TOPOCTR", 32768),
        ("FLG_SIDEREAL", 65536),
        ("FLG_NONUT", 64),
        ("FLG_ASTROMETRIC", 1536),
        ("NODBIT_MEAN", 1),
        ("NODBIT_OSCU", 2),
        ("NODBIT_OSCU_BAR", 4),
        ("NODBIT_FOPOINT", 256),
        ("SIDM_FAGAN_BRADLEY", 0),
        ("SIDM_LAHIRI", 1),
        ("SIDM_DELUCE", 2),
        ("SIDM_RAMAN", 3),
        ("SIDM_USHASHASHI", 4),
        ("SIDM_KRISHNAMURTI", 5),
        ("SIDM_DJWHAL_KHUL", 6),
        ("SIDM_YUKTESHWAR", 7),
        ("SIDM_JN_BHASIN", 8),
        ("SIDM_BABYL_KUGLER1", 9),
        ("SIDM_BABYL_KUGLER2", 10),
        ("SIDM_BABYL_KUGLER3", 11),
        ("SIDM_BABYL_HUBER", 12),
        ("SIDM_BABYL_ETPSC", 13),
        ("SIDM_ALDEBARAN_15TAU", 14),
        ("SIDM_HIPPARCHOS", 15),
        ("SIDM_SASSANIAN", 16),
        ("SIDM_GALCENT_0SAG", 17),
        ("SIDM_J2000", 18),
        ("SIDM_J1900", 19),
        ("SIDM_B1950", 20),
        ("SIDM_SURYASIDDHANTA", 21),
        ("SIDM_SURYASIDDHANTA_MSUN", 22),
        ("SIDM_ARYABHATA", 23),
        ("SIDM_ARYABHATA_MSUN", 24),
        ("SIDM_SS_REVATI", 25),
        ("SIDM_SS_CITRA", 26),
        ("SIDM_TRUE_CITRA", 27),
        ("SIDM_TRUE_REVATI", 28),
        ("SIDM_TRUE_PUSHYA", 29),
        ("SIDM_GALCENT_RGILBRAND", 30),
        ("SIDM_GALEQU_IAU1958", 31),
        ("SIDM_GALEQU_TRUE", 32),
        ("SIDM_GALEQU_MULA", 33),
        ("SIDM_GALALIGN_MARDYKS", 34),
        ("SIDM_TRUE_MULA", 35),
        ("SIDM_GALCENT_MULA_WILHELM", 36),
        ("SIDM_ARYABHATA_522", 37),
        ("SIDM_BABYL_BRITTON", 38),
        ("SIDM_TRUE_SHEORAN", 39),
        ("SIDM_GALCENT_COCHRANE", 40),
        ("SIDM_GALEQU_FIORENZA", 41),
        ("SIDM_VALENS_MOON", 42),
        ("SIDM_LAHIRI_1940", 43),
        ("SIDM_LAHIRI_VP285", 44),
        ("SIDM_KRISHNAMURTI_VP291", 45),
        ("SIDM_LAHIRI_ICRC", 46),
        ("SIDM_USER", 255),
        ("SIDBIT_ECL_T0", 256),
        ("SIDBIT_SSY_PLANE", 512),
        ("SIDBIT_USER_UT", 1024),
        ("SIDBIT_ECL_DATE", 2048),
        ("SIDBIT_NO_PREC_OFFSET", 4096),
        ("SIDBIT_PREC_ORIG", 8192),
        ("ECL_CENTRAL", 1),
        ("ECL_NONCENTRAL", 2),
        ("ECL_TOTAL", 4),
        ("ECL_ANNULAR", 8),
        ("ECL_PARTIAL", 16),
        ("ECL_ANNULAR_TOTAL", 32),
        ("ECL_PENUMBRAL", 64),
        ("ECL_ONE_TRY", 32768),
        ("CALC_RISE", 1),
        ("SE_CALC_RISE", 1),
        ("CALC_SET", 2),
        ("SE_CALC_SET", 2),
        ("CALC_MTRANSIT", 4),
        ("SE_CALC_MTRANSIT", 4),
        ("BIT_CIVIL_TWILIGHT", 1024),
        ("BIT_NAUTIC_TWILIGHT", 2048),
        ("BIT_ASTRO_TWILIGHT", 4096),
    ] {
        fields.set_item(name, value)?;
    }
    let native = py.import("kerykeion._native")?;
    for name in [
        "HELIACAL_RISING",
        "HELIACAL_SETTING",
        "EVENING_FIRST",
        "MORNING_LAST",
        "HELFLAG_OPTICAL_PARAMS",
        "HELFLAG_NO_DETAILS",
        "HELFLAG_VISLIM_DARK",
        "HELFLAG_VISLIM_NOMOON",
        "HELFLAG_VISLIM_PHOTOPIC",
        "HELFLAG_VISLIM_SCOTOPIC",
        "HELFLAG_BELOW_HORIZON",
        "HELFLAG_PHOTOPIC",
        "HELFLAG_SCOTOPIC",
        "FLG_XYZ",
        "FLG_RADIANS",
    ] {
        fields.set_item(name, native.getattr(name)?)?;
    }
    let classes = py.import("kerykeion.ephemeris_backend.backend")?;
    for name in [
        "Error",
        "CalculationError",
        "ConfigurationError",
        "DataNotFoundError",
        "UnknownBodyError",
        "IllegalBodyError",
        "StarNotFoundError",
        "InputValidationError",
        "CoordinateError",
    ] {
        fields.set_item(name, classes.getattr(name)?)?;
    }
    Ok(fields)
}

/// Build the selected existing native service from already admitted import data.
/// No Python private class, module proxy, callback compiler or default engine
/// substitution participates. Native owners are acquired lazily on first use.
#[pyfunction]
#[pyo3(signature = (*, backend, _path, publish_optional, finish_logging))]
fn ephe_create<'py>(
    py: Python<'py>,
    backend: &str,
    _path: PathBuf,
    publish_optional: &Bound<'py, PyAny>,
    finish_logging: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, EphemerisHandle>> {
    publish_optional_methods(py, |owner, methods| {
        let [saros, maximum, duration] = methods;
        publish_optional
            .call1((owner, (saros, maximum, duration)))
            .map(|_| ())
    })?;
    let mode = super::path_configuration::ephe_import_mode(backend)?;
    let selection = match backend {
        "swisseph" => {
            super::selection::require_swiss()?;
            Selection::Swiss
        }
        "libephemeris" => {
            // An empty path means the native Runtime resolves its configured
            // resources lazily. Only an explicit adapter file becomes a pin.
            let path = std::env::var(kerykeion_core::backend::libephemeris::LEB_PATH_ENV)
                .ok()
                .filter(|path| !path.trim().is_empty())
                .map(|path| PathBuf::from(path.trim()))
                .unwrap_or_default();
            Selection::Import {
                path,
                cache: None,
                mode: mode.clone(),
            }
        }
        _ => {
            return Err(pyo3::exceptions::PyValueError::new_err(
                "unknown ephemeris backend",
            ));
        }
    };
    // Reset callbacks need the effective pin, while discovery must distinguish
    // implicit planetary fallback from an explicit full SDK Auto request.
    let mode = mode.or_else(|| match &selection {
        Selection::Import { path, .. } if path.as_os_str().is_empty() => Some(
            kerykeion_core::backend::diagnostics::LebCalculationMode::default()
                .as_str()
                .to_owned(),
        ),
        Selection::Import { .. } => Some("leb".to_owned()),
        _ => None,
    });
    create_handle(py, selection, mode, backend == "libephemeris", |logger| {
        finish_logging.call1((logger,)).map(|_| ())
    })
}
/// Construct the public logging declaration through its documented API.
#[pyfunction]
fn ephe_logger(py: Python<'_>) -> PyResult<Bound<'_, PyAny>> {
    crate::diagnostics::python_logger(py, "kerykeion.ephemeris_backend.backend")
}
/// Construct the public standard-library lock declaration without emulation.
/// Built-in calculation sessions continue to use their existing Rust scope.
#[pyfunction]
fn ephe_lock(py: Python<'_>) -> PyResult<Bound<'_, PyAny>> {
    py.import("threading")?.getattr("RLock")?.call0()
}

pub(super) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(ephe_create, module)?)?;
    module.add_function(wrap_pyfunction!(ephe_declarations, module)?)?;
    module.add_function(wrap_pyfunction!(ephe_logger, module)?)?;
    module.add_function(wrap_pyfunction!(ephe_lock, module)?)?;
    Ok(())
}
