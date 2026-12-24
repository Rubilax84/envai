//! The searchable entry every transcript format yields, and the one way to
//! build it. `EntryLog` keeps of a tool call and its output what its `View`
//! keeps: for every index, cache, vector and listing only what `call_view`
//! names and git's commit bracket of a call that made a commit; for
//! `--show` alone also a shell call's command and the head of its output.
//! It masks every text before keeping it, so no reader can index, cache,
//! embed or print a call's body, a tool's output or an unmasked line.

use std::collections::HashMap;

use super::bm25::{Bag, WEIGHT_ASSISTANT, WEIGHT_TOOL_INPUT, WEIGHT_USER};
use super::call_view::CallInput;
use super::mask::mask;
pub(super) use super::view::View;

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
/// of a call its `View` reads with that call by id.
#[derive(Default)]
pub(super) struct EntryLog {
    view: View,
    entries: Vec<Entry>,
    reading: HashMap<String, usize>,
}

impl EntryLog {
    /// A log that keeps of each call and its output what `view` keeps.
    pub(super) fn new(view: View) -> Self {
        Self {
            view,
            ..Self::default()
        }
    }

    /// A user or assistant text; blank text is no entry.
    pub(super) fn text(&mut self, time: &str, kind: EntryKind, raw: &str) {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            self.push(time, kind, mask(trimmed));
        }
    }

    /// A tool call, kept as the view reads it; one that keeps nothing is no entry.
    pub(super) fn tool(&mut self, time: &str, name: &str, input: CallInput, call_id: Option<&str>) {
        let kept = self.view.call(name, input);
        if kept.is_empty() {
            return;
        }
        let index = self.push(time, EntryKind::Tool(name.to_owned()), mask(&kept));
        let reads = self.view.reads_output(name, input);
        if let Some(id) = call_id.filter(|_| reads) {
            self.reading.insert(id.to_owned(), index);
        }
    }

    /// A tool's output: only what the view keeps of it, on the entry of the
    /// call it read it for; any other output is dropped unread.
    pub(super) fn result(&mut self, call_id: &str, raw: &str) {
        let Some(&index) = self.reading.get(call_id) else {
            return;
        };
        if let Some(kept) = self.view.output(raw) {
            self.entries[index].text.push_str(&kept);
        }
    }

    /// How many entries are written so far: the last one's number.
    pub(super) fn len(&self) -> usize {
        self.entries.len()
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
pub(crate) fn minute(timestamp: &str) -> String {
    timestamp
        .get(..16)
        .unwrap_or(timestamp)
        .replacen('T', " ", 1)
}

/// `text` masked, then cut to `limit` bytes, and whether the cut took any:
/// a secret cut first could fall under the length its rule masks.
pub(crate) fn masked_cut(text: &str, limit: usize) -> (String, bool) {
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
