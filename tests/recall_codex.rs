//! `envai recall` over Codex rollouts end to end: mixed Claude and Codex
//! hits, `--show` of a Codex address, masking in output and cache, and the
//! account boundary as the command applies it. Fixtures are synthetic.
mod codex_rollouts;
mod support;

use std::fs;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use codex_rollouts::{age, write_rollout};
use envai::core::recall::Cache;
use envai::core::talks;
use serde_json::json;
use support::*;

const SECRET: &str = "sk-ant-0123456789abcdef9999";

fn run_envai(world: &World, cwd: &Path, args: &[&str], extra_env: &[(&str, &str)]) -> Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_envai"));
    cmd.args(args)
        .current_dir(cwd)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .envs([
            ("SHELL", "/bin/zsh"),
            ("HOME", world.home.to_str().unwrap()),
        ])
        .envs(extra_env.iter().copied())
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

fn write_account(world: &World, profile_rel: &str, email: &str) {
    let json = json!({ "oauthAccount": { "emailAddress": email } }).to_string();
    match profile_rel {
        ".claude" => {
            world.write(".claude/.keep", "");
            world.write(".claude.json", &json);
        }
        _ => {
            world.write(&format!("{profile_rel}/.claude.json"), &json);
        }
    }
}

fn write_claude(world: &World, cwd: &Path, text: &str) {
    let line = json!({ "type": "user", "timestamp": "2026-12-05T09:00:00Z",
        "message": { "content": text } });
    let rel = format!(".claude/projects/{}/c1a0de00aaaa.jsonl", talks::slug(cwd));
    let path = world.write(&rel, &format!("{line}\n"));
    age(&path, 30);
}

#[test]
fn codex_and_claude_hits_rank_together_and_show_resolves_a_codex_address() {
    let world = World::new();
    let app = world.root();
    write_account(&world, ".claude", "alice@example.com");
    write_claude(&world, &app, "quartzneedle from claude");
    let rollout = write_rollout(
        &world,
        ".codex",
        "cafe0001",
        &app,
        &format!("quartzneedle from codex {SECRET} DB_PASSWORD=hunter2pass"),
    );

    let stdout = stdout_of(&run_envai(&world, &app, &["recall", "quartzneedle"], &[]));
    assert!(
        stdout.contains("c1a0de00  #1"),
        "claude hit missing: {stdout}"
    );
    assert!(
        stdout.contains("cafe0001 codex  #1"),
        "codex hit missing: {stdout}"
    );
    assert!(
        !stdout.contains(SECRET) && !stdout.contains("hunter2pass"),
        "{stdout}"
    );

    let shown = stdout_of(&run_envai(
        &world,
        &app,
        &["recall", "--show", "cafe0001#1"],
        &[],
    ));
    assert!(shown.starts_with("cafe0001 codex  #1"), "{shown}");
    assert!(
        shown.contains("quartzneedle from codex [masked]"),
        "{shown}"
    );
    assert!(!shown.contains(SECRET) && !shown.contains("hunter2pass"));

    let cache = fs::read(Cache::new(world.paths.recall_cache_dir()).file_for(&rollout)).unwrap();
    let cache = String::from_utf8_lossy(&cache);
    assert!(!cache.contains(SECRET) && !cache.contains("hunter2pass"));

    let out = run_envai(&world, &app, &["recall", "--show", "cafe0001#2"], &[]);
    assert!(!out.status.success(), "a rollout has one entry");
}

#[test]
fn a_work_profile_or_another_codex_home_never_reads_personal_rollouts() {
    let world = World::new();
    let app = world.root();
    write_account(&world, ".claude", "alice@example.com");
    write_account(&world, ".claude-work", "bob@corp.example");
    write_rollout(&world, ".codex", "cafe0002", &app, "privateneedle personal");
    write_rollout(
        &world,
        ".codex-work",
        "cafe0003",
        &app,
        "privateneedle work",
    );
    let work_claude = world.home.join(".claude-work");
    let work_codex = world.home.join(".codex-work");

    let stdout = stdout_of(&run_envai(&world, &app, &["recall", "privateneedle"], &[]));
    assert!(stdout.contains("cafe0002"), "{stdout}");
    assert!(
        !stdout.contains("cafe0003"),
        "an unattributed home leaked: {stdout}"
    );

    let as_work = [("CLAUDE_CONFIG_DIR", work_claude.to_str().unwrap())];
    let stdout = stdout_of(&run_envai(
        &world,
        &app,
        &["recall", "--everywhere", "privateneedle"],
        &as_work,
    ));
    assert!(
        !stdout.contains("cafe0002") && !stdout.contains("cafe0003"),
        "{stdout}"
    );
    let out = run_envai(&world, &app, &["recall", "--show", "cafe0002#1"], &as_work);
    assert!(!out.status.success(), "--show crossed the account boundary");

    let other_home = [("CODEX_HOME", work_codex.to_str().unwrap())];
    let stdout = stdout_of(&run_envai(
        &world,
        &app,
        &["recall", "privateneedle"],
        &other_home,
    ));
    assert!(
        !stdout.contains("cafe0002") && !stdout.contains("cafe0003"),
        "{stdout}"
    );
}

#[test]
fn another_folder_needs_everywhere() {
    let world = World::new();
    let app = world.root();
    write_account(&world, ".claude", "alice@example.com");
    write_rollout(
        &world,
        ".codex",
        "cafe0004",
        &world.home.join("elsewhere"),
        "farneedle",
    );

    let stdout = stdout_of(&run_envai(&world, &app, &["recall", "farneedle"], &[]));
    assert!(!stdout.contains("cafe0004"), "{stdout}");
    let stdout = stdout_of(&run_envai(
        &world,
        &app,
        &["recall", "--everywhere", "farneedle"],
        &[],
    ));
    assert!(stdout.contains("cafe0004 codex"), "{stdout}");
}
