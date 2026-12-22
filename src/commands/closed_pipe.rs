//! What envai does once nobody reads what it prints, as in `envai ls | head
//! -1`. Rust's `println!` panics there, with a message and the exit status of
//! a crash. A command ends as a program the system's own signal ends does.

use std::any::Any;
use std::panic::{self, AssertUnwindSafe};
use std::process;

/// How a shell tells of a program ended by SIGPIPE.
const ENDED: i32 = 128 + 13;

/// `work`, ended without a word where stdout is closed. It is unwound, never
/// cut short, so what it holds is still let go: a room's agents end with it.
/// Any other panic is told and ends envai as it always did.
pub fn quietly<T>(work: impl FnOnce() -> T) -> T {
    let told = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        if !is_closed_pipe(info.payload()) {
            told(info);
        }
    }));
    match panic::catch_unwind(AssertUnwindSafe(work)) {
        Ok(done) => done,
        Err(payload) if is_closed_pipe(payload.as_ref()) => process::exit(ENDED),
        Err(payload) => panic::resume_unwind(payload),
    }
}

/// Whether it is what `println!` panics with where stdout is closed.
fn is_closed_pipe(payload: &(dyn Any + Send)) -> bool {
    let closed = std::io::Error::from_raw_os_error(rustix::io::Errno::PIPE.raw_os_error());
    let said = format!("failed printing to stdout: {closed}");
    payload.downcast_ref::<String>() == Some(&said)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_closed_stdout_is_a_closed_pipe() {
        let pipe = "Broken pipe (os error 32)";
        let is = |said: String| is_closed_pipe(&said);
        assert!(is(format!("failed printing to stdout: {pipe}")));
        assert!(!is(format!("failed printing to stderr: {pipe}")));
        assert!(!is(
            "failed printing to stdout: No space left on device (os error 28)".into()
        ));
        assert!(!is(format!("the program said: {pipe}")));
        assert!(!is_closed_pipe(&"failed printing to stdout"));
        assert!(!is_closed_pipe(&7));
    }
}
