//! Explicit command entry for a separately built binary supplying one adapter.

use crate::{CommandOutcome, fail_with};
use kerykeion_core::backend::adapter::Adapter;
use kerykeion_core::{KerykeionError, Result};

/// Parse a numeric argument while retaining its name and spelling in errors.
fn number(value: &str, field: &str) -> Result<f64> {
    value.parse().map_err(|_| {
        KerykeionError::InvalidConfiguration(format!(
            "expected a number for {field}, received {value:?}"
        ))
    })
}

/// Serialize an accepted result or apply the standard command error mapping.
fn output<T: serde::Serialize>(result: Result<T>) -> CommandOutcome {
    match result {
        Err(error) => fail_with(&error, false),
        Ok(value) => match serde_json::to_string(&value) {
            Ok(json) => CommandOutcome::ok(format!("{json}\n"), String::new()),
            Err(error) => CommandOutcome::fail(&error.to_string(), crate::shared::EXIT_UNEXPECTED),
        },
    }
}

/// Run a custom binary's explicit adapter command. Arguments exclude `argv[0]`.
/// Accepts `--backend NAME position JD_UT POINT` or
/// `--backend NAME natal ISO_UTC LAT_DEG LNG_DEG`. Returns JSON on success,
/// usage exit 2 for malformed commands or the standard CLI role for a Core error.
/// No command is forwarded to the built-in engine.
pub fn run(adapter: &Adapter, args: &[String]) -> CommandOutcome {
    match args {
        [flag, name, action, day, point] if flag == "--backend" && action == "position" => output(
            number(day, "Julian day (UT)").and_then(|day| adapter.position(name, day, point)),
        ),
        [flag, name, action, utc, lat, lng] if flag == "--backend" && action == "natal" => output(
            number(lat, "latitude (degrees)")
                .and_then(|lat| adapter.natal(name, utc, lat, number(lng, "longitude (degrees)")?)),
        ),
        _ => CommandOutcome::fail(
            "expected --backend NAME position JD_UT POINT or --backend NAME natal ISO_UTC LAT_DEG LNG_DEG",
            crate::shared::EXIT_USAGE,
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kerykeion_core::backend::{
        EclipticPosition, EngineId, EphemerisSource, PositionRequest, PositionService,
        PrecisionClass,
    };

    struct Reader;
    impl PositionService for Reader {
        fn engine(&self) -> EngineId {
            EngineId::External("example")
        }

        fn position(&self, request: &PositionRequest) -> Result<EclipticPosition> {
            assert_eq!(request.body.0, 0);
            assert_eq!(request.julian_day, 2451545.0);
            Ok(EclipticPosition {
                longitude: 0.125,
                latitude: -0.0,
                distance: 1.0,
                longitude_speed: 0.5,
                latitude_speed: 0.0,
                distance_speed: 0.0,
                declination: -1.5,
                source: EphemerisSource::Analytical,
                precision_class: PrecisionClass::Analytical,
                source_is_requested: true,
            })
        }
    }

    #[test]
    fn external_commands_are_explicit_and_keep_the_selected_provider() {
        let reader = Adapter::Positions(Box::new(Reader));
        let execute = |args: &str| {
            run(
                &reader,
                &args
                    .split_whitespace()
                    .map(String::from)
                    .collect::<Vec<_>>(),
            )
        };
        let position = execute("--backend example position 2451545 Sun");
        assert_eq!(position.code, 0);
        let result: serde_json::Value = serde_json::from_str(&position.stdout).unwrap();
        assert_eq!(result["longitude"], 0.125);
        assert!(result["latitude"].as_f64().unwrap().is_sign_negative());
        assert_eq!(result["source"], "Analytical");
        for (command, code) in [
            ("position 2451545 Sun", 2),
            ("--backend libephemeris position 2451545 Moon", 6),
            ("--backend example position NaN Sun", 4),
            ("--backend example natal 2000-01-01T12:00:00Z 41.9 12.5", 6),
        ] {
            let refusal = execute(command);
            assert_eq!(refusal.code, code, "{command}");
            assert!(refusal.stdout.is_empty());
            assert!(!refusal.stderr.is_empty());
        }
    }
}
