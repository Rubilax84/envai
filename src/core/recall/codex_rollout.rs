//! Parses a Codex CLI rollout (`sessions/YYYY/MM/DD/rollout-<time>-<id>.jsonl`)
//! into the same masked entries as a Claude transcript. Each line is
//! `{timestamp, type, payload}`; only `response_item` lines are the
//! conversation: user and assistant messages, and of each tool call what
//! `call_view` keeps. Tool outputs (but git's commit bracket), developer
//! messages, injected context, reasoning (encrypted) and every type not
//! known here are skipped.

use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_json::Value;

use super::address::{Address, SHORT_CHARS};
use super::call_view::CallInput;
use super::entry::{Entry, EntryKind, EntryLog, View, minute};
use super::noise::{is_recall, strip_tags};
use super::shell_view;

const ROLLOUT_PREFIX: &str = "rollout-";
const UUID_CHARS: usize = 36;
/// What Codex wraps around context it adds to a user turn, and around a
/// command the person ran in shell mode (`!`) with what it printed.
const INJECTED_TAGS: &[&str] = &[
    "environment_context",
    "user_instructions",
    "INSTRUCTIONS",
    "turn_aborted",
    "user_shell_command",
];
/// The heading Codex puts before a folder's AGENTS.md in a user turn.
const AGENTS_HEADING: &str = "# AGENTS.md instructions";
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
    read_as(path, View::Indexed)
}

/// `read` as `--show` reads it (`View::Shown`).
pub fn read_shown(path: &Path) -> std::io::Result<Vec<Entry>> {
    read_as(path, View::Shown)
}

fn read_as(path: &Path, view: View) -> std::io::Result<Vec<Entry>> {
    let mut log = EntryLog::new(view);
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
pub(crate) struct MetaPayload {
    pub cwd: Option<PathBuf>,
    pub id: Option<String>,
    pub source: Option<Value>,
    pub originator: Option<String>,
}

impl MetaPayload {
    pub(crate) fn is_a_subagent(&self) -> bool {
        let source = self.source.as_ref();
        source.is_some_and(|s| s == "subagent" || s.get("subagent").is_some())
    }

    /// Begun by `codex exec`, with nobody talking.
    pub(crate) fn is_an_exec(&self) -> bool {
        self.source.as_ref().is_some_and(|s| s == "exec")
            || self.originator.as_deref() == Some("codex_exec")
    }
}

/// The folder the session ran in, from its first line (`session_meta`).
pub fn session_cwd(path: &Path) -> std::io::Result<Option<PathBuf>> {
    let mut first = Vec::new();
    BufReader::new(File::open(path)?).read_until(b'\n', &mut first)?;
    Ok(metadata(&first).and_then(|meta| meta.cwd))
}

pub(crate) fn metadata(first: &[u8]) -> Option<MetaPayload> {
    let meta: MetaLine = serde_json::from_slice(first).ok()?;
    (meta.kind == "session_meta").then_some(meta.payload)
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
            // A JSON-encoded string, decoded; text that is not JSON keeps nothing.
            let Ok(arguments) = serde_json::from_str::<Value>(raw) else {
                return;
            };
            // Recall's own calls are dropped, so their outputs (paired by id) are too.
            if is_recall(&shell_view::command(&arguments)) {
                return;
            }
            let input = CallInput::Fields(&arguments);
            log.tool(&time, name, input, payload["call_id"].as_str());
        }
        Some("custom_tool_call") => {
            let name = payload["name"].as_str().unwrap_or("tool");
            let input = CallInput::Text(payload["input"].as_str().unwrap_or_default());
            log.tool(&time, name, input, payload["call_id"].as_str());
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
            if let Some(text) = user_text(text) {
                log.text(time, kind.clone(), &text);
            }
        } else {
            log.text(time, kind.clone(), text);
        }
    }
}

fn user_text(text: &str) -> Option<String> {
    (!text.trim_start().starts_with(AGENTS_HEADING)).then(|| strip_tags(text, INJECTED_TAGS))
}

pub(crate) fn prompt(event: &Value) -> Option<String> {
    let payload = &event["payload"];
    if event["type"] == "event_msg" && payload["type"] == "user_message" {
        return user_text(payload["message"].as_str()?).filter(|s| !s.trim().is_empty());
    }
    if event["type"] != "response_item" || payload["type"] != "message" || payload["role"] != "user"
    {
        return None;
    }
    payload["content"]
        .as_array()?
        .iter()
        .filter_map(|block| user_text(block["text"].as_str()?))
        .find(|s| !s.trim().is_empty())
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
