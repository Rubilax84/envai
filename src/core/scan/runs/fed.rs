//! What a line has its shells run, past what the words of each command say:
//! what a pipe, a redirection or `exec < file` feeds them, and what is
//! printed as a command line or as a file (`eval "$(cat f)"`, `sh <(cat f)`).

use super::super::shell::{self, Parsed, Redirect, Word};
use super::language::Given;
use super::printed::Outputs;
use super::{Use, given};

/// What each word of each of the commands of a line is, and what a shell
/// among them is fed.
pub fn all(parsed: &Parsed) -> impl Iterator<Item = Vec<Use>> {
    let mut outputs = Outputs::of(parsed);
    // What `exec < file` leaves for the next shell to read.
    let mut standing = Vec::new();
    let each = parsed.commands.iter().zip(&parsed.pipes);
    each.enumerate().map(move |(at, (command, pipe))| {
        let words: Vec<&Word> = plain(command).collect();
        let Given { mut uses, mut fed } = given(&words);
        let mut read: Vec<Use> = read(command).collect();
        if !fed && (pipe.from.is_some() || !read.is_empty()) {
            fed = uses.iter().any(feeds_a_shell);
        }
        // What is put in for a word is made before the redirections are.
        fed |= pipe.from.is_some() && command.iter().any(holds_a_shell);
        if matches!(words.as_slice(), [word] if word.text == "exec") {
            standing.extend(read.iter().cloned());
        }
        match fed {
            true => read.append(&mut standing),
            false => read = read.into_iter().filter_map(named_only).collect(),
        }
        read.append(&mut uses);
        let mut uses = read;
        if fed {
            uses.extend(outputs.fed(*pipe));
        }
        if command.iter().any(is_fed_by_what_is_printed) {
            uses.extend(outputs.of_one(at));
        }
        with_printed(uses)
    })
}

/// What a shell runs of what the command line `code` prints.
pub fn printed(code: &str) -> Vec<Use> {
    let parsed = shell::parse(code);
    with_printed(Outputs::of(&parsed).printed(None))
}

/// `uses`, and what those of them that stand for what a command prints lead
/// to: a command line made by `$(...)`, a file made by `<(...)`.
fn with_printed(mut uses: Vec<Use>) -> Vec<Use> {
    let made = uses.iter().filter_map(|each| match each {
        Use::Program(word) if word.text.starts_with(['`', '$']) => Some(&word.text),
        Use::Script(word) if word.text.starts_with("<(") => Some(&word.text),
        _ => None,
    });
    let made = made.flat_map(|word| shell::parse(word).inner);
    let made: Vec<Use> = made.map(Use::Printed).collect();
    uses.extend(made);
    uses
}

/// Whether a command given as text hands what it is fed on to a shell.
fn feeds_a_shell(used: &Use) -> bool {
    matches!(used, Use::Inner(code, _) if has_shell_to_feed(code))
}

/// Whether a word is `>(...)` with a shell in it that runs what it is fed.
fn is_fed_by_what_is_printed(word: &Word) -> bool {
    word.text.starts_with(">(") && feeds_a_shell_within(word)
}

/// Whether a word holds `$(...)` or `<(...)` with a shell in it that runs
/// what the command of the word is fed.
fn holds_a_shell(word: &Word) -> bool {
    let holds = word.text.contains("$(") || word.text.contains(['`']) || word.text.contains("<(");
    holds && feeds_a_shell_within(word)
}

fn feeds_a_shell_within(word: &Word) -> bool {
    let inner = shell::parse(&word.text).inner;
    inner.iter().any(|code| has_shell_to_feed(code))
}

/// Whether a shell in `code` runs what `code` as a whole is fed.
fn has_shell_to_feed(code: &str) -> bool {
    let parsed = shell::parse(code);
    let mut each = parsed.commands.iter().zip(&parsed.pipes);
    each.any(|(command, pipe)| {
        let words: Vec<&Word> = plain(command).collect();
        pipe.from.is_none() && given(&words).fed
    })
}

/// The words of `command` that are no redirections.
pub(super) fn plain(command: &[Word]) -> impl Iterator<Item = &Word> {
    command.iter().filter(|word| word.redirect.is_none())
}

/// What is only read by a command that runs none of it: a file may be named
/// so, a text is not.
fn named_only(read: Use) -> Option<Use> {
    match read {
        Use::Script(word) => Some(Use::Names(word)),
        _ => None,
    }
}

/// What the redirections of `command` feed it, as what a shell runs.
pub(super) fn read(command: &[Word]) -> impl Iterator<Item = Use> {
    command.iter().filter_map(|word| match word.redirect? {
        Redirect::In => Some(Use::Script(word.clone())),
        Redirect::Text => Some(Use::Inner(word.text.clone(), None)),
        Redirect::Out | Redirect::Other => None,
    })
}
