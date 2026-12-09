//! A program asked a question and given a time to answer. What it prints is
//! read while it runs, so a long answer never fills the pipe and stalls it,
//! and kept only up to a size; one that runs past its time is killed. A
//! program that leaves a child of its own holding the pipe open is not
//! waited on past the time either.

use std::io::{self, ErrorKind, Read};
use std::process::{Child, Command, Output, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use super::fsutil::when_not_busy;

const POLL: Duration = Duration::from_millis(10);

/// What `command` printed (at most `most` bytes of each stream) and how it
/// ended, if it ended within `limit`. stdin is closed; stdout and stderr
/// are piped here.
pub fn output(command: &mut Command, limit: Duration, most: usize) -> io::Result<Output> {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = when_not_busy(|| command.spawn())?;
    let deadline = Instant::now() + limit;
    let stdout = reading(child.stdout.take(), most);
    let stderr = reading(child.stderr.take(), most);
    let status = match ended(&mut child, deadline) {
        Some(status) => status,
        None => {
            let _ = child.kill();
            let _ = child.wait();
            return Err(io::Error::new(
                ErrorKind::TimedOut,
                "it did not answer in time",
            ));
        }
    };
    let left = || deadline.saturating_duration_since(Instant::now());
    let stdout = stdout.recv_timeout(left()).unwrap_or_default();
    let stderr = stderr.recv_timeout(left()).unwrap_or_default();
    Ok(Output {
        status,
        stdout,
        stderr,
    })
}

fn ended(child: &mut Child, deadline: Instant) -> Option<std::process::ExitStatus> {
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Some(status),
            Ok(None) if Instant::now() < deadline => thread::sleep(POLL),
            _ => return None,
        }
    }
}

/// The first `most` bytes of a stream, read on a thread of its own; the
/// rest is read and dropped, so the program is never left waiting to write.
fn reading(stream: Option<impl Read + Send + 'static>, most: usize) -> Receiver<Vec<u8>> {
    let (tell, read) = mpsc::channel();
    let Some(mut stream) = stream else {
        let _ = tell.send(Vec::new());
        return read;
    };
    thread::spawn(move || {
        let mut kept = Vec::new();
        let _ = stream.by_ref().take(most as u64).read_to_end(&mut kept);
        let _ = io::copy(&mut stream, &mut io::sink());
        let _ = tell.send(kept);
    });
    read
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sh(script: &str) -> Command {
        let mut command = Command::new("/bin/sh");
        command.args(["-c", script]);
        command
    }

    #[test]
    fn what_it_prints_is_kept_up_to_a_size_and_its_status_told() {
        let said = output(
            &mut sh("printf hello; printf oops >&2; exit 3"),
            Duration::from_secs(5),
            64,
        )
        .unwrap();
        assert_eq!(said.stdout, b"hello");
        assert_eq!(said.stderr, b"oops");
        assert_eq!(said.status.code(), Some(3));
        let cut = output(&mut sh("printf abcdef"), Duration::from_secs(5), 3).unwrap();
        assert_eq!(cut.stdout, b"abc");
    }

    #[test]
    fn a_long_answer_never_stalls_it() {
        let lots = "head -c 1000000 /dev/zero";
        let said = output(&mut sh(lots), Duration::from_secs(10), 16).unwrap();
        assert!(said.status.success());
        assert_eq!(said.stdout.len(), 16);
    }

    #[test]
    fn one_past_its_time_is_killed_and_one_that_cannot_start_fails() {
        let started = Instant::now();
        let late = output(&mut sh("sleep 5"), Duration::from_millis(100), 16);
        assert_eq!(late.unwrap_err().kind(), ErrorKind::TimedOut);
        assert!(started.elapsed() < Duration::from_secs(3));
        let missing = output(
            &mut Command::new("/nonexistent/program"),
            Duration::from_secs(1),
            1,
        );
        assert!(missing.is_err());
    }

    #[test]
    fn a_child_left_holding_the_pipe_is_not_waited_for() {
        let started = Instant::now();
        let said = output(
            &mut sh("printf ok; sleep 5 &"),
            Duration::from_millis(300),
            16,
        )
        .unwrap();
        assert!(said.status.success());
        assert!(started.elapsed() < Duration::from_secs(3));
    }
}
