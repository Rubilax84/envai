//! Synthetic Codex rollouts for the recall tests.

use std::fs::File;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde_json::json;

use crate::support::World;

pub fn age(path: &Path, minutes_ago: u64) {
    let at = SystemTime::now() - Duration::from_secs(minutes_ago * 60);
    File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(at)
        .unwrap();
}

/// A rollout whose id ends in `tail` (8 hex digits), run in `cwd`.
pub fn write_rollout(world: &World, home_rel: &str, tail: &str, cwd: &Path, text: &str) -> PathBuf {
    let meta = json!({ "timestamp": "2026-12-05T10:00:00Z", "type": "session_meta",
        "payload": { "id": format!("01a24308-8695-7471-b694-ec0b{tail}"), "cwd": cwd } });
    let said = json!({ "timestamp": "2026-12-05T10:01:00Z", "type": "response_item",
        "payload": { "type": "message", "role": "user",
            "content": [{ "type": "input_text", "text": text }] } });
    let name = format!("rollout-2026-12-05T10-00-00-01a24308-8695-7471-b694-ec0b{tail}.jsonl");
    world.write(
        &format!("{home_rel}/sessions/2026/12/05/{name}"),
        &format!("{meta}\n{said}\n"),
    )
}
