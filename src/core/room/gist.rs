//! What a room decided, in one line for a list.

use crate::core::text::printable;

/// The most characters of a decision that stand for it in a list.
const GIST: usize = 200;
/// The most of a line that is looked at for them: marks may stand before.
const LOOKED_AT: usize = 5 * GIST;

/// A decision in one line, safe to print: the first of its lines that says
/// something and is no heading, else its first heading; without the marks
/// Markdown puts before the words.
pub fn gist(summary: &str) -> Option<String> {
    let mut heading = None;
    for line in summary.lines() {
        let line: String = line.trim().chars().take(LOOKED_AT).collect();
        let title = titled(&line);
        let words = unmarked(title.unwrap_or(&line));
        if !words.contains(char::is_alphanumeric) {
            continue;
        }
        if title.is_none() {
            return Some(shortened(&words));
        }
        heading.get_or_insert(words);
    }
    heading.map(|words| shortened(&words))
}

/// The words of a heading, if `line` is one, by Markdown or by its look.
fn titled(line: &str) -> Option<&str> {
    let title = line.trim_start_matches('#');
    let is_marked = title.len() < line.len() && (title.is_empty() || title.starts_with(' '));
    match is_marked {
        true => Some(title.trim_start()),
        false => looks_like_a_title(line).then_some(line),
    }
}

/// Whether `line` names what comes after it: it ends with a colon, or is all
/// in bold or in capitals and ends no sentence.
fn looks_like_a_title(line: &str) -> bool {
    let words = line.trim_end_matches('*');
    if words.ends_with(':') {
        return true;
    }
    let inner = line.strip_prefix("**").and_then(|it| it.strip_suffix("**"));
    let is_bold = inner.is_some_and(|inner| !inner.contains("**"));
    // An item of a list starts with its mark.
    let is_in_capitals = line.starts_with(char::is_uppercase) && !line.contains(char::is_lowercase);
    (is_bold || is_in_capitals) && !words.ends_with(['.', '!', '?', '…'])
}

/// `text` without the marks of a quote, a list or bold at its start; where
/// bold is ended later in it, that mark goes too.
fn unmarked(text: &str) -> String {
    let rest = text.trim_start_matches(['>', ' ']);
    let listed = ["- ", "* ", "+ "].iter();
    let item = listed.filter_map(|mark| rest.strip_prefix(mark)).next();
    if let Some(item) = item.or_else(|| numbered(rest)) {
        return unmarked(item);
    }
    match rest.strip_prefix("**") {
        Some(bold) => unmarked(&bold.replacen("**", "", 1)),
        None => rest.into(),
    }
}

/// What follows the number of a list's item.
fn numbered(text: &str) -> Option<&str> {
    let rest = text.trim_start_matches(|c: char| c.is_ascii_digit());
    let item = rest.strip_prefix(". ").or_else(|| rest.strip_prefix(") "));
    item.filter(|_| rest.len() < text.len())
}

fn shortened(text: &str) -> String {
    let text = printable(&text.replace('\t', " "));
    match text.chars().count() > GIST {
        true => text.chars().take(GIST - 1).chain(['…']).collect(),
        false => text,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_gist_is_the_first_line_that_says_something() {
        for (summary, said) in [
            ("Call it nest.\nIt is short.", "Call it nest."),
            ("\n  \n# Decision\n\nCall it nest.", "Call it nest."),
            ("# Decision\n---\n***\n> Call it nest.", "Call it nest."),
            ("# One\n## Two\n", "One"),
            ("#\n# **Only** a heading", "Only a heading"),
            ("#nest is a tag", "#nest is a tag"),
            ("- one\n- two", "one"),
            ("* one", "one"),
            ("+ one", "one"),
            ("12. one", "one"),
            ("3) one", "one"),
            ("> - **Name**: nest", "Name: nest"),
            ("**Name: nest", "Name: nest"),
            ("**A** and **b**", "A and **b**"),
            ("2026 is the year", "2026 is the year"),
            (". then this", ". then this"),
            ("-5 degrees", "-5 degrees"),
            ("*nest* it is", "*nest* it is"),
            ("a\tb", "a b"),
            ("Назва: гніздо", "Назва: гніздо"),
        ] {
            assert_eq!(gist(summary).as_deref(), Some(said), "{summary:?}");
        }
        for nothing in ["", " \n\n", "---\n***", "#\n##"] {
            assert_eq!(gist(nothing), None, "{nothing:?}");
        }
    }

    #[test]
    fn a_line_that_only_names_the_next_is_a_heading_too() {
        for (summary, said) in [
            ("**Decisions**\n\n1. **Keep it.** Why", "Keep it. Why"),
            ("SUMMARY\nBoth agreed", "Both agreed"),
            ("ПІДСУМОК 1\nобидва згодні", "обидва згодні"),
            ("We agreed on this:\n- one", "one"),
            ("**Decisions:**\none", "one"),
            ("**Decisions**:\none", "one"),
            ("**Decisions**", "Decisions"),
            ("SUMMARY", "SUMMARY"),
            ("Agreed:", "Agreed:"),
            ("SUMMARY\n# Second", "SUMMARY"),
            // These say something themselves.
            ("**Keep it.**\nmore", "Keep it."),
            ("**Keep** it **all**\nmore", "Keep it **all**"),
            ("**Result.** Keep it\nmore", "Result. Keep it"),
            ("USE TCP.\nmore", "USE TCP."),
            ("- USE TCP\nmore", "USE TCP"),
            ("1. USE TCP\nmore", "USE TCP"),
            ("Keep it\nmore", "Keep it"),
            ("名前は巣\nmore", "名前は巣"),
            ("****\nmore", "more"),
        ] {
            assert_eq!(gist(summary).as_deref(), Some(said), "{summary:?}");
        }
    }

    #[test]
    fn the_gist_is_short_and_safe_to_print() {
        let whole = "я".repeat(GIST);
        assert_eq!(gist(&whole).unwrap(), whole);
        let cut = gist(&format!("{whole}я")).unwrap();
        assert_eq!(cut.chars().count(), GIST);
        assert!(cut.ends_with("я…"), "{cut}");
        // Marks without end are not followed to their end.
        assert_eq!(gist(&("> ".repeat(100_000) + "x")), None);
        assert_eq!(
            gist("a\x1b[2J\u{202e}b\u{009b}").unwrap(),
            "a\u{FFFD}[2J\u{FFFD}b\u{FFFD}"
        );
    }
}
