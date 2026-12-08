//! The searchable entry every transcript format yields, and the one way to
//! build it: `EntryLog` masks every text it is given before keeping it, so no
//! reader can index, cache, embed or print an unmasked line.

use std::collections::HashMap;

use serde_json::Value;

use super::bm25::{Bag, WEIGHT_ASSISTANT, WEIGHT_TOOL_INPUT, WEIGHT_TOOL_RESULT, WEIGHT_USER};
use super::mask::{MASKED, mask, names_secret};

const TEXT_INDEX_BYTES: usize = 16 * 1024;
pub(super) const TOOL_INPUT_INDEX_BYTES: usize = 1024;
const TOOL_RESULT_INDEX_BYTES: usize = 2048;
pub(super) const RESULT_MARK: &str = "\n=> ";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EntryKind {
    User,
    Assistant,
    Tool(String),
}

impl EntryKind {
    pub fn label(&self) -> &str {
        match self {
            EntryKind::User => "user",
            EntryKind::Assistant => "assistant",
            EntryKind::Tool(name) => name,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub number: usize,
    pub time: String,
    pub kind: EntryKind,
    /// Masked verbatim text for `--show` and snippet extraction.
    pub text: String,
    indexed_input: Option<String>,
    indexed_result: Option<String>,
}

impl Entry {
    pub fn bag(&self) -> Bag {
        match &self.kind {
            EntryKind::User => {
                Bag::from_weighted(&[(cut_bytes(&self.text, TEXT_INDEX_BYTES), WEIGHT_USER)])
            }
            EntryKind::Assistant => {
                Bag::from_weighted(&[(cut_bytes(&self.text, TEXT_INDEX_BYTES), WEIGHT_ASSISTANT)])
            }
            EntryKind::Tool(_) => Bag::from_weighted(&[
                (
                    self.indexed_input.as_deref().unwrap_or_default(),
                    WEIGHT_TOOL_INPUT,
                ),
                (
                    self.indexed_result.as_deref().unwrap_or_default(),
                    WEIGHT_TOOL_RESULT,
                ),
            ]),
        }
    }
}

/// Collects entries in order, numbering them from 1 and pairing tool results
/// with their calls by id.
#[derive(Default)]
pub(super) struct EntryLog {
    entries: Vec<Entry>,
    calls: HashMap<String, usize>,
}

impl EntryLog {
    /// A user or assistant text; blank text is no entry.
    pub(super) fn text(&mut self, time: &str, kind: EntryKind, raw: &str) {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            self.push(time, kind, mask(trimmed), None);
        }
    }

    /// A tool call: `input` is shown whole, `indexed` is what search weighs.
    pub(super) fn tool(
        &mut self,
        time: &str,
        name: &str,
        input: &str,
        indexed: &str,
        call_id: Option<&str>,
    ) {
        let index = self.push(
            time,
            EntryKind::Tool(name.to_owned()),
            mask(input),
            Some(mask(indexed)),
        );
        if let Some(id) = call_id {
            self.calls.insert(id.to_owned(), index);
        }
    }

    /// A tool's output, kept on its call's entry; one without a known call is dropped.
    pub(super) fn result(&mut self, call_id: &str, raw: &str) {
        let Some(&index) = self.calls.get(call_id) else {
            return;
        };
        let masked_full = mask(raw);
        let masked_indexed = cut_bytes(&masked_full, TOOL_RESULT_INDEX_BYTES).to_owned();
        let entry = &mut self.entries[index];
        entry.text.push_str(RESULT_MARK);
        entry.text.push_str(&masked_full);
        match &mut entry.indexed_result {
            Some(existing) => {
                existing.push('\n');
                existing.push_str(&masked_indexed);
            }
            None => entry.indexed_result = Some(masked_indexed),
        }
    }

    pub(super) fn finish(self) -> Vec<Entry> {
        self.entries
    }

    fn push(
        &mut self,
        time: &str,
        kind: EntryKind,
        text: String,
        indexed_input: Option<String>,
    ) -> usize {
        self.entries.push(Entry {
            number: self.entries.len() + 1,
            time: time.to_owned(),
            kind,
            text,
            indexed_input,
            indexed_result: None,
        });
        self.entries.len() - 1
    }
}

/// `2026-12-03T09:17:00Z` as `2026-12-03 09:17`.
pub(super) fn minute(timestamp: &str) -> String {
    timestamp
        .get(..16)
        .unwrap_or(timestamp)
        .replacen('T', " ", 1)
}

/// A tool's input as lines of `name: value`, a string as itself and a list of
/// strings (a command's words) joined by spaces: JSON quoting would turn
/// every `"` into `\"`, which hides a quoted value from `mask`. A field
/// whose name says secret shows `[masked]` whole: unquoted, `api_key: two
/// words` is the form `mask` reads as code and leaves.
pub(super) fn input_text(input: &Value) -> String {
    match input {
        Value::Object(fields) => fields
            .iter()
            .map(|(name, value)| match names_secret(name) {
                true => format!("{name}: {MASKED}"),
                false => format!("{name}: {}", value_text(value)),
            })
            .collect::<Vec<_>>()
            .join("\n"),
        other => value_text(other),
    }
}

fn value_text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Array(items) if items.iter().all(Value::is_string) => items
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join(" "),
        other => other.to_string(),
    }
}

pub(super) fn cut_bytes(text: &str, limit: usize) -> &str {
    let mut end = text.len().min(limit);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::input_text;

    #[test]
    fn shows_fields_named_for_a_tables_key_and_hides_a_secrets() {
        let input = json!({
            "sort_key": "created_at",
            "primaryKey": "id",
            "cache_key": "users",
            "foreign_key": "org_id",
            "partition_key": "tenant",
            "key_path": "a.b",
            "api_key": "two words",
        });
        assert_eq!(
            input_text(&input),
            "api_key: [masked]\ncache_key: users\nforeign_key: org_id\nkey_path: a.b\n\
             partition_key: tenant\nprimaryKey: id\nsort_key: created_at"
        );
    }
}
