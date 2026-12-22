//! Synthetic termination contracts; no native engine or reference vectors.
use super::*;
use std::cell::RefCell;

struct FixedReadings {
    moon: (f64, f64),
    other: (f64, f64),
    fail: bool,
    calls: RefCell<Vec<(f64, VocBody)>>,
}

impl FixedReadings {
    fn new(moon: (f64, f64), other: (f64, f64)) -> Self {
        Self {
            moon,
            other,
            fail: false,
            calls: RefCell::new(Vec::new()),
        }
    }
}

impl LongitudeProvider for FixedReadings {
    fn lon_speed(&self, day: f64, body: VocBody) -> Result<(f64, f64)> {
        self.calls.borrow_mut().push((day, body));
        if self.fail {
            Err(KerykeionError::BackendFailure("synthetic VOC read".into()))
        } else {
            Ok(if body == VocBody::Moon {
                self.moon
            } else {
                self.other
            })
        }
    }
}

#[test]
fn zero_speed_keeps_the_initial_crossing_guess_without_a_root_claim() {
    let provider = FixedReadings::new((0.0, 0.0), (0.0, 0.0));
    assert_eq!(crossing(&provider, 100.0, 90.0, 1.25).unwrap(), 101.25);
    assert_eq!(&*provider.calls.borrow(), &[(101.25, VocBody::Moon)]);
}

#[test]
fn crossing_budget_returns_the_last_update_without_reading_it_again() {
    let provider = FixedReadings::new((0.0, 1.0), (0.0, 0.0));
    let result = crossing(&provider, 100.0, 90.0, 2.0).unwrap();
    let calls = provider.calls.borrow();
    assert_eq!(calls.len(), MAX_ITERATIONS);
    assert_eq!(calls[0], (102.0, VocBody::Moon));
    assert_eq!(result, calls.last().unwrap().0 + 90.0);
    assert!(calls.windows(2).all(|pair| pair[1].0 == pair[0].0 + 90.0));
}

#[test]
fn degenerate_relative_speed_precedes_even_an_exact_aspect() {
    let provider = FixedReadings::new((0.0, 1.0), (0.0, 1.0));
    assert_eq!(
        perfection(&provider, 100.0, VocBody::Sun, 0.0).unwrap(),
        None
    );
    assert_eq!(
        &*provider.calls.borrow(),
        &[(100.0, VocBody::Moon), (100.0, VocBody::Sun)]
    );
}

#[test]
fn exhausted_aspect_keeps_absence_and_moon_then_body_read_order() {
    let provider = FixedReadings::new((0.0, 1.0), (10.0, 0.0));
    assert_eq!(
        perfection(&provider, 100.0, VocBody::Sun, 0.0).unwrap(),
        None
    );
    let calls = provider.calls.borrow();
    assert_eq!(calls.len(), 2 * MAX_ITERATIONS);
    for pair in calls.as_chunks::<2>().0 {
        assert_eq!(pair[0].1, VocBody::Moon);
        assert_eq!(pair[1], (pair[0].0, VocBody::Sun));
    }
}

#[test]
fn position_errors_are_not_zero_speed_or_nonconvergence() {
    let mut provider = FixedReadings::new((0.0, 1.0), (0.0, 0.0));
    provider.fail = true;
    let expected = KerykeionError::BackendFailure("synthetic VOC read".into());
    assert_eq!(crossing(&provider, 100.0, 90.0, 0.0).unwrap_err(), expected);
    assert_eq!(provider.calls.borrow().len(), 1);
    provider.calls.borrow_mut().clear();
    assert_eq!(
        perfection(&provider, 100.0, VocBody::Sun, 0.0).unwrap_err(),
        expected
    );
    assert_eq!(provider.calls.borrow().len(), 1);
}
