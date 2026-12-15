//! The names the last assistant turn worked with, for a prompt that refers
//! to the past without naming it ("go back to that variant"): the paths and
//! identifiers in its text, and the files its tool calls named. Read from
//! the transcript's end only; the words are search terms and never shown.

use std::path::Path;

use serde_json::Value;

use crate::core::recall::bm25::{self, Term};
use crate::core::recall::subagent_task::tail;

/// The end of the transcript read for the last turn: a turn's text and calls
/// are far smaller, and a tool's long output in it is skipped unparsed.
const TAIL_BYTES: u64 = 256 * 1024;
/// The input fields of a tool call that name a file.
const FILE_FIELDS: &[&str] = &["file_path", "notebook_path", "path"];
const TRIM: &[char] = &[
    '.', ',', ';', ':', '(', ')', '[', ']', '{', '}', '"', '\'', '`', '*', '!', '?',
];
const MIN_NAME_CHARS: usize = 3;

/// The terms of the names in the last assistant turn of `transcript`.
pub(super) fn names(transcript: &Path) -> Vec<Term> {
    let Some(jsonl) = tail(transcript, TAIL_BYTES) else {
        return Vec::new();
    };
    bm25::query_terms(&last_turn(&jsonl).join(" "))
}

/// The names of the last assistant turn that wrote any, in order.
fn last_turn(jsonl: &str) -> Vec<String> {
    let (mut current, mut previous) = (Vec::new(), Vec::new());
    for event in jsonl
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
    {
        match event["type"].as_str() {
            Some("user") if is_person(&event) && !current.is_empty() => {
                previous = std::mem::take(&mut current);
            }
            Some("assistant") => current.extend(assistant_names(&event["message"]["content"])),
            _ => {}
        }
    }
    if current.is_empty() {
        previous
    } else {
        current
    }
}

/// Whether a user line is the person's own text, not a tool's output.
fn is_person(event: &Value) -> bool {
    match &event["message"]["content"] {
        Value::String(_) => event["isMeta"] != true,
        Value::Array(blocks) => blocks.iter().any(|block| block["type"] == "text"),
        _ => false,
    }
}

fn assistant_names(content: &Value) -> Vec<String> {
    let Some(blocks) = content.as_array() else {
        return Vec::new();
    };
    let mut names = Vec::new();
    for block in blocks {
        match block["type"].as_str() {
            Some("text") => {
                let text = block["text"].as_str().unwrap_or_default();
                names.extend(text.split_whitespace().filter_map(name_of));
            }
            Some("tool_use") => names.extend(
                FILE_FIELDS
                    .iter()
                    .filter_map(|field| block["input"][field].as_str())
                    .map(str::to_owned),
            ),
            _ => {}
        }
    }
    names
}

/// A word that names something: a path, a file, an identifier, a version.
fn name_of(word: &str) -> Option<String> {
    let word = word.trim_matches(TRIM);
    let shaped = word.contains(['/', '_', '.'])
        || word.contains("::")
        || word.chars().any(|c| c.is_ascii_digit())
        || word.chars().skip(1).any(|c| c.is_ascii_uppercase());
    (shaped && word.chars().count() >= MIN_NAME_CHARS).then(|| word.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn line(value: Value) -> String {
        format!("{value}\n")
    }

    #[test]
    fn names_come_from_the_last_assistant_turn_its_text_and_files() {
        let jsonl = [
            line(json!({"type": "assistant", "message": {"content": [
                {"type": "text", "text": "old_turn_name in old.rs"}]}})),
            line(json!({"type": "user", "message": {"content": "next please"}})),
            line(json!({"type": "assistant", "message": {"content": [
                {"type": "text", "text": "Chose the `SqliteStore` variant, see src/store.rs and v2.3."},
                {"type": "tool_use", "name": "Edit", "input": {"file_path": "/app/src/lib.rs"}}]}})),
            line(json!({"type": "user", "message": {"content": [
                {"type": "tool_result", "tool_use_id": "x", "content": "output_name.rs"}]}})),
        ]
        .concat();
        let names = last_turn(&jsonl);
        assert_eq!(
            names,
            ["SqliteStore", "src/store.rs", "v2.3", "/app/src/lib.rs"]
        );
    }

    #[test]
    fn a_prompt_already_written_leaves_the_turn_before_it() {
        let jsonl = [
            line(json!({"type": "assistant", "message": {"content": [
                {"type": "text", "text": "kept_name here"}]}})),
            line(json!({"type": "user", "message": {"content": "go back to that"}})),
        ]
        .concat();
        assert_eq!(last_turn(&jsonl), ["kept_name"]);
        assert!(last_turn("").is_empty());
    }

    #[test]
    fn plain_words_are_no_names() {
        for word in ["the", "variant", "OK", "a.", "x_"] {
            assert_eq!(name_of(word), None, "{word}");
        }
    }
}
