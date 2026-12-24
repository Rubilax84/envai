//! Where the file a word of a command names stands: what is put in for its
//! variables, and the folders it is looked for in.
use super::super::disk::{Is, Program, Stands};
use super::super::names::CODEX_MARK;
use super::super::runs;
use super::super::shell::Word;
use super::{At, Lines};
use std::path::{Path, PathBuf};
use std::rc::Rc;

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
/// The folder of a skill, which Claude puts into the text of its page before
/// anything runs. Only so written: in a script it is a variable like any other.
const SKILL_DIR: &str = "${CLAUDE_SKILL_DIR}";
const SKILL_PAGE: &str = "SKILL.md";
/// How a script names its own folder.
const OWN_FOLDER: [&str; 6] = [
    "$(dirname \"$0\")",
    "$(dirname $0)",
    "$(dirname \"${BASH_SOURCE[0]}\")",
    "$(dirname \"$BASH_SOURCE\")",
    "${BASH_SOURCE%/*}",
    "${0%/*}",
];

/// Whether a path as written starts from the folder it is read in.
pub fn is_relative(text: &str) -> bool {
    !text.starts_with(['/', '~', '$'])
}

/// The folder the rest of a line runs in.
#[derive(Clone, Default, PartialEq, Eq)]
pub enum Cwd {
    #[default]
    /// Where the agent runs it: the places of `At`.
    Usual,
    At(PathBuf),
    /// Gone to by a path envai cannot know.
    Unknown,
}

/// What a word was found to be.
pub enum Found {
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

/// The folders a relative path is looked for in, without a `cd`.
pub fn usual<'a>(at: &'a At) -> impl Iterator<Item = &'a Path> {
    let own = at.file.parent().into_iter();
    own.chain(at.bases.dirs.iter().map(PathBuf::as_path))
}

/// What `word` names. A word that `runs` may name a file without a `/`
/// (`bash guard.sh`); any other only with one.
pub fn found(word: &Word, cwd: &Cwd, at: &At, runs: bool) -> Found {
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
    if runs::is_input(&text) {
        // What stands there now is what envai itself is fed.
        return match runs {
            true => Found::Unknown,
            false => Found::Nothing,
        };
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

/// The files `word` names in the folders of `before`.
pub fn elsewhere(word: &Word, before: &[Cwd], at: &At) -> Vec<Rc<Stands>> {
    if before.is_empty() || runs::is_input(&word.text) {
        return Vec::new();
    }
    let Ok(text) = expanded(&word.text, at) else {
        return Vec::new();
    };
    let path = Path::new(&text);
    let mut candidates = Vec::new();
    for cwd in before {
        match cwd {
            Cwd::At(here) => candidates.push(here.join(path)),
            Cwd::Usual => candidates.extend(usual(at).map(|base| base.join(path))),
            Cwd::Unknown => {}
        }
    }
    There::of(&candidates, at).files
}

/// What is there of the paths a word may name.
#[derive(Default)]
pub struct There {
    /// Each file to read.
    pub files: Vec<Rc<Stands>>,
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
pub enum Unknown {
    /// It names the project, and there is none (the watch), or it is
    /// another project's.
    NoProject,
    /// A variable envai does not know, or another person's home.
    Unknown,
}

/// `~`, `$HOME`, `$CLAUDE_PROJECT_DIR`, a plugin's or a skill's folder and,
/// in a script, its own folder put in; unknown where another variable is left.
pub fn expanded(word: &str, at: &At) -> Result<String, Unknown> {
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
    if at.lines == Lines::Run && CODEX_ROOT.iter().any(|name| word.contains(name)) {
        let of_codex = |root: &Rc<Path>| at.disk.real(&root.join(CODEX_MARK)).is_some();
        let root = at.plugin_root().filter(of_codex);
        let root = root.ok_or(Unknown::Unknown)?;
        for name in CODEX_ROOT {
            word = word.replace(name, &root.to_string_lossy());
        }
    }
    if word.contains(SKILL_DIR) {
        let skill = at.skill_dir().ok_or(Unknown::Unknown)?;
        word = word.replace(SKILL_DIR, &skill.to_string_lossy());
    }
    if at.lines != Lines::Run {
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
    /// The folder of the skill whose page the command is written in.
    fn skill_dir(&self) -> Option<&Path> {
        let page = self.lines != Lines::Script && self.file.file_name()? == SKILL_PAGE;
        page.then(|| self.file.parent())?
    }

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
