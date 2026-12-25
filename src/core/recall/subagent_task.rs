//! The task a Claude Code subagent was just given. `SubagentStart` carries
//! no prompt, and the subagent's own transcript is written only after its
//! start hooks return, so the task is read from the parent's transcript: the
//! one Agent call there that waits for its result and names the started
//! agent's type. Two such calls (agents of one type started together) cannot
//! be told apart, and give no task rather than another agent's.

use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::thread;
use std::time::Duration;

use serde_json::Value;

use crate::core::plain_file;

/// How much of the parent transcript's end is read: an Agent call waiting
/// for its result is among its last lines.
const TAIL_BYTES: u64 = 4 * 1024 * 1024;
const AGENT_TOOLS: [&str; 2] = ["Agent", "Task"];
/// The type of a call that names none.
const DEFAULT_TYPE: &str = "general-purpose";

#[derive(Debug, PartialEq, Eq)]
enum Lookup {
    Found(String),
    Missing,
    Ambiguous,
}

/// The prompt of the waiting Agent call of `agent_type` in `parent`. The
/// transcript is written behind the session, so a call not there yet is
/// looked for once more after `lag`.
pub fn task_of(parent: &Path, agent_type: &str, lag: Duration) -> Option<String> {
    let mut lookup = look(parent, agent_type);
    if lookup == Lookup::Missing {
        thread::sleep(lag);
        lookup = look(parent, agent_type);
    }
    match lookup {
        Lookup::Found(task) => Some(task),
        Lookup::Missing | Lookup::Ambiguous => None,
    }
}

fn look(parent: &Path, agent_type: &str) -> Lookup {
    let Some(tail) = tail(parent, TAIL_BYTES) else {
        return Lookup::Missing;
    };
    let mut waiting = waiting_calls(&tail);
    waiting.retain(|(kind, _)| kind == agent_type);
    match waiting.len() {
        0 => Lookup::Missing,
        1 => Lookup::Found(waiting.remove(0).1),
        _ => Lookup::Ambiguous,
    }
}

/// The last `bytes` of the file, from its first whole line on.
pub(super) fn tail(path: &Path, bytes: u64) -> Option<String> {
    let mut file = plain_file::regular(path).ok()?;
    let length = file.metadata().ok()?.len();
    let start = length.saturating_sub(bytes);
    file.seek(SeekFrom::Start(start)).ok()?;
    let mut raw = Vec::new();
    file.read_to_end(&mut raw).ok()?;
    let from = match start {
        0 => 0,
        _ => raw
            .iter()
            .position(|&b| b == b'\n')
            .map_or(raw.len(), |at| at + 1),
    };
    Some(String::from_utf8_lossy(&raw[from..]).into_owned())
}

/// `(subagent type, prompt)` of every Agent call in `jsonl` with no result yet.
fn waiting_calls(jsonl: &str) -> Vec<(String, String)> {
    let mut calls: HashMap<String, (usize, String, String)> = HashMap::new();
    for line in jsonl.lines() {
        let Ok(event) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let Some(blocks) = event["message"]["content"].as_array() else {
            continue;
        };
        for block in blocks {
            match block["type"].as_str() {
                Some("tool_use") => {
                    if let Some((id, call)) = agent_call(block) {
                        let order = calls.len();
                        calls.insert(id, (order, call.0, call.1));
                    }
                }
                Some("tool_result") => {
                    if let Some(id) = block["tool_use_id"].as_str() {
                        calls.remove(id);
                    }
                }
                _ => {}
            }
        }
    }
    let mut left: Vec<_> = calls.into_values().collect();
    left.sort_by_key(|(order, _, _)| *order);
    left.into_iter()
        .map(|(_, kind, task)| (kind, task))
        .collect()
}

fn agent_call(block: &Value) -> Option<(String, (String, String))> {
    if !AGENT_TOOLS.contains(&block["name"].as_str()?) {
        return None;
    }
    let id = block["id"].as_str()?.to_owned();
    let input = &block["input"];
    let prompt = input["prompt"].as_str().filter(|p| !p.trim().is_empty())?;
    let kind = input["subagent_type"]
        .as_str()
        .filter(|kind| !kind.is_empty())
        .unwrap_or(DEFAULT_TYPE);
    Some((id, (kind.to_owned(), prompt.to_owned())))
}

#[cfg(test)]
mod tests;
