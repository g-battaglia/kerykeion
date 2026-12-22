//! Deterministic transport inputs stored in the native public Horizons cache.
//! Tests compare actual public SDK entries; no retired replay engine is used.

use libephemeris_core::errors::Result;
use libephemeris_core::horizons::{HorizonsTimeType, StateVector, horizons_command};
use libephemeris_core::positions::{ServingRequest, calc_horizons, calc_horizons_ut};
use libephemeris_core::time::deltat_with_config;

/// Seed the true-position fixture's target/Earth/Sun records at its actual
/// native query epoch, then execute the ordinary public UT1 or TT entry. Tests
/// use synthetic vectors as transport inputs, never astronomical references.
pub(super) fn seeded_position(
    request: ServingRequest<'_>,
    day: f64,
    body: i32,
    flags: i32,
    is_ut: bool,
    input: &dyn Fn(&str, f64) -> Result<StateVector>,
) -> Result<([f64; 6], i32)> {
    let evaluate = |request| {
        if is_ut {
            calc_horizons_ut(request, day, body, flags)
        } else {
            calc_horizons(request, day, body, flags)
        }
    };
    // Unsupported inputs must reach the native refusal before any acquisition.
    if flags & (libephemeris_core::constants::FLG_TOPOCTR | libephemeris_core::constants::FLG_ICRS)
        != 0
    {
        return evaluate(request);
    }
    assert_ne!(
        flags & libephemeris_core::constants::FLG_TRUEPOS,
        0,
        "this fixture seeds true-position epochs only"
    );
    let configuration = request
        .ctx
        .delta_t_config(request.delta_t_model, request.iers_enabled);
    let ut = if is_ut {
        day
    } else {
        day - deltat_with_config(day, &configuration)?
    };
    let tt = ut + deltat_with_config(ut, &configuration)?;
    let client = request
        .ctx
        .horizons_client()
        .expect("fixture owns a native client");
    let commands = [horizons_command(body)?, "399", "10"]
        .into_iter()
        .collect::<std::collections::BTreeSet<_>>();
    let mut epochs = vec![tt];
    if flags & libephemeris_core::constants::FLG_SPEED != 0
        && flags
            & (libephemeris_core::constants::FLG_HELCTR | libephemeris_core::constants::FLG_BARYCTR)
            == 0
    {
        // The native geocentric SPEED branch reads its forward transport epoch.
        // Seed that input too; all differentiation remains inside the SDK.
        epochs.push(tt + 1.0 / 86_400.0);
    }
    for epoch in epochs {
        for command in &commands {
            client.get_or_fetch_with(command, epoch, "@0", HorizonsTimeType::Tdb, || {
                input(command, epoch)
            })?;
        }
    }
    evaluate(request)
}
