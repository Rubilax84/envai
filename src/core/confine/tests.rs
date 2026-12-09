use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use super::around;

/// `shut` holding `a`, `own/inside` and `b`, by its real name.
fn shut() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let shut = dir.path().canonicalize().unwrap().join("shut");
    for folder in ["a", "own/inside", "own/beside", "b"] {
        fs::create_dir_all(shut.join(folder)).unwrap();
    }
    (dir, shut)
}

#[test]
fn a_shut_place_without_a_folder_claude_works_in_is_shut_whole() {
    let (_dir, shut) = shut();
    let elsewhere = Path::new("/w/app");
    assert_eq!(around(&shut, &[elsewhere]), std::slice::from_ref(&shut));
    let missing = shut.join("missing");
    assert_eq!(around(&missing, &[elsewhere]), [missing]);
}

#[test]
fn a_shut_place_holding_a_folder_claude_works_in_shuts_what_is_beside_it() {
    let (_dir, shut) = shut();
    let own = shut.join("own/inside");
    let beside = ["a", "b", "own/beside"].map(|folder| shut.join(folder));
    assert_eq!(around(&shut, &[&own]), beside);
    assert_eq!(around(&own, &[&own]), Vec::<PathBuf>::new());
}

#[test]
fn a_shut_place_is_judged_by_its_real_name() {
    let (dir, shut) = shut();
    let alias = dir.path().join("alias");
    symlink(&shut, &alias).unwrap();
    let own = shut.join("own/inside");
    let beside = ["a", "b", "own/beside"].map(|folder| shut.join(folder));
    assert_eq!(around(&alias, &[&own]), beside);
}
