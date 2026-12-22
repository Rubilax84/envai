//! A command whose reader has gone ends without a word, and what it holds is
//! let go; any other panic is told and ends it as before. Without Rust's
//! test harness: this program runs itself again as the command that panics.
#![cfg(unix)]

use std::io::{PipeWriter, pipe};
use std::process::{Command, Output, Stdio};

use envai::commands::closed_pipe::quietly;

const ENDED: i32 = 141;

struct Held;

impl Drop for Held {
    fn drop(&mut self) {
        eprint!("let go");
    }
}

fn main() {
    match std::env::args().nth(1).as_deref() {
        Some("printing") => quietly(|| {
            let _held = Held;
            println!("a line nobody reads");
            eprint!("went on");
        }),
        Some("broken") => quietly(|| {
            let _held = Held;
            panic!("another reason");
        }),
        Some("whole") => print!("{}", quietly(|| 7)),
        _ => {
            a_closed_stdout_ends_it_silently_and_lets_go();
            another_panic_is_told_and_ends_it_as_a_crash();
            work_that_ends_well_gives_its_answer();
            envai_itself_ends_silently();
        }
    }
}

fn itself(how: &str) -> Command {
    let mut command = Command::new(std::env::current_exe().unwrap());
    command.arg(how);
    command
}

/// What is written to is closed on the other side already.
fn unread() -> PipeWriter {
    pipe().unwrap().1
}

fn stderr(out: &Output) -> String {
    String::from_utf8(out.stderr.clone()).unwrap()
}

fn a_closed_stdout_ends_it_silently_and_lets_go() {
    let mut command = itself("printing");
    let out = command.stdout(unread()).stderr(Stdio::piped());
    let out = out.spawn().unwrap().wait_with_output().unwrap();
    assert_eq!(out.status.code(), Some(ENDED), "{out:?}");
    assert_eq!(stderr(&out), "let go");
}

fn another_panic_is_told_and_ends_it_as_a_crash() {
    for closed in [false, true] {
        let mut command = itself("broken");
        if closed {
            command.stdout(unread());
        }
        let out = command.stderr(Stdio::piped()).spawn().unwrap();
        let out = out.wait_with_output().unwrap();
        assert_eq!(out.status.code(), Some(101), "{out:?}");
        let said = stderr(&out);
        assert_eq!(said.matches("another reason").count(), 1, "{said}");
        assert!(said.ends_with("let go"), "{said}");
    }
}

fn work_that_ends_well_gives_its_answer() {
    let out = itself("whole").output().unwrap();
    assert!(out.status.success(), "{out:?}");
    assert_eq!(out.stdout, b"7");
}

fn envai_itself_ends_silently() {
    let home = tempfile::tempdir().unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_envai"));
    command
        .args(["copy", "list"])
        .current_dir(home.path())
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", home.path())
        .stdout(unread())
        .stderr(Stdio::piped());
    let out = command.spawn().unwrap().wait_with_output().unwrap();
    assert_eq!(out.status.code(), Some(ENDED), "{out:?}");
    assert_eq!(stderr(&out), "");
}
