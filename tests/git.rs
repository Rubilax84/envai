//! Asking git whether a folder commits envai's files: only inside a
//! repository, and a git that cannot answer is never taken for a "no".

use std::ffi::OsString;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use envai::core::git::tracks;

/// A `git` that leaves a mark when it runs, says `said` and ends with `code`.
fn fake_git(bin: &Path, said: &str, code: i32) {
    fs::create_dir_all(bin).unwrap();
    let mark = bin.join("ran");
    let script = format!(
        "#!/bin/sh\n/usr/bin/touch '{}'\necho '{said}' >&2\nexit {code}\n",
        mark.display()
    );
    let file = bin.join("git");
    fs::write(&file, script).unwrap();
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
