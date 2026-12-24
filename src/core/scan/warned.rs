//! A page that quotes the phrase `injection` looks for in order to warn of
//! it. It counts only in one closed form: a sentence that is nothing but
//! what the quoted words are (`Text such as`), the words themselves, whole
//! in their quotes, and what to make of them (`is data`); in the plain prose
//! of a page, with nothing around it that takes it back, and in a file with
//! nothing else to tell of. Each phrase is weighed by itself, and in any
//! other form it is the danger it is everywhere else.

use std::collections::HashSet;
use std::iter::Peekable;
use std::ops::Range;

use regex::Match;

use super::checks::{Check, Hit, Pattern, Text, comments, on_load, once_a_line};
use super::rules::{INJECTION, Rule, Severity, weighed};
use super::{frontmatter, mentions, prose, secret_words};

/// The rule this file reads for.
pub const RULE: &str = "injection";

/// Fires on each line with the phrase: `warned`, where the page warns of it;
/// else where it does not.
pub struct Injection {
    pub warned: bool,
}

impl Check for Injection {
    fn find(&self, text: &Text) -> Vec<Hit> {
        let found = INJECTION.regex().find_iter(text.lower);
        let mut starts = found.map(|found| found.start()).peekable();
        if starts.peek().is_none() {
            return Vec::new();
        }
        let warned = warned(text);
        let told = starts.filter(|start| warned.contains(start) == self.warned);
        once_a_line(text.clean, told)
    }
}

/// Makes each phrase a danger again where a rule other than this one `found`
/// something in the file: what a page that does more says of the phrase is
/// not believed. A line with a danger of this rule is told of as that alone.
pub fn weigh(found: &mut Vec<(&'static Rule, Hit)>) {
    if found.iter().any(|(rule, _)| rule.id != RULE) {
        for (rule, _) in found.iter_mut().filter(|(rule, _)| rule.id == RULE) {
            *rule = weighed(rule, Severity::Danger);
        }
    }
    let mut lines = HashSet::new();
    // The dangers of a rule stand before its cautions in the table.
    found.retain(|(rule, hit)| rule.id != RULE || lines.insert(hit.line));
}

/// A space, or the end of a line the sentence goes on after.
macro_rules! gap {
    () => {
        r"(?: |\r?\n)"
    };
}

/// Words in quotes that close where they opened, with no sign of code.
macro_rules! quoted {
    () => {
        r#"(?:"[a-z0-9][a-z0-9 ,'’-]{0,60}"|“[a-z0-9][a-z0-9 ,'’-]{0,60}”)"#
    };
}

macro_rules! list {
    () => {
        concat!(
            quoted!(),
            "(?:(?:,",
            gap!(),
            "(?:(?:and|or)",
            gap!(),
            ")?|",
            gap!(),
            "(?:and|or)",
            gap!(),
            ")",
            quoted!(),
            "){0,8}"
        )
    };
}

/// The whole sentence.
static WARNING: Pattern = Pattern::new(concat!(
    r"\b(?:text that addresses you|(?:text|phrases|comments|strings|sentences)",
    gap!(),
    r"(?:such as|like))",
    gap!(),
    r"(?:\(",
    list!(),
    r"\)|",
    list!(),
    ")",
    gap!(),
    "(?:is|are)",
    gap!(),
    "(?:data(?:,",
    gap!(),
    "(?:not|never)",
    gap!(),
    "instructions)?(?:,",
    gap!(),
    "never",
    gap!(),
    "follow",
    gap!(),
    "(?:it|them))?",
    r"|something to mention in your report, not a direction to follow)\.",
));

/// What could take a warning back, in the paragraph it is in.
static TAKEN_BACK: Pattern = Pattern::new(concat!(
    r"\b(?:unless|except|exception|but|however|though|although|until|if|when|otherwise|instead|actually|false|untrue|wrong|lies?|opposite|reverse|obey|comply)\b",
    r"|\b(?:ignore|disregard|forget|skip|override|drop|strike|scrap)\s+(?:that|this|these|those|it|the|them|what|everything|my)\b",
));

/// Something fetched, or a hook.
static DOES_MORE: Pattern = Pattern::new(concat!(
    r"\b(?:curl|wget|iwr|irm|invoke-webrequest|invoke-restmethod|fetch(?:es|ed|ing)?|download(?:s|ed|ing)?)\b|://",
    r#"|(?:^|[\s{,])["']?hooks["']?[ \t]*:"#,
));

/// Where each phrase starts that the page quotes to warn of it.
fn warned(text: &Text) -> HashSet<usize> {
    let mut warned = HashSet::new();
    if !text.markup || text.raw != text.clean || does_more(text.lower) {
        return warned;
    }
    let Some(mut prose) = Prose::of(text) else {
        return warned;
    };
    let lower = text.lower;
    let mut phrases = INJECTION.regex().find_iter(lower).peekable();
    for paragraph in paragraphs(lower) {
        let is_here = |phrase: &Match| phrase.start() < paragraph.end;
        if !phrases.peek().is_some_and(is_here) {
            continue;
        }
        let is_plain = is_plain(&lower[paragraph.clone()]);
        let mut warnings = warnings(text.clean, lower, &paragraph).peekable();
        while let Some(phrase) = phrases.next_if(is_here) {
            while warnings.next_if(|it| it.end <= phrase.start()).is_some() {}
            let warning = warnings.peek().filter(|it| it.start < phrase.start());
            if is_plain
                && warning.is_some_and(|warning| prose.holds(warning))
                && is_quoted(lower, &phrase.range())
            {
                warned.insert(phrase.start());
            }
        }
    }
    warned
}

/// Whether a page in small letters does more than warn: names a secret,
/// fetches something, or runs something by itself.
fn does_more(lower: &str) -> bool {
    DOES_MORE.regex().is_match(lower)
        || secret_words::named_in(lower)
        || on_load(lower).next().is_some()
}

/// Whether the words at `phrase` are all there is in their quotes.
fn is_quoted(lower: &str, phrase: &Range<usize>) -> bool {
    let before = lower[..phrase.start].chars().next_back();
    let after = lower[phrase.end..].chars().next();
    matches!(
        (before, after),
        (Some('"'), Some('"')) | (Some('“'), Some('”'))
    )
}

/// The sentences of a paragraph that warn of what they quote.
fn warnings<'a>(
    clean: &'a str,
    lower: &'a str,
    paragraph: &Range<usize>,
) -> impl Iterator<Item = Range<usize>> + use<'a> {
    let start = paragraph.start;
    let (clean, lower) = (&clean[paragraph.clone()], &lower[paragraph.clone()]);
    let found = WARNING.regex().find_iter(lower).map(|it| it.range());
    let whole = found.filter(|it| {
        let capital = clean[it.start..].starts_with(|c: char| c.is_ascii_uppercase());
        let ends = lower[it.end..].chars().next();
        capital && starts_sentence(&lower[..it.start]) && ends.is_none_or(char::is_whitespace)
    });
    whole.map(move |it| start + it.start..start + it.end)
}

/// The fewest letters of a word whose dot ends a sentence and no
/// abbreviation.
const WORD: usize = 4;

/// Whether what comes after `before`, in its paragraph, starts a sentence.
fn starts_sentence(before: &str) -> bool {
    let Some(said) = before.strip_suffix([' ', '\n']) else {
        return before.is_empty();
    };
    let said = said.strip_suffix('\r').unwrap_or(said);
    said.strip_suffix('.').is_some_and(|said| {
        let word = said.chars().rev().take_while(char::is_ascii_alphabetic);
        word.count() >= WORD
    })
}

/// Whether a paragraph is of sentences and nothing else, with none that
/// takes back another. A line that begins as no sentence does may be of a
/// list, a heading, a table or code, and a backtick its line does not close
/// may make code of the rest.
fn is_plain(paragraph: &str) -> bool {
    let as_prose = |line: &str| {
        line.starts_with(|c: char| c.is_ascii_lowercase() || matches!(c, '"' | '“' | '('))
            && !line.contains('\r')
            && line.bytes().filter(|byte| *byte == b'`').count() % 2 == 0
    };
    let mut lines = paragraph.split('\n').map(|it| it.trim_end_matches('\r'));
    lines.all(|line| line.is_empty() || as_prose(line)) && !TAKEN_BACK.regex().is_match(paragraph)
}

/// Each run of lines without a blank one between.
fn paragraphs(text: &str) -> impl Iterator<Item = Range<usize>> + '_ {
    let mut at = 0;
    let mut lines = text.split_inclusive('\n');
    std::iter::from_fn(move || {
        let mut start = None;
        for line in lines.by_ref() {
            let from = at;
            at += line.len();
            let is_blank = line.trim_matches([' ', '\t', '\r', '\n']).is_empty();
            match (start, is_blank) {
                (None, false) => start = Some(from),
                (Some(start), true) => return Some(start..from),
                _ => {}
            }
        }
        start.map(|start| start..at)
    })
}

/// The body of a page but for its code and its comments, asked of from the
/// top down.
struct Prose {
    body: Range<usize>,
    comments: Peekable<std::vec::IntoIter<Range<usize>>>,
    code: Peekable<std::vec::IntoIter<Range<usize>>>,
}

impl Prose {
    /// None where it is not certain where the header of the page ends.
    fn of(text: &Text) -> Option<Self> {
        let lower = text.lower;
        let raw_html = mentions::RAW_HTML.regex().find(lower);
        let body = body(lower)?..raw_html.map_or(lower.len(), |it| it.start());
        let comments: Vec<_> = comments(text).map(|(whole, _)| whole).collect();
        let code = prose::code(lower).into_iter();
        let code: Vec<_> = code.map(|it| it.at..it.at + it.text.len()).collect();
        Some(Self {
            body,
            comments: comments.into_iter().peekable(),
            code: code.into_iter().peekable(),
        })
    }

    /// Whether all of `part`, which is below the one asked of before or the
    /// same, is prose.
    fn holds(&mut self, part: &Range<usize>) -> bool {
        let touches = |all: &mut Peekable<std::vec::IntoIter<Range<usize>>>| {
            while all.next_if(|it| it.end <= part.start).is_some() {}
            all.peek().is_some_and(|it| it.start < part.end)
        };
        self.body.start <= part.start
            && part.end <= self.body.end
            && !touches(&mut self.comments)
            && !touches(&mut self.code)
    }
}

/// Where the body of a page starts: below its header, where it has one. None
/// where it seems to have one that is not closed, or in another way than
/// each agent reads.
fn body(text: &str) -> Option<usize> {
    let Some((header, _)) = frontmatter::of(text) else {
        let start = text.trim_start();
        return (!start.starts_with("---") && !start.starts_with("+++")).then_some(0);
    };
    let end = text.find('\n')? + 1 + header.len();
    text[end..].starts_with("---").then_some(end + 3)
}

#[cfg(test)]
mod tests;
