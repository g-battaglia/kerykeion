//! Public motion classification and its optional speed callback.

use kerykeion_core::foundation::points::MotionState;
use kerykeion_core::techniques::motion::{
    FAST_FRACTION, MotionSettings, SLOW_FRACTION, STATION_TREND_DELTA_DAYS, STATIONARY_FRACTION,
    classify_motion_with_settings, daily_motion_references,
};
use pyo3::prelude::*;
use pyo3::types::PyDict;

#[pyfunction]
#[pyo3(signature = (*, name, speed, sampler))]
fn motion_policy<'py>(
    py: Python<'py>,
    name: &str,
    speed: Option<f64>,
    sampler: Option<&Bound<'py, PyAny>>,
) -> PyResult<Bound<'py, PyAny>> {
    let sample = |days| -> PyResult<Option<f64>> {
        sampler
            .expect("the classifier only calls an installed sampler")
            .call1((days,))?
            .extract()
    };
    let result = classify_motion_with_settings(
        speed,
        MotionSettings::for_point(name),
        sampler.map(|_| &sample as &dyn Fn(f64) -> PyResult<Option<f64>>),
    )?;
    Ok(match result {
        None => py.None().into_bound(py),
        Some(MotionState::Retrograde) => pyo3::intern!(py, "retrograde").clone().into_any(),
        Some(MotionState::Stationary) => pyo3::intern!(py, "stationary").clone().into_any(),
        Some(MotionState::StationaryRetrograde) => pyo3::intern!(py, "stationary_retrograde")
            .clone()
            .into_any(),
        Some(MotionState::StationaryDirect) => {
            pyo3::intern!(py, "stationary_direct").clone().into_any()
        }
        Some(MotionState::Slow) => pyo3::intern!(py, "slow").clone().into_any(),
        Some(MotionState::Average) => pyo3::intern!(py, "average").clone().into_any(),
        Some(MotionState::Fast) => pyo3::intern!(py, "fast").clone().into_any(),
    })
}

/// Export the classifier and its default constants in their declared order.
pub(crate) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    let means = PyDict::new(module.py());
    for (name, value) in daily_motion_references() {
        means.set_item(*name, *value)?;
    }
    module.add("MEAN_DAILY_MOTION_DEGREES", means)?;
    module.add("STATIONARY_FRACTION", STATIONARY_FRACTION)?;
    module.add("SLOW_FRACTION", SLOW_FRACTION)?;
    module.add("FAST_FRACTION", FAST_FRACTION)?;
    module.add("STATION_TREND_DELTA_DAYS", STATION_TREND_DELTA_DAYS)?;
    module.add_function(wrap_pyfunction!(motion_policy, module)?)
}
