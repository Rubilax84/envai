//! `envai recall --stats` end to end: the lookups each Claude profile of
//! the account made, in this folder or every one, over synthetic transcripts.
mod support;

use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, SystemTime};

use envai::core::{talks, utc};
use serde_json::json;
use support::*;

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

/// A session `id` of `profile` in `cwd` whose tool calls ran `commands`
/// now, after a prompt that only names recall.
fn write_session(world: &World, profile: &str, cwd: &Path, id: &str, commands: &[&str]) {
    write_session_at(world, profile, cwd, id, commands, SystemTime::now());
}

/// `write_session`, its calls made `at`.
fn write_session_at(
    world: &World,
    profile: &str,
    cwd: &Path,
    id: &str,
    commands: &[&str],
    at: SystemTime,
) {
    let now = utc::written(at);
    let mut lines = vec![
        json!({"type": "user", "timestamp": now, "message": {"content": "use envai recall"}})
            .to_string(),
    ];
    lines.extend(commands.iter().map(|command| {
        json!({"type": "assistant", "timestamp": now, "message": {"content": [
            {"type": "tool_use", "id": "t", "name": "Bash", "input": {"command": command}}
        ]}})
        .to_string()
    }));
    let rel = format!(
        "{profile}/projects/{}/{id}-0000-4000-8000-000000000000.jsonl",
        talks::slug(cwd)
    );
    world.write(&rel, &in_folder(cwd, &lines));
}

fn world() -> (World, std::path::PathBuf) {
    let world = World::new();
    let app = world.root();
    std::fs::create_dir_all(&app).unwrap();
    write_account(&world, ".claude", "alice@example.com");
    (world, app)
}

#[test]
fn no_transcripts_is_none_in_no_sessions() {
    let (world, app) = world();
    let out = stdout_of(&run_envai(&world, &app, &["recall", "--stats"]));
    assert!(out.starts_with("recall lookups since "), "{out}");
    assert!(out.contains(" UTC, this folder:\n"), "{out}");
    assert!(out.contains(": none in 0 sessions, 0 subagents\n"), "{out}");
}

#[test]
fn lookups_are_counted_by_kind_and_mentions_are_not() {
    let (world, app) = world();
    write_session(
        &world,
        ".claude",
        &app,
        "a1a1a1a1",
        &[
            "envai recall x",
            "cd x && envai recall --show a1a1a1a1#2",
            "envai recall --commit 1a2b3c4",
            "envai handoff",
            "grep 'envai recall' notes.md",
            "envai recall --help",
        ],
    );
    write_session(&world, ".claude", &app, "b2b2b2b2", &["git log"]);
    let out = stdout_of(&run_envai(&world, &app, &["recall", "--stats"]));
    assert!(
        out.contains(
            ": 4 in 1 of 2 sessions, 0 of 0 subagents (search 1, show 1, commit 1, handoff 1)\n"
        ),
        "{out}"
    );
}

#[test]
fn another_folder_counts_only_everywhere_and_another_account_never() {
    let (world, app) = world();
    let elsewhere = world.home.join("work/other");
    std::fs::create_dir_all(&elsewhere).unwrap();
    write_session(
        &world,
        ".claude",
        &elsewhere,
        "c3c3c3c3",
        &["envai recall x"],
    );
    write_account(&world, ".claude-stranger", "bob@example.com");
    write_session(
        &world,
        ".claude-stranger",
        &app,
        "d4d4d4d4",
        &["envai recall y"],
    );

    let here = stdout_of(&run_envai(&world, &app, &["recall", "--stats"]));
    assert!(
        here.contains(": none in 0 sessions, 0 subagents\n"),
        "{here}"
    );
    assert_eq!(here.lines().count(), 2, "{here}");

    let all = stdout_of(&run_envai(
        &world,
        &app,
        &["recall", "--stats", "--everywhere"],
    ));
    assert!(all.contains(" UTC, every folder:\n"), "{all}");
    assert!(all.contains(": 1 in 1 of 1 sessions"), "{all}");
    assert!(!all.contains("stranger"), "{all}");
}

#[test]
fn since_sets_the_window_and_stats_takes_no_words_or_a_bad_since() {
    let (world, app) = world();
    write_session(&world, ".claude", &app, "e5e5e5e5", &["envai recall x"]);
    let out = stdout_of(&run_envai(
        &world,
        &app,
        &["recall", "--stats", "--since", "1w"],
    ));
    assert!(out.contains(": 1 in 1 of 1 sessions"), "{out}");

    let refused = run_envai(&world, &app, &["recall", "--stats", "words"]);
    assert!(!refused.status.success());
    let refused = run_envai(&world, &app, &["recall", "--stats", "--since", "soon"]);
    assert!(!refused.status.success());
}

#[test]
fn without_a_claude_profile_it_says_so() {
    let world = World::new();
    let app = world.root();
    std::fs::create_dir_all(&app).unwrap();
    let out = stdout_of(&run_envai(&world, &app, &["recall", "--stats"]));
    assert!(out.ends_with("  no Claude profile in scope\n"), "{out}");
}

#[test]
fn the_window_is_a_week_unless_since_says_otherwise() {
    let (world, app) = world();
    let three_days_ago = SystemTime::now() - Duration::from_secs(3 * 86_400);
    let ten_days_ago = SystemTime::now() - Duration::from_secs(10 * 86_400);
    write_session_at(
        &world,
        ".claude",
        &app,
        "f6f6f6f6",
        &["envai recall x"],
        three_days_ago,
    );
    write_session_at(
        &world,
        ".claude",
        &app,
        "a7a7a7a7",
        &["envai recall y"],
        ten_days_ago,
    );

    let week = stdout_of(&run_envai(&world, &app, &["recall", "--stats"]));
    assert!(week.contains(": 1 in 1 of 2 sessions"), "{week}");
    let day = stdout_of(&run_envai(
        &world,
        &app,
        &["recall", "--stats", "--since", "1d"],
    ));
    assert!(day.contains(": none in 2 sessions"), "{day}");
    let month = stdout_of(&run_envai(
        &world,
        &app,
        &["recall", "--stats", "--since", "30d"],
    ));
    assert!(month.contains(": 2 in 2 of 2 sessions"), "{month}");
}
