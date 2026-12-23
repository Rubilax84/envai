//! What a line has its shells, and the programs of other languages, run past
//! what the words of each command say: what a pipe, a redirection or
//! `exec < file` feeds them, and what is printed as a command line or as a
//! file (`eval "$(cat f)"`, `sh <(cat f)`).

use std::collections::HashMap;

use super::super::shell::{self, Parsed, Redirect, Word};
use super::language::Given;
use super::printed::Outputs;
use super::{Runner, Use, given, script};

/// What each word of each of the commands of a line is, and what those among
/// them that run what they are fed are given so.
pub fn all(parsed: &Parsed) -> impl Iterator<Item = Vec<Use>> {
    let mut outputs = Outputs::of(parsed);
    let mut standing = Standing::default();
    let each = parsed.commands.iter().zip(&parsed.pipes);
    each.enumerate().map(move |(at, (command, pipe))| {
        let words: Vec<&Word> = plain(command).collect();
        let Given {
            uses: own,
            fed: mut runner,
        } = given(&words);
        let read: Vec<Use> = read(command).collect();
        let piped = pipe.from.is_some();
        if runner.is_none() && (piped || !read.is_empty()) {
            runner = own.iter().filter_map(runner_of_a_text).max();
        }
        if piped {
            // What is put in for a word is made before the redirections are.
            runner = runner.max(command.iter().filter_map(runner_in_a_word).max());
        }
        if matches!(words.as_slice(), [word] if word.text == "exec") {
            standing.add(&read);
        }
        let mut uses = match runner {
            Some(runner) => {
                let mut uses = runner.fed(read);
                uses.extend(standing.take(runner));
                uses
            }
            None => read.into_iter().filter_map(named_only).collect(),
        };
        uses.extend(own);
        if let Some(runner) = runner {
            uses.extend(outputs.fed(*pipe, runner));
        }
        let given = command.iter().filter_map(runner_of_what_is_printed);
        if let Some(runner) = given.max() {
            uses.extend(outputs.of_one(at, runner));
        }
        with_printed(uses)
    })
}

/// What `exec < file` leaves for the next that runs what it is fed: once for
/// each kind of them.
#[derive(Default)]
struct Standing(HashMap<Runner, Vec<Use>>);

impl Standing {
    fn add(&mut self, read: &[Use]) {
        for runner in Runner::EACH {
            let fed = runner.fed(read.to_vec());
            self.0.entry(runner).or_default().extend(fed);
        }
    }

    fn take(&mut self, runner: Runner) -> Vec<Use> {
        self.0.remove(&runner).unwrap_or_default()
    }
}

/// What a `runner` runs of what the command line `code` prints.
pub fn printed(code: &str, runner: Runner) -> Vec<Use> {
    let parsed = shell::parse(code);
    with_printed(Outputs::of(&parsed).printed(None, runner))
}

/// `uses`, and what those of them that stand for what a command prints lead
/// to: a command line made by `$(...)`, a file made by `<(...)`.
fn with_printed(mut uses: Vec<Use>) -> Vec<Use> {
    let made = uses.iter().filter_map(|each| match each {
        Use::Program(word) if word.text.starts_with(['`', '$']) => Some((word, Runner::SHELL)),
        Use::Runs(word, runner) if word.text.starts_with("<(") => Some((word, *runner)),
        _ => None,
    });
    let made = made.flat_map(|(word, runner)| runner.printed(&word.text));
    let made: Vec<Use> = made.collect();
    uses.extend(made);
    uses
}

/// Who runs what a command given as text hands on to it.
fn runner_of_a_text(used: &Use) -> Option<Runner> {
    match used {
        Use::Inner(code, _) => runner_in(code),
        _ => None,
    }
}

/// Who in `>(...)`, where a word is one, runs what it is fed.
fn runner_of_what_is_printed(word: &Word) -> Option<Runner> {
    let is = word.text.starts_with(">(");
    is.then(|| runner_within(word)).flatten()
}

/// Who in the `$(...)` or `<(...)` a word holds runs what the command of the
/// word is fed.
fn runner_in_a_word(word: &Word) -> Option<Runner> {
    let holds = word.text.contains("$(") || word.text.contains(['`']) || word.text.contains("<(");
    holds.then(|| runner_within(word)).flatten()
}

fn runner_within(word: &Word) -> Option<Runner> {
    let inner = shell::parse(&word.text).inner;
    inner.iter().filter_map(|code| runner_in(code)).max()
}

/// Who in `code` runs what `code` as a whole is fed.
fn runner_in(code: &str) -> Option<Runner> {
    let parsed = shell::parse(code);
    let each = parsed.commands.iter().zip(&parsed.pipes);
    let first = each.filter(|(_, pipe)| pipe.from.is_none());
    let runners = first.filter_map(|(command, _)| {
        let words: Vec<&Word> = plain(command).collect();
        given(&words).fed
    });
    runners.max()
}

/// The words of `command` that are no redirections.
pub(super) fn plain(command: &[Word]) -> impl Iterator<Item = &Word> {
    command.iter().filter(|word| word.redirect.is_none())
}

/// What is only read by a command that runs none of it: a file may be named
/// so, a text is not.
fn named_only(read: Use) -> Option<Use> {
    match read {
        Use::Runs(word, _) => Some(Use::Names(word)),
        _ => None,
    }
}

/// What the redirections of `command` feed it, as what a shell runs.
pub(super) fn read(command: &[Word]) -> impl Iterator<Item = Use> {
    command.iter().filter_map(|word| match word.redirect? {
        Redirect::In => Some(script(word.clone())),
        Redirect::Text => Some(Use::Inner(word.text.clone(), None)),
        Redirect::Out | Redirect::Other => None,
    })
}
