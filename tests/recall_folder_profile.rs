//! Which Claude profile `envai recall` searches with no `CLAUDE_CONFIG_DIR`:
//! the one the folder uses (`envai use`), in the folder and below it, by
//! search, `--show` and `--everywhere`; the default in a folder that uses
//! none; and the one `CLAUDE_CONFIG_DIR` names wherever it is set. Never
//! another account's. Synthetic only.
#[allow(dead_code)]
mod codex_rollouts;
#[allow(dead_code)]
mod commit_fixture;
mod support;

use std::fs;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use commit_fixture::{said, stdout_of, write};
use envai::core::registry::RegistryStore;
use support::*;

const PERSONAL: &str = "9e250001-0000-4000-8000-00000000aaaa";
const WORK: &str = "3a4b0001-0000-4000-8000-00000000bbbb";

fn recall(world: &World, cwd: &Path, args: &[&str], config_dir: Option<&Path>) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_envai"));
    command
        .arg("recall")
        .args(args)
        .current_dir(cwd)
        .env_clear()
        .envs([
            ("PATH", "/usr/bin:/bin"),
            ("SHELL", "/bin/zsh"),
            ("HOME", world.home.to_str().unwrap()),
        ])
        .stdin(Stdio::null());
    if let Some(dir) = config_dir {
        command.env("CLAUDE_CONFIG_DIR", dir);
    }
    command.output().unwrap()
}

/// A personal and a work profile of two accounts, a session of each in the
/// app folder, and the app folder told to use the work profile, as `envai use work` tells it.
fn world() -> (World, std::path::PathBuf) {
    let world = World::new();
    let app = world.root();
    write_account(&world, ".claude", "alice@example.com");
    write_account(&world, ".claude-work", "bob@corp.example");
    write(
        &world,
        ".claude",
        &app,
        PERSONAL,
        &[said("user", 1, "folderneedle personal")],
    );
    write(
        &world,
        ".claude-work",
        &app,
        WORK,
        &[said("user", 2, "folderneedle work")],
    );
    RegistryStore::new(world.paths.registry_file())
        .update(|registry| {
            let work = world.home.join(".claude-work");
            registry.folders.insert(app.clone(), work);
            Ok(())
        })
        .unwrap();
    (world, app)
}

fn only_work(out: &str) {
    assert!(out.contains("3a4b0001"), "the folder's profile: {out}");
    assert!(!out.contains("9e250001"), "another account: {out}");
    assert!(!out.contains("personal"), "another account: {out}");
}

#[test]
fn a_folder_s_profile_is_searched_without_claude_config_dir() {
    let (world, app) = world();
    let header = "searched: ~/.claude-work (this folder's profile)\n";
    let below = app.join("src/deep");
    fs::create_dir_all(&below).unwrap();
    for cwd in [&app, &below] {
        let out = stdout_of(&recall(
            &world,
            cwd,
            &["folderneedle", "--everywhere"],
            None,
        ));
        assert!(out.starts_with(header), "{out}");
        only_work(&out);
    }
    let out = stdout_of(&recall(&world, &app, &["folderneedle"], None));
    assert!(out.starts_with(header), "{out}");
    only_work(&out);
    let out = stdout_of(&recall(&world, &app, &["--show", "3a4b0001#1"], None));
    assert!(out.starts_with(header), "{out}");
    only_work(&out);
    let out = recall(&world, &app, &["--show", "9e250001#1"], None);
    assert!(!out.status.success(), "another account's session is shown");
    assert!(!String::from_utf8_lossy(&out.stdout).contains("personal"));
}

#[test]
fn claude_config_dir_wins_over_the_folder_s_profile() {
    let (world, app) = world();
    let personal = world.home.join(".claude");
    let out = stdout_of(&recall(&world, &app, &["folderneedle"], Some(&personal)));
    assert!(
        out.starts_with("searched: ~/.claude (named by CLAUDE_CONFIG_DIR)\n"),
        "{out}"
    );
    assert!(
        out.contains("9e250001") && !out.contains("3a4b0001"),
        "{out}"
    );
    let out = recall(&world, &app, &["--show", "3a4b0001#1"], Some(&personal));
    assert!(
        !out.status.success(),
        "the folder's profile is not the terminal's"
    );
}

#[test]
fn a_folder_that_uses_no_profile_searches_the_default() {
    let (world, _) = world();
    let elsewhere = world.home.join("elsewhere");
    fs::create_dir_all(&elsewhere).unwrap();
    let out = stdout_of(&recall(
        &world,
        &elsewhere,
        &["folderneedle", "--everywhere"],
        None,
    ));
    assert!(
        out.starts_with("searched: ~/.claude (the default profile)\n"),
        "{out}"
    );
    assert!(
        out.contains("9e250001") && !out.contains("3a4b0001"),
        "{out}"
    );
}

/// A default the person chose (`envai default`) is said as the default,
/// not as the folder's, and is what a folder that uses none searches.
#[test]
fn a_chosen_default_is_searched_and_said_as_the_default() {
    let (world, _) = world();
    RegistryStore::new(world.paths.registry_file())
        .update(|registry| {
            registry.default = Some(world.home.join(".claude-work"));
            Ok(())
        })
        .unwrap();
    let elsewhere = world.home.join("elsewhere");
    fs::create_dir_all(&elsewhere).unwrap();
    let out = stdout_of(&recall(
        &world,
        &elsewhere,
        &["folderneedle", "--everywhere"],
        None,
    ));
    assert!(
        out.starts_with("searched: ~/.claude-work (the default profile)\n"),
        "{out}"
    );
    only_work(&out);
}
