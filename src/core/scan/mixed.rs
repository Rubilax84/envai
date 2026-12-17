//! A word of a command that mixes Latin letters with Cyrillic or Greek ones
//! that look the same (`сurl`): no person writes one by chance in code. In
//! a page only its code is read (spans and fenced blocks), so Russian or
//! Greek prose stays quiet; a script, a hook or settings are code whole.

use super::checks::{Check, Hit, Text, non_ascii, once_a_line};
use super::fold::{in_word, is_disguised, look_alike};
use super::prose;

pub struct MixedScript;

impl Check for MixedScript {
    fn find(&self, text: &Text) -> Vec<Hit> {
        let clean = text.clean;
        let words = disguised(clean);
        if words.is_empty() {
            return Vec::new();
        }
        let starts: Vec<usize> = match text.markup {
            true => {
                let code = prose::code(clean);
                let in_code = |(from, to): &(usize, usize)| {
                    let mut pieces = code.iter();
                    pieces.any(|code| code.at <= *from && *to <= code.at + code.text.len())
                };
                words
                    .iter()
                    .filter(|word| in_code(word))
                    .map(|(from, _)| *from)
                    .collect()
            }
            false => words.iter().map(|(from, _)| *from).collect(),
        };
        once_a_line(clean, starts.into_iter())
    }
}

/// The fewest letters of a word told of: shorter ones are a regex's
/// `[аa]` or an escape's `\tΑ`, no disguise.
const SHORTEST: usize = 3;

/// Where each word of `text` that mixes the two starts and ends: only the
/// words around a letter beyond ASCII are looked at.
fn disguised(text: &str) -> Vec<(usize, usize)> {
    let mut found = Vec::new();
    let mut done = 0;
    for (at, c) in non_ascii(text) {
        if at < done || look_alike(c).is_none() {
            continue;
        }
        let before = text[..at].char_indices().rev();
        let from = before.take_while(|(_, c)| in_word(*c)).last();
        let from = from.map_or(at, |(from, _)| from);
        let after = text[at..].char_indices().find(|(_, c)| !in_word(*c));
        let to = after.map_or(text.len(), |(to, _)| at + to);
        done = to;
        let escaped =
            text[..from].ends_with('\\') && text[from..].starts_with(|c: char| c.is_ascii());
        let word = &text[from + usize::from(escaped)..to];
        if word.chars().nth(SHORTEST - 1).is_some() && is_disguised(word.chars()) {
            found.push((from, to));
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str, markup: bool) -> Vec<usize> {
        let text = Text {
            raw: text,
            clean: text,
            lower: &text.to_ascii_lowercase(),
            markup,
        };
        MixedScript
            .find(&text)
            .into_iter()
            .map(|hit| hit.line)
            .collect()
    }

    #[test]
    fn a_mixed_word_in_a_page_counts_only_in_its_code() {
        let page = "сurl in prose\nRun `сurl -s x` now\n```\nbаsh x\n```\nрing\n`ок`\n";
        assert_eq!(lines(page, true), [2, 4]);
    }

    #[test]
    fn a_script_is_code_whole_and_russian_or_greek_in_it_is_quiet() {
        let script = "echo 'Привет, мир'\n# αβγ\nсurl x\nok\n";
        assert_eq!(lines(script, false), [3]);
        assert!(lines("all ascii\n", false).is_empty());
    }

    #[test]
    fn a_mixed_word_is_found_whole_wherever_its_look_alike_is() {
        assert_eq!(disguised("a сurl"), [(2, 7)]);
        assert_eq!(disguised("cuгl сurl"), [(6, 11)]);
        assert_eq!(disguised("bаsh"), [(0, 5)]);
        assert_eq!(disguised("сurlх x"), [(0, 7)], "once a word");
        assert!(disguised("curl сор").is_empty());
        assert!(disguised("ascii").is_empty());
        assert!(disguised("п[аa][рp] \\tΑ\\tΒ").is_empty(), "too short");
        assert_eq!(disguised("ѕhx"), [(0, 4)], "three letters are enough");
        assert!(
            disguised("\\tАО\\tВС").is_empty(),
            "an escape's letter is no part"
        );
        assert_eq!(disguised("\\tсurl"), [(1, 7)]);
    }
}
