mod support;

use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};

use envai::core::installed::Installed;
use envai::core::upgrade::version_of;
use support::*;

/// A program that answers as envai of `version` does, and counts each time
/// it was asked.
fn envai(world: &World, name: &str, says: &str) -> PathBuf {
    let count = world.home.join("asked");
    let script = format!(
        "#!/bin/sh\necho x >> '{}'\necho '{says}'\n",
        count.display()
    );
    let file = world.write(name, &script);
    fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
    file
}

/// Put in the place of `program` as an upgrade does, by a rename.
fn replace(world: &World, program: &Path, says: &str) {
    let next = envai(world, "next", says);
    fs::rename(next, program).unwrap();
}

fn asked(world: &World) -> usize {
    fs::read_to_string(world.home.join("asked")).map_or(0, |count| count.lines().count())
}

#[test]
fn the_one_that_runs_is_not_news() {
    let world = World::new();
    let program = envai(&world, "bin/envai", "envai 0.5.2");
    let mut installed = Installed::at(program, version("0.5.2"));
    assert_eq!(installed.look(), None);
    assert_eq!(asked(&world), 0, "an unchanged file is not asked");
}

#[test]
fn a_file_put_in_its_place_is_told_by_its_version_and_asked_once() {
    let world = World::new();
    let program = envai(&world, "bin/envai", "envai 0.5.2");
    let mut installed = Installed::at(program.clone(), version("0.5.2"));
    replace(&world, &program, "envai 0.6.0");
    assert_eq!(installed.look(), Some(&version("0.6.0")));
    assert_eq!(installed.look(), Some(&version("0.6.0")));
    assert_eq!(asked(&world), 1);
}

#[test]
fn the_same_version_put_again_is_not_news() {
    let world = World::new();
    let program = envai(&world, "bin/envai", "envai 0.5.2");
    let mut installed = Installed::at(program.clone(), version("0.5.2"));
    replace(&world, &program, "envai 0.5.2");
    assert_eq!(installed.look(), None);
    assert_eq!(asked(&world), 1);
}

#[test]
fn a_link_turned_to_another_file_is_news() {
    let world = World::new();
    let old = envai(&world, "Cellar/envai/0.5.2/bin/envai", "envai 0.5.2");
    let link = world.home.join("bin/envai");
    fs::create_dir_all(link.parent().unwrap()).unwrap();
    symlink(&old, &link).unwrap();
    let mut installed = Installed::at(link.clone(), version("0.5.2"));
    let new = envai(&world, "Cellar/envai/0.6.0/bin/envai", "envai 0.6.0");
    fs::remove_file(&link).unwrap();
    symlink(&new, &link).unwrap();
    assert_eq!(installed.look(), Some(&version("0.6.0")));
}

#[test]
fn while_the_file_is_away_nothing_is_said_and_the_same_one_back_is_not_asked() {
    let world = World::new();
    let program = envai(&world, "bin/envai", "envai 0.5.2");
    let mut installed = Installed::at(program.clone(), version("0.5.2"));
    replace(&world, &program, "envai 0.6.0");
    assert_eq!(installed.look(), Some(&version("0.6.0")));
    let aside = world.home.join("aside");
    fs::rename(&program, &aside).unwrap();
    assert_eq!(installed.look(), None);
    fs::rename(&aside, &program).unwrap();
    assert_eq!(installed.look(), Some(&version("0.6.0")));
    assert_eq!(asked(&world), 1);
}

#[test]
fn what_does_not_answer_as_envai_is_not_news_and_not_asked_again() {
    let world = World::new();
    let program = envai(&world, "bin/envai", "envai 0.5.2");
    let mut installed = Installed::at(program.clone(), version("0.5.2"));
    replace(&world, &program, "something else");
    assert_eq!(installed.look(), None);
    assert_eq!(installed.look(), None);
    assert_eq!(asked(&world), 1);
}

#[test]
fn a_version_is_read_only_from_what_envai_says() {
    let world = World::new();
    let said = |says: &str| version_of(&envai(&world, "probe", says)).unwrap();
    assert_eq!(said("envai 1.2.3"), Some(version("1.2.3")));
    assert_eq!(said("claude 1.2.3"), None);
    assert_eq!(said("envai soon"), None);
    assert!(version_of(&world.home.join("none")).is_err());
}
