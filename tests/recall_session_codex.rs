//! `envai recall --session` for Codex: a hit shows a rollout under the last
//! eight characters of its id, and that address finds the session too; a
//! session not found says how far Codex was searched. Fixtures are synthetic.
#[allow(dead_code)]
mod codex_rollouts;
mod support;

use std::path::Path;
use std::process::{Command, Output, Stdio};

use codex_rollouts::write_rollout;
use envai::core::recall::codex_scope::ROLLOUTS_WALKED;
use serde_json::json;
use support::*;

const CODEX_ID: &str = "01a24308-8695-7471-b694-ec0bcafe0001";

fn run_envai(world: &World, cwd: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_envai"))
        .args(args)
        .current_dir(cwd)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .envs([
            ("SHELL", "/bin/zsh"),
            ("HOME", world.home.to_str().unwrap()),
        ])
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

fn two_codex_sessions() -> (World, std::path::PathBuf) {
    let world = World::new();
    let app = world.root();
    let account = json!({ "oauthAccount": { "emailAddress": "alice@example.com" } });
    world.write(".claude/.keep", "");
    world.write(".claude.json", &account.to_string());
    write_rollout(&world, ".codex", "cafe0001", &app, "first codex words");
    write_rollout(&world, ".codex", "cafe0002", &app, "second codex words");
    (world, app)
}

#[test]
fn the_address_a_codex_hit_shows_finds_its_session() {
    let (world, app) = two_codex_sessions();
    let hits = run_envai(&world, &app, &["recall", "first", "codex", "words"]);
    let hits = String::from_utf8_lossy(&hits.stdout);
    assert!(hits.contains("cafe0001"), "the hit's address: {hits}");
    let out = run_envai(&world, &app, &["recall", "--session", "cafe0001"]);
    let shown = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        shown.starts_with(&format!("session {CODEX_ID} · codex · the last 1 of 1")),
        "{shown}"
    );
    assert!(
        shown.contains("first codex words") && !shown.contains("second"),
        "{shown}"
    );
}

#[test]
fn a_session_not_found_says_only_the_newest_codex_sessions_are_searched() {
    let (world, app) = two_codex_sessions();
    let out = run_envai(&world, &app, &["recall", "--session", "deadbeef"]);
    assert!(!out.status.success());
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("no session deadbeef in this account's transcripts"),
        "{err}"
    );
    assert!(
        err.contains(&format!(
            "only the newest {ROLLOUTS_WALKED} sessions are searched"
        )),
        "{err}"
    );
}
