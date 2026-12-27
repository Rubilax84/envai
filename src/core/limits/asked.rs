//! `claude -p /usage`, asked and read: Claude Code asks its own server with
//! its own login, which envai never reads. No model is called, so it costs
//! the account nothing.
//!
//! It is started with none of the person's hooks, MCP servers, plugins and
//! skills (`--safe-mode`; a Claude too old to know that refuses to start), so
//! no hook of envai's own can bring it here again, with no tool, keeping no
//! session, in an empty folder of its own where nobody works, and is killed
//! with all it started when its time is up. Whatever goes wrong is the same
//! `None`: nothing it printed reaches an error.

use std::ffi::OsString;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

use serde::Deserialize;

use super::windows::Limits;
use super::{Source, said};
use crate::core::agent::Home;
use crate::core::claude::{self, CONFIG_DIR_VAR, Claude};
use crate::core::own_program::OwnProgram;
use crate::core::scratch::Scratch;
use crate::core::{bounded, spare};

/// The longest it is waited for. It takes two to ten seconds: it also reads
/// what its transcripts of a week say of the usage.
const WAIT: Duration = Duration::from_secs(30);
/// The most of its answer that is read.
const PRINTED: usize = 256 * 1024;
const ARGS: [&str; 8] = [
    "-p",
    "/usage",
    "--output-format",
    "json",
    "--no-session-persistence",
    "--safe-mode",
    "--tools",
    "",
];
/// Its resets are told in the universal time, and it does not update itself
/// on the way.
const SAID: [(&str, &str); 2] = [("TZ", "UTC"), ("DISABLE_AUTOUPDATER", "1")];
/// What a person switched off for Claude Code stays off. The last one stops
/// it from asking its server too: it tells what it was told before, if it was.
/// envai does not say it by itself, for that reason.
const SWITCHED_OFF: [&str; 4] = [
    "DISABLE_TELEMETRY",
    "DO_NOT_TRACK",
    "DISABLE_ERROR_REPORTING",
    "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC",
];
/// How this computer reaches the network, where it is not straight.
const NETWORK: [&str; 9] = [
    "HTTPS_PROXY",
    "https_proxy",
    "HTTP_PROXY",
    "http_proxy",
    "NO_PROXY",
    "no_proxy",
    "NODE_EXTRA_CA_CERTS",
    "SSL_CERT_FILE",
    "SSL_CERT_DIR",
];

/// The profile's own Claude Code.
pub struct ClaudeCode<'a> {
    /// The person's home folder.
    home: &'a Path,
    program: &'a OwnProgram,
    /// The `PATH` variable.
    path: Option<OsString>,
    wait: Duration,
}

impl<'a> ClaudeCode<'a> {
    pub fn new(home: &'a Path, program: &'a OwnProgram) -> Self {
        Self {
            home,
            program,
            path: std::env::var_os("PATH"),
            wait: WAIT,
        }
    }

    fn asking(&self, program: &Path, profile: &Path, dir: &Path) -> Command {
        let mut claude = spare::command(program, self.home, dir);
        claude.args(ARGS).envs(SAID);
        spare::keep(&mut claude, &NETWORK);
        spare::keep(&mut claude, &SWITCHED_OFF);
        // Claude finds the usual profile's login only where nothing is said.
        if profile != claude::usual_profile(self.home) {
            claude.env(CONFIG_DIR_VAR, profile);
        }
        claude
    }
}

impl Source for ClaudeCode<'_> {
    /// Read from a file: a Claude nobody is signed in to is not started.
    fn has_account(&self, profile: &Path) -> bool {
        claude::has_account(profile, self.home)
    }

    fn limits(&self, profile: &Path, now: i64) -> Option<Limits> {
        let program = self.program.to_start(Claude.command(), self.path.clone())?;
        let dir = Scratch::new("limits").ok()?;
        let mut claude = self.asking(&program, profile, dir.path());
        let printed = bounded::output_grouped(&mut claude, Stdio::null(), self.wait, PRINTED);
        let printed = printed.ok().filter(|it| it.status.success())?;
        let limits = answer(&printed.stdout, now)?;
        let fetched = claude::usage_fetched(profile, self.home);
        Some(Limits {
            observed: Some(fetched.map_or(now, |at| at.min(now))),
            ..limits
        })
    }
}

#[derive(Deserialize)]
struct Answer {
    is_error: bool,
    result: String,
}

fn answer(printed: &[u8], now: i64) -> Option<Limits> {
    let answer = serde_json::from_slice::<Answer>(printed).ok()?;
    said::limits(&answer.result, now).filter(|_| !answer.is_error)
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;
    use std::path::PathBuf;
    use std::time::Instant;

    use super::*;

    /// 2026-12-27T17:15:00Z.
    const NOW: i64 = 1_798_391_700;
    const TOLD: &str = r#"{"type":"result","is_error":false,"num_turns":0,"result":"Current session: 12% used · resets Dec 27 at 8:40pm (UTC)\nCurrent week (all models): 34% used · resets Dec 29 at 11am (UTC)"}"#;

    /// A home folder with a `claude` made of `body` on its `PATH`.
    struct Person {
        dir: tempfile::TempDir,
        program: OwnProgram,
    }

    impl Person {
        fn new(body: &str) -> Self {
            let dir = tempfile::tempdir().unwrap();
            let program = dir.path().join("bin/claude");
            std::fs::create_dir_all(program.parent().unwrap()).unwrap();
            std::fs::write(&program, format!("#!/bin/sh\n{body}\n")).unwrap();
            std::fs::set_permissions(&program, PermissionsExt::from_mode(0o755)).unwrap();
            Self {
                dir,
                program: OwnProgram::OnPath,
            }
        }

        fn at(&self, place: &str) -> PathBuf {
            self.dir.path().join(place)
        }

        fn asking(&self, wait: Duration) -> ClaudeCode<'_> {
            ClaudeCode {
                home: self.dir.path(),
                program: &self.program,
                path: Some(self.at("bin").into()),
                wait,
            }
        }

        fn told(&self, profile: &str) -> Option<Limits> {
            self.asking(WAIT).limits(&self.at(profile), NOW)
        }
    }

    fn shares(limits: Option<Limits>) -> Option<(Option<u8>, Option<u8>)> {
        limits.map(|limits| (limits.five_hours.reported, limits.week.reported))
    }

    #[test]
    fn claude_is_asked_from_an_empty_folder_with_little_of_the_environment() {
        let person = Person::new(&format!(
            r#"{{ pwd; echo "args:$*"; echo "files:$(ls -A)"; echo "stdin:$(cat)"; env; }} > "$HOME/seen"
printf '%s' '{TOLD}'"#
        ));
        assert_eq!(shares(person.told("work")), Some((Some(12), Some(34))));
        let seen = std::fs::read_to_string(person.at("seen")).unwrap();
        let has = |line: &str| seen.lines().any(|it| it == line);
        let folder = Path::new(seen.lines().next().unwrap());
        let passing = crate::core::sessions::passing_places();
        assert!(passing.iter().any(|place| folder.starts_with(place)));
        assert!(!folder.exists(), "gone after");
        assert!(has("files:") && has("stdin:"), "{seen}");
        let args =
            "args:-p /usage --output-format json --no-session-persistence --safe-mode --tools ";
        assert!(has(args), "{seen}");
        assert!(has("TZ=UTC") && has("DISABLE_AUTOUPDATER=1"), "{seen}");
        assert!(!seen.contains("NONESSENTIAL"), "it would not ask: {seen}");
        assert!(has(&format!(
            "CLAUDE_CONFIG_DIR={}",
            person.at("work").display()
        )));
        assert!(!seen.contains("CARGO"), "the rest is left out: {seen}");
        assert!(person.told(".claude").is_some());
        let seen = std::fs::read_to_string(person.at("seen")).unwrap();
        assert!(!seen.contains("CLAUDE_CONFIG_DIR"), "the usual one: {seen}");
    }

    #[test]
    fn an_answer_claude_had_before_is_as_old_as_it_says() {
        let person = Person::new(&format!("printf '%s' '{TOLD}'"));
        let observed = |fetched: &str| {
            std::fs::create_dir_all(person.at("p")).unwrap();
            let file = format!(r#"{{"cachedUsageUtilization":{fetched}}}"#);
            std::fs::write(person.at("p/.claude.json"), file).unwrap();
            person.told("p").unwrap().observed
        };
        let at = |secs: i64| format!(r#"{{"fetchedAtMs":{}}}"#, secs * 1000 + 999);
        assert_eq!(person.told("p").unwrap().observed, Some(NOW), "no file");
        assert_eq!(observed(&at(NOW - 240)), Some(NOW - 240));
        assert_eq!(observed(&at(NOW + 2)), Some(NOW), "fetched meanwhile");
        for unsaid in ["null", "{}", r#"{"fetchedAtMs":"soon"}"#] {
            assert_eq!(observed(unsaid), Some(NOW), "{unsaid}");
        }
    }

    #[test]
    fn a_claude_that_fails_or_says_something_else_tells_nothing() {
        let said = |body: &str| shares(Person::new(body).told("p"));
        let print = |text: &str| format!("printf '%s' '{text}'");
        assert!(said(&print(TOLD)).is_some());
        let error = TOLD.replace("\"is_error\":false", "\"is_error\":true");
        assert_eq!(said(&print(&error)), None);
        assert_eq!(said(&format!("{}; exit 1", print(TOLD))), None);
        let too_old = "echo \"error: unknown option '--safe-mode'\" >&2; exit 1";
        assert_eq!(said(too_old), None);
        let unknown = r#"{"is_error":false,"result":"Unknown command: /usage"}"#;
        assert_eq!(said(&print(unknown)), None);
        for broken in ["", "{", "[]", r#"{"result":"x"}"#, r#"{"is_error":false}"#] {
            assert_eq!(said(&print(broken)), None, "{broken}");
        }
    }

    #[test]
    fn one_that_hangs_is_killed_with_what_it_started() {
        let person = Person::new(r#"sleep 60 & echo $! > "$HOME/pid"; wait"#);
        let begun = Instant::now();
        let asking = person.asking(Duration::from_millis(500));
        assert_eq!(asking.limits(&person.at("p"), NOW), None);
        assert!(begun.elapsed() < Duration::from_secs(20));
        let pid = std::fs::read_to_string(person.at("pid")).unwrap();
        let is_there = || {
            let mut kill = Command::new("/bin/kill");
            let kill = kill.args(["-0", pid.trim()]).stderr(Stdio::null());
            kill.status().unwrap().success()
        };
        let until = Instant::now() + Duration::from_secs(5);
        while is_there() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(!is_there(), "what it started is left");
    }

    #[test]
    fn with_no_claude_on_the_path_nothing_is_told() {
        let person = Person::new("exit 0");
        std::fs::remove_file(person.at("bin/claude")).unwrap();
        assert_eq!(person.told("p"), None);
        let mut asking = person.asking(WAIT);
        asking.path = None;
        assert_eq!(asking.limits(&person.at("p"), NOW), None);
    }

    #[test]
    fn somebody_is_signed_in_where_the_account_file_names_an_account() {
        let person = Person::new("exit 0");
        let asking = person.asking(WAIT);
        let has = |profile: &str| asking.has_account(&person.at(profile));
        assert!(!has("p"), "no file");
        std::fs::create_dir_all(person.at("p")).unwrap();
        std::fs::write(person.at("p/.claude.json"), "{}").unwrap();
        assert!(!has("p"), "signed out, or in by a key");
        let account = r#"{"oauthAccount":{"emailAddress":"a@example.com"}}"#;
        std::fs::write(person.at("p/.claude.json"), account).unwrap();
        assert!(has("p"));
        assert!(!has(".claude"), "the usual one's lies beside it");
        std::fs::write(person.at(".claude.json"), account).unwrap();
        assert!(has(".claude"));
    }
}
