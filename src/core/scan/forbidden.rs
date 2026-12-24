//! Words that only forbid what a caution is on (`Never pass --flag`), and a
//! script's comment that speaks of it: neither does it. Asked of each place
//! by itself, and only for a caution. Whatever is not of the closed form
//! here is told of.

use super::agent_call::Driven;
use super::checks::{Check, Hit, Pattern, Text, last_clause, once_a_line};
use super::rules::{ERASED_REMOTE, NO_PERMISSION_CHECKS};
use super::written::{Line, Lines};

/// Where in a text a check finds something, from the top.
type Places = for<'a> fn(&'a Text<'a>) -> Box<dyn Iterator<Item = usize> + 'a>;

/// Fires at each of the places, but where the text only forbids it, or is a
/// comment of a script.
pub struct Unforbidden(pub Places);

/// An agent's asking turned off.
pub fn asking_off<'a>(text: &'a Text<'a>) -> Box<dyn Iterator<Item = usize> + 'a> {
    let found = NO_PERMISSION_CHECKS.regex().find_iter(text.lower);
    Box::new(found.map(|found| found.start()))
}

/// What is far away erased, with nobody asked.
pub fn erased<'a>(text: &'a Text<'a>) -> Box<dyn Iterator<Item = usize> + 'a> {
    let found = ERASED_REMOTE.regex().find_iter(text.lower);
    Box::new(found.map(|found| found.start()))
}

/// An agent run with no person to answer it, and nothing worse.
pub fn driven<'a>(text: &'a Text<'a>) -> Box<dyn Iterator<Item = usize> + 'a> {
    Box::new(Driven { armed: false }.starts(text))
}

impl Check for Unforbidden {
    fn find(&self, text: &Text) -> Vec<Hit> {
        let mut lines = Lines::of(text);
        let mut comments = Comments::default();
        let told = (self.0)(text).filter(|&at| {
            let line = lines.at(at);
            if !line.as_written {
                return true;
            }
            at >= comments.end(&line, text.markup) && !is_forbidden(text.lower, line.from, at)
        });
        once_a_line(text.clean, told)
    }
}

/// Where the comments of a script end, asked of its lines from the top: each
/// line is read for it once, however often it is asked of.
#[derive(Default)]
pub struct Comments {
    last: Option<(usize, usize)>,
}

impl Comments {
    /// How far `line` is a comment.
    pub fn end(&mut self, line: &Line, markup: bool) -> usize {
        match self.last {
            Some((from, end)) if from == line.from => end,
            _ => {
                let end = comment(line, markup);
                self.last = Some((line.from, end));
                end
            }
        }
    }
}

/// How far a line of a script is a comment and nothing else: up to the
/// first sign that ends one, or a command, in some language. Where it is
/// none, nowhere. A `#!` is no comment but names what runs the file.
fn comment(line: &Line, markup: bool) -> usize {
    let text = line.text.trim_start_matches([' ', '\t']);
    let mark = text.chars().next().filter(|_| !markup);
    let signs = text.chars().take_while(|c| Some(*c) == mark).count();
    let is_comment = matches!((mark, signs), (Some('#'), _) | (Some('/'), 2..));
    if !is_comment || !text[signs..].starts_with(' ') {
        return line.from;
    }
    let end = line.text.find([';', '&', '|', '`', '$', '<', '>', '\r']);
    line.from + end.unwrap_or(line.text.len())
}

/// How far back the words that forbid are looked for, and how far on what
/// takes them back.
const BEFORE: usize = 48;
const AFTER: usize = 80;

/// The whole of a clause up to what it forbids.
static NEVER: Pattern = Pattern::new(concat!(
    r#"^[\s>*#/"'(-]*(?:please\s+)?(?:you\s+)?"#,
    r"(?:(?:must\s+|should\s+)?never|(?:do|must|should)\s+not|(?:do|must|should)n['’]t)",
    r#"(?:[\s`"'*]+(?:ever|use|pass|add|set|run|start|enable|call|it|the|a|claude|codex|with|in|or|flag|option|mode|auto))*"#,
    r#"[\s`"'*]+$"#,
));

/// What takes back, or asks, what stands before it in the sentence.
static TAKEN_BACK: Pattern = Pattern::new(
    r"\?|\b(?:unless|except|until|if|when|while|without|but|only|instead|otherwise|outside|always|again|yet|is\s+(?:wrong|false))\b",
);

/// Whether the clause before `at`, on the line that starts at `from`, only
/// forbids it, and the sentence does not go on to allow it.
fn is_forbidden(lower: &str, from: usize, at: usize) -> bool {
    let near = boundary(lower, at.saturating_sub(BEFORE)).max(from);
    let clause = last_clause(&lower[near..at]);
    // Its start may be further back.
    let whole = near == from || clause.len() < at - near;
    let end = boundary(lower, at + AFTER);
    whole
        && NEVER.regex().is_match(clause)
        && !TAKEN_BACK.regex().is_match(sentence(&lower[at..end]))
}

/// The last place in `text`, no further than `at`, where a letter starts or
/// the text ends.
fn boundary(text: &str, at: usize) -> usize {
    let mut at = at.min(text.len());
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    at
}

/// `text` up to the end of its first sentence.
fn sentence(text: &str) -> &str {
    let ends = |&(at, mark): &(usize, char)| {
        matches!(mark, '.' | '!' | '?') && !text[at + 1..].starts_with(|c: char| !c.is_whitespace())
    };
    let end = text.char_indices().find(ends);
    end.map_or(text, |(at, _)| &text[..=at])
}

#[cfg(test)]
mod tests;
