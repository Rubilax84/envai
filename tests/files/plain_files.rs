//! What a project or an agent keeps is read only where it is a file: a pipe
//! nobody writes to and a file without an end, put in its place, hold no
//! command of envai and fill no memory, and say what an unreadable file says.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::Path;
use std::sync::mpsc;
use std::time::Duration;

use crate::support::World;
use crate::support::cli::{Cli, said};
use envai::core::agent::AgentKind;
use envai::core::codeglance::{approval, codex_trust, instructions};
use envai::core::config::NestConfig;
use envai::core::confine::outside::{self, Process, Start, Status};
use envai::core::fsutil::{read_or_empty, rewrite};
use envai::core::identity::Identity;
use envai::core::profile::{Kind, Profile};
use envai::core::scan::Managed;
use envai::core::{base, claude, confine, direnv, git, servers, skill};

/// What is put in the place of a file.
#[derive(Clone, Copy, Debug)]
enum Other {
    Pipe,
    Endless,
}

const OTHERS: [Other; 2] = [Other::Pipe, Other::Endless];

impl Other {
    fn put(self, file: &Path) {
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        let _ = fs::remove_file(file);
        match self {
            Self::Pipe => {
                let made = std::process::Command::new("mkfifo").arg(file).status();
                assert!(made.unwrap().success());
            }
            Self::Endless => symlink("/dev/zero", file).unwrap(),
        }
    }
}

/// What `ask` answers, asked aside: it must not wait. `None` where it does.
fn answered<T: Send + 'static>(ask: impl FnOnce() -> T + Send + 'static) -> T {
    let (told, asked) = mpsc::channel();
    std::thread::spawn(move || told.send(ask()));
    let answer = asked.recv_timeout(Duration::from_secs(5));
    answer.expect("it waited, or read without end")
}

/// `ask` of a world where `file` of the home is each of the others.
fn with_other<T: Send + 'static>(
    file: &str,
    ask: impl Fn(&World) -> T + Send + Copy + 'static,
    is_right: impl Fn(T) -> bool,
) {
    for other in OTHERS {
        let world = World::new();
        other.put(&world.home.join(file));
        let answer = answered(move || ask(&world));
        assert!(is_right(answer), "{file}: {other:?}");
    }
}

#[test]
fn settings_that_cannot_be_read_leave_no_wall_told_as_whole() {
    for of in [
        "work/app/.claude/settings.json",
        "work/app/.claude/settings.local.json",
    ] {
        let unknown = |world: &World| {
            let nest = world.nest();
            let config = NestConfig {
                allow_mcp: Some(Vec::new()),
                ..NestConfig::default()
            };
            let project = confine::of_project(&nest, &world.root());
            let start = Start {
                nest: &nest,
                config: &config,
                project: &project,
                args: &[],
                managed: &Managed {
                    settings: Vec::new(),
                    servers: world.home.join("none"),
                },
            };
            let mut unknown = Vec::from(outside::rows(&start));
            unknown.retain(|row| row.status == Status::Unknown);
            unknown.iter().map(|row| row.process).collect::<Vec<_>>()
        };
        with_other(of, unknown, |found| {
            found == [Process::Servers, Process::Helpers]
        });
    }
}

#[test]
fn what_a_profile_keeps_is_as_if_unreadable() {
    let usual = |world: &World| world.home.join(".claude");
    with_other(
        ".claude.json",
        move |world| claude::account_key(&usual(world), &world.home).is_none(),
        |none| none,
    );
    with_other(
        ".claude.json",
        move |world| servers::known(&usual(world), &world.paths).len(),
        |known| known == 0,
    );
    with_other(
        ".claude.json",
        move |world| {
            let host = AgentKind::Claude.agent();
            host.lists_server(&usual(world), &world.home, "x")
        },
        |listed| !listed,
    );
    with_other(
        ".codex/config.toml",
        |world| {
            let host = AgentKind::Codex.agent();
            host.lists_server(&world.home.join(".codex"), &world.home, "x")
        },
        |listed| !listed,
    );
    with_other(
        ".claude/settings.json",
        move |world| {
            let profile = Profile {
                agent: AgentKind::Claude,
                name: "usual".into(),
                kind: Kind::Usual,
                home: usual(world),
                identity: Identity::default(),
                record: None,
                folders: BTreeMap::new(),
                is_default: true,
            };
            approval::is_current(&profile, || None)
        },
        |approved| !approved,
    );
    with_other(
        ".codex/hooks.json",
        |world| codex_trust::waiting(&world.home.join(".codex")),
        |waiting| !waiting,
    );
}

#[test]
fn what_envai_edits_is_left_alone_and_said_unreadable() {
    let in_file = |world: &World| world.home.join("kept/file");
    with_other(
        "kept/file",
        move |world| read_or_empty(&in_file(world)).unwrap_err().to_string(),
        |error| error.contains("cannot read"),
    );
    with_other(
        "kept/file",
        move |world| rewrite(&in_file(world), |_| Ok("new".into())).is_err(),
        |refused| refused,
    );
    with_other(
        "kept/file",
        move |world| {
            let _ = instructions::remove(&in_file(world));
            instructions::state(&in_file(world))
        },
        |state| state == instructions::State::Unreadable,
    );
    for file in ["skills/envai/SKILL.md", "skills/envai/.envai-installed"] {
        with_other(
            file,
            |world| {
                let root = world.home.join("skills");
                let file = skill::file_of(&root, "envai");
                if !file.exists() {
                    fs::write(&file, "text").unwrap();
                }
                skill::install(&root, "envai", "text")
            },
            |done| !matches!(done, skill::Done::Written),
        );
    }
}

#[test]
fn what_a_project_names_or_ignores_is_passed_over() {
    with_other(
        "work/app/.envrc",
        |world| {
            let allowed = world.home.join(".local/share/direnv/allow");
            fs::create_dir_all(&allowed).unwrap();
            let envrc = world.root().join(".envrc");
            fs::write(allowed.join("x"), envrc.to_str().unwrap()).unwrap();
            direnv::folders(&world.home).len()
        },
        |found| found == 0,
    );
    with_other(
        "work/app/.git/info/exclude",
        |world| {
            crate::support::git(&world.root(), &["init", "-q", "--template="]);
            let env: Vec<(OsString, OsString)> = vec![("PATH".into(), "/usr/bin:/bin".into())];
            git::ignored_by_person(&world.root(), env)
        },
        |ignored| ignored.trim().is_empty(),
    );
}

#[test]
fn the_settings_of_the_base_are_an_error_where_they_are_no_file() {
    with_other(
        "base/settings.json",
        |world| {
            base::settings(&world.home.join("base"))
                .unwrap_err()
                .to_string()
        },
        |error| error.contains("cannot read"),
    );
}

/// The commands that look at every profile's settings.
#[test]
fn a_look_at_the_profiles_ends_whatever_lies_in_the_place_of_their_settings() {
    for other in OTHERS {
        for args in [&["codeglance"][..], &["doctor"], &["guard"], &["approval"]] {
            let cli = Cli::new();
            cli.installed();
            other.put(&cli.world.home.join(".claude/settings.json"));
            let run = move || said(&cli.envai(args).output().unwrap()).1;
            let printed = answered(run);
            assert!(!printed.is_empty(), "{args:?}: {other:?}");
        }
    }
}
