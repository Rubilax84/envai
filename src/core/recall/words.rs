//! Text to search words: dotted versions (`0.3.7`) stay one term, identifiers
//! emit both the whole identifier and its split parts (`RESEND_LIMIT` ->
//! `resend_limit`, `resend`, `limit`), common English words are dropped,
//! English plurals folded (Harman's S-stemmer), and Cyrillic words cut to
//! their 5-character stem.

const STOP_WORDS: &[&str] = &[
    "a", "about", "above", "after", "again", "against", "all", "also", "am", "an", "and", "any",
    "are", "as", "at", "be", "because", "been", "before", "being", "below", "between", "both",
    "but", "by", "can", "could", "did", "do", "does", "doing", "don", "down", "during", "each",
    "else", "every", "few", "for", "from", "further", "get", "gets", "got", "had", "has", "have",
    "having", "here", "how", "if", "in", "into", "is", "it", "its", "just", "let", "may", "me",
    "might", "more", "most", "must", "my", "no", "nor", "not", "now", "of", "off", "on", "once",
    "one", "only", "or", "other", "our", "out", "over", "own", "same", "shall", "should", "so",
    "some", "such", "than", "that", "the", "their", "them", "then", "there", "these", "they",
    "this", "those", "through", "to", "too", "under", "until", "up", "very", "was", "we", "were",
    "what", "when", "where", "which", "while", "who", "whom", "whose", "why", "will", "with",
    "would", "you", "your",
];

const MIN_CHARS: usize = 2;
const CYRILLIC_STEM_CHARS: usize = 5;
const CYRILLIC: std::ops::RangeInclusive<char> = '\u{0400}'..='\u{04FF}';

/// The searchable words of `text`, in order, repeats kept.
pub fn words(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut pos = 0;
    while pos < text.len() {
        let rest = &text[pos..];
        let ch = rest.chars().next().unwrap();
        if ch.is_ascii_digit()
            && let Some(end) = dotted_number_end(rest)
        {
            out.push(rest[..end].to_owned());
            pos += end;
            continue;
        }
        if ch.is_alphanumeric() || ch == '_' {
            let end = ident_end(rest);
            push_ident(&rest[..end], &mut out);
            pos += end;
            continue;
        }
        pos += ch.len_utf8();
    }
    out
}

/// Byte length of a dotted number (`0.3.7`, `2.27.1`) at the start of `s`,
/// when there is at least one `.digits` group and no trailing alphanumeric.
fn dotted_number_end(s: &str) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    if i == 0 {
        return None;
    }
    let mut dots = 0;
    while i + 1 < bytes.len() && bytes[i] == b'.' && bytes[i + 1].is_ascii_digit() {
        dots += 1;
        i += 1;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
        }
    }
    if dots == 0 {
        return None;
    }
    if s[i..].chars().next().is_some_and(char::is_alphabetic) {
        return None;
    }
    Some(i)
}

fn ident_end(s: &str) -> usize {
    s.char_indices()
        .find(|&(_, c)| !c.is_alphanumeric() && c != '_')
        .map_or(s.len(), |(idx, _)| idx)
}

fn push_ident(run: &str, out: &mut Vec<String>) {
    let mut split_parts: Vec<&str> = Vec::new();
    for seg in run.split('_') {
        if !seg.is_empty() {
            split_parts.extend(parts(seg));
        }
    }
    if split_parts.len() > 1 {
        let whole = run.trim_matches('_').to_lowercase();
        push_if_kept(whole, out);
    }
    for part in split_parts {
        push_if_kept(part.to_lowercase(), out);
    }
}

fn push_if_kept(word: String, out: &mut Vec<String>) {
    if word.chars().count() >= MIN_CHARS && !STOP_WORDS.contains(&word.as_str()) {
        out.push(stem(word));
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Class {
    Lower,
    Upper,
    Digit,
}

fn class(c: char) -> Class {
    match c {
        _ if c.is_numeric() => Class::Digit,
        _ if c.is_uppercase() => Class::Upper,
        _ => Class::Lower,
    }
}

/// `parseHTTPRequest2` -> `parse`, `HTTP`, `Request`, `2`.
fn parts(run: &str) -> Vec<&str> {
    let chars: Vec<(usize, char)> = run.char_indices().collect();
    let mut out = Vec::new();
    let mut start = 0;
    for i in 1..chars.len() {
        let (before, here) = (class(chars[i - 1].1), class(chars[i].1));
        let next_lower = chars
            .get(i + 1)
            .is_some_and(|&(_, c)| class(c) == Class::Lower);
        let boundary = match (before, here) {
            (Class::Lower, Class::Upper) => true,
            (Class::Upper, Class::Upper) => next_lower,
            (a, b) => (a == Class::Digit) != (b == Class::Digit),
        };
        if boundary {
            out.push(&run[chars[start].0..chars[i].0]);
            start = i;
        }
    }
    if !chars.is_empty() {
        out.push(&run[chars[start].0..]);
    }
    out
}

/// Harman's S-stemmer for English, 5-character stem for Cyrillic.
fn stem(mut word: String) -> String {
    if word.chars().any(|c| CYRILLIC.contains(&c)) {
        return word.chars().take(CYRILLIC_STEM_CHARS).collect();
    }
    let ends = |suffixes: &[&str], word: &str| suffixes.iter().any(|s| word.ends_with(s));
    if word.len() > 3 && word.ends_with("ies") && !ends(&["eies", "aies"], &word) {
        word.truncate(word.len() - 3);
        word.push('y');
    } else if word.len() > 2 && word.ends_with('s') && !ends(&["us", "ss"], &word) {
        word.pop();
    }
    word
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dotted_versions_stay_one_term() {
        assert_eq!(
            words("upgraded 0.3.7 to 2.27.1"),
            ["upgraded", "0.3.7", "2.27.1"]
        );
        assert_eq!(words("claude@1.21.0"), ["claude", "1.21.0"]);
    }

    #[test]
    fn identifiers_keep_whole_and_split_parts() {
        assert_eq!(words("RESEND_LIMIT"), ["resend_limit", "resend", "limit"]);
        assert_eq!(
            words("parseHTTPRequest2"),
            ["parsehttprequest2", "parse", "http", "request"]
        );
    }

    #[test]
    fn stems_english_plurals_and_cyrillic_and_drops_stop_words() {
        assert_eq!(
            words("the entries and caches of status"),
            ["entry", "cache", "status"]
        );
        assert_eq!(
            words("хранение хранения хранением"),
            ["хране", "хране", "хране"]
        );
    }
}
