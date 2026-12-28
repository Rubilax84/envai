//! A program asked a question and given a time to answer. What it prints is
//! read while it runs, so a long answer never fills the pipe and stalls it,
//! and kept only up to a size; one that runs past its time is killed. A
//! program that leaves a child of its own holding the pipe open is not
//! waited on past the time either; what was printed until then is kept.

use std::io::{self, ErrorKind, Read};
use std::iter;
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, ExitStatus, Output, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use rustix::process::{Pid, Signal, kill_process_group};

use super::caretaker::{self, Kept};
use super::fsutil::when_not_busy;

/// How long between two looks at whether a program has ended. Most answer
/// within a few milliseconds and are waited on by commands that take little
/// more themselves, so the first looks are close together.
const CLOSE_POLL: Duration = Duration::from_millis(1);
const CLOSE_LOOKS: usize = 50;
const POLL: Duration = Duration::from_millis(10);

/// What `command` printed (at most `most` bytes of each stream) and how it
/// ended, if it ended within `limit`. stdin is closed; stdout and stderr
/// are piped here.
pub fn output(command: &mut Command, limit: Duration, most: usize) -> io::Result<Output> {
    output_from(command, Stdio::null(), limit, most)
}

/// The same, with `input` as its stdin.
pub fn output_from(
    command: &mut Command,
    input: Stdio,
    limit: Duration,
    most: usize,
) -> io::Result<Output> {
    run(command, input, limit, most, Reach::Itself)
}

/// The same, started in a process group of its own: whatever it started
/// is killed with it, past its time, once it has ended and where envai ends
/// first, however that comes.
pub fn output_grouped(
    command: &mut Command,
    input: Stdio,
    limit: Duration,
    most: usize,
) -> io::Result<Output> {
    command.process_group(0);
    run(command, input, limit, most, Reach::Group)
}

/// How `command` ended, if it ended within `limit`. It is given nothing to
/// read, and what it prints goes nowhere: envai reads no byte of it.
pub fn status(command: &mut Command, limit: Duration) -> io::Result<ExitStatus> {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let mut child = when_not_busy(|| command.spawn())?;
    in_time(&mut child, Instant::now() + limit, Reach::Itself)
}

/// What is ended with a program.
#[derive(Clone, Copy)]
enum Reach {
    Itself,
    /// All of the process group it leads.
    Group,
}

impl Reach {
    fn kill(self, child: &mut Child) {
        match self {
            Reach::Itself => {
                let _ = child.kill();
            }
            Reach::Group => signal_group(child, Signal::KILL),
        }
    }

    /// A group is out of the terminal's reach: it is looked after until this
    /// is dropped.
    fn kept(self, child: &Child) -> Option<Kept> {
        matches!(self, Reach::Group).then(|| caretaker::group(child))
    }
}

/// `signal` to every process of the group `child` was started to lead.
pub fn signal_group(child: &Child, signal: Signal) {
    let _ = kill_process_group(Pid::from_child(child), signal);
}

fn run(
    command: &mut Command,
    input: Stdio,
    limit: Duration,
    most: usize,
    reach: Reach,
) -> io::Result<Output> {
    command
        .stdin(input)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = when_not_busy(|| command.spawn())?;
    let _kept = reach.kept(&child);
    let deadline = Instant::now() + limit;
    let stdout = reading(child.stdout.take(), most);
    let stderr = reading(child.stderr.take(), most);
    let status = in_time(&mut child, deadline, reach)?;
    // What it left running would hold the pipes past the time.
    reach.kill(&mut child);
    let left = || deadline.saturating_duration_since(Instant::now());
    let stdout = stdout.within(left());
    let stderr = stderr.within(left());
    Ok(Output {
        status,
        stdout,
        stderr,
    })
}

/// How `child` ended by `deadline`; killed past it.
fn in_time(child: &mut Child, deadline: Instant, reach: Reach) -> io::Result<ExitStatus> {
    ended(child, deadline, thread::sleep).ok_or_else(|| {
        reach.kill(child);
        let _ = child.wait();
        io::Error::new(ErrorKind::TimedOut, "it did not answer in time")
    })
}

/// How `child` ended by `deadline`; `rest` passes the time between two looks.
fn ended(
    child: &mut Child,
    deadline: Instant,
    mut rest: impl FnMut(Duration),
) -> Option<ExitStatus> {
    let mut polls = iter::repeat_n(CLOSE_POLL, CLOSE_LOOKS).chain(iter::repeat(POLL));
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Some(status),
            Ok(None) if Instant::now() < deadline => rest(polls.next()?),
            _ => return None,
        }
    }
}

/// A stream being read on a thread of its own.
struct Reading {
    kept: Arc<Mutex<Vec<u8>>>,
    ended: Receiver<()>,
}

impl Reading {
    /// What was read by the stream's end, or by the end of `left`: another
    /// program may hold the pipe open long after the answer came.
    fn within(self, left: Duration) -> Vec<u8> {
        let _ = self.ended.recv_timeout(left);
        std::mem::take(&mut *self.kept.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

/// Reads a stream and keeps its first `most` bytes; the rest is read and
/// dropped, so the program is never left waiting to write.
fn reading(stream: Option<impl Read + Send + 'static>, most: usize) -> Reading {
    let (tell, ended) = mpsc::channel();
    let kept = Arc::new(Mutex::new(Vec::new()));
    let keep = Arc::clone(&kept);
    if let Some(mut stream) = stream {
        thread::spawn(move || {
            let mut piece = [0; 8192];
            let mut room = most;
            loop {
                let read = match stream.read(&mut piece) {
                    Ok(0) => break,
                    Ok(read) => read,
                    Err(error) if error.kind() == ErrorKind::Interrupted => continue,
                    Err(_) => break,
                };
                let taken = read.min(room);
                room -= taken;
                keep.lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .extend_from_slice(&piece[..taken]);
            }
            let _ = tell.send(());
        });
    }
    Reading { kept, ended }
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
    fn how_it_ended_is_told_within_the_time_and_a_late_one_is_killed() {
        let long = Duration::from_secs(5);
        assert_eq!(status(&mut sh("exit 3"), long).unwrap().code(), Some(3));
        assert!(status(&mut sh("printf secret"), long).unwrap().success());
        let begun = Instant::now();
        let late = status(&mut sh("exec sleep 30"), Duration::from_millis(100));
        assert_eq!(late.unwrap_err().kind(), ErrorKind::TimedOut);
        assert!(begun.elapsed() < Duration::from_secs(10));
        let gone = status(&mut Command::new("/no/such/program"), long);
        assert_eq!(gone.unwrap_err().kind(), ErrorKind::NotFound);
    }

    #[test]
    fn it_is_looked_at_often_at_first_and_seldom_later() {
        let mut child = sh("exec sleep 30").spawn().unwrap();
        let pid = Pid::from_child(&child);
        let mut rests = Vec::new();
        let long = Instant::now() + Duration::from_secs(60);
        let how = ended(&mut child, long, |time| {
            rests.push(time);
            if rests.len() == CLOSE_LOOKS + 2 {
                rustix::process::kill_process(pid, Signal::KILL).unwrap();
            }
        });
        assert!(how.is_some_and(|status| !status.success()));
        let (first, later) = rests.split_at(CLOSE_LOOKS);
        assert!(first.iter().all(|time| *time == CLOSE_POLL), "{first:?}");
        assert!(later.iter().all(|time| *time == POLL), "{later:?}");
        let mut late = sh("exec sleep 30").spawn().unwrap();
        let none = ended(&mut late, Instant::now(), |_| panic!("its time is over"));
        assert_eq!(none, None);
        late.kill().unwrap();
        late.wait().unwrap();
    }

    #[test]
    fn what_it_is_given_is_its_stdin() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("in");
        std::fs::write(&file, "asked").unwrap();
        let input = Stdio::from(std::fs::File::open(&file).unwrap());
        let said = output_from(&mut sh("cat"), input, Duration::from_secs(5), 64).unwrap();
        assert_eq!(said.stdout, b"asked");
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
            &mut sh("printf ok; printf no >&2; sleep 5 &"),
            Duration::from_millis(500),
            16,
        )
        .unwrap();
        assert!(said.status.success());
        assert_eq!((said.stdout, said.stderr), (b"ok".into(), b"no".into()));
        assert!(started.elapsed() < Duration::from_secs(3));
    }

    #[test]
    fn what_comes_after_it_ended_is_waited_for_within_the_time() {
        let said = output(
            &mut sh("(sleep 0.3; printf late) &"),
            Duration::from_secs(10),
            16,
        )
        .unwrap();
        assert_eq!(said.stdout, b"late");
    }

    /// Whether process `pid` is gone, waited for up to two seconds.
    fn gone(pid: &str) -> bool {
        let started = Instant::now();
        while started.elapsed() < Duration::from_secs(2) {
            let alive = Command::new("/bin/kill")
                .args(["-0", pid])
                .stderr(Stdio::null())
                .status();
            if !alive.is_ok_and(|status| status.success()) {
                return true;
            }
            thread::sleep(POLL);
        }
        false
    }

    #[test]
    fn what_a_grouped_program_started_is_killed_with_it() {
        let late = sh("sleep 30 & echo $! > \"$0\"; wait");
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("pid");
        let mut late = late;
        late.arg(&file);
        let said = output_grouped(&mut late, Stdio::null(), Duration::from_millis(300), 16);
        assert_eq!(said.unwrap_err().kind(), ErrorKind::TimedOut);
        let pid = std::fs::read_to_string(&file).unwrap();
        assert!(gone(pid.trim()), "past its time");
        let mut ended = sh("sleep 30 & echo $!");
        let started = Instant::now();
        let said = output_grouped(&mut ended, Stdio::null(), Duration::from_secs(10), 64).unwrap();
        assert!(started.elapsed() < Duration::from_secs(3), "not waited on");
        let pid = String::from_utf8(said.stdout).unwrap();
        assert!(gone(pid.trim()), "once it ended");
        let mut plain = sh("sleep 30 & echo $! > \"$0\"");
        plain.arg(&file);
        output(&mut plain, Duration::from_millis(300), 64).unwrap();
        let pid = std::fs::read_to_string(&file).unwrap();
        assert!(!gone(pid.trim()), "an ungrouped one's are its own");
        let _ = Command::new("/bin/kill")
            .args(["-KILL", pid.trim()])
            .status();
    }
}
