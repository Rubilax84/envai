//! What envai finds out about codeglance away from the screen: the newest
//! one out, asked of a fake crates.io, and a profile's week, counted by a
//! fake codeglance; and where it looks for its search model.

mod support;

use std::collections::BTreeSet;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant, SystemTime};

use anyhow::{Result, bail};
use envai::core::agent::AgentKind;
use envai::core::codeglance::week::{self, Week};
use envai::core::codeglance::{self, crates};
use envai::core::net;
use envai::core::newest::{Known, Newest};
use envai::core::profile::{Kind, Profile};
use envai::core::release::Version;
use support::*;

/// crates.io as a test sees it: an answer or none, and how often asked.
#[derive(Clone)]
struct Registry {
    newest: Option<&'static str>,
    asked: Arc<AtomicU32>,
}

impl Registry {
    fn answering(newest: Option<&'static str>) -> Self {
        Self {
            newest,
            asked: Arc::new(AtomicU32::new(0)),
        }
    }

    fn asked(&self) -> u32 {
        self.asked.load(Ordering::SeqCst)
    }
}

impl Newest for Registry {
    fn newest(&self) -> Result<Version> {
        self.asked.fetch_add(1, Ordering::SeqCst);
        match self.newest {
            Some(newest) => newest.parse(),
            None => bail!("no network"),
        }
    }
}

fn heard(known: Known, registry: &Registry, wanted: bool) -> Option<Version> {
    let told = known.watch(registry.clone(), SystemTime::now(), move |_| wanted);
    told.recv_timeout(Duration::from_secs(10)).ok()
}

#[test]
fn a_newer_codeglance_is_heard_once_asked_and_kept() {
    let world = World::new();
    let registry = Registry::answering(Some("0.2.7"));
    let told = heard(codeglance::known(&world.paths), &registry, true);
    assert_eq!(told, Some(version("0.2.7")));
    assert_eq!(registry.asked(), 1);
    let known = codeglance::known(&world.paths);
    assert_eq!(known.newest(), Some(version("0.2.7")));
    assert!(!known.is_stale(SystemTime::now()));
    assert_eq!(
        envai::core::upgrade::known(&world.paths).newest(),
        None,
        "kept apart from envai's own"
    );
}

#[test]
fn an_answer_younger_than_a_day_is_not_asked_again() {
    let world = World::new();
    codeglance::known(&world.paths)
        .learn(&Registry::answering(Some("0.2.6")))
        .unwrap();
    let registry = Registry::answering(Some("0.2.7"));
    assert_eq!(
        heard(codeglance::known(&world.paths), &registry, true),
        None
    );
    assert_eq!(registry.asked(), 0, "no fetch");
    assert_eq!(
        codeglance::known(&world.paths).newest(),
        Some(version("0.2.6"))
    );
}

#[test]
fn no_answer_tells_nothing_and_is_not_asked_again_at_once() {
    let world = World::new();
    let silent = Registry::answering(None);
    assert_eq!(heard(codeglance::known(&world.paths), &silent, true), None);
    assert_eq!(silent.asked(), 1);
    let known = codeglance::known(&world.paths);
    assert_eq!(known.newest(), None);
    assert!(!known.is_stale(SystemTime::now()));
}

#[test]
fn what_is_not_wanted_is_kept_but_not_told() {
    let world = World::new();
    let registry = Registry::answering(Some("0.2.7"));
    assert_eq!(
        heard(codeglance::known(&world.paths), &registry, false),
        None
    );
    assert_eq!(registry.asked(), 1);
    assert_eq!(
        codeglance::known(&world.paths).newest(),
        Some(version("0.2.7"))
    );
}

#[test]
fn crates_io_names_the_newest_stable_version_not_yanked() {
    let index = r#"{"name":"codeglance","vers":"0.2.5","yanked":false}
{"name":"codeglance","vers":"0.3.0","yanked":true}
{"name":"codeglance","vers":"0.3.1-beta1","yanked":false}
{"name":"codeglance","vers":"0.2.7","yanked":false}

{"name":"codeglance","vers":"0.2.6"}
"#;
    assert_eq!(crates::version_in(index).unwrap(), version("0.2.7"));
    for odd in [
        r#"{"name":"codeglance","vers":"0.3.0","yanked":true}"#,
        r#"{"name":"codeglance","vers":"1.0.0-rc1","yanked":false}"#,
        r#"{"name":"codeglance","vers":"soon","yanked":false}"#,
        r#"{"errors": [{"detail": "Not Found"}]}"#,
        "<html>busy</html>",
        "{\"name\":\"codeglance\",\"vers\":\"0.2.5\"}\n<html>busy</html>",
        "",
    ] {
        assert!(crates::version_in(odd).is_err(), "{odd}");
    }
}

#[test]
fn the_index_keeps_a_crate_where_cargo_looks_for_it() {
    assert_eq!(crates::index_path("codeglance"), "co/de/codeglance");
    assert_eq!(crates::index_path("Serde"), "se/rd/serde");
    assert_eq!(crates::index_path("abcd"), "ab/cd/abcd");
    assert_eq!(crates::index_path("syn"), "3/s/syn");
    assert_eq!(crates::index_path("cc"), "2/cc");
    assert_eq!(crates::index_path("a"), "1/a");
}

#[test]
fn crates_io_is_told_the_program_and_where_it_is_made_and_nothing_else() {
    assert_eq!(
        net::introduction(),
        format!(
            "envai/{} (https://gitlab.com/dryaglin.andrei/envai)",
            env!("CARGO_PKG_VERSION")
        )
    );
}

fn program(world: &World, name: &str, script: &str) -> PathBuf {
    let file = world.write(name, &format!("#!/bin/sh\n{script}\n"));
    fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
    file
}

const STATS: &str = r#"{"sessions": 12, "subagents": 3, "codeglance_calls": 370,
"codeglance_by_tool": {"map_file": 200}, "grep_calls": 9, "grep_in_bash_calls": 1,
"lsp_calls": 0, "whole_file_reads": 48, "ranged_reads": 90}"#;

#[test]
fn a_week_is_counted_from_the_profiles_own_sessions() {
    let world = World::new();
    let counter = program(
        &world,
        "bin/codeglance",
        &format!("echo \"$*\" > \"$0.asked\"\ncat <<'END'\n{STATS}\nEND"),
    );
    let dir = world.home.join(".claude-work");
    let week = week::of(&counter, &dir, week::LIMIT);
    assert_eq!(
        week,
        Some(Week {
            lookups: 370,
            whole_file_reads: 48
        })
    );
    let asked = fs::read_to_string(world.home.join("bin/codeglance.asked")).unwrap();
    assert_eq!(
        asked.trim(),
        format!("stats --config-dir {} --days 7 --json", dir.display())
    );
}

#[test]
fn a_week_not_counted_is_not_said() {
    let world = World::new();
    let dir = world.home.join(".claude");
    for (name, script) in [
        ("failing", "echo 'codeglance: no sessions' >&2; exit 1"),
        (
            "old",
            "echo \"error: unexpected argument '--config-dir' found\" >&2; exit 2",
        ),
        ("garbled", "echo 'codeglance_calls: 370'"),
        ("half", "echo '{\"codeglance_calls\": 370}'"),
        ("failing-after-saying", &format!("echo '{STATS}'; exit 1")),
    ] {
        let counter = program(&world, &format!("bin/{name}"), script);
        assert_eq!(week::of(&counter, &dir, week::LIMIT), None, "{name}");
    }
    let gone = world.home.join("bin/none");
    assert_eq!(week::of(&gone, &dir, week::LIMIT), None, "not there");
}

#[test]
fn a_count_past_the_limit_is_given_up_and_stopped() {
    let world = World::new();
    let counter = program(
        &world,
        "bin/slow",
        &format!("sleep 1\necho '{STATS}'\ntouch \"$0.finished\""),
    );
    let started = Instant::now();
    let week = week::of(
        &counter,
        &world.home.join(".claude"),
        Duration::from_millis(200),
    );
    assert_eq!(week, None);
    assert!(
        started.elapsed() < Duration::from_millis(900),
        "not waited for"
    );
    std::thread::sleep(Duration::from_millis(1500));
    assert!(
        !world.home.join("bin/slow.finished").exists(),
        "it was stopped"
    );
}

fn profile(name: &str, agent: AgentKind) -> Profile {
    Profile {
        agent,
        name: name.into(),
        kind: Kind::Found,
        home: PathBuf::from(format!("/h/.{name}")),
        identity: Default::default(),
        record: None,
        folders: Default::default(),
        is_default: false,
    }
}

#[test]
fn only_claude_profiles_with_codeglance_on_are_counted() {
    let profiles = [
        profile("claude-work", AgentKind::Claude),
        profile("claude-off", AgentKind::Claude),
        profile("codex-work", AgentKind::Codex),
        profile("agy", AgentKind::Antigravity),
    ];
    let on: BTreeSet<PathBuf> = ["claude-work", "codex-work", "agy"]
        .iter()
        .map(|name| PathBuf::from(format!("/h/.{name}")))
        .collect();
    let counted: Vec<&str> = week::counted(&profiles, &on)
        .map(|profile| profile.name.as_str())
        .collect();
    assert_eq!(counted, ["claude-work"]);
}

#[test]
fn the_installed_version_is_what_codeglance_says() {
    let world = World::new();
    let says = |name: &str, said: &str| {
        let file = program(&world, &format!("bin/{name}"), &format!("echo '{said}'"));
        codeglance::version(&file)
    };
    assert_eq!(says("plain", "codeglance 0.2.6"), Some(version("0.2.6")));
    for (name, said) in [
        ("other", "envai 0.2.6"),
        ("joined", "codeglance0.2.6"),
        ("board", "You are envai on this board."),
        ("silent", ""),
    ] {
        assert_eq!(says(name, said), None, "{said}");
    }
    assert_eq!(codeglance::version(Path::new("/nowhere/codeglance")), None);
}

#[test]
fn the_search_model_is_the_one_named_else_one_in_codeglances_folder() {
    let world = World::new();
    let home = &world.home;
    let folder = home.join(".cache/codeglance/coreml");
    assert_eq!(codeglance::model(None, home), Err(folder.clone()), "none");
    fs::create_dir_all(folder.join("CodeRankEmbed.mlmodelc")).unwrap();
    assert_eq!(
        codeglance::model(None, home),
        Err(folder.clone()),
        "a compiled one is not what codeglance takes"
    );
    let package = folder.join("CodeRankEmbed-3c4b608.mlpackage");
    fs::create_dir_all(&package).unwrap();
    assert_eq!(codeglance::model(None, home), Ok(package.clone()));
    assert_eq!(
        codeglance::model(Some("".into()), home),
        Ok(package),
        "an empty variable names nothing"
    );
    let named = home.join("models/mine.mlpackage");
    assert_eq!(
        codeglance::model(Some(named.clone().into()), home),
        Err(named.clone()),
        "the one named, missing, though its folder has one"
    );
    fs::create_dir_all(&named).unwrap();
    assert_eq!(
        codeglance::model(Some(named.clone().into()), home),
        Ok(named)
    );
}
