//! A program envai starts by its name is looked for in whole folders of
//! `PATH` alone: `.`, `bin` or an empty entry is the project envai is in,
//! and what lies there is not run.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::process::Command;

use crate::support::cli::{Cli, said};
use envai::core::programs::to_start;

/// Every program envai knows by a name.
const NAMES: [&str; 12] = [
    "git",
    "git-upload-pack",
    "gh",
    "claude",
    "codex",
    "agy",
    "codeglance",
    "brew",
    "cargo",
    "npm",
    "curl",
    "python3",
];
/// The entries that lead into the project.
const HERE: &str = ".::bin";

/// A home with a profile, whose project holds a program of each name, which notes that it
/// ran.
fn planted() -> Cli {
    let cli = Cli::new();
    cli.made("work");
    let marker = cli.world.home.join("planted");
    for name in NAMES {
        for folder in ["", "bin/"] {
            let script = format!("#!/bin/sh\necho {name} \"$@\" >> '{}'\n", marker.display());
            program(&cli, &format!("work/app/{folder}{name}"), &script);
        }
    }
    cli
}

fn program(cli: &Cli, at: &str, script: &str) {
    let file = cli.world.write(at, script);
    fs::set_permissions(file, fs::Permissions::from_mode(0o755)).unwrap();
}

/// What `command` said with `path`, and what of the project's it ran.
fn ran(cli: &Cli, args: &[&str], path: &str) -> (bool, String, String) {
    let mut command: Command = cli.envai(args);
    command
        .env("PATH", path)
        .env("HTTPS_PROXY", "http://127.0.0.1:9");
    let (good, said) = said(&command.output().unwrap());
    (good, said, cli.file("planted"))
}

/// The commands that start each of them.
const ASKED: [&[&str]; 9] = [
    &["current"],
    &["scan"],
    &["handoff"],
    &["recall", "x"],
    &["copy", "start"],
    &["run", "--", "--version"],
    &["run", "--agent", "codex", "--", "--version"],
    &["github", "--profile", "work"],
    &["codeglance", "on"],
];

#[test]
fn what_lies_in_the_project_is_not_run_before_the_one_of_the_system() {
    for args in ASKED {
        let cli = planted();
        crate::support::git(&cli.world.root(), &["init", "-q", "."]);
        program(
            &cli,
            "usual/gh",
            "#!/bin/sh\necho \"gh $*\" >> \"$HOME/calls\"\n",
        );
        let usual = cli.world.home.join("usual");
        let path = format!("{HERE}:{}:/usr/bin:/bin", usual.display());
        let (_, said, planted) = ran(&cli, args, &path);
        assert_eq!(planted, "", "{args:?}: {said}");
    }
}

#[test]
fn what_lies_in_the_project_is_not_run_where_there_is_no_other() {
    for args in ASKED {
        let cli = planted();
        let (_, said, planted) = ran(&cli, args, HERE);
        assert_eq!(planted, "", "{args:?}: {said}");
    }
    let cli = planted();
    let (good, said, _) = ran(&cli, &["github", "--profile", "work"], HERE);
    assert!(
        !good && said.contains("cannot run gh. Install it: brew install gh"),
        "{said}"
    );
}

#[test]
fn a_name_is_found_in_whole_folders_or_leads_nowhere() {
    let dir = tempfile::tempdir().unwrap();
    let own = dir.path().join("sh");
    fs::write(&own, "").unwrap();
    fs::set_permissions(&own, fs::Permissions::from_mode(0o755)).unwrap();
    let start = |path: &str| to_start("sh", Some(path.into()), &[]);
    assert_eq!(start(&format!("{HERE}:{}:/bin", dir.path().display())), own);
    assert!(
        to_start("sh", None, &[]).is_file(),
        "where the system looks"
    );
    let also = [dir.path().to_owned()];
    assert_eq!(to_start("sh", Some(HERE.into()), &also), own);
    for none in ["", ".", ".:bin::"] {
        let program = start(none);
        assert!(program.is_absolute(), "{none:?}");
        let error = Command::new(program).status().unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::NotFound, "{none:?}");
    }
}
