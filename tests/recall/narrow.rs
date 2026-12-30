//! `envai recall --since`, `--agent` and `--per-session` end to end, over
//! synthetic Claude transcripts and Codex rollouts.

use std::path::Path;
use std::process::{Command, Output, Stdio};

use crate::codex_rollouts::write_rollout;
use crate::support::*;
use envai::core::talks;
use serde_json::json;

fn run_envai(world: &World, cwd: &Path, args: &[&str]) -> Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_envai"));
    cmd.args(args)
        .current_dir(cwd)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .envs([
            ("SHELL", "/bin/zsh"),
            ("HOME", world.home.to_str().unwrap()),
        ])
        .stdin(Stdio::null());
    cmd.output().unwrap()
}

fn stdout_of(out: &Output) -> String {
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn stderr_of_failure(out: &Output) -> String {
    assert!(
        !out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
    String::from_utf8_lossy(&out.stderr).into_owned()
}

/// A Claude session `id` (8 hex digits) of `(time, text)` entries, in `cwd`.
fn write_claude(world: &World, cwd: &Path, id: &str, entries: &[(&str, &str)]) {
    let lines: Vec<String> = entries
        .iter()
        .map(|(time, text)| {
            json!({ "type": "user", "timestamp": time, "message": { "content": text } }).to_string()
        })
        .collect();
    let rel = format!(
        ".claude/projects/{}/{id}-0000-4000-8000-000000000000.jsonl",
        talks::slug(cwd)
    );
    world.write(&rel, &in_folder(cwd, &lines));
}

fn world() -> (World, std::path::PathBuf) {
    let world = World::new();
    let app = world.root();
    write_account(&world, ".claude", "alice@example.com");
    (world, app)
}

#[test]
fn agent_keeps_one_agent_s_sessions() {
    let (world, app) = world();
    write_claude(
        &world,
        &app,
        "c1a0de01",
        &[("2026-12-08T09:00:00Z", "tealmarble claude")],
    );
    write_rollout(&world, ".codex", "cafe0101", &app, "tealmarble codex");

    let both = stdout_of(&run_envai(&world, &app, &["recall", "tealmarble"]));
    assert!(
        both.contains("c1a0de01  #1") && both.contains("cafe0101 codex"),
        "{both}"
    );
    let codex = stdout_of(&run_envai(
        &world,
        &app,
        &["recall", "--agent", "codex", "tealmarble"],
    ));
    assert!(
        codex.contains("cafe0101 codex") && !codex.contains("c1a0de01"),
        "{codex}"
    );
    let claude = stdout_of(&run_envai(
        &world,
        &app,
        &["recall", "--agent", "claude", "tealmarble"],
    ));
    assert!(
        claude.contains("c1a0de01") && !claude.contains("cafe0101"),
        "{claude}"
    );
    let agy = stdout_of(&run_envai(
        &world,
        &app,
        &["recall", "--agent", "agy", "tealmarble"],
    ));
    assert!(agy.contains("nothing found"), "{agy}");
    let wrong = stderr_of_failure(&run_envai(
        &world,
        &app,
        &["recall", "--agent", "gpt", "tealmarble"],
    ));
    assert!(wrong.contains("no agent 'gpt'"), "{wrong}");
}

#[test]
fn since_keeps_entries_from_a_day_or_a_span_and_refuses_anything_else() {
    let (world, app) = world();
    write_claude(
        &world,
        &app,
        "c1a0de02",
        &[
            ("2026-12-01T09:00:00Z", "plumcandle early"),
            ("2026-12-08T09:00:00Z", "plumcandle late"),
        ],
    );

    let all = stdout_of(&run_envai(&world, &app, &["recall", "plumcandle"]));
    assert!(all.contains("#1") && all.contains("#2"), "{all}");
    let late = stdout_of(&run_envai(
        &world,
        &app,
        &["recall", "--since", "2026-12-05", "plumcandle"],
    ));
    assert!(
        late.contains("c1a0de02  #2") && !late.contains("#1  "),
        "{late}"
    );
    let none = stdout_of(&run_envai(
        &world,
        &app,
        &["recall", "--since", "1m", "plumcandle"],
    ));
    assert!(
        none.contains("nothing found"),
        "entries of days ago are older than a minute: {none}"
    );
    let wrong = stderr_of_failure(&run_envai(
        &world,
        &app,
        &["recall", "--since", "soon", "plumcandle"],
    ));
    assert!(wrong.contains("--since \"soon\" is not"), "{wrong}");
    let with_show = stderr_of_failure(&run_envai(
        &world,
        &app,
        &["recall", "--since", "2d", "--show", "c1a0de02#1"],
    ));
    assert!(with_show.contains("cannot be used with"), "{with_show}");
}

#[test]
fn one_session_gives_at_most_its_share_and_says_how_many_more_matched() {
    let (world, app) = world();
    let chatty: Vec<(&str, &str)> = (0..5)
        .map(|_| ("2026-12-08T09:00:00Z", "inkharbor inkharbor inkharbor"))
        .collect();
    write_claude(&world, &app, "c1a0de03", &chatty);
    write_claude(
        &world,
        &app,
        "c1a0de04",
        &[(
            "2026-12-08T09:00:00Z",
            "inkharbor once, among a good many other words",
        )],
    );

    let shown = stdout_of(&run_envai(&world, &app, &["recall", "inkharbor"]));
    assert_eq!(shown.matches("c1a0de03  #").count(), 3, "{shown}");
    assert!(shown.contains("  +2 more in this session\n"), "{shown}");
    assert!(shown.contains("c1a0de04  #1"), "{shown}");
    let more_at = shown.find("+2 more").unwrap();
    assert!(
        shown.rfind("c1a0de03  #").unwrap() < more_at,
        "the count follows its session's hits"
    );
    assert!(more_at < shown.find("c1a0de04").unwrap(), "{shown}");

    let one = stdout_of(&run_envai(
        &world,
        &app,
        &["recall", "--per-session", "1", "inkharbor"],
    ));
    assert_eq!(one.matches("c1a0de03  #").count(), 1, "{one}");
    assert!(one.contains("  +4 more in this session"), "{one}");
    assert_eq!(
        one.matches("more in this session").count(),
        1,
        "the other session had no more: {one}"
    );

    let all = stdout_of(&run_envai(
        &world,
        &app,
        &["recall", "--per-session", "9", "inkharbor"],
    ));
    assert_eq!(all.matches("c1a0de03  #").count(), 5, "{all}");
    assert!(!all.contains("more in this session"), "{all}");
    let zero = stderr_of_failure(&run_envai(
        &world,
        &app,
        &["recall", "--per-session", "0", "inkharbor"],
    ));
    assert!(zero.contains("not a count of one or more"), "{zero}");
    let no_hits = stderr_of_failure(&run_envai(
        &world,
        &app,
        &["recall", "--limit", "0", "inkharbor"],
    ));
    assert!(no_hits.contains("not a count of one or more"), "{no_hits}");
}

#[test]
fn show_prints_addresses_and_takes_no_words_to_search() {
    let (world, app) = world();
    let words = stderr_of_failure(&run_envai(
        &world,
        &app,
        &["recall", "inkharbor", "--show", "c1a0de03#1"],
    ));
    assert!(words.contains("cannot be used with"), "{words}");
}

#[test]
fn profile_is_only_for_settings_and_settings_cannot_replace_a_search() {
    let (world, app) = world();
    let missing = stderr_of_failure(&run_envai(&world, &app, &["recall", "--profile", "work"]));
    assert!(
        missing.contains("--set") && missing.contains("required"),
        "{missing}"
    );
    for args in [
        ["recall", "--profile", "work", "plumcandle"],
        ["recall", "--profile", "work", "--stats"],
        ["recall", "--set", "on", "plumcandle"],
    ] {
        let mixed = stderr_of_failure(&run_envai(&world, &app, &args));
        assert!(mixed.contains("cannot be used with"), "{mixed}");
    }
}

#[test]
fn a_quoted_search_that_begins_with_an_option_is_words() {
    let (world, app) = world();
    write_claude(
        &world,
        &app,
        "c1a0de07",
        &[(
            "2026-12-08T09:00:00Z",
            "We decided that --show cuts tealmarble output",
        )],
    );
    for command in [&["recall"][..], &["recall", "--compact"], &["memory"]] {
        let with = |words: &[&str]| run_envai(&world, &app, &[command, words].concat());
        let found = stdout_of(&with(&["--show cuts tealmarble"]));
        assert!(found.contains("c1a0de07"), "{command:?}: {found}");
        assert_eq!(found, stdout_of(&with(&["--", "--show cuts tealmarble"])));
        // One word is an option still, and a wrong one is said to be wrong.
        let wrong = stderr_of_failure(&with(&["--shwo", "tealmarble"]));
        assert!(wrong.contains("--shwo"), "{wrong}");
    }
}
