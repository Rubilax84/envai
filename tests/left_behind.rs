//! What envai asks something is not left behind where envai ends first: the
//! program, all it started and the folder made for it are gone soon after,
//! however envai ended. The programs asked here answer nothing and sleep.
#![cfg(unix)]

mod support;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::ExitStatusExt;
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use rustix::process::{Pid, Signal, kill_process, test_kill_process};
use support::*;

const ENVAI: &str = env!("CARGO_BIN_EXE_envai");

/// Every way a signal ends envai; at SIGKILL it can do nothing itself.
const ENDINGS: [Signal; 4] = [Signal::INT, Signal::TERM, Signal::HUP, Signal::KILL];

/// Tells who it is and who it started, then sleeps, once it is asked.
const SLEEPS: &str = r#"#!/bin/sh
case "$*" in
*usage*|exec*) ;;
*) echo "1.0.0"; exit 0 ;;
esac
sleep 60 &
echo "$$ $!" > "$HOME/asked.new"
mv "$HOME/asked.new" "$HOME/asked"
wait
"#;

/// A home where every agent is signed in and sleeps when it is asked.
struct Asking {
    world: World,
}

impl Asking {
    fn new() -> Self {
        let world = World::new();
        write_account(&world, ".claude", "alice@example.com");
        world.write(
            ".gemini/antigravity-cli/antigravity-oauth-token",
            "not a token",
        );
        world.write(".gemini/antigravity-cli/settings.json", "{}");
        world.write(".codex/auth.json", "{}");
        for name in ["claude", "agy", "codex"] {
            let file = world.write(&format!("usual/{name}"), SLEEPS);
            fs::set_permissions(file, fs::Permissions::from_mode(0o755)).unwrap();
        }
        Self { world }
    }

    fn told(&self, command: &mut Command) -> Child {
        let home = self.world.home.to_str().unwrap();
        command
            .current_dir(self.world.root())
            .env_clear()
            .env("PATH", format!("{home}/usual:/usr/bin:/bin"))
            .env("HOME", home)
            .env("TMPDIR", self.world.temp())
            .env("TERM", "xterm-256color")
            .env("ENVAI_KEEP_SHELL", "1")
            .env("HTTPS_PROXY", "http://127.0.0.1:9")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        command.spawn().unwrap()
    }

    /// The program asked and the one it started, once they run.
    fn asked(&self) -> [Pid; 2] {
        let file = self.world.home.join("asked");
        assert!(within(20, || file.exists()), "nobody was asked");
        let told = fs::read_to_string(file).unwrap();
        let mut pids = told.split_whitespace().map(|pid| pid.parse().unwrap());
        [(); 2].map(|()| Pid::from_raw(pids.next().unwrap()).unwrap())
    }

    fn folders(&self) -> usize {
        let names = fs::read_dir(self.world.temp()).unwrap();
        let names = names.map(|entry| entry.unwrap().file_name());
        names
            .filter(|name| name.to_string_lossy().starts_with("envai-"))
            .count()
    }

    /// Nothing of the question is left two seconds after envai ended.
    fn nothing_is_left(&self, asked: [Pid; 2], how: &str) {
        let runs = |pid: &Pid| test_kill_process(*pid).is_ok();
        let gone = within(2, || !asked.iter().any(runs) && self.folders() == 0);
        let left = asked.iter().filter(|pid| runs(pid)).count();
        // A test that fails leaves no program asleep either.
        for pid in asked.iter().filter(|pid| runs(pid)) {
            let _ = kill_process(*pid, Signal::KILL);
        }
        let folders = self.folders();
        assert!(gone, "{how}: {left} programs and {folders} folders left");
    }
}

fn within(seconds: u64, mut done: impl FnMut() -> bool) -> bool {
    let until = Instant::now() + Duration::from_secs(seconds);
    while Instant::now() < until {
        if done() {
            return true;
        }
        thread::sleep(Duration::from_millis(10));
    }
    done()
}

/// envai run with `args` in `home`, ended by `signal` while it asks.
fn ended_by(here: &Asking, args: &[&str], folders: usize, signal: Signal) {
    let how = format!("{args:?} by {signal:?}");
    let mut envai = here.told(Command::new(ENVAI).args(args));
    let asked = here.asked();
    assert_eq!(here.folders(), folders, "{how}: while it asks");
    let since = Instant::now();
    kill_process(Pid::from_child(&envai), signal).unwrap();
    let ended = envai.wait().unwrap();
    assert!(since.elapsed() < Duration::from_secs(1), "{how}: at once");
    assert_eq!(ended.signal(), Some(signal.as_raw()), "{how}: by it");
    here.nothing_is_left(asked, &how);
}

#[test]
fn a_claude_asked_for_its_limits_ends_with_envai() {
    for args in [&["limits"][..], &["status", "main"], &["ls"]] {
        for signal in ENDINGS {
            ended_by(&Asking::new(), args, 1, signal);
        }
    }
}

#[test]
fn an_antigravity_asked_for_its_limits_ends_with_envai() {
    for signal in ENDINGS {
        ended_by(&Asking::new(), &["limits", "--agent", "agy"], 0, signal);
    }
}

/// It is first asked about a secret in a folder of its own, beside the three
/// it always has.
#[test]
fn a_judge_ends_with_envai_and_all_its_folders_with_it() {
    for signal in ENDINGS {
        let here = Asking::new();
        here.world.write("work/app/CLAUDE.md", "# Notes\n");
        let mut set = here.told(Command::new(ENVAI).args(["config", "scan-judge", "codex"]));
        assert!(set.wait().unwrap().success());
        ended_by(&here, &["scan", "--judge"], 4, signal);
    }
}

/// `expect` holds the terminal: `q` is a key pressed there, and the terminal
/// closes with the end of `expect` itself.
#[cfg(target_os = "macos")]
#[test]
fn a_claude_the_dashboard_asked_ends_with_it() {
    for (how, last) in [
        ("q", "send q\nexpect eof"),
        ("a closed terminal", "close"),
        ("SIGTERM", "exec kill -TERM [exp_pid]\nexpect eof"),
    ] {
        let here = Asking::new();
        let home = here.world.home.display();
        let script = format!(
            "set timeout 20\nset stty_init \"rows 40 columns 130\"\nspawn {ENVAI}\n\
             expect_after -re \"\\033\\\\\\[6n\" {{ send \"\\033\\[1;1R\"; exp_continue }}\n\
             expect -ex quit {{}} timeout {{ exit 2 }}\n\
             while {{![file exists {{{home}/asked}}]}} {{ expect -timeout 1 -re never {{}} }}\n\
             {last}\nexit 0\n"
        );
        let file = here.world.write("drive.exp", &script);
        let mut driven = here.told(Command::new("/usr/bin/expect").arg(file));
        let asked = here.asked();
        assert!(driven.wait().unwrap().success(), "{how}");
        here.nothing_is_left(asked, how);
    }
}
