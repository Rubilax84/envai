//! Asking git whether a folder commits envai's files: only inside a
//! repository, and a git that cannot answer is never taken for a "no".

mod support;

use std::ffi::OsString;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use envai::core::git::{clone_apart, commit_of, files, now, tracks};
use support::{git, write_script};

/// A `git` that leaves a mark when it runs, says `said` and ends with `code`.
fn fake_git(bin: &Path, said: &str, code: i32) {
    fs::create_dir_all(bin).unwrap();
    let mark = bin.join("ran");
    let script = format!(
        "#!/bin/sh\n/usr/bin/touch '{}'\necho '{said}' >&2\nexit {code}\n",
        mark.display()
    );
    let file = bin.join("git");
    write_script(&file, &script);
    fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
}

fn path_to(bin: &Path) -> Vec<(OsString, OsString)> {
    vec![("PATH".into(), bin.as_os_str().into())]
}

#[test]
fn outside_every_repository_git_is_not_asked() {
    let dir = tempfile::tempdir().unwrap();
    let bin = dir.path().join("bin");
    fake_git(&bin, "", 0);
    let folder = dir.path().join("work/app");
    fs::create_dir_all(&folder).unwrap();
    assert!(!tracks(&folder, ".envai", path_to(&bin)).unwrap());
    assert!(!bin.join("ran").exists(), "no installer dialog to bring up");
}

#[test]
fn inside_one_a_git_that_cannot_answer_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let bin = dir.path().join("bin");
    let folder = dir.path().join("work/app");
    fs::create_dir_all(&folder).unwrap();
    // A worktree's `.git` is a file, and a parent's counts.
    fs::write(dir.path().join("work/.git"), "gitdir: /elsewhere\n").unwrap();
    fake_git(&bin, "xcrun: error: invalid active developer path", 1);
    let error = tracks(&folder, ".envai", path_to(&bin)).unwrap_err();
    assert!(bin.join("ran").exists(), "{error:#}");
    assert!(
        error.to_string().contains("invalid active developer path"),
        "{error}"
    );
    fake_git(&bin, "fatal: not a git repository (or any parent)", 128);
    assert!(
        !tracks(&folder, ".envai", path_to(&bin)).unwrap(),
        "a stray .git"
    );
    let empty = dir.path().join("empty");
    fs::create_dir_all(&empty).unwrap();
    let error = tracks(&folder, ".envai", path_to(&empty)).unwrap_err();
    assert!(error.to_string().contains("cannot be started"), "{error}");
}

const FULL: &str = "1a2b3c4d5e6f708192a3b4c5d6e7f80910111213";

/// A repository folder under `dir` and a `git` in `bin` that runs `body`.
fn scripted_git(dir: &Path, body: &str) -> (std::path::PathBuf, Vec<(OsString, OsString)>) {
    let bin = dir.join("bin");
    fs::create_dir_all(&bin).unwrap();
    let file = bin.join("git");
    write_script(&file, &format!("#!/bin/sh\n{body}\n"));
    fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
    let folder = dir.join("work/app");
    fs::create_dir_all(folder.join(".git")).unwrap();
    (folder, path_to(&bin))
}

#[test]
fn a_commit_is_asked_for_by_argv_with_the_revision_after_the_end_of_options() {
    let dir = tempfile::tempdir().unwrap();
    let args = dir.path().join("args");
    let (folder, env) = scripted_git(
        dir.path(),
        &format!("printf '%s\\n' \"$@\" > '{}'\necho {FULL}", args.display()),
    );
    assert_eq!(commit_of(&folder, "1a2b3c4", env).as_deref(), Some(FULL));
    let said = fs::read_to_string(args).unwrap();
    assert!(
        said.contains("rev-parse\n--verify\n--quiet\n--end-of-options\n1a2b3c4^{commit}\n"),
        "{said}"
    );
}

#[test]
fn a_commit_git_does_not_name_is_none() {
    let dir = tempfile::tempdir().unwrap();
    for body in [
        "exit 1",
        "echo not-a-hash",
        &format!("echo {}", &FULL[..39]),
        &format!("echo {}", "z".repeat(40)),
        &format!("echo {FULL}; exit 1"),
    ] {
        let (folder, env) = scripted_git(dir.path(), body);
        assert_eq!(commit_of(&folder, "1a2b3c4", env), None, "{body}");
    }
    let outside = dir.path().join("plain");
    fs::create_dir_all(&outside).unwrap();
    let (_, env) = scripted_git(dir.path(), &format!("echo {FULL}"));
    assert_eq!(commit_of(&outside, "1a2b3c4", env), None, "no repository");
    assert_eq!(
        commit_of(&dir.path().join("work/app"), "1a2b3c4", path_to(&outside)),
        None,
        "no git to start"
    );
}

#[test]
fn a_git_that_does_not_answer_in_time_is_none() {
    let dir = tempfile::tempdir().unwrap();
    let (folder, env) = scripted_git(dir.path(), "exec /bin/sleep 60");
    let started = std::time::Instant::now();
    assert_eq!(commit_of(&folder, "1a2b3c4", env), None);
    assert!(started.elapsed() < std::time::Duration::from_secs(30));
}

/// A `git` that answers `status` and `diff` as `status` and `diff` say,
/// and lists no filter driver.
fn answering(
    dir: &Path,
    status: &str,
    diff: &str,
) -> (std::path::PathBuf, Vec<(OsString, OsString)>) {
    let body = format!(
        "for a; do case $a in config) exit 1;; status) {status}; exit;; diff) {diff}; exit;; esac; done\nexit 9"
    );
    scripted_git(dir, &body)
}

#[test]
fn the_folder_now_is_its_status_then_its_diff_where_git_says_them() {
    let dir = tempfile::tempdir().unwrap();
    let (folder, env) = answering(
        dir.path(),
        "echo '## main'; echo ' M a.rs'",
        "echo ' a.rs | 2 +-'",
    );
    assert_eq!(
        now(&folder, env).as_deref(),
        Some("## main\n M a.rs\n\n a.rs | 2 +-")
    );
    let (folder, env) = answering(dir.path(), "echo '## main'", "true");
    assert_eq!(
        now(&folder, env).as_deref(),
        Some("## main"),
        "a clean tree"
    );
    let (folder, env) = answering(
        dir.path(),
        "echo '## main'",
        "echo 'fatal: bad revision HEAD' >&2; exit 128",
    );
    assert_eq!(
        now(&folder, env).as_deref(),
        Some("## main"),
        "no commit yet"
    );
    let (folder, env) = answering(dir.path(), "exit 128", "echo x");
    assert_eq!(now(&folder, env), None, "git cannot tell");
    let (folder, env) = answering(dir.path(), "true", "echo x");
    assert_eq!(now(&folder, env), None, "git says nothing");
}

#[test]
fn the_folder_now_outside_a_repository_or_without_git_is_none() {
    let dir = tempfile::tempdir().unwrap();
    let bin = dir.path().join("bin");
    fake_git(&bin, "", 0);
    let outside = dir.path().join("plain");
    fs::create_dir_all(&outside).unwrap();
    assert_eq!(now(&outside, path_to(&bin)), None);
    assert!(!bin.join("ran").exists(), "git is not asked");
    let (folder, _) = scripted_git(dir.path(), "echo x");
    assert_eq!(now(&folder, path_to(&dir.path().join("none"))), None);
}

/// A repository that says an object is to be had elsewhere, by a program of
/// its own that leaves a mark, and a git that knows no other bar to that.
struct Lazy {
    dir: tempfile::TempDir,
    folder: std::path::PathBuf,
    missing: String,
}

impl Lazy {
    fn new(url: &str) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("work/app");
        fs::create_dir_all(&folder).unwrap();
        let run = |args: &[&str]| git(&folder, args);
        run(&["init", "-q"]);
        fs::write(folder.join("a"), "one\n").unwrap();
        run(&["add", "a"]);
        let who = ["-c", "user.name=a", "-c", "user.email=a@example.com"];
        run(&[&who[..], &["commit", "-qm", "first"]].concat());
        let blob = std::process::Command::new("git")
            .arg("-C")
            .arg(&folder)
            .args(["rev-parse", "HEAD:a"])
            .output()
            .unwrap();
        let missing = String::from_utf8(blob.stdout).unwrap().trim().to_owned();
        let (start, rest) = missing.split_at(2);
        fs::remove_file(folder.join(".git/objects").join(start).join(rest)).unwrap();
        let program = dir.path().join("fetches");
        let mark = dir.path().join("fetched");
        write_script(
            &program,
            &format!("#!/bin/sh\n/usr/bin/touch '{}'\nexit 1\n", mark.display()),
        );
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
        let program = program.to_str().unwrap();
        for (name, value) in [
            ("core.repositoryFormatVersion", "1"),
            ("extensions.partialClone", "origin"),
            ("remote.origin.promisor", "true"),
            ("remote.origin.url", &url.replace("PROGRAM", program)),
            ("remote.origin.uploadpack", program),
            ("protocol.ext.allow", "always"),
        ] {
            run(&["config", name, value]);
        }
        let bin = dir.path().join("bin");
        fs::create_dir_all(&bin).unwrap();
        let old = "#!/bin/sh\nunset GIT_NO_LAZY_FETCH\nPATH=/usr/bin:/bin:/usr/local/bin\nexec git \"$@\"\n";
        write_script(&bin.join("git"), old);
        fs::set_permissions(bin.join("git"), fs::Permissions::from_mode(0o755)).unwrap();
        Self {
            folder,
            missing,
            dir,
        }
    }

    fn env(&self) -> Vec<(OsString, OsString)> {
        path_to(&self.dir.path().join("bin"))
    }

    fn was_fetched(&self) -> bool {
        self.dir.path().join("fetched").exists()
    }
}

#[test]
fn an_object_that_is_not_here_is_never_fetched_from_elsewhere() {
    for url in ["ext::PROGRAM", "file:///nowhere", "/nowhere"] {
        let lazy = Lazy::new(url);
        assert_eq!(commit_of(&lazy.folder, &lazy.missing, lazy.env()), None);
        assert!(!lazy.was_fetched(), "{url}: for a commit");
        fs::write(lazy.folder.join("a"), "two\n").unwrap();
        assert!(now(&lazy.folder, lazy.env()).is_some(), "still answered");
        assert!(!lazy.was_fetched(), "{url}: for the folder now");
        assert_eq!(files(&lazy.folder, lazy.env()).unwrap(), [Path::new("a")]);
        let to = lazy.dir.path().join("copy");
        let held = || Ok(std::process::Stdio::null());
        clone_apart(&lazy.folder, &to, lazy.env(), held).unwrap_err();
        assert!(!lazy.was_fetched(), "{url}: for a clone");
    }
}

#[test]
fn a_clone_may_go_to_the_project_alone_and_nothing_else_anywhere() {
    let dir = tempfile::tempdir().unwrap();
    let told = dir.path().join("told");
    let body = format!("echo \"$GIT_ALLOW_PROTOCOL $*\" >> '{}'", told.display());
    let (folder, mut env) = scripted_git(dir.path(), &body);
    env.push(("GIT_ALLOW_PROTOCOL".into(), "ext".into()));
    let held = || Ok(std::process::Stdio::null());
    clone_apart(&folder, &dir.path().join("copy"), env.clone(), held).unwrap();
    files(&folder, env).unwrap();
    let told = fs::read_to_string(told).unwrap();
    let (clone, rest) = told.split_once('\n').unwrap();
    assert!(
        clone.starts_with("file ") && clone.contains(" clone "),
        "{clone}"
    );
    let fed = "--upload-pack=GIT_ALLOW_PROTOCOL=none git-upload-pack ";
    assert!(clone.contains(fed), "{clone}");
    assert_eq!(rest.lines().count(), 3, "{rest}");
    assert!(rest.lines().all(|line| line.starts_with("none ")), "{rest}");
}
