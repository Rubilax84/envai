//! One session as a walled one may read it: the person's turns and the
//! assistant texts that quote nothing from outside, by the rule of what is
//! put before an agent unasked (`excerpt::unasked`). No tool call and no
//! output is in it. Each text stands under a line that says whose it is and
//! is set in from the edge, so no text can pass for such a line.

use crate::core::recall::after_compaction::excerpt;
use crate::core::recall::entry::{Entry, EntryKind};
use crate::core::recall::render;
use crate::core::text::printable_text;

/// The most of one session kept, from its end.
const MOST_BYTES: usize = 64 * 1024;
const HEADING: &str = "# ";
const SET_IN: &str = "    ";

/// The copy, its heading what the session was first asked; none where
/// nothing of the session may be told.
pub(super) fn of(entries: &[Entry], tainted: &[usize]) -> Option<String> {
    let told = |entry: &Entry| excerpt::unasked(entry, tainted).map(|text| part(entry, &text));
    let mut parts = Vec::new();
    let mut left = MOST_BYTES;
    for part in entries.iter().rev().filter_map(told) {
        let Some(rest) = left.checked_sub(part.len()) else {
            break;
        };
        left = rest;
        parts.push(part);
    }
    if parts.is_empty() {
        return None;
    }
    parts.reverse();
    let first = entries.iter().find(|entry| entry.kind == EntryKind::User);
    let asked = first.map_or(String::new(), |entry| render::asked(&entry.text));
    let heading = format!("{HEADING}{}\n", excerpt::neutralise(&asked));
    Some(printable_text(&(heading + &parts.concat())))
}

fn part(entry: &Entry, text: &str) -> String {
    let whose = match entry.kind {
        EntryKind::User => "person",
        _ => "assistant",
    };
    let text = excerpt::neutralise(text);
    let lines = text.lines().map(|line| format!("{SET_IN}{line}\n"));
    let lines: String = lines.collect();
    format!("\n[#{} {} {whose}]\n{lines}", entry.number, entry.time)
}

/// What the session of this copy was first asked.
pub(super) fn heading(copy: &str) -> Option<&str> {
    copy.lines().next()?.strip_prefix(HEADING)
}
