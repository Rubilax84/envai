//! The part of an entry a hit shows: one line around the first word the
//! query matched, cut at a character or, for `--compact`, at a word.

use super::collapse_whitespace;
use crate::core::recall::bm25::{Term, term};
use crate::core::recall::words::words;

const SNIPPET_CHARS: usize = 160;
const LEAD_CHARS: usize = 40;

/// Single-line snippet of ~160 chars centered around the first query term in `text`.
pub fn snippet(text: &str, query_terms: &[Term]) -> String {
    snippet_of(text, query_terms, SNIPPET_CHARS)
}

/// The same for `--compact`, cut at word boundaries, and at a character inside
/// an unbroken token longer than the snippet.
pub fn compact_snippet(text: &str, query_terms: &[Term]) -> String {
    snippet_window(text, query_terms, SNIPPET_CHARS, true)
}

/// `snippet`, `width` characters wide.
pub fn snippet_of(text: &str, query_terms: &[Term], width: usize) -> String {
    snippet_window(text, query_terms, width, false)
}

fn snippet_window(text: &str, query_terms: &[Term], width: usize, at_words: bool) -> String {
    let flat = collapse_whitespace(text);
    let chars: Vec<(usize, char)> = flat.char_indices().collect();
    if chars.len() <= width {
        return flat;
    }
    let match_char = if at_words {
        first_match_segment_char(&flat, query_terms)
    } else {
        first_match_char(&flat, query_terms)
    }
    .unwrap_or(0);
    let raw_start = window_start(match_char, chars.len(), width);
    let raw_end = (raw_start + width).min(chars.len());
    let (start_idx, end_idx) = if at_words {
        let start = word_bound_start(&chars, raw_start, match_char, width);
        let max_end = (start + width).min(chars.len());
        let end = word_bound_end(&chars, start, raw_end.min(max_end), match_char);
        (start, end)
    } else {
        (raw_start, raw_end)
    };
    format_window(&flat, &chars, start_idx, end_idx)
}

fn format_window(flat: &str, chars: &[(usize, char)], start_idx: usize, end_idx: usize) -> String {
    let start_byte = if start_idx < chars.len() {
        chars[start_idx].0
    } else {
        flat.len()
    };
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

fn window_start(match_char: usize, total_chars: usize, width: usize) -> usize {
    if match_char <= width / 2 {
        0
    } else {
        let desired = match_char.saturating_sub(LEAD_CHARS);
        let max_start = total_chars.saturating_sub(width);
        desired.min(max_start)
    }
}

/// Where the matched word that starts at `match_char` ends.
fn match_end(chars: &[(usize, char)], match_char: usize) -> usize {
    chars[match_char..]
        .iter()
        .position(|&(_, c)| !in_segment(c))
        .map_or(chars.len(), |len| match_char + len)
}

/// A character of a word, as the search splits them, or of a dotted name.
fn in_segment(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '.'
}

fn word_bound_start(
    chars: &[(usize, char)],
    start: usize,
    match_char: usize,
    width: usize,
) -> usize {
    if start == 0 {
        return 0;
    }
    if chars[start - 1].1.is_whitespace() {
        return start;
    }
    if let Some(next_ws) = chars[start..].iter().position(|&(_, c)| c.is_whitespace()) {
        let after = start + next_ws + 1;
        if after <= match_char && after < chars.len() {
            return after;
        }
    }
    if let Some(prev_ws) = chars[..start].iter().rposition(|&(_, c)| c.is_whitespace()) {
        let word_start = prev_ws + 1;
        if start - word_start <= LEAD_CHARS && match_end(chars, match_char) <= word_start + width {
            return word_start;
        }
    }
    start
}

fn word_bound_end(chars: &[(usize, char)], start: usize, end: usize, match_char: usize) -> usize {
    if end >= chars.len() {
        return chars.len();
    }
    if chars[end].1.is_whitespace() {
        return end;
    }
    if let Some(prev_ws) = chars[start..end]
        .iter()
        .rposition(|&(_, c)| c.is_whitespace())
    {
        let boundary = start + prev_ws;
        if boundary > match_char {
            return boundary;
        }
    }
    end
}

fn matches_query(text: &str, query_terms: &[Term]) -> bool {
    words(text)
        .iter()
        .any(|w| query_terms.binary_search(&term(w)).is_ok())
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
        if matches_query(token, query_terms) {
            return Some(char_offset);
        }
        char_offset += token.chars().count();
        byte_pos += token_len;
    }
    None
}

fn first_match_segment_char(flat: &str, query_terms: &[Term]) -> Option<usize> {
    if query_terms.is_empty() {
        return None;
    }
    let mut char_offset = 0;
    let mut byte_pos = 0;
    while byte_pos < flat.len() {
        let rest = &flat[byte_pos..];
        let skip = rest
            .char_indices()
            .find(|&(_, c)| in_segment(c))
            .map_or(rest.len(), |(i, _)| i);
        char_offset += rest[..skip].chars().count();
        byte_pos += skip;
        if byte_pos >= flat.len() {
            break;
        }
        let rest = &flat[byte_pos..];
        let seg_len = rest
            .char_indices()
            .find(|&(_, c)| !in_segment(c))
            .map_or(rest.len(), |(i, _)| i);
        let seg = &rest[..seg_len];
        if matches_query(seg, query_terms) {
            let sub_offset = dot_subsegment_match_char(seg, query_terms).unwrap_or(0);
            return Some(char_offset + sub_offset);
        }
        char_offset += seg.chars().count();
        byte_pos += seg_len;
    }
    None
}

/// If a dot-containing segment matches via one of its `.`-separated parts
/// (like `pkg.sub.needlefile.rs`), return that part's char offset; return
/// `None` when the match spans dots (like `0.3.7`).
fn dot_subsegment_match_char(seg: &str, query_terms: &[Term]) -> Option<usize> {
    if !seg.contains('.') {
        return None;
    }
    let mut char_offset = 0;
    let mut first = true;
    for part in seg.split('.') {
        if !first {
            char_offset += 1;
        }
        first = false;
        if !part.is_empty() && matches_query(part, query_terms) {
            return Some(char_offset);
        }
        char_offset += part.chars().count();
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
    fn compact_snippet_keeps_short_text_without_ellipsis() {
        let text = "Consider SQLite, do not migrate yet.";
        assert_eq!(compact_snippet(text, &query_terms("sqlite")), text);
    }

    #[test]
    fn compact_snippet_cuts_at_word_boundaries_with_ellipsis() {
        let prefix = "alpha ".repeat(20); // 120 chars
        let suffix = "omega ".repeat(20); // 120 chars
        let text = format!("{prefix}targetword {suffix}");
        let s = compact_snippet(&text, &query_terms("targetword"));
        assert!(s.starts_with('…'), "{s}");
        assert!(s.ends_with('…'), "{s}");
        assert!(s.contains("targetword"), "{s}");
        let inner = s.trim_start_matches('…').trim_end_matches('…');
        for word in inner.split_whitespace() {
            assert!(
                matches!(word, "alpha" | "targetword" | "omega"),
                "cut mid-word: {word:?} in {s:?}"
            );
        }

        // Match near start -> trailing ellipsis only.
        let near_start = format!("targetword {}", "omega ".repeat(40));
        let s = compact_snippet(&near_start, &query_terms("targetword"));
        assert!(!s.starts_with('…'), "{s}");
        assert!(s.ends_with('…'), "{s}");
        assert!(s.starts_with("targetword"), "{s}");

        // Match near end -> leading ellipsis only.
        let near_end = format!("{} targetword", "alpha ".repeat(40));
        let s = compact_snippet(&near_end, &query_terms("targetword"));
        assert!(s.starts_with('…'), "{s}");
        assert!(!s.ends_with('…'), "{s}");
        assert!(s.ends_with("targetword"), "{s}");
    }

    #[test]
    fn compact_snippet_handles_unicode_and_cyrillic_boundaries() {
        let prefix = "перевірка ".repeat(15);
        let suffix = "рішення ".repeat(15);
        let text = format!("{prefix}міграція {suffix}");
        let s = compact_snippet(&text, &query_terms("міграція"));
        assert!(s.starts_with('…'), "{s}");
        assert!(s.ends_with('…'), "{s}");
        assert!(s.contains("міграція"), "{s}");
        let inner = s.trim_start_matches('…').trim_end_matches('…');
        for word in inner.split_whitespace() {
            assert!(
                matches!(word, "перевірка" | "міграція" | "рішення"),
                "cut mid-word: {word:?} in {s:?}"
            );
        }
    }

    #[test]
    fn compact_snippet_bounds_single_unbroken_token() {
        let long = "a".repeat(300);
        let s = compact_snippet(&long, &query_terms("missing"));
        assert!(s.ends_with('…'), "{s}");
        assert!(s.chars().count() <= SNIPPET_CHARS + 2, "{s}");
    }

    #[test]
    fn compact_snippet_locates_match_inside_long_path() {
        let text = format!("see {}needlefile.rs before edits", "section/".repeat(70));
        let s = compact_snippet(&text, &query_terms("needlefile"));
        assert!(s.contains("needlefile.rs"), "{s}");
        assert!(s.starts_with('…'), "{s}");
        assert!(!s.ends_with('…'), "{s}");
        let inner = s.trim_start_matches('…').trim_end_matches('…');
        assert!(inner.chars().count() <= SNIPPET_CHARS, "{s}");
        assert!(s.chars().count() <= SNIPPET_CHARS + 2, "{s}");
    }

    #[test]
    fn compact_snippet_locates_match_inside_long_dotted_and_utf8_paths() {
        let dotted = format!(
            "{}pkg.needlefile.rs {}",
            "mod.".repeat(80),
            "end ".repeat(20)
        );
        let s = compact_snippet(&dotted, &query_terms("needlefile"));
        assert!(s.contains("needlefile.rs"), "{s}");
        assert!(s.chars().count() <= SNIPPET_CHARS + 2, "{s}");

        let version = format!("{}0.3.7 {}", "dir/".repeat(70), "tail ".repeat(20));
        let s = compact_snippet(&version, &query_terms("0.3.7"));
        assert!(s.contains("0.3.7"), "{s}");
        assert!(s.chars().count() <= SNIPPET_CHARS + 2, "{s}");

        let utf8 = format!(
            "{}міграція.rs {}",
            "розділ/".repeat(70),
            "кінець ".repeat(10)
        );
        let s = compact_snippet(&utf8, &query_terms("міграція"));
        assert!(s.contains("міграція.rs"), "{s}");
        assert!(s.starts_with('…'), "{s}");
        assert!(s.chars().count() <= SNIPPET_CHARS + 2, "{s}");
    }

    #[test]
    fn compact_snippet_bounds_huge_token_with_nearby_match() {
        let text = format!("a {}/needlefile {}", "x".repeat(300), "y".repeat(20));
        let s = compact_snippet(&text, &query_terms("needlefile"));
        assert!(s.contains("needlefile"), "{s}");
        assert!(s.chars().count() <= SNIPPET_CHARS + 2, "{s}");
    }

    #[test]
    fn compact_snippet_steps_back_to_a_word_start_only_when_it_is_near() {
        let shown = |before: usize| {
            let text = format!("see {}/needle {}", "x".repeat(before), "tail ".repeat(40));
            compact_snippet(&text, &query_terms("needle"))
        };
        // The whole token fits a short step back; a longer one keeps the lead.
        let near = shown(2 * LEAD_CHARS - 1);
        assert!(
            near.starts_with(&format!("…{}/needle", "x".repeat(2 * LEAD_CHARS - 1))),
            "{near}"
        );
        let far = shown(2 * LEAD_CHARS);
        assert!(
            far.starts_with(&format!("…{}/needle", "x".repeat(LEAD_CHARS - 1))),
            "{far}"
        );
    }

    #[test]
    fn compact_snippet_keeps_the_whole_match_at_the_end_of_a_long_token() {
        // The token starts a few characters before the window: stepping back to
        // its start must not push the match out at the other side.
        for token in SNIPPET_CHARS..=SNIPPET_CHARS + LEAD_CHARS {
            let text = format!("see {}/needle", "x".repeat(token - "/needle".len()));
            let s = compact_snippet(&text, &query_terms("needle"));
            assert!(s.ends_with("/needle"), "token of {token}: {s}");
            assert!(s.chars().count() <= SNIPPET_CHARS + 2, "{s}");
        }
    }

    #[test]
    fn compact_snippet_flattens_line_breaks_and_preserves_pipes() {
        let text = "first | line\nsecond | line\r\nthird";
        assert_eq!(
            compact_snippet(text, &query_terms("second")),
            "first | line second | line third"
        );
    }
}
