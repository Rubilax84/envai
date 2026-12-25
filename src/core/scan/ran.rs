//! One command line an agent is about to run, or ran: the rules read what
//! it runs, not what it only looks for, prints or writes about. Words given
//! to a program that reads or prints them (`grep`, a commit's message) are
//! left out unless a pipe hands them on; the text of a here document stays
//! only where a program runs it.

use std::borrow::Cow;

use super::shell::{self, Part, Redirect, Word};
use super::{HITS, Rule, contextual};

/// Programs that only read or print what they are given.
const READERS: [&str; 23] = [
    "grep",
    "egrep",
    "fgrep",
    "rg",
    "ag",
    "echo",
    "printf",
    "cat",
    "head",
    "tail",
    "jq",
    "wc",
    "uniq",
    "diff",
    "cut",
    "tr",
    "ls",
    "find",
    "cd",
    "test",
    "[",
    "pwd",
    "codeglance",
];
/// The same of a program's own command.
const READING: [(&str, &[&str]); 3] = [
    ("git", &["commit", "log", "show", "diff", "tag"]),
    ("gh", &["pr", "issue"]),
    ("envai", &["recall"]),
];
/// Flags that make a reader run a program, write a file or erase what it finds.
const RUNS: [&str; 9] = [
    "-exec",
    "-ok",
    "-delete",
    "--pre",
    "-fprint",
    "-fls",
    "--output",
    "--ext-diff",
    "--open-files",
];
/// Languages whose own code a here document may hold.
const LANGUAGES: [&str; 7] = [
    "python",
    "python3",
    "node",
    "ruby",
    "perl",
    "osascript",
    "php",
];
/// Words before the program a command runs.
const BEFORE: [&str; 6] = ["sudo", "env", "command", "exec", "nohup", "time"];
/// How deep `$(...)` inside one another are read each by itself; deeper ones
/// are read as a part of the word they are in.
const DEPTH: usize = 4;

/// Commands joined by pipes, or code given to a language. A pipe made by a
/// name (`mkfifo`) joins all that comes after it: any of it may use it.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Line {
    /// As the rules read it.
    pub text: String,
    /// The words of each command; none for code.
    pub commands: Vec<Vec<Word>>,
    /// What stands in each `$(...)` of the words, in order, where it is a
    /// line of its own as well.
    pub apart: Vec<String>,
    /// Whether what it sets, and where it goes, holds for the next ones:
    /// not in a pipe, a `$(...)` or beside a subshell.
    pub lasts: bool,
}

impl Line {
    /// The words of each command, with no pipe left in what is read apart:
    /// only the pipes of this line are its own.
    pub fn outer(&self) -> Vec<Vec<Word>> {
        let mut apart = self.apart.iter().peekable();
        let mut commands = self.commands.clone();
        for word in commands.iter_mut().flatten() {
            let mut from = 0;
            while let Some(at) = apart
                .peek()
                .and_then(|inner| word.text[from..].find(*inner))
            {
                let start = from + at;
                let len = apart.next().map_or(0, String::len);
                let inside = word.text[start..start + len].replace('|', " ");
                word.text.replace_range(start..start + len, &inside);
                from = start + len;
            }
        }
        commands
    }
}

/// What `command` runs, in order.
pub fn lines(command: &str) -> Vec<Line> {
    let (command, code) = without_code(command);
    let mut lines = Vec::new();
    read(&command, 0, &mut lines);
    lines.extend(code.into_iter().map(|text| Line {
        text,
        ..Line::default()
    }));
    lines
}

/// What the rules find in `texts`, each by its place there; and whether a
/// rule found as many as it tells of, so that there may be more.
pub fn told<'a>(texts: impl Iterator<Item = &'a str>) -> (Vec<(&'static Rule, usize)>, bool) {
    let mut whole = String::new();
    let mut starts = Vec::new();
    let mut line = 1;
    for text in texts {
        starts.push(line);
        line += text.matches('\n').count() + 1;
        whole.push_str(text);
        whole.push('\n');
    }
    let hits = contextual(&whole, false, None);
    let many = |rule: &Rule| hits.iter().filter(|(each, _)| *each == rule).count() >= HITS;
    let more = hits.iter().any(|(rule, _)| many(rule));
    let place = |line: usize| starts.partition_point(|start| *start <= line).max(1) - 1;
    let found = hits.iter().map(|(rule, hit)| (*rule, place(hit.line)));
    (found.collect(), more)
}

/// The words of a command from the program it runs on, past what only
/// stands before it: assignments, `sudo`, `env` and their flags.
pub fn from_program(words: &[Word]) -> &[Word] {
    let mut passed = false;
    let before = |word: &&Word| {
        let text = word.text.as_str();
        let skipped = word.redirect.is_some()
            || shell::is_reserved(text)
            || BEFORE.contains(&text)
            || assigned(text).is_some()
            || passed && text.starts_with('-');
        passed |= BEFORE.contains(&text);
        skipped
    };
    let count = words.iter().take_while(before).count();
    &words[count..]
}

/// A program by its own name, without its folder.
pub fn name(word: &Word) -> &str {
    word.text.rsplit('/').next().unwrap_or_default()
}

/// The name and the value of `NAME=value`.
pub fn assigned(word: &str) -> Option<(&str, &str)> {
    let (name, value) = word.split_once('=')?;
    let is_name = name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    is_name.then_some((name, value))
}

/// The name a `for` goes over its values with, and those.
pub fn turned(words: &[Word]) -> Option<(&str, &[Word])> {
    let start = words.iter().position(|word| word.text == "for")?;
    let is_first = words[..start]
        .iter()
        .all(|word| shell::is_reserved(&word.text));
    match &words[start + 1..] {
        [name, within, values @ ..] if is_first && within.text == "in" => {
            Some((name.text.as_str(), values))
        }
        _ => None,
    }
}

/// A command as the rules read it: whole, or, where it only reads or prints,
/// its program and what it writes to.
pub fn written(words: &[Word], only_reads: bool) -> String {
    let program = from_program(words).first();
    let kept = words.iter().filter(|word| {
        let is_program = program.is_some_and(|program| std::ptr::eq(program, *word));
        !only_reads || is_program || word.redirect == Some(Redirect::Out)
    });
    let kept = kept.map(|word| {
        let way = match word.redirect {
            Some(Redirect::Out) => "> ",
            Some(Redirect::In) => "< ",
            Some(Redirect::Text) => "<<< ",
            Some(Redirect::Other) | None => "",
        };
        // The name a value is given stands before its quotes.
        let (name, value) = assigned(&word.text).unwrap_or_default();
        match name.is_empty() {
            true => format!("{way}{}", quoted(&word.text)),
            false => format!("{way}{name}={}", quoted(value)),
        }
    });
    kept.collect::<Vec<_>>().join(" ")
}

/// A word as a shell would be given it. How it was quoted is not kept, so one
/// a shell may put something in stands as if it does.
fn quoted(text: &str) -> Cow<'_, str> {
    let parts = |c: char| c.is_whitespace() || "'\"();|&<>".contains(c);
    // A command read from as a file is no text, and is told by its bracket.
    let is_command = text.starts_with("<(") || text.starts_with(">(");
    if is_command || !text.contains(parts) {
        return text.into();
    }
    match text.contains(['\'', '$', '`']) {
        true => format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\"")).into(),
        false => format!("'{text}'").into(),
    }
}

fn read(command: &str, depth: usize, lines: &mut Vec<Line>) {
    let parsed = shell::parse(command);
    let mut line = Line::default();
    let lasts = depth == 0 && !has_subshell(command);
    let is_apart = depth < DEPTH;
    let mut inner = parsed.inner.iter().filter(|_| is_apart).peekable();
    let mut named = false;
    for (at, words) in parsed.commands.into_iter().enumerate() {
        if parsed.parts.get(at) == Some(&Part::Text) || words.is_empty() {
            continue;
        }
        named |= from_program(&words)
            .first()
            .is_some_and(|word| name(word) == "mkfifo");
        let handed = named || parsed.pipes.get(at).is_some_and(|pipe| pipe.into.is_some());
        line.text
            .push_str(&written(&words, !handed && only_reads(&words)));
        for word in &words {
            let mut rest = word.text.as_str();
            while let Some((inside, at)) = inner
                .peek()
                .and_then(|text| Some((*text, rest.find(*text)?)))
            {
                rest = &rest[at + inside.len()..];
                line.apart.push(inside.clone());
                inner.next();
            }
        }
        line.commands.push(words);
        match handed {
            true => line.text.push_str(" | "),
            false => {
                line.lasts = lasts && line.commands.len() == 1;
                lines.push(std::mem::take(&mut line));
            }
        }
    }
    if !line.commands.is_empty() {
        lines.push(line);
    }
    if is_apart {
        for inner in parsed.inner {
            read(&inner, depth + 1, lines);
        }
    }
}

/// Whether a command starts with a bracket, as far as what is before it
/// tells: one in quotes may be taken for it.
fn has_subshell(command: &str) -> bool {
    command.match_indices('(').any(|(at, _)| {
        let before = command[..at].trim_end_matches([' ', '\t']);
        let opens = ["then", "do", "else", "{", "!"].iter();
        before.is_empty()
            || before.ends_with([';', '&', '|', '\n', '('])
            || opens.copied().any(|word| before.ends_with(word))
    })
}

fn only_reads(words: &[Word]) -> bool {
    let words = from_program(words);
    let Some((program, rest)) = words.split_first() else {
        return false;
    };
    let program = name(program);
    let first = rest.first().map(|word| word.text.as_str());
    let reading = READING.iter().any(|(name, commands)| {
        *name == program && first.is_some_and(|first| commands.contains(&first))
    });
    let runs = |word: &Word| RUNS.iter().any(|flag| word.text.starts_with(flag));
    (READERS.contains(&program) || reading) && !rest.iter().any(runs)
}

/// `command` without the here documents given to a language, and the text of
/// each: its code, which the shell does not read.
fn without_code(command: &str) -> (String, Vec<String>) {
    let mut kept = String::with_capacity(command.len());
    let mut code = Vec::new();
    let mut open: Option<(String, String)> = None;
    for line in command.split_inclusive('\n') {
        match &mut open {
            Some((end, text)) => {
                if line.trim() != end {
                    text.push_str(line);
                    continue;
                }
                code.push(std::mem::take(text));
                open = None;
                kept.push_str(line);
            }
            None => {
                kept.push_str(line);
                open = given_code(line).map(|end| (end, String::new()));
            }
        }
    }
    code.extend(open.map(|(_, text)| text));
    code.retain(|text| !text.trim().is_empty());
    (kept, code)
}

/// The word that ends the here document `line` gives to a language.
fn given_code(line: &str) -> Option<String> {
    let (before, after) = line.split_once("<<")?;
    if after.starts_with('<') {
        return None;
    }
    let command = before.rsplit(['|', ';', '&', '(']).next()?;
    let mut words = command.split_whitespace();
    let is_language = |word: &str| LANGUAGES.contains(&word.rsplit('/').next().unwrap_or(word));
    if !words.any(is_language) {
        return None;
    }
    let after = after.trim_start_matches(['-', ' ', '\t', '\'', '"', '\\']);
    let is_word = |c: &char| c.is_alphanumeric() || *c == '_';
    let end: String = after.chars().take_while(is_word).collect();
    (!end.is_empty()).then_some(end)
}

#[cfg(test)]
mod tests;
