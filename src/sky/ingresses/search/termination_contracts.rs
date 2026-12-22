//! Synthetic coverage/termination contracts, independent of native data.
use super::*;
use std::cell::{Cell, RefCell};

struct Readings<F>(F);
impl<F: Fn(f64) -> Result<f64>> IngressEphemeris for Readings<F> {
    fn longitude(&self, day: f64, _: IngressBody) -> Result<f64> {
        (self.0)(day)
    }
}

#[test]
fn a_same_sign_midpoint_does_not_prove_an_off_midpoint_excursion_absent() {
    let calls = RefCell::new(Vec::new());
    let provider = Readings(|day: f64| {
        calls.borrow_mut().push(day);
        Ok(if (0.2..0.3).contains(&day) {
            31.0
        } else {
            29.0
        })
    });
    let mut found = Vec::new();
    emit_segment(
        &provider,
        super::super::MOON,
        IngressSample {
            julian_day: 0.0,
            sign_number: 0,
        },
        IngressSample {
            julian_day: 1.0,
            sign_number: 0,
        },
        &mut found,
        0,
        true,
    )
    .unwrap();
    assert!(found.is_empty());
    assert_eq!(&*calls.borrow(), &[0.5]);
}

#[test]
fn same_sign_depth_and_time_limits_stop_before_another_provider_read() {
    let calls = Cell::new(0);
    let provider = Readings(|_: f64| {
        calls.set(calls.get() + 1);
        Err(crate::KerykeionError::BackendFailure(
            "unexpected capped probe".into(),
        ))
    });
    for (end, depth) in [(1.0, MAX_SUBDIVISION_DEPTH), (MIN_SEGMENT_DAYS, 0)] {
        let mut found = Vec::new();
        emit_segment(
            &provider,
            super::super::MOON,
            IngressSample {
                julian_day: 0.0,
                sign_number: 0,
            },
            IngressSample {
                julian_day: end,
                sign_number: 0,
            },
            &mut found,
            depth,
            true,
        )
        .unwrap();
        assert!(found.is_empty());
    }
    assert_eq!(calls.get(), 0);
}

#[test]
fn bisection_budget_returns_time_midpoint_without_a_residual_certificate() {
    let calls = Cell::new(0);
    let provider = Readings(|_: f64| {
        calls.set(calls.get() + 1);
        Ok(29.0)
    });
    let day = bisect(&provider, super::super::MOON, 0.0, 1.0, 30.0).unwrap();
    assert!(0.0 < day && day < 1.0);
    assert_eq!(calls.get(), BISECTION_ITERS + 1);
    // This deliberately unbracketed provider never reaches 30 degrees. The
    // helper preserves its caller-owned bracket assumption instead of adding
    // a different convergence/error policy.
}

#[test]
fn failed_first_bisection_read_prevents_midpoint_work() {
    let calls = Cell::new(0);
    let expected = crate::KerykeionError::BackendFailure("synthetic ingress read".into());
    let provider = Readings(|_: f64| {
        calls.set(calls.get() + 1);
        Err(expected.clone())
    });
    assert!(bisect(&provider, super::super::MOON, 0.0, 1.0, 30.0).is_err());
    assert_eq!(calls.get(), 1);
}
