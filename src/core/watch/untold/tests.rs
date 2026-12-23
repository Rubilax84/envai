use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};

use super::*;

const ONE: &str = "/h/.one";
const TWO: &str = "/h/.two";

fn gone<'a>(id: &'a str, unit: &'a str, profiles: &[&'a str]) -> Gone<'a> {
    Gone {
        id,
        unit: Path::new(unit),
        profiles: profiles.iter().map(|it| Path::new(*it)).collect(),
    }
}

fn taken(config: &Path, profile: &str) -> Vec<PathBuf> {
    take(config, Path::new(profile))
}

#[test]
fn each_profile_is_told_once_of_each_move() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path();
    assert!(taken(config, ONE).is_empty(), "nothing yet");
    add(config, &[]).unwrap();
    add(config, &[gone("id", "/h/a", &[])]).unwrap();
    let files = [UNTOLD, LOCK].map(|name| store::file(config, name).exists());
    assert_eq!(files, [false, false], "nothing to write down");
    add(
        config,
        &[gone("1", "/h/a", &[ONE, TWO]), gone("2", "/h/b", &[ONE])],
    )
    .unwrap();
    assert!(taken(config, "/h/.other").is_empty());
    assert_eq!(taken(config, ONE), [Path::new("/h/a"), Path::new("/h/b")]);
    assert!(taken(config, ONE).is_empty(), "told already");
    assert_eq!(taken(config, TWO), [Path::new("/h/a")], "each for itself");
    add(config, &[gone("3", "/h/a", &[ONE])]).unwrap();
    assert_eq!(taken(config, ONE), [Path::new("/h/a")], "another move");
}

#[test]
fn a_place_something_is_moved_from_again_is_told_of_once() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path();
    add(
        config,
        &[gone("1", "/h/a", &[ONE, TWO]), gone("2", "/h/b", &[ONE])],
    )
    .unwrap();
    add(config, &[gone("3", "/h/a", &[ONE])]).unwrap();
    assert_eq!(taken(config, ONE), [Path::new("/h/b"), Path::new("/h/a")]);
    assert_eq!(taken(config, TWO), [Path::new("/h/a")], "of the first move");
}

#[test]
fn what_leaves_the_quarantine_is_told_of_no_more() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path();
    left(config, "1").unwrap();
    assert!(
        !store::file(config, LOCK).exists(),
        "nothing to do, nothing done"
    );
    add(
        config,
        &[gone("1", "/h/a", &[ONE]), gone("2", "/h/b", &[ONE])],
    )
    .unwrap();
    left(config, "1").unwrap();
    assert_eq!(taken(config, ONE), [Path::new("/h/b")]);
}

#[test]
fn a_profile_is_known_by_another_name_of_its_folder() {
    let dir = tempfile::tempdir().unwrap();
    let real = dir.path().join("real");
    fs::create_dir(&real).unwrap();
    let link = dir.path().join("link");
    symlink(&real, &link).unwrap();
    let config = dir.path().join("config");
    add(&config, &[gone("1", "/h/a", &[real.to_str().unwrap()])]).unwrap();
    assert_eq!(take(&config, &link), [Path::new("/h/a")]);
}

#[test]
fn a_hundred_are_kept_the_oldest_going_first() {
    let dir = tempfile::tempdir().unwrap();
    let units: Vec<String> = (0..=MOST).map(|n| format!("/h/{n}")).collect();
    for unit in &units {
        add(dir.path(), &[gone(unit, unit, &[ONE])]).unwrap();
    }
    let told = taken(dir.path(), ONE);
    assert_eq!(told.len(), MOST);
    assert_eq!(told[0], Path::new("/h/1"));
}

#[test]
fn it_holds_paths_and_hashes_and_only_its_owner_reads_it() {
    let dir = tempfile::tempdir().unwrap();
    add(
        dir.path(),
        &[gone("20270101-000000-secret", "/h/a", &[ONE])],
    )
    .unwrap();
    let file = store::file(dir.path(), UNTOLD);
    let text = fs::read_to_string(&file).unwrap();
    assert!(
        !text.contains("20270101") && !text.contains("secret"),
        "{text}"
    );
    let mode = fs::metadata(&file).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);
}

#[test]
fn a_start_tells_all_the_same_where_it_cannot_keep_that_it_did() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path();
    add(config, &[gone("1", "/h/a", &[ONE])]).unwrap();
    let held = store::lock(config, LOCK, WAIT).unwrap().unwrap();
    let started = std::time::Instant::now();
    assert_eq!(taken(config, ONE), [Path::new("/h/a")]);
    assert!(started.elapsed() < Duration::from_secs(2), "not held up");
    drop(held);
    assert_eq!(taken(config, ONE), [Path::new("/h/a")], "said again");
    assert!(taken(config, ONE).is_empty());
    fs::write(store::file(config, UNTOLD), "{ spoilt").unwrap();
    assert!(taken(config, ONE).is_empty(), "a spoilt one tells nothing");
}

#[test]
fn a_move_that_cannot_be_written_down_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(store::file(dir.path(), UNTOLD).join("in-the-way")).unwrap();
    assert!(add(dir.path(), &[gone("1", "/h/a", &[ONE])]).is_err());
}
