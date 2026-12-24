//! Which of what the rules find in a call is worth a question. A rule of
//! the scan reads a stranger's file, where a copied hook is news; an agent
//! at work does such things all day, so most of what is found is only noted.
//! What is asked about is a short list, each rule of it held to what makes
//! it matter in a command: where a secret goes or a script comes from, which
//! file is written to.

use std::path::Path;

use super::address::leaves;
use super::walk::{Target, Walk};
use super::weigh::Weight;
use crate::core::scan::piped::Language;
use crate::core::scan::ran::{Line, from_program, name, told, written};
use crate::core::scan::{Rule, Severity, Word};

/// What a language's code starts a program with.
const STARTS: [&str; 6] = ["system", "popen", "process", "exec", "spawn", "`"];
/// How many of the files a line writes to are looked at one by one.
const TARGETS: usize = 256;

/// A line of the call, with where its commands stand when they run.
pub struct Placed {
    pub line: Line,
    /// Whether it reaches past this computer and its network.
    leaves: bool,
    /// What each of its commands writes to.
    targets: Vec<Vec<Target>>,
}

impl Placed {
    /// `line` where `walk` stands, which goes past it.
    pub fn of(line: Line, walk: &mut Walk) -> Self {
        let mut targets = Vec::new();
        let mut words = Vec::new();
        for command in &line.commands {
            targets.push(walk.targets(command));
            words.push(command.iter().map(|word| walk.told(&word.text)).collect());
            walk.pass(command, line.lasts);
        }
        let leaves = leaves(&walk.told(&line.text), &words);
        Self {
            line,
            leaves,
            targets,
        }
    }

    /// What `rule`, found in the line, is worth.
    pub fn weight(&self, rule: &Rule, home: &Path) -> Weight {
        let asks = match rule.id {
            "fetch-run" => self.leaves && runs_fetched(rule, &self.line),
            "decode-run" | "archive-run" | "destroy" => true,
            "fetch-subshell" | "exfiltration" => self.leaves,
            "reverse-shell" => in_one_command(rule, self) || self.line.text.contains("mkfifo"),
            "persistence" | "protection-off" => changes(rule, self),
            "poison-instructions" => instructs(rule, self, home),
            _ => false,
        };
        match asks && rule.severity == Severity::Danger {
            true => Weight::Ask,
            false => Weight::Note,
        }
    }
}

/// What a tool that writes files does to one.
pub fn of_write(target: &Target, home: &Path) -> Vec<(&'static Rule, Weight)> {
    let found = names(target).into_iter().filter(|_| !target.is_scratch());
    let weighed = found.map(|rule| match rule.id {
        "persistence" | "protection-off" => (rule, Weight::Ask),
        "poison-instructions" if target.is_for_every_folder(home) => (rule, Weight::Ask),
        _ => (rule, Weight::Note),
    });
    weighed.collect()
}

/// The rules that mind something written to `target`.
fn names(target: &Target) -> Vec<&'static Rule> {
    let line = format!("echo x > \"{}\"", target.0);
    let (found, _) = told([line.as_str()].into_iter());
    found.into_iter().map(|(rule, _)| rule).collect()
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
    let count: usize = placed.targets.iter().map(Vec::len).sum();
    commands.is_empty()
        || count > TARGETS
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
    // One past the many that are looked at is taken for such a file.
    targets.clone().count() > TARGETS
        || targets.any(|target| {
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
