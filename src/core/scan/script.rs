//! The files whose lines a shell runs, whatever their names: given to the
//! shell itself, or to `make`, which gives it the lines of its recipes.

use std::borrow::Cow;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// How a shell comes to run the lines of a file. Those of a makefile are
/// read as a script's, and more is seen in them: of the two it is the
/// greater.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Script {
    Shell,
    Make,
}

/// Whether `program` is one that reads makefiles.
pub fn is_make(program: &str) -> bool {
    matches!(program, "make" | "gmake")
}

/// Such files, by their real paths.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Scripts(HashMap<PathBuf, Script>);

impl Scripts {
    pub fn note(&mut self, path: &Path, script: Script) {
        match self.0.get_mut(path) {
            Some(known) => *known = script.max(*known),
            None => _ = self.0.insert(path.to_path_buf(), script),
        }
    }

    pub fn of(&self, path: &Path) -> Option<Script> {
        self.0.get(path).copied()
    }

    /// How much is known of them: more, once a file is found to be more.
    pub fn count(&self) -> usize {
        let makefiles = self.0.values().filter(|script| **script == Script::Make);
        self.0.len() + makefiles.count()
    }

    #[cfg(test)]
    pub fn paths(&self) -> impl Iterator<Item = &PathBuf> {
        self.0.keys()
    }
}

/// The signs `make` takes off the start of a recipe's line, and what may
/// stand between them.
const SIGNS: [char; 5] = ['@', '-', '+', ' ', '\t'];
/// What names the sign a recipe's lines start with in place of a tab.
const PREFIX: &str = ".RECIPEPREFIX";

impl Script {
    /// The lines of `text` as the shell is given them.
    pub fn lines(self, text: &str) -> Cow<'_, str> {
        match self {
            Self::Shell => Cow::Borrowed(text),
            Self::Make => Cow::Owned(recipes(text)),
        }
    }
}

/// `text` without the signs before the commands of its recipes. A line that
/// goes on from the one before it (`\`) starts none.
fn recipes(text: &str) -> String {
    let mut told = String::with_capacity(text.len());
    let mut prefix = '\t';
    let mut goes_on = false;
    for line in text.split_inclusive('\n') {
        let (before, command) = match goes_on {
            true => (line, ""),
            false => split(line, prefix),
        };
        told.push_str(before);
        told.push_str(command.trim_start_matches(SIGNS));
        if !goes_on {
            prefix = prefix_in(line).unwrap_or(prefix);
        }
        let end = line.trim_end_matches(['\n', '\r']);
        goes_on = (end.len() - end.trim_end_matches('\\').len()) % 2 == 1;
    }
    told
}

/// What stands before the command on a line, and the command: all after a
/// tab or the `prefix`, or after the `;` of a rule (`all: ; @echo x`).
fn split(line: &str, prefix: char) -> (&str, &str) {
    if let Some(command) = line.strip_prefix(['\t', prefix]) {
        return ("", command);
    }
    match line.find(';') {
        Some(at) if line[..at].contains(':') => line.split_at(at + 1),
        _ => (line, ""),
    }
}

/// The sign that `line` has the recipes after it start with, if it does.
fn prefix_in(line: &str) -> Option<char> {
    let (_, sign) = line.trim_start().strip_prefix(PREFIX)?.split_once('=')?;
    sign.trim_start().chars().next()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_signs_before_a_recipes_command_are_taken_off() {
        for (text, told) in [
            ("a:\n\t@sh x\n", "a:\nsh x\n"),
            ("a:\n\t-sh x\n\t+sh y", "a:\nsh x\nsh y"),
            ("\t@-+sh x", "sh x"),
            ("\t @ - sh x", "sh x"),
            ("\tsh -x @y", "sh -x @y"),
            ("\t@\n\tsh x\n", "\nsh x\n"),
            ("a: b ; @sh x\n", "a: b ;sh x\n"),
            ("\t@sh x; @y", "sh x; @y"),
            // No recipe's.
            ("@sh x\n-sh y\n", "@sh x\n-sh y\n"),
            ("A = b; @c\n", "A = b; @c\n"),
            // The line before it goes on.
            ("\t@sh \\\n\t-x y\n\t@z", "sh \\\n\t-x y\nz"),
            ("\tsh \\\r\n\t-x y\r\n", "sh \\\r\n\t-x y\r\n"),
            ("\techo \\\\\n\t@z", "echo \\\\\nz"),
            // Another sign than a tab.
            (
                ".RECIPEPREFIX = >\n>@sh x\n\t@sh y",
                ".RECIPEPREFIX = >\nsh x\nsh y",
            ),
            (".RECIPEPREFIX := \n>@sh x", ".RECIPEPREFIX := \n>@sh x"),
            ("RECIPEPREFIX = >\n>@sh x", "RECIPEPREFIX = >\n>@sh x"),
        ] {
            assert_eq!(Script::Make.lines(text), told, "{text:?}");
            assert_eq!(Script::Shell.lines(text), text);
        }
    }

    #[test]
    fn a_file_is_known_as_the_most_it_was_found_to_be() {
        let (mut scripts, path) = (Scripts::default(), Path::new("/a"));
        assert_eq!((scripts.of(path), scripts.count()), (None, 0));
        for (script, known, count) in [
            (Script::Shell, Script::Shell, 1),
            (Script::Make, Script::Make, 2),
            (Script::Shell, Script::Make, 2),
        ] {
            scripts.note(path, script);
            assert_eq!((scripts.of(path), scripts.count()), (Some(known), count));
        }
    }
}
