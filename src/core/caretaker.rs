//! What envai starts and makes for a moment, let go of however envai ends:
//! by itself, by a signal, killed, or replaced by a newer one. A program in a
//! process group of its own gets no Ctrl-C and would run on, and a folder
//! would stay. envai cannot clean up once it is gone, so a shell does
//! (`caretaker.sh`): it is told what is open, and the end of the pipe tells
//! it that envai ended. envai itself catches no signal and waits for nothing.
//!
//! One is started with the first thing it has to look after. Where it cannot
//! be, all goes on without it.

use std::io::Write;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Child, ChildStdin, Command, ExitStatus, Stdio};
use std::sync::{Mutex, OnceLock, PoisonError};

const SHELL: &str = "/bin/sh";
const SCRIPT: &str = include_str!("caretaker.sh");

static CARETAKER: OnceLock<Caretaker> = OnceLock::new();

/// Something the caretaker looks after until this is dropped.
pub struct Kept(Vec<u8>);

/// The process group `child` was started to lead is killed if envai ends.
pub fn group(child: &Child) -> Kept {
    Kept::told(format!("group {}\n", child.id()).into_bytes())
}

/// The folder at `path` is removed if envai ends. To be told before it is
/// made, so that there is no moment when it is not looked after.
pub fn folder(path: &Path) -> Kept {
    Kept::told([b"folder ", path.as_os_str().as_bytes(), b"\n"].concat())
}

impl Kept {
    fn told(what: Vec<u8>) -> Self {
        Caretaker::own().tell(b"+", &what);
        Self(what)
    }
}

impl Drop for Kept {
    fn drop(&mut self) {
        Caretaker::own().tell(b"-", &self.0);
    }
}

/// The pipe to the shell, where one could be started.
struct Caretaker(Option<Mutex<ChildStdin>>);

impl Caretaker {
    /// This envai's one.
    fn own() -> &'static Self {
        CARETAKER.get_or_init(|| Self(start(SHELL).map(Mutex::new)))
    }

    fn tell(&self, sign: &[u8], what: &[u8]) {
        // A thing is one line: a folder with a line break in its name would
        // be read as two, and is removed by envai alone.
        if what.iter().filter(|byte| **byte == b'\n').count() != 1 {
            return;
        }
        if let Some(pipe) = &self.0 {
            let mut pipe = pipe.lock().unwrap_or_else(PoisonError::into_inner);
            // One that is gone looks after nothing, which stops nobody.
            let _ = pipe.write_all(&[sign, what].concat());
        }
    }
}

/// Away from the terminal's signals and from the folder envai is in. The
/// shell started here ends at once and leaves the caretaker to the system,
/// so what envai becomes by `exec` has no child it does not know.
fn start(shell: &str) -> Option<ChildStdin> {
    let mut shell = Command::new(shell);
    shell
        .args(["-c", SCRIPT])
        .env_clear()
        .current_dir("/")
        .process_group(0)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let mut shell = shell.spawn().ok()?;
    let told = shell.stdin.take();
    shell.wait().ok().filter(ExitStatus::success)?;
    told
}

#[cfg(test)]
mod tests {
    use std::fs::{self, Permissions};
    use std::os::unix::fs::PermissionsExt;
    use std::thread;
    use std::time::{Duration, Instant};

    use super::*;

    /// The caretaker of an envai that ends when this is dropped.
    fn caretaker() -> Caretaker {
        let pipe = start(SHELL).expect("a shell");
        Caretaker(Some(Mutex::new(pipe)))
    }

    fn sleeping() -> Child {
        let mut sleep = Command::new("sleep");
        sleep.arg("30").process_group(0).spawn().unwrap()
    }

    fn line(kind: &str, what: impl std::fmt::Display) -> Vec<u8> {
        format!("{kind} {what}\n").into_bytes()
    }

    fn soon(done: impl FnMut() -> bool) -> bool {
        let mut done = done;
        let until = Instant::now() + Duration::from_secs(5);
        while Instant::now() < until {
            if done() {
                return true;
            }
            thread::sleep(Duration::from_millis(10));
        }
        false
    }

    #[test]
    fn what_is_open_at_the_end_is_let_go_of_and_nothing_else() {
        let home = tempfile::tempdir().unwrap();
        let [open, closed] = ["it's *open*  $(x)", "it's *"].map(|name| home.path().join(name));
        let (mut runs, mut ended) = (sleeping(), sleeping());
        let envai = caretaker();
        for dir in [&open, &closed] {
            fs::create_dir(dir).unwrap();
            fs::write(dir.join("answer"), "").unwrap();
            envai.tell(b"+", &line("folder", dir.display()));
        }
        for child in [&ended, &runs] {
            envai.tell(b"+", &line("group", child.id()));
        }
        envai.tell(b"-", &line("folder", closed.display()));
        envai.tell(b"-", &line("group", ended.id()));
        envai.tell(b"-", &line("group", "1"));
        thread::sleep(Duration::from_millis(100));
        assert!(
            open.exists() && runs.try_wait().unwrap().is_none(),
            "envai runs"
        );
        drop(envai);
        assert!(soon(|| runs.try_wait().unwrap().is_some()));
        assert!(soon(|| !open.exists()));
        assert!(closed.exists());
        assert!(ended.try_wait().unwrap().is_none());
        ended.kill().unwrap();
        ended.wait().unwrap();
    }

    #[test]
    fn a_folder_that_cannot_be_removed_at_once_is_tried_again() {
        let home = tempfile::tempdir().unwrap();
        let dir = home.path().join("busy");
        fs::create_dir(&dir).unwrap();
        fs::set_permissions(home.path(), Permissions::from_mode(0o500)).unwrap();
        let envai = caretaker();
        envai.tell(b"+", &line("folder", dir.display()));
        drop(envai);
        thread::sleep(Duration::from_millis(400));
        assert!(dir.exists());
        fs::set_permissions(home.path(), Permissions::from_mode(0o700)).unwrap();
        assert!(soon(|| !dir.exists()));
    }

    #[test]
    fn a_name_of_two_lines_is_never_taken_for_two_things() {
        let home = tempfile::tempdir().unwrap();
        let (other, asked) = (home.path().join("other"), home.path().join("asked"));
        for dir in [&other, &asked] {
            fs::create_dir(dir).unwrap();
        }
        let envai = caretaker();
        let two = format!("x\n+folder {}", other.display());
        envai.tell(b"+", &line("folder", two));
        envai.tell(b"+", &line("folder", asked.display()));
        drop(envai);
        assert!(soon(|| !asked.exists()));
        assert!(other.exists());
    }

    #[test]
    fn without_a_caretaker_all_goes_on() {
        assert!(start("/nowhere/sh").is_none());
        assert!(start("/usr/bin/false").is_none());
        Caretaker(None).tell(b"+", b"group 1\n");
        let gone = Caretaker(start("/usr/bin/true").map(Mutex::new));
        assert!(gone.0.is_some());
        gone.tell(b"+", b"group 1\n");
    }
}
