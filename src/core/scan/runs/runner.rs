//! Who runs a file, or what it is fed: a shell, line by line, or the program
//! of another language, as its code.

use super::super::script::Script;
use super::super::shell;
use super::Use;

/// One that runs a file. A shell reads all that another does, and more: of
/// two of them it is the greater.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Runner {
    Language,
    Script(Script),
}

impl Runner {
    pub const SHELL: Self = Self::Script(Script::Shell);
    pub const MAKE: Self = Self::Script(Script::Make);
    pub const EACH: [Self; 3] = [Self::Language, Self::SHELL, Self::MAKE];

    /// What it runs of what is fed to it, which is told as a shell's.
    pub fn fed(self, uses: Vec<Use>) -> Vec<Use> {
        match self {
            Self::SHELL => uses,
            _ => uses.into_iter().flat_map(|used| self.takes(used)).collect(),
        }
    }

    /// What it runs of what a shell would run so: a file, what a command
    /// prints. A text is lines of a makefile, or another language's own code,
    /// not read here.
    fn takes(self, used: Use) -> Vec<Use> {
        match (used, self) {
            (Use::Runs(word, _), _) => vec![Use::Runs(word, self)],
            (Use::Printed(code, _), _) => vec![Use::Printed(code, self)],
            (Use::Inner(text, shell), Self::Script(script)) => {
                vec![Use::Inner(script.lines(&text).into_owned(), shell)]
            }
            (Use::Inner(text, _), Self::Language) if text.starts_with(['$', '`']) => {
                self.printed(&text).collect()
            }
            _ => Vec::new(),
        }
    }

    /// What stands for the commands in `made`, a word they make by what they
    /// print (`$(...)`, `<(...)`).
    pub fn printed(self, made: &str) -> impl Iterator<Item = Use> {
        let inner = shell::parse(made).inner.into_iter();
        inner.map(move |code| Use::Printed(code, self))
    }
}
