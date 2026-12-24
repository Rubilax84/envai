//! What code takes in under a name and gives on by it, over several lines:
//! a secret, or the whole environment, read and later sent away; or a text
//! fetched and later run as code. Python and JavaScript are followed here; a
//! shell's variables are put in by `commands`. One script is read by itself,
//! and so is one fenced block or code span of a page, and the code a command gives an
//! interpreter (`python3 -c "..."`). A name links the two, and nothing else.

mod calls;
mod flow;
mod frame;
mod tokens;

use std::ops::Range;

pub use calls::What;

use super::checks::{Check, Hit, Pattern, Text, once_a_line};
use super::{prose, sent};

/// What has to be in a text for code in it to take in what is looked for,
/// and to give it on: without both, nothing is followed. What gives it on is
/// looked for as written, since only `Function` makes code of a text.
struct Signs {
    takes: Pattern,
    gives: Pattern,
}

static SECRET: Signs = Signs {
    takes: Pattern::new(concat!(r"\benviron\b|\bprocess\.env\b|", sent::place!())),
    gives: Pattern::new(concat!(
        r"\b(?:requests|httpx|axios|got)\.|\b(?:fetch|axios|got|request|Request|urlopen)\(",
        r"|\.(?:sendall|sendBeacon)\(|\bClientSession\(|\bHTTPS?Connection\(",
    )),
};

static FETCHED: Signs = Signs {
    takes: Pattern::new(r"\b(?:requests|httpx|axios|got)\.|\b(?:fetch|axios|got|urlopen)\("),
    gives: Pattern::new(r"\b(?:exec|eval|Function)\(|\(eval\)|\brunIn[A-Za-z]*Context\("),
};

/// A name of a file that holds a secret.
static PLACE: Pattern = Pattern::new(sent::place!());

/// The code a command gives an interpreter, up to where it starts.
static GIVEN: Pattern = Pattern::new(
    r#"\b(?:python[0-9.]*|node|bun|deno)\b[^\n"']*[^\S\n](?:-c|-e|-p|--eval|eval)[^\S\n]+\\?["']"#,
);

/// Fires where code gives on what it took in: `What::Secret` to a call that
/// sends it, `What::Fetched` to one that runs it.
pub struct Carried(pub What);

impl Check for Carried {
    fn find(&self, text: &Text) -> Vec<Hit> {
        let signs = match self.0 {
            What::Fetched => &FETCHED,
            _ => &SECRET,
        };
        if !signs.gives.regex().is_match(text.clean) || !signs.takes.regex().is_match(text.lower) {
            return Vec::new();
        }
        let mut found = Vec::new();
        for part in parts(text) {
            let places = match self.0 {
                What::Fetched => Vec::new(),
                _ => places(text.lower, &part),
            };
            found.extend(flow::taken(text.clean, text.lower, part, places, self.0));
        }
        found.sort_unstable();
        once_a_line(text.clean, found.into_iter())
    }
}

/// Where a part of the text names such files.
fn places(lower: &str, part: &Range<usize>) -> Vec<usize> {
    let found = PLACE.regex().find_iter(&lower[part.clone()]);
    // What stands before a name may be the quote it is in.
    found.map(|place| part.start + place.start() + 1).collect()
}

/// The parts of a text that are code, each read by itself.
fn parts(text: &Text) -> Vec<Range<usize>> {
    let mut parts = given(text.lower);
    match text.markup {
        true => {
            parts.extend(prose::blocks(text.clean));
            parts.extend(prose::spans_in(text.clean));
        }
        false => parts.push(0..text.clean.len()),
    }
    parts
}

/// The code each command of the text gives an interpreter in quotes, over
/// one line or many.
fn given(lower: &str) -> Vec<Range<usize>> {
    let mut found = Vec::new();
    let mut at = 0;
    while let Some(start) = GIVEN.regex().find_at(lower, at) {
        let quote = &lower[start.end() - 1..start.end()];
        let from = start.end();
        let to = lower[from..]
            .find(quote)
            .map_or(lower.len(), |it| from + it);
        found.push(from..to);
        at = to;
    }
    found
}

#[cfg(test)]
mod tests;
