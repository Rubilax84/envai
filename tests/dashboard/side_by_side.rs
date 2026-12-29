//! The doctor's checks run at once and still answer in the order of the list.

use std::sync::{Condvar, Mutex};
use std::thread;
use std::time::Duration;

use envai::core::doctor::{Finding, Verdict, side_by_side};

/// Two checks that pass only once both are running: one after the other,
/// the first gives up waiting.
#[test]
fn the_checks_run_at_the_same_time() {
    let met = (Mutex::new(0), Condvar::new());
    let meet = |title: &'static str| {
        let met = &met;
        move |_: &()| {
            let (count, arrived) = met;
            let mut count = count.lock().unwrap();
            *count += 1;
            arrived.notify_all();
            let (_count, waited) = arrived
                .wait_timeout_while(count, Duration::from_secs(5), |count| *count < 2)
                .unwrap();
            match waited.timed_out() {
                true => Finding::new(Verdict::Broken, title, "ran alone"),
                false => Finding::new(Verdict::Good, title, "ran beside the other"),
            }
        }
    };
    let checks = [meet("first"), meet("second")];
    let found = side_by_side(&checks, &());
    assert!(
        found.iter().all(|finding| finding.verdict == Verdict::Good),
        "{found:?}"
    );
}

#[test]
fn a_slow_check_keeps_its_place() {
    let slow = |_: &()| {
        thread::sleep(Duration::from_millis(200));
        Finding::new(Verdict::Good, "slow", "")
    };
    let quick = |_: &()| Finding::new(Verdict::Good, "quick", "");
    let checks: [&(dyn Fn(&()) -> Finding + Sync); 3] = [&slow, &quick, &quick];
    let titles: Vec<String> = side_by_side(&checks, &())
        .into_iter()
        .map(|finding| finding.title)
        .collect();
    assert_eq!(titles, ["slow", "quick", "quick"]);
}

/// A check that breaks breaks the doctor too, as it did when the checks ran
/// one after the other: it is not turned into a finding nobody wrote.
#[test]
#[should_panic(expected = "the check broke")]
fn a_broken_check_is_not_swallowed() {
    let broken = |_: &()| -> Finding { panic!("the check broke") };
    side_by_side(&[broken], &());
}
