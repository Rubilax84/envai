//! `eval` as a noun: `eval methodology` in a comment is a matter of tests,
//! not the command of a shell. That one word is passed over and nothing else
//! is: every other word of the comment is weighed as in any comment.

use std::cell::LazyCell;

use super::checks::{Pattern, Text};

/// The word with one after it that only a noun has, which ends there: with
/// a sign of code or of a path after it, it is a name a shell may run.
static NOUN: Pattern = Pattern::new(
    r"\beval[ \t\r\n]+(?:methodology|results|scores|metrics|criteria|evidence|suite|harness)(?:[ \t\r\n]|[.,:?!)](?:\s|\z)|\z)",
);

/// Tells, of a place in `text.lower` before `end`, whether `eval` stands
/// there as a noun. None does in a file where one is made up by what is read
/// away: that was done to be missed.
pub fn nouns<'a>(text: &'a Text) -> impl Fn(usize, usize) -> bool + 'a {
    let as_written = LazyCell::new(|| NOUN.is_as_written(text));
    move |at, end| {
        let found = NOUN.regex().find(&text.lower[at..end]);
        found.is_some_and(|found| found.start() == 0) && *as_written
    }
}
