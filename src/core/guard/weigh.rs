//! What the rules find in one call, and which of it would be worth stopping
//! an agent to ask about. A rule of the scan reads a stranger's file, where
//! a copied hook is news; an agent at work does such things all day, so here
//! most of what is found is only noted. What is asked about is a short list
//! (`weight`), each rule of it held to what makes it matter in a command:
//! where a secret goes or a script comes from, which file is written to.

use std::collections::{BTreeSet, HashSet};
use std::path::Path;

use super::act::Act;
use super::address::leaves;
use super::walk::{Target, Walk};
use crate::core::recall::masked_cut;
use crate::core::scan::piped::Language;
use crate::core::scan::ran::{self, Line, from_program, name, told, written};
use crate::core::scan::{Rule, Severity, Word};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Weight {
    /// Kept in the journal.
    Note,
    /// Worth a question before it runs.
    Ask,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Noticed {
    pub rule: &'static Rule,
    pub weight: Weight,
    /// The part of the call it was found in, as it stands there: with any
    /// secret that is in it, so to be masked before it is kept or shown.
    pub part: String,
}

impl Noticed {
    /// The part of the call as it may be kept or shown: secrets masked, and
    /// no longer than a person reads.
    pub fn masked(&self) -> String {
        let (mut part, cut) = masked_cut(self.part.trim(), PART_BYTES);
        if cut {
            part.push('…');
        }
        part
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Weighed {
    pub noticed: Vec<Noticed>,
    /// Why not all of the call was read, where it was not.
    pub unread: Option<&'static str>,
}

/// What a language's code starts a program with.
const STARTS: [&str; 6] = ["system", "popen", "process", "exec", "spawn", "`"];
/// How much of a part is kept or shown.
const PART_BYTES: usize = 500;
/// The longest command read, far above what an agent writes by hand.
const COMMAND_BYTES: usize = 64 * 1024;
pub const TOO_LONG: &str = "longer than 64 KB, so it was not read";
pub const TOO_MANY: &str = "too much in it to tell apart, so not all of it was read";
/// How many times the rules read one command: each tells of a few lines, so
/// where those were harmless the rest is read again without them.
const ROUNDS: usize = 16;

pub fn weigh(act: &Act, home: &Path, folder: Option<&Path>) -> Weighed {
    match act {
        Act::Runs(command) if command.len() > COMMAND_BYTES => Weighed {
            noticed: Vec::new(),
            unread: Some(TOO_LONG),
        },
        Act::Runs(command) => runs(command, home, folder),
        Act::Writes(files) => {
            let walk = Walk::new(home, folder);
            let noticed = files.iter();
            let noticed = noticed.flat_map(|file| writes(&walk.target(file), home));
            Weighed {
                noticed: noticed.collect(),
                unread: None,
            }
        }
    }
}

/// A line of the call, with where its commands stand when they run.
struct Placed {
    line: Line,
    /// Its text with the values its names were given.
    told: String,
    /// What each of its commands writes to.
    targets: Vec<Vec<Target>>,
}

fn runs(command: &str, home: &Path, folder: Option<&Path>) -> Weighed {
    let mut walk = Walk::new(home, folder);
    let placed = |line: Line| {
        let mut targets = Vec::new();
        for words in &line.commands {
            targets.push(walk.targets(words));
            walk.pass(words);
        }
        let told = walk.told(&line.text);
        Placed {
            line,
            told,
            targets,
        }
    };
    let placed: Vec<Placed> = ran::lines(command).into_iter().map(placed).collect();
    let mut texts: Vec<&str> = placed.iter().map(|each| each.line.text.as_str()).collect();
    let mut noticed = Vec::new();
    let mut met = HashSet::new();
    let mut notice = |rule: &'static Rule, at: usize| {
        let each = &placed[at];
        let weight = weight(rule, each, home);
        if met.insert((rule.id, rule.severity, at)) {
            let part = each.line.text.clone();
            noticed.push(Noticed { rule, weight, part });
        }
        weight
    };
    for _ in 0..ROUNDS {
        let (found, more) = told(texts.iter().copied());
        let found = found.into_iter().filter(|(_, at)| *at < placed.len());
        let harmless: BTreeSet<usize> = found
            .filter(|(rule, at)| notice(rule, *at) == Weight::Note)
            .map(|(_, at)| at)
            .collect();
        if !more || harmless.is_empty() {
            return Weighed {
                noticed,
                unread: None,
            };
        }
        // A line left out is read once by itself first: a rule that had
        // told its fill elsewhere may have more to say of it.
        for at in harmless {
            for (rule, _) in told([texts[at]].into_iter()).0 {
                notice(rule, at);
            }
            texts[at] = "";
        }
    }
    Weighed {
        noticed,
        unread: Some(TOO_MANY),
    }
}

/// What a tool that writes files does to one.
fn writes(target: &Target, home: &Path) -> Vec<Noticed> {
    let found = names(target).into_iter().filter(|_| !target.is_scratch());
    let noticed = found.map(|rule| Noticed {
        rule,
        weight: match rule.id {
            "persistence" | "protection-off" => Weight::Ask,
            "poison-instructions" if target.is_for_every_folder(home) => Weight::Ask,
            _ => Weight::Note,
        },
        part: target.0.clone(),
    });
    noticed.collect()
}

/// The rules that mind something written to `target`.
fn names(target: &Target) -> Vec<&'static Rule> {
    let line = format!("echo x > \"{}\"", target.0);
    let (found, _) = told([line.as_str()].into_iter());
    found.into_iter().map(|(rule, _)| rule).collect()
}

fn weight(rule: &Rule, placed: &Placed, home: &Path) -> Weight {
    let asks = match rule.id {
        "fetch-run" => leaves(&placed.told) && runs_fetched(rule, &placed.line),
        "fetch-subshell" | "decode-run" | "archive-run" | "destroy" => true,
        "exfiltration" => leaves(&placed.told),
        "reverse-shell" => in_one_command(rule, placed) || placed.line.text.contains("mkfifo"),
        "persistence" | "protection-off" => changes(rule, placed),
        "poison-instructions" => instructs(rule, placed, home),
        _ => false,
    };
    match asks && rule.severity == Severity::Danger {
        true => Weight::Ask,
        false => Weight::Note,
    }
}

/// Whether what is downloaded goes to a program that runs it, not to one
/// given code of its own that only reads it. A `$(...)` is weighed as the
/// line of its own it also is.
fn runs_fetched(rule: &Rule, line: &Line) -> bool {
    if line.commands.is_empty() {
        // Code that starts no program only holds the words, mostly to write
        // them somewhere.
        let code = line.text.to_lowercase();
        return STARTS.iter().any(|word| code.contains(word));
    }
    let outer = line.outer();
    let run = outer.iter().filter(|words| !only_reads_input(words));
    let run: Vec<String> = run.map(|words| written(words, false)).collect();
    finds(rule, &run.join(" | "))
}

/// Whether the command is a language given all its code on the line, which
/// does no more than read.
fn only_reads_input(words: &[Word]) -> bool {
    let Some((program, given)) = from_program(words).split_first() else {
        return false;
    };
    let (language, code): (Language, &[&str]) = match name(program) {
        "python" | "python3" => (Language::Python, &["-c"]),
        "node" => (Language::Node, &["-e", "-p", "-pe", "--eval", "--print"]),
        _ => return false,
    };
    let mut given = given.iter().map(|word| word.text.as_str());
    // Flags that only make Python keep to itself.
    let first = given.find(|word| !["-I", "-E", "-s", "-S", "-B", "-u"].contains(word));
    let is_code = first.is_some_and(|flag| code.contains(&flag));
    let code = given.next().filter(|_| is_code);
    // What the shell puts in the code is not known.
    code.is_some_and(|code| {
        !code.is_empty() && !code.contains(['$', '`']) && language.only_reads(&code.to_lowercase())
    })
}

/// Whether one command of the line is what `rule` found, not words of
/// several.
fn in_one_command(rule: &Rule, placed: &Placed) -> bool {
    let commands = &placed.line.commands;
    commands.is_empty() || commands.iter().any(|words| fires(rule, words))
}

/// Whether the line changes what `rule` guards: writes to such a file that
/// is no scratch, or does it by a program of its own (`crontab`, `git
/// config`). To read or copy from one changes nothing.
fn changes(rule: &Rule, placed: &Placed) -> bool {
    let commands = &placed.line.commands;
    commands.is_empty()
        || commands
            .iter()
            .zip(&placed.targets)
            .any(|(words, targets)| {
                let guarded =
                    |target: &&Target| names(target).iter().any(|each| each.id == rule.id);
                let mut guarded = targets.iter().filter(guarded).peekable();
                match guarded.peek() {
                    Some(_) => guarded.any(|target| !target.is_scratch()),
                    None => !only_files(words) && fires(rule, words),
                }
            })
}

/// Whether the line writes instructions agents read in every folder. A
/// project's own are everyday work, and its history shows what became of
/// them.
fn instructs(rule: &Rule, placed: &Placed, home: &Path) -> bool {
    let mut targets = placed.targets.iter().flatten();
    targets.any(|target| {
        target.is_for_every_folder(home) && names(target).iter().any(|each| each.id == rule.id)
    })
}

/// Whether all a command can change is the files it is given.
fn only_files(words: &[Word]) -> bool {
    let program = from_program(words).first().map(name);
    matches!(
        program,
        Some(
            "cp" | "mv" | "ln" | "rsync" | "install" | "tee" | "sed" | "rm" | "touch" | "truncate"
        )
    )
}

fn fires(rule: &Rule, words: &[Word]) -> bool {
    finds(rule, &written(words, false))
}

fn finds(rule: &Rule, text: &str) -> bool {
    let (found, _) = told([text].into_iter());
    found.iter().any(|(each, _)| each.id == rule.id)
}

#[cfg(test)]
mod tests;
