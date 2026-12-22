//! Typed civil components shared by ISO and current-subject preparation.

/// Shared civil suffix for typed consumers, preserving original conversion domains.
pub fn civil_suffix<T: chrono::Datelike + chrono::Timelike>(wall: &T) -> [i32; 6] {
    [
        wall.year(),
        wall.month() as i32,
        wall.day() as i32,
        wall.hour() as i32,
        wall.minute() as i32,
        wall.second() as i32,
    ]
}

/// Apply already-observed civil fields without lookup, clock or validation.
pub fn apply_civil(birth: &mut super::super::BirthData, values: [i32; 6]) {
    birth.year = Some(values[0]);
    birth.month = Some(values[1]);
    birth.day = Some(values[2]);
    birth.hour = Some(values[3]);
    birth.minute = Some(values[4]);
    birth.seconds = values[5] as u8;
}
