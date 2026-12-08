//! Parses a Codex CLI rollout (`sessions/YYYY/MM/DD/rollout-<time>-<id>.jsonl`)
//! into the same masked entries as a Claude transcript. Each line is
//! `{timestamp, type, payload}`; only `response_item` lines are the
//! conversation: user and assistant messages, tool calls and their outputs.
//! Developer messages, injected context, reasoning (encrypted) and every
//! type not known here are skipped.

use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_json::Value;

use super::entry::{
    Entry, EntryKind, EntryLog, TOOL_INPUT_INDEX_BYTES, cut_bytes, input_text, minute,
};
use super::noise::{is_recall, strip_tags};
use super::scope::Address;

const ROLLOUT_PREFIX: &str = "rollout-";
const SHORT_CHARS: usize = 8;
const UUID_CHARS: usize = 36;
/// What Codex wraps around context it adds to a user turn.
const INJECTED_TAGS: &[&str] = &[
    "environment_context",
    "user_instructions",
    "INSTRUCTIONS",
    "turn_aborted",
];
/// The heading Codex puts before a folder's AGENTS.md in a user turn.
const AGENTS_HEADING: &str = "# AGENTS.md instructions";
const SHELL_TOOLS: &[&str] = &[
    "shell",
    "shell_command",
    "exec_command",
    "container.exec",
    "local_shell",
];
/// The fields of an output older Codex wrapped as JSON text.
const WRAPPED_KEYS: &[&str] = &["output", "metadata"];

pub fn entries_from_str(jsonl: &str) -> Vec<Entry> {
    let mut log = EntryLog::default();
    for line in jsonl.lines() {
        if let Ok(event) = serde_json::from_str::<Value>(line) {
            item(&mut log, &event);
        }
    }
    log.finish()
}

pub fn read(path: &Path) -> std::io::Result<Vec<Entry>> {
    let mut log = EntryLog::default();
    for line in BufReader::new(File::open(path)?).split(b'\n') {
        if let Ok(event) = serde_json::from_slice::<Value>(&line?) {
            item(&mut log, &event);
        }
    }
    Ok(log.finish())
}

/// `<last 8 of the session id>`: Codex ids are UUIDv7, whose head is a clock
/// shared by every session started in the same minute; the tail is random.
pub fn address_of(path: &Path) -> Option<Address> {
    let stem = path.file_stem()?.to_str()?;
    if !stem.starts_with(ROLLOUT_PREFIX) {
        return None;
    }
    let id_start = stem.len().checked_sub(SHORT_CHARS)?;
    let short = stem.get(id_start..)?;
    short
        .chars()
        .all(|c| c.is_ascii_hexdigit())
        .then(|| Address {
            session: short.to_owned(),
            agent: None,
        })
}

/// The whole session id a rollout is named after: the UUID that ends
/// `rollout-<time>-<id>`.
pub fn session_id(path: &Path) -> Option<&str> {
    let stem = path.file_stem()?.to_str()?;
    if !stem.starts_with(ROLLOUT_PREFIX) {
        return None;
    }
    let id = stem.get(stem.len().checked_sub(UUID_CHARS)?..)?;
    let dashes = [8, 13, 18, 23];
    id.char_indices()
        .all(|(at, c)| match dashes.contains(&at) {
            true => c == '-',
            false => c.is_ascii_hexdigit(),
        })
        .then_some(id)
}

#[derive(Deserialize)]
struct MetaLine {
    #[serde(rename = "type")]
    kind: String,
    payload: MetaPayload,
}

#[derive(Deserialize)]
struct MetaPayload {
    cwd: Option<PathBuf>,
}

/// The folder the session ran in, from its first line (`session_meta`).
pub fn session_cwd(path: &Path) -> Option<PathBuf> {
    let mut first = Vec::new();
    BufReader::new(File::open(path).ok()?)
        .read_until(b'\n', &mut first)
        .ok()?;
    let meta: MetaLine = serde_json::from_slice(&first).ok()?;
    (meta.kind == "session_meta").then_some(meta.payload.cwd)?
}

fn item(log: &mut EntryLog, event: &Value) {
    if event["type"] != "response_item" {
        return;
    }
    let time = minute(event["timestamp"].as_str().unwrap_or_default());
    let payload = &event["payload"];
    match payload["type"].as_str() {
        Some("message") => message(log, &time, payload),
        Some("function_call") => {
            let name = payload["name"].as_str().unwrap_or("tool");
            let raw = payload["arguments"].as_str().unwrap_or_default();
            // A JSON-encoded string: decoded, so `mask` sees `"`, not `\"`.
            let arguments = serde_json::from_str::<Value>(raw).ok();
            let shown = arguments
                .as_ref()
                .map_or_else(|| raw.to_owned(), input_text);
            let indexed = function_indexed(name, arguments.as_ref(), &shown);
            call(log, &time, name, &shown, &indexed, payload);
        }
        Some("custom_tool_call") => {
            let name = payload["name"].as_str().unwrap_or("tool");
            let input = payload["input"].as_str().unwrap_or_default();
            let indexed = cut_bytes(input, TOOL_INPUT_INDEX_BYTES);
            call(log, &time, name, input, indexed, payload);
        }
        Some("function_call_output" | "custom_tool_call_output") => {
            if let Some(id) = payload["call_id"].as_str() {
                log.result(id, &output_text(&payload["output"]));
            }
        }
        _ => {}
    }
}

fn message(log: &mut EntryLog, time: &str, payload: &Value) {
    let kind = match payload["role"].as_str() {
        Some("user") => EntryKind::User,
        Some("assistant") => EntryKind::Assistant,
        _ => return,
    };
    let Some(blocks) = payload["content"].as_array() else {
        return;
    };
    for block in blocks {
        let text = block["text"].as_str().unwrap_or_default();
        if kind == EntryKind::User {
            if text.trim_start().starts_with(AGENTS_HEADING) {
                continue;
            }
            log.text(time, kind.clone(), &strip_tags(text, INJECTED_TAGS));
        } else {
            log.text(time, kind.clone(), text);
        }
    }
}

/// Recall's own calls are dropped, so their outputs (paired by id) are too.
fn call(log: &mut EntryLog, time: &str, name: &str, input: &str, indexed: &str, payload: &Value) {
    if is_recall(indexed) {
        return;
    }
    log.tool(time, name, input, indexed, payload["call_id"].as_str());
}

/// A shell call is weighed by its command line; any other by its input's head.
fn function_indexed(name: &str, arguments: Option<&Value>, shown: &str) -> String {
    if SHELL_TOOLS.contains(&name)
        && let Some(args) = arguments
    {
        let line = args.get("command").or_else(|| args.get("cmd"));
        let command = match line {
            Some(Value::Array(parts)) => parts
                .iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join(" "),
            Some(Value::String(line)) => line.clone(),
            _ => String::new(),
        };
        if let Some(first) = command.lines().next() {
            return format!("command: {first}");
        }
    }
    cut_bytes(shown, TOOL_INPUT_INDEX_BYTES).to_owned()
}

fn output_text(output: &Value) -> String {
    match output {
        Value::String(text) => wrapped_output(text).unwrap_or_else(|| text.clone()),
        Value::Array(blocks) => blocks
            .iter()
            .filter_map(|block| block["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n"),
        Value::Object(fields) => fields
            .get("content")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .unwrap_or_else(|| output.to_string()),
        _ => String::new(),
    }
}

/// Older Codex stored a shell's output as the JSON text
/// `{"output": "...", "metadata": {...}}`: its output, when it is that.
fn wrapped_output(text: &str) -> Option<String> {
    if !text.trim_start().starts_with('{') {
        return None;
    }
    let Value::Object(fields) = serde_json::from_str::<Value>(text).ok()? else {
        return None;
    };
    let only_known = fields
        .keys()
        .all(|key| WRAPPED_KEYS.contains(&key.as_str()));
    let output = fields.get("output")?.as_str()?;
    only_known.then(|| output.to_owned())
}
