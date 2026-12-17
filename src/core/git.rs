//! Asking git about a folder without letting the folder answer back: a
//! repository's own settings may name programs, and git would run them.

use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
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

/// How long git has to list the files below a folder.
const LIST_WAIT: Duration = Duration::from_secs(3);
/// Room for the most paths listed, and a long path each.
const LIST_BYTES: usize = 1024 * 1024;

/// The files called one of `names` in `folder` and the folders below it,
/// committed or not but never ignored, as git lists them: at most `most`,
/// as real paths. None outside every repository (git is not asked), nor
/// where git cannot answer in time.
pub fn listed(
    folder: &Path,
    names: &[&str],
    most: usize,
    env: impl IntoIterator<Item = (OsString, OsString)>,
) -> Vec<PathBuf> {
    if !in_repository(folder) {
        return Vec::new();
    }
    let mut git = asking(folder, env);
    git.args([
        "ls-files",
        "-z",
        "--cached",
        "--others",
        "--exclude-standard",
        "--",
    ]);
    git.args(names.iter().map(|name| format!(":(glob)**/{name}")));
    let Ok(said) = bounded::output(&mut git, LIST_WAIT, LIST_BYTES) else {
        return Vec::new();
    };
    if !said.status.success() {
        return Vec::new();
    }
    let paths = said
        .stdout
        .split(|&b| b == 0)
        .filter(|path| !path.is_empty());
    let paths = paths.map(|path| folder.join(OsStr::from_bytes(path)));
    let mut found: Vec<PathBuf> = Vec::new();
    for path in paths {
        if let Ok(real) = path.canonicalize()
            && !found.contains(&real)
        {
            found.push(real);
        }
        if found.len() == most {
            break;
        }
    }
    found
}

/// How long each of git's answers about the folder now may take.
const NOW_WAIT: Duration = Duration::from_secs(5);

/// The folder as it is now: `git status --short --branch`, then `git diff
/// --stat HEAD` where it says anything (staged and not). None outside every
/// repository, or when git cannot tell; a part that fails is left out.
/// Both run with every filter driver the repository names switched off,
/// so neither its clean, smudge nor process program runs; when the drivers
/// cannot be listed whole, git is not asked at all.
pub fn now(folder: &Path, env: impl IntoIterator<Item = (OsString, OsString)>) -> Option<String> {
    if !in_repository(folder) {
        return None;
    }
    let env: Vec<(OsString, OsString)> = env.into_iter().collect();
    let drivers = filter_drivers(folder, &env)?;
    let ask = |args: &[&str]| {
        let mut git = asking(folder, env.iter().cloned());
        without_filters(&mut git, &drivers);
        git.args(args);
        let said = bounded::output(&mut git, NOW_WAIT, ANSWER_BYTES).ok()?;
        let text = String::from_utf8_lossy(&said.stdout).trim_end().to_owned();
        (said.status.success() && !text.is_empty()).then_some(text)
    };
    let status = ask(&["status", "--short", "--branch", "--ignore-submodules=all"])?;
    let diff = ask(&[
        "diff",
        "--no-ext-diff",
        "--no-textconv",
        "--ignore-submodules=all",
        "--stat",
        "HEAD",
        "--",
    ]);
    Some(match diff {
        Some(diff) => format!("{status}\n\n{diff}"),
        None => status,
    })
}

/// What `git config --get-regexp` answers when nothing matches.
const NOTHING_MATCHES: i32 = 1;

/// The name of every `filter.<name>.*` driver the repository's settings
/// (all their scopes) define. Reading settings runs no program. None when
/// git cannot list them or the list may have been cut at the size cap.
fn filter_drivers(folder: &Path, env: &[(OsString, OsString)]) -> Option<Vec<String>> {
    let mut git = asking(folder, env.iter().cloned());
    git.args(["config", "-z", "--name-only", "--get-regexp", r"^filter\."]);
    let said = bounded::output(&mut git, NOW_WAIT, ANSWER_BYTES).ok()?;
    if said.stdout.len() >= ANSWER_BYTES {
        return None;
    }
    match said.status.code() {
        Some(0) => {}
        Some(NOTHING_MATCHES) if said.stdout.is_empty() => return Some(Vec::new()),
        _ => return None,
    }
    let mut names: Vec<String> = said
        .stdout
        .split(|&b| b == 0)
        .filter_map(|key| driver_of(&String::from_utf8_lossy(key)))
        .collect();
    names.sort();
    names.dedup();
    Some(names)
}

/// `filter.<name>.<variable>` to `<name>`; the name may hold dots itself.
fn driver_of(key: &str) -> Option<String> {
    let rest = key.strip_prefix("filter.")?;
    let (name, _variable) = rest.rsplit_once('.')?;
    Some(name.to_owned())
}

/// Every command of each driver set empty and none required. Passed as
/// `GIT_CONFIG_KEY_<n>`/`GIT_CONFIG_VALUE_<n>`, not `-c`, so a name with
/// an `=` in it cannot split into another setting.
fn without_filters(git: &mut Command, drivers: &[String]) {
    let settings: Vec<(String, &str)> = drivers
        .iter()
        .flat_map(|name| {
            [
                (format!("filter.{name}.clean"), ""),
                (format!("filter.{name}.smudge"), ""),
                (format!("filter.{name}.process"), ""),
                (format!("filter.{name}.required"), "false"),
            ]
        })
        .collect();
    git.env("GIT_CONFIG_COUNT", settings.len().to_string());
    for (n, (key, value)) in settings.iter().enumerate() {
        git.env(format!("GIT_CONFIG_KEY_{n}"), key)
            .env(format!("GIT_CONFIG_VALUE_{n}"), value);
    }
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
        "--no-pager",
        "-c",
        "core.fsmonitor=false",
        "-c",
        "core.hooksPath=/dev/null",
        "-c",
        "core.pager=cat",
        "-c",
        "diff.external=",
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn the_files_named_below_are_listed_unless_ignored_and_up_to_most() {
        let (dir, env) = repository();
        let root = dir.path().canonicalize().unwrap();
        for sub in ["a/b", "c", "ignored", "x"] {
            fs::create_dir_all(root.join(sub)).unwrap();
        }
        for file in [
            "CLAUDE.md",
            "a/b/AGENTS.md",
            "c/CLAUDE.md",
            "ignored/CLAUDE.md",
            "x/README.md",
            "x/NOTCLAUDE.md",
        ] {
            fs::write(root.join(file), "x").unwrap();
        }
        fs::write(root.join(".gitignore"), "ignored/\n").unwrap();
        let names = ["CLAUDE.md", "AGENTS.md"];
        let mut found = listed(&root, &names, 300, env.clone());
        found.sort();
        let want: Vec<PathBuf> = ["CLAUDE.md", "a/b/AGENTS.md", "c/CLAUDE.md"]
            .iter()
            .map(|it| root.join(it))
            .collect();
        assert_eq!(found, want);
        assert_eq!(
            listed(&root, &names, 2, env.clone()).len(),
            2,
            "no more than asked"
        );
        let below = listed(&root.join("a"), &names, 300, env.clone());
        assert_eq!(below, [root.join("a/b/AGENTS.md")], "only below the folder");
        let outside = tempfile::tempdir().unwrap();
        fs::write(outside.path().join("CLAUDE.md"), "x").unwrap();
        assert!(
            listed(outside.path(), &names, 300, env).is_empty(),
            "no repository"
        );
    }

    fn repository() -> (tempfile::TempDir, Vec<(OsString, OsString)>) {
        let dir = tempfile::tempdir().unwrap();
        let env: Vec<(OsString, OsString)> = vec![
            ("PATH".into(), "/usr/bin:/bin".into()),
            ("HOME".into(), dir.path().into()),
        ];
        let init = asking(dir.path(), env.clone())
            .args(["init", "-q"])
            .output()
            .unwrap();
        assert!(init.status.success());
        (dir, env)
    }

    fn config(dir: &Path, text: &str) {
        let path = dir.join(".git/config");
        let mut all = fs::read_to_string(&path).unwrap();
        all.push_str(text);
        fs::write(path, all).unwrap();
    }

    #[test]
    fn a_driver_is_named_by_what_lies_between_filter_and_the_last_dot() {
        assert_eq!(driver_of("filter.lfs.clean").as_deref(), Some("lfs"));
        assert_eq!(driver_of("filter.a.b=c.process").as_deref(), Some("a.b=c"));
        assert_eq!(driver_of("filter.clean"), None);
        assert_eq!(driver_of("diff.x.textconv"), None);
    }

    #[test]
    fn every_driver_is_listed_once_and_none_is_an_empty_list() {
        let (dir, env) = repository();
        assert_eq!(filter_drivers(dir.path(), &env), Some(Vec::new()));
        config(
            dir.path(),
            "[filter \"b.x\"]\n\tclean = c\n\tsmudge = s\n[filter \"a\"]\n\tprocess = p\n",
        );
        assert_eq!(
            filter_drivers(dir.path(), &env),
            Some(vec!["a".to_owned(), "b.x".to_owned()])
        );
    }

    #[test]
    fn settings_git_cannot_read_or_a_list_at_the_cap_ask_nothing() {
        let (dir, env) = repository();
        config(dir.path(), "[filter \"a\"\n");
        assert_eq!(filter_drivers(dir.path(), &env), None, "unreadable");
        assert_eq!(now(dir.path(), env.clone()), None);

        let (dir, env) = repository();
        let many: String = (0..ANSWER_BYTES / 16)
            .map(|n| format!("[filter \"driver{n:08}\"]\n\tclean = c\n"))
            .collect();
        config(dir.path(), &many);
        assert_eq!(filter_drivers(dir.path(), &env), None, "cut at the cap");
    }
}
