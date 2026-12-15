//! Formats recall search hits, snippets, `asked:` lines, and `--show` output.
//! What is printed passes `printable_text` last: a transcript holds what
//! tools printed, and an escape in it (OSC 52 filling the clipboard, a
//! title, a cleared screen) would reach the terminal.

use super::bm25::{Term, term};
use super::commit::Found;
use super::scope::TranscriptRef;
use super::search::SearchOutcome;
use super::session::Session;
use super::show::ShownEntry;
use super::words::words;
use crate::core::text::printable_text;
use crate::core::utc;

const SNIPPET_CHARS: usize = 160;
const ASKED_CHARS: usize = 100;
const LEAD_CHARS: usize = 40;
const SHOW_HINT: &str = "envai recall --show <address>#<n> prints an entry whole.";

pub fn hits(outcome: &SearchOutcome) -> String {
    let mut lines = Vec::new();
    if outcome.hits.is_empty() {
        lines.push(
            "nothing found: try other words (a command, a path, a number, a decision)".to_owned(),
        );
    } else {
        for hit in &outcome.hits {
            lines.push(format!(
                "{}{}  #{}  {}  {}  {}",
                hit.address,
                hit.format.tag(),
                hit.number,
                hit.time,
                hit.kind.label(),
                hit.snippet,
            ));
            if let Some(asked) = &hit.asked {
                lines.push(format!("  asked: {asked}"));
            }
            if hit.more > 0 {
                lines.push(format!("  +{} more in this session", hit.more));
            }
        }
        lines.push(SHOW_HINT.to_owned());
    }
    if outcome.unread > 0 {
        lines.push(format!(
            "{} older sessions not read yet: run again to include them.",
            outcome.unread
        ));
    }
    printable_text(&lines.join("\n"))
}

pub fn shown(entries: &[ShownEntry]) -> String {
    let text = entries
        .iter()
        .map(|item| {
            format!(
                "{}{}  #{}  {}  {}\n{}",
                item.address,
                item.format.tag(),
                item.entry.number,
                item.entry.time,
                item.entry.kind.label(),
                item.entry.text,
            )
        })
        .collect::<Vec<_>>()
        .join("\n\n");
    printable_text(&text)
}

/// `recall --session`: which session, then its latest entries one line
/// each, as hits are shown, with the address `--show` takes.
pub fn listed(session: &Session, entries: &[ShownEntry], total: usize) -> String {
    let mut lines = vec![format!(
        "session {} · {} · the last {} of {total} entries",
        session.id,
        session.project,
        entries.len()
    )];
    lines.extend(entries.iter().map(|item| line(item, &[])));
    if !entries.is_empty() {
        lines.push(SHOW_HINT.to_owned());
    }
    printable_text(&lines.join("\n"))
}

/// `recall --commit`: the entry that made the commit under the entries
/// before it, then the other mentions, one line each.
pub fn committed(hash: &str, found: &Found) -> String {
    let mut lines = Vec::new();
    match &found.made {
        Some(made) => {
            let how = if made.line_seen { "made" } else { "first seen" };
            lines.push(format!(
                "commit {hash} {how} at {}#{} (the entries before it, then it):",
                made.entry.address, made.entry.entry.number
            ));
            lines.extend(
                made.why
                    .iter()
                    .chain(std::iter::once(&made.entry))
                    .map(|item| line(item, &found.terms)),
            );
        }
        None => lines.push(format!("commit {hash}: no entry names it")),
    }
    if !found.mentions.is_empty() {
        lines.push("other mentions, newest first:".to_owned());
        lines.extend(found.mentions.iter().map(|item| line(item, &found.terms)));
    }
    if found.made.is_some() {
        lines.push(SHOW_HINT.to_owned());
    }
    printable_text(&lines.join("\n"))
}

/// `<address>  #<n>  <time>  <kind>  <snippet>`, the line `--show` is read from.
fn line(item: &ShownEntry, terms: &[Term]) -> String {
    format!(
        "{}{}  #{}  {}  {}  {}",
        item.address,
        item.format.tag(),
        item.entry.number,
        item.entry.time,
        item.entry.kind.label(),
        snippet(&item.entry.text, terms),
    )
}

/// The sessions a prefix names, one line each: its whole id, its project
/// and when it was last written.
pub fn candidates(prefix: &str, sessions: &[Session]) -> String {
    let mut lines = vec![format!(
        "{prefix} starts {} session ids; give more of the one you mean:",
        sessions.len()
    )];
    lines.extend(sessions.iter().map(|session| {
        format!(
            "{}  {}  {}",
            session.id,
            session.project,
            utc::written(session.modified)
        )
    }));
    printable_text(&lines.join("\n"))
}

/// The transcripts an address names, one line each: its address as now
/// listed, when it was last written and its file.
pub fn named_by(raw: &str, transcripts: &[&TranscriptRef]) -> String {
    let mut lines = vec![format!(
        "{raw} names {} transcripts; give the address of the one you mean:",
        transcripts.len()
    )];
    lines.extend(transcripts.iter().map(|t| {
        format!(
            "{}{}  {}  {}",
            t.address,
            t.format.tag(),
            utc::written(t.modified),
            t.path.display()
        )
    }));
    printable_text(&lines.join("\n"))
}

/// Single-line snippet of ~160 chars centered around the first query term in `text`.
pub fn snippet(text: &str, query_terms: &[Term]) -> String {
    snippet_of(text, query_terms, SNIPPET_CHARS)
}

/// The same, `width` characters wide.
pub fn snippet_of(text: &str, query_terms: &[Term], width: usize) -> String {
    let flat = collapse_whitespace(text);
    let chars: Vec<(usize, char)> = flat.char_indices().collect();
    if chars.len() <= width {
        return flat;
    }
    let match_char = first_match_char(&flat, query_terms).unwrap_or(0);
    let start_idx = if match_char <= width / 2 {
        0
    } else {
        let desired = match_char.saturating_sub(LEAD_CHARS);
        let max_start = chars.len().saturating_sub(width);
        desired.min(max_start)
    };
    let end_idx = (start_idx + width).min(chars.len());
    let start_byte = chars[start_idx].0;
    let end_byte = if end_idx < chars.len() {
        chars[end_idx].0
    } else {
        flat.len()
    };
    let mut out = String::new();
    if start_idx > 0 {
        out.push('…');
    }
    out.push_str(flat[start_byte..end_byte].trim());
    if end_idx < chars.len() {
        out.push('…');
    }
    out
}

/// Cuts `text` to at most `max_chars` characters, appending `…` when trimmed.
pub fn cut(text: &str, max_chars: usize) -> String {
    match text.char_indices().nth(max_chars) {
        Some((end, _)) => format!("{}…", text[..end].trim_end()),
        None => text.to_owned(),
    }
}

/// Single-line summary of the user question that preceded a tool or assistant hit.
pub fn asked(text: &str) -> String {
    cut(&collapse_whitespace(text), ASKED_CHARS)
}

fn collapse_whitespace(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn first_match_char(flat: &str, query_terms: &[Term]) -> Option<usize> {
    if query_terms.is_empty() {
        return None;
    }
    let mut char_offset = 0;
    let mut byte_pos = 0;
    while byte_pos < flat.len() {
        let rest = &flat[byte_pos..];
        let ws = rest
            .char_indices()
            .find(|&(_, c)| !c.is_whitespace())
            .map_or(rest.len(), |(i, _)| i);
        char_offset += rest[..ws].chars().count();
        byte_pos += ws;
        if byte_pos >= flat.len() {
            break;
        }
        let rest = &flat[byte_pos..];
        let token_len = rest
            .char_indices()
            .find(|&(_, c)| c.is_whitespace())
            .map_or(rest.len(), |(i, _)| i);
        let token = &rest[..token_len];
        if words(token)
            .iter()
            .any(|w| query_terms.binary_search(&term(w)).is_ok())
        {
            return Some(char_offset);
        }
        char_offset += token.chars().count();
        byte_pos += token_len;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::recall::bm25::query_terms;

    #[test]
    fn snippet_windows_around_late_match_with_ellipsis() {
        let text = format!("{} targetword {}", "word ".repeat(50), "tail ".repeat(50));
        let s = snippet(&text, &query_terms("targetword"));
        assert!(s.contains("targetword"));
        assert!(s.starts_with('…'));
        assert!(s.ends_with('…'));
        assert!(!s.contains('\n'));
    }

    #[test]
    fn asked_cuts_long_text_to_single_line() {
        let long = format!("first\nline {}", "x".repeat(120));
        let cut = asked(&long);
        assert!(!cut.contains('\n'));
        assert!(cut.ends_with('…'));
        assert!(cut.chars().count() <= ASKED_CHARS + 1);
    }
}
