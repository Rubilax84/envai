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
mod nested;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use assigned::Assigned;
use nested::Nested;

use super::disk::{Disk, Is, Program, Stands};
use super::names::{CODEX_MARK, Link};
use super::once::Once;
use super::runs::{self, Use};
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
    /// The file is a script, whose own folder `$0` names, and whose own
    /// lines lead only to the files it sources or gives an interpreter.
    pub script: bool,
    /// What the shell that reads it knows.
    pub shells: Shells,
}

/// What a command names.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Named {
    /// Each file there to read, by its real path, once; and whether it runs.
    pub files: Vec<(PathBuf, bool)>,
    /// Those of `files` whose lines a shell runs, whatever their names.
    pub scripts: HashSet<PathBuf>,
    /// What runs that envai cannot read before it does, as written.
    pub unread: Vec<String>,
    /// Those of `files` named through a link, by the link's name and what
    /// it leads to.
    pub links: Vec<Link>,
    /// It holds commands inside one another, and not all of them were read.
    pub deep: bool,
}

/// The project's folder, as Claude and Gemini name it to their hooks.
const PROJECT: [&str; 4] = [
    "${CLAUDE_PROJECT_DIR}",
    "$CLAUDE_PROJECT_DIR",
    "${GEMINI_PROJECT_DIR}",
    "$GEMINI_PROJECT_DIR",
];
/// The variables that name a plugin's own folder: Claude's and Gemini's.
const PLUGIN_ROOT: [&str; 3] = [
    "${CLAUDE_PLUGIN_ROOT}",
    "$CLAUDE_PLUGIN_ROOT",
    "${extensionPath}",
];
/// The same as Codex names it to the hooks of a plugin with a manifest of
/// Codex's; elsewhere, and in a script, a variable like any other.
const CODEX_ROOT: [&str; 2] = ["${PLUGIN_ROOT}", "$PLUGIN_ROOT"];
/// How a script names its own folder.
const OWN_FOLDER: [&str; 6] = [
    "$(dirname \"$0\")",
    "$(dirname $0)",
    "$(dirname \"${BASH_SOURCE[0]}\")",
    "$(dirname \"$BASH_SOURCE\")",
    "${BASH_SOURCE%/*}",
    "${0%/*}",
];

/// What `command`, written in `at`, names.
pub fn named(command: &str, at: &At) -> Named {
    let mut naming = Naming::of(command);
    naming.line(command, at, &Assigned::default(), 0);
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
            script: false,
            shells: Shells::here(),
        }
    }
}

/// What the commands of a line before one leave it.
#[derive(Default)]
struct State {
    cwd: Cwd,
    /// The folder was gone to by a variable the line sets itself.
    moved: bool,
    assigned: Assigned,
}

impl State {
    /// After a `cd` to `dir`.
    fn goes(&mut self, dir: Option<&Word>, at: &At) {
        let further = dir.is_some_and(|dir| is_relative(&dir.text));
        let set = match dir {
            Some(dir) => self.assigned.names(&dir.text),
            None => self.assigned.home(),
        };
        self.moved = set || self.moved && further;
        self.cwd = gone_to(dir, &self.cwd, at);
    }

    /// Whether `word` may name another file than it seems to: by what the
    /// line set.
    fn doubts(&self, word: &Word) -> bool {
        self.assigned.names(&word.text) || self.moved && is_relative(&word.text)
    }
}

/// Whether a path as written starts from the folder it is read in.
pub fn is_relative(text: &str) -> bool {
    !text.starts_with(['/', '~', '$'])
}

/// The folder the rest of a line runs in.
#[derive(Default)]
enum Cwd {
    #[default]
    /// Where the agent runs it: the places of `At`.
    Usual,
    At(PathBuf),
    /// Gone to by a path envai cannot know.
    Unknown,
}

/// What a word was found to be.
enum Found {
    /// Files there to read.
    Files(There),
    /// A program, left alone.
    Program,
    /// Not there, or no regular file.
    Missing,
    /// A path envai cannot know: a variable, a pattern, `~other`.
    Unknown,
    /// Not a path; or relative where there is no project to look in.
    Nothing,
}

/// What a command names, as its lines are read.
struct Naming {
    files: Vec<(PathBuf, bool)>,
    /// Where each of `files` is among them.
    places: HashMap<PathBuf, usize>,
    scripts: HashSet<PathBuf>,
    unread: Once<String>,
    links: Once<Link>,
    nested: Nested,
}

impl Naming {
    fn of(command: &str) -> Self {
        Self {
            files: Vec::new(),
            places: HashMap::new(),
            scripts: HashSet::new(),
            unread: Once::default(),
            links: Once::default(),
            nested: Nested::of(command),
        }
    }

    /// `before` is what a line around this one sets.
    fn line(&mut self, command: &str, at: &At, before: &Assigned, depth: usize) {
        if !self.nested.reads(command, depth) {
            return;
        }
        let parsed = shell::parse(command);
        let mut state = State {
            assigned: before.clone(),
            ..State::default()
        };
        for (words, part) in parsed.commands.iter().zip(&parsed.parts) {
            // In a script what is not known is its own text's to tell, so there
            // the folder a variable had goes on being followed.
            if !at.script {
                state.assigned.note(words);
            }
            for each in runs::uses(words) {
                // A script's own lines lead only to what it sources or gives
                // an interpreter: its other words are of its own work.
                if at.script && matches!(each, Use::Program(_) | Use::Names(_)) {
                    continue;
                }
                match each {
                    Use::Cd(dir) if *part != Part::Text => state.goes(dir.as_ref(), at),
                    Use::Inner(code, shell) if *part != Part::Text => {
                        let shells = at.shells.given_to(&shell);
                        self.line(&code, &At { shells, ..*at }, &state.assigned, depth + 1);
                    }
                    Use::Cd(_) | Use::Inner(..) => {}
                    Use::Runs(ref word) | Use::Script(ref word) | Use::Program(ref word) => {
                        self.run(word, &each, *part, &state, at);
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
        }
        for inner in &parsed.inner {
            self.line(inner, at, &state.assigned, depth + 1);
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
        let Found::Files(there) = found else {
            return;
        };
        let runs = part != Part::Text;
        for file in there.files {
            self.add(&file, runs);
            let by_shell = match each {
                Use::Script(_) => true,
                Use::Program(_) => at.disk.program(&file.real) == Program::Bare,
                _ => false,
            };
            if runs && by_shell {
                self.scripts.insert(file.real.clone());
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
        Part::Condition | Part::Guarded => matches!(each, Use::Runs(_) | Use::Script(_)),
        Part::Text => false,
    }
}

/// The folder `cd` goes to: home without a word.
fn gone_to(dir: Option<&Word>, cwd: &Cwd, at: &At) -> Cwd {
    let Some(dir) = dir else {
        return Cwd::At(at.bases.home.clone());
    };
    let Ok(text) = expanded(&dir.text, at) else {
        return Cwd::Unknown;
    };
    if dir.globbed {
        return Cwd::Unknown;
    }
    let path = PathBuf::from(&text);
    let candidates = match (path.is_absolute(), cwd) {
        (true, _) => vec![path],
        (false, Cwd::At(here)) => vec![here.join(&path)],
        (false, Cwd::Unknown) => return Cwd::Unknown,
        (false, Cwd::Usual) => usual(at).map(|base| base.join(&path)).collect(),
    };
    let there = candidates.iter().find_map(|path| at.disk.at(path));
    match there.filter(|there| there.is == Is::Folder) {
        Some(folder) => Cwd::At(folder.real.clone()),
        None => Cwd::Unknown,
    }
}

/// The folders a relative path is looked for in, without a `cd`.
fn usual<'a>(at: &'a At) -> impl Iterator<Item = &'a Path> {
    let own = at.file.parent().into_iter();
    own.chain(at.bases.dirs.iter().map(PathBuf::as_path))
}

/// What `word` names. A word that `runs` may name a file without a `/`
/// (`bash guard.sh`); any other only with one.
fn found(word: &Word, cwd: &Cwd, at: &At, runs: bool) -> Found {
    if word.globbed {
        return match runs {
            true => Found::Unknown,
            false => Found::Nothing,
        };
    }
    let text = match expanded(&word.text, at) {
        Ok(text) => text,
        Err(Unknown::NoProject) => return Found::Nothing,
        Err(Unknown::Unknown) if runs => return Found::Unknown,
        Err(Unknown::Unknown) => return Found::Nothing,
    };
    if !runs && !text.contains('/') {
        return Found::Nothing;
    }
    let path = PathBuf::from(&text);
    let candidates: Vec<PathBuf> = match (path.is_absolute(), cwd) {
        (true, _) => vec![path],
        (false, Cwd::At(here)) => vec![here.join(&path)],
        (false, Cwd::Unknown) if runs => return Found::Unknown,
        (false, Cwd::Unknown) => return Found::Nothing,
        (false, Cwd::Usual) => usual(at).map(|base| base.join(&path)).collect(),
    };
    let there = There::of(&candidates, at);
    let relative = !Path::new(&text).is_absolute() && matches!(cwd, Cwd::Usual);
    match (there.files.is_empty(), there.program) {
        (false, _) => Found::Files(there),
        (true, true) => Found::Program,
        (true, false) if relative && at.project().is_none() => Found::Nothing,
        (true, false) => Found::Missing,
    }
}

/// What is there of the paths a word may name.
#[derive(Default)]
struct There {
    /// Each file to read.
    files: Vec<Rc<Stands>>,
    /// A program is there, left alone.
    program: bool,
}

impl There {
    fn of(candidates: &[PathBuf], at: &At) -> Self {
        let mut there = Self::default();
        let project = at.project().and_then(|project| at.disk.real(project));
        for candidate in candidates {
            let Some(found) = at.disk.at(candidate).filter(|found| found.is == Is::File) else {
                continue;
            };
            // A program installed is left alone; one the project brings is
            // read, and found to be no text. Started in `/`, an agent has every
            // program in its project, the envai that reads this among them.
            let brought = project
                .as_ref()
                .is_some_and(|project| found.real.starts_with(project));
            match at.disk.program(&found.real) {
                Program::Itself => there.program = true,
                Program::Other if !brought => there.program = true,
                Program::Other | Program::Bare | Program::No => there.files.push(found),
            }
        }
        there
    }
}

/// Why a word's path cannot be known.
enum Unknown {
    /// It names the project, and there is none (the watch), or it is
    /// another project's.
    NoProject,
    /// A variable envai does not know, or another person's home.
    Unknown,
}

/// `~`, `$HOME`, `$CLAUDE_PROJECT_DIR`, a plugin's folder and, in a
/// script, its own folder put in; unknown where another variable is left.
fn expanded(word: &str, at: &At) -> Result<String, Unknown> {
    let home = at.bases.home.to_string_lossy();
    let mut word = match word.strip_prefix('~') {
        Some(rest) if rest.is_empty() || rest.starts_with('/') => format!("{home}{rest}"),
        Some(_) => return Err(Unknown::Unknown),
        None => word.to_owned(),
    };
    if !word.is_empty() && !word.contains(['$', '`']) {
        return Ok(word);
    }
    for name in ["${HOME}", "$HOME"] {
        word = word.replace(name, &home);
    }
    for name in PROJECT {
        if word.contains(name) {
            let project = at.project().ok_or(Unknown::NoProject)?;
            word = word.replace(name, &project.to_string_lossy());
        }
    }
    if PLUGIN_ROOT.iter().any(|name| word.contains(name)) {
        let root = at.plugin_root().ok_or(Unknown::Unknown)?;
        for name in PLUGIN_ROOT {
            word = word.replace(name, &root.to_string_lossy());
        }
    }
    if !at.script && CODEX_ROOT.iter().any(|name| word.contains(name)) {
        let of_codex = |root: &Rc<Path>| at.disk.real(&root.join(CODEX_MARK)).is_some();
        let root = at.plugin_root().filter(of_codex);
        let root = root.ok_or(Unknown::Unknown)?;
        for name in CODEX_ROOT {
            word = word.replace(name, &root.to_string_lossy());
        }
    }
    if at.script {
        let own = at.file.parent().unwrap_or(Path::new("/")).to_string_lossy();
        for name in OWN_FOLDER {
            word = word.replace(name, &own);
        }
    }
    match word.contains(['$', '`']) || word.is_empty() {
        true => Err(Unknown::Unknown),
        false => Ok(word),
    }
}

impl At<'_> {
    fn plugin_root(&self) -> Option<Rc<Path>> {
        let own = self.disk.plugin_root(self.file);
        own.or_else(|| self.plugin.map(Rc::from))
    }

    /// The project the file's commands run in: none for the settings of a
    /// project other than the one started, which run only where that is
    /// the project (a plugin's own `.gemini/settings.json`, say).
    fn project(&self) -> Option<&Path> {
        let project = self.bases.project.as_deref()?;
        let name = |path: &Path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .map(str::to_owned)
        };
        let settings = name(self.file).is_some_and(|name| name.starts_with("settings"));
        let folder = self.file.parent();
        let agents = folder
            .and_then(name)
            .is_some_and(|name| name == ".claude" || name == ".gemini");
        let owner = folder.and_then(Path::parent);
        let others = settings
            && agents
            && owner.is_some_and(|owner| owner != project && owner != self.bases.home);
        (!others).then_some(project)
    }
}

#[cfg(test)]
mod tests;
