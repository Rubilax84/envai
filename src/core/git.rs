//! Asking git about a folder without letting the folder answer back: a
//! repository's own settings may name programs, and git would run them.

use std::ffi::OsString;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

use anyhow::{Context, Result, bail};

use super::bounded;

const GIT_DIR: &str = ".git";

/// What git says when the folder is in no repository after all.
const NO_REPOSITORY: &str = "not a git repository";

/// Whether a commit holds anything called `name` in the folder. macOS does not
/// tell `.ENVAI` from `.envai`, so neither does the question. Outside every
/// repository git is not asked at all: on a Mac without its developer tools
/// asking would bring up their installer. Inside one, a git that cannot
/// answer is an error, not a "no".
pub fn tracks(
    folder: &Path,
    name: &str,
    env: impl IntoIterator<Item = (OsString, OsString)>,
) -> Result<bool> {
    if !in_repository(folder) {
        return Ok(false);
    }
    let output = asking(folder, env)
        .args(["ls-files", "--"])
        .arg(format!(":(icase){name}"))
        .output()
        .context("git cannot be started to tell what is committed here")?;
    let said = String::from_utf8_lossy(&output.stderr);
    match output.status.success() {
        true => Ok(!output.stdout.is_empty()),
        false if said.contains(NO_REPOSITORY) => Ok(false),
        false => bail!(
            "git cannot tell what is committed here: {}",
            said.lines().next().unwrap_or("it says nothing")
        ),
    }
}

/// How long git has to name a commit before it is taken for not answering.
const COMMIT_WAIT: Duration = Duration::from_secs(5);
/// Far more than any answer asked of git here.
const ANSWER_BYTES: usize = 64 * 1024;
/// A full object name: 40 hex digits, 64 in a repository on SHA-256.
const OBJECT_NAMES: std::ops::RangeInclusive<usize> = 40..=64;

/// The full name of the commit `rev` (a hash or a prefix of one) is in the
/// repository of `folder`, or `None` when the folder is in no repository,
/// git does not know it, names more than one, cannot be started or does not
/// answer in time. Argv only, `--end-of-options` before the revision.
pub fn commit_of(
    folder: &Path,
    rev: &str,
    env: impl IntoIterator<Item = (OsString, OsString)>,
) -> Option<String> {
    if !in_repository(folder) {
        return None;
    }
    let mut rev_parse = asking(folder, env);
    rev_parse
        .args(["rev-parse", "--verify", "--quiet", "--end-of-options"])
        .arg(format!("{rev}^{{commit}}"));
    let said = bounded::output(&mut rev_parse, COMMIT_WAIT, ANSWER_BYTES).ok()?;
    let status = said.status;
    let said = String::from_utf8_lossy(&said.stdout);
    let name = said.trim();
    (status.success()
        && OBJECT_NAMES.contains(&name.len())
        && name.bytes().all(|b| b.is_ascii_hexdigit()))
    .then(|| name.to_ascii_lowercase())
}

/// How long each of git's answers about the folder now may take.
const NOW_WAIT: Duration = Duration::from_secs(5);

/// The folder as it is now: `git status --short --branch`, then `git diff
/// --stat HEAD` where it says anything (staged and not). None outside every
/// repository, or when git cannot tell; a part that fails is left out.
pub fn now(folder: &Path, env: impl IntoIterator<Item = (OsString, OsString)>) -> Option<String> {
    if !in_repository(folder) {
        return None;
    }
    let env: Vec<(OsString, OsString)> = env.into_iter().collect();
    let ask = |args: &[&str]| {
        let mut git = asking(folder, env.iter().cloned());
        git.args(args);
        let said = bounded::output(&mut git, NOW_WAIT, ANSWER_BYTES).ok()?;
        let text = String::from_utf8_lossy(&said.stdout).trim_end().to_owned();
        (said.status.success() && !text.is_empty()).then_some(text)
    };
    let status = ask(&["status", "--short", "--branch"])?;
    let diff = ask(&["diff", "--stat", "HEAD", "--"]);
    Some(match diff {
        Some(diff) => format!("{status}\n\n{diff}"),
        None => status,
    })
}

fn in_repository(folder: &Path) -> bool {
    folder
        .ancestors()
        .any(|dir| dir.join(GIT_DIR).symlink_metadata().is_ok())
}

/// git in `folder` with the repository's own settings kept from running
/// programs and the caller's `GIT_*` variables from turning it elsewhere.
fn asking(folder: &Path, env: impl IntoIterator<Item = (OsString, OsString)>) -> Command {
    let mut git = Command::new("git");
    git.args([
        "-c",
        "core.fsmonitor=false",
        "-c",
        "core.hooksPath=/dev/null",
    ])
    .arg("-C")
    .arg(folder)
    .env_clear()
    .envs(env.into_iter().filter(|(name, _)| !is_gits(name)))
    .env("LC_ALL", "C")
    .env("GIT_NO_LAZY_FETCH", "1")
    .env("GIT_OPTIONAL_LOCKS", "0")
    .stdin(Stdio::null());
    git
}

/// `GIT_DIR` and its kin would turn the question to another repository.
fn is_gits(name: &OsString) -> bool {
    name.as_encoded_bytes().starts_with(b"GIT_")
}
