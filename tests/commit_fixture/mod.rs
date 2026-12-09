//! The fixture `envai recall --commit` is tested on: a maker session, a later
//! mention, look-alikes and another account's session, and the helpers that
//! write and run them. Synthetic only.

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use envai::core::talks;
use serde_json::json;

use crate::codex_rollouts::age;
use crate::support::*;

pub const SECRET: &str = "sk-ant-0123456789abcdef9999";
pub const SHORT: &str = "1a2b3c4";
pub const MAKER: &str = "c0de0001-0000-4000-8000-00000000aaaa";
pub const LATER: &str = "c0de0002-0000-4000-8000-00000000bbbb";
pub const LOOKALIKE: &str = "c0de0003-0000-4000-8000-00000000cccc";
pub const WORK: &str = "c0de0004-0000-4000-8000-00000000dddd";
pub const MENTIONED: &str = "that commit 1a2b3c4 was reverted later";

pub fn run_envai_in(world: &World, cwd: &Path, args: &[&str], path: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_envai"))
        .args(args)
        .current_dir(cwd)
        .env_clear()
        .env("PATH", path)
        .envs([
            ("SHELL", "/bin/zsh"),
            ("HOME", world.home.to_str().unwrap()),
            ("GIT_CONFIG_GLOBAL", "/dev/null"),
            ("GIT_CONFIG_SYSTEM", "/dev/null"),
        ])
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

pub fn run_envai(world: &World, cwd: &Path, args: &[&str]) -> Output {
    run_envai_in(world, cwd, args, "/usr/bin:/bin")
}

pub fn stdout_of(out: &Output) -> String {
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

pub fn stderr_of(out: &Output) -> String {
    assert!(
        !out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
    String::from_utf8_lossy(&out.stderr).into_owned()
}

pub fn write_account(world: &World, profile_rel: &str, email: &str) {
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

pub fn stamp(minute: u32) -> String {
    format!("2026-12-05T09:{minute:02}:00Z")
}

pub fn said(kind: &str, minute: u32, text: &str) -> String {
    match kind {
        "user" => json!({ "type": "user", "timestamp": stamp(minute),
            "message": { "content": text } }),
        _ => json!({ "type": "assistant", "timestamp": stamp(minute),
            "message": { "content": [{ "type": "text", "text": text }] } }),
    }
    .to_string()
}

/// A Bash call and what it printed, as two lines of a transcript.
pub fn ran(minute: u32, id: &str, command: &str, output: &str) -> Vec<String> {
    vec![
        json!({ "type": "assistant", "timestamp": stamp(minute), "message": { "content": [
            { "type": "tool_use", "id": id, "name": "Bash", "input": { "command": command } }
        ] } })
        .to_string(),
        json!({ "type": "user", "timestamp": stamp(minute), "message": { "content": [
            { "type": "tool_result", "tool_use_id": id, "content": output }
        ] } })
        .to_string(),
    ]
}

pub fn write(world: &World, profile_rel: &str, slug: &str, id: &str, lines: &[String]) -> PathBuf {
    let path = world.write(
        &format!("{profile_rel}/projects/{slug}/{id}.jsonl"),
        &(lines.join("\n") + "\n"),
    );
    age(&path, 30);
    path
}

/// The maker (six entries before the commit line, one of them with a secret),
/// a later mention, a session that only holds look-alikes, and another
/// account's session that names the commit.
pub fn fixture() -> (World, PathBuf) {
    let world = World::new();
    let app = world.root();
    write_account(&world, ".claude", "alice@example.com");
    write_account(&world, ".claude-work", "bob@corp.example");
    let slug = talks::slug(&app);
    let mut maker = vec![
        said("user", 1, "step one of the maker"),
        said("user", 2, &format!("why: the cache key {SECRET} leaks")),
        said("assistant", 3, "plan: rotate the key"),
        said("user", 4, "go on"),
        said("assistant", 5, "committing it now"),
    ];
    maker.extend(ran(
        6,
        "toolu_1",
        "git commit -m 'Fix the thing'",
        "hook ok\n[main 1a2b3c4] Fix the thing\n 1 file changed",
    ));
    maker.push(said("assistant", 7, "done after the commit"));
    write(&world, ".claude", &slug, MAKER, &maker);
    write(
        &world,
        ".claude",
        &slug,
        LATER,
        &[said("assistant", 30, MENTIONED)],
    );
    write(
        &world,
        ".claude",
        &slug,
        LOOKALIKE,
        &[
            said("user", 1, "see 1a2b3c5d9 and x1a2b3c4 and 1a2b3c4_more"),
            said("assistant", 2, "and 1a2b3c is six characters"),
        ],
    );
    write(
        &world,
        ".claude-work",
        &slug,
        WORK,
        &[said("user", 1, "work account names 1a2b3c4 too")],
    );
    (world, app)
}

const FIXED_DATE: &str = "2026-12-01T09:00:00Z";

pub fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(["-c", "user.name=T", "-c", "user.email=t@example.com"])
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        // A fixed date makes the hash the same on every run: one with a
        // letter, as recall takes git's commit line only with one.
        .env("GIT_AUTHOR_DATE", FIXED_DATE)
        .env("GIT_COMMITTER_DATE", FIXED_DATE)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}
