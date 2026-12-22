//! Signed daylight-duration labels using the same truncate and floor operations.

pub(super) fn format(duration: chrono::Duration) -> String {
    crate::foundation::calendar_utilities::native_duration_hhmm(duration)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn signed_boundaries_keep_source_truncate_then_floor_order() {
        for (seconds, label) in [
            (-91.0, "-1:58"),
            (-90.0, "-1:59"),
            (-31.0, "-1:59"),
            (-30.0, "0:00"),
            (-29.5, "0:00"),
            (29.5, "0:00"),
            (30.0, "0:01"),
            (149.0, "0:02"),
        ] {
            assert_eq!(
                format(chrono::Duration::microseconds(
                    (seconds * 1_000_000.0) as i64
                )),
                label
            );
        }
    }
}
