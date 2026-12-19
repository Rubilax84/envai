//! One session as a walled one may read it: the person's turns and the
//! assistant texts that quote nothing from outside, by the rule of what is
//! put before an agent unasked (`excerpt::unasked`). No tool call and no
//! output is in it. Each text stands under a line that says whose it is and
//! is set in from the edge, so no text can pass for such a line.

use crate::core::recall::after_compaction::excerpt;
use crate::core::recall::entry::{Entry, EntryKind};
use crate::core::recall::render;
use crate::core::text::printable_text;

/// The most of one session's copy, as it is written: its heading, and the end
/// of what was said.
const MOST_BYTES: usize = 64 * 1024;
const HEADING: &str = "# ";
const SET_IN: &str = "    ";

/// The copy, its heading what the session was first asked; none where
/// nothing of the session may be told.
pub(super) fn of(entries: &[Entry], tainted: &[usize]) -> Option<String> {
    let told = |entry: &Entry| excerpt::unasked(entry, tainted).map(|text| part(entry, &text));
    let first = entries.iter().find(|entry| entry.kind == EntryKind::User);
    let asked = first.map_or(String::new(), |entry| render::asked(&entry.text));
    let heading = printable_text(&format!("{HEADING}{}\n", excerpt::neutralise(&asked)));
    let mut parts = Vec::new();
    let mut left = MOST_BYTES.saturating_sub(heading.len());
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
    Some(heading + &parts.concat())
}

/// As it is written: what takes the place of a character that commands a
/// terminal is longer than it.
fn part(entry: &Entry, text: &str) -> String {
    let whose = match entry.kind {
        EntryKind::User => "person",
        _ => "assistant",
    };
    let text = excerpt::neutralise(text);
    let lines = text.lines().map(|line| format!("{SET_IN}{line}\n"));
    let lines: String = lines.collect();
    printable_text(&format!(
        "\n[#{} {} {whose}]\n{lines}",
        entry.number, entry.time
    ))
}

/// What the session of this copy was first asked.
pub(super) fn heading(copy: &str) -> Option<&str> {
    copy.lines().next()?.strip_prefix(HEADING)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What was asked first, then `many` long answers, the last of them told
    /// apart.
    fn copy_of(asked: &str, text: &str, many: usize) -> String {
        let said = |number, kind, text: &str| Entry {
            number,
            time: "2026-01-01T00:00".into(),
            kind,
            text: text.into(),
        };
        let mut entries = vec![said(1, EntryKind::User, asked)];
        for number in 0..many {
            let text = format!("{text} end{number}.");
            entries.push(said(number + 2, EntryKind::User, &text));
        }
        of(&entries, &[]).unwrap()
    }

    #[test]
    fn a_copy_is_no_larger_than_it_may_be_its_heading_and_every_letter_counted() {
        let asked = "\u{43f}\u{440}\u{438}\u{432}\u{456}\u{442} ".repeat(60);
        // Cyrillic is two bytes a letter; U+001B is written as three.
        for text in ["\u{436}", "a\u{1b}", "x"] {
            for long in [701, 997, 1303] {
                let copy = copy_of(&asked, &text.repeat(long), 200);
                let lines = long * text.len();
                assert!(copy.len() <= MOST_BYTES, "{} of {text:?}", copy.len());
                assert!(copy.len() + 4 * lines > MOST_BYTES, "{}", copy.len());
                assert!(heading(&copy).is_some_and(|it| !it.is_empty()));
                assert!(copy.contains("end199.") && !copy.contains("end0."));
                assert!(!copy.contains('\u{1b}'));
            }
        }
    }

    #[test]
    fn the_heading_takes_its_own_room_from_what_is_kept() {
        let text = "x".repeat(1000);
        let part = part_len(&text);
        let fits = |asked: &str| {
            let copy = copy_of(asked, &text, 200);
            let heading = copy.lines().next().unwrap().len() + 1;
            assert!(copy.len() <= MOST_BYTES);
            (copy.len() - heading, heading)
        };
        let (kept, heading) = fits("short");
        assert!(MOST_BYTES - heading - kept < part);
        let (kept, heading) = fits(&"\u{436}".repeat(500));
        assert!(heading > 100, "{heading}");
        assert!(MOST_BYTES - heading - kept < part);
    }

    fn part_len(text: &str) -> usize {
        text.len() + 100
    }
}
