//! Parses a Claude Code transcript (`.jsonl`) into searchable, masked entries.
//! Unlike the reference, sidechains are kept (subagent transcripts carry
//! `isSidechain: true`), while compaction summaries, recall self-calls, and
//! system-reminder-only messages are excluded.

use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::Path;

use serde_json::Value;

pub use super::entry::{Entry, EntryKind};
use super::entry::{EntryLog, TOOL_INPUT_INDEX_BYTES, cut_bytes, minute};
use super::noise::{is_recall, strip_tags};

const COMPACT_SUMMARY_KEY: &str = "isCompactSummary";
const INJECTED_TAGS: &[&str] = &[
    "system-reminder",
    "local-command-caveat",
    "command-name",
    "command-message",
    "command-args",
    "local-command-stdout",
    "task-notification",
];

pub fn entries_from_str(jsonl: &str) -> Vec<Entry> {
    let mut reader = Reader::default();
    for line in jsonl.lines() {
        if let Ok(event) = serde_json::from_str::<Value>(line) {
            reader.event(&event);
        }
    }
    reader.log.finish()
}

pub fn read(path: &Path) -> std::io::Result<Vec<Entry>> {
    let mut reader = Reader::default();
    for line in BufReader::new(File::open(path)?).split(b'\n') {
        if let Ok(event) = serde_json::from_slice::<Value>(&line?) {
            reader.event(&event);
        }
    }
    Ok(reader.log.finish())
}

#[derive(Default)]
struct Reader {
    log: EntryLog,
}

impl Reader {
    fn event(&mut self, event: &Value) {
        if event[COMPACT_SUMMARY_KEY] == true {
            return;
        }
        let role = match event["type"].as_str() {
            Some("user") => {
                if event["isMeta"] == true {
                    return;
                }
                EntryKind::User
            }
            Some("assistant") => EntryKind::Assistant,
            _ => return,
        };
        let time = minute(event["timestamp"].as_str().unwrap_or_default());
        match &event["message"]["content"] {
            Value::String(text) => self.push_text(&time, role, text),
            Value::Array(blocks) => {
                for block in blocks {
                    self.block(&time, &role, block);
                }
            }
            _ => {}
        }
    }

    fn block(&mut self, time: &str, role: &EntryKind, block: &Value) {
        match block["type"].as_str() {
            Some("text") => {
                let text = block["text"].as_str().unwrap_or_default();
                self.push_text(time, role.clone(), text);
            }
            Some("tool_use") => {
                if block["input"]["command"].as_str().is_some_and(is_recall) {
                    return;
                }
                let raw_input = input_text(&block["input"]);
                let name = block["name"].as_str().unwrap_or("tool");
                let indexed_raw = if name == "Bash" {
                    bash_indexed_input(&block["input"])
                } else {
                    cut_bytes(&raw_input, TOOL_INPUT_INDEX_BYTES).to_owned()
                };
                self.log
                    .tool(time, name, &raw_input, &indexed_raw, block["id"].as_str());
            }
            Some("tool_result") => {
                if let Some(id) = block["tool_use_id"].as_str() {
                    self.log.result(id, &result_text(&block["content"]));
                }
            }
            _ => {}
        }
    }

    fn push_text(&mut self, time: &str, role: EntryKind, raw: &str) {
        let cleaned = if role == EntryKind::User {
            strip_tags(raw, INJECTED_TAGS)
        } else {
            raw.to_owned()
        };
        self.log.text(time, role, &cleaned);
    }
}

fn bash_indexed_input(input: &Value) -> String {
    let mut lines = Vec::new();
    if let Some(desc) = input["description"]
        .as_str()
        .filter(|s| !s.trim().is_empty())
    {
        lines.push(format!("description: {desc}"));
    }
    if let Some(cmd) = input["command"].as_str()
        && let Some(first) = cmd.lines().next()
        && !first.trim().is_empty()
    {
        lines.push(format!("command: {first}"));
    }
    lines.join("\n")
}

fn input_text(input: &Value) -> String {
    match input {
        Value::Object(fields) => fields
            .iter()
            .map(|(name, value)| match value {
                Value::String(text) => format!("{name}: {text}"),
                other => format!("{name}: {other}"),
            })
            .collect::<Vec<_>>()
            .join("\n"),
        other => other.to_string(),
    }
}

fn result_text(content: &Value) -> String {
    match content {
        Value::String(text) => text.clone(),
        Value::Array(blocks) => blocks
            .iter()
            .map(|block| match block["type"].as_str() {
                Some("text") => block["text"].as_str().unwrap_or_default().to_owned(),
                Some(other) => format!("[{other}]"),
                None => String::new(),
            })
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::recall::bm25::term;

    #[test]
    fn bash_heredoc_body_is_not_indexed_but_first_line_and_description_are() {
        let line = r#"{"type":"assistant","timestamp":"2026-12-03T09:17:00Z","message":{"content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"description":"deploy script","command":"cat <<'EOF' > out.txt\nheredoc_only_token\nEOF"}}]}}"#;
        let entries = entries_from_str(line);
        assert_eq!(entries.len(), 1);
        let bag = entries[0].bag();
        assert!(bag.count(term("deploy")) > 0);
        assert!(bag.count(term("cat")) > 0);
        assert_eq!(bag.count(term("heredoc_only_token")), 0);
    }

    #[test]
    fn tool_result_is_cut_at_2048_bytes() {
        let head = format!("early_marker {}", "a".repeat(2040));
        let tail = "late_marker_past_limit";
        let result = format!("{head}{tail}");
        let call = r#"{"type":"assistant","timestamp":"2026-12-03T09:17:00Z","message":{"content":[{"type":"tool_use","id":"t1","name":"Read","input":{"path":"x"}}]}}"#;
        let res = serde_json::json!({
            "type": "user",
            "timestamp": "2026-12-03T09:17:01Z",
            "message": {"content": [{"type": "tool_result", "tool_use_id": "t1", "content": result}]}
        })
        .to_string();
        let entries = entries_from_str(&format!("{call}\n{res}"));
        assert_eq!(entries.len(), 1);
        let bag = entries[0].bag();
        assert!(bag.count(term("early_marker")) > 0);
        assert_eq!(bag.count(term("late_marker_past_limit")), 0);
    }

    #[test]
    fn skips_recall_calls_compaction_summaries_and_system_reminders() {
        let lines = [
            r#"{"type":"user","isCompactSummary":true,"timestamp":"2026-12-03T09:00:00Z","message":{"content":"compacted summary text"}}"#,
            r#"{"type":"user","timestamp":"2026-12-03T09:01:00Z","message":{"content":"<system-reminder>injected context only</system-reminder>"}}"#,
            r#"{"type":"user","isMeta":true,"timestamp":"2026-12-03T09:02:00Z","message":{"content":"meta injected"}}"#,
            r#"{"type":"assistant","timestamp":"2026-12-03T09:03:00Z","message":{"content":[{"type":"tool_use","id":"r1","name":"Bash","input":{"command":"envai recall migration"}}]}}"#,
            r#"{"type":"user","timestamp":"2026-12-03T09:03:01Z","message":{"content":[{"type":"tool_result","tool_use_id":"r1","content":"recall result output"}]}}"#,
            r#"{"type":"assistant","timestamp":"2026-12-03T09:04:00Z","message":{"content":[{"type":"tool_use","id":"r2","name":"Bash","input":{"command":"codeglance recall foo"}}]}}"#,
            r#"{"type":"user","timestamp":"2026-12-03T09:05:00Z","message":{"content":"<system-reminder>note</system-reminder>\nreal question"}}"#,
        ];
        let entries = entries_from_str(&lines.join("\n"));
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].text, "real question");
        assert_eq!(entries[0].number, 1);
    }

    #[test]
    fn skips_recall_calls_by_tokens_and_keeps_non_recall_commands() {
        let lines = [
            r#"{"type":"assistant","timestamp":"2026-12-03T09:00:00Z","message":{"content":[{"type":"tool_use","id":"r1","name":"Bash","input":{"command":"$E recall \"words\" --limit 3"}}]}}"#,
            r#"{"type":"user","timestamp":"2026-12-03T09:00:01Z","message":{"content":[{"type":"tool_result","tool_use_id":"r1","content":"self match 1"}]}}"#,
            r#"{"type":"assistant","timestamp":"2026-12-03T09:01:00Z","message":{"content":[{"type":"tool_use","id":"r2","name":"Bash","input":{"command":"/some/path/envai recall --show x#1"}}]}}"#,
            r#"{"type":"user","timestamp":"2026-12-03T09:01:01Z","message":{"content":[{"type":"tool_result","tool_use_id":"r2","content":"self match 2"}]}}"#,
            r#"{"type":"assistant","timestamp":"2026-12-03T09:02:00Z","message":{"content":[{"type":"tool_use","id":"r3","name":"Bash","input":{"command":"cd x && ./target/release/envai recall q"}}]}}"#,
            r#"{"type":"user","timestamp":"2026-12-03T09:02:01Z","message":{"content":[{"type":"tool_result","tool_use_id":"r3","content":"self match 3"}]}}"#,
            r#"{"type":"assistant","timestamp":"2026-12-03T09:03:00Z","message":{"content":[{"type":"tool_use","id":"k1","name":"Bash","input":{"command":"grep recall notes.txt"}}]}}"#,
            r#"{"type":"user","timestamp":"2026-12-03T09:03:01Z","message":{"content":[{"type":"tool_result","tool_use_id":"k1","content":"notes match"}]}}"#,
            r#"{"type":"assistant","timestamp":"2026-12-03T09:04:00Z","message":{"content":[{"type":"tool_use","id":"k2","name":"Bash","input":{"command":"echo \"envai is nice\""}}]}}"#,
            r#"{"type":"user","timestamp":"2026-12-03T09:04:01Z","message":{"content":[{"type":"tool_result","tool_use_id":"k2","content":"envai is nice"}]}}"#,
        ];
        let entries = entries_from_str(&lines.join("\n"));
        assert_eq!(entries.len(), 2);
        assert!(entries[0].text.contains("grep recall notes.txt"));
        assert!(entries[0].text.contains("notes match"));
        assert!(entries[1].text.contains("echo \"envai is nice\""));
        assert!(entries[1].text.contains("envai is nice"));
    }

    #[test]
    fn sidechain_entries_are_kept() {
        let line = r#"{"type":"user","isSidechain":true,"timestamp":"2026-12-03T09:10:00Z","message":{"content":"subagent task"}}"#;
        let entries = entries_from_str(line);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].text, "subagent task");
    }
}
