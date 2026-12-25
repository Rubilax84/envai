//! Asking git about a folder without letting the folder answer back: a
//! repository's own settings may name programs, and git would run them.

use std::ffi::{OsStr, OsString};
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use anyhow::{Context, Result, bail};

use super::bounded;
use super::plain_file;
use super::programs;
use super::project_path::is_inside;
use super::text::printable;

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

/// The files git listed, and why not all where it stopped short.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Listed {
    pub paths: Vec<PathBuf>,
    pub short: Option<Short>,
}

/// Why git's listing is not all there is.
#[derive(Debug, PartialEq, Eq)]
pub enum Short {
    /// More files than are taken.
    Most(usize),
    /// git did not answer in time.
    Late(Duration),
    /// git could not be asked, or failed.
    Failed(String),
    /// A path that is not inside the folder is in it, and was left out.
    Outside(PathBuf),
}

impl std::fmt::Display for Short {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Self::Most(most) => write!(f, "more than {most} files"),
            Self::Late(wait) => write!(f, "git did not list them within {} s", wait.as_secs()),
            Self::Failed(why) => write!(f, "git could not list them: {why}"),
            Self::Outside(path) => write!(
                f,
                "git's list names {}, which is not inside it and was not read",
                printable(&path.to_string_lossy())
            ),
        }
    }
}

/// The files called one of `names`, in whatever case, in `folder` and the
/// folders below it, committed or not but never ignored, as git lists them:
/// at most `most`, as real paths, and why not all where git stopped short.
/// None outside every repository (git is not asked), and nothing short there.
pub fn listed(
    folder: &Path,
    names: &[&str],
    most: usize,
    env: impl IntoIterator<Item = (OsString, OsString)>,
) -> Listed {
    let real = |path: PathBuf| path.canonicalize().ok();
    listing(folder, names, most, env, LIST_WAIT, real)
}

/// The same by the names they go by in the folder: a link by its own.
pub fn listed_by_name(
    folder: &Path,
    names: &[&str],
    most: usize,
    env: impl IntoIterator<Item = (OsString, OsString)>,
) -> Listed {
    listing(folder, names, most, env, LIST_WAIT, Some)
}

fn listing(
    folder: &Path,
    names: &[&str],
    most: usize,
    env: impl IntoIterator<Item = (OsString, OsString)>,
    wait: Duration,
    taken_as: impl Fn(PathBuf) -> Option<PathBuf>,
) -> Listed {
    if !in_repository(folder) {
        return Listed::default();
    }
    let short = |short: Short| Listed {
        paths: Vec::new(),
        short: Some(short),
    };
    let mut git = asking(folder, env);
    git.args([
        "ls-files",
        "-z",
        "--cached",
        "--others",
        "--exclude-standard",
        "--",
    ]);
    git.args(names.iter().map(|name| format!(":(glob,icase)**/{name}")));
    let said = match bounded::output(&mut git, wait, LIST_BYTES) {
        Ok(said) => said,
        Err(error) if error.kind() == std::io::ErrorKind::TimedOut => {
            return short(Short::Late(wait));
        }
        Err(error) => return short(Short::Failed(error.to_string())),
    };
    if !said.status.success() {
        let why = String::from_utf8_lossy(&said.stderr);
        let why = why.lines().next().unwrap_or("").trim();
        return short(Short::Failed(
            format!("{} {why}", said.status).trim().to_owned(),
        ));
    }
    // What did not fit was dropped, and the last path may be cut.
    let cut = said.stdout.len() >= LIST_BYTES;
    let mut paths = said
        .stdout
        .split(|&b| b == 0)
        .filter(|path| !path.is_empty())
        .map(|path| Path::new(OsStr::from_bytes(path)));
    let mut listed = Listed::default();
    let mut outside = None;
    for path in paths.by_ref() {
        // Left out rather than refused: whoever put it there would else
        // keep all the others from being read.
        if !is_inside(path) {
            outside.get_or_insert(path);
            continue;
        }
        if listed.paths.len() == most {
            listed.short = Some(Short::Most(most));
            break;
        }
        if let Some(path) = taken_as(folder.join(path))
            && !listed.paths.contains(&path)
        {
            listed.paths.push(path);
        }
    }
    if cut && listed.short.is_none() {
        listed.short = Some(Short::Most(listed.paths.len()));
    }
    if let Some(path) = outside {
        listed.short = Some(Short::Outside(path.into()));
    }
    listed
}

/// How long git has to list a whole project, or to clone it.
const WHOLE_WAIT: Duration = Duration::from_secs(600);
/// Room for the paths of a very large project.
const WHOLE_BYTES: usize = 256 * 1024 * 1024;

/// Every file of the repository at `root`, committed or not but never
/// ignored, by its path there. One that was deleted but is still committed
/// is among them; a repository inside is named as its folder. git prints a
/// path as its index holds it, whoever wrote that: one that is not inside
/// the project is an error, before anything is done with any of them.
pub fn files(
    root: &Path,
    env: impl IntoIterator<Item = (OsString, OsString)>,
) -> Result<Vec<PathBuf>> {
    let mut git = asking(root, env);
    git.args([
        "ls-files",
        "-z",
        "--cached",
        "--others",
        "--exclude-standard",
    ]);
    let said = whole(&mut git, Stdio::null(), "list the files of the project")?;
    let mut paths: Vec<PathBuf> = said
        .split(|&b| b == 0)
        .filter(|path| !path.is_empty())
        .map(|path| PathBuf::from(OsStr::from_bytes(path)))
        .collect();
    if let Some(path) = paths.iter().find(|path| !is_inside(path)) {
        bail!(
            "git's list of the project's files names {}, which is not inside the project: \
             its .git/index is broken, or was made to lead elsewhere",
            printable(&path.to_string_lossy())
        )
    }
    paths.sort();
    paths.dedup();
    Ok(paths)
}

/// Where git keeps a repository, by what git itself makes of the folder's
/// `.git`.
pub struct Kept {
    /// What is this checkout's alone: the branch it is on, its index.
    pub own: PathBuf,
    /// What it shares with the repository's other worktrees: the commits.
    pub common: PathBuf,
}

/// Where the repository at `root` is kept, by real paths.
pub fn kept_at(root: &Path, env: impl IntoIterator<Item = (OsString, OsString)>) -> Result<Kept> {
    let env: Vec<(OsString, OsString)> = env.into_iter().collect();
    let asked = |what: &str| -> Result<PathBuf> {
        let mut git = asking(root, env.iter().cloned());
        git.args(["rev-parse", what]);
        let said = whole(
            &mut git,
            Stdio::null(),
            "tell where the project's commits are",
        )?;
        // Only the end of the line is git's: a name may end in a blank.
        let path = said.strip_suffix(b"\n").unwrap_or(&said);
        Ok(root.join(OsStr::from_bytes(path)).canonicalize()?)
    };
    Ok(Kept {
        own: asked("--absolute-git-dir")?,
        common: asked("--git-common-dir")?,
    })
}

/// The folder the repository kept in `own` says its files are in, if it says
/// one (`core.worktree`), as a submodule's does.
pub fn checkout_of(
    own: &Path,
    env: impl IntoIterator<Item = (OsString, OsString)>,
) -> Option<PathBuf> {
    let env: Vec<(OsString, OsString)> = env.into_iter().collect();
    // git moves it to the second where a checkout has settings of its own.
    ["config", "config.worktree"].iter().find_map(|file| {
        // From where no repository's settings are read besides.
        let mut git = asking(Path::new("/"), env.iter().cloned());
        git.args(["config", "--file"]).arg(own.join(file));
        git.args(["--get", "core.worktree"]);
        let said = bounded::output(&mut git, NOW_WAIT, ANSWER_BYTES).ok()?;
        let path = said.stdout.strip_suffix(b"\n")?;
        let folder = own.join(OsStr::from_bytes(path)).canonicalize();
        said.status.success().then_some(folder.ok()?)
    })
}

/// The git that reads the project for the clone, which has no need of any
/// other repository itself. Run by a shell, as git runs it.
const FED_BY: &str = "--upload-pack=GIT_ALLOW_PROTOCOL=none git-upload-pack";

/// The repository at `root` cloned into the new folder `to`: the commits of
/// the branch it is on and no files. Nothing is shared with it: no object,
/// no hook, no setting, and no remote leads back. Each git that writes there
/// has what `held` gives as its stdin, which it does not read: a lock on what
/// is made is kept as long as one of them runs.
pub fn clone_apart(
    root: &Path,
    to: &Path,
    env: impl IntoIterator<Item = (OsString, OsString)>,
    held: impl Fn() -> io::Result<Stdio>,
) -> Result<()> {
    let env: Vec<(OsString, OsString)> = env.into_iter().collect();
    let mut clone = asking(root, env.iter().cloned());
    clone.args([
        "clone",
        "--quiet",
        // Through git's own transport: by the file it would link or copy
        // every object, those no commit holds any more included.
        "--no-local",
        "--no-checkout",
        "--single-branch",
        "--no-tags",
        "--template=",
        FED_BY,
        "--",
    ]);
    clone.arg(root).arg(to).env(PROTOCOLS, "file");
    whole(&mut clone, held()?, "clone the project")?;
    for args in [&["remote", "remove", "origin"][..], &["reset", "--quiet"]] {
        let mut git = asking(to, env.iter().cloned());
        git.args(args);
        whole(&mut git, held()?, "make the clone stand alone")?;
    }
    Ok(())
}

/// What the person has git ignore without the project's own files saying so:
/// their own list, and the one in the repository's `info/exclude`.
pub fn ignored_by_person(
    root: &Path,
    env: impl IntoIterator<Item = (OsString, OsString)>,
) -> String {
    let env: Vec<(OsString, OsString)> = env.into_iter().collect();
    let said = |args: &[&str]| -> Option<PathBuf> {
        let mut git = asking(root, env.iter().cloned());
        git.args(args);
        let said = bounded::output(&mut git, NOW_WAIT, ANSWER_BYTES).ok()?;
        let path = said.stdout.trim_ascii_end();
        (said.status.success() && !path.is_empty()).then(|| root.join(OsStr::from_bytes(path)))
    };
    let of = |name: &str| env.iter().find(|(var, _)| var == name).map(|(_, v)| v);
    let usual = of("XDG_CONFIG_HOME")
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from)
        .or_else(|| of("HOME").map(|home| Path::new(home).join(".config")))
        .map(|dir| dir.join("git/ignore"));
    let own = said(&["config", "--type=path", "core.excludesFile"]).or(usual);
    let of_repository = said(&["rev-parse", "--git-path", "info/exclude"]);
    let lists = own.into_iter().chain(of_repository);
    lists
        .filter_map(|list| plain_file::text(&list).ok())
        .map(|list| list + "\n")
        .collect()
}

/// All git printed, or an error that says what it could not do and why.
fn whole(git: &mut Command, input: Stdio, what: &str) -> Result<Vec<u8>> {
    let said = bounded::output_from(git, input, WHOLE_WAIT, WHOLE_BYTES)
        .with_context(|| format!("git could not {what}"))?;
    if !said.status.success() {
        let why = String::from_utf8_lossy(&said.stderr);
        bail!("git could not {what}: {}", why.trim())
    }
    if said.stdout.len() >= WHOLE_BYTES {
        bail!("git could not {what}: it is too large")
    }
    Ok(said.stdout)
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
    root_of(folder).is_some()
}

/// The folder of the repository `folder` lies in, told by its `.git`; git is
/// not asked.
pub fn root_of(folder: &Path) -> Option<&Path> {
    let is_root = |dir: &&Path| dir.join(GIT_DIR).symlink_metadata().is_ok();
    folder.ancestors().find(is_root)
}

/// Whether the commits of the repository at `root` are kept outside it, as
/// those of a linked worktree and of a submodule are.
pub fn is_kept_elsewhere(root: &Path) -> bool {
    let git = root.join(GIT_DIR).symlink_metadata();
    git.is_ok_and(|git| !git.is_dir())
}

/// The ways to another repository git may go. A repository's settings may
/// say where an object it lacks is to be had, and by which program: nothing
/// asked here needs one, and a git may not know of `GIT_NO_LAZY_FETCH`.
const PROTOCOLS: &str = "GIT_ALLOW_PROTOCOL";

/// git in `folder` with the repository's own settings kept from running
/// programs and the caller's `GIT_*` variables from turning it elsewhere.
fn asking(folder: &Path, env: impl IntoIterator<Item = (OsString, OsString)>) -> Command {
    let env: Vec<_> = env.into_iter().filter(|(name, _)| !is_gits(name)).collect();
    let path = env.iter().find(|(name, _)| name == "PATH");
    let mut git = Command::new(programs::to_start(
        "git",
        path.map(|(_, path)| path.clone()),
        &[],
    ));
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
    .envs(env)
    .env("LC_ALL", "C")
    .env("GIT_NO_LAZY_FETCH", "1")
    .env(PROTOCOLS, "none")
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
    fn a_file_is_found_in_any_case_and_a_link_is_listed_as_itself_or_as_what_it_is() {
        let (dir, env) = repository();
        let root = dir.path().canonicalize().unwrap();
        fs::write(root.join("makefile"), "x").unwrap();
        std::os::unix::fs::symlink("makefile", root.join("justfile")).unwrap();
        let names = ["Makefile", "justfile"];
        let real = listed(&root, &names, 300, env.clone());
        assert_eq!(real.paths, [root.join("makefile")]);
        let mut named = listed_by_name(&root, &names, 300, env).paths;
        named.sort();
        assert_eq!(named, [root.join("justfile"), root.join("makefile")]);
    }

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
        let all = listed(&root, &names, 300, env.clone());
        assert_eq!(all.short, None);
        let mut found = all.paths;
        found.sort();
        let want: Vec<PathBuf> = ["CLAUDE.md", "a/b/AGENTS.md", "c/CLAUDE.md"]
            .iter()
            .map(|it| root.join(it))
            .collect();
        assert_eq!(found, want);
        let two = listed(&root, &names, 2, env.clone());
        assert_eq!(two.paths.len(), 2, "no more than asked");
        assert_eq!(two.short, Some(Short::Most(2)), "and said so");
        assert_eq!(
            listed(&root, &names, 3, env.clone()).short,
            None,
            "all of them"
        );
        let below = listed(&root.join("a"), &names, 300, env.clone());
        assert_eq!(
            below.paths,
            [root.join("a/b/AGENTS.md")],
            "only below the folder"
        );
        let outside = tempfile::tempdir().unwrap();
        fs::write(outside.path().join("CLAUDE.md"), "x").unwrap();
        assert_eq!(
            listed(outside.path(), &names, 300, env),
            Listed::default(),
            "no repository, and nothing short"
        );
    }

    #[test]
    fn a_git_that_is_late_or_fails_is_said_to_have_stopped_short() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("bin");
        fs::create_dir_all(dir.path().join("repo/.git")).unwrap();
        fs::create_dir_all(&bin).unwrap();
        let git = bin.join("git");
        let env = vec![(OsString::from("PATH"), bin.clone().into_os_string())];
        let names = ["CLAUDE.md"];
        let repo = dir.path().join("repo");
        fs::write(&git, "#!/bin/sh\nexec /bin/sleep 5\n").unwrap();
        fs::set_permissions(&git, fs::Permissions::from_mode(0o755)).unwrap();
        let wait = Duration::from_millis(300);
        let late = listing(&repo, &names, 300, env.clone(), wait, Some);
        assert_eq!(late.short, Some(Short::Late(wait)));
        assert!(late.paths.is_empty());
        fs::write(&git, "#!/bin/sh\necho 'fatal: broken' >&2\nexit 128\n").unwrap();
        let failed = listing(&repo, &names, 300, env.clone(), wait, Some);
        assert!(
            matches!(&failed.short, Some(Short::Failed(why)) if why.contains("fatal: broken")),
            "{failed:?}"
        );
        fs::remove_file(&git).unwrap();
        let missing = listing(&repo, &names, 300, env, wait, Some);
        assert!(
            matches!(missing.short, Some(Short::Failed(_))),
            "{missing:?}"
        );
        assert_eq!(Short::Most(300).to_string(), "more than 300 files");
        assert_eq!(
            Short::Late(Duration::from_secs(3)).to_string(),
            "git did not list them within 3 s"
        );
    }

    #[test]
    fn a_path_that_is_not_inside_is_dropped_and_told_and_the_rest_is_listed() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("bin");
        let repo = dir.path().join("repo");
        fs::create_dir_all(repo.join(".git")).unwrap();
        fs::create_dir_all(&bin).unwrap();
        fs::write(repo.join("CLAUDE.md"), "x").unwrap();
        fs::write(dir.path().join("CLAUDE.md"), "the person's").unwrap();
        let git = bin.join("git");
        let env = vec![(OsString::from("PATH"), bin.clone().into_os_string())];
        let said = r"#!/bin/sh
printf '../CLAUDE.md\0.git/CLAUDE.md\0CLAUDE.md\0'
";
        fs::write(&git, said).unwrap();
        fs::set_permissions(&git, fs::Permissions::from_mode(0o755)).unwrap();
        let found = listed(&repo, &["CLAUDE.md"], 300, env.clone());
        let own = repo.canonicalize().unwrap().join("CLAUDE.md");
        assert_eq!(found.paths, [own]);
        let short = found.short.expect("told").to_string();
        assert!(short.contains("../CLAUDE.md"), "the first of them: {short}");
        let one = listed(&repo, &["CLAUDE.md"], 0, env.clone()).short;
        assert!(matches!(one, Some(Short::Outside(_))), "{one:?}");
        let error = files(&repo, env).unwrap_err().to_string();
        assert!(error.contains("../CLAUDE.md"), "{error}");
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
