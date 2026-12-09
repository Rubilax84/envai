//! Integration tests for `envai recall --event` on `SubagentStart`: the
//! task's closest past entries of this folder, never the parent's own
//! transcript nor another account's, nothing for an unrelated task or a
//! transcript outside the Claude profiles, and the entry `--set on` writes.
mod support;

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use envai::core::talks;
use serde_json::{Value, json};
use support::*;

const OLD: &str = "2026-11-02T09:30:00Z";
const TASK: &str = "Wire the relay daemon to deploy_port_7419 behind the gateway beacon";

fn event_reply(world: &World, event: &Value) -> Output {
    let home = world.home.to_str().unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_envai"))
        .args(["recall", "--event"])
        .current_dir(world.root())
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .envs([("SHELL", "/bin/zsh"), ("HOME", home)])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(event.to_string().as_bytes()).unwrap();
    drop(stdin);
    child.wait_with_output().unwrap()
}

fn context(out: &Output) -> Option<String> {
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    if out.stdout.is_empty() {
        return None;
    }
    let reply: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        reply["hookSpecificOutput"]["hookEventName"],
        "SubagentStart"
    );
    Some(
        reply["hookSpecificOutput"]["additionalContext"]
            .as_str()?
            .to_owned(),
    )
}

fn line(text: &str) -> String {
    json!({"type": "user", "timestamp": OLD, "message": {"content": text}}).to_string()
}

fn account(world: &World, profile: &str, email: &str) {
    let json = json!({"oauthAccount": {"emailAddress": email}}).to_string();
    match profile {
        ".claude" => world.write(".claude.json", &json),
        _ => world.write(&format!("{profile}/.claude.json"), &json),
    };
}

/// A past session of `profile` in this folder: common chatter and one entry.
fn past(world: &World, profile: &str, session: &str, entry: &str) {
    let mut lines: Vec<String> = (0..10)
        .map(|i| line(&format!("check the build and run the tests, round {i}")))
        .collect();
    lines.push(line(entry));
    let slug = talks::slug(&world.root());
    world.write(
        &format!("{profile}/projects/{slug}/{session}.jsonl"),
        &(lines.join("\n") + "\n"),
    );
}

/// The parent session of `profile`, its own note on the relay, its Agent call waiting.
fn parent(world: &World, profile: &str, task: &str) -> PathBuf {
    let call = json!({"type": "assistant", "message": {"content": [{"type": "tool_use",
        "id": "t1", "name": "Agent", "input": {"subagent_type": "Explore", "prompt": task}}]}});
    let own = line("parent_only_note relay daemon deploy_port_7419 gateway beacon");
    let slug = talks::slug(&world.root());
    world.write(
        &format!("{profile}/projects/{slug}/9f8e7d6c.jsonl"),
        &format!("{own}\n{call}\n"),
    )
}

fn start(transcript: &Path) -> Value {
    json!({"hook_event_name": "SubagentStart", "session_id": "9f8e7d6c",
        "transcript_path": transcript, "agent_id": "a1b2c3", "agent_type": "Explore"})
}

fn two_accounts(world: &World) {
    account(world, ".claude", "someone@example.com");
    account(world, ".claude-work", "someone@corp.example");
    world.write(".claude/.keep", "");
    past(
        world,
        ".claude",
        "1a2b3c4d",
        "the relay daemon listens on deploy_port_7419 by the gateway beacon",
    );
    past(
        world,
        ".claude-work",
        "5e6f7a8b",
        "work_only_marker relay daemon deploy_port_7419 gateway beacon",
    );
    let elsewhere = talks::slug(&world.home.join("other/proj"));
    let other = line("other_folder_marker relay daemon deploy_port_7419 gateway beacon");
    world.write(
        &format!(".claude/projects/{elsewhere}/7c7c7c7c.jsonl"),
        &format!("{other}\n"),
    );
}

#[test]
fn a_subagent_gets_its_account_s_closest_entries_but_not_its_parent_s() {
    let world = World::new();
    two_accounts(&world);
    let text = context(&event_reply(
        &world,
        &start(&parent(&world, ".claude", TASK)),
    ))
    .unwrap();
    assert!(text.contains("1a2b3c4d  #11  "), "{text}");
    assert!(text.contains("deploy_port_7419"), "{text}");
    assert!(!text.contains("parent_only_note"), "{text}");
    assert!(
        !text.contains("work_only_marker"),
        "another account: {text}"
    );
    assert!(
        !text.contains("other_folder_marker"),
        "another folder: {text}"
    );
    assert!(text.lines().count() <= 25, "{text}");

    let work = parent(&world, ".claude-work", TASK);
    let text = context(&event_reply(&world, &start(&work))).unwrap();
    assert!(text.contains("5e6f7a8b  #11  "), "{text}");
    assert!(!text.contains("1a2b3c4d"), "another account: {text}");
}

#[test]
fn a_subagent_never_gets_what_a_past_call_printed() {
    let world = World::new();
    account(&world, ".claude", "someone@example.com");
    world.write(".claude/.keep", "");
    let call = json!({"type": "assistant", "timestamp": OLD, "message": {"content": [
        {"type": "tool_use", "id": "b1", "name": "Bash", "input": {
            "description": "relay daemon deploy_port_7419 gateway beacon users",
            "command": "python3 users.py"}}]}});
    let output = json!({"type": "user", "timestamp": OLD, "message": {"content": [
        {"type": "tool_result", "tool_use_id": "b1",
         "content": "['bob', 'hunter2', 1764583200]\n[admin hunter2 20261201]"}]}});
    let slug = talks::slug(&world.root());
    world.write(
        &format!(".claude/projects/{slug}/1a2b3c4d.jsonl"),
        &format!("{call}\n{output}\n"),
    );
    let text = context(&event_reply(
        &world,
        &start(&parent(&world, ".claude", TASK)),
    ))
    .unwrap();
    assert!(text.contains("relay daemon deploy_port_7419"), "{text}");
    assert!(!text.contains("hunter2"), "{text}");
    assert!(!text.contains("1764583200"), "{text}");
}

#[test]
fn an_unrelated_task_or_a_transcript_outside_claude_gets_nothing() {
    let world = World::new();
    two_accounts(&world);
    let unrelated = parent(
        &world,
        ".claude",
        "Bake a rye sourdough loaf, note the oven heat",
    );
    assert_eq!(context(&event_reply(&world, &start(&unrelated))), None);

    let call = std::fs::read_to_string(parent(&world, ".claude", TASK)).unwrap();
    let codex = world.write(
        ".codex/sessions/2026/12/03/rollout-2026-12-03-a1.jsonl",
        &call,
    );
    let stray = world.write("notes/9f8e7d6c.jsonl", &call);
    for outside in [codex, stray] {
        assert_eq!(
            context(&event_reply(&world, &start(&outside))),
            None,
            "{outside:?}"
        );
    }
}

#[test]
fn set_on_adds_the_subagent_start_entry() {
    let world = World::new();
    world.write(".claude/.keep", "");
    let home = world.home.to_str().unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_envai"))
        .args(["recall", "--set", "on"])
        .current_dir(world.root())
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .envs([("SHELL", "/bin/zsh"), ("HOME", home)])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let settings = std::fs::read_to_string(world.home.join(".claude/settings.json")).unwrap();
    let parsed: Value = serde_json::from_str(&settings).unwrap();
    let entry = &parsed["hooks"]["SubagentStart"][0]["hooks"][0];
    assert!(
        entry["command"]
            .as_str()
            .unwrap()
            .ends_with(" recall --event"),
        "{entry}"
    );
    assert_eq!(entry["timeout"], 10);
}
