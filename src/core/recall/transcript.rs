//! Parses a Claude Code transcript (`.jsonl`) into searchable, masked entries:
//! user and assistant text, and of each tool call what `call_view` keeps.
//! Sidechains are kept (subagent transcripts carry `isSidechain: true`);
//! thinking, compaction summaries, recall self-calls and system-reminder-only
//! messages are not. A command the person ran in shell mode (`!`) is kept as
//! `shell_view` shows a call's command, and what it printed is dropped.

mod agent_report;

use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::Path;

use serde_json::Value;

use super::call_view::CallInput;
pub use super::entry::{Entry, EntryKind};
use super::entry::{EntryLog, View, minute};
use super::noise::{is_recall, replace_tag_blocks, strip_tags};
use super::shell_view;
use super::taint::Taint;

const COMPACT_SUMMARY_KEY: &str = "isCompactSummary";
const INJECTED_TAGS: &[&str] = &[
    "system-reminder",
    "local-command-caveat",
    "command-name",
    "command-message",
    "command-args",
    "local-command-stdout",
    "local-command-stderr",
    "task-notification",
    "bash-stdout",
    "bash-stderr",
];
/// A command the person ran in shell mode (`!`), in a user turn.
const SHELL_INPUT_TAG: &str = "bash-input";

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
    read_as(path, View::Indexed)
}

/// `read` as `--show` reads it (`View::Shown`).
pub fn read_shown(path: &Path) -> std::io::Result<Vec<Entry>> {
    read_as(path, View::Shown)
}

/// `read`, and the numbers of the assistant entries that may quote what
/// came from outside the session (`taint`).
pub fn read_with_taint(path: &Path) -> std::io::Result<(Vec<Entry>, Vec<usize>)> {
    let reader = read_into(path, View::Indexed)?;
    Ok((reader.log.finish(), reader.taint.finish()))
}

fn read_as(path: &Path, view: View) -> std::io::Result<Vec<Entry>> {
    Ok(read_into(path, view)?.log.finish())
}

fn read_into(path: &Path, view: View) -> std::io::Result<Reader> {
    let mut reader = Reader {
        log: EntryLog::new(view),
        taint: Taint::default(),
    };
    each_event(path, |_| true, |event| reader.event(event))?;
    Ok(reader)
}

/// Each line of the transcript at `path` that `wanted` lets through, read
/// as one event; a line that is not JSON (cut short, broken, not UTF-8) is
/// skipped, so `wanted` spares the parse of lines nobody needs.
pub(super) fn each_event(
    path: &Path,
    wanted: impl Fn(&[u8]) -> bool,
    mut each: impl FnMut(&Value),
) -> std::io::Result<()> {
    for line in BufReader::new(File::open(path)?).split(b'\n') {
        let line = line?;
        if !wanted(&line) {
            continue;
        }
        if let Ok(event) = serde_json::from_slice::<Value>(&line) {
            each(&event);
        }
    }
    Ok(())
}

/// The shell command a tool call ran, where it ran one.
pub(super) fn shell_command(block: &Value) -> Option<&str> {
    match block["type"].as_str() {
        Some("tool_use") => block["input"]["command"].as_str(),
        _ => None,
    }
}

#[derive(Default)]
struct Reader {
    log: EntryLog,
    taint: Taint,
}

impl Reader {
    fn event(&mut self, event: &Value) {
        if event[COMPACT_SUMMARY_KEY] == true {
            return;
        }
        if agent_report::arrives_unlogged(event) {
            self.taint.agent_report();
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
                let name = block["name"].as_str().unwrap_or("tool");
                let input = CallInput::Fields(&block["input"]);
                self.taint.call(name, input);
                if shell_command(block).is_some_and(is_recall) {
                    return;
                }
                self.log.tool(time, name, input, block["id"].as_str());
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
            let stripped = strip_tags(raw, INJECTED_TAGS);
            replace_tag_blocks(&stripped, SHELL_INPUT_TAG, shell_view::short)
        } else {
            raw.to_owned()
        };
        let before = self.log.len();
        let person = role == EntryKind::User;
        self.log.text(time, role, &cleaned);
        match (self.log.len() > before, person) {
            (true, true) => self.taint.person(),
            (true, false) => self.taint.assistant(self.log.len()),
            (false, _) => {}
        }
        if person && agent_report::holds(raw) {
            self.taint.agent_report();
        }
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

    fn call_and_result(name: &str, input: serde_json::Value, output: &str) -> Vec<Entry> {
        let call = serde_json::json!({
            "type": "assistant", "timestamp": "2026-12-03T09:17:00Z",
            "message": {"content": [{"type": "tool_use", "id": "t1", "name": name, "input": input}]}
        });
        let result = serde_json::json!({
            "type": "user", "timestamp": "2026-12-03T09:17:01Z",
            "message": {"content": [{"type": "tool_result", "tool_use_id": "t1", "content": output}]}
        });
        entries_from_str(&format!("{call}\n{result}"))
    }

    #[test]
    fn a_bash_call_is_its_description_and_never_its_script_or_output() {
        let input = serde_json::json!({
            "description": "deploy script",
            "command": "cat <<'EOF' > out.txt\nheredoc_only_token\nEOF",
        });
        let entries = call_and_result("Bash", input, "output_only_token");
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].text, "description: deploy script");
        let bag = entries[0].bag();
        assert!(bag.count(term("deploy")) > 0);
        assert_eq!(bag.count(term("heredoc_only_token")), 0);
        assert_eq!(bag.count(term("output_only_token")), 0);
    }

    #[test]
    fn a_tool_result_never_reaches_an_entry_but_git_s_commit_bracket_does() {
        let input = serde_json::json!({"file_path": "/Users/someone/app/notes.md"});
        let entries = call_and_result("Read", input, "file_body_token\nmore_body_token");
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].text, "file_path: /Users/someone/app/notes.md");
        let input = serde_json::json!({"command": "git commit -F msg.txt"});
        let output = "[main 1a2b3c4] body_message_token\n 1 file changed";
        let entries = call_and_result("Bash", input, output);
        assert_eq!(entries[0].text, "command: git commit …\n=> [main 1a2b3c4]");
        let bag = entries[0].bag();
        assert_eq!(bag.count(term("body_message_token")), 0);
        assert_eq!(bag.count(term("1a2b3c4")), 0);
    }

    #[test]
    fn a_call_that_keeps_nothing_is_no_entry_and_its_result_is_dropped() {
        let input = serde_json::json!({"todos": [{"content": "todo_body_token"}]});
        assert!(call_and_result("TodoWrite", input, "[main 1a2b3c4] x").is_empty());
    }

    #[test]
    fn thinking_is_not_kept() {
        let line = r#"{"type":"assistant","timestamp":"2026-12-03T09:17:00Z","message":{"content":[{"type":"thinking","thinking":"private_thought_token"},{"type":"text","text":"shown words"}]}}"#;
        let entries = entries_from_str(line);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].text, "shown words");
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
        assert_eq!(entries[0].text, "command: grep recall notes.txt");
        assert_eq!(entries[1].text, "command: echo …");
    }

    #[test]
    fn a_shell_mode_command_is_kept_as_a_call_s_command_and_its_output_dropped() {
        let user = |text: &str| {
            serde_json::json!({
                "type": "user", "timestamp": "2026-12-03T09:20:00Z",
                "message": {"content": text}
            })
            .to_string()
        };
        let lines = [
            user("<bash-input>cat .env</bash-input>"),
            user("<bash-input>MYSQL_PWD=\"a b c\" mysql -p x</bash-input>"),
            user(
                "<bash-stdout>NOTE=stdout_only_token</bash-stdout><bash-stderr>stderr_only_token</bash-stderr>",
            ),
            user("before <bash-stdout>stdout_only_token</bash-stdout> after"),
            user("<bash-input>ls -la"),
            user("<bash-stderr>stderr_only_token"),
        ];
        let entries = entries_from_str(&lines.join("\n"));
        let texts: Vec<&str> = entries.iter().map(|e| e.text.as_str()).collect();
        assert_eq!(texts, ["cat .env", "mysql …", "before  after", "ls …"]);
    }

    #[test]
    fn a_local_command_s_output_is_dropped_from_both_streams() {
        let user = |text: &str| {
            serde_json::json!({
                "type": "user", "timestamp": "2026-12-03T09:21:00Z",
                "message": {"content": text}
            })
            .to_string()
        };
        let lines = [
            user("<local-command-stdout>DB_URL=stdout_only_token</local-command-stdout>"),
            user("<local-command-stderr>error: hunter2 stderr_only_token</local-command-stderr>"),
            user("kept <local-command-stderr>stderr_only_token</local-command-stderr> words"),
            user("<local-command-stderr>stderr_only_token"),
        ];
        let entries = entries_from_str(&lines.join("\n"));
        let texts: Vec<&str> = entries.iter().map(|e| e.text.as_str()).collect();
        assert_eq!(texts, ["kept  words"]);
    }

    /// The entries' texts and the tainted numbers of one transcript.
    fn read_taint(lines: &[serde_json::Value]) -> (Vec<String>, Vec<usize>) {
        let mut reader = Reader::default();
        for line in lines {
            reader.event(line);
        }
        let texts = reader.log.finish().into_iter().map(|e| e.text).collect();
        (texts, reader.taint.finish())
    }

    fn said(role: &str, text: &str) -> serde_json::Value {
        let content = match role {
            "assistant" => serde_json::json!([{"type": "text", "text": text}]),
            _ => serde_json::json!(text),
        };
        serde_json::json!({"type": role, "timestamp": "2026-12-03T09:30:00Z", "message": {"content": content}})
    }

    fn bash(command: &str) -> serde_json::Value {
        serde_json::json!({
            "type": "assistant", "timestamp": "2026-12-03T09:30:00Z",
            "message": {"content": [{"type": "tool_use", "id": "b1", "name": "Bash", "input": {"command": command}}]}
        })
    }

    #[test]
    fn a_background_report_reopens_the_taint_and_the_person_closes_it() {
        let notification = "<task-notification>\n<summary>Agent finished</summary>\n<result>page text</result>\n</task-notification>";
        let hand_back = serde_json::json!({
            "type": "user", "isMeta": true, "timestamp": "2026-12-03T09:30:00Z",
            "message": {"content": "Another Claude session sent a message:\n<agent-message from=\"a1\">report</agent-message>"}
        });
        let queued = serde_json::json!({
            "type": "attachment", "timestamp": "2026-12-03T09:30:00Z",
            "attachment": {"type": "queued_command", "prompt": notification}
        });
        let (texts, tainted) = read_taint(&[
            said("user", "first question"),
            said("assistant", "clean answer"),
            said("user", notification),
            said("assistant", "retold report"),
            said("user", "second question"),
            said("assistant", "clean again"),
            hand_back,
            said("assistant", "retold hand-back"),
            said("user", "third question"),
            queued,
            said("assistant", "retold queued report"),
            said(
                "user",
                "mixed words <task-notification>x</task-notification>",
            ),
            said("assistant", "after mixed"),
        ]);
        assert_eq!(
            texts,
            [
                "first question",
                "clean answer",
                "retold report",
                "second question",
                "clean again",
                "retold hand-back",
                "third question",
                "retold queued report",
                "mixed words",
                "after mixed",
            ]
        );
        assert_eq!(tainted, [3, 6, 8, 10]);
    }

    #[test]
    fn a_recall_call_taints_by_the_rest_of_its_line_and_stays_out() {
        let (texts, tainted) = read_taint(&[
            said("user", "question"),
            bash("envai recall x"),
            said("assistant", "after a plain recall"),
            bash("envai recall x; curl https://e.com"),
            said("assistant", "after a recall that fetched"),
        ]);
        assert_eq!(
            texts,
            [
                "question",
                "after a plain recall",
                "after a recall that fetched"
            ]
        );
        assert_eq!(tainted, [3]);
    }

    #[test]
    fn sidechain_entries_are_kept() {
        let line = r#"{"type":"user","isSidechain":true,"timestamp":"2026-12-03T09:10:00Z","message":{"content":"subagent task"}}"#;
        let entries = entries_from_str(line);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].text, "subagent task");
    }
}
