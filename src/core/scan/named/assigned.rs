//! The variables envai knows the value of that a line gives a value of its
//! own: from there on, what is named by one is not known. A line is read
//! word by word, not run, so a variable set in a branch that is not taken,
//! or for one command only, counts as set too.

use super::super::runs;
use super::super::shell::Word;

/// The variables a path is put in for, `~` as `HOME`.
const KNOWN: [&str; 7] = [
    HOME,
    "CLAUDE_PROJECT_DIR",
    "GEMINI_PROJECT_DIR",
    "CLAUDE_PLUGIN_ROOT",
    "CLAUDE_SKILL_DIR",
    "PLUGIN_ROOT",
    "extensionPath",
];
const HOME: &str = "HOME";
/// Commands that set, or take away, a variable they are given by its name.
const BY_NAME: [&str; 9] = [
    "unset",
    "read",
    "for",
    "select",
    "mapfile",
    "readarray",
    "getopts",
    "printf",
    "env",
];

#[derive(Debug, Clone, Default)]
pub struct Assigned {
    set: Vec<&'static str>,
}

impl Assigned {
    /// Notes what the simple command of these words sets.
    pub fn note(&mut self, words: &[Word]) {
        let by_name = words.iter().any(|word| BY_NAME.contains(&program(word)));
        let emptied = words
            .windows(2)
            .any(|two| program(&two[0]) == "env" && empties(&two[1].text));
        for name in KNOWN {
            let sets = |word: &Word| sets(&word.text, name) || by_name && word.text == name;
            if (emptied || words.iter().any(sets)) && !self.set.contains(&name) {
                self.set.push(name);
            }
        }
    }

    /// Whether a path written as `text` starts from, or holds, a variable
    /// that was set.
    pub fn names(&self, text: &str) -> bool {
        self.set.iter().any(|name| {
            let home = *name == HOME && text.starts_with('~');
            home || text.match_indices(name).any(|(at, _)| {
                let before = &text[..at];
                let after = &text[at + name.len()..];
                let goes_on = after.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_');
                (before.ends_with('$') || before.ends_with("${")) && !goes_on
            })
        })
    }

    /// Whether the home folder was set, where `cd` goes by itself.
    pub fn home(&self) -> bool {
        self.set.contains(&HOME)
    }
}

fn program(word: &Word) -> &str {
    word.text.rsplit('/').next().unwrap_or("")
}

/// Whether `env` with this first word starts from no variables at all.
fn empties(option: &str) -> bool {
    option == "-"
        || option == "--ignore-environment"
        || !option.starts_with("--") && option.starts_with('-') && option.contains('i')
}

/// Whether `word` gives `name` a value that is not its own.
fn sets(word: &str, name: &str) -> bool {
    let Some((given, value)) = runs::assignment(word) else {
        return false;
    };
    let adds = !word.starts_with(&format!("{name}="));
    given == name && (adds || !is_own(value, name))
}

/// Whether `value` is what `name` holds: `$NAME`, `${NAME}`, or that with
/// a value for where it holds none.
fn is_own(value: &str, name: &str) -> bool {
    let Some(rest) = value.strip_prefix('$') else {
        return false;
    };
    if rest == name {
        return true;
    }
    let inner = rest
        .strip_prefix('{')
        .and_then(|rest| rest.strip_suffix('}'));
    let Some(after) = inner.and_then(|inner| inner.strip_prefix(name)) else {
        return false;
    };
    let or_else = [":-", "-", ":=", "=", ":?", "?"];
    after.is_empty() || is_one_form(after) && or_else.iter().any(|sign| after.starts_with(sign))
}

/// Whether what stands between a `${` and the last `}` closes no brace but
/// its own: `${A:-x}/y${A}` starts and ends as one form, and is two.
fn is_one_form(inner: &str) -> bool {
    let mut open = 0_usize;
    for (at, letter) in inner.char_indices() {
        match letter {
            '{' if inner[..at].ends_with('$') => open += 1,
            '}' if open == 0 => return false,
            '}' => open -= 1,
            _ => {}
        }
    }
    open == 0
}

#[cfg(test)]
mod tests;
