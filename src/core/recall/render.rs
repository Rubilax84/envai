//! Formats recall search hits, snippets, `asked:` lines, and `--show` output.
//! What is printed passes `printable_text` last: a transcript holds what
//! tools printed, and an escape in it (OSC 52 filling the clipboard, a
//! title, a cleared screen) would reach the terminal.

use super::bm25::Term;
use super::commit::Found;
use super::format::Format;
use super::load::Unread;
use super::scope::TranscriptRef;
use super::search::SearchOutcome;
use super::session::Session;
use super::show::ShownEntry;
use crate::core::text::printable_text;
use crate::core::utc;
pub use snippet::{compact_snippet, snippet, snippet_of};

mod snippet;

const ASKED_CHARS: usize = 100;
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
    lines.extend(left_out(outcome.unread));
    printable_text(&lines.join("\n"))
}

/// What the search went without, a line for each reason.
fn left_out(unread: Unread) -> Vec<String> {
    let mut lines = Vec::new();
    if unread.later > 0 {
        lines.push(format!(
            "{} older sessions not read yet: run again to include them.",
            unread.later
        ));
    }
    match unread.failed {
        0 => {}
        1 => lines.push("1 session could not be read and is left out.".to_owned()),
        many => lines.push(format!(
            "{many} sessions could not be read and are left out."
        )),
    }
    lines
}

fn compact_day(time: &str) -> &str {
    let day = time
        .split_once(char::is_whitespace)
        .map_or(time, |(day, _)| day);
    if day.len() == 10
        && day.bytes().enumerate().all(|(i, b)| match i {
            4 | 7 => b == b'-',
            _ => b.is_ascii_digit(),
        })
    {
        day
    } else {
        "?"
    }
}

/// Compact search results: one line per hit (`<address>#<n> <agent> <YYYY-MM-DD> <role> | <snippet>`),
/// no `asked:`, `+N more`, or hint lines, preserving empty and unread notices.
pub fn hits_compact(outcome: &SearchOutcome) -> String {
    let mut lines = Vec::new();
    if outcome.hits.is_empty() {
        lines.push(
            "nothing found: try other words (a command, a path, a number, a decision)".to_owned(),
        );
    } else {
        for hit in &outcome.hits {
            lines.push(format!(
                "{}#{} {} {} {} | {}",
                hit.address,
                hit.number,
                match hit.format {
                    Format::Claude => "claude",
                    Format::Codex => "codex",
                    Format::Antigravity => "agy",
                },
                compact_day(&hit.time),
                collapse_whitespace(hit.kind.label()),
                hit.snippet,
            ));
        }
    }
    lines.extend(left_out(outcome.unread));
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asked_cuts_long_text_to_single_line() {
        let long = format!("first\nline {}", "x".repeat(120));
        let cut = asked(&long);
        assert!(!cut.contains('\n'));
        assert!(cut.ends_with('…'));
        assert!(cut.chars().count() <= ASKED_CHARS + 1);
    }

    #[test]
    fn compact_day_checks_shape_and_boundary() {
        assert_eq!(compact_day("2026-12-03"), "2026-12-03");
        assert_eq!(compact_day("2026-12-03\tmore"), "2026-12-03");
        for bad in [
            "",
            "2026-12-3",
            "2026/12-03",
            "2026-12/03",
            "2026-1x-03",
            " 2026-12-03",
            "2026-12-03X",
            "2026-12-é",
        ] {
            assert_eq!(compact_day(bad), "?", "{bad:?}");
        }
    }

    #[test]
    fn hits_compact_normalizes_tool_role_whitespace() {
        use crate::core::recall::entry::EntryKind;
        use crate::core::recall::format::Format;
        use crate::core::recall::scope::Address;
        use crate::core::recall::search::Hit;

        let outcome = SearchOutcome {
            hits: vec![Hit {
                address: Address {
                    session: "a83fc921".to_owned(),
                    agent: None,
                },
                format: Format::Claude,
                number: 5,
                time: "2026-12-03 09:00".to_owned(),
                kind: EntryKind::Tool("Bash\nfake#1 user | injected\r\ttool".to_owned()),
                snippet: "ok".to_owned(),
                asked: None,
                more: 0,
            }],
            unread: Unread::default(),
            by_words: None,
        };
        let rendered = hits_compact(&outcome);
        let lines: Vec<&str> = rendered.lines().collect();
        assert_eq!(lines.len(), 1, "{rendered}");
        assert_eq!(
            lines[0],
            "a83fc921#5 claude 2026-12-03 Bash fake#1 user | injected tool | ok"
        );
    }

    #[test]
    fn hits_compact_formats_one_line_per_hit_and_preserves_notices() {
        use crate::core::recall::entry::EntryKind;
        use crate::core::recall::format::Format;
        use crate::core::recall::scope::Address;
        use crate::core::recall::search::Hit;

        let empty = SearchOutcome {
            hits: vec![],
            unread: Unread {
                later: 2,
                failed: 3,
            },
            by_words: None,
        };
        let rendered_empty = hits_compact(&empty);
        assert!(rendered_empty.contains("nothing found"), "{rendered_empty}");
        assert!(
            rendered_empty.ends_with(
                "\n2 older sessions not read yet: run again to include them.\n\
                 3 sessions could not be read and are left out."
            ),
            "{rendered_empty}"
        );
        let one = SearchOutcome {
            unread: Unread {
                later: 0,
                failed: 1,
            },
            ..empty
        };
        for said in [hits(&one), hits_compact(&one)] {
            assert!(
                said.ends_with("1 session could not be read and is left out.")
                    && !said.contains("not read yet"),
                "{said}"
            );
        }

        let outcome = SearchOutcome {
            hits: vec![
                Hit {
                    address: Address {
                        session: "a83fc921".to_owned(),
                        agent: None,
                    },
                    format: Format::Codex,
                    number: 12,
                    time: "2026-12-03 09:00".to_owned(),
                    kind: EntryKind::User,
                    snippet: "pipe | inside text\x1b[31m".to_owned(),
                    asked: Some("should be omitted".to_owned()),
                    more: 4,
                },
                Hit {
                    address: Address {
                        session: "a83fc921".to_owned(),
                        agent: Some("abc12345".to_owned()),
                    },
                    format: Format::Antigravity,
                    number: 18,
                    time: "2026-12-03fake injected".to_owned(),
                    kind: EntryKind::Tool("Bash".to_owned()),
                    snippet: "SQLite trial failed …".to_owned(),
                    asked: Some("also omitted".to_owned()),
                    more: 0,
                },
            ],
            unread: Unread {
                later: 1,
                failed: 0,
            },
            by_words: None,
        };
        let rendered = hits_compact(&outcome);
        let lines: Vec<&str> = rendered.lines().collect();
        assert_eq!(lines.len(), 3, "{rendered}");
        assert_eq!(
            lines[0],
            "a83fc921#12 codex 2026-12-03 user | pipe | inside text\u{FFFD}[31m"
        );
        assert_eq!(
            lines[1],
            "a83fc921:abc12345#18 agy ? Bash | SQLite trial failed …"
        );
        assert_eq!(
            lines[2],
            "1 older sessions not read yet: run again to include them."
        );
        assert!(!rendered.contains("asked:"), "{rendered}");
        assert!(!rendered.contains("more in this session"), "{rendered}");
        assert!(!rendered.contains(SHOW_HINT), "{rendered}");
        assert!(!rendered.contains('\x1b'), "{rendered}");
    }
}
