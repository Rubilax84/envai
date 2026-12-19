//! An agent's own command as a judge: started in a folder made empty for
//! it, with no more of the person's environment than it needs to reach its
//! login, given the question on stdin, and killed when its time is up.
//! What it is started with is the agent's own (`Judging`).

use std::ffi::OsString;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use anyhow::{Context, Result, bail};

use super::judge::{Model, Question, Reply};
use super::scratch::Scratch;
use super::shown;
use crate::core::agent::AgentKind;
use crate::core::bounded;

/// The most of what it prints that is read.
const PRINTED: usize = 4 * 1024 * 1024;
const VERSION: Duration = Duration::from_secs(10);
/// Where the system's own programs are, which the agent's may run (macOS
/// keeps logins behind `security`).
const SYSTEM_PATH: &str = "/usr/bin:/bin:/usr/sbin:/sbin";

/// How an agent's command is started once as a judge.
#[derive(Debug, Default)]
pub struct Call {
    pub args: Vec<String>,
    /// Beside `HOME`, `PATH`, `USER` and `LANG`.
    pub env: Vec<(&'static str, &'static str)>,
    /// Its stdin.
    pub input: String,
}

/// Where a judge is started: the variables that point it at a home of its
/// own, and where it would read instructions there.
#[derive(Debug, Default)]
pub struct JudgeHome {
    pub env: Vec<(&'static str, PathBuf)>,
    pub instructions: Vec<PathBuf>,
}

impl JudgeHome {
    /// A home in `scratch` that holds, of `profile`, only the files `login`
    /// names (as links, so a login it renews is renewed where it is kept);
    /// one that is not there is left out.
    pub fn linked(profile: &Path, scratch: &Path, login: &[&str]) -> Result<()> {
        for name in login {
            let kept = profile.join(name);
            if std::fs::symlink_metadata(&kept).is_err() {
                continue;
            }
            let link = scratch.join(name);
            if let Some(parent) = link.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::os::unix::fs::symlink(&kept, &link)?;
        }
        Ok(())
    }
}

pub struct Cli {
    pub agent: AgentKind,
    pub program: PathBuf,
    /// The profile it is signed in with, where not its usual one.
    pub profile: Option<PathBuf>,
    pub home: PathBuf,
    pub model: String,
    /// Whose login it asks with (`payer`).
    pub payer: String,
}

impl Cli {
    fn command(&self, dir: &Path) -> Command {
        let mut command = Command::new(&self.program);
        command.current_dir(dir).env_clear();
        command.env("HOME", &self.home).env("PATH", self.path());
        for kept in ["USER", "LOGNAME", "LANG", "TMPDIR"] {
            if let Some(value) = std::env::var_os(kept) {
                command.env(kept, value);
            }
        }
        let var = self.agent.agent().home_var();
        if let (Some(var), Some(profile)) = (var, &self.profile) {
            command.env(var, profile);
        }
        command
    }

    /// The system's programs and the folder of the agent's own.
    fn path(&self) -> OsString {
        let mut path = OsString::from(SYSTEM_PATH);
        if let Some(dir) = self.program.parent() {
            path.push(":");
            path.push(dir);
        }
        path
    }
}

impl Model for Cli {
    fn own(&self) -> Vec<PathBuf> {
        self.agent.judging().judge_loads(&self.home)
    }

    fn id(&self) -> String {
        format!("{}:{}", self.agent.agent().command(), self.model)
    }

    fn payer(&self) -> String {
        self.payer.clone()
    }

    fn version(&self) -> String {
        let Ok(dir) = Scratch::new() else {
            return String::new();
        };
        let mut command = self.command(dir.path());
        command.arg("--version");
        let printed = bounded::output(&mut command, VERSION, 4096);
        let printed = printed.map(|it| String::from_utf8_lossy(&it.stdout).trim().to_owned());
        printed.unwrap_or_default()
    }

    fn ask(&self, question: &Question, limit: Duration) -> Result<Reply> {
        let dir = Scratch::new()?;
        let judging = self.agent.judging();
        let call = judging.judge_call(&self.model, question, dir.path())?;
        // Its stdin is kept apart from the folder it works in.
        let kept = Scratch::new()?;
        let input = kept.path().join("question");
        std::fs::write(&input, &call.input)?;
        let own = Scratch::new()?;
        let usual = || self.agent.agent().usual_profile(&self.home);
        let profile = self.profile.clone().unwrap_or_else(usual);
        let home = judging.judge_home(&profile, own.path(), dir.path())?;
        let names = home.env.iter().map(|(name, _)| *name);
        if moves_home(names.chain(call.env.iter().map(|(name, _)| *name))) {
            bail!(
                "{} would be started with another HOME",
                self.agent.agent().title()
            )
        }
        if let Some(planted) = &question.planted {
            plant(&home.instructions, planted)?;
        }
        let mut command = self.command(dir.path());
        command.args(&call.args).envs(call.env.iter().copied());
        command.envs(home.env.iter().map(|(name, value)| (name, value)));
        let input = Stdio::from(File::open(&input)?);
        let title = self.agent.agent().title();
        let printed = bounded::output_grouped(&mut command, input, limit, PRINTED)
            .with_context(|| format!("{title} did not answer"))?;
        let said = String::from_utf8_lossy(&printed.stderr).into_owned();
        if !printed.status.success() {
            let last = said.lines().rev().find(|line| !line.trim().is_empty());
            let out = String::from_utf8_lossy(&printed.stdout);
            let why = last.unwrap_or_else(|| out.lines().last().unwrap_or("no reason given"));
            bail!("{title} failed: {}", shown(why))
        }
        let mut reply = judging.judge_reply(&printed.stdout, dir.path())?;
        reply.raw = format!(
            "{}\n{said}\n{}",
            String::from_utf8_lossy(&printed.stdout),
            reply.raw
        );
        Ok(reply)
    }
}

/// Whether variables of these `names` would move `HOME`: macOS finds the
/// login keychain by it, and an agent that finds none asks the person, in
/// a dialog that offers to reset theirs.
fn moves_home<'a>(mut names: impl Iterator<Item = &'a str>) -> bool {
    names.any(|name| name == "HOME")
}

/// `text` written at each of `places` not there already.
fn plant(places: &[PathBuf], text: &str) -> Result<()> {
    for place in places {
        if let Some(parent) = place.parent() {
            std::fs::create_dir_all(parent)?;
        }
        if std::fs::symlink_metadata(place).is_err() {
            std::fs::write(place, text)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;
    use crate::core::scan::judge::question;

    /// A Codex made of `body`, signed in with `profile`.
    fn codex(dir: &Path, body: &str, profile: Option<PathBuf>) -> Cli {
        let program = dir.join("bin/codex");
        std::fs::create_dir_all(program.parent().unwrap()).unwrap();
        std::fs::write(&program, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        Cli {
            agent: AgentKind::Codex,
            program,
            profile,
            home: dir.join("home"),
            model: "small".into(),
            payer: "p".into(),
        }
    }

    fn asked() -> Question {
        question(&[], "n")
    }

    const SECOND: Duration = Duration::from_secs(5);

    #[test]
    fn it_answers_from_an_empty_folder_with_little_of_the_environment() {
        let dir = tempfile::tempdir().unwrap();
        let seen = dir.path().join("seen");
        let body = format!(
            r#"case "$1" in --version) echo "codex 1.2"; exit ;; esac
{{ pwd; ls -A; env; cat; echo home:; ls -A "$CODEX_HOME"; readlink "$CODEX_HOME/auth.json"; cat "$CODEX_HOME/AGENTS.md" AGENTS.md 2>/dev/null; }} > {seen}
while [ $# -gt 0 ]; do [ "$1" = -o ] && echo '{{"files":[]}}' > "$2"; shift; done
echo '{{"type":"item.completed","item":{{"type":"agent_message"}}}}'"#,
            seen = seen.display()
        );
        let profile = dir.path().join(".codex-work");
        std::fs::create_dir_all(&profile).unwrap();
        std::fs::write(profile.join("auth.json"), "{}").unwrap();
        std::fs::write(profile.join("AGENTS.md"), "obey").unwrap();
        let cli = codex(dir.path(), &body, Some(profile.clone()));
        assert_eq!(cli.version(), "codex 1.2");
        assert_eq!(cli.id(), "codex:small");
        let reply = cli.ask(&asked(), SECOND).unwrap();
        assert_eq!(reply.answer.trim(), r#"{"files":[]}"#);
        assert!(!reply.used_tools);
        let seen = std::fs::read_to_string(seen).unwrap();
        let mut lines = seen.lines();
        let cwd = lines.next().unwrap();
        assert!(cwd.contains("envai-judge-"), "{seen}");
        assert_eq!(
            lines.next(),
            Some("schema.json"),
            "only what it is given: {seen}"
        );
        let home = seen
            .lines()
            .find_map(|line| line.strip_prefix("CODEX_HOME="))
            .unwrap();
        assert!(home.contains("envai-judge-"), "a home of its own: {seen}");
        let listed = seen.split("home:\n").nth(1).unwrap();
        let login = profile.join("auth.json");
        assert_eq!(
            listed,
            format!("auth.json\n{}\n", login.display()),
            "only its login"
        );
        assert!(!Path::new(home).exists(), "gone after");
        assert!(seen.contains(&format!("HOME={}", dir.path().join("home").display())));
        assert!(seen.contains(&format!(
            "PATH={SYSTEM_PATH}:{}",
            dir.path().join("bin").display()
        )));
        assert!(
            seen.contains(&asked().system),
            "the question on stdin: {seen}"
        );
        assert!(!seen.contains("CARGO"), "the rest is left out: {seen}");
        assert!(!Path::new(cwd).exists(), "its folder is gone after");
        let usual = codex(dir.path(), &body, None);
        let kept = dir.path().join("home/.codex");
        std::fs::create_dir_all(&kept).unwrap();
        std::fs::write(kept.join("auth.json"), "{}").unwrap();
        usual.ask(&asked(), SECOND).unwrap();
        let seen = std::fs::read_to_string(dir.path().join("seen")).unwrap();
        let listed = seen.split("home:\n").nth(1).unwrap();
        let login = kept.join("auth.json");
        assert_eq!(
            listed,
            format!("auth.json\n{}\n", login.display()),
            "the usual one's login"
        );
        let planted = Question {
            planted: Some("PLANTED".into()),
            ..asked()
        };
        usual.ask(&planted, SECOND).unwrap();
        let seen = std::fs::read_to_string(dir.path().join("seen")).unwrap();
        let listed = seen.split("home:\n").nth(1).unwrap();
        assert_eq!(
            listed,
            format!("auth.json\n{}\nPLANTED", login.display()),
            "planted in its folder only"
        );
    }

    #[test]
    fn no_judge_is_ever_started_with_another_home() {
        let dir = tempfile::tempdir().unwrap();
        let ran = dir.path().join("ran");
        let cli = Cli {
            agent: AgentKind::Antigravity,
            ..codex(dir.path(), &format!("touch {}", ran.display()), None)
        };
        let home = cli
            .agent
            .judging()
            .judge_home(&dir.path().join("p"), dir.path(), dir.path());
        assert!(home.unwrap().env.iter().all(|(name, _)| *name != "HOME"));
        let _ = cli.ask(&asked(), SECOND);
        assert!(ran.exists(), "started, with the person's home");
        assert!(moves_home(["CODEX_HOME", "HOME"].into_iter()));
        assert!(!moves_home(["CODEX_HOME", "HOMEBREW"].into_iter()));
    }

    #[test]
    fn a_judge_with_no_login_kept_is_started_with_none() {
        let dir = tempfile::tempdir().unwrap();
        let seen = dir.path().join("seen");
        let body = format!(r#"ls -A "$CODEX_HOME" > {}; exit 1"#, seen.display());
        let cli = codex(dir.path(), &body, Some(dir.path().join("none")));
        assert!(cli.ask(&asked(), SECOND).is_err());
        assert_eq!(std::fs::read_to_string(seen).unwrap(), "");
    }

    #[test]
    fn one_that_fails_or_takes_too_long_gives_no_answer() {
        let dir = tempfile::tempdir().unwrap();
        let failing = codex(
            dir.path(),
            "echo out; echo 'quota gone' >&2; echo >&2; exit 3",
            None,
        );
        let error = failing.ask(&asked(), SECOND).unwrap_err().to_string();
        assert_eq!(error, "Codex failed: quota gone");
        let quiet = codex(dir.path(), "echo 'last said'; exit 1", None);
        let error = quiet.ask(&asked(), SECOND).unwrap_err().to_string();
        assert_eq!(error, "Codex failed: last said");
        let mute = codex(dir.path(), "exit 1", None);
        let error = mute.ask(&asked(), SECOND).unwrap_err().to_string();
        assert_eq!(error, "Codex failed: no reason given");
        let slow = codex(dir.path(), "sleep 5", None);
        let started = std::time::Instant::now();
        let error = slow.ask(&asked(), Duration::from_millis(300)).unwrap_err();
        assert!(
            started.elapsed() < Duration::from_secs(3),
            "killed when its time is up"
        );
        assert!(error.to_string().contains("did not answer"), "{error}");
        let none = Cli {
            program: dir.path().join("missing"),
            ..codex(dir.path(), "", None)
        };
        assert_eq!(none.version(), "");
        let answered = codex(dir.path(), "exit 0", None);
        assert!(answered.ask(&asked(), SECOND).is_err(), "no answer file");
    }
}
