//! The files a command names: the scripts a hook, a status line, a server
//! or a page's on-load command runs, and any other word that is a path to
//! a file that is there. A file that runs must be found and read as text
//! before it runs; what cannot be found (a variable envai does not know, a
//! pattern, a file that is not there) is told of. A program (Mach-O, ELF)
//! is the person's own tool, never read.
//!
//! Where a relative path is looked for: in the folder a `cd` before it went
//! to; else in the folder of the file the command is written in, then in
//! each folder of `Bases::dirs` (the project, then the profile), as the
//! agent runs its hooks and servers in the project and a skill may name
//! its own. Without a project (the watch), a relative path found in none
//! of them is left for a start, which knows the project.

mod assigned;
mod stands;
mod state;

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use stands::{Found, elsewhere, found};
use state::State;

pub use stands::is_relative;

use super::disk::{Disk, Program, Stands};
use super::names::Link;
use super::nested::Nested;
use super::once::Once;
use super::runs::{self, Runner, Use};
use super::script::{Script, Scripts};
use super::shell::{self, Part, Word};
use super::shells::Shells;

/// Where a command's paths start from: `~` is the home folder; a path that
/// does not start at `/` is looked for in each folder of `dirs` (the
/// project, then the profile), as the agent may run it from either.
#[derive(Debug, Clone, Default)]
pub struct Bases {
    pub home: PathBuf,
    pub project: Option<PathBuf>,
    pub dirs: Vec<PathBuf>,
}

/// Where a command is written.
#[derive(Debug, Clone, Copy)]
pub struct At<'a> {
    pub bases: &'a Bases,
    /// What stands at the paths its file names, asked for once.
    pub disk: &'a Disk,
    /// The file it is written in, by the name it is read by.
    pub file: &'a Path,
    /// The plugin it is in by another of its names, where by this one it is
    /// in none.
    pub plugin: Option<&'a Path>,
    pub lines: Lines,
    /// What the shell that reads it knows.
    pub shells: Shells,
}

/// What the lines a command is one of are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lines {
    /// Run by an agent as they stand: each path in them counts.
    Run,
    /// Of a script, whose own folder `$0` names. They lead to the files it
    /// sources, gives an interpreter or runs by their paths; its other words
    /// are of its own work.
    Script,
    /// Code a page shows: read as a script's, but a path in it is mostly
    /// only named.
    Shown,
}

impl Lines {
    /// Whether they lead to what is `used` so; `run` where a shell runs what
    /// stands there first.
    fn lead_to(self, used: &Use, run: bool) -> bool {
        match used {
            Use::Program(_) => self == Self::Run || self == Self::Script && run,
            Use::Names(_) => self == Self::Run,
            _ => true,
        }
    }
}

/// What a command names.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Named {
    /// Each file there to read, by its real path, once; and whether it runs.
    pub files: Vec<(PathBuf, bool)>,
    /// Those of `files` whose lines a shell runs, whatever their names.
    pub scripts: Scripts,
    /// What runs that envai cannot read before it does, as written.
    pub unread: Vec<String>,
    /// Those of `files` named through a link, by the link's name and what
    /// it leads to.
    pub links: Vec<Link>,
    /// It holds commands inside one another, and not all of them were read.
    pub deep: bool,
}

/// What `command`, written in `at`, names.
pub fn named(command: &str, at: &At) -> Named {
    let mut naming = Naming::of(command);
    naming.line(command, at, &State::default(), 0);
    Named {
        files: naming.files,
        scripts: naming.scripts,
        unread: naming.unread.into_all(),
        links: naming.links.into_all(),
        deep: naming.nested.is_cut(),
    }
}

impl<'a> At<'a> {
    /// Of a file read by the name `file`; no script, until said to be.
    pub fn written(
        file: &'a Path,
        plugin: Option<&'a Path>,
        bases: &'a Bases,
        disk: &'a Disk,
    ) -> Self {
        Self {
            bases,
            disk,
            file,
            plugin,
            lines: Lines::Run,
            shells: Shells::here(),
        }
    }
}

/// What a command names, as its lines are read.
struct Naming {
    files: Vec<(PathBuf, bool)>,
    /// Where each of `files` is among them.
    places: HashMap<PathBuf, usize>,
    scripts: Scripts,
    unread: Once<String>,
    links: Once<Link>,
    nested: Nested,
}

impl Naming {
    fn of(command: &str) -> Self {
        Self {
            files: Vec::new(),
            places: HashMap::new(),
            scripts: Scripts::default(),
            unread: Once::default(),
            links: Once::default(),
            nested: Nested::of(command),
        }
    }

    /// `state` is what a line around this one leaves it.
    fn line(&mut self, command: &str, at: &At, state: &State, depth: usize) {
        if !self.nested.reads(command, depth) {
            return;
        }
        let parsed = shell::parse(command);
        let mut state = state.clone();
        let each = parsed.commands.iter().zip(&parsed.parts);
        for ((words, part), uses) in each.zip(runs::all(&parsed)) {
            // In a script what is not known is its own text's to tell, so there
            // the folder a variable had goes on being followed.
            if at.lines == Lines::Run {
                state.assigned.note(words);
            }
            for used in uses {
                self.used(used, *part, &mut state, at, depth);
            }
        }
        let inside = state.inside(at);
        for inner in &parsed.inner {
            self.line(inner, at, &inside, depth + 1);
        }
    }

    /// What a word leads to that is `used` so in a `part` of a line.
    fn used(&mut self, used: Use, part: Part, state: &mut State, at: &At, depth: usize) {
        let run = must_be_read(&used, part, at.shells);
        if !at.lines.lead_to(&used, run) {
            return;
        }
        match used {
            Use::Cd(_) | Use::Inner(..) | Use::Printed(..) if part == Part::Text => {}
            Use::Cd(dir) => state.goes(dir.as_ref(), at),
            Use::Inner(code, shell) => {
                let shells = shell.map_or(at.shells, |shell| at.shells.given_to(&shell));
                self.line(&code, &At { shells, ..*at }, state, depth + 1);
            }
            Use::Printed(word, runner) => {
                if self.nested.reads(&word, depth + 1) {
                    for used in runs::printed(&word, runner) {
                        // What it runs stands where the command itself does.
                        let further = usize::from(matches!(used, Use::Printed(..)));
                        self.used(used, part, state, at, depth + further);
                    }
                }
            }
            Use::Runs(ref word, _) | Use::Program(ref word) => {
                self.run(word, &used, part, state, at);
            }
            Use::Names(word) => {
                if let Found::Files(there) = found(&word, &state.cwd, at, false) {
                    for file in there.files {
                        self.add(&file, false);
                    }
                }
            }
        }
    }

    /// What `word` names, which runs in a `part` of a line as `each` says:
    /// told of where it must be read and is not known. What a variable set
    /// on the line would have named is read all the same.
    fn run(&mut self, word: &Word, each: &Use, part: Part, state: &State, at: &At) {
        let found = found(word, &state.cwd, at, true);
        let lost = matches!(found, Found::Missing | Found::Unknown);
        if must_be_read(each, part, at.shells) && (lost || state.doubts(word)) {
            self.unread.push(word.text.clone());
        }
        let mut files = match found {
            Found::Files(there) => there.files,
            _ => Vec::new(),
        };
        files.extend(elsewhere(word, state.before(word), at));
        let runs = part != Part::Text;
        for file in files {
            let program = match each {
                Use::Program(_) => Some(at.disk.program(&file.real)),
                _ => None,
            };
            if at.lines == Lines::Script && program == Some(Program::Other) {
                // What a script runs may be a program its project brings.
                continue;
            }
            self.add(&file, runs);
            let script = match each {
                Use::Runs(_, Runner::Script(script)) => Some(*script),
                _ => (program == Some(Program::Bare)).then_some(Script::Shell),
            };
            if let Some(script) = script.filter(|_| runs) {
                self.scripts.note(&file.real, script);
            }
        }
    }

    fn add(&mut self, file: &Stands, runs: bool) {
        self.links.extend(file.link.clone());
        match self.places.get(&file.real) {
            Some(&at) => self.files[at].1 |= runs,
            None => {
                self.places.insert(file.real.clone(), self.files.len());
                self.files.push((file.real.clone(), runs));
            }
        }
    }
}

/// Whether what `each` names has to be found, in a part of a line: a
/// condition's first word is a value to a shell that knows conditions, and a
/// text runs nothing.
fn must_be_read(each: &Use, part: Part, shells: Shells) -> bool {
    match part {
        Part::Command => true,
        Part::Condition if !shells.now => true,
        Part::Condition | Part::Guarded => matches!(each, Use::Runs(..)),
        Part::Text => false,
    }
}

#[cfg(test)]
mod tests;
