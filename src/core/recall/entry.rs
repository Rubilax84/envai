//! The searchable entry every transcript format yields, and the one way to
//! build it. `EntryLog` keeps of a tool call only what `call_view` names and
//! of its output only git's commit bracket, read only when the call ran git
//! to make a commit (`git_call`), and masks every text before keeping it, so
//! no reader can index, cache, embed or print a call's body, a tool's output
//! or an unmasked line.

use std::collections::HashMap;

use super::bm25::{Bag, WEIGHT_ASSISTANT, WEIGHT_TOOL_INPUT, WEIGHT_USER};
use super::call_view::{self, CallInput};
use super::git_call::makes_commit;
use super::git_line::commit_marks;
use super::mask::mask;

const TEXT_INDEX_BYTES: usize = 16 * 1024;
const TOOL_INPUT_INDEX_BYTES: usize = 1024;
/// Between a call and the commit brackets kept of its output; never indexed.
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
            EntryKind::Tool(_) => {
                let call = self.text.split(RESULT_MARK).next().unwrap_or_default();
                Bag::from_weighted(&[(cut_bytes(call, TOOL_INPUT_INDEX_BYTES), WEIGHT_TOOL_INPUT)])
            }
        }
    }
}

/// Collects entries in order, numbering them from 1 and pairing the output
/// of a call that made a commit with that call by id.
#[derive(Default)]
pub(super) struct EntryLog {
    entries: Vec<Entry>,
    committing: HashMap<String, usize>,
}

impl EntryLog {
    /// A user or assistant text; blank text is no entry.
    pub(super) fn text(&mut self, time: &str, kind: EntryKind, raw: &str) {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            self.push(time, kind, mask(trimmed));
        }
    }

    /// A tool call, kept as `call_view` reads it; one that keeps nothing is no entry.
    pub(super) fn tool(&mut self, time: &str, name: &str, input: CallInput, call_id: Option<&str>) {
        let kept = call_view::kept(name, input);
        if kept.is_empty() {
            return;
        }
        let index = self.push(time, EntryKind::Tool(name.to_owned()), mask(&kept));
        let commits = call_view::shell_command(name, input).is_some_and(|c| makes_commit(&c));
        if let Some(id) = call_id.filter(|_| commits) {
            self.committing.insert(id.to_owned(), index);
        }
    }

    /// A tool's output: only git's commit brackets in it are kept, on the
    /// entry of the call that made the commit; any other output is dropped.
    pub(super) fn result(&mut self, call_id: &str, raw: &str) {
        let Some(&index) = self.committing.get(call_id) else {
            return;
        };
        let marks = commit_marks(raw);
        if marks.is_empty() {
            return;
        }
        let entry = &mut self.entries[index];
        entry.text.push_str(RESULT_MARK);
        entry.text.push_str(&mask(&marks));
    }

    pub(super) fn finish(self) -> Vec<Entry> {
        self.entries
    }

    fn push(&mut self, time: &str, kind: EntryKind, text: String) -> usize {
        self.entries.push(Entry {
            number: self.entries.len() + 1,
            time: time.to_owned(),
            kind,
            text,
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

/// `text` masked, then cut to `limit` bytes, and whether the cut took any:
/// a secret cut first could fall under the length its rule masks.
pub(super) fn masked_cut(text: &str, limit: usize) -> (String, bool) {
    let masked = mask(text);
    let kept = cut_bytes(&masked, limit);
    (kept.to_owned(), kept.len() < masked.len())
}

pub(super) fn cut_bytes(text: &str, limit: usize) -> &str {
    let mut end = text.len().min(limit);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}
