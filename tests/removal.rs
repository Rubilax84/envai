//! How a program is taken away: by whatever put it there, read from where its
//! file really lies.

mod support;

use std::ffi::OsString;
use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::PathBuf;

use envai::core::removal::{Removal, by_homebrew};
use support::*;

/// A program at `path` under the home folder, runnable.
fn program(world: &World, path: &str) -> PathBuf {
    let file = world.write(path, "#!/bin/sh\n");
    fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
    file
}

/// A link at `link` to `target`, both under the home folder.
fn linked(world: &World, link: &str, target: &str) -> PathBuf {
    let target = program(world, target);
    let link = world.home.join(link);
    fs::create_dir_all(link.parent().unwrap()).unwrap();
    symlink(&target, &link).unwrap();
    link
}

/// A tool in `tools/` that writes what it was given, and the variable
/// Homebrew reads, to `said`; it ends with `status`.
fn tool(world: &World, name: &str, status: i32) -> Option<OsString> {
    let said = world.home.join("said");
    let file = world.write(
        &format!("tools/{name}"),
        &format!(
            "#!/bin/sh\necho \"{name} $* [${{HOMEBREW_NO_AUTOREMOVE:-}}]\" > '{}'\nexit {status}\n",
            said.display()
        ),
    );
    fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
    Some(world.home.join("tools").into_os_string())
}

fn said(world: &World) -> String {
    fs::read_to_string(world.home.join("said")).unwrap_or_default()
}

#[test]
fn each_program_is_taken_away_by_what_put_it_there() {
    let world = World::new();
    let home = &world.home;
    let brewed = linked(
        &world,
        "brew/bin/codeglance",
        "brew/Cellar/codeglance/0.3.3/bin/codeglance",
    );
    assert_eq!(
        Removal::of(&brewed, home),
        Removal::Homebrew {
            formula: "codeglance".into()
        }
    );
    assert!(by_homebrew(&brewed), "a link into the cellar");
    let cask = linked(
        &world,
        "brew/bin/codex",
        "brew/Caskroom/codex/0.174.0/bin/codex",
    );
    assert_eq!(
        Removal::of(&cask, home),
        Removal::HomebrewCask {
            cask: "codex".into()
        }
    );
    assert!(!by_homebrew(&cask), "a cask is not a formula to upgrade");
    let npm = linked(
        &world,
        "node/bin/codex",
        "node/lib/node_modules/@openai/codex/bin/codex.js",
    );
    assert_eq!(
        Removal::of(&npm, home),
        Removal::Npm {
            package: "@openai/codex".into()
        },
        "a scoped package whole"
    );
    let plain = linked(&world, "node/bin/tool", "node/lib/node_modules/tool/cli.js");
    assert_eq!(
        Removal::of(&plain, home),
        Removal::Npm {
            package: "tool".into()
        }
    );
    let cargo = program(&world, ".cargo/bin/codeglance");
    assert_eq!(
        Removal::of(&cargo, home),
        Removal::Cargo {
            name: "codeglance".into()
        }
    );
    assert!(!by_homebrew(&cargo));
    let alone = program(&world, ".local/bin/agy");
    assert_eq!(Removal::of(&alone, home), Removal::Trash(alone.clone()));
}

#[test]
fn a_file_right_under_the_marker_belongs_to_nothing_there() {
    let world = World::new();
    let home = &world.home;
    let loose = program(&world, "brew/Cellar/codeglance");
    assert_eq!(Removal::of(&loose, home), Removal::Trash(loose.clone()));
    let scope = program(&world, "lib/node_modules/@scope/cli");
    assert_eq!(
        Removal::of(&scope, home),
        Removal::Trash(scope.clone()),
        "a scope with the file in it is not a package"
    );
    let missing = home.join(".cargo/bin/gone");
    assert_eq!(
        Removal::of(&missing, home),
        Removal::Cargo {
            name: "gone".into()
        },
        "a name that is not there is read as it is"
    );
}

#[test]
fn the_line_is_the_command_a_person_would_type() {
    let lines = [
        Removal::Homebrew {
            formula: "codeglance".into(),
        },
        Removal::HomebrewCask {
            cask: "codex".into(),
        },
        Removal::Npm {
            package: "@openai/codex".into(),
        },
        Removal::Cargo {
            name: "codeglance".into(),
        },
        Removal::Trash("/x/agy".into()),
    ]
    .map(|removal| removal.line());
    assert_eq!(
        lines,
        [
            "brew uninstall codeglance",
            "brew uninstall --cask codex",
            "npm uninstall -g @openai/codex",
            "cargo uninstall codeglance",
            "move /x/agy to the Trash",
        ]
    );
}

#[test]
fn each_tool_is_run_with_its_own_words() {
    let world = World::new();
    let home = &world.home;
    let path = tool(&world, "brew", 0);
    Removal::Homebrew {
        formula: "codeglance".into(),
    }
    .run(path, home, world.trash())
    .unwrap();
    assert_eq!(
        said(&world),
        "brew uninstall codeglance [1]\n",
        "without taking libraries other formulae use"
    );
    Removal::HomebrewCask {
        cask: "codex".into(),
    }
    .run(tool(&world, "brew", 0), home, world.trash())
    .unwrap();
    assert_eq!(said(&world), "brew uninstall --cask codex [1]\n");
    let path = tool(&world, "npm", 0);
    Removal::Npm {
        package: "@openai/codex".into(),
    }
    .run(path, home, world.trash())
    .unwrap();
    assert_eq!(said(&world), "npm uninstall -g @openai/codex []\n");
    let path = tool(&world, "cargo", 0);
    Removal::Cargo {
        name: "codeglance".into(),
    }
    .run(path, home, world.trash())
    .unwrap();
    assert_eq!(said(&world), "cargo uninstall codeglance []\n");
}

#[test]
fn cargo_is_found_where_it_puts_itself() {
    let world = World::new();
    let file = world.write(
        ".cargo/bin/cargo",
        &format!(
            "#!/bin/sh\necho \"cargo $*\" > '{}'\n",
            world.home.join("said").display()
        ),
    );
    fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
    Removal::Cargo {
        name: "codeglance".into(),
    }
    .run(None, &world.home, world.trash())
    .unwrap();
    assert_eq!(said(&world), "cargo uninstall codeglance\n");
}

#[test]
fn a_tool_that_fails_or_is_missing_says_what_could_not_run() {
    let world = World::new();
    let home = &world.home;
    let path = tool(&world, "npm", 1);
    let failed = Removal::Npm {
        package: "tool".into(),
    }
    .run(path.clone(), home, world.trash())
    .unwrap_err();
    assert_eq!(failed.to_string(), "npm uninstall -g tool did not finish");
    let missing = Removal::Homebrew {
        formula: "codeglance".into(),
    }
    .run(path, home, world.trash())
    .unwrap_err();
    assert_eq!(
        missing.to_string(),
        "brew is not here, so it cannot run: brew uninstall codeglance"
    );
}

#[test]
fn a_name_that_reads_as_an_option_is_refused_before_anything_runs() {
    let world = World::new();
    let path = tool(&world, "npm", 0);
    let refused = Removal::Npm {
        package: "-g".into(),
    }
    .run(path, &world.home, world.trash())
    .unwrap_err();
    assert_eq!(refused.to_string(), "-g does not read as a program's name");
    assert_eq!(said(&world), "", "npm never ran");
}

#[test]
fn a_lone_program_goes_to_the_trash_under_a_free_name() {
    let world = World::new();
    let home = &world.home;
    let first = program(&world, ".local/bin/agy");
    Removal::Trash(first.clone())
        .run(None, home, world.trash())
        .unwrap();
    assert!(!first.exists());
    assert!(world.trashed("agy").exists());
    let second = program(&world, ".local/bin/agy");
    Removal::Trash(second.clone())
        .run(None, home, world.trash())
        .unwrap();
    assert!(world.trashed("agy 2").exists(), "the first one kept");
}

#[test]
fn a_program_that_cannot_be_moved_is_said() {
    let world = World::new();
    let gone = world.home.join(".local/bin/agy");
    let failed = Removal::Trash(gone.clone())
        .run(None, &world.home, world.trash())
        .unwrap_err();
    assert_eq!(
        failed.to_string(),
        format!("cannot move {} to the Trash", gone.display())
    );
}
