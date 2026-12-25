//! What a call does outside this computer: which kind of thing it is and who
//! gets it, and nothing else. A command's text, a letter's words, a header or
//! a query never come out of here: every name is taken from a place known to
//! hold one, and only where it looks like one.

use serde::{Deserialize, Serialize};

use super::walk::Walk;
use crate::core::recall::masked_cut;
use crate::core::scan::Word;
use crate::core::scan::ran::{from_program, lines, name};

mod forge;
mod git;
mod given;
pub mod mcp;
mod place;
mod registry;
mod web;

/// The most kept of one call.
const MOST: usize = 20;
/// How much of a name is kept.
const NAME_BYTES: usize = 200;
/// Shells, which may be given a script in one word.
const SHELLS: [&str; 4] = ["sh", "bash", "zsh", "dash"];
/// Programs that run the one named after their own flags and numbers.
const WRAPPERS: [&str; 5] = ["timeout", "gtimeout", "nice", "caffeinate", "xargs"];
/// How deep a script or a command inside another is read.
const DEPTH: usize = 3;

/// What is done, the hardest to take back first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    MakePublic,
    Publish,
    ForcePush,
    ForceWithLease,
    Delete,
    Push,
    Change,
    Send,
    Mcp,
    /// One a later envai knows: its record is still read.
    #[serde(other)]
    Other,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Self::MakePublic => "make-public",
            Self::Publish => "publish",
            Self::ForcePush => "force-push",
            Self::ForceWithLease => "force-with-lease",
            Self::Delete => "delete",
            Self::Push => "push",
            Self::Change => "change",
            Self::Send => "send",
            Self::Mcp => "mcp",
            Self::Other => "other",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Outward {
    pub kind: Kind,
    /// Who gets it; none where the call does not say it in a known way.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
}

impl Outward {
    /// `to` is kept masked and cut, and only where all its words are names.
    fn new(kind: Kind, to: Option<String>) -> Self {
        let to = to.filter(|to| to.split(' ').all(is_name)).map(|to| {
            let (mut kept, cut) = masked_cut(&to, NAME_BYTES);
            if cut {
                kept.push('…');
            }
            kept
        });
        Self { kind, to }
    }
}

/// Whether `text` can be the name of a host, a branch, a repository or the
/// like: no spaces, quotes or codes, and nothing a shell would still put in.
fn is_name(text: &str) -> bool {
    let fits = |c: char| c.is_alphanumeric() || "._-/@+#:".contains(c);
    !text.is_empty() && text.chars().all(fits)
}

/// What `commands` do outside, each command with its values put in.
pub fn of<'a>(commands: impl IntoIterator<Item = &'a Vec<Word>>) -> Vec<Outward> {
    let mut found = Vec::new();
    for words in commands {
        add(words, 0, &mut found);
    }
    found
}

fn add(words: &[Word], depth: usize, found: &mut Vec<Outward>) {
    let run = from_program(words);
    let Some((program, given)) = run.split_first() else {
        return;
    };
    let program = name(program);
    if WRAPPERS.contains(&program) && depth < DEPTH {
        let is_named = |word: &Word| {
            word.text
                .starts_with(|c: char| c.is_alphabetic() || c == '/')
        };
        let at = given.iter().position(is_named).unwrap_or(given.len());
        return add(&given[at..], depth + 1, found);
    }
    if let Some(script) = script(program, given) {
        if depth < DEPTH {
            add_script(&script, depth + 1, found);
        }
        return;
    }
    let (program, given) = match given {
        // A module run by its name (`python3 -m twine`).
        [flag, module, given @ ..] if program.starts_with("python") && flag.text == "-m" => {
            (module.text.as_str(), given)
        }
        given => (program, given),
    };
    for each in by_program(program, given) {
        if found.len() < MOST && !found.contains(&each) {
            found.push(each);
        }
    }
}

fn by_program(program: &str, given: &[Word]) -> Vec<Outward> {
    match program {
        "git" => git::of(given),
        "gh" | "glab" => forge::of(given).into_iter().collect(),
        "npm" | "pnpm" | "yarn" | "bun" => registry::of_npm(given).into_iter().collect(),
        "cargo" => registry::of_cargo(given).into_iter().collect(),
        "twine" | "uv" | "poetry" | "gem" => {
            registry::of_other(program, given).into_iter().collect()
        }
        "docker" | "podman" => registry::of_images(given),
        "curl" => web::of_curl(given),
        "wget" => web::of_wget(given),
        "scp" | "rsync" => web::of_copy(program, given).into_iter().collect(),
        _ => Vec::new(),
    }
}

/// The script a shell is given in a word of its own.
fn script(program: &str, given: &[Word]) -> Option<String> {
    if program == "eval" {
        let words: Vec<&str> = given.iter().map(|word| word.text.as_str()).collect();
        return Some(words.join(" "));
    }
    let is_code = |word: &Word| {
        let letters = word.text.strip_prefix('-');
        letters.is_some_and(|letters| !letters.starts_with('-') && letters.contains('c'))
    };
    let at = given.iter().position(is_code)?;
    let script = given.get(at + 1).filter(|_| SHELLS.contains(&program))?;
    Some(script.text.clone())
}

/// A script is a shell of its own: of the names set around it, those in it
/// are already put in.
fn add_script(script: &str, depth: usize, found: &mut Vec<Outward>) {
    let mut walk = Walk::new("~".as_ref(), None);
    for line in lines(script) {
        for words in &line.commands {
            add(&walk.words(words), depth, found);
            walk.pass(words, line.lasts);
        }
    }
}

#[cfg(test)]
mod tests;
