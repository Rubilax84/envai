//! Whether Codex still waits for the person to trust codeglance's entries
//! with /hooks: read from its hooks.json and the state in its config.toml.

mod support;

use std::path::Path;

use envai::core::codeglance::codex_trust::waiting;
use envai::core::codeglance::hooks::CODEX;
use support::*;

const EVENTS: [&str; 4] = [
    "pre_tool_use",
    "session_start",
    "user_prompt_submit",
    "post_tool_use",
];

/// codeglance's entries, after `before` (another program's hook file).
fn ours(world: &World, before: &str) -> std::path::PathBuf {
    let written = CODEX.with(before, "/usr/local/bin/codeglance").unwrap();
    world.write(".codex/hooks.json", &written)
}

fn trusted(file: &Path, events: &[&str], group: usize) -> String {
    events
        .iter()
        .map(|event| {
            format!(
                "[hooks.state.\"{}:{event}:{group}:0\"]\ntrusted_hash = \"sha256:ab\"\n",
                file.display()
            )
        })
        .collect()
}

#[test]
fn nothing_waits_where_codeglance_has_no_entries() {
    let world = World::new();
    let codex = world.home.join(".codex");
    assert!(!waiting(&codex), "no hooks.json");
    world.write(
        ".codex/hooks.json",
        r#"{"hooks":{"PreToolUse":[{"hooks":[{"type":"command","command":"lint"}]}]}}"#,
    );
    assert!(!waiting(&codex), "only another program's");
}

#[test]
fn entries_never_trusted_wait_until_every_one_is() {
    let world = World::new();
    let codex = world.home.join(".codex");
    let file = ours(&world, "{}");
    assert!(waiting(&codex), "no config.toml");
    world.write(".codex/config.toml", "model = \"x\"\n");
    assert!(waiting(&codex), "no state in it");
    world.write(".codex/config.toml", &trusted(&file, &EVENTS[..3], 0));
    assert!(waiting(&codex), "one of four still untrusted");
    world.write(".codex/config.toml", &trusted(&file, &EVENTS, 0));
    assert!(!waiting(&codex), "all four trusted");
}

#[test]
fn a_state_without_a_trusted_hash_or_a_config_it_cannot_read_still_waits() {
    let world = World::new();
    let codex = world.home.join(".codex");
    let file = ours(&world, "{}");
    let no_hash = trusted(&file, &EVENTS, 0).replace("trusted_hash", "seen");
    world.write(".codex/config.toml", &no_hash);
    assert!(waiting(&codex));
    let not_text = trusted(&file, &EVENTS, 0).replace("\"sha256:ab\"", "1");
    world.write(".codex/config.toml", &not_text);
    assert!(waiting(&codex), "a hash that is no text");
    world.write(".codex/config.toml", "[hooks\n");
    assert!(waiting(&codex), "not TOML");
}

#[test]
fn an_entry_is_looked_up_at_its_own_place_in_the_list() {
    let world = World::new();
    let codex = world.home.join(".codex");
    let before = r#"{"hooks":{"PreToolUse":[{"hooks":[{"type":"command","command":"lint"}]}],
        "SessionStart":[{"hooks":[{"type":"command","command":"lint"}]}],
        "UserPromptSubmit":[{"hooks":[{"type":"command","command":"lint"}]}],
        "PostToolUse":[{"hooks":[{"type":"command","command":"lint"}]}]}}"#;
    let file = ours(&world, before);
    world.write(".codex/config.toml", &trusted(&file, &EVENTS, 0));
    assert!(
        waiting(&codex),
        "the other program's entries were trusted, not ours"
    );
    world.write(".codex/config.toml", &trusted(&file, &EVENTS, 1));
    assert!(!waiting(&codex));
}

#[test]
fn a_file_trusted_by_its_real_path_counts() {
    let world = World::new();
    let file = ours(&world, "{}");
    let real = std::fs::canonicalize(&file).unwrap();
    let linked = world.home.join("linked-codex");
    std::os::unix::fs::symlink(world.home.join(".codex"), &linked).unwrap();
    world.write(".codex/config.toml", &trusted(&real, &EVENTS, 0));
    assert!(
        !waiting(&linked),
        "trusted under the path the link leads to"
    );
    world.write(
        ".codex/config.toml",
        &trusted(&linked.join("hooks.json"), &EVENTS, 0),
    );
    assert!(!waiting(&linked), "trusted under the path as written");
}
