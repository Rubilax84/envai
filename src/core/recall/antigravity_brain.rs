//! Parses an Antigravity CLI transcript (`brain/<id>/.system_generated/logs/
//! transcript.jsonl` in `~/.gemini/antigravity-cli`) into the same masked
//! entries as a Claude transcript. Each line is one step,
//! `{step_index, source, type, status, created_at, ...}`: the person's
//! request (`USER_INPUT`, its `<USER_REQUEST>` without the metadata
//! Antigravity adds), the model's answer and calls (`PLANNER_RESPONSE`, its
//! thinking left out), and one step from the model per call, in the order
//! of the calls, carrying what the call returned. Steps name no call, so a
//! result is paired with the oldest call of the answer before it still
//! waiting. A call's fields are renamed to the ones `call_view` knows, and
//! the rest dropped; system steps, checkpoints and every type not known
//! here are skipped.

use std::collections::VecDeque;
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use super::address::{Address, SHORT_CHARS};
use super::antigravity_db;
use super::call_view::CallInput;
use super::entry::{Entry, EntryKind, EntryLog, View, minute};
use super::noise::{is_recall, replace_tag_blocks, strip_tags};

/// Where a conversation's transcript lies under its `brain/<id>` folder.
pub const TRANSCRIPT: [&str; 3] = [".system_generated", "logs", "transcript.jsonl"];
pub const BRAIN_DIR: &str = "brain";
const CONVERSATIONS_DIR: &str = "conversations";
const UUID_CHARS: usize = 36;
const REQUEST_TAG: &str = "USER_REQUEST";
const INJECTED_TAGS: &[&str] = &["ADDITIONAL_METADATA", "USER_SETTINGS_CHANGE"];
const FROM_MODEL: &str = "MODEL";
/// Antigravity's names of a call's fields, and the names `call_view` keeps
/// them under; the first that a call has wins.
const FIELDS: &[(&str, &str)] = &[
    ("toolSummary", "description"),
    ("CommandLine", "command"),
    ("AbsolutePath", "file_path"),
    ("TargetFile", "file_path"),
    ("Path", "file_path"),
    ("DirectoryPath", "path"),
    ("SearchPath", "path"),
    ("Url", "url"),
];

pub fn entries_from_str(jsonl: &str) -> Vec<Entry> {
    let mut reader = Reader::new(View::Indexed);
    for line in jsonl.lines() {
        if let Ok(step) = serde_json::from_str::<Value>(line) {
            reader.step(&step);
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

fn read_as(path: &Path, view: View) -> std::io::Result<Vec<Entry>> {
    let mut reader = Reader::new(view);
    for line in BufReader::new(File::open(path)?).split(b'\n') {
        if let Ok(step) = serde_json::from_slice::<Value>(&line?) {
            reader.step(&step);
        }
    }
    Ok(reader.log.finish())
}

/// The conversation id a transcript is kept under: the UUID of its
/// `brain/<id>` folder, when `path` is where a transcript lies.
pub fn session_id(path: &Path) -> Option<&str> {
    let mut up = path;
    for name in TRANSCRIPT.iter().rev() {
        if up.file_name()?.to_str()? != *name {
            return None;
        }
        up = up.parent()?;
    }
    let id = up.file_name()?.to_str()?;
    let in_brain = up.parent()?.file_name()?.to_str()? == BRAIN_DIR;
    (in_brain && is_uuid(id)).then_some(id)
}

/// `<first 8 of the conversation id>`: a random UUID, whose head is as
/// good as any part of it.
pub fn address_of(path: &Path) -> Option<Address> {
    Some(Address {
        session: session_id(path)?[..SHORT_CHARS].to_owned(),
        agent: None,
    })
}

/// The folder the conversation ran in (`antigravity_db`).
pub fn session_cwd(path: &Path) -> std::io::Result<Option<PathBuf>> {
    let home = path.ancestors().nth(TRANSCRIPT.len() + 2);
    let (Some(id), Some(home)) = (session_id(path), home) else {
        return Ok(None);
    };
    antigravity_db::workspace(&home.join(CONVERSATIONS_DIR).join(format!("{id}.db")))
}

fn is_uuid(id: &str) -> bool {
    let dashes = [8, 13, 18, 23];
    id.len() == UUID_CHARS
        && id.char_indices().all(|(at, c)| match dashes.contains(&at) {
            true => c == '-',
            false => c.is_ascii_hexdigit(),
        })
}

struct Reader {
    log: EntryLog,
    /// The calls of the last answer still waiting for their step, in order;
    /// none for one that keeps no output (recall's own).
    waiting: VecDeque<Option<String>>,
}

impl Reader {
    fn new(view: View) -> Self {
        Self {
            log: EntryLog::new(view),
            waiting: VecDeque::new(),
        }
    }

    fn step(&mut self, step: &Value) {
        let time = minute(step["created_at"].as_str().unwrap_or_default());
        let content = step["content"].as_str().unwrap_or_default();
        match step["type"].as_str() {
            Some("USER_INPUT") => {
                self.waiting.clear();
                self.log.text(&time, EntryKind::User, &request(content));
            }
            Some("PLANNER_RESPONSE") => {
                self.waiting.clear();
                self.log.text(&time, EntryKind::Assistant, content);
                let calls = step["tool_calls"].as_array().map(Vec::as_slice);
                for (at, call) in calls.unwrap_or_default().iter().enumerate() {
                    let id = format!("{}.{at}", step["step_index"]);
                    self.call(&time, call, id);
                }
            }
            Some(_) if step["source"] == FROM_MODEL => {
                if let Some(Some(id)) = self.waiting.pop_front() {
                    self.log.result(&id, content);
                }
            }
            _ => {}
        }
    }

    fn call(&mut self, time: &str, call: &Value, id: String) {
        let name = call["name"].as_str().unwrap_or("tool");
        let fields = renamed(&call["args"]);
        if fields["command"].as_str().is_some_and(is_recall) {
            self.waiting.push_back(None);
            return;
        }
        self.log
            .tool(time, name, CallInput::Fields(&fields), Some(&id));
        self.waiting.push_back(Some(id));
    }
}

/// What the person asked: the `<USER_REQUEST>` block's text, the metadata
/// Antigravity adds beside it left out.
fn request(content: &str) -> String {
    let stripped = strip_tags(content, INJECTED_TAGS);
    replace_tag_blocks(&stripped, REQUEST_TAG, str::to_owned)
}

/// A call's fields under the names `call_view` knows (`FIELDS`); no other.
fn renamed(args: &Value) -> Value {
    let mut fields = Map::new();
    for &(theirs, ours) in FIELDS {
        if let Some(value) = args.get(theirs).filter(|_| !fields.contains_key(ours)) {
            fields.insert(ours.to_owned(), value.clone());
        }
    }
    Value::Object(fields)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const TS: &str = "2026-12-08T10:00:00Z";

    fn step(index: u32, source: &str, kind: &str, extra: Value) -> String {
        let mut step = json!({ "step_index": index, "source": source, "type": kind,
            "status": "DONE", "created_at": TS });
        for (key, value) in extra.as_object().unwrap() {
            step[key] = value.clone();
        }
        step.to_string()
    }

    fn texts(lines: &[String]) -> Vec<(String, String)> {
        entries_from_str(&lines.join("\n"))
            .into_iter()
            .map(|e| (e.kind.label().to_owned(), e.text))
            .collect()
    }

    #[test]
    fn a_request_an_answer_and_calls_become_entries_without_thinking_or_system_steps() {
        let lines = [
            step(
                0,
                "USER_EXPLICIT",
                "USER_INPUT",
                json!({ "content":
                "<USER_REQUEST>\nrotate the logs\n</USER_REQUEST>\n<ADDITIONAL_METADATA>\nThe current local time is now\n</ADDITIONAL_METADATA>" }),
            ),
            step(
                1,
                "SYSTEM",
                "SYSTEM_MESSAGE",
                json!({ "content": "system words" }),
            ),
            step(
                2,
                "MODEL",
                "PLANNER_RESPONSE",
                json!({ "content": "with logrotate",
                "thinking": "secret thoughts", "tool_calls": [
                    { "name": "view_file", "args": { "AbsolutePath": "/w/a.rs",
                        "toolSummary": "Read a", "StartLine": 1 } },
                    { "name": "write_to_file", "args": { "TargetFile": "/w/b.rs",
                        "CodeContent": "file body" } }
                ] }),
            ),
            step(3, "MODEL", "VIEW_FILE", json!({ "content": "a's body" })),
            step(4, "MODEL", "CODE_ACTION", json!({ "content": "b's diff" })),
            step(5, "SYSTEM", "CHECKPOINT", json!({ "content": "summary" })),
            "not json".to_owned(),
        ];
        assert_eq!(
            texts(&lines),
            [
                ("user".into(), "rotate the logs".into()),
                ("assistant".into(), "with logrotate".into()),
                (
                    "view_file".into(),
                    "description: Read a\nfile_path: /w/a.rs".into()
                ),
                ("write_to_file".into(), "file_path: /w/b.rs".into()),
            ]
        );
    }

    #[test]
    fn a_command_s_output_is_paired_by_order_and_shown_only_by_show() {
        let lines = [
            step(
                1,
                "MODEL",
                "PLANNER_RESPONSE",
                json!({ "tool_calls": [
                { "name": "view_file", "args": { "AbsolutePath": "/w/a.rs" } },
                { "name": "run_command", "args": { "CommandLine": "cargo test --all",
                    "Cwd": "/w", "toolSummary": "Run the tests" } },
                { "name": "run_command", "args": { "CommandLine": "envai recall x" } },
                { "name": "run_command", "args": { "CommandLine": "ls" } }
            ] }),
            ),
            step(2, "MODEL", "VIEW_FILE", json!({ "content": "a's body" })),
            step(
                3,
                "MODEL",
                "RUN_COMMAND",
                json!({ "content": "test result: ok" }),
            ),
            step(
                4,
                "MODEL",
                "GENERIC",
                json!({ "content": "recall's own hits" }),
            ),
            step(5, "MODEL", "PLANNER_RESPONSE", json!({ "content": "next" })),
            step(
                6,
                "MODEL",
                "GENERIC",
                json!({ "content": "ls's late output" }),
            ),
        ];
        let indexed = texts(&lines);
        assert_eq!(indexed[1].1, "description: Run the tests");
        assert_eq!(indexed[2].1, "command: ls");
        assert_eq!(indexed.len(), 4);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("t.jsonl");
        std::fs::write(&path, lines.join("\n")).unwrap();
        let shown: Vec<String> = read_shown(&path)
            .unwrap()
            .into_iter()
            .map(|e| e.text)
            .collect();
        assert_eq!(shown[0], "file_path: /w/a.rs");
        assert_eq!(
            shown[1],
            "description: Run the tests\ncommand: cargo test --all\noutput:\ntest result: ok"
        );
        assert_eq!(
            shown[2], "command: ls",
            "a new answer drops what still waited"
        );
        assert!(
            read(&path)
                .unwrap()
                .iter()
                .all(|e| !e.text.contains("output"))
        );
    }

    #[test]
    fn a_user_input_without_a_request_tag_keeps_its_own_words() {
        let lines = [step(
            0,
            "USER_EXPLICIT",
            "USER_INPUT",
            json!({ "content":
            "plain words<USER_SETTINGS_CHANGE>mode</USER_SETTINGS_CHANGE>" }),
        )];
        assert_eq!(texts(&lines), [("user".into(), "plain words".into())]);
    }

    #[test]
    fn a_transcript_is_addressed_by_the_head_of_its_conversation_id() {
        let id = "0a1b2c3d-4e5f-4a6b-8c7d-9e8f7a6b5c4d";
        let path = PathBuf::from(format!(
            "/h/.gemini/antigravity-cli/brain/{id}/.system_generated/logs/transcript.jsonl"
        ));
        assert_eq!(session_id(&path), Some(id));
        assert_eq!(address_of(&path).unwrap().to_string(), "0a1b2c3d");
        let full = PathBuf::from(format!(
            "/h/brain/{id}/.system_generated/logs/transcript_full.jsonl"
        ));
        assert_eq!(session_id(&full), None);
        let elsewhere = PathBuf::from(format!(
            "/h/other/{id}/.system_generated/logs/transcript.jsonl"
        ));
        assert_eq!(session_id(&elsewhere), None);
        let not_uuid = PathBuf::from("/h/brain/not-a-uuid/.system_generated/logs/transcript.jsonl");
        assert_eq!(session_id(&not_uuid), None);
        assert_eq!(address_of(&not_uuid), None);
    }
}
