use std::cell::Cell;
use std::io::{Error, ErrorKind};

use envai::core::fsutil::when_not_busy;

/// What answers `busy` times as busy, then with `then`.
fn starts(busy: u32, then: ErrorKind) -> (Result<u32, ErrorKind>, u32) {
    let tries = Cell::new(0);
    let answer = when_not_busy(|| {
        tries.set(tries.get() + 1);
        match tries.get() {
            n if n <= busy => Err(Error::from(ErrorKind::ExecutableFileBusy)),
            n if then == ErrorKind::Other => Ok(n),
            _ => Err(Error::from(then)),
        }
    });
    (answer.map_err(|error| error.kind()), tries.get())
}

#[test]
fn a_program_that_starts_is_started_once() {
    assert_eq!(starts(0, ErrorKind::Other), (Ok(1), 1));
}

#[test]
fn a_busy_program_is_started_again_once_it_is_free() {
    assert_eq!(starts(2, ErrorKind::Other), (Ok(3), 3));
    assert_eq!(starts(5, ErrorKind::Other), (Ok(6), 6));
}

#[test]
fn a_program_that_stays_busy_is_given_up() {
    let busy = Err(ErrorKind::ExecutableFileBusy);
    assert_eq!(starts(u32::MAX, ErrorKind::Other), (busy, 6));
}

#[test]
fn any_other_failure_is_told_at_once() {
    let missing = Err(ErrorKind::NotFound);
    assert_eq!(starts(0, ErrorKind::NotFound), (missing, 1));
    assert_eq!(starts(1, ErrorKind::NotFound), (missing, 2));
}
