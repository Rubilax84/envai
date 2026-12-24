//! Where the commands of one call stand and what they write to, as far as
//! their words tell: the values given to names, the folder a `cd` went to,
//! and the files each command changes.

use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};

use crate::core::scan::ran::{assigned, from_program, name};
use crate::core::scan::{Redirect, Word};

/// Places for what is thrown away.
const SCRATCH: [&str; 7] = [
    "/tmp",
    "/private/tmp",
    "/var/tmp",
    "/private/var/tmp",
    "/var/folders",
    "/private/var/folders",
    "/dev/null",
];
/// How a value starts that names a new place among those.
const MADE_SCRATCH: [&str; 3] = ["$(mktemp", "$TMPDIR", "${TMPDIR"];
/// What an agent keeps for itself among its settings: its sessions and what
/// it remembers of them.
const OWN_NOTES: [&str; 2] = [".claude/projects", ".gemini/antigravity-cli/brain"];
const VALUES: usize = 128;
const VALUE_BYTES: usize = 512;
/// How much longer than it was a text may grow by the values put in it.
const TOLD_BYTES: usize = 16 * 1024;

pub struct Walk {
    names: HashMap<String, String>,
    /// None once a `cd` went where the words do not tell.
    folder: Option<PathBuf>,
}

/// A file a command writes to: its path as far as it is known.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target(pub String);

impl Target {
    pub fn is_scratch(&self) -> bool {
        let made = MADE_SCRATCH.iter().any(|start| self.0.starts_with(start));
        let under = |root: &&str| Path::new(&self.0).starts_with(root);
        made || SCRATCH.iter().any(under)
    }
}

impl Target {
    /// Whether it lies among the settings a person has for every folder
    /// (`~/.claude`, `~/.codex`), where no project's history shows a change.
    pub fn is_for_every_folder(&self, home: &Path) -> bool {
        let Ok(inside) = Path::new(&self.0).strip_prefix(home) else {
            return false;
        };
        let hidden = inside.to_string_lossy().starts_with('.');
        hidden && !OWN_NOTES.iter().any(|own| inside.starts_with(own))
    }
}

impl Walk {
    pub fn new(home: &Path, folder: Option<&Path>) -> Self {
        let home = home.to_string_lossy().into_owned();
        Self {
            names: HashMap::from([("HOME".to_owned(), home)]),
            folder: folder.map(Path::to_path_buf),
        }
    }

    /// Goes past `words`: what they set, and where they go. Where that does
    /// not `last`, as in a subshell, neither is known any more.
    pub fn pass(&mut self, words: &[Word], lasts: bool) {
        let run = from_program(words);
        let sets = match run.first().map(name) {
            None => words,
            Some("export" | "local" | "declare" | "readonly") => run,
            Some("cd" | "pushd") => {
                let to = run[1..].iter().find(|word| !word.text.starts_with('-'));
                let to = to.map_or("~", |to| to.text.as_str());
                self.folder = self.placed(to).filter(|_| lasts);
                return;
            }
            // Back to a folder that is not kept here.
            Some("popd") => {
                self.folder = None;
                return;
            }
            Some(_) => return,
        };
        for word in sets {
            let Some((name, value)) = assigned(&word.text) else {
                continue;
            };
            let value = self.told(value);
            let room = self.names.len() < VALUES || self.names.contains_key(name);
            match lasts && room && value.len() <= VALUE_BYTES {
                true => _ = self.names.insert(name.to_owned(), value),
                false => _ = self.names.remove(name),
            }
        }
    }

    /// `text` with each name it holds put in its value, once; a name nobody
    /// gave a value here stays.
    pub fn told(&self, text: &str) -> String {
        let mut told = String::with_capacity(text.len());
        let mut rest = text;
        while let Some(at) = rest.find('$') {
            told.push_str(&rest[..at]);
            rest = &rest[at..];
            let (name, after) = named(rest);
            let room = told.len() < text.len() + TOLD_BYTES;
            match self.names.get(name).filter(|_| room) {
                Some(value) => told.push_str(value),
                None => told.push_str(&rest[..rest.len() - after.len()]),
            }
            rest = after;
        }
        told.push_str(rest);
        told
    }

    pub fn target(&self, word: &str) -> Target {
        let told = self.expanded(word);
        match self.placed(word) {
            Some(path) => Target(path.to_string_lossy().into_owned()),
            None => Target(told),
        }
    }

    /// The files `words` write to or take away.
    pub fn targets(&self, words: &[Word]) -> Vec<Target> {
        let redirected = words.iter().filter(|w| w.redirect == Some(Redirect::Out));
        let mut targets: Vec<&str> = redirected.map(|word| word.text.as_str()).collect();
        let run = from_program(words);
        let given = run.iter().skip(1).filter(|word| word.redirect.is_none());
        let mut given = given
            .map(|word| word.text.as_str())
            .filter(|word| !word.is_empty() && !word.starts_with('-'));
        match run.first().map(name) {
            Some("cp" | "ln" | "rsync" | "install") if !names_folder_first(run) => {
                targets.extend(given.next_back());
            }
            Some("cp" | "ln" | "install" | "mv" | "tee" | "rm" | "touch" | "truncate") => {
                targets.extend(given);
            }
            // The first is what it does to them.
            Some("sed") if edits_in_place(run) => targets.extend(given.skip(1)),
            _ => {}
        }
        targets.into_iter().map(|word| self.target(word)).collect()
    }

    fn expanded(&self, word: &str) -> String {
        let home = || self.names.get("HOME").map_or("~", String::as_str);
        match word.strip_prefix('~') {
            Some(rest) if rest.is_empty() || rest.starts_with('/') => {
                format!("{}{}", home(), self.told(rest))
            }
            _ => self.told(word),
        }
    }

    /// The path `word` names; none where it is not known whole.
    fn placed(&self, word: &str) -> Option<PathBuf> {
        let told = self.expanded(word);
        if told.contains(['$', '`']) {
            return None;
        }
        let path = Path::new(&told);
        let path = match path.is_absolute() {
            true => path.to_path_buf(),
            false => self.folder.as_ref()?.join(path),
        };
        Some(tidied(&path))
    }
}

/// `path` without `.` and `..`, so that no way round names another place
/// than the one it leads to.
fn tidied(path: &Path) -> PathBuf {
    let mut tidied = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => _ = tidied.pop(),
            part => tidied.push(part),
        }
    }
    tidied
}

/// Whether where to is given by a flag, not last (`cp -t folder file`).
fn names_folder_first(run: &[Word]) -> bool {
    let flag = |word: &Word| {
        word.text.starts_with("--target-directory")
            || word.text.starts_with("-t") && name(&run[0]) != "rsync"
    };
    run.iter().any(flag)
}

fn edits_in_place(run: &[Word]) -> bool {
    let flag = |word: &Word| word.text.starts_with("-i") || word.text.starts_with("--in-place");
    run.iter().any(flag)
}

/// The name `text`, which starts at a `$`, puts in, and what comes after it.
fn named(text: &str) -> (&str, &str) {
    let rest = &text[1..];
    let end = |text: &str| {
        text.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .unwrap_or(text.len())
    };
    if let Some(inside) = rest.strip_prefix('{') {
        let (name, after) = inside.split_at(end(inside));
        if let Some(after) = after.strip_prefix('}') {
            return (name, after);
        }
        return ("", rest);
    }
    rest.split_at(end(rest))
}

#[cfg(test)]
mod tests;
